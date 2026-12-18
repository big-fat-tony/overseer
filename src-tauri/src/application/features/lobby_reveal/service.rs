//! Shows who is in champ select with you, with their rank and recent form.
//!
//! In ranked, the League client hides your teammates' names during champ select, but the Riot
//! Client's chat still lists the champ select room's members (`/chat/v5/participants`, whose
//! `cid` names the room). Their puuids then get their rank and match history from the League
//! client. The lobby is sent to the page as soon as the names are known, and again as each
//! player's stats come in.

use crate::application::features::lobby_reveal::stats::{
    chat_line, pick_rank, summarize, Rank, Recent,
};
use crate::domain::ports::LcuApiPort;
use futures_util::future::join_all;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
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

/// The members of the champ select chat room, in the order the Riot Client lists them, each
/// once.
pub fn champ_select_members(participants: &Value) -> Vec<(String, String, String)> {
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
            Some((puuid, s("game_name"), s("game_tag")))
        })
        .collect()
}

pub struct LobbyRevealService {
    app: AppHandle,
    lcu: Arc<dyn LcuApiPort>,
    riot_client: Arc<dyn LcuApiPort>,
    lobby: Mutex<Option<Lobby>>,
    in_champ_select: AtomicBool,
    /// Bumped for every champ select, so a slow lookup from the last one is dropped.
    generation: AtomicU64,
    post_to_chat: AtomicBool,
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
            generation: AtomicU64::new(0),
            post_to_chat: AtomicBool::new(false),
        })
    }

    pub fn set_post_to_chat(&self, on: bool) {
        self.post_to_chat.store(on, Ordering::SeqCst);
    }

    pub fn current(&self) -> Option<Lobby> {
        self.lobby.lock().unwrap().clone()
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
        let now = phase == "ChampSelect";
        let was = self.in_champ_select.swap(now, Ordering::SeqCst);
        if now && !was {
            self.reveal();
        } else if was && !now {
            let generation = self.generation.load(Ordering::SeqCst);
            self.publish(generation, |l| l.active = false);
        }
    }

    /// Looks the lobby up again (from the page, or when champ select starts).
    pub fn reveal(self: &Arc<Self>) {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let me = self.clone();
        tauri::async_runtime::spawn(async move { me.run(generation).await });
    }

    /// The champ select room's members. The room fills in over the first seconds of champ
    /// select, so wait until it has stopped growing (or is full).
    async fn members(&self, generation: u64) -> anyhow::Result<Vec<(String, String, String)>> {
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
            let lobby = Lobby {
                region,
                active: self.in_champ_select.load(Ordering::SeqCst),
                at: now_ms(),
                players: members
                    .iter()
                    .map(|(puuid, name, tag)| Player {
                        puuid: puuid.clone(),
                        game_name: name.clone(),
                        tag_line: tag.clone(),
                        is_me: *puuid == my_puuid,
                        loaded: false,
                        rank: None,
                        recent: None,
                        error: None,
                    })
                    .collect(),
            };
            let _ = self.app.emit(EVENT, &lobby);
            *self.lobby.lock().unwrap() = Some(lobby);
        }

        let lookups = members.iter().map(|(puuid, _, _)| {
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

        if self.post_to_chat.load(Ordering::SeqCst) {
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
            { "cid": "abc@champ-select.eu1.pvp.net", "puuid": "p1", "game_name": "Elmo Bot", "game_tag": "EUW" },
            { "cid": "abc@champ-select.eu1.pvp.net", "puuid": "p2", "game_name": "Preaches", "game_tag": "EUW" },
            { "cid": "abc@champ-select.eu1.pvp.net", "puuid": "p1", "game_name": "Elmo Bot", "game_tag": "EUW" },
            { "cid": "x@eu1.pvp.net", "puuid": "p3", "game_name": "Friend", "game_tag": "1" },
            { "cid": "abc@champ-select.eu1.pvp.net", "puuid": "", "game_name": "?", "game_tag": "" }
        ]});
        assert_eq!(
            champ_select_members(&participants),
            vec![
                ("p1".into(), "Elmo Bot".into(), "EUW".into()),
                ("p2".into(), "Preaches".into(), "EUW".into()),
            ]
        );
        assert!(champ_select_members(&json!({})).is_empty());
    }
}
