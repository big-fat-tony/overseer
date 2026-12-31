//! When a game's recording is over: its window is gone, for longer when the game didn't say that it
//! ended. League may have crashed then, and be opened again.

use serde_json::Value;

/// In looks in a row. Only the short one is about seconds: a closed game keeps every question
/// waiting, so those three looks take around ten.
const GONE: u32 = 3;
const GONE_AFTER_THE_END: u32 = 2;

/// The event is there once a nexus fell or a team gave up, and nothing is played after it.
pub fn has_ended(events: &[Value]) -> bool {
    let name = |e: &Value| e.get("EventName").and_then(Value::as_str) == Some("GameEnd");
    events.iter().any(name)
}

#[derive(Default)]
pub struct Ending {
    ended: bool,
    missing: u32,
}

impl Ending {
    /// The game said that it is over. It isn't asked anything after that.
    pub fn ended(&mut self) {
        self.ended = true;
    }

    pub fn asks(&self) -> bool {
        !self.ended
    }

    /// Whether the recording is to stop, now that the game's window is there or not.
    pub fn look(&mut self, window: bool) -> bool {
        self.missing = if window { 0 } else { self.missing + 1 };
        self.missing >= if self.ended { GONE_AFTER_THE_END } else { GONE }
    }

    pub fn window(&self) -> bool {
        self.missing == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The looks at which the event is seen for the first time, and at which the window is gone.
    /// Says at which one the recording stops.
    fn stops(event: Option<u32>, gone: &[(u32, u32)]) -> Option<u32> {
        let mut ending = Ending::default();
        (1..100).find(|at| {
            if event.is_some_and(|e| *at >= e) {
                ending.ended();
            }
            ending.look(!gone.iter().any(|(from, to)| at >= from && at < to))
        })
    }

    #[test]
    fn a_game_that_said_so_is_over_soon_after_its_window() {
        assert_eq!(stops(Some(50), &[(53, 100)]), Some(54));
        assert_eq!(stops(Some(50), &[]), None, "the window has to be gone, too");
        // the event came with the last answer, when the window was gone already
        assert_eq!(stops(Some(51), &[(50, 100)]), Some(51));
    }

    #[test]
    fn a_game_that_said_nothing_is_given_as_long_as_ever() {
        // League crashed, or the event was missed
        assert_eq!(stops(None, &[(50, 100)]), Some(52));
        // and it was opened again at once
        assert_eq!(stops(None, &[(50, 52)]), None);
        assert_eq!(stops(None, &[(50, 52), (53, 55)]), None);
    }

    #[test]
    fn a_window_that_is_missing_for_one_look_stops_nothing() {
        assert_eq!(stops(None, &[(50, 51)]), None);
        assert_eq!(stops(Some(40), &[(50, 51), (52, 53)]), None);
    }

    #[test]
    fn only_its_own_event_ends_a_game() {
        let event = |name: &str| json!({ "EventName": name, "EventTime": 9.0 });
        assert!(!has_ended(&[]));
        assert!(!has_ended(&[
            event("GameStart"),
            event("InhibKilled"),
            json!({})
        ]));
        assert!(has_ended(&[event("GameStart"), event("GameEnd")]));
    }
}
