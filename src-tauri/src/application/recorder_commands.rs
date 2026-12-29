use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use tauri::{State, Wry};
use tauri_plugin_store::Store;

use crate::application::features::cursor::service::MouseService;
use crate::application::features::recorder::config::default_folder;
use crate::application::features::recorder::status::{RecorderState, RecorderStatus};
use crate::application::features::youtube::service::YouTubeService;

#[tauri::command]
pub fn recorder_status(status: State<Arc<RecorderStatus>>) -> RecorderState {
    status.get()
}

#[tauri::command]
pub fn recorder_default_folder() -> String {
    default_folder().display().to_string()
}

/// The switch for saving where the mouse is. Off unless the user turned it on.
pub fn recorder_mouse_wanted(settings: &Store<Wry>) -> bool {
    settings
        .get("feature.Recorder.mouse")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Why some of the camera's keys were not saved in the last game, or null.
#[tauri::command]
pub fn recorder_mouse_keys_trouble(mouse: State<Arc<MouseService>>) -> Option<String> {
    mouse.keys_trouble()
}

/// Why the last game's mouse was not saved, or null.
#[tauri::command]
pub fn recorder_mouse_trouble(mouse: State<Arc<MouseService>>) -> Option<String> {
    mouse.trouble()
}

/// What `reveal_in_explorer` may open.
#[derive(Debug, PartialEq)]
enum RevealTarget {
    /// The recorder folder itself: created if missing, then opened.
    RecorderFolder(PathBuf),
    /// An existing folder inside the recorder folder: opened.
    Folder(PathBuf),
    /// An existing file: opened with it selected.
    File(PathBuf),
}

/// Lowercase, backslashes, no trailing separator, for comparing Windows paths.
fn norm(p: &str) -> String {
    p.trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Check a path from the frontend before it reaches explorer's command line. Only the
/// recorder folder, things inside it, and `known_files` (the recorder's last or current
/// file, which may sit in a folder that was the recorder folder earlier) are allowed.
fn check_reveal_target(
    path: &str,
    folder: &Path,
    known_files: &[String],
) -> Result<RevealTarget, String> {
    // `"` would end explorer's quoted `/select,"…"` argument early; Windows names cannot
    // contain it (or control characters) anyway
    if path.is_empty() || path.chars().any(|c| c == '"' || c.is_control()) {
        return Err(format!("not a valid path: {path}"));
    }
    let p = PathBuf::from(path.replace('/', "\\"));
    if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(format!("not an absolute path: {path}"));
    }

    let want = norm(path);
    let root = norm(&folder.display().to_string());
    if !root.is_empty() && want == root {
        return Ok(RevealTarget::RecorderFolder(p));
    }
    let inside = !root.is_empty() && want.starts_with(&format!("{root}\\"));
    let known = known_files.iter().any(|f| norm(f) == want);
    if !inside && !known {
        return Err(format!("not in the recorder folder: {path}"));
    }
    if p.is_file() {
        Ok(RevealTarget::File(p))
    } else if p.is_dir() {
        Ok(RevealTarget::Folder(p))
    } else {
        Err(format!("{path} no longer exists"))
    }
}

/// Open the recorder folder in Explorer (creating it first), or a folder inside it, or
/// select a recording in it.
#[tauri::command]
pub fn reveal_in_explorer(
    path: String,
    yt: State<Arc<YouTubeService>>,
    status: State<Arc<RecorderStatus>>,
) -> Result<(), String> {
    let s = status.get();
    let known: Vec<String> = s.last_file.into_iter().chain(s.current_file).collect();
    let target = check_reveal_target(&path, &yt.recorder_folder(), &known)?;

    let mut cmd = std::process::Command::new("explorer");
    match target {
        RevealTarget::File(p) => {
            // explorer parses its own command line: `/select,"C:\a b\c.mp4"` works, while the
            // quoting `arg` adds around the whole switch for a path with spaces makes it open
            // Documents instead. `check_reveal_target` has rejected any `"` in the path.
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.raw_arg(format!("/select,\"{}\"", p.display()));
            }
            #[cfg(not(windows))]
            cmd.arg(format!("/select,{}", p.display()));
        }
        RevealTarget::RecorderFolder(p) => {
            std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
            cmd.arg(&p);
        }
        RevealTarget::Folder(p) => {
            cmd.arg(&p);
        }
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("overseer-reveal-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub dir")).unwrap();
        std::fs::write(d.join("a game.mp4"), b"x").unwrap();
        d
    }

    #[test]
    fn allows_the_recorder_folder_even_if_missing() {
        let folder = PathBuf::from("Z:\\Nope\\Recordings");
        assert_eq!(
            check_reveal_target("z:/nope/recordings/", &folder, &[]),
            Ok(RevealTarget::RecorderFolder(PathBuf::from(
                "z:\\nope\\recordings\\"
            )))
        );
    }

    #[test]
    fn allows_existing_files_and_folders_inside() {
        let d = tmp();
        let file = d.join("a game.mp4").display().to_string();
        assert_eq!(
            check_reveal_target(&file, &d, &[]),
            Ok(RevealTarget::File(PathBuf::from(&file)))
        );
        let sub = d.join("sub dir").display().to_string();
        assert_eq!(
            check_reveal_target(&sub, &d, &[]),
            Ok(RevealTarget::Folder(PathBuf::from(&sub)))
        );
        assert!(check_reveal_target(&d.join("gone.mp4").display().to_string(), &d, &[]).is_err());
    }

    #[test]
    fn allows_known_files_outside_the_folder() {
        let d = tmp();
        let file = d.join("a game.mp4").display().to_string();
        let other = PathBuf::from("Z:\\Elsewhere");
        assert!(check_reveal_target(&file, &other, &[]).is_err());
        assert!(check_reveal_target(&file, &other, std::slice::from_ref(&file)).is_ok());
    }

    #[test]
    fn rejects_injection_relative_and_outside_paths() {
        let d = tmp();
        let root = d.display().to_string();
        for bad in [
            format!("{root}\\a game.mp4\" /root,C:\\Windows"),
            format!("{root}\\a\ngame.mp4"),
            "a game.mp4".to_string(),
            "/select,C:\\Windows".to_string(),
            format!("{root}\\..\\x"),
            format!("{root}x\\a game.mp4"),
            "C:\\Windows".to_string(),
            String::new(),
        ] {
            assert!(
                check_reveal_target(&bad, &d, &[]).is_err(),
                "{bad:?} should be rejected"
            );
        }
    }
}
