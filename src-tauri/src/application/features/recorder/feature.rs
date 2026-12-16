use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::config::RecorderConfig;
use super::session;
use super::status::RecorderStatus;
use crate::domain::feature::{Feature, FeatureId};
use crate::domain::ports::LcuApiPort;

/// Records every game you play to an MP4 with the game's events as chapters.
pub struct RecorderFeature {
    config: Arc<Mutex<RecorderConfig>>,
    status: Arc<RecorderStatus>,
    stop: Mutex<Option<Arc<AtomicBool>>>,
    /// The League client, for the queue of the game being played.
    lcu: Arc<dyn LcuApiPort>,
}

impl RecorderFeature {
    pub fn new(status: Arc<RecorderStatus>, lcu: Arc<dyn LcuApiPort>) -> Self {
        Self {
            lcu,
            config: Arc::new(Mutex::new(RecorderConfig::default())),
            status,
            stop: Mutex::new(None),
        }
    }
}

impl Feature for RecorderFeature {
    fn id(&self) -> FeatureId {
        FeatureId::Recorder
    }

    fn display_name(&self) -> String {
        "Game Recorder".into()
    }

    fn enable(&self) {
        let mut stop = self.stop.lock().unwrap();
        if stop.is_some() {
            return;
        }
        let flag = Arc::new(AtomicBool::new(false));
        *stop = Some(flag.clone());
        tauri::async_runtime::spawn(session::run(
            self.config.clone(),
            self.status.clone(),
            flag,
            self.lcu.clone(),
        ));
    }

    /// Stops the loop; a game being recorded is finished and saved first.
    fn disable(&self) {
        if let Some(flag) = self.stop.lock().unwrap().take() {
            flag.store(true, Ordering::SeqCst);
        }
    }

    /// Takes effect from the next game.
    fn configure(&self, settings: serde_json::Value) {
        self.config.lock().unwrap().apply(&settings);
    }
}
