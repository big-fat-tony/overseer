//! Notices when the signed-in account dodges champ select and keeps a list of its dodges, per
//! account, in the settings store. Riot's penalty for a dodge depends on the dodges before it,
//! so the page works out the current level and when it drops from this list (see
//! `src/lib/dodge/penalty.js`).

use crate::domain::ports::LcuApiPort;
use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Wry;
use tauri_plugin_store::Store;
use tokio::time::{sleep, Duration};

const KEY: &str = "dodgeTimer.accounts";
const CURRENT_SUMMONER: &str = "/lol-summoner/v1/current-summoner";
const SEARCH_STATE: &str = "/lol-lobby/v2/lobby/matchmaking/search-state";
/// Older dodges no longer change the penalty; keep a week for the list.
const KEEP_MS: i64 = 7 * 24 * 3600 * 1000;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The dodge the gameflow session reports, if there is one: whether the player's own party
/// dodged, who dodged (summoner ids, may be empty) and the queue.
#[derive(Debug, PartialEq)]
pub struct DodgeSeen {
    pub dodger_ids: Vec<i64>,
    pub queue_id: i64,
    pub game_id: i64,
}

pub fn party_dodge(session: &Value) -> Option<DodgeSeen> {
    let dodge = session.get("gameDodge")?;
    if dodge.get("state").and_then(Value::as_str) != Some("PartyDodged") {
        return None;
    }
    let data = session.get("gameData");
    Some(DodgeSeen {
        dodger_ids: dodge
            .get("dodgeIds")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default(),
        queue_id: data
            .and_then(|d| d.pointer("/queue/id"))
            .and_then(Value::as_i64)
            .unwrap_or(0),
        game_id: data
            .and_then(|d| d.get("gameId"))
            .and_then(Value::as_i64)
            .unwrap_or(0),
    })
}

/// Whether the account `summoner_id` is the one that dodged. When the client doesn't say who
/// did, a party dodge is taken to be the player's own.
pub fn is_mine(seen: &DodgeSeen, summoner_id: i64) -> bool {
    seen.dodger_ids.is_empty() || seen.dodger_ids.contains(&summoner_id)
}

/// Seconds left on a queue lockout, from the lobby's matchmaking search state.
pub fn lockout_left_s(search_state: &Value) -> Option<f64> {
    search_state
        .get("errors")?
        .as_array()?
        .iter()
        .filter_map(|e| e.get("penaltyTimeRemaining").and_then(Value::as_f64))
        .find(|s| *s > 0.0)
}

/// Adds a dodge to an account in the stored map, dropping those older than a week.
pub fn add_dodge(
    accounts: &mut Map<String, Value>,
    puuid: &str,
    name: &str,
    dodge: Value,
    now: i64,
) {
    let entry = accounts
        .entry(puuid.to_string())
        .or_insert_with(|| json!({ "name": name, "dodges": [] }));
    if !name.is_empty() {
        entry["name"] = json!(name);
    }
    let mut dodges: Vec<Value> = entry
        .get("dodges")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    dodges.push(dodge);
    dodges.retain(|d| d.get("at").and_then(Value::as_i64).unwrap_or(0) > now - KEEP_MS);
    dodges.sort_by_key(|d| d.get("at").and_then(Value::as_i64).unwrap_or(0));
    entry["dodges"] = Value::Array(dodges);
}

/// Removes the dodge at `at` ms from an account; true if there was one.
pub fn remove_dodge(accounts: &mut Map<String, Value>, puuid: &str, at: i64) -> bool {
    let Some(dodges) = accounts
        .get_mut(puuid)
        .and_then(|a| a.get_mut("dodges"))
        .and_then(Value::as_array_mut)
    else {
        return false;
    };
    let before = dodges.len();
    dodges.retain(|d| d.get("at").and_then(Value::as_i64) != Some(at));
    dodges.len() != before
}

#[derive(Clone, serde::Serialize)]
pub struct Account {
    pub puuid: String,
    pub name: String,
}

pub struct DodgeTimerService {
    api: Arc<dyn LcuApiPort>,
    store: Arc<Store<Wry>>,
    /// The dodge last handled; the session keeps reporting it for a while.
    handled: Mutex<Option<(i64, Vec<i64>)>>,
    write: Mutex<()>,
}

impl DodgeTimerService {
    pub fn new(api: Arc<dyn LcuApiPort>, store: Arc<Store<Wry>>) -> Arc<Self> {
        Arc::new(Self {
            api,
            store,
            handled: Mutex::new(None),
            write: Mutex::new(()),
        })
    }

    pub fn accounts(&self) -> Value {
        self.store.get(KEY).unwrap_or_else(|| json!({}))
    }

