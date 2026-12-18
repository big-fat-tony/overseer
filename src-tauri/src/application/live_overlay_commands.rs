//! Live review overlay: runs the analysis service (`tools/live/live.py`, Python with the vision
//! model) on a recording while it plays, and passes its output to the player line by line as
//! `live-overlay` events (`{ path, line }`; each line is one JSON message, see the service's
//! docstring). One session at a time: starting another stops the last.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::application::features::youtube::service::YouTubeService;
use crate::domain::sync_ext::LockExt;

const EVENT: &str = "live-overlay";

#[derive(Default)]
pub struct LiveOverlay {
    running: Mutex<Option<Running>>,
}

struct Running {
    path: String,
    child: Child,
    stdin: ChildStdin,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Clone, Serialize)]
struct Line<'a> {
    path: &'a str,
    /// the player's number for this session, so a late line from a stopped one is ignored
    run: u64,
    line: &'a str,
}

/// Where the service lives: `OVERSEER_LIVE_DIR`, else `tools/live` in the source tree this app
/// was built from (the venv with the GPU packages is set up there, not bundled).
fn live_dir() -> PathBuf {
    std::env::var_os("OVERSEER_LIVE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("tools")
                .join("live")
        })
}

/// The venv's Python, and the service script; an error says what is missing.
fn service(dir: &Path) -> Result<(PathBuf, PathBuf), String> {
    let python = dir.join(".venv").join("Scripts").join("python.exe");
    let script = dir.join("live.py");
    if !script.is_file() {
        return Err(format!("no analysis service at {}", script.display()));
    }
    if !python.is_file() {
        return Err(format!(
            "no Python for the analysis (set up {})",
            dir.join(".venv").display()
        ));
    }
    Ok((python, script))
}

/// Starts analysing `path` from `start` seconds (stopping any other session); its lines carry `run`.
#[tauri::command]
pub fn live_overlay_start(
    path: String,
    start: f64,
    run: Option<u64>,
    app: AppHandle,
    yt: State<Arc<YouTubeService>>,
    live: State<LiveOverlay>,
) -> Result<(), String> {
    yt.check_recording(&path).map_err(|e| format!("{e:#}"))?;
    let (python, script) = service(&live_dir())?;
    let mut cmd = Command::new(python);
    cmd.arg(script)
        .arg(&path)
        .arg("--start")
        .arg(format!("{:.3}", start.max(0.0)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not start Python: {e}"))?;
    let stdin = child.stdin.take().ok_or("no stdin")?;
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let run = run.unwrap_or(0);
    // replacing the last session drops it, which kills its process
    *live.running.lock_or_recover() = Some(Running {
        path: path.clone(),
        child,
        stdin,
    });
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if line.starts_with('{') {
                let _ = app.emit(
                    EVENT,
                    Line {
                        path: &path,
                        run,
                        line: &line,
                    },
                );
            }
        }
        let end = r#"{"type":"status","state":"stopped"}"#;
        let _ = app.emit(
            EVENT,
            Line {
                path: &path,
                run,
                line: end,
            },
        );
    });
    Ok(())
}

/// Tells the running session where the video is (`playhead`) or to start over (`seek`).
#[tauri::command]
pub fn live_overlay_send(
    path: String,
    cmd: String,
    t: f64,
    live: State<LiveOverlay>,
) -> Result<(), String> {
    if cmd != "playhead" && cmd != "seek" {
        return Err(format!("unknown command {cmd}"));
    }
    let mut running = live.running.lock_or_recover();
    let Some(r) = running.as_mut().filter(|r| r.path == path) else {
        return Ok(());
    };
    let msg = serde_json::json!({ "cmd": cmd, "t": t });
    if writeln!(r.stdin, "{msg}")
        .and_then(|_| r.stdin.flush())
        .is_err()
    {
        *running = None; // the service has gone
    }
    Ok(())
}

/// Stops the session for `path` (any session when `path` is empty).
#[tauri::command]
pub fn live_overlay_stop(path: String, live: State<LiveOverlay>) {
    let mut running = live.running.lock_or_recover();
    if running
        .as_ref()
        .is_some_and(|r| path.is_empty() || r.path == path)
    {
        *running = None;
    }
}

#[cfg(test)]
mod tests {
    use super::service;

    #[test]
    fn a_missing_venv_is_reported_not_spawned() {
        let dir = std::env::temp_dir().join("overseer-live-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("live.py"), "").unwrap();
        let err = service(&dir).unwrap_err();
        assert!(err.starts_with("no Python"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_script_is_reported() {
        let dir = std::env::temp_dir().join("overseer-live-test-none");
        let err = service(&dir).unwrap_err();
        assert!(err.starts_with("no analysis service"), "{err}");
    }
}
