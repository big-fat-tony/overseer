use crate::adapters::outbound::data_dragon_champion_resolver::DataDragonChampionResolver;
use crate::application::dev_flag::DevFlag;
use crate::domain::feature::{FeatureId, FeatureInfo};
use crate::domain::feature_manager::FeatureManager;
use crate::domain::item_build::ItemBuild;
use crate::domain::item_build_manager::ItemBuildManager;
use crate::domain::item_catalog::{ItemCatalog, ItemCatalogData};
use crate::domain::rune_page::RunePage;
use crate::domain::rune_page_manager::RunePageManager;
use serde_json::Value;
use std::str::FromStr;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_plugin_store::StoreExt;
use tauri_plugin_updater::{Updater, UpdaterExt};

#[tauri::command]
pub fn list_features(state: State<Arc<FeatureManager>>) -> Vec<FeatureInfo> {
    log::info!("Listing features");
    state.get_features()
}

#[tauri::command]
pub fn enable_feature(id: String, state: State<Arc<FeatureManager>>) -> Result<(), String> {
    log::info!("Enable feature {}", id);
    state.enable_by_id(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn disable_feature(id: String, state: State<Arc<FeatureManager>>) -> Result<(), String> {
    log::info!("Disable feature {}", id);
    state.disable_by_id(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_feature_setting(
    state: State<Arc<FeatureManager>>,
    feature_id: String,
    key: String,
    value: Value,
) -> Result<(), String> {
    let id = FeatureId::from_str(&feature_id).map_err(|e| e.to_string())?;
    state
        .set_feature_setting(id, &key, value)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_feature_settings(
    state: State<Arc<FeatureManager>>,
    feature_id: String,
) -> Result<Value, String> {
    let id = FeatureId::from_str(&feature_id).map_err(|e| e.to_string())?;
    state.get_feature_settings(id).map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn list_champions(
    resolver: State<'_, DataDragonChampionResolver>,
) -> Result<Vec<(String, i32)>, String> {
    log::info!("Listing champions");
    Ok(resolver.fetch_champions_once().await)
}

#[tauri::command]
pub fn save_rune_page(state: State<Arc<RunePageManager>>, page: RunePage) -> Result<(), String> {
    log::info!("Saving rune page {}", page.name);
    state.save(page)
}

#[tauri::command]
pub fn list_rune_pages(state: State<Arc<RunePageManager>>) -> Vec<RunePage> {
    log::info!("Listing rune pages");
    state.list()
}

#[tauri::command]
pub fn delete_rune_page(state: State<Arc<RunePageManager>>, id: String) -> Result<(), String> {
    log::info!("Deleting rune page {}", id);
    state.delete(&id)
}

#[tauri::command]
pub fn list_item_builds(state: State<Arc<ItemBuildManager>>) -> Vec<ItemBuild> {
    state.list()
}

#[tauri::command]
pub fn save_item_build(
    state: State<Arc<ItemBuildManager>>,
    build: ItemBuild,
) -> Result<(), String> {
    log::info!("Saving item build {}", build.name);
    state.save(build)
}

#[tauri::command]
pub fn delete_item_build(state: State<Arc<ItemBuildManager>>, id: String) -> Result<(), String> {
    log::info!("Deleting item build {}", id);
    state.delete(&id)
}

#[tauri::command]
pub async fn list_items(catalog: State<'_, ItemCatalog>) -> Result<ItemCatalogData, String> {
    catalog.get().await.map_err(|e| e.to_string())
}

#[derive(Clone, serde::Serialize)]
#[serde(tag = "event", content = "data")]
pub enum UpdateEvent {
    Started { content_length: Option<u64> },
    Progress { chunk_length: usize },
    Finished,
}

#[derive(serde::Serialize)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    /// What is new in every version after the installed one. The manifest is not signed: text only,
    /// cut to size by `overseer_news::read`.
    pub news: Vec<overseer_news::Release>,
}

/// Self-updating is only for official release builds (CI sets OVERSEER_ENABLE_UPDATER=1).
/// A build made from source would otherwise offer to replace itself with the upstream release.
const UPDATER_ENABLED: bool = option_env!("OVERSEER_ENABLE_UPDATER").is_some();

/// Where each update channel's manifest lives. Stable is the gist every installed version reads;
/// nightly is the rolling "nightly" pre-release that every push to main rebuilds.
const STABLE_ENDPOINT: &str =
    "https://gist.githubusercontent.com/big-fat-tony/9fc26848c998b8a47a347a3b4109adfa/raw/";
const NIGHTLY_ENDPOINT: &str =
    "https://github.com/big-fat-tony/overseer/releases/download/nightly/latest.json";
const CHANNEL_KEY: &str = "app.updateChannel";

/// For trying the updater in a debug build: the address of a manifest to use instead.
fn try_manifest() -> Option<String> {
    std::env::var("OVERSEER_TRY_MANIFEST")
        .ok()
        .filter(|_| cfg!(debug_assertions))
}

/// A nightly build ("0.2.2-nightly.14") stays on nightly until told otherwise.
pub fn default_channel(version: &str) -> &'static str {
    if version.contains('-') {
        "nightly"
    } else {
        "stable"
    }
}

fn update_channel(app: &AppHandle) -> String {
    app.store(crate::SETTINGS_STORE)
        .ok()
        .and_then(|s| s.get(CHANNEL_KEY))
        .and_then(|v| v.as_str().map(str::to_string))
        .filter(|c| c == "stable" || c == "nightly")
        .unwrap_or_else(|| default_channel(&app.package_info().version.to_string()).into())
}

/// The updater for the chosen channel. On stable, a nightly build is offered the latest stable
/// release even when its version is lower, so switching back to stable is a way back.
fn updater_for(app: &AppHandle) -> Result<Updater, String> {
    let channel = update_channel(app);
    let endpoint = if channel == "nightly" {
        NIGHTLY_ENDPOINT
    } else {
        STABLE_ENDPOINT
    };
    let endpoint = try_manifest().unwrap_or_else(|| endpoint.into());
    let leave_nightly = channel == "stable";
    app.updater_builder()
        .endpoints(vec![endpoint.parse().map_err(|e| format!("{e}"))?])
        .map_err(|e| e.to_string())?
        .version_comparator(move |current, remote| {
            remote.version > current
                || (leave_nightly && !current.pre.is_empty() && remote.version.pre.is_empty())
        })
        .build()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_update_channel(app: AppHandle) -> String {
    update_channel(&app)
}

#[tauri::command]
pub fn set_update_channel(app: AppHandle, channel: String) -> Result<(), String> {
    if channel != "stable" && channel != "nightly" {
        return Err(format!("unknown update channel {channel}"));
    }
    let store = app
        .store(crate::SETTINGS_STORE)
        .map_err(|e| e.to_string())?;
    store.set(CHANNEL_KEY, Value::String(channel.clone()));
    log::info!("updates: channel set to {channel}");
    Ok(())
}

#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    dev: State<'_, DevFlag>,
) -> Result<Option<UpdateInfo>, String> {
    if (dev.is_dev || !UPDATER_ENABLED) && try_manifest().is_none() {
        return Ok(None);
    }

    let current = app.package_info().version.to_string();
    let updater = updater_for(&app)?;
    let result = updater.check().await.map_err(|e| e.to_string())?;

    Ok(result.map(|u| UpdateInfo {
        news: overseer_news::between(
            &overseer_news::read(&u.raw_json["news"]),
            &current,
            &u.version,
        ),
        current,
        latest: u.version,
    }))
}

#[tauri::command]
pub async fn install_update(app: AppHandle, on_event: Channel<UpdateEvent>) -> Result<(), String> {
    if !UPDATER_ENABLED {
        return Err("updates are disabled in this build".into());
    }

    let updater = updater_for(&app)?;
    let update = updater.check().await.map_err(|e| e.to_string())?;

    let Some(update) = update else {
        return Err("no update available".into());
    };

    let mut started = false;

    update
        .download_and_install(
            |chunk, total| {
                if !started {
                    let _ = on_event.send(UpdateEvent::Started {
                        content_length: total,
                    });
                    started = true;
                }
                let _ = on_event.send(UpdateEvent::Progress {
                    chunk_length: chunk,
                });
            },
            || {
                let _ = on_event.send(UpdateEvent::Finished);
            },
        )
        .await
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn get_current_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nightly_builds_default_to_the_nightly_channel() {
        assert_eq!(default_channel("0.2.2-nightly.14"), "nightly");
        assert_eq!(default_channel("0.2.1"), "stable");
    }
}

/// Opens the folder the Client and In-game logs are saved in.
#[tauri::command]
pub fn open_log_folder(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("logs");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    tauri_plugin_opener::open_path(&dir, None::<&str>).map_err(|e| e.to_string())
}

/// The draft conditions used until the settings have their own, by role and champion name.
#[tauri::command]
pub fn default_pick_conditions(
) -> crate::application::features::auto_pick_ban::draft_pick_strategy::ConditionNames {
    crate::application::features::auto_pick_ban::draft_pick_strategy::default_conditions()
}
