//! Downloads the replay (.rofl) of every own game through the League client, by itself, and
//! remembers where each file is (`MatchStatsStore::replay`).
//!
//! A game is noted while it is played. Games missed while overseer was closed come from the
//! client's match history. What is still to be downloaded is in the database, so a restart of
//! overseer or the client loses nothing. The files stay in the client's replays folder and are
//! never deleted.
//!
//! The replay is usually ready a minute or two after the game. The client's own states say how
//! far it is (`/lol-replays/v1/metadata/{gameId}`):
//! - `checking`, `found`, `downloading`: busy, look again soon. A download the client could not
//!   write to disk stays `downloading` at 0 % for good, so that state is only believed for a while;
//! - `download`, `retryDownload`, `error`: ask for the download (again);
//! - `watch`: the file is there;
//! - `missingOrExpired`, `lost`: not on the server (yet);
//! - `incompatible`, `unsupported`: this game's replay can't be had.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use tokio::sync::Notify;

use crate::application::features::recorder::replay::claim_request;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::match_stats_store::replays::{Replay, DONE, UNAVAILABLE};
use crate::domain::match_stats_store::MatchStatsStore;
use crate::domain::ports::{LcuApiPort, LeagueEventSubscriber};
use crate::domain::sync_ext::LockExt;

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Between two looks at a replay the client is busy with.
const POLL: i64 = 10 * SECOND;
/// The wait after each try that got nowhere; the last one repeats.
const WAITS: [i64; 8] = [
    30 * SECOND,
    MINUTE,
    2 * MINUTE,
    5 * MINUTE,
    10 * MINUTE,
    20 * MINUTE,
    30 * MINUTE,
    HOUR,
];
/// A download that hasn't finished after this long is stuck and asked for again.
const STUCK_AFTER: i64 = 3 * MINUTE;
/// A replay the server still doesn't have after this long won't come.
const MISSING_FOR: i64 = DAY;
/// Whatever the reason, stop trying after this long: the patch is over by then.
const GIVE_UP_AFTER: i64 = 14 * DAY;
/// How often match history is looked through for games that were missed.
const CATCH_UP_EVERY: i64 = 30 * MINUTE;
/// Only this many of the newest games are caught up on.
const CATCH_UP_GAMES: usize = 10;
/// A file not written to for this long is no longer growing.
const SETTLED_AFTER: Duration = Duration::from_secs(60);

/// Nothing is downloaded in these phases: the game has the connection to itself.
const PLAYING: [&str; 3] = ["GameStart", "InProgress", "Reconnect"];

#[derive(Default)]
struct Session {
    /// The shard of the signed-in account; None while the client is closed.
    platform: Option<String>,
    caught_up_at: i64,
}

