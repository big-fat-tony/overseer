//! Shows who is in champ select with you, with their rank and recent form.
//!
//! In ranked, the League client hides your teammates' names during champ select, but the Riot
//! Client's chat still lists the champ select room's members (`/chat/v5/participants`, whose
//! `cid` names the room). Their puuids then get their rank and match history from the League
//! client. The lobby is sent to the page as soon as the names are known, and again as each
//! player's stats come in.

use crate::application::features::auto_pick_ban::draft_pick_strategy::PickConditions;
use crate::application::features::lobby_reveal::board::{self, Board};
use crate::application::features::lobby_reveal::stats::{
    chat_line, pick_rank, summarize, Rank, Recent,
};
use crate::domain::gameflow::in_game;
use crate::domain::ports::LcuApiPort;
use futures_util::future::join_all;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

const PARTICIPANTS: &str = "/chat/v5/participants";
const REGION: &str = "/riotclient/region-locale";
const CURRENT_SUMMONER: &str = "/lol-summoner/v1/current-summoner";
const CONVERSATIONS: &str = "/lol-chat/v1/conversations";
const EVENT: &str = "lobby-reveal";
/// Games of match history to sum up per player.
const HISTORY_GAMES: u32 = 20;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    pub puuid: String,
    pub game_name: String,
    pub tag_line: String,
    pub is_me: bool,
    /// False until this player's rank and games are in.
    pub loaded: bool,
    pub rank: Option<Rank>,
    pub recent: Option<Recent>,
    /// What went wrong getting this player's stats, if something did.
    pub error: Option<String>,
    /// The position champ select gave them ("bottom", "utility", …), once known.
    pub position: Option<String>,
    /// False when the position is a best match, not shown by the client (ranked hides who
    /// is in which slot).
    pub position_sure: bool,
    /// What else the Riot Client's chat room lists for them (its nickname, its address), to
    /// find their slot by (see `predict::assign`).
    #[serde(skip)]
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lobby {
    /// Data Dragon / op.gg style region ("euw"), for the multi-search links.
    pub region: String,
    /// True while champ select is still on.
    pub active: bool,
    /// When the names were read (ms since the epoch).
    pub at: i64,
    pub players: Vec<Player>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A member of the champ select chat room: puuid, name, tag, and the other ids the room gives
/// them.
pub type Member = (String, String, String, Vec<String>);

/// The members of the champ select chat room, in the order the Riot Client lists them, each
/// once.
pub fn champ_select_members(participants: &Value) -> Vec<Member> {
    let mut seen = Vec::<String>::new();
    participants
        .get("participants")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|p| {
            p.get("cid")
                .and_then(Value::as_str)
                .is_some_and(|c| c.contains("champ-select"))
        })
        .filter_map(|p| {
            let puuid = p.get("puuid").and_then(Value::as_str)?.to_string();
            if puuid.is_empty() || seen.contains(&puuid) {
                return None;
            }
            seen.push(puuid.clone());
            let s = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            // the fields that could hold the alias or an obfuscated id: not the real ones,
            // nor those every member shares
            let mut ids = Vec::new();
            if let Some(o) = p.as_object() {
                for (k, v) in o {
                    let shared = [
                        "puuid",
                        "game_name",
                        "game_tag",
                        "cid",
                        "region",
                        "activePlatform",
                    ];
                    if !shared.contains(&k.as_str()) {
                        crate::application::features::lobby_reveal::predict::leaf_ids(v, &mut ids);
                    }
                }
            }
            // the name is no id; the puuid is, should the League client's room list it next to
            // an obfuscated one
            let name = s("game_name").to_lowercase();
            ids.retain(|id| *id != name);
            ids.push(puuid.to_lowercase());
            Some((puuid, s("game_name"), s("game_tag"), ids))
        })
        .collect()
}

/// A lobby older than this is from another champ select.
const FRESH_MS: i64 = 15 * 60 * 1000;

