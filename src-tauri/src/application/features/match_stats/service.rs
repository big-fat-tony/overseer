//! Records each finished game: rank before it, positions while it runs, the full match and the
//! LP change after it. Also imports the client's recent match history by itself (see
//! `auto_import`), which catches games played while overseer was closed and timelines the
//! client had not finished yet.

use crate::adapters::outbound::live_client_api::LiveClientApi;
use crate::domain::match_stats::{
    lp_change, positions_from_eog, positions_from_live_players, rank_outcome, ranked_queue_type,
    record_from_game, standing_in, tier_now, KnownPositions, RankOutcome, Standing,
};
use crate::domain::match_stats_store::MatchStatsStore;
use crate::domain::ports::LcuApiPort;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::time::{sleep, Duration, Instant};

const RANKED_STATS: &str = "/lol-ranked/v1/current-ranked-stats";
/// How often match history is looked through again while the client is open.
const IMPORT_EVERY: Duration = Duration::from_secs(30 * 60);
/// How long after a game to look again, for a timeline the client had not made yet.
const IMPORT_AFTER_GAME: Duration = Duration::from_secs(5 * 60);
/// A game recorded without its timeline is looked at again this often, for this long, so its
/// timeline (and the mistakes found in it) shows up soon after the game.
const TIMELINE_EVERY: Duration = Duration::from_secs(60);
const TIMELINE_FOR: Duration = Duration::from_secs(20 * 60);

/// What is known about the game in progress.
#[derive(Default)]
struct Current {
    game_id: i64,
    /// Standing in this game's ranked queue before it started.
    rank_before: Option<Standing>,
    live_positions: HashMap<String, String>,
}

pub struct MatchStatsService {
    api: Arc<dyn LcuApiPort>,
    store: Arc<MatchStatsStore>,
    current: Mutex<Current>,
    finished: Mutex<HashSet<i64>>,
    /// One import at a time (the background one and the page's button).
    importing: tokio::sync::Mutex<()>,
    /// When the background import should run next, sooner than `IMPORT_EVERY`.
    import_at: Mutex<Option<Instant>>,
    /// Games just recorded without their timeline, and when.
    awaiting_timeline: Mutex<Vec<(i64, Instant)>>,
}

impl MatchStatsService {
    pub fn new(api: Arc<dyn LcuApiPort>, store: Arc<MatchStatsStore>) -> Arc<Self> {
        Arc::new(Self {
            api,
            store,
            current: Mutex::new(Current::default()),
            finished: Mutex::new(HashSet::new()),
            importing: tokio::sync::Mutex::new(()),
            import_at: Mutex::new(None),
            awaiting_timeline: Mutex::new(Vec::new()),
        })
    }

    pub fn store(&self) -> &Arc<MatchStatsStore> {
        &self.store
    }

    /// The player's tier ("GOLD"), empty while unranked; None if the client doesn't answer.
    pub async fn tier(&self) -> Option<String> {
        tier_now(&self.api.get(RANKED_STATS).await.ok()?)
    }

