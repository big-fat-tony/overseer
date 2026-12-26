//! Streams log entries to disk, one JSON line each, in one file per source and day
//! (`league-2026-12-17.jsonl`), so what the client sent can be read back after the app closes.
//! Writing happens on its own thread: publishing an entry only queues it.

use crate::domain::log_entry::LogEntry;
use chrono::{DateTime, Duration, Local, NaiveDate};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

/// Days of log files kept; older ones are removed when the app starts.
pub const KEEP_DAYS: i64 = 14;

pub struct JsonlLogWriter {
    tx: Sender<Line>,
}

struct Line {
    source: String,
    day: NaiveDate,
    json: String,
}

impl JsonlLogWriter {
    pub fn start(dir: PathBuf) -> Arc<Self> {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("log-writer".into())
            .spawn(move || run(&dir, KEEP_DAYS, rx));
        if let Err(e) = spawned {
            log::warn!("[JsonlLogWriter] Could not start: {e}");
        }
        Arc::new(Self { tx })
    }

    /// Queues `entry` for its file. Returns its length as JSON, in bytes.
    pub fn write(&self, entry: &LogEntry) -> usize {
        let json = match serde_json::to_string(entry) {
            Ok(j) => j,
            Err(e) => {
                log::warn!("[JsonlLogWriter] Could not serialize entry: {e}");
                return 0;
            }
        };
        let bytes = json.len();
        let day = DateTime::from_timestamp_millis(entry.ts)
            .map(|t| t.with_timezone(&Local).date_naive())
            .unwrap_or_else(|| Local::now().date_naive());
        let _ = self.tx.send(Line {
            source: entry.source.clone(),
            day,
            json,
        });
        bytes
    }
}

/// Writes queued lines until every sender is gone. After each burst it flushes once, so a
/// champ select's flood of session updates costs one flush rather than one per update.
fn run(dir: &Path, keep_days: i64, rx: Receiver<Line>) {
    if let Err(e) = fs::create_dir_all(dir) {
        return log::warn!("[JsonlLogWriter] Could not create {}: {e}", dir.display());
    }
    prune(dir, Local::now().date_naive() - Duration::days(keep_days));

    let mut files: HashMap<String, (NaiveDate, BufWriter<File>)> = HashMap::new();
    while let Ok(first) = rx.recv() {
        append(dir, &mut files, first);
        while let Ok(more) = rx.try_recv() {
            append(dir, &mut files, more);
        }
        for (_, w) in files.values_mut() {
            let _ = w.flush();
        }
    }
}

fn append(dir: &Path, files: &mut HashMap<String, (NaiveDate, BufWriter<File>)>, line: Line) {
    let source = sanitize(&line.source);
    let current = files.get(&source).map(|(day, _)| *day);
    if current != Some(line.day) {
        let path = dir.join(file_name(&source, line.day));
        match OpenOptions::new().create(true).append(true).open(&path) {
            Ok(f) => {
                files.insert(source.clone(), (line.day, BufWriter::new(f)));
            }
            Err(e) => return log::warn!("[JsonlLogWriter] Could not open {}: {e}", path.display()),
        }
    }
    if let Some((_, w)) = files.get_mut(&source) {
        let _ = writeln!(w, "{}", line.json);
    }
}

fn file_name(source: &str, day: NaiveDate) -> String {
    format!("{source}-{}.jsonl", day.format("%Y-%m-%d"))
}

/// Keeps a source usable as part of a file name.
fn sanitize(source: &str) -> String {
    let s: String = source
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if s.is_empty() {
        "log".into()
    } else {
        s
    }
}

/// Removes this writer's files dated before `cutoff`. Anything else in the folder is left alone.
fn prune(dir: &Path, cutoff: NaiveDate) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if let Some(day) = file_day(&name) {
            if day < cutoff {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

fn file_day(name: &str) -> Option<NaiveDate> {
    let stem = name.strip_suffix(".jsonl")?;
    let date = stem.get(stem.len().checked_sub(10)?..)?;
    NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("overseer-logs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn line(source: &str, d: &str, json: &str) -> Line {
        Line {
            source: source.into(),
            day: day(d),
            json: json.into(),
        }
    }

    /// Runs the writer over `lines` until they're all written.
    fn write_all(dir: &Path, lines: Vec<Line>) {
        let (tx, rx) = mpsc::channel();
        for l in lines {
            tx.send(l).unwrap();
        }
        drop(tx);
        run(dir, 10_000, rx);
    }

    #[test]
    fn writes_one_line_per_entry_in_a_file_per_source_and_day() {
        let dir = temp_dir("split");
        write_all(
            &dir,
            vec![
                line("league", "2026-12-17", r#"{"a":1}"#),
                line("league", "2026-12-17", r#"{"a":2}"#),
                line("ingame", "2026-12-17", r#"{"b":1}"#),
                line("league", "2026-12-18", r#"{"a":3}"#),
            ],
        );
        let read = |n: &str| fs::read_to_string(dir.join(n)).unwrap();
        assert_eq!(read("league-2026-12-17.jsonl"), "{\"a\":1}\n{\"a\":2}\n");
        assert_eq!(read("ingame-2026-12-17.jsonl"), "{\"b\":1}\n");
        assert_eq!(read("league-2026-12-18.jsonl"), "{\"a\":3}\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn appends_to_a_file_from_an_earlier_run() {
        let dir = temp_dir("append");
        write_all(&dir, vec![line("league", "2026-12-17", "1")]);
        write_all(&dir, vec![line("league", "2026-12-17", "2")]);
        assert_eq!(
            fs::read_to_string(dir.join("league-2026-12-17.jsonl")).unwrap(),
            "1\n2\n"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_removes_only_old_log_files() {
        let dir = temp_dir("prune");
        fs::create_dir_all(&dir).unwrap();
        for n in [
            "league-2026-11-01.jsonl",
            "league-2026-12-17.jsonl",
            "notes.txt",
        ] {
            fs::write(dir.join(n), "x").unwrap();
        }
        prune(&dir, day("2026-12-03"));
        assert!(!dir.join("league-2026-11-01.jsonl").exists());
        assert!(dir.join("league-2026-12-17.jsonl").exists());
        assert!(dir.join("notes.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn odd_sources_still_make_a_safe_file_name() {
        assert_eq!(sanitize("../x y"), "xy");
        assert_eq!(sanitize("///"), "log");
    }

    #[test]
    fn entry_is_written_with_its_timestamp() {
        let e = LogEntry::new("league", json!({ "k": 1 }));
        let v: serde_json::Value = serde_json::to_value(&e).unwrap();
        assert_eq!(v["source"], "league");
        assert_eq!(v["payload"]["k"], 1);
        assert!(v["ts"].as_i64().unwrap() > 0);
    }
}