pub struct ReplayService {
    api: Arc<dyn LcuApiPort>,
    store: Arc<MatchStatsStore>,
    /// The "Download the replay after each game" setting.
    wanted: Box<dyn Fn() -> bool + Send + Sync>,
    session: Mutex<Session>,
    /// The game id and phase last seen, as the same session is reported many times.
    seen: Mutex<(i64, String)>,
    wake: Notify,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// 16.24.846.9498 -> 16.24
fn patch_of(version: &str) -> Option<String> {
    let mut parts = version.split('.');
    Some(format!("{}.{}", parts.next()?, parts.next()?))
}

fn wait_after(tries: i64) -> i64 {
    let last = WAITS.len() - 1;
    WAITS[usize::try_from(tries - 1).unwrap_or(0).min(last)]
}

/// The game version in a complete replay file; None for anything else, such as one whose
/// download was cut off. The file starts with `RIOT` and its version, and ends with the match's
/// stats as JSON followed by their length.
pub fn complete_replay_version(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    let mut head = [0u8; 64];
    f.read_exact(&mut head).ok()?;
    if &head[..4] != b"RIOT" {
        return None;
    }
    let version = head.get(15..15 + usize::from(head[14]))?;
    let version = std::str::from_utf8(version).ok()?.to_string();
    f.seek(SeekFrom::End(-4)).ok()?;
    let mut len = [0u8; 4];
    f.read_exact(&mut len).ok()?;
    let len = u64::from(u32::from_le_bytes(len));
    if len == 0 || len + 68 > size {
        return None;
    }
    f.seek(SeekFrom::Start(size - 4 - len)).ok()?;
    let mut meta = vec![0u8; usize::try_from(len).ok()?];
    f.read_exact(&mut meta).ok()?;
    let end = meta.iter().rposition(|&b| b != 0)? + 1;
    serde_json::from_slice::<Value>(&meta[..end]).ok()?;
    Some(version)
}

impl ReplayService {
    pub fn new(
        api: Arc<dyn LcuApiPort>,
        store: Arc<MatchStatsStore>,
        wanted: Box<dyn Fn() -> bool + Send + Sync>,
    ) -> Arc<Self> {
        Arc::new(Self {
            api,
            store,
            wanted,
            session: Mutex::new(Session::default()),
            seen: Mutex::new((0, String::new())),
            wake: Notify::new(),
        })
    }

    /// Runs for as long as overseer does.
    pub async fn run(self: Arc<Self>) {
        loop {
            let next = match self.tick(now_ms()).await {
                Ok(busy) if busy => Duration::from_secs(10),
                Ok(_) => Duration::from_secs(30),
                Err(e) => {
                    log::warn!("replays: {e:#}");
                    Duration::from_secs(30)
                }
            };
            tokio::select! {
                () = tokio::time::sleep(next) => {}
                () = self.wake.notified() => {}
            }
        }
    }

