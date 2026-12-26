//! Champ select as the client shows it, trimmed for the Champion select page: both teams'
//! slots, every action (bans and picks) and the timer. Sent as the `champ-select` event.

use serde::Serialize;
use serde_json::Value;

use crate::domain::gameflow::{game_active, in_game};

pub const EVENT: &str = "champ-select";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Cell {
    pub cell_id: i64,
    /// Lowercase ("top", "jungle", "middle", "bottom", "utility"); empty when none.
    pub assigned_position: String,
    /// Locked (or, for our team, currently shown) champion; 0 when none.
    pub champion_id: i64,
    /// Hovered but not locked; 0 when none. The client never gives it for the enemy team.
    pub champion_pick_intent: i64,
    /// Our teammates only: the champion they likely pick, from their recent games, while they
    /// haven't locked one. What the pick reckons with when they haven't hovered.
    pub likely: Option<LikelyPick>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LikelyPick {
    pub champion_id: i64,
    /// Games on it among `of` recent games.
    pub games: u32,
    pub of: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub actor_cell_id: i64,
    pub champion_id: i64,
    /// "ban", "pick", "ten_bans_reveal", ...
    #[serde(rename = "type")]
    pub kind: String,
    pub completed: bool,
    pub is_in_progress: bool,
    /// Index of the turn this action belongs to: actions of one turn run at the same time.
    pub turn: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    /// Still in champ select.
    pub active: bool,
    /// Champ select is over and its game runs: the board stays up as it was locked in.
    pub locked_in: bool,
    pub local_player_cell_id: i64,
    pub queue_id: i64,
    /// The client's timer phase: "PLANNING", "BAN_PICK", "FINALIZATION", "GAME_STARTING".
    pub phase: String,
    /// Time left in the phase when this was read, in ms.
    pub time_left_ms: Option<i64>,
    pub total_ms: Option<i64>,
    pub my_team: Vec<Cell>,
    pub their_team: Vec<Cell>,
    pub actions: Vec<Action>,
    /// When this was read (ms since the epoch), to count the timer down from.
    pub at: i64,
}

fn num(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn team(session: &Value, key: &str) -> Vec<Cell> {
    session
        .get(key)
        .and_then(Value::as_array)
        .map(|t| {
            t.iter()
                .map(|p| Cell {
                    cell_id: num(p, "cellId"),
                    assigned_position: p
                        .get("assignedPosition")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_lowercase(),
                    champion_id: num(p, "championId"),
                    champion_pick_intent: num(p, "championPickIntent"),
                    likely: None,
                })
                .collect()
        })
        .unwrap_or_default()
}

impl Board {
    /// The board once the client is in gameflow `phase`: locked in while the game runs, gone
    /// when there is no game (it ended, or the champ select was dodged).
    pub fn in_phase(mut self, phase: &str) -> Option<Board> {
        if !game_active(phase) {
            return None;
        }
        self.locked_in = in_game(phase);
        self.active = !self.locked_in;
        Some(self)
    }

    /// Our support's likely pick while they haven't locked one (not when we are the support).
    pub fn likely_support(&self) -> Option<&LikelyPick> {
        self.my_team
            .iter()
            .filter(|c| c.cell_id != self.local_player_cell_id)
            .find(|c| c.assigned_position == "utility")?
            .likely
            .as_ref()
    }

    /// Champions nobody can pick any more: banned or locked by either team.
    pub fn taken(&self) -> std::collections::HashSet<i32> {
        self.actions
            .iter()
            .filter(|a| a.completed && a.champion_id > 0)
            .map(|a| a.champion_id as i32)
            .collect()
    }

    /// Our teammates' cells (not us) without a locked champion, to guess a pick for.
    pub fn open_ally_cells(&self) -> Vec<&Cell> {
        let locked: std::collections::HashSet<i64> = self
            .actions
            .iter()
            .filter(|a| a.kind == "pick" && a.completed)
            .map(|a| a.actor_cell_id)
            .collect();
        self.my_team
            .iter()
            .filter(|c| c.cell_id != self.local_player_cell_id && !locked.contains(&c.cell_id))
            .collect()
    }

    /// Reads a `/lol-champ-select/v1/session`; None when it isn't one.
    pub fn from_session(session: &Value, at: i64) -> Option<Board> {
        let local = session.get("localPlayerCellId")?.as_i64()?;
        let timer = session.get("timer");
        let actions = session
            .get("actions")
            .and_then(Value::as_array)
            .map(|turns| {
                turns
                    .iter()
                    .enumerate()
                    .flat_map(|(turn, acts)| {
                        acts.as_array().into_iter().flatten().map(move |a| Action {
                            actor_cell_id: num(a, "actorCellId"),
                            champion_id: num(a, "championId"),
                            kind: a
                                .get("type")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            completed: a.get("completed").and_then(Value::as_bool).unwrap_or(false),
                            is_in_progress: a
                                .get("isInProgress")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                            turn,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Board {
            active: true,
            locked_in: false,
            local_player_cell_id: local,
            queue_id: num(session, "queueId"),
            phase: timer
                .and_then(|t| t.get("phase"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            time_left_ms: timer
                .and_then(|t| t.get("adjustedTimeLeftInPhase"))
                .and_then(Value::as_i64),
            total_ms: timer
                .and_then(|t| t.get("totalTimeInPhase"))
                .and_then(Value::as_i64),
            my_team: team(session, "myTeam"),
            their_team: team(session, "theirTeam"),
            actions,
            at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn trims_a_session() {
        let s = json!({
            "localPlayerCellId": 2,
            "queueId": 420,
            "timer": { "phase": "BAN_PICK", "adjustedTimeLeftInPhase": 27000, "totalTimeInPhase": 30000 },
            "myTeam": [{ "cellId": 2, "assignedPosition": "MIDDLE", "championId": 0, "championPickIntent": 103, "puuid": "x" }],
            "theirTeam": [{ "cellId": 5, "assignedPosition": "", "championId": 86 }],
            "actions": [
                [{ "actorCellId": 2, "championId": 55, "type": "ban", "completed": true, "isInProgress": false }],
                [{ "actorCellId": 2, "championId": 103, "type": "pick", "completed": false, "isInProgress": true }]
            ]
        });
        let b = Board::from_session(&s, 7).unwrap();
        assert!(b.active);
        assert_eq!(b.local_player_cell_id, 2);
        assert_eq!(b.phase, "BAN_PICK");
        assert_eq!(b.time_left_ms, Some(27000));
        assert_eq!(b.my_team[0].assigned_position, "middle");
        assert_eq!(b.my_team[0].champion_pick_intent, 103);
        assert_eq!(b.their_team[0].champion_id, 86);
        assert_eq!(b.actions.len(), 2);
        assert_eq!(b.actions[1].turn, 1);
        assert!(b.actions[1].is_in_progress);
        let out = serde_json::to_value(&b).unwrap();
        assert_eq!(out["actions"][0]["type"], "ban");
        assert_eq!(out["myTeam"][0]["cellId"], 2);
    }

    #[test]
    fn taken_and_open_cells() {
        let s = json!({
            "localPlayerCellId": 0,
            "myTeam": [
                { "cellId": 0, "assignedPosition": "bottom" },
                { "cellId": 1, "assignedPosition": "utility", "championPickIntent": 89 },
                { "cellId": 2, "assignedPosition": "jungle", "championId": 64 }
            ],
            "actions": [
                [{ "actorCellId": 5, "championId": 55, "type": "ban", "completed": true }],
                [{ "actorCellId": 2, "championId": 64, "type": "pick", "completed": true },
                 { "actorCellId": 1, "championId": 89, "type": "pick", "completed": false }]
            ]
        });
        let b = Board::from_session(&s, 0).unwrap();
        let taken = b.taken();
        assert!(taken.contains(&55) && taken.contains(&64));
        assert!(!taken.contains(&89)); // a hover isn't taken
        let open: Vec<i64> = b.open_ally_cells().iter().map(|c| c.cell_id).collect();
        assert_eq!(open, vec![1]); // not us, not the locked jungler
    }

    /// The board after each phase the client goes through, from champ select on.
    fn follow(phases: &[&str]) -> Option<Board> {
        let start = Board::from_session(&json!({ "localPlayerCellId": 0 }), 0);
        phases
            .iter()
            .fold(start, |b, p| b.and_then(|b| b.in_phase(p)))
    }

    #[test]
    fn stays_locked_in_until_the_game_is_over() {
        let b = follow(&["ChampSelect"]).unwrap();
        assert!(b.active && !b.locked_in);
        for game in [
            &["ChampSelect", "GameStart"][..],
            &["ChampSelect", "GameStart", "InProgress"],
            &["ChampSelect", "GameStart", "InProgress", "Reconnect"],
            &[
                "ChampSelect",
                "GameStart",
                "InProgress",
                "Reconnect",
                "InProgress",
            ],
        ] {
            let b = follow(game).unwrap();
            assert!(b.locked_in && !b.active, "{game:?}");
        }
        assert!(follow(&["ChampSelect", "GameStart", "InProgress", "WaitingForStats"]).is_none());
    }

    #[test]
    fn a_dodge_clears_it() {
        for next in ["Matchmaking", "Lobby", "None", ""] {
            assert!(follow(&["ChampSelect", next]).is_none(), "{next}");
        }
    }

    #[test]
    fn not_a_session() {
        assert!(Board::from_session(&json!({}), 0).is_none());
    }
}
