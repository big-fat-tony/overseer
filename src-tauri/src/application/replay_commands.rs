//! Connects the replay downloads to the app: their settings, their folder, and telling the
//! window when replays can't be saved.

use std::path::PathBuf;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, State, Wry};
use tauri_plugin_store::Store;

use crate::application::features::replays::service::{ReplayHost, ReplayService, ReplayTrouble};

const WANTED: &str = "feature.Recorder.downloadReplay";
/// The client's replays folder before overseer set its own, to be able to go back to it.
const PREVIOUS_FOLDER: &str = "replays.previousFolder";
/// Sent with the trouble, or null once it is over.
const EVENT: &str = "replay-trouble";

pub struct AppReplayHost {
    pub app: AppHandle,
    pub settings: Arc<Store<Wry>>,
    pub folder: PathBuf,
}

impl ReplayHost for AppReplayHost {
    fn wanted(&self) -> bool {
        self.settings
            .get(WANTED)
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    fn folder(&self) -> PathBuf {
        self.folder.clone()
    }

    fn previous_folder(&self) -> Option<String> {
        self.settings
            .get(PREVIOUS_FOLDER)
            .and_then(|v| v.as_str().map(str::to_string))
    }

    fn remember_previous_folder(&self, folder: &str) {
        self.settings.set(PREVIOUS_FOLDER, folder);
        if let Err(e) = self.settings.save() {
            log::warn!("replays: could not save the previous folder: {e}");
        }
    }

    fn trouble(&self, trouble: Option<&ReplayTrouble>) {
        let _ = self.app.emit(EVENT, trouble);
    }
}

/// Why replays aren't being saved, or null.
#[tauri::command]
pub fn replay_trouble(replays: State<Arc<ReplayService>>) -> Option<ReplayTrouble> {
    replays.trouble()
}

/// Try again now, after the user changed something.
#[tauri::command]
pub fn replay_retry(replays: State<Arc<ReplayService>>) -> Result<(), String> {
    replays.retry_now().map_err(|e| format!("{e:#}"))
}