impl crate::domain::ports::AllyPredictionPort for LobbyRevealService {
    fn predict(
        &self,
        session: &crate::domain::champ_select::models::ChampSelectSessionPayload,
        taken: &std::collections::HashSet<i32>,
    ) -> Vec<crate::application::features::auto_pick_ban::ban_pick_request::Ally> {
        use crate::application::features::lobby_reveal::predict::{predict, Cell};
        let Some(lobby) = self.current() else {
            return Vec::new();
        };
        if !lobby.active || now_ms() - lobby.at > FRESH_MS {
            return Vec::new();
        }
        let cells: Vec<Cell> = session
            .myTeam
            .iter()
            .filter(|p| {
                p.cellId != session.localPlayerCellId
                    && p.championId == 0
                    && p.championPickIntent == 0
            })
            .map(|p| Cell {
                position: p
                    .assignedPosition
                    .clone()
                    .unwrap_or_default()
                    .to_lowercase(),
                puuid: p.puuid.clone(),
            })
            .collect();
        predict(&lobby, &cells, taken)
    }

    fn support_history(
        &self,
        session: &crate::domain::champ_select::models::ChampSelectSessionPayload,
    ) -> Vec<(i32, u32)> {
        use crate::application::features::lobby_reveal::predict::{history, Cell};
        let Some(lobby) = self.current() else {
            return Vec::new();
        };
        if !lobby.active || now_ms() - lobby.at > FRESH_MS {
            return Vec::new();
        }
        let Some(support) = session.myTeam.iter().find(|p| {
            p.cellId != session.localPlayerCellId
                && p.assignedPosition
                    .as_deref()
                    .is_some_and(|a| a.eq_ignore_ascii_case("utility"))
        }) else {
            return Vec::new();
        };
        history(
            &lobby,
            &Cell {
                position: "utility".into(),
                puuid: support.puuid.clone(),
            },
        )
    }
}

pub struct LobbyRevealService {
    app: AppHandle,
    lcu: Arc<dyn LcuApiPort>,
    riot_client: Arc<dyn LcuApiPort>,
    lobby: Mutex<Option<Lobby>>,
    in_champ_select: AtomicBool,
    /// The last gameflow phase seen.
    phase: Mutex<String>,
    /// Bumped for every champ select, so a slow lookup from the last one is dropped.
    generation: AtomicU64,
    post_to_chat: AtomicBool,
    /// Says when nothing may be written in chat (the pick list order is forced).
    pick_conditions: OnceLock<Arc<PickConditions>>,
    /// The League client's champ select chat room, one entry per member: the ids it lists
    /// for them, to tie a slot's obfuscated ids to its alias.
    room: Mutex<Vec<Vec<String>>>,
    /// The last champ select session, trimmed for the page.
    board: Mutex<Option<Board>>,
}

impl LobbyRevealService {
    pub fn new(
        app: AppHandle,
        lcu: Arc<dyn LcuApiPort>,
        riot_client: Arc<dyn LcuApiPort>,
    ) -> Arc<Self> {
        Arc::new(Self {
            app,
            lcu,
            riot_client,
            lobby: Mutex::new(None),
            in_champ_select: AtomicBool::new(false),
            phase: Mutex::new(String::new()),
            generation: AtomicU64::new(0),
            post_to_chat: AtomicBool::new(false),
            pick_conditions: OnceLock::new(),
            room: Mutex::new(Vec::new()),
            board: Mutex::new(None),
        })
    }

    pub fn attach(&self, conditions: Arc<PickConditions>) {
        let _ = self.pick_conditions.set(conditions);
    }

    fn may_write_in_chat(&self) -> bool {
        self.post_to_chat.load(Ordering::SeqCst)
            && self.pick_conditions.get().is_none_or(|c| c.chat_allowed())
    }

    pub fn set_post_to_chat(&self, on: bool) {
        self.post_to_chat.store(on, Ordering::SeqCst);
    }

    pub fn current(&self) -> Option<Lobby> {
        self.lobby.lock().unwrap().clone()
    }

    /// The last champ select session as the page shows it, if any.
    pub fn board(&self) -> Option<Board> {
        self.board.lock().unwrap().clone()
    }

