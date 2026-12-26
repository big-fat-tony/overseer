use std::sync::Arc;
use tauri::State;

use crate::adapters::outbound::log_feed::{FeedEntry, LogFeed};

/// A log page opened: returns its entries so far (oldest first); new ones come as `log-entry`
/// events until `log_feed_close`.
#[tauri::command]
pub async fn log_feed_open(
    source: String,
    feed: State<'_, Arc<LogFeed>>,
) -> Result<Vec<FeedEntry>, String> {
    Ok(feed.open(&source))
}

#[tauri::command]
pub fn log_feed_close(source: String, feed: State<'_, Arc<LogFeed>>) {
    feed.close(&source);
}

#[tauri::command]
pub fn log_feed_clear(feed: State<'_, Arc<LogFeed>>) {
    feed.clear();
}