    fn change(&self, f: impl FnOnce(&mut Map<String, Value>) -> bool) -> bool {
        let _w = self.write.lock().unwrap();
        let mut accounts = match self.store.get(KEY) {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        let changed = f(&mut accounts);
        if changed {
            self.store.set(KEY, Value::Object(accounts));
        }
        changed
    }

    /// The account signed in to the client, if it is open.
    pub async fn current(&self) -> Option<(Account, i64)> {
        let me = self.api.get(CURRENT_SUMMONER).await.ok()?;
        let puuid = me.get("puuid").and_then(Value::as_str)?.to_string();
        let name = match (
            me.get("gameName").and_then(Value::as_str),
            me.get("tagLine").and_then(Value::as_str),
        ) {
            (Some(n), Some(t)) if !n.is_empty() => format!("{n}#{t}"),
            _ => me
                .get("displayName")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        };
        let id = me.get("summonerId").and_then(Value::as_i64).unwrap_or(0);
        Some((Account { puuid, name }, id))
    }

    /// A dodge the player marks by hand, for one overseer missed (the client closed during
    /// champ select, say).
    pub fn add(&self, account: &Account, queue_id: i64) {
        let now = now_ms();
        self.change(|m| {
            add_dodge(
                m,
                &account.puuid,
                &account.name,
                json!({ "at": now, "queueId": queue_id, "manual": true }),
                now,
            );
            true
        });
    }

    pub fn remove(&self, puuid: &str, at: i64) -> bool {
        self.change(|m| remove_dodge(m, puuid, at))
    }

    /// Called with every gameflow session update.
    pub fn on_gameflow_session(self: &Arc<Self>, session: &Value) {
        let Some(seen) = party_dodge(session) else {
            *self.handled.lock().unwrap() = None;
            return;
        };
        {
            let key = (seen.game_id, seen.dodger_ids.clone());
            let mut handled = self.handled.lock().unwrap();
            if handled.as_ref() == Some(&key) {
                return;
            }
            *handled = Some(key);
        }
        let me = self.clone();
        tokio::spawn(async move { me.record(seen).await });
    }

    async fn record(self: Arc<Self>, seen: DodgeSeen) {
        let Some((account, summoner_id)) = self.current().await else {
            log::warn!("DodgeTimer: a dodge, but no current account");
            return;
        };
        if !is_mine(&seen, summoner_id) {
            log::info!("DodgeTimer: a party member dodged, not {}", account.name);
            return;
        }
        let at = now_ms();
        log::info!(
            "DodgeTimer: {} dodged (queue {})",
            account.name,
            seen.queue_id
        );
        self.change(|m| {
            add_dodge(
                m,
                &account.puuid,
                &account.name,
                json!({ "at": at, "queueId": seen.queue_id }),
                at,
            );
            true
        });

        // The client says how long the lockout is once the lobby is back; keep that, as a
        // check on the penalty worked out from the rules.
        for _ in 0..10 {
            sleep(Duration::from_secs(3)).await;
            let Ok(state) = self.api.get(SEARCH_STATE).await else {
                continue;
            };
            if let Some(left) = lockout_left_s(&state) {
                let lockout = (left + (now_ms() - at) as f64 / 1000.0).round() as i64;
                log::info!("DodgeTimer: client reports a {lockout} s lockout");
                self.change(|m| {
                    let Some(d) = m
                        .get_mut(&account.puuid)
                        .and_then(|a| a.get_mut("dodges"))
                        .and_then(Value::as_array_mut)
                        .and_then(|ds| {
                            ds.iter_mut()
                                .find(|d| d.get("at").and_then(Value::as_i64) == Some(at))
                        })
                    else {
                        return false;
                    };
                    d["lockoutS"] = json!(lockout);
                    true
                });
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(state: &str, ids: Value) -> Value {
        json!({
            "phase": "Lobby",
            "gameData": { "gameId": 77, "queue": { "id": 420 } },
            "gameDodge": { "dodgeIds": ids, "phase": "Started", "state": state }
        })
    }

    #[test]
    fn sees_only_party_dodges() {
        let seen = party_dodge(&session("PartyDodged", json!([11]))).unwrap();
        assert_eq!(
            seen,
            DodgeSeen {
                dodger_ids: vec![11],
                queue_id: 420,
                game_id: 77
            }
        );
        assert!(is_mine(&seen, 11));
        assert!(!is_mine(&seen, 12));
        assert!(party_dodge(&session("StrangerDodged", json!([5]))).is_none());
        assert!(party_dodge(&session("Invalid", json!([]))).is_none());
        assert!(party_dodge(&json!({ "phase": "Lobby" })).is_none());
        let unnamed = party_dodge(&session("PartyDodged", json!([]))).unwrap();
        assert!(is_mine(&unnamed, 11));
    }

    #[test]
    fn reads_the_lockout_left() {
        let state =
            json!({ "errors": [{ "errorType": "QUEUE_DODGER", "penaltyTimeRemaining": 352.5 }] });
        assert_eq!(lockout_left_s(&state), Some(352.5));
        assert_eq!(lockout_left_s(&json!({ "errors": [] })), None);
        assert_eq!(lockout_left_s(&json!({})), None);
    }

    #[test]
    fn keeps_a_week_of_dodges_per_account() {
        let day = 24 * 3600 * 1000;
        let now = 100 * day;
        let mut m = Map::new();
        add_dodge(
            &mut m,
            "p",
            "A#1",
            json!({ "at": now - 8 * day }),
            now - 8 * day,
        );
        add_dodge(&mut m, "p", "A#1", json!({ "at": now - day }), now);
        add_dodge(&mut m, "p", "", json!({ "at": now - 2 * day }), now);
        add_dodge(&mut m, "q", "B#2", json!({ "at": now }), now);
        let ats: Vec<i64> = m["p"]["dodges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["at"].as_i64().unwrap())
            .collect();
        assert_eq!(ats, vec![now - 2 * day, now - day]);
        assert_eq!(m["p"]["name"], "A#1");
        assert!(remove_dodge(&mut m, "p", now - day));
        assert!(!remove_dodge(&mut m, "p", now - day));
        assert!(!remove_dodge(&mut m, "x", 0));
        assert_eq!(m["q"]["dodges"].as_array().unwrap().len(), 1);
    }
}