    fn set_board(&self, f: impl FnOnce(&mut Option<Board>)) {
        let mut slot = self.board.lock().unwrap();
        let had = slot.is_some();
        f(&mut slot);
        if had || slot.is_some() {
            let _ = self.app.emit(board::EVENT, slot.as_ref());
        }
    }

    fn publish(&self, generation: u64, f: impl FnOnce(&mut Lobby)) {
        if self.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        let mut slot = self.lobby.lock().unwrap();
        if let Some(lobby) = slot.as_mut() {
            f(lobby);
            let _ = self.app.emit(EVENT, &*lobby);
        }
    }

    /// Called with every gameflow session update.
    pub fn on_gameflow_session(self: &Arc<Self>, session: &Value) {
        let phase = session.get("phase").and_then(Value::as_str).unwrap_or("");
        let changed = {
            let mut last = self.phase.lock().unwrap();
            let changed = *last != phase;
            *last = phase.to_string();
            changed
        };
        if changed {
            self.set_board(|b| *b = b.take().and_then(|b| b.in_phase(phase)));
        }
        let now = phase == "ChampSelect";
        let was = self.in_champ_select.swap(now, Ordering::SeqCst);
        if now && !was {
            self.reveal();
        } else if was && !now {
            let generation = self.generation.load(Ordering::SeqCst);
            self.publish(generation, |l| l.active = false);
        }
    }

    /// Each open teammate's likely champion, from the revealed lobby; none when it's stale.
    fn fill_likely(&self, board: &mut Board, session: &Value) {
        use crate::application::features::lobby_reveal::board::LikelyPick;
        use crate::application::features::lobby_reveal::predict::{likely, Cell};
        let Some(lobby) = self.current() else { return };
        if !lobby.active || now_ms() - lobby.at > FRESH_MS {
            return;
        }
        let puuid_of = |cell: i64| {
            session
                .get("myTeam")
                .and_then(Value::as_array)
                .and_then(|t| {
                    t.iter()
                        .find(|p| p.get("cellId").and_then(Value::as_i64) == Some(cell))
                })
                .and_then(|p| p.get("puuid").and_then(Value::as_str))
                .unwrap_or("")
                .to_string()
        };
        let cells: Vec<(i64, Cell)> = board
            .open_ally_cells()
            .into_iter()
            .filter(|c| !c.assigned_position.is_empty())
            .map(|c| {
                (
                    c.cell_id,
                    Cell {
                        position: c.assigned_position.clone(),
                        puuid: puuid_of(c.cell_id),
                    },
                )
            })
            .collect();
        let plain: Vec<Cell> = cells.iter().map(|(_, c)| c.clone()).collect();
        for l in likely(&lobby, &plain, &board.taken()) {
            let Some((cell_id, _)) = cells.iter().find(|(_, c)| c.position == l.position) else {
                continue;
            };
            if let Some(c) = board.my_team.iter_mut().find(|c| c.cell_id == *cell_id) {
                c.likely = Some(LikelyPick {
                    champion_id: l.champion_id as i64,
                    games: l.games,
                    of: l.of,
                });
            }
        }
    }

