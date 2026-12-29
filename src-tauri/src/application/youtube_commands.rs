use serde_json::Value;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

use crate::application::features::youtube::cleanup::CleanupPlan;
use crate::application::features::youtube::metadata::ReviewNote;
use crate::application::features::youtube::retry::Note;
use crate::application::features::youtube::service::{
    CleanupDone, RecordingRow, ReviewOnVideo, YouTubeService, YouTubeStatus,
};
use crate::application::features::youtube::uploads::Enqueued;
use crate::domain::feature::FeatureId;
use crate::domain::feature_manager::FeatureManager;

/// A finished review onto its recording's YouTube video (see [`YouTubeService::add_review`]).
#[tauri::command]
pub async fn youtube_add_review(
    path: String,
    review: ReviewNote,
    yt: State<'_, Arc<YouTubeService>>,
) -> Result<ReviewOnVideo, String> {
    Ok(yt.add_review(&path, review).await)
}

#[tauri::command]
pub fn youtube_status(yt: State<Arc<YouTubeService>>) -> YouTubeStatus {
    yt.status()
}

/// The client ID is a setting; the secret goes to the Windows Credential Manager.
/// An empty secret leaves the stored one as it is.
#[tauri::command]
pub fn youtube_save_client(
    client_id: String,
    client_secret: String,
    yt: State<Arc<YouTubeService>>,
    features: State<Arc<FeatureManager>>,
) -> Result<(), String> {
    features
        .set_feature_setting(
            FeatureId::YouTube,
            "clientId",
            Value::String(client_id.trim().to_string()),
        )
        .map_err(|e| e.to_string())?;
    if !client_secret.trim().is_empty() {
        yt.set_client_secret(&client_secret)
            .map_err(|e| format!("{e:#}"))?;
    }
    Ok(())
}

/// Saves a Riot Games API key in the credential store after checking it with Riot.
#[tauri::command]
pub async fn youtube_save_riot_key(
    key: String,
    yt: State<'_, Arc<YouTubeService>>,
) -> Result<usize, String> {
    yt.set_riot_key(&key).await.map_err(|e| format!("{e:#}"))
}

