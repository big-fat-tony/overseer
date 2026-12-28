//! Downloads the replay (.rofl) of every own game through the League client, by itself, and
//! remembers where each file is (`MatchStatsStore::replay`).
//!
//! A game is noted while it is played. Games missed while overseer was closed come from the
//! client's match history. What is still to be downloaded is in the database, so a restart of
//! overseer or the client loses nothing. The files stay in the client's replays folder and are
//! never deleted.
//!
//! That folder is overseer's own (`folder.rs`): the client's default is in Documents, where
//! Windows' Controlled folder access can stop the client from saving. A download that comes to
//! nothing holds up all the others, as each request counts towards Riot's limit whether or not
//! the file could be saved.
//!
//! The replay is usually ready a minute or two after the game. The client's own states say how
//! far it is (`/lol-replays/v1/metadata/{gameId}`):
//! - `checking`, `found`, `downloading`: busy, look again soon. A download the client could not
//!   write to disk stays `downloading` at 0 % for good, so that state is only believed for a while;
//! - `download`, `retryDownload`, `error`: ask for the download (again);
//! - `maxLimitReached`: Riot refused it (HTTP 429, too many downloads); ask again much later;
//! - `watch`: the file is there;
//! - `missingOrExpired`, `lost`: not on the server (yet);
//! - `incompatible`, `unsupported`: this game's replay can't be had.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, Result};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::Notify;

use crate::application::features::recorder::replay::Requests;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::match_stats_store::replays::{Replay, DONE, PENDING, UNAVAILABLE};
use crate::domain::match_stats_store::MatchStatsStore;
use crate::domain::ports::{LcuApiPort, LeagueEventSubscriber};
use crate::domain::sync_ext::LockExt;

mod folder;
mod wanted;
pub use wanted::Fetch;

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
/// One that is moving gets this long.
const SLOW_AFTER: i64 = 30 * MINUTE;
/// How long nothing at all is asked for after a download failed; the last one repeats.
const HOLDS: [i64; 4] = [15 * MINUTE, 30 * MINUTE, HOUR, 2 * HOUR];
/// The shortest hold after Riot refused a download.
const LIMIT_HOLD: i64 = HOUR;
/// A refusal shows in the client's state within seconds; before this it may be an old one.
const REFUSED_AFTER: i64 = 30 * SECOND;
/// Downloads asked for in an hour. Riot refuses more than about ten; this leaves some for the
/// user's own.
const PER_HOUR: usize = 8;
/// While downloads are held up, how often each replay is still looked at.
const LOOK_AGAIN: i64 = 10 * MINUTE;
/// A replay the server still doesn't have after this long won't come.
const MISSING_FOR: i64 = DAY;
/// How often the server is asked for the replay of an old game the user wants to see.
const OLD_GAME_TRIES: i64 = 3;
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

/// Why replays aren't being saved, for the user.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayTrouble {
    /// `blocked`: the client could not save the file. `limited`: Riot refused the download.
    pub kind: TroubleKind,
    pub folder: String,
    /// When the next download is tried, Unix milliseconds.
    pub retry_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TroubleKind {
    Blocked,
    Limited,
}

/// What the service needs from the app around it.
pub trait ReplayHost: Send + Sync {
    /// The "Download the replay after each game" setting.
    fn wanted(&self) -> bool;
    /// Overseer's own replays folder.
    fn folder(&self) -> PathBuf;
    /// The client's replays folder before overseer set its own; None while it hasn't.
    fn previous_folder(&self) -> Option<String>;
    fn remember_previous_folder(&self, folder: &str);
    /// The trouble changed; None when it is over.
    fn trouble(&self, trouble: Option<&ReplayTrouble>);
}

#[derive(Default)]
struct Session {
    /// The shard of the signed-in account; None while the client is closed.
    platform: Option<String>,
    caught_up_at: i64,
    /// The client's replays folder at the last look.
    folder: Option<String>,
    /// The one download being waited for: game id and when it was asked for.
    current: Option<(i64, i64)>,
    /// When downloads were asked for in the last hour.
    asked: Vec<i64>,
    /// Failed downloads in a row.
    failures: usize,
    /// Nothing is asked for until then.
    hold_until: i64,
    trouble: Option<ReplayTrouble>,
}

