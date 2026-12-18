//! Logs every player's scoreboard once a second during a game, as `players-<day>.jsonl`, one
//! line each time something changed. It's there to learn what the Live Client API shows of the
//! enemy under fog of war: whether an enemy's creep score, items and level update live, only
//! while they're seen, or in steps (an enemy jungler's CS jumping would mean he was just seen).

use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::adapters::outbound::live_client_api::LiveClientApi;
use crate::domain::log_entry::LogEntry;
use crate::domain::ports::LogPublisherPort;

/// The part of each player's entry worth comparing: who, and what the scoreboard shows.
pub fn snapshot(players: &[Value]) -> Vec<Value> {
    players
        .iter()
        .map(|p| {
            let s = p.get("scores").cloned().unwrap_or(Value::Null);
            let items: Vec<i64> = p
                .get("items")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|i| i.get("itemID").and_then(Value::as_i64))
                        .collect()
                })
                .unwrap_or_default();
            json!({
                "champion": p.get("championName"),
                "team": p.get("team"),
                "position": p.get("position"),
                "level": p.get("level"),
                "cs": s.get("creepScore"),
                "k": s.get("kills"),
                "d": s.get("deaths"),
                "a": s.get("assists"),
                "ward": s.get("wardScore"),
                "items": items,
                "dead": p.get("isDead"),
                "respawn": p.get("respawnTimer"),
            })
        })
        .collect()
}

/// Polls while `generation` stays `mine`; a disable bumps it, which ends the loop.
pub async fn run(log_pub: Arc<dyn LogPublisherPort>, generation: Arc<AtomicU64>, mine: u64) {
    let live = LiveClientApi::new();
    let mut last: Option<Vec<Value>> = None;
    while generation.load(Ordering::SeqCst) == mine {
        match live.player_list().await {
            Ok(list) if !list.is_empty() => {
                let now = snapshot(&list);
                if last.as_ref() != Some(&now) {
                    let time = live.game_time().await.ok();
                    log_pub.publish(LogEntry::new(
                        "players",
                        json!({ "gameTime": time, "players": now }),
                    ));
                    last = Some(now);
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            // no game: look again now and then, and start the next game afresh
            _ => {
                last = None;
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_scoreboard_fields() {
        let p = json!([{
            "championName": "Lee Sin", "team": "CHAOS", "position": "JUNGLE", "level": 3,
            "isDead": false, "respawnTimer": 0.0, "riotId": "x#1", "skinID": 2,
            "scores": { "creepScore": 16, "kills": 0, "deaths": 0, "assists": 0, "wardScore": 0.0 },
            "items": [{ "itemID": 1102, "price": 450 }]
        }]);
        let s = snapshot(p.as_array().unwrap());
        assert_eq!(s[0]["cs"], 16);
        assert_eq!(s[0]["items"], json!([1102]));
        assert_eq!(s[0]["champion"], "Lee Sin");
        assert!(s[0].get("riotId").is_none());
    }
}