    /// Called with every gameflow session update. Watching a replay or a friend's game has
    /// phases of its own, so only games played here are noted.
    fn on_gameflow_session(self: &Arc<Self>, session: &Value) {
        let phase = session.get("phase").and_then(Value::as_str).unwrap_or("");
        let over = matches!(phase, "PreEndOfGame" | "WaitingForStats" | "EndOfGame");
        if !over && !PLAYING.contains(&phase) {
            return;
        }
        let number = |p: &str| session.pointer(p).and_then(Value::as_i64).unwrap_or(0);
        let game_id = number("/gameData/gameId");
        let queue_id = number("/gameData/queue/id");
        if game_id <= 0 {
            return;
        }
        {
            let mut seen = self.seen.lock_or_recover();
            if seen.0 == game_id && seen.1 == phase {
                return;
            }
            *seen = (game_id, phase.to_string());
        }
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = me.note_game(game_id, queue_id, now_ms()).await {
                log::warn!("replays: could not note game {game_id}: {e:#}");
            }
            if over {
                me.wake.notify_one();
            }
        });
    }

    async fn note_game(&self, game_id: i64, queue_id: i64, now: i64) -> Result<()> {
        if !(self.wanted)() {
            return Ok(());
        }
        let platform = self.platform().await?;
        if self
            .store
            .add_replay(game_id, &platform, queue_id, None, now)?
        {
            log::info!("replays: will download game {game_id} once it is over");
        }
        Ok(())
    }

    async fn platform(&self) -> Result<String> {
        let me = self.api.get("/lol-chat/v1/me").await?;
        me.get("platformId")
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .ok_or_else(|| anyhow!("the client does not say which server it is on"))
    }

    /// One round: notice the client coming or going, catch up on missed games, and move one
    /// replay a step further. Returns whether there is more to do soon.
    pub async fn tick(&self, now: i64) -> Result<bool> {
        if !(self.wanted)() {
            return Ok(false);
        }
        let platform = match self.api.get("/lol-gameflow/v1/gameflow-phase").await {
            Ok(phase) if phase.as_str().is_some_and(|p| PLAYING.contains(&p)) => return Ok(false),
            // still signing in: the client is open but has no account yet
            Ok(_) => self.platform().await.ok(),
            Err(_) => None,
        };
        let Some(platform) = platform else {
            self.session.lock_or_recover().platform = None;
            return Ok(false);
        };

        let (new_session, catch_up) = {
            let mut s = self.session.lock_or_recover();
            let new = s.platform.as_ref() != Some(&platform);
            s.platform = Some(platform.clone());
            (new, new || now - s.caught_up_at >= CATCH_UP_EVERY)
        };
        if new_session {
            // a restarted client has forgotten downloads that were stuck
            self.store.retry_replays_now(&platform, now)?;
        }
        if catch_up {
            match self.catch_up(now).await {
                Ok(()) => self.session.lock_or_recover().caught_up_at = now,
                Err(e) => log::warn!("replays: could not look for missed games: {e:#}"),
            }
        }

        // One download at a time: while the client is busy with one, the others wait.
        let pending = self.store.pending_replays(&platform)?;
        let busy = pending.iter().find(|r| {
            r.requested_at.is_some_and(|t| now - t < STUCK_AFTER)
                && r.client_state.as_deref() != Some("maxLimitReached")
        });
        let next = busy.or_else(|| pending.iter().find(|r| r.next_try_at <= now));
        let Some(replay) = next else {
            return Ok(false);
        };
        if replay.next_try_at <= now {
            let after = self.step(replay.clone(), now).await?;
            self.store.save_replay(&after)?;
        }
        Ok(true)
    }

    /// Notes the newest games of the current patch in match history that aren't known yet.
    pub async fn catch_up(&self, now: i64) -> Result<()> {
        let config = self.api.get("/lol-replays/v1/configuration").await?;
        let patch = config
            .get("gameVersion")
            .and_then(Value::as_str)
            .and_then(patch_of)
            .ok_or_else(|| anyhow!("the client does not say its game version"))?;
        let list = self
            .api
            .get(&format!(
                "/lol-match-history/v1/products/lol/current-summoner/matches?begIndex=0&endIndex={}",
                CATCH_UP_GAMES - 1
            ))
            .await?;
        let games = list.pointer("/games/games").and_then(Value::as_array);
        for g in games.into_iter().flatten().take(CATCH_UP_GAMES) {
            let version = g.get("gameVersion").and_then(Value::as_str);
            let (Some(id), Some(platform)) = (
                g.get("gameId").and_then(Value::as_i64),
                g.get("platformId").and_then(Value::as_str),
            ) else {
                continue;
            };
            if version.and_then(patch_of).as_ref() != Some(&patch) {
                continue;
            }
            let queue = g.get("queueId").and_then(Value::as_i64).unwrap_or(0);
            if self
                .store
                .add_replay(id, platform, queue, Some(&patch), now)?
            {
                log::info!("replays: game {id} from match history added");
            }
        }
        Ok(())
    }

    /// Looks at one replay and does the next thing for it. Fails only when the client can't
    /// be asked at all, which leaves the replay as it was.
    async fn step(&self, mut r: Replay, now: i64) -> Result<Replay> {
        let id = r.game_id;
        let first_try = *r.first_try_at.get_or_insert(now);
        let folder = self.api.get("/lol-replays/v1/rofls/path").await?;
        let folder = folder
            .as_str()
            .ok_or_else(|| anyhow!("the client's replays folder is not a path: {folder}"))?;
        let path = Path::new(folder).join(format!("{}-{id}.rofl", r.platform));

        let state = self
            .api
            .get(&format!("/lol-replays/v1/metadata/{id}"))
            .await
            .ok()
            .and_then(|m| m.get("state").and_then(Value::as_str).map(str::to_string));
        r.client_state = state.clone();

        // The file decides, not the client: done when it is whole and no longer grows.
        if let Ok(meta) = std::fs::metadata(&path) {
            let size = i64::try_from(meta.len()).unwrap_or(i64::MAX);
            let settled = size > 0
                && (r.size == Some(size)
                    || meta
                        .modified()
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age >= SETTLED_AFTER));
            let grown = r.size != Some(size);
            r.size = Some(size);
            let version = complete_replay_version(&path);
            if settled && (version.is_some() || state.as_deref() == Some("watch")) {
                if let Some(patch) = version.as_deref().and_then(patch_of) {
                    r.patch = Some(patch);
                }
                r.path = Some(path.to_string_lossy().into_owned());
                r.status = DONE.into();
                log::info!("replays: game {id} is at {}", path.display());
                return Ok(r);
            }
            if grown {
                r.next_try_at = now + POLL;
                return Ok(r);
            }
        }

        let age = now - first_try;
        let state = state.as_deref();
        if matches!(state, Some("incompatible" | "unsupported"))
            || (matches!(state, Some("missingOrExpired" | "lost")) && age >= MISSING_FOR)
            || age >= GIVE_UP_AFTER
        {
            log::info!(
                "replays: no replay for game {id} ({})",
                state.unwrap_or("unknown to the client")
            );
            r.status = UNAVAILABLE.into();
            return Ok(r);
        }

        match state {
            Some("download" | "retryDownload" | "error" | "downloading" | "checking" | "found") => {
                if let Some(asked) = r.requested_at {
                    if now - asked < STUCK_AFTER {
                        r.next_try_at = now + POLL;
                        return Ok(r);
                    }
                    let again = asked + STUCK_AFTER + wait_after(r.tries);
                    if now < again {
                        if now - asked < STUCK_AFTER + MINUTE {
                            log::warn!(
                                "replays: the download of game {id} got nowhere (client says {}); \
                                 can League write to {folder}?",
                                state.unwrap_or_default()
                            );
                        }
                        // it may only be slow: keep an eye on the file
                        r.next_try_at = again.min(now + MINUTE);
                        return Ok(r);
                    }
                } else {
                    // the waits so far were for the server to have it
                    r.tries = 0;
                }
                r.tries += 1;
                r.requested_at = Some(now);
                r.next_try_at = now + POLL;
                // the recorder may just have asked for the same one
                if claim_request(id, "replays") {
                    self.post(
                        id,
                        &format!("/lol-replays/v1/rofls/{id}/download/graceful"),
                        &json!({ "componentType": "overseer" }),
                    )
                    .await;
                }
            }
            // unknown to the client, or not on the server yet: have it look (again)
            None | Some("missingOrExpired" | "lost") => {
                r.tries += 1;
                r.next_try_at = now + wait_after(r.tries);
                self.post(
                    id,
                    &format!("/lol-replays/v2/metadata/{id}/create"),
                    &json!({ "gameId": id, "gameType": "", "queueId": r.queue_id, "gameEnd": 0 }),
                )
                .await;
                if state.is_none() {
                    r.next_try_at = now + POLL.max(wait_after(r.tries) / 3);
                }
            }
            // `watch` without a file, `maxLimitReached`, or a state this doesn't know
            Some(_) => {
                r.tries += 1;
                r.next_try_at = now + wait_after(r.tries);
            }
        }
        Ok(r)
    }

    /// A request that fails is made again at the next try.
    async fn post(&self, id: i64, path: &str, body: &Value) {
        if let Err(e) = self.api.post(path, Some(body)).await {
            log::warn!("replays: game {id}: {path} failed: {e:#}");
        }
    }
}

/// Hands gameflow updates to the service.
pub struct ReplaySubscriber(pub Arc<ReplayService>);

impl LeagueEventSubscriber for ReplaySubscriber {
    fn on_event(&self, event: &LeagueEvent) {
        if event.event_type == EventType::GameflowSession {
            self.0.on_gameflow_session(&event.data);
        }
    }
}

#[cfg(test)]
mod tests;
