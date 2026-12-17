use serde::Serialize;

#[derive(Debug, Serialize, Clone)]
pub struct LogEntry {
    pub source: String, // "ingame" or "league"
    /// When the entry was made, Unix ms.
    pub ts: i64,
    pub payload: serde_json::Value,
}

impl LogEntry {
    pub fn new(source: &str, payload: serde_json::Value) -> Self {
        Self {
            source: source.into(),
            ts: chrono::Utc::now().timestamp_millis(),
            payload,
        }
    }
}
