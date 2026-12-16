use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::service::YouTubeService;
use crate::domain::feature::{Feature, FeatureId};

/// Uploads the recorder's games to the user's own YouTube channel, private, unlisted or public.
pub struct YouTubeFeature {
    service: Arc<YouTubeService>,
    stop: Mutex<Option<Arc<AtomicBool>>>,
}

impl YouTubeFeature {
    pub fn new(service: Arc<YouTubeService>) -> Self {
        Self {
            service,
            stop: Mutex::new(None),
        }
    }
}

impl Feature for YouTubeFeature {
    fn id(&self) -> FeatureId {
        FeatureId::YouTube
    }

    fn display_name(&self) -> String {
        "YouTube Uploads".into()
    }

    fn enable(&self) {
        let mut stop = self.stop.lock().unwrap();
        if stop.is_some() {
            return;
        }
        let flag = Arc::new(AtomicBool::new(false));
        *stop = Some(flag.clone());
        tauri::async_runtime::spawn(self.service.clone().run(flag));
    }

    /// An upload in progress stops after its current chunk and resumes when turned on again.
    fn disable(&self) {
        if let Some(flag) = self.stop.lock().unwrap().take() {
            flag.store(true, Ordering::SeqCst);
            self.service.wake();
        }
    }

    /// The service reads its settings from the store when it needs them; a change may
    /// unblock the queue (auto-upload, a new client), so look at it now.
    fn configure(&self, _settings: serde_json::Value) {
        self.service.wake();
    }
}
