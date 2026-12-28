//! After a recorded game, download its replay (.rofl) through the League client and link it to
//! the recording: the replay is copied beside the video as `<name>.rofl`, its game id and path
//! go into the game summary (`<name>.game.json`), and a line goes into `new-games.jsonl` in the
//! recordings folder for a sync step to pick up.
//!
//! Only the client's documented replay endpoints are used:
//! - `GET  /lol-replays/v1/metadata/{gameId}`: the replay's state;
//! - `POST /lol-replays/v2/metadata/{gameId}/create`: for a game the client does not know yet;
//! - `POST /lol-replays/v1/rofls/{gameId}/download/graceful`: start the download;
//! - `GET  /lol-replays/v1/rofls/path`: the client's replays folder.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::time::{sleep, Instant};

use super::game_info;
use crate::domain::ports::LcuApiPort;
use crate::domain::sync_ext::LockExt;

/// The "new games" list beside the recordings: one JSON object per line.
pub const MANIFEST: &str = "new-games.jsonl";

/// How patiently to wait for the replay.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// Between two looks at the replay's state.
    pub poll: Duration,
    /// Give up when the replay is not downloaded by then.
    pub timeout: Duration,
    /// Download requests before giving up on a replay that will not download.
    pub attempts: u32,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            poll: Duration::from_secs(10),
            // the replay is usually ready a minute or two after the game
            timeout: Duration::from_secs(15 * 60),
            attempts: 5,
        }
    }
}

/// One line of `new-games.jsonl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    pub game_id: i64,
    pub video: String,
    pub rofl: String,
    /// When the replay was linked, RFC 3339 with the local offset.
    pub time: String,
}

/// The last download request, by game id and who made it: the recorder and the replays service
/// share one, so that they don't both ask for the same replay.
#[derive(Default)]
pub struct Requests(Mutex<Option<(i64, &'static str, Instant)>>);

/// The one of the running app.
pub static REQUESTS: Requests = Requests(Mutex::new(None));

impl Requests {
    /// Whether `who` should ask the client to download this replay: not when someone else in
    /// overseer (the recorder, or the replays service) did in the last minute.
    pub fn claim(&self, game_id: i64, who: &'static str) -> bool {
        let mut last = self.0.lock_or_recover();
        let taken = last.is_some_and(|(id, by, at)| {
            id == game_id && by != who && at.elapsed() < Duration::from_secs(60)
        });
        if !taken {
            *last = Some((game_id, who, Instant::now()));
        }
        !taken
    }
}

/// The game id of the game in progress or just ended: the end-of-game stats first, then the
/// gameflow session.
pub async fn game_id_now(lcu: &dyn LcuApiPort) -> Option<i64> {
    if let Ok(eog) = lcu.get("/lol-end-of-game/v1/eog-stats-block").await {
        if let Some(id) = eog
            .get("gameId")
            .and_then(Value::as_i64)
            .filter(|&id| id > 0)
        {
            return Some(id);
        }
    }
    let session = lcu.get("/lol-gameflow/v1/session").await.ok()?;
    session
        .pointer("/gameData/gameId")
        .and_then(Value::as_i64)
        .filter(|&id| id > 0)
}

/// Download the replay of `game_id` and link it to the recording at `video`.
/// Returns where the replay was put.
pub async fn fetch_and_link(
    lcu: &dyn LcuApiPort,
    requests: &Requests,
    video: &Path,
    game_id: i64,
    queue_id: Option<i64>,
    timing: Timing,
) -> Result<PathBuf> {
    let downloaded = download(lcu, requests, game_id, queue_id, timing).await?;
    link(video, game_id, &downloaded)
}

/// Ask the client for the replay and wait until it is on disk; returns its path in the
/// client's replays folder.
pub async fn download(
    lcu: &dyn LcuApiPort,
    requests: &Requests,
    game_id: i64,
    queue_id: Option<i64>,
    timing: Timing,
) -> Result<PathBuf> {
    let deadline = Instant::now() + timing.timeout;
    let mut created = false;
    let mut requested = 0;
    let mut last_state = String::from("unknown");
    loop {
        let state = lcu
            .get(&format!("/lol-replays/v1/metadata/{game_id}"))
            .await
            .ok()
            .and_then(|m| m.get("state").and_then(Value::as_str).map(str::to_string));
        match state.as_deref() {
            Some("watch") => break,
            Some("download") | Some("retryDownload") | Some("error")
                if requests.claim(game_id, "recorder") =>
            {
                if requested >= timing.attempts {
                    bail!("the replay of game {game_id} did not download after {requested} tries");
                }
                requested += 1;
                let body = json!({ "componentType": "overseer" });
                if let Err(e) = lcu
                    .post(
                        &format!("/lol-replays/v1/rofls/{game_id}/download/graceful"),
                        Some(&body),
                    )
                    .await
                {
                    log::warn!("replay: download request {requested} for {game_id} failed: {e:#}");
                }
            }
            Some("incompatible") | Some("unsupported") => {
                bail!(
                    "the client cannot download the replay of game {game_id}: {}",
                    state.unwrap_or_default()
                );
            }
            // not known to the client yet: register it, once
            None if !created => {
                created = true;
                let body = json!({
                    "gameId": game_id,
                    "gameType": "",
                    "queueId": queue_id.unwrap_or(0),
                    "gameEnd": 0,
                });
                if let Err(e) = lcu
                    .post(
                        &format!("/lol-replays/v2/metadata/{game_id}/create"),
                        Some(&body),
                    )
                    .await
                {
                    log::warn!("replay: could not register game {game_id}: {e:#}");
                }
            }
            // checking, downloading, or not on the server yet (missingOrExpired, lost): wait
            _ => {}
        }
        if let Some(s) = state {
            last_state = s;
        }
        if Instant::now() >= deadline {
            bail!("the replay of game {game_id} was not ready in time (last state: {last_state})");
        }
        sleep(timing.poll).await;
    }
    find_rofl(lcu, game_id).await
}

/// The downloaded replay in the client's replays folder: `<PLATFORM>-<gameId>.rofl`.
async fn find_rofl(lcu: &dyn LcuApiPort, game_id: i64) -> Result<PathBuf> {
    let folder = lcu
        .get("/lol-replays/v1/rofls/path")
        .await
        .context("asking the client for its replays folder")?;
    let folder = PathBuf::from(
        folder
            .as_str()
            .ok_or_else(|| anyhow!("the client's replays folder is not a path: {folder}"))?,
    );
    let suffix = format!("-{game_id}.rofl");
    std::fs::read_dir(&folder)
        .with_context(|| format!("reading {}", folder.display()))?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(&suffix) || n == format!("{game_id}.rofl"))
        })
        .ok_or_else(|| {
            anyhow!(
                "the client says the replay of {game_id} is downloaded, but it is not in {}",
                folder.display()
            )
        })
}

