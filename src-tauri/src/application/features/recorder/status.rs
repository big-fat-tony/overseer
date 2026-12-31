use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// What the recorder is doing, for the settings page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderState {
    /// "off" | "waiting" | "recording" | "saving"
    pub state: String,
    pub current_file: Option<String>,
    pub last_file: Option<String>,
    /// Outcome of the last recording, or why it failed.
    pub last_message: Option<String>,
    /// Why the next recording may not fit on its drive, for the player.
    pub room: Option<String>,
}

pub struct RecorderStatus {
    state: Mutex<RecorderState>,
    /// Set when overseer is closing: the loop finishes the current recording and stops.
    exiting: AtomicBool,
}

impl RecorderStatus {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(RecorderState {
                state: "off".into(),
                current_file: None,
                last_file: None,
                last_message: None,
                room: None,
            }),
            exiting: AtomicBool::new(false),
        }
    }

    pub fn request_exit(&self) {
        self.exiting.store(true, Ordering::SeqCst);
    }

    pub fn exiting(&self) -> bool {
        self.exiting.load(Ordering::SeqCst)
    }

    /// Is a recording open or being finished?
    pub fn busy(&self) -> bool {
        matches!(self.get().state.as_str(), "recording" | "saving")
    }

    pub fn get(&self) -> RecorderState {
        self.state.lock().unwrap().clone()
    }

    fn set_state(&self, state: &str, current: Option<&Path>) {
        let mut s = self.state.lock().unwrap();
        s.state = state.into();
        s.current_file = current.map(|p| p.display().to_string());
    }

    /// None: there is room for the next recording.
    pub fn room(&self, warning: Option<String>) {
        self.state.lock().unwrap().room = warning;
    }

    /// What went wrong in the game that is still recorded. It stands where the outcome comes.
    pub fn trouble(&self, what: &str) {
        self.state.lock().unwrap().last_message = Some(format!("still being played. {what}"));
    }

    pub fn off(&self) {
        self.room(None);
        self.set_state("off", None);
    }

    pub fn waiting(&self) {
        self.set_state("waiting", None);
    }

    pub fn recording(&self, file: &Path) {
        self.set_state("recording", Some(file));
    }

    pub fn saving(&self, file: &Path) {
        self.set_state("saving", Some(file));
    }

    pub fn finished(&self, file: Option<&Path>, message: String) {
        let mut s = self.state.lock().unwrap();
        if let Some(f) = file {
            s.last_file = Some(f.display().to_string());
        }
        s.last_message = Some(message);
    }
}

impl Default for RecorderStatus {
    fn default() -> Self {
        Self::new()
    }
}
