use serde_json::Value;
use std::sync::Arc;
use tauri::State;

use crate::application::features::hud::notes::HudCards;
use crate::application::features::hud::service::HudService;

/// The champions that have notes: { own, enemyAdc, enemySupport }.
#[tauri::command]
pub fn hud_notes_names(hud: State<'_, Arc<HudService>>) -> Value {
    hud.notes().names()
}

/// What the HUD shows now; the HUD window asks for it when it opens.
#[tauri::command]
pub fn hud_current(hud: State<'_, Arc<HudService>>) -> Option<HudCards> {
    hud.current()
}

/// Shows the HUD for a made-up game, without League running. Async: on Windows a window
/// built from a synchronous command never loads its page.
#[tauri::command]
pub async fn hud_dry_run(
    own: String,
    ally_support: String,
    enemy_adc: String,
    enemy_support: String,
    phase: String,
    hud: State<'_, Arc<HudService>>,
) -> Result<(), String> {
    hud.dry_run(&own, &ally_support, &enemy_adc, &enemy_support, &phase);
    Ok(())
}

#[tauri::command]
pub async fn hud_hide(hud: State<'_, Arc<HudService>>) -> Result<(), String> {
    hud.hide();
    Ok(())
}
