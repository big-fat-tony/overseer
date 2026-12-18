use crate::application::features::auto_pick_ban::pick_preview::{PickPreview, Preview};
use crate::application::features::auto_pick_ban::support_intel::{self, Known};
use crate::domain::champ_select::pillar::Pillar;

/// Sets what our support plays for this champ select's pick ("engage", "enchanter" or
/// "other"), overriding their hover and chat. None or "" clears it.
#[tauri::command]
pub fn set_support_pillar(pillar: Option<String>) -> Result<(), String> {
    let pillar = match pillar.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(s) => Some(Pillar::parse(s).ok_or_else(|| format!("unknown support type: {s}"))?),
    };
    support_intel::set_manual(pillar);
    Ok(())
}

/// What is known about our support's pillar apart from their hover: the override, else chat.
#[tauri::command]
pub fn get_support_pillar() -> Option<Known> {
    support_intel::known()
}

/// The supports each pillar lists by name, as (name, "engage" | "enchanter"); every other
/// support counts as "other".
#[tauri::command]
pub fn support_pillar_lists() -> Vec<(String, String)> {
    crate::domain::champ_select::pillar::listed()
        .map(|(n, p)| (n.to_string(), p.name().to_string()))
        .collect()
}

/// What would be picked right now: every pool champion's score in the current champ select.
#[tauri::command]
pub fn pick_preview_current(
    preview: tauri::State<'_, std::sync::Arc<PickPreview>>,
) -> Option<Preview> {
    preview.current()
}
