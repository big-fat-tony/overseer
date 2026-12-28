use std::sync::Arc;
use tauri::State;

use crate::application::features::match_stats::service::MatchStatsService;
use crate::domain::match_stats::{tier_last_known, MatchRecord};

/// Every game with its timeline. Reading and packing them all takes a while, so it runs off the
/// main thread: there it would hold up the window.
#[tauri::command]
pub async fn list_match_stats(
    service: State<'_, Arc<MatchStatsService>>,
) -> Result<Vec<MatchRecord>, String> {
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.store().list().map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

/// The player's tier as the client names it ("GOLD"), empty while unranked. Without the client,
/// the last one a recorded game says.
#[tauri::command]
pub async fn my_tier(service: State<'_, Arc<MatchStatsService>>) -> Result<String, String> {
    if let Some(tier) = service.tier().await {
        return Ok(tier);
    }
    list_match_stats(service).await.map(|g| tier_last_known(&g))
}

#[tauri::command]
pub async fn import_match_history(
    service: State<'_, Arc<MatchStatsService>>,
) -> Result<usize, String> {
    service.import_history().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_match_stat(
    service: State<Arc<MatchStatsService>>,
    game_id: i64,
) -> Result<(), String> {
    service.store().delete(game_id).map_err(|e| e.to_string())
}