/// Opens Google's consent page in the browser and waits (up to 5 minutes) for the answer.
/// Returns the channel's name.
#[tauri::command]
pub async fn youtube_sign_in(yt: State<'_, Arc<YouTubeService>>) -> Result<String, String> {
    yt.inner()
        .clone()
        .sign_in()
        .await
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn youtube_sign_out(yt: State<'_, Arc<YouTubeService>>) -> Result<(), String> {
    yt.inner()
        .clone()
        .sign_out()
        .await
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn youtube_recordings(
    yt: State<'_, Arc<YouTubeService>>,
) -> Result<Vec<RecordingRow>, String> {
    Ok(yt.inner().clone().recordings().await)
}

/// Queue one recording. Returns what happened: "added", "requeued", "queued" or the
/// video's URL when it was already uploaded.
#[tauri::command]
pub fn youtube_upload(path: String, yt: State<Arc<YouTubeService>>) -> Result<String, String> {
    match yt.enqueue(&path).map_err(|e| format!("{e:#}"))? {
        Enqueued::Added => Ok("added".into()),
        Enqueued::Requeued => Ok("requeued".into()),
        Enqueued::AlreadyQueued => Ok("queued".into()),
        Enqueued::AlreadyUploaded(url) => Ok(url),
    }
}

/// Ask YouTube about every uploaded video now; ones deleted or rejected become failed uploads
/// that can be uploaded again. Returns how many were found gone.
#[tauri::command]
pub async fn youtube_check_uploads(yt: State<'_, Arc<YouTubeService>>) -> Result<usize, String> {
    yt.inner()
        .check_uploads(true)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// Which uploaded recordings could be deleted from disk, and which are kept and why.
#[tauri::command]
pub async fn youtube_cleanup_preview(
    yt: State<'_, Arc<YouTubeService>>,
) -> Result<CleanupPlan, String> {
    yt.inner()
        .clone()
        .cleanup_plan()
        .await
        .map_err(|e| format!("{e:#}"))
}

/// Delete these uploaded recordings from disk (checked against YouTube again first).
#[tauri::command]
pub async fn youtube_cleanup(
    paths: Vec<String>,
    yt: State<'_, Arc<YouTubeService>>,
) -> Result<CleanupDone, String> {
    yt.inner()
        .clone()
        .cleanup(&paths)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// Open a recording in the default video player.
#[tauri::command]
pub fn youtube_play(path: String, yt: State<Arc<YouTubeService>>) -> Result<(), String> {
    yt.play(&path).map_err(|e| format!("{e:#}"))
}

/// Lets the app's own video player read one recording (through the asset protocol, which
/// allows nothing else). The page then loads it with `convertFileSrc(path)`.
#[tauri::command]
pub fn allow_video(
    app: AppHandle,
    path: String,
    yt: State<Arc<YouTubeService>>,
) -> Result<(), String> {
    let p = yt.check_recording(&path).map_err(|e| format!("{e:#}"))?;
    app.asset_protocol_scope()
        .allow_file(p)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn youtube_reupload(path: String, yt: State<Arc<YouTubeService>>) -> bool {
    yt.reupload(&path)
}

#[tauri::command]
pub fn youtube_retry(path: String, anyway: bool, yt: State<Arc<YouTubeService>>) -> bool {
    yt.retry(&path, anyway)
}

#[tauri::command]
pub fn youtube_retry_all(yt: State<Arc<YouTubeService>>) -> usize {
    yt.retry_all()
}

/// What the video list says about every upload that is not done.
#[tauri::command]
pub fn youtube_upload_notes(yt: State<Arc<YouTubeService>>) -> Vec<Note> {
    yt.notes()
}

#[tauri::command]
pub fn youtube_remove(path: String, yt: State<Arc<YouTubeService>>) -> bool {
    yt.remove(&path)
}

/// Replace a recording on disk with its edited version (loading screen cut, panels drawn in),
/// without uploading it. Runs in the uploader, between uploads.
#[tauri::command]
pub fn youtube_edit_locally(path: String, yt: State<Arc<YouTubeService>>) -> Result<(), String> {
    yt.edit_locally(&path).map_err(|e| format!("{e:#}"))
}

/// Where the player plays a recording from: the file, or YouTube once the file is gone.
#[tauri::command]
pub async fn youtube_video_source(
    path: String,
    yt: State<'_, Arc<YouTubeService>>,
) -> Result<crate::application::features::youtube::service::VideoSource, String> {
    yt.source(&path).await.map_err(|e| format!("{e:#}"))
}

/// Rebuild a recording's missing game details (and chapters) from the League client's match
/// history; returns how many chapters it got.
#[tauri::command]
pub async fn youtube_rebuild_details(
    path: String,
    yt: State<'_, Arc<YouTubeService>>,
) -> Result<usize, String> {
    yt.rebuild_details(&path)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// Where a recording's review overlay lives: beside it, `<name>.overlay.json` (see
/// docs/overlay-format.md for the format).
fn overlay_path(recording: &std::path::Path) -> std::path::PathBuf {
    recording.with_extension("overlay.json")
}

/// A recording's review overlay (rings, ability rows, warnings drawn over the video while it
/// plays), as the file's JSON text, or nothing when there is none.
#[tauri::command]
pub fn review_overlay(
    path: String,
    yt: State<Arc<YouTubeService>>,
) -> Result<Option<String>, String> {
    // only beside a recording the app knows; a recording that's gone has no overlay to show
    let Ok(p) = yt.check_recording(&path) else {
        return Ok(None);
    };
    let file = overlay_path(p);
    if !file.is_file() {
        return Ok(None);
    }
    std::fs::read_to_string(&file)
        .map(Some)
        .map_err(|e| format!("{}: {e}", file.display()))
}

#[cfg(test)]
mod overlay_tests {
    use super::overlay_path;
    use std::path::Path;

    #[test]
    fn the_overlay_sits_beside_the_recording() {
        assert_eq!(
            overlay_path(Path::new(r"A:\Videos\2026-12-18_17-03 Ashe.mp4")),
            Path::new(r"A:\Videos\2026-12-18_17-03 Ashe.overlay.json")
        );
    }
}
