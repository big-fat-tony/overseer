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
    pub image: Option<String>,
    /// For a skin with gears (MVP Miss Fortune's guns): their names, in the game's order.
    pub gears: Vec<String>,
    /// "Epic", "Legendary", "Mythic", "Ultimate"...; None for a standard skin.
    pub tier: Option<String>,
    pub legacy: bool,
}

/// The skins of a champion Skins can make from the game's files (chromas included).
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
                    image: s.image,
                    gears: s.gears,
                    tier: s.tier,
                    legacy: s.legacy,
                })
                .collect()
        })
        .map_err(|e| format!("{e:#}"))
}

/// The League install Skins uses, found by itself or set by hand; None when none was found.
#[tauri::command]
pub async fn wad_swap_league_folder(
    service: State<'_, Arc<WadSwapService>>,
) -> Result<Option<String>, String> {
    Ok(service
        .league_folder()
        .await
        .map(|p| p.display().to_string()))
}

/// The skin that goes in for a champion this game.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSkin {
    pub skin_id: i64,
    pub gear: u32,
    /// Chosen in champion select for this game only.
    pub overridden: bool,
}

#[tauri::command]
pub fn wad_swap_game_skin(champion_id: i64, service: State<'_, Arc<WadSwapService>>) -> GameSkin {
    let (skin_id, gear, overridden) = service.game_skin(champion_id);
    GameSkin {
        skin_id,
        gear,
        overridden,
    }
}

/// A skin for this game only (no skin id: the usual one again).
/// Async, so the swap it may start has the async runtime.
#[tauri::command]
pub async fn wad_swap_set_game_skin(
    champion_id: i64,
    skin_id: Option<i64>,
    gear: Option<u32>,
    service: State<'_, Arc<WadSwapService>>,
) -> Result<(), String> {
    service
        .inner()
        .set_game_override(champion_id, skin_id.map(|s| (s, gear.unwrap_or(0))));
    Ok(())
}
