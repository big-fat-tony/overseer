use crate::adapters::outbound::jsonl_log_writer::JsonlLogWriter;
use crate::domain::log_entry::LogEntry;
use crate::domain::ports::LogPublisherPort;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

/// Sends each entry to the log pages and streams it to the log files.
pub struct TauriLogPublisherAdapter {
    app: AppHandle,
    file: Arc<JsonlLogWriter>,
}

impl TauriLogPublisherAdapter {
    pub fn new(app: AppHandle, file: Arc<JsonlLogWriter>) -> Arc<Self> {
        Arc::new(Self { app, file })
    }
}

impl LogPublisherPort for TauriLogPublisherAdapter {
    fn publish(&self, entry: LogEntry) {
        self.file.write(&entry);

        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = app.emit("log-entry", entry);
        });
    }
}