    /// Called with every champ select session: works out which revealed player is in which
    /// slot, so the page can show the position each one got.
    pub fn on_champ_select(&self, session: &Value) {
        if let Some(mut b) = Board::from_session(session, now_ms()) {
            self.fill_likely(&mut b, session);
            // a last update can come in after the game started: that board is locked in already.
            // (A new champ select's first one comes in before its phase does.)
            let phase = self.phase.lock().unwrap().clone();
            if in_game(&phase) {
                b.locked_in = true;
                b.active = false;
            }
            self.set_board(|slot| *slot = Some(b));
        }
        use crate::application::features::lobby_reveal::predict::{assign, Slot};
        let slots: Vec<Slot> = session
            .get("myTeam")
            .and_then(Value::as_array)
            .map(|team| {
                team.iter()
                    .map(|p| {
                        let num = |k: &str| p.get(k).and_then(Value::as_i64).unwrap_or(0);
                        let champion = match num("championId") {
                            0 => num("championPickIntent"),
                            c => c,
                        };
                        Slot {
                            position: p
                                .get("assignedPosition")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_lowercase(),
                            puuid: p
                                .get("puuid")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            champion_id: champion as i32,
                            ids: self.slot_ids(p),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        if slots.iter().all(|s| s.position.is_empty()) {
            return;
        }
        let generation = self.generation.load(Ordering::SeqCst);
        let Some(lobby) = self.current() else { return };
        let found = assign(&lobby, &slots);
        let changed = lobby.players.iter().any(|p| {
            let now = found.get(&p.puuid).cloned();
            (p.position.clone(), p.position_sure)
                != now.map_or((None, false), |(pos, sure)| (Some(pos), sure))
        });
        if changed {
            self.publish(generation, |l| {
                for p in &mut l.players {
                    let now = found.get(&p.puuid).cloned();
                    p.position = now.as_ref().map(|(pos, _)| pos.clone());
                    p.position_sure = now.is_some_and(|(_, sure)| sure);
                }
            });
        }
    }

    /// A slot's obfuscated ids and alias, and everything the champ select chat room lists for
    /// the member with one of those ids.
    fn slot_ids(&self, cell: &Value) -> Vec<String> {
        use crate::application::features::lobby_reveal::predict::leaf_ids;
        let mut ids = Vec::new();
        for k in ["obfuscatedPuuid", "obfuscatedSummonerId", "playerAlias"] {
            if let Some(v) = cell.get(k) {
                leaf_ids(v, &mut ids);
            }
        }
        if ids.is_empty() {
            return ids;
        }
        let room = self.room.lock().unwrap();
        let mut more = Vec::new();
        for member in room.iter() {
            if member.iter().any(|m| ids.contains(m)) {
                more.extend(member.iter().cloned());
            }
        }
        ids.extend(more);
        ids
    }

    /// Reads the League client's champ select chat room members.
    async fn read_room(&self) {
        let Ok(conversations) = self.lcu.get(CONVERSATIONS).await else {
            return;
        };
        let Some(id) = conversations.as_array().and_then(|cs| {
            cs.iter()
                .find(|c| c.get("type").and_then(Value::as_str) == Some("championSelect"))
                .and_then(|c| c.get("id").and_then(Value::as_str))
                .map(str::to_string)
        }) else {
            return;
        };
        // the members, and the messages: "joined" notices name each member by their
        // obfuscated id and perhaps their real one; nobody has to type
        let mut entries = Vec::new();
        for sub in ["participants", "messages"] {
            match self.lcu.get(&format!("{CONVERSATIONS}/{id}/{sub}")).await {
                Ok(Value::Array(a)) => entries.extend(a),
                Ok(_) => {}
                Err(e) => log::warn!("LobbyReveal: couldn't read the room's {sub}: {e}"),
            }
        }
        let room: Vec<Vec<String>> = entries
            .iter()
            .map(|m| {
                let mut ids = Vec::new();
                crate::application::features::lobby_reveal::predict::leaf_ids(m, &mut ids);
                ids
            })
            .collect();
        log::info!(
            "LobbyReveal: champ select chat room has {} members",
            room.len()
        );
        *self.room.lock().unwrap() = room;
    }

    /// Looks the lobby up again (from the page, or when champ select starts).
    pub fn reveal(self: &Arc<Self>) {
        self.room.lock().unwrap().clear();
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let me = self.clone();
        tauri::async_runtime::spawn(async move { me.run(generation).await });
    }

    /// Saves the raw answers of every endpoint that might link a hidden champ select slot
    /// to a player, to `logs/champ-select-ids-<ms>.json` in the app's data folder.
    async fn capture_ids(&self) {
        use tauri::Manager;
        let mut out = serde_json::Map::new();
        let mut put = |k: String, v: anyhow::Result<Value>| {
            out.insert(k, v.unwrap_or_else(|e| json!({ "error": e.to_string() })));
        };
        put(
            "session".into(),
            self.lcu.get("/lol-champ-select/v1/session").await,
        );
        for cell in 0..10 {
            let path = format!("/lol-champ-select/v1/summoners/{cell}");
            put(path.clone(), self.lcu.get(&path).await);
        }
        put(
            "riot /chat/v5/participants".into(),
            self.riot_client.get(PARTICIPANTS).await,
        );
        let conversations = self.lcu.get(CONVERSATIONS).await;
        let room = conversations.as_ref().ok().and_then(|c| {
            c.as_array()?
                .iter()
                .find(|c| c.get("type").and_then(Value::as_str) == Some("championSelect"))
                .and_then(|c| c.get("id").and_then(Value::as_str))
                .map(str::to_string)
        });
        put(CONVERSATIONS.into(), conversations);
        if let Some(id) = room {
            for sub in ["participants", "messages"] {
                let path = format!("{CONVERSATIONS}/{id}/{sub}");
                put(path.clone(), self.lcu.get(&path).await);
            }
        }
        let Ok(dir) = self.app.path().app_data_dir() else {
            return;
        };
        let file = dir
            .join("logs")
            .join(format!("champ-select-ids-{}.json", now_ms()));
        match serde_json::to_vec_pretty(&Value::Object(out)) {
            Ok(bytes) => match std::fs::write(&file, bytes) {
                Ok(()) => log::info!("LobbyReveal: saved champ select ids to {}", file.display()),
                Err(e) => log::warn!("LobbyReveal: couldn't save champ select ids: {e}"),
            },
            Err(e) => log::warn!("LobbyReveal: couldn't save champ select ids: {e}"),
        }
    }

    /// The champ select room's members. The room fills in over the first seconds of champ
    /// select, so wait until it has stopped growing (or is full).
    async fn members(&self, generation: u64) -> anyhow::Result<Vec<Member>> {
        let mut last = Vec::new();
        for attempt in 0..12 {
            if self.generation.load(Ordering::SeqCst) != generation {
                return Ok(last);
            }
            let members = champ_select_members(&self.riot_client.get(PARTICIPANTS).await?);
            let settled = !members.is_empty() && members.len() == last.len();
            last = members;
            if last.len() >= 5 || settled {
                break;
            }
            if attempt < 11 {
                tokio::time::sleep(Duration::from_millis(1500)).await;
            }
        }
        Ok(last)
    }

    async fn run(self: Arc<Self>, generation: u64) {
        let members = match self.members(generation).await {
            Ok(m) => m,
            Err(e) => {
                log::warn!("LobbyReveal: couldn't read the Riot Client's chat: {e}");
                Vec::new()
            }
        };
        let region = self
            .lcu
            .get(REGION)
            .await
            .ok()
            .and_then(|r| {
                r.get("webRegion")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_default();
        let my_puuid = self
            .lcu
            .get(CURRENT_SUMMONER)
            .await
            .ok()
            .and_then(|s| s.get("puuid").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default();

        if self.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        log::info!("LobbyReveal: {} players in champ select", members.len());
        {
            // Finding out how the client ties slot aliases ("Gromp") to players: keep what
            // the endpoints that could know say, once per champ select.
            let me = self.clone();
            tauri::async_runtime::spawn(async move { me.capture_ids().await });
        }
        self.read_room().await;
        {
            let lobby = Lobby {
                region,
                active: self.in_champ_select.load(Ordering::SeqCst),
                at: now_ms(),
                players: members
                    .iter()
                    .map(|(puuid, name, tag, ids)| Player {
                        puuid: puuid.clone(),
                        game_name: name.clone(),
                        tag_line: tag.clone(),
                        is_me: *puuid == my_puuid,
                        loaded: false,
                        rank: None,
                        recent: None,
                        error: None,
                        position: None,
                        position_sure: false,
                        ids: ids.clone(),
                    })
                    .collect(),
            };
            let _ = self.app.emit(EVENT, &lobby);
            *self.lobby.lock().unwrap() = Some(lobby);
        }

        let lookups = members.iter().map(|(puuid, _, _, _)| {
            let me = self.clone();
            async move {
                let (rank, recent, error) = me.stats(puuid).await;
                me.publish(generation, |l| {
                    if let Some(p) = l.players.iter_mut().find(|p| &p.puuid == puuid) {
                        p.loaded = true;
                        p.rank = rank;
                        p.recent = recent;
                        p.error = error;
                    }
                });
            }
        });
        join_all(lookups).await;

        if self.may_write_in_chat() {
            if let Some(lobby) = self.current() {
                if self.generation.load(Ordering::SeqCst) == generation && lobby.active {
                    self.post(&lobby).await;
                }
            }
        }
    }

    async fn stats(&self, puuid: &str) -> (Option<Rank>, Option<Recent>, Option<String>) {
        let ranked_path = format!("/lol-ranked/v1/ranked-stats/{puuid}");
        let history_path = format!(
            "/lol-match-history/v1/products/lol/{puuid}/matches?begIndex=0&endIndex={}",
            HISTORY_GAMES - 1
        );
        let (ranked, history) =
            tokio::join!(self.lcu.get(&ranked_path), self.lcu.get(&history_path));
        let mut errors = Vec::new();
        let rank = match ranked {
            Ok(r) => pick_rank(&r),
            Err(e) => {
                errors.push(format!("rank: {e}"));
                None
            }
        };
        let recent = match history {
            Ok(h) => Some(summarize(&h)),
            Err(e) => {
                errors.push(format!("match history: {e}"));
                None
            }
        };
        if !errors.is_empty() {
            log::warn!("LobbyReveal: {puuid}: {}", errors.join("; "));
        }
        (
            rank,
            recent,
            (!errors.is_empty()).then(|| errors.join("; ")),
        )
    }

    /// Writes a line per player into the champ select chat, as "celebration" messages: the
    /// client shows those as local notices rather than sending them to the room.
    async fn post(&self, lobby: &Lobby) {
        let Ok(conversations) = self.lcu.get(CONVERSATIONS).await else {
            return;
        };
        let Some(id) = conversations.as_array().and_then(|cs| {
            cs.iter()
                .find(|c| c.get("type").and_then(Value::as_str) == Some("championSelect"))
                .and_then(|c| c.get("id").and_then(Value::as_str))
        }) else {
            log::info!("LobbyReveal: no champ select chat to write in");
            return;
        };
        let path = format!("{CONVERSATIONS}/{id}/messages");
        for p in &lobby.players {
            if !self.may_write_in_chat() {
                return;
            }
            let body = json!({
                "body": chat_line(&p.game_name, p.rank.as_ref(), p.recent.as_ref()),
                "type": "celebration",
            });
            if let Err(e) = self.lcu.post(&path, Some(&body)).await {
                log::warn!("LobbyReveal: couldn't write to the champ select chat: {e}");
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_the_champ_select_room_once_each() {
        let participants = json!({ "participants": [
            { "cid": "abc@champ-select.eu1.pvp.net", "puuid": "p1", "game_name": "Elmo Bot", "game_tag": "EUW",
              "name": "Gromp", "pid": "p1@eu1.pvp.net", "region": "eu1", "muted": false },
            { "cid": "abc@champ-select.eu1.pvp.net", "puuid": "p2", "game_name": "Preaches", "game_tag": "EUW" },
            { "cid": "abc@champ-select.eu1.pvp.net", "puuid": "p1", "game_name": "Elmo Bot", "game_tag": "EUW" },
            { "cid": "x@eu1.pvp.net", "puuid": "p3", "game_name": "Friend", "game_tag": "1" },
            { "cid": "abc@champ-select.eu1.pvp.net", "puuid": "", "game_name": "?", "game_tag": "" }
        ]});
        assert_eq!(
            champ_select_members(&participants),
            vec![
                (
                    "p1".into(),
                    "Elmo Bot".into(),
                    "EUW".into(),
                    // the nickname, the address and the puuid
                    vec!["gromp".into(), "p1@eu1.pvp.net".into(), "p1".into()]
                ),
                (
                    "p2".into(),
                    "Preaches".into(),
                    "EUW".into(),
                    vec!["p2".into()]
                ),
            ]
        );
        assert!(champ_select_members(&json!({})).is_empty());
    }
}
