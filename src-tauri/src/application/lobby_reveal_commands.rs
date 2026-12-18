use std::sync::Arc;
use tauri::State;

use crate::application::features::lobby_reveal::board::Board;
use crate::application::features::lobby_reveal::service::{Lobby, LobbyRevealService};

/// The last champ select lobby looked up, if any.
#[tauri::command]
pub fn lobby_reveal_current(lobby: State<'_, Arc<LobbyRevealService>>) -> Option<Lobby> {
    lobby.current()
}

/// Looks the champ select lobby up again; the result comes as `lobby-reveal` events.
#[tauri::command]
pub fn lobby_reveal_refresh(lobby: State<'_, Arc<LobbyRevealService>>) {
    lobby.reveal();
}

/// The last champ select session, trimmed: both teams, bans, actions and the timer. Updates
/// come as `champ-select` events.
#[tauri::command]
pub fn champ_select_current(lobby: State<'_, Arc<LobbyRevealService>>) -> Option<Board> {
    lobby.board()
}