/// Copy the replay beside the video, note it in the game summary and the manifest.
/// Returns the copy's path, or the client's file when it could not be copied.
pub fn link(video: &Path, game_id: i64, downloaded: &Path) -> Result<PathBuf> {
    let beside = video.with_extension("rofl");
    let rofl = match std::fs::copy(downloaded, &beside) {
        Ok(_) => beside,
        Err(e) => {
            log::warn!(
                "replay: could not copy {} beside the recording: {e}",
                downloaded.display()
            );
            downloaded.to_path_buf()
        }
    };

    match game_info::read(video) {
        Some(mut info) => {
            info.game_id = Some(game_id);
            info.replay = Some(rofl.to_string_lossy().into_owned());
            game_info::write(video, &info)?;
        }
        None => log::warn!(
            "replay: {} has no game summary to link the replay to",
            video.display()
        ),
    }

    let entry = ManifestEntry {
        game_id,
        video: video.to_string_lossy().into_owned(),
        rofl: rofl.to_string_lossy().into_owned(),
        time: chrono::Local::now().to_rfc3339(),
    };
    append_manifest(video.parent().unwrap_or(Path::new(".")), &entry)?;
    Ok(rofl)
}

fn append_manifest(folder: &Path, entry: &ManifestEntry) -> Result<()> {
    let path = folder.join(MANIFEST);
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    writeln!(file, "{}", serde_json::to_string(entry)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::features::recorder::game_info::GameInfo;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// A League client whose replay goes through `states`, one per look; the download request
    /// writes the file into `folder`. The tests stop tokio's clock: the limits are counted in
    /// looks at the state, however slow the machine is.
    struct FakeClient {
        states: Mutex<VecDeque<Option<&'static str>>>,
        folder: PathBuf,
        game_id: i64,
        posts: Mutex<Vec<String>>,
        eog_game_id: Option<i64>,
    }

    impl FakeClient {
        fn new(folder: &Path, game_id: i64, states: &[Option<&'static str>]) -> Self {
            Self {
                states: Mutex::new(states.iter().copied().collect()),
                folder: folder.to_path_buf(),
                game_id,
                posts: Mutex::new(Vec::new()),
                eog_game_id: None,
            }
        }
        fn posts(&self) -> Vec<String> {
            self.posts.lock().unwrap().clone()
        }
    }

    #[async_trait::async_trait]
    impl LcuApiPort for FakeClient {
        async fn get(&self, path: &str) -> Result<Value> {
            if path == format!("/lol-replays/v1/metadata/{}", self.game_id) {
                let mut states = self.states.lock().unwrap();
                let state = if states.len() > 1 {
                    states.pop_front().unwrap()
                } else {
                    *states.front().unwrap()
                };
                return match state {
                    Some(s) => Ok(json!({ "gameId": self.game_id, "state": s })),
                    None => Err(anyhow!("404")),
                };
            }
            match path {
                "/lol-replays/v1/rofls/path" => Ok(json!(self.folder.to_string_lossy())),
                "/lol-end-of-game/v1/eog-stats-block" => match self.eog_game_id {
                    Some(id) => Ok(json!({ "gameId": id })),
                    None => Err(anyhow!("404")),
                },
                "/lol-gameflow/v1/session" => Ok(json!({ "gameData": { "gameId": 42 } })),
                _ => Err(anyhow!("unexpected GET {path}")),
            }
        }
        async fn post(&self, path: &str, _: Option<&Value>) -> Result<Option<Value>> {
            self.posts.lock().unwrap().push(path.to_string());
            if path.ends_with("/download/graceful") {
                std::fs::write(
                    self.folder.join(format!("EUW1-{}.rofl", self.game_id)),
                    b"RIOT replay",
                )?;
            }
            Ok(None)
        }
        async fn put(&self, _: &str, _: Option<&Value>) -> Result<Option<Value>> {
            unreachable!()
        }
        async fn patch(&self, _: &str, _: Option<&Value>) -> Result<Option<Value>> {
            unreachable!()
        }
        async fn delete(&self, _: &str) -> Result<Option<Value>> {
            unreachable!()
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("overseer-replay-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn quick(attempts: u32) -> Timing {
        Timing {
            poll: Duration::from_millis(1),
            timeout: Duration::from_secs(5),
            attempts,
        }
    }

    fn recording(dir: &Path) -> PathBuf {
        let video = dir.join("2026-12-18_20-31 Jinx.mp4");
        std::fs::write(&video, b"video").unwrap();
        let info = GameInfo {
            champion: "Jinx".into(),
            started_at: "2026-12-18T20:31:00+01:00".into(),
            duration_s: 1800.0,
            ..Default::default()
        };
        game_info::write(&video, &info).unwrap();
        video
    }

    #[tokio::test(start_paused = true)]
    async fn unknown_game_is_registered_downloaded_and_linked() {
        let dir = temp_dir("flow");
        let replays = dir.join("Replays");
        std::fs::create_dir_all(&replays).unwrap();
        let video = recording(&dir);
        let id = 1_000_000_001;
        let lcu = FakeClient::new(
            &replays,
            id,
            &[
                None,
                Some("checking"),
                Some("download"),
                Some("downloading"),
                Some("watch"),
            ],
        );

        let rofl = fetch_and_link(&lcu, &Requests::default(), &video, id, Some(420), quick(3))
            .await
            .unwrap();

        assert_eq!(
            lcu.posts(),
            [
                format!("/lol-replays/v2/metadata/{id}/create"),
                format!("/lol-replays/v1/rofls/{id}/download/graceful"),
            ]
        );
        // copied beside the video
        assert_eq!(rofl, dir.join("2026-12-18_20-31 Jinx.rofl"));
        assert_eq!(std::fs::read(&rofl).unwrap(), b"RIOT replay");
        // linked in the game summary, the rest kept
        let info = game_info::read(&video).unwrap();
        assert_eq!(info.game_id, Some(id));
        assert_eq!(info.replay.as_deref(), Some(&*rofl.to_string_lossy()));
        assert_eq!(info.champion, "Jinx");
        // and listed for the sync
        let manifest = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let entries: Vec<ManifestEntry> = manifest
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].game_id, id);
        assert_eq!(entries[0].video, video.to_string_lossy());
        assert_eq!(entries[0].rofl, rofl.to_string_lossy());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_download_is_retried_then_given_up() {
        let dir = temp_dir("retry");
        let lcu = FakeClient::new(&dir, 5, &[Some("download"), Some("error")]);
        let err = download(&lcu, &Requests::default(), 5, None, quick(3))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("3 tries"), "{err:#}");
        assert_eq!(lcu.posts().len(), 3);
        assert!(lcu
            .posts()
            .iter()
            .all(|p| p.ends_with("/download/graceful")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(start_paused = true)]
    async fn an_incompatible_replay_is_not_requested() {
        let dir = temp_dir("incompatible");
        let lcu = FakeClient::new(&dir, 5, &[Some("incompatible")]);
        assert!(download(&lcu, &Requests::default(), 5, None, quick(3))
            .await
            .is_err());
        assert!(lcu.posts().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(start_paused = true)]
    async fn waits_no_longer_than_the_timeout() {
        let dir = temp_dir("timeout");
        let lcu = FakeClient::new(&dir, 5, &[Some("missingOrExpired")]);
        let timing = Timing {
            timeout: Duration::from_millis(30),
            ..quick(3)
        };
        let err = download(&lcu, &Requests::default(), 5, None, timing)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("missingOrExpired"), "{err:#}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(start_paused = true)]
    async fn the_recorder_leaves_a_replay_to_the_service_for_a_minute() {
        let requests = Requests::default();
        assert!(requests.claim(5, "replays"));
        assert!(!requests.claim(5, "recorder"));
        assert!(requests.claim(5, "replays"), "whoever asked may ask again");
        sleep(Duration::from_secs(61)).await;
        assert!(requests.claim(5, "recorder"));
        assert!(requests.claim(6, "replays"), "another game");
    }

    #[tokio::test(start_paused = true)]
    async fn game_id_from_end_of_game_stats_then_session() {
        let dir = temp_dir("id");
        let mut lcu = FakeClient::new(&dir, 5, &[None]);
        assert_eq!(game_id_now(&lcu).await, Some(42));
        lcu.eog_game_id = Some(99);
        assert_eq!(game_id_now(&lcu).await, Some(99));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
