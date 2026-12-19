use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use crate::application::features::wad_swap::service::WadSwapService;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinChoice {
    pub id: i64,
    pub name: String,
    pub chroma_of: Option<i64>,
    pub colors: Vec<String>,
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
                .map(|s| SkinChoice {
                    id: s.id,
                    name: s.name,
                    chroma_of: s.chroma_of,
                    colors: s.colors,
                })
                .collect()
        })
        .map_err(|e| format!("{e:#}"))
}
