use std::sync::Arc;
use tauri::State;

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