impl Session {
    /// When the next download may be asked for, if not now.
    fn held_until(&mut self, now: i64) -> Option<i64> {
        self.asked.retain(|t| now - t < HOUR);
        if now < self.hold_until {
            return Some(self.hold_until);
        }
        (self.asked.len() >= PER_HOUR).then(|| self.asked[0] + HOUR)
    }

    fn clear_hold(&mut self) {
        self.failures = 0;
        self.hold_until = 0;
        self.trouble = None;
    }

    /// Riot's limit isn't lifted by restarting the client or choosing another folder.
    fn limited(&self) -> bool {
        (self.trouble.as_ref()).is_some_and(|t| t.kind == TroubleKind::Limited)
    }
}

pub struct ReplayService {
    api: Arc<dyn LcuApiPort>,
    store: Arc<MatchStatsStore>,
    host: Box<dyn ReplayHost>,
    /// Shared with the recorder.
    requests: &'static Requests,
    session: Mutex<Session>,
    /// The game id and phase last seen, as the same session is reported many times.
    seen: Mutex<(i64, String)>,
    /// Replays the user waits for, and whether the game was long ago.
    wanted: Mutex<std::collections::HashMap<i64, bool>>,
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
        host: Box<dyn ReplayHost>,
        requests: &'static Requests,
    ) -> Arc<Self> {
        Arc::new(Self {
            api,
            store,
            host,
            requests,
            session: Mutex::new(Session::default()),
            seen: Mutex::new((0, String::new())),
            wanted: Mutex::default(),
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
        if !self.host.wanted() {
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
        let (all, some) = (self.host.wanted(), self.waited_for());
        if !all && !some {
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
            self.change_trouble(|s| {
                s.current = None;
                if !s.limited() {
                    s.clear_hold();
                }
            });
            self.store.retry_replays_now(&platform, now)?;
        }
        if catch_up && all {
            if let Err(e) = self.use_own_folder().await {
                log::warn!("replays: could not set the client's replays folder: {e:#}");
            }
            match self.catch_up(now).await {
                Ok(()) => self.session.lock_or_recover().caught_up_at = now,
                Err(e) => log::warn!("replays: could not look for missed games: {e:#}"),
            }
        }

        // One download at a time: while the client is busy with one, the others wait.
        let busy = self.check_current(now).await?;
        let mut pending = self.store.pending_replays(&platform)?;
        if !all {
            pending.retain(|r| self.is_wanted(r.game_id).is_some());
        }
        // the one somebody waits for first
        pending.sort_by_key(|r| self.is_wanted(r.game_id).is_none());
        let next = match busy {
            Some(id) => pending.iter().find(|r| r.game_id == id),
            None => pending.iter().find(|r| r.next_try_at <= now),
        };
        let Some(replay) = next else {
            return Ok(false);
        };
        if replay.next_try_at <= now {
            let after = self.step(replay.clone(), now).await?;
            self.store.save_replay(&after)?;
        }
        Ok(true)
    }

    /// The game whose download is still going on, if any. One that is over ends the trouble
    /// when it worked, and holds up all the others when it didn't.
    async fn check_current(&self, now: i64) -> Result<Option<i64>> {
        let Some((id, asked)) = self.session.lock_or_recover().current else {
            return Ok(None);
        };
        let row = self.store.replay(id)?;
        let Some(row) = row.filter(|r| r.status == PENDING) else {
            self.session.lock_or_recover().current = None;
            return Ok(None);
        };
        let meta = self.replay_metadata(id).await;
        let state = meta.as_ref().and_then(|m| m.get("state")?.as_str());
        let progress = (meta.as_ref())
            .and_then(|m| m.get("downloadProgress")?.as_i64())
            .unwrap_or(0);
        let age = now - asked;
        let kind = if state == Some("maxLimitReached") && age >= REFUSED_AFTER {
            Some(TroubleKind::Limited)
        } else {
            let moving = row.size.is_some()
                || state == Some("watch")
                || (state == Some("downloading") && progress > 0);
            if age < if moving { SLOW_AFTER } else { STUCK_AFTER } {
                return Ok(Some(id));
            }
            // the client stays at `downloading`, 0 %, when it can't write the file
            (state == Some("downloading") && !moving).then_some(TroubleKind::Blocked)
        };
        self.change_trouble(|s| {
            s.current = None;
            let mut hold = HOLDS[s.failures.min(HOLDS.len() - 1)];
            if kind == Some(TroubleKind::Limited) {
                hold = hold.max(LIMIT_HOLD);
            }
            s.failures += 1;
            s.hold_until = now + hold;
            s.trouble = kind.map(|kind| ReplayTrouble {
                kind,
                folder: s.folder.clone().unwrap_or_default(),
                retry_at: s.hold_until,
            });
            log::warn!(
                "replays: the download of game {id} got nowhere (client says {}); \
                 trying again in {} min",
                state.unwrap_or("nothing"),
                hold / MINUTE
            );
        });
        Ok(None)
    }

    /// Changes the session and tells the user when that changes the trouble.
    fn change_trouble(&self, change: impl FnOnce(&mut Session)) {
        let (before, after) = {
            let mut s = self.session.lock_or_recover();
            let before = s.trouble.clone();
            change(&mut s);
            (before, s.trouble.clone())
        };
        if before != after {
            self.host.trouble(after.as_ref());
        }
    }

    pub fn trouble(&self) -> Option<ReplayTrouble> {
        self.session.lock_or_recover().trouble.clone()
    }

    /// The user says the trouble is solved: try again now.
    pub fn retry_now(&self) -> Result<()> {
        let platform = self.session.lock_or_recover().platform.clone();
        self.change_trouble(Session::clear_hold);
        if let Some(platform) = platform {
            self.store.retry_replays_now(&platform, now_ms())?;
        }
        self.wake.notify_one();
        Ok(())
    }

    async fn replay_metadata(&self, id: i64) -> Option<Value> {
        let path = format!("/lol-replays/v1/metadata/{id}");
        self.api.get(&path).await.ok()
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
        let folder = self.client_folder().await?;
        self.saw_folder(&folder);
        let name = format!("{}-{id}.rofl", r.platform);
        let path = Path::new(&folder).join(&name);

        let state = (self.replay_metadata(id).await)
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
                self.change_trouble(|s| {
                    if s.current.is_some_and(|(current, _)| current == id) {
                        s.current = None;
                    }
                    s.clear_hold();
                });
                return Ok(r);
            }
            if grown {
                r.next_try_at = now + POLL;
                return Ok(r);
            }
        }

        // downloaded before the client's folder was changed
        if let Some((path, version)) = self.in_earlier_folder(&folder, &name).await {
            r.patch = patch_of(&version).or(r.patch);
            r.path = Some(path.to_string_lossy().into_owned());
            r.status = DONE.into();
            return Ok(r);
        }

        let age = now - first_try;
        let state = state.as_deref();
        let long_gone = self.is_wanted(id) == Some(true) && r.tries >= OLD_GAME_TRIES;
        if matches!(state, Some("incompatible" | "unsupported"))
            || (matches!(state, Some("missingOrExpired" | "lost"))
                && (age >= MISSING_FOR || long_gone))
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
            Some(
                "download" | "retryDownload" | "error" | "downloading" | "checking" | "found"
                | "maxLimitReached",
            ) => {
                if self.is_current(id) {
                    r.next_try_at = now + POLL;
                    return Ok(r);
                }
                if let Some(asked) = r.requested_at {
                    let again = asked + STUCK_AFTER + wait_after(r.tries);
                    if now < again {
                        // it may only be slow: keep an eye on the file
                        r.next_try_at = again.min(now + MINUTE);
                        return Ok(r);
                    }
                }
                if let Some(until) = self.session.lock_or_recover().held_until(now) {
                    r.next_try_at = until.min(now + LOOK_AGAIN);
                    return Ok(r);
                }
                if r.requested_at.is_none() {
                    // the waits so far were for the server to have it
                    r.tries = 0;
                }
                r.tries += 1;
                r.requested_at = Some(now);
                r.next_try_at = now + POLL;
                {
                    let mut s = self.session.lock_or_recover();
                    s.current = Some((id, now));
                    s.asked.push(now);
                }
                // the recorder may just have asked for the same one
                if self.requests.claim(id, "replays") {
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
                if self.is_wanted(id) == Some(true) {
                    // it is there or it isn't: nothing is still being made of an old game
                    r.next_try_at = now + POLL;
                }
            }
            // `watch` without a file, or a state this doesn't know
            Some(_) => {
                r.tries += 1;
                r.next_try_at = now + wait_after(r.tries);
            }
        }
        Ok(r)
    }

    fn is_current(&self, id: i64) -> bool {
        (self.session.lock_or_recover().current).is_some_and(|(current, _)| current == id)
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
