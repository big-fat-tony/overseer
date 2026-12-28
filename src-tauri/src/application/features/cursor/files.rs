//! One file per match, `<match id>.mouse`. While playing it is a `.part`: whole up to a few seconds
//! ago at any moment, so that what a crash leaves behind can still be put in its place later.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::format::{self, Record};

const DONE: &str = "mouse";
const PART: &str = "part";
/// A `.part` nobody wrote to for so long is left over, not at work.
const LEFT_OVER: Duration = Duration::from_secs(60);

pub fn part(dir: &Path, started: u64) -> PathBuf {
    dir.join(format!("{started}.{PART}"))
}

/// Puts a finished or left over `.part` in its place: with the match it belongs to, after what there
/// is of that match already. One without a position is thrown away.
pub fn keep(part: &Path) -> io::Result<()> {
    let bytes = fs::read(part)?;
    let (records, whole) = match format::read(&bytes) {
        Ok(r) => r,
        // cut off before anything was in it
        Err(_) if bytes.len() < format::head().len() => Default::default(),
        // of another version: not ours to judge
        Err(_) => return Ok(()),
    };
    if records.iter().any(|r| matches!(r, Record::Moves(_))) {
        place(part, &records, &bytes[..whole])?;
    }
    fs::remove_file(part)
}

fn place(part: &Path, records: &[Record], bytes: &[u8]) -> io::Result<()> {
    let id = records.iter().find_map(|r| match r {
        Record::Match(id) => Some(*id),
        _ => None,
    });
    let began = part.file_stem().unwrap_or_default().to_string_lossy();
    let mut name = match id {
        Some(id) => part.with_file_name(format!("{id}.{DONE}")),
        // the League client never said: by the time it began, so that it is not lost
        None => part.with_file_name(format!("unknown-{began}.{DONE}")),
    };
    let mut all = bytes.to_vec();
    if let Ok(before) = fs::read(&name) {
        match format::read(&before) {
            Ok((known, whole)) => {
                let run = records.iter().find(|r| matches!(r, Record::Run(_)));
                if run.is_some_and(|r| known.contains(r)) {
                    return Ok(());
                }
                all = before[..whole].to_vec();
                all.extend_from_slice(&bytes[format::head().len()..]);
            }
            // of another version: it stays as it is
            Err(_) => name = part.with_file_name(format!("{began}-{}", file_name(&name))),
        }
    }
    // whole under another name first: whoever reads it sees the old one or the new one
    let new = part.with_extension("new");
    fs::write(&new, all)?;
    fs::rename(&new, &name)
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// What a crash left behind.
pub fn keep_left_over(dir: &Path) {
    let Ok(files) = fs::read_dir(dir) else {
        return;
    };
    for f in files.flatten() {
        let path = f.path();
        let age = f.metadata().and_then(|m| m.modified());
        let old = age.is_ok_and(|t| t.elapsed().is_ok_and(|e| e > LEFT_OVER));
        if old && path.extension().is_some_and(|e| e == PART) {
            // (another time then)
            let _ = keep(&path);
        }
    }
}

/// The file of a match as it is, for the 3D replay, which reads it. Empty: there is none.
pub fn of(dir: &Path, match_id: u64) -> io::Result<Vec<u8>> {
    match fs::read(dir.join(format!("{match_id}.{DONE}"))) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        r => r,
    }
}
