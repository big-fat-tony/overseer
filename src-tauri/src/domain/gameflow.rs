//! The League client's gameflow phases, as `/lol-gameflow/v1/session` names them.

/// From champ select until the game is over: loading, playing, and a crash or a dropped
/// connection the client offers to reconnect from. False for a dodged or cancelled champ select
/// (back to "Matchmaking", "Lobby" or "None"), and from "WaitingForStats" on.
pub fn game_active(phase: &str) -> bool {
    phase == "ChampSelect" || in_game(phase)
}

/// A game came of the champ select and isn't over.
pub fn in_game(phase: &str) -> bool {
    matches!(
        phase,
        "GameStart" | "InProgress" | "Reconnect" | "FailedToLaunch"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_from_champ_select_to_the_end_of_the_game() {
        for p in ["GameStart", "InProgress", "Reconnect", "FailedToLaunch"] {
            assert!(game_active(p) && in_game(p), "{p}");
        }
        assert!(game_active("ChampSelect") && !in_game("ChampSelect"));
        for p in [
            "",
            "None",
            "Lobby",
            "Matchmaking",
            "ReadyCheck",
            "WaitingForStats",
            "PreEndOfGame",
            "EndOfGame",
            "TerminatedInError",
        ] {
            assert!(!game_active(p) && !in_game(p), "{p}");
        }
    }
}
