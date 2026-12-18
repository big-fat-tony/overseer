//! Asks the support to swap pick order when we play bot and they pick after us, so we pick
//! after them and see their champion first.
//!
//! The champ select session lists one `pickOrderSwaps` entry per teammate (not us):
//! `{ cellId, id, state }`, with `state` one of AVAILABLE, BUSY, INVALID, RECEIVED, SENT,
//! DECLINED, CANCELLED, ACCEPTED. Only AVAILABLE can be requested, by POSTing (no body) to
//! `/lol-champ-select/v1/session/pick-order-swaps/{id}/request`.

use serde_json::Value;
use std::sync::Mutex;

use crate::domain::ports::LcuApiPort;

const PICK_ORDER_SWAPS: &str = "/lol-champ-select/v1/session/pick-order-swaps";

/// The pick turn of `cell`: the index of the action group holding its open pick. Picks in the
/// same group happen at the same time. None when it has no pick left to make.
fn open_pick_turn(session: &Value, cell: i64) -> Option<usize> {
    session
        .get("actions")?
        .as_array()?
        .iter()
        .position(|group| {
            group.as_array().is_some_and(|g| {
                g.iter().any(|a| {
                    a.get("type").and_then(Value::as_str) == Some("pick")
                        && a.get("actorCellId").and_then(Value::as_i64) == Some(cell)
                        && !a.get("completed").and_then(Value::as_bool).unwrap_or(false)
                })
            })
        })
}

/// The cell of the teammate in `position` ("bottom", "utility", …).
fn cell_at(session: &Value, position: &str) -> Option<i64> {
    session
        .get("myTeam")?
        .as_array()?
        .iter()
        .find(|m| m.get("assignedPosition").and_then(Value::as_str) == Some(position))?
        .get("cellId")?
        .as_i64()
}

/// The pick order swap to request: Some(its id) when we play bot, the support picks after us,
/// neither has picked, and the swap with them can be requested. Otherwise None.
pub fn swap_to_request(session: &Value) -> Option<i64> {
    let me = session.get("localPlayerCellId")?.as_i64()?;
    let my_position = session
        .get("myTeam")?
        .as_array()?
        .iter()
        .find(|m| m.get("cellId").and_then(Value::as_i64) == Some(me))?
        .get("assignedPosition")?
        .as_str()?;
    if my_position != "bottom" {
        return None;
    }
    let support = cell_at(session, "utility").filter(|&c| c != me)?;
    if open_pick_turn(session, support)? <= open_pick_turn(session, me)? {
        return None;
    }
    session
        .get("pickOrderSwaps")?
        .as_array()?
        .iter()
        .find(|s| s.get("cellId").and_then(Value::as_i64) == Some(support))
        .filter(|s| s.get("state").and_then(Value::as_str) == Some("AVAILABLE"))?
        .get("id")?
        .as_i64()
}

/// Asks for pick order swap `id`; the other player sees it and accepts or declines.
pub async fn request(api: &dyn LcuApiPort, id: i64) -> anyhow::Result<()> {
    api.post(&format!("{PICK_ORDER_SWAPS}/{id}/request"), None)
        .await?;
    Ok(())
}

/// Remembers which champ select we already asked in, so we ask once per champ select.
#[derive(Default)]
pub struct Asked(Mutex<String>);

