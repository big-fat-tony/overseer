use crate::adapters::outbound::jsonl_log_writer::JsonlLogWriter;
use crate::adapters::outbound::log_feed::LogFeed;
use crate::domain::log_entry::LogEntry;
use crate::domain::ports::LogPublisherPort;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

/// Streams each entry to the log files, and to its log page while that's open.
pub struct TauriLogPublisherAdapter {
    app: AppHandle,
    file: Arc<JsonlLogWriter>,
    feed: Arc<LogFeed>,
}

impl TauriLogPublisherAdapter {
    pub fn new(app: AppHandle, file: Arc<JsonlLogWriter>, feed: Arc<LogFeed>) -> Arc<Self> {
        Arc::new(Self { app, file, feed })
    }
}

impl LogPublisherPort for TauriLogPublisherAdapter {
    fn publish(&self, entry: LogEntry) {
        let bytes = self.file.write(&entry);
        let Some(live) = self.feed.push(entry, bytes) else {
            return;
        };
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = app.emit("log-entry", live);
        });
    }
}
