//! Freeing disk space: which uploaded recordings can be deleted locally.
//!
//! "Uploaded" only means YouTube received the file; it can still fail processing or reject the
//! video (for example a channel that is not verified cannot keep videos over 15 minutes). So a
//! recording is only deleted once YouTube reports its video as processed.

use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::uploads::{UploadEntry, UploadState};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupItem {
    pub path: String,
    pub size: u64,
    pub title: String,
    /// Why it is kept; none when it can be deleted.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupPlan {
    pub delete: Vec<CleanupItem>,
    pub keep: Vec<CleanupItem>,
}

impl CleanupPlan {
    pub fn bytes(&self) -> u64 {
        self.delete.iter().map(|i| i.size).sum()
    }
}

/// `statuses`: video id → YouTube's `status.uploadStatus` ("processed", "uploaded", "failed",
/// "rejected", "deleted"); an id YouTube did not return is gone from the channel.
/// `size_on_disk`: the file's current size, none when it no longer exists.
pub fn plan(
    entries: &[UploadEntry],
    statuses: &HashMap<String, String>,
    size_on_disk: impl Fn(&str) -> Option<u64>,
) -> CleanupPlan {
    let mut out = CleanupPlan::default();
    for e in entries.iter().filter(|e| e.state == UploadState::Done) {
        let Some(size) = size_on_disk(&e.path) else {
            continue;
        };
        let Some(id) = &e.video_id else { continue };
        let item = |reason: Option<String>| CleanupItem {
            path: e.path.clone(),
            size,
            title: e.title.clone().unwrap_or_default(),
            reason,
        };
        let reason = match statuses.get(id).map(String::as_str) {
            Some("processed") => None,
            Some("uploaded") => Some("YouTube is still processing it".to_string()),
            Some(other) => Some(format!("YouTube reports it as {other}")),
            None => Some("the video is no longer on your channel".to_string()),
        };
        // a file that changed size since the upload is not the uploaded video
        let reason = reason.or_else(|| {
            (size != e.size).then(|| "the file changed after it was uploaded".to_string())
        });
        match reason {
            None => out.delete.push(item(None)),
            r => out.keep.push(item(r)),
        }
    }
    out
}

/// The recording and the files the recorder keeps beside it that go with it. The game
/// summary stays (a few KB): the video plays from YouTube with its chapters and HUD notes.
pub fn files_of(video: &Path) -> Vec<PathBuf> {
    let stem = video.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    vec![
        video.to_path_buf(),
        video.with_file_name(format!("{stem}.chapters.txt")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::features::youtube::uploads::UploadBook;

    fn book() -> UploadBook {
        let mut b = UploadBook::default();
        for (p, id) in [
            ("a.mp4", "A"),
            ("b.mp4", "B"),
            ("c.mp4", "C"),
            ("d.mp4", "D"),
            ("e.mp4", "E"),
        ] {
            b.enqueue(p, 100, "private", 0);
            b.done(p, id, 1);
        }
        b.enqueue("q.mp4", 100, "private", 0); // still queued
        b
    }

    #[test]
    fn only_processed_videos_with_unchanged_files_are_deleted() {
        let statuses: HashMap<String, String> = [
            ("A", "processed"),
            ("B", "uploaded"),
            ("C", "rejected"),
            ("E", "processed"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let size = |p: &str| match p {
            "e.mp4" => Some(999), // changed since upload
            "gone.mp4" => None,
            _ => Some(100),
        };
        let p = plan(&book().entries, &statuses, size);
        assert_eq!(
            p.delete.iter().map(|i| i.path.as_str()).collect::<Vec<_>>(),
            vec!["a.mp4"]
        );
        assert_eq!(p.bytes(), 100);
        let reasons: Vec<(&str, &str)> = p
            .keep
            .iter()
            .map(|i| (i.path.as_str(), i.reason.as_deref().unwrap()))
            .collect();
        assert_eq!(
            reasons,
            vec![
                ("b.mp4", "YouTube is still processing it"),
                ("c.mp4", "YouTube reports it as rejected"),
                ("d.mp4", "the video is no longer on your channel"),
                ("e.mp4", "the file changed after it was uploaded"),
            ]
        );
    }

    #[test]
    fn files_already_deleted_are_skipped() {
        let statuses: HashMap<String, String> = [("A".to_string(), "processed".to_string())].into();
        let p = plan(&book().entries, &statuses, |_| None);
        assert!(p.delete.is_empty() && p.keep.is_empty());
    }

    #[test]
    fn the_summary_stays_for_playing_from_youtube() {
        let f = files_of(Path::new("C:\\Rec\\2026-12-15_20-35 Yunara.mp4"));
        assert_eq!(
            f,
            vec![
                PathBuf::from("C:\\Rec\\2026-12-15_20-35 Yunara.mp4"),
                PathBuf::from("C:\\Rec\\2026-12-15_20-35 Yunara.chapters.txt"),
            ]
        );
    }
}
