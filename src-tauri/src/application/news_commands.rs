//! What's new: the versions built into this one, and whether they were shown since the update.
use overseer_news::{once, read, Release};
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_store::StoreExt;

/// Written by `overseer-news` when a release is built, so the installer's signature covers it. Empty
/// in a build from source.
const BUILT_IN: &str = include_str!("../../news.json");
/// The version whose news were shown last.
const SEEN_KEY: &str = "app.newsSeen";

/// Whether there were settings before this start: if not, Overseer was just installed.
pub struct InUse(pub bool);

#[derive(serde::Serialize)]
pub struct News {
    /// The newest first, this one included
    versions: Vec<Release>,
    /// What to show once: new since the last version whose news were shown
    fresh: Vec<Release>,
}

fn news(built_in: &str, current: &str, seen: Option<&str>, in_use: bool) -> News {
    let versions = read(&serde_json::from_str(built_in).unwrap_or_default());
    let fresh = once(&versions, current, seen, in_use);
    News { versions, fresh }
}

#[tauri::command]
pub fn get_news(app: AppHandle, in_use: State<InUse>) -> Result<News, String> {
    let store = app
        .store(crate::SETTINGS_STORE)
        .map_err(|e| e.to_string())?;
    let seen = store.get(SEEN_KEY);
    let current = app.package_info().version.to_string();
    let news = news(
        BUILT_IN,
        &current,
        seen.as_ref().and_then(Value::as_str),
        in_use.0,
    );
    // nothing to show: the next update is counted from here
    if news.fresh.is_empty() && seen.as_ref().and_then(Value::as_str) != Some(&current) {
        store.set(SEEN_KEY, current);
    }
    Ok(news)
}

/// The news of this version were shown.
#[tauri::command]
pub fn news_seen(app: AppHandle) -> Result<(), String> {
    let store = app
        .store(crate::SETTINGS_STORE)
        .map_err(|e| e.to_string())?;
    store.set(SEEN_KEY, app.package_info().version.to_string());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_the_release_writes_is_shown_once() {
        let file = include_str!("../../../changes/tool/example.json");
        let n = news(file, "0.2.4-nightly.10", Some("0.2.4-nightly.9"), true);
        assert_eq!((n.versions.len(), n.fresh.len()), (2, 1));
        assert_eq!(n.fresh[0].entries.len(), 2);
        assert!(
            news(file, "0.2.4-nightly.10", Some("0.2.4-nightly.10"), true)
                .fresh
                .is_empty()
        );
    }

    #[test]
    fn a_build_without_news_still_starts() {
        assert!(serde_json::from_str::<Value>(BUILT_IN).is_ok());
        assert!(news("", "0.2.4", None, true).versions.is_empty());
    }
}