    /// Called with every gameflow session update.
    pub fn on_gameflow_session(self: &Arc<Self>, session: &Value) {
        let phase = session.get("phase").and_then(Value::as_str).unwrap_or("");
        let data = session.get("gameData");
        let game_id = data
            .and_then(|d| d.get("gameId"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let queue_id = data
            .and_then(|d| d.get("queue"))
            .and_then(|q| q.get("id"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if game_id == 0 {
            return;
        }

        match phase {
            "GameStart" | "InProgress" => {
                {
                    let mut cur = self.current.lock().unwrap();
                    if cur.game_id == game_id {
                        return;
                    }
                    *cur = Current {
                        game_id,
                        ..Default::default()
                    };
                }
                log::info!("MatchStats: game {game_id} started (queue {queue_id})");
                let me = self.clone();
                tokio::spawn(async move { me.track_game(game_id, queue_id).await });
            }
            "PreEndOfGame" | "WaitingForStats" | "EndOfGame" => {
                if !self.finished.lock().unwrap().insert(game_id) {
                    return;
                }
                let me = self.clone();
                tokio::spawn(async move {
                    me.clone().finish_game(game_id, queue_id).await;
                    *me.import_at.lock().unwrap() = Some(Instant::now() + IMPORT_AFTER_GAME);
                });
            }
            _ => {}
        }
    }

    async fn track_game(self: Arc<Self>, game_id: i64, queue_id: i64) {
        if let Some(queue_type) = ranked_queue_type(queue_id) {
            match self.api.get(RANKED_STATS).await {
                Ok(stats) => {
                    let before = standing_in(&stats, queue_type);
                    let mut cur = self.current.lock().unwrap();
                    if cur.game_id == game_id {
                        cur.rank_before = before;
                    }
                }
                Err(e) => log::warn!("MatchStats: no rank before game {game_id}: {e}"),
            }
        }

        // Positions come from the game itself once it has loaded.
        let live = LiveClientApi::new();
        let deadline = Instant::now() + Duration::from_secs(20 * 60);
        while Instant::now() < deadline {
            if self.current.lock().unwrap().game_id != game_id
                || self.finished.lock().unwrap().contains(&game_id)
            {
                return;
            }
            if let Ok(players) = live.player_list().await {
                let positions = positions_from_live_players(&players);
                if positions.len() >= 2 {
                    log::info!(
                        "MatchStats: {} positions for game {game_id}",
                        positions.len()
                    );
                    let mut cur = self.current.lock().unwrap();
                    if cur.game_id == game_id {
                        cur.live_positions = positions;
                    }
                    return;
                }
            }
            sleep(Duration::from_secs(10)).await;
        }
    }

    /// The game's timeline, if the client has it (it has for games of the last year or so).
    async fn timeline(&self, game_id: i64) -> Option<Value> {
        let tl = self
            .api
            .get(&format!("/lol-match-history/v1/game-timelines/{game_id}"))
            .await
            .ok()?;
        tl.get("frames")
            .and_then(Value::as_array)
            .is_some_and(|f| !f.is_empty())
            .then_some(tl)
    }

    async fn puuid(&self) -> anyhow::Result<String> {
        let me = self.api.get("/lol-summoner/v1/current-summoner").await?;
        me.get("puuid")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| anyhow::anyhow!("current summoner has no puuid"))
    }

    async fn finish_game(self: Arc<Self>, game_id: i64, queue_id: i64) {
        let (by_riot_id, rank_before) = {
            let cur = self.current.lock().unwrap();
            if cur.game_id == game_id {
                (cur.live_positions.clone(), cur.rank_before.clone())
            } else {
                (HashMap::new(), None)
            }
        };

        let puuid = match self.puuid().await {
            Ok(p) => p,
            Err(e) => return log::error!("MatchStats: game {game_id} not recorded: {e}"),
        };

        // Match history can take a moment to hold the game; the stats block is usually there
        // by then and adds positions when the live game gave none.
        let path = format!("/lol-match-history/v1/games/{game_id}");
        let mut record = None;
        for attempt in 0..36 {
            if let Ok(game) = self.api.get(&path).await {
                // The timeline can lag behind the game; after half a minute, record without it
                // so the game shows at once (the background import fills it in, every minute).
                let timeline = self.timeline(game_id).await;
                if timeline.is_none() && attempt < 6 {
                    sleep(Duration::from_secs(5)).await;
                    continue;
                }
                let by_puuid = match self.api.get("/lol-end-of-game/v1/eog-stats-block").await {
                    Ok(block) if block.get("gameId").and_then(Value::as_i64) == Some(game_id) => {
                        positions_from_eog(&block)
                    }
                    _ => HashMap::new(),
                };
                let known = KnownPositions {
                    by_riot_id: by_riot_id.clone(),
                    by_puuid,
                };
                record = record_from_game(&game, timeline.as_ref(), &puuid, &known, "live");
                if record.is_some() {
                    break;
                }
            }
            sleep(Duration::from_secs(5)).await;
        }
        let Some(record) = record else {
            return log::error!("MatchStats: game {game_id} never showed up in match history");
        };
        log::info!(
            "MatchStats: recorded game {game_id} ({}, {}, {})",
            record.position.as_deref().unwrap_or("no position"),
            if record.win { "win" } else { "loss" },
            if record.timeline.is_some() {
                "with timeline"
            } else {
                "no timeline"
            }
        );
        let remake = record.remake;
        if let Err(e) = self.store.upsert(&record) {
            return log::error!("MatchStats: could not save game {game_id}: {e}");
        }
        if record.timeline.is_none() && !remake {
            self.awaiting_timeline
                .lock()
                .unwrap()
                .push((game_id, Instant::now()));
        }

        // LP or placement: wait for the ranked queue's game count to move, then compare.
        let (Some(queue_type), Some(before)) = (ranked_queue_type(queue_id), rank_before) else {
            return;
        };
        // A remake costs LP only for whoever left, and isn't counted as a game: watch the
        // rank itself for a minute, then record "no change".
        let tries = if remake { 12 } else { 36 };
        for _ in 0..tries {
            if let Ok(stats) = self.api.get(RANKED_STATS).await {
                if let Some(after) = standing_in(&stats, queue_type) {
                    let moved = after.games != before.games
                        || (remake && after.rank.is_some() && after.rank != before.rank);
                    if moved {
                        let saved = match rank_outcome(queue_type, &before, &after) {
                            Some(RankOutcome::Lp(change)) => {
                                log::info!("MatchStats: game {game_id} LP {:+}", change.delta);
                                self.store.set_lp(game_id, &change)
                            }
                            Some(RankOutcome::Placement(p)) => {
                                log::info!(
                                    "MatchStats: game {game_id} placement {}/{}{}",
                                    p.played,
                                    p.total,
                                    p.placed
                                        .as_ref()
                                        .map(|r| format!(", placed {} {}", r.tier, r.division))
                                        .unwrap_or_default()
                                );
                                self.store.set_placement(game_id, &p)
                            }
                            None => Ok(()),
                        };
                        if let Err(e) = saved {
                            log::error!(
                                "MatchStats: could not save the rank change for {game_id}: {e}"
                            );
                        }
                        return;
                    }
                }
            }
            sleep(Duration::from_secs(5)).await;
        }
        if remake {
            if let Some(change) = before
                .rank
                .clone()
                .and_then(|r| lp_change(queue_type, r.clone(), r))
            {
                log::info!("MatchStats: remake {game_id} cost no LP");
                if let Err(e) = self.store.set_lp(game_id, &change) {
                    log::error!("MatchStats: could not save the rank change for {game_id}: {e}");
                }
            }
            return;
        }
        log::warn!("MatchStats: ranked stats did not change after game {game_id}");
    }

    /// Keeps the recorded games complete without anyone pressing Import: looks through match
    /// history when an account signs in to the client (games played while overseer was closed),
    /// a few minutes after each game (its timeline), and every half hour. Only asks the local
    /// client, so it costs nothing. Runs until `stop` is set.
    pub async fn auto_import(self: Arc<Self>, stop: Arc<AtomicBool>) {
        let mut last: Option<(String, Instant)> = None;
        while !stop.load(Ordering::SeqCst) {
            // fails while the client is closed: nothing to do then
            if let Ok(puuid) = self.puuid().await {
                let soon = self
                    .import_at
                    .lock()
                    .unwrap()
                    .is_some_and(|t| Instant::now() >= t);
                let timeline_due = {
                    let mut waiting = self.awaiting_timeline.lock().unwrap();
                    waiting.retain(|(_, at)| at.elapsed() < TIMELINE_FOR);
                    !waiting.is_empty()
                        && last
                            .as_ref()
                            .is_none_or(|(_, at)| at.elapsed() >= TIMELINE_EVERY)
                };
                let due = match &last {
                    Some((p, at)) => {
                        *p != puuid || at.elapsed() >= IMPORT_EVERY || soon || timeline_due
                    }
                    None => true,
                };
                if due {
                    *self.import_at.lock().unwrap() = None;
                    if let Err(e) = self.import_history().await {
                        log::warn!("MatchStats: automatic import: {e:#}");
                    }
                    if let Ok(missing) = self.store.without_timeline() {
                        self.awaiting_timeline
                            .lock()
                            .unwrap()
                            .retain(|(id, _)| missing.contains(id));
                    }
                    last = Some((puuid, Instant::now()));
                }
            }
            sleep(Duration::from_secs(30)).await;
        }
    }

    /// Adds the games in the client's match history that are not recorded yet. No LP for these.
    pub async fn import_history(&self) -> anyhow::Result<usize> {
        let _one_at_a_time = self.importing.lock().await;
        let puuid = self.puuid().await?;
        let mut ids = Vec::new();
        for page in 0..5 {
            let (beg, end) = (page * 20, page * 20 + 19);
            let list = self
                .api
                .get(&format!(
                    "/lol-match-history/v1/products/lol/current-summoner/matches?begIndex={beg}&endIndex={end}"
                ))
                .await?;
            let games = list
                .get("games")
                .and_then(|g| g.get("games"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            ids.extend(
                games
                    .iter()
                    .filter_map(|g| g.get("gameId").and_then(Value::as_i64)),
            );
            if games.len() < 20 {
                break;
            }
        }
        ids.dedup();

        let known = KnownPositions {
            by_riot_id: HashMap::new(),
            by_puuid: HashMap::new(),
        };
        // New games, then recorded games still missing their timeline.
        let mut todo: Vec<i64> = Vec::new();
        for id in ids {
            if !self.store.contains(id)? {
                todo.push(id);
            }
        }
        todo.extend(self.store.without_timeline()?);
        todo.dedup();

        let mut changed = 0;
        for id in todo {
            let game = match self
                .api
                .get(&format!("/lol-match-history/v1/games/{id}"))
                .await
            {
                Ok(g) => g,
                Err(e) => {
                    log::warn!("MatchStats: could not import game {id}: {e}");
                    continue;
                }
            };
            let timeline = self.timeline(id).await;
            let existing = self.store.source_of(id)?;
            if existing.is_some() && timeline.is_none() {
                continue;
            }
            // Games of another account than the one signed in are skipped.
            let Some(mut r) = record_from_game(&game, timeline.as_ref(), &puuid, &known, "history")
            else {
                continue;
            };
            if let Some(source) = existing {
                r.source = source;
            }
            self.store.upsert(&r)?;
            changed += 1;
        }
        log::info!("MatchStats: imported or completed {changed} games from match history");
        Ok(changed)
    }
}