impl Asked {
    /// True the first time it is called for `key` (e.g. the champ select's chat room id),
    /// false after, until a different key comes.
    pub fn first_time(&self, key: &str) -> bool {
        let mut last = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if key.is_empty() || *last == key {
            return false;
        }
        *last = key.to_string();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pick(id: i64, cell: i64, completed: bool) -> Value {
        json!({ "id": id, "actorCellId": cell, "type": "pick", "completed": completed,
                "isInProgress": false, "isAllyAction": cell < 5 })
    }

    fn ban(id: i64, cell: i64) -> Value {
        json!({ "id": id, "actorCellId": cell, "type": "ban", "completed": false,
                "isInProgress": true, "isAllyAction": cell < 5 })
    }

    /// A ranked solo session as logged: we are cell `me`, positions by cell are
    /// utility, jungle, top, middle, bottom; picks go 0 | 5 6 | 1 2 | 7 8 | 3 4 | 9.
    fn session(me: i64, picked: &[i64], swap_state: &str) -> Value {
        let positions = ["utility", "jungle", "top", "middle", "bottom"];
        let my_team: Vec<Value> = positions
            .iter()
            .enumerate()
            .map(|(c, p)| json!({ "cellId": c, "assignedPosition": p, "championId": 0 }))
            .collect();
        let p = |id, cell| pick(id, cell, picked.contains(&cell));
        let swaps: Vec<Value> = (0..5)
            .filter(|&c| c != me)
            .enumerate()
            .map(|(i, c)| {
                let state = if c == 0 { swap_state } else { "AVAILABLE" };
                json!({ "cellId": c, "id": i, "state": state })
            })
            .collect();
        json!({
            "localPlayerCellId": me,
            "myTeam": my_team,
            "actions": [
                (0..10).map(|c| ban(c, c)).collect::<Vec<_>>(),
                [{ "id": 103, "actorCellId": -1, "type": "ten_bans_reveal", "completed": false,
                   "isInProgress": false }],
                [p(10, 0)],
                [p(11, 5), p(12, 6)],
                [p(13, 1), p(14, 2)],
                [p(15, 7), p(16, 8)],
                [p(17, 3), p(18, 4)],
                [p(19, 9)],
            ],
            "pickOrderSwaps": swaps,
        })
    }

    /// The same session with the support (cell 0) and us (cell 4) trading pick turns.
    fn support_last(s: &mut Value) {
        s["actions"][2][0]["actorCellId"] = json!(4);
        s["actions"][6][1]["actorCellId"] = json!(0);
    }

    #[test]
    fn asks_when_the_support_picks_after_us() {
        let mut s = session(4, &[], "AVAILABLE");
        support_last(&mut s);
        // Swap ids follow the logged list: cell 0 is the first entry.
        assert_eq!(swap_to_request(&s), Some(0));
    }

    #[test]
    fn not_when_the_support_picks_before_us() {
        assert_eq!(swap_to_request(&session(4, &[], "AVAILABLE")), None);
    }

    #[test]
    fn not_when_we_are_not_bot() {
        let mut s = session(4, &[], "AVAILABLE");
        support_last(&mut s);
        s["myTeam"][4]["assignedPosition"] = json!("middle");
        assert_eq!(swap_to_request(&s), None);
    }

    #[test]
    fn not_when_the_swap_is_not_available() {
        for state in ["INVALID", "BUSY", "SENT", "RECEIVED", "DECLINED"] {
            let mut s = session(4, &[], state);
            support_last(&mut s);
            assert_eq!(swap_to_request(&s), None, "{state}");
        }
    }

    #[test]
    fn not_once_either_has_picked() {
        for picked in [[4], [0]] {
            let mut s = session(4, &picked, "AVAILABLE");
            support_last(&mut s);
            assert_eq!(swap_to_request(&s), None, "{picked:?}");
        }
    }

    #[test]
    fn not_without_a_support() {
        let mut s = session(4, &[], "AVAILABLE");
        support_last(&mut s);
        s["myTeam"][0]["assignedPosition"] = json!("");
        assert_eq!(swap_to_request(&s), None);
    }

    #[test]
    fn asks_once_per_champ_select() {
        let asked = Asked::default();
        assert!(asked.first_time("cs1"));
        assert!(!asked.first_time("cs1"));
        assert!(asked.first_time("cs2"));
        assert!(!asked.first_time(""));
    }

    struct Recorder(Mutex<Vec<String>>);

    #[async_trait::async_trait]
    impl LcuApiPort for Recorder {
        async fn get(&self, _: &str) -> anyhow::Result<Value> {
            unreachable!()
        }
        async fn post(&self, path: &str, body: Option<&Value>) -> anyhow::Result<Option<Value>> {
            assert!(body.is_none());
            self.0.lock().unwrap().push(path.into());
            Ok(None)
        }
        async fn put(&self, _: &str, _: Option<&Value>) -> anyhow::Result<Option<Value>> {
            unreachable!()
        }
        async fn patch(&self, _: &str, _: Option<&Value>) -> anyhow::Result<Option<Value>> {
            unreachable!()
        }
        async fn delete(&self, _: &str) -> anyhow::Result<Option<Value>> {
            unreachable!()
        }
    }

    #[tokio::test]
    async fn requests_the_swap_by_id() {
        let api = Recorder(Mutex::new(Vec::new()));
        request(&api, 3).await.unwrap();
        assert_eq!(
            *api.0.lock().unwrap(),
            ["/lol-champ-select/v1/session/pick-order-swaps/3/request"]
        );
    }
}
