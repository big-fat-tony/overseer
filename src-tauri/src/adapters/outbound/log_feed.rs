//! What the log pages show: the newest entries per source, kept here rather than in the window.
//! An entry goes to the window only while its log page is open, and a huge one never does. The
//! League client sends whole match histories (8 MB each, several at once) right as a game ends:
//! pushed to the window, those froze the review that opens at the same moment.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use serde::Serialize;
use serde_json::{json, Value};

use crate::domain::log_entry::LogEntry;
use crate::domain::sync_ext::LockExt;

/// Entries kept per source.
const KEEP: usize = 500;
/// An entry longer than this (as JSON) shows its size instead of its data; the log file has it.
const MAX_SHOWN_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct FeedEntry {
    /// Counts up over all entries, so the page can tell them apart.
    pub id: u64,
    #[serde(flatten)]
    pub entry: LogEntry,
}

#[derive(Default)]
struct State {
    next_id: u64,
    recent: HashMap<String, VecDeque<FeedEntry>>,
    open: HashSet<String>,
}

#[derive(Default)]
pub struct LogFeed {
    state: Mutex<State>,
}

impl LogFeed {
    /// Keeps `entry` (`bytes` long as JSON). Returns it when its page is open and wants it now.
    pub fn push(&self, entry: LogEntry, bytes: usize) -> Option<FeedEntry> {
        let entry = shorten(entry, bytes);
        let mut s = self.state.lock_or_recover();
        let kept = FeedEntry {
            id: s.next_id,
            entry,
        };
        s.next_id += 1;
        let live = s.open.contains(&kept.entry.source).then(|| kept.clone());
        let list = s.recent.entry(kept.entry.source.clone()).or_default();
        list.push_back(kept);
        if list.len() > KEEP {
            list.pop_front();
        }
        live
    }

    /// A log page opened: its entries so far, oldest first. New ones are sent from here on.
    pub fn open(&self, source: &str) -> Vec<FeedEntry> {
        let mut s = self.state.lock_or_recover();
        s.open.insert(source.to_string());
        s.recent
            .get(source)
            .map(|l| l.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn close(&self, source: &str) {
        self.state.lock_or_recover().open.remove(source);
    }

    pub fn clear(&self) {
        self.state.lock_or_recover().recent.clear();
    }
}

fn shorten(mut entry: LogEntry, bytes: usize) -> LogEntry {
    if bytes <= MAX_SHOWN_BYTES {
        return entry;
    }
    let event_type = entry
        .payload
        .get("event_type")
        .cloned()
        .unwrap_or(Value::Null);
    entry.payload = json!({
        "event_type": event_type,
        "data": format!("{} KB, too long to show here: the log file has all of it", bytes / 1024),
    });
    entry
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(source: &str, n: usize) -> LogEntry {
        LogEntry::new(source, json!({ "event_type": "Unknown", "data": n }))
    }

    #[test]
    fn sends_entries_only_while_their_page_is_open() {
        let feed = LogFeed::default();
        assert!(feed.push(entry("league", 1), 10).is_none());

        let so_far = feed.open("league");
        assert_eq!(so_far.len(), 1, "the page still gets what came before");
        let live = feed.push(entry("league", 2), 10).expect("page is open");
        assert!(live.id > so_far[0].id);
        assert!(feed.push(entry("ingame", 3), 10).is_none(), "other page");

        feed.close("league");
        assert!(feed.push(entry("league", 4), 10).is_none());
        assert_eq!(feed.open("league").len(), 3);
        feed.clear();
        assert!(feed.open("league").is_empty());
    }

    #[test]
    fn a_match_history_never_reaches_the_window_whole() {
        let feed = LogFeed::default();
        feed.open("league");
        let big = LogEntry::new(
            "league",
            json!({ "event_type": "Unknown", "data": "x".repeat(8_000_000) }),
        );
        let sent = feed.push(big, 8_000_050).unwrap();
        let text = serde_json::to_string(&sent).unwrap();
        assert!(text.len() < 300, "{} bytes", text.len());
        assert_eq!(sent.entry.payload["event_type"], "Unknown");
        assert!(text.contains("7812 KB"));
    }

    #[test]
    fn keeps_the_newest_entries() {
        let feed = LogFeed::default();
        for n in 0..KEEP + 20 {
            feed.push(entry("league", n), 10);
        }
        let kept = feed.open("league");
        assert_eq!(kept.len(), KEEP);
        assert_eq!(kept[0].entry.payload["data"], 20);
    }
}
