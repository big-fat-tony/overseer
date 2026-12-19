use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use crate::application::features::wad_swap::service::WadSwapService;

#[derive(Serialize)]
pub struct SkinChoice {
    pub id: i64,
    pub name: String,
}

/// The skins of a champion that WAD Swap can make from the game's files (chromas included).
#[tauri::command]
pub async fn wad_swap_skins(
    champion_id: i64,
    service: State<'_, Arc<WadSwapService>>,
) -> Result<Vec<SkinChoice>, String> {
    service
        .champion_skins(champion_id)
        .await
        .map(|skins| {
            skins
                .into_iter()
                .map(|(id, name)| SkinChoice { id, name })
                .collect()
        })
        .map_err(|e| format!("{e:#}"))
}
