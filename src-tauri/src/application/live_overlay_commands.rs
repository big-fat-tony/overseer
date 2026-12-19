//! Live review overlay: analyses a recording while it plays and passes the output to the player
//! line by line as `live-overlay` events (`{ path, run, line }`; each line is one JSON message, see
//! `tools/live/live.py`'s docstring). The analysis runs in-process (`overseer_live::engine`, crates/live, ONNX
//! models on the GPU); `"engine": "python"` in `tools/live/live.config.json` runs the research
//! service `live.py` instead. One session at a time: starting another stops the last.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::application::features::youtube::service::YouTubeService;
use crate::application::jungle_camps_live::CampsLive;
use crate::domain::sync_ext::LockExt;
use overseer_live::engine::{self, Cmd, Config, Models, RunOpts};

const EVENT: &str = "live-overlay";

#[derive(Default)]
pub struct LiveOverlay {
    running: Mutex<Option<Running>>,
    /// the in-process engine's models, loaded by the first session and kept (a restart after a
    /// pause or seek then starts at once); the running session holds the lock
    models: Arc<Mutex<Option<Models>>>,
}

struct Running {
    path: String,
    how: How,
}

enum How {
    Python { child: Child, stdin: ChildStdin },
    Rust { cmds: Sender<Cmd> },
}

impl Drop for Running {
    fn drop(&mut self) {
        match &mut self.how {
            How::Python { child, .. } => {
                let _ = child.kill();
                let _ = child.wait();
            }
            How::Rust { cmds } => {
                let _ = cmds.send(Cmd::Stop);
            }
        }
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
    let cfg = Config::load(&engine::default_tools()).map_err(|e| format!("{e:#}"))?;
    let run = run.unwrap_or(0);
    let start = start.max(0.0);
    // replacing the last session drops it, which stops it
    *live.running.lock_or_recover() = None;
    let how = if cfg.engine == "python" {
        start_python(&path, start, run, app)?
    } else {
        start_rust(cfg, &path, start, run, app, live.models.clone())
    };
    *live.running.lock_or_recover() = Some(Running { path, how });
    Ok(())
}

/// Sends the session's lines to the player, the jungle camp tracker riding on the jungle layer's
/// readings (jungle_camps_live.rs), then a final "stopped".
struct Out {
    app: AppHandle,
    path: String,
    run: u64,
    camps: CampsLive,
}

impl Out {
    fn line(&mut self, line: String) {
        let line = self.camps.on_line(&line).unwrap_or(line);
        let _ = self.app.emit(
            EVENT,
            Line {
                path: &self.path,
                run: self.run,
                line: &line,
            },
        );
    }

    fn stopped(&self) {
        let end = r#"{"type":"status","state":"stopped"}"#;
        let _ = self.app.emit(
            EVENT,
            Line {
                path: &self.path,
                run: self.run,
                line: end,
            },
        );
    }
}

fn start_rust(
    cfg: Config,
    path: &str,
    start: f64,
    run: u64,
    app: AppHandle,
    models: Arc<Mutex<Option<Models>>>,
) -> How {
    let (tx, rx) = channel();
    let mut out = Out {
        app,
        path: path.to_string(),
        run,
        camps: CampsLive::new(),
    };
    let recording = PathBuf::from(path);
    let spawned = std::thread::Builder::new()
        .name("live-overlay".into())
        .spawn(move || {
            // waits here for a stopping session to let go of the models
            let mut models = models.lock_or_recover();
            if models.is_none() {
                match Models::load(&cfg) {
                    Ok(m) => *models = Some(m),
                    Err(e) => {
                        log::warn!("live overlay: models: {e:#}");
                        let msg = serde_json::json!({"type": "error", "message": format!("{e:#}")});
                        out.line(msg.to_string());
                        out.stopped();
                        return;
                    }
                }
            }
            let Some(m) = models.as_mut() else { return };
            let opts = RunOpts {
                start,
                ..Default::default()
            };
            if let Err(e) = engine::run(&cfg, m, &recording, opts, &rx, &mut |v| {
                out.line(v.to_string())
            }) {
                log::warn!("live overlay: {e:#}");
            }
            out.stopped();
        });
    if let Err(e) = spawned {
        log::warn!("live overlay: no thread: {e}");
    }
    How::Rust { cmds: tx }
}

fn start_python(path: &str, start: f64, run: u64, app: AppHandle) -> Result<How, String> {
    let (python, script) = service(&live_dir())?;
    let mut cmd = Command::new(python);
    cmd.arg(script)
        .arg(path)
        .arg("--start")
        .arg(format!("{start:.3}"))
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
    let mut out = Out {
        app,
        path: path.to_string(),
        run,
        camps: CampsLive::new(),
    };
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if line.starts_with('{') {
                out.line(line);
            }
        }
        out.stopped();
    });
    Ok(How::Python { child, stdin })
}

/// Tells the running session where the video is (`playhead`) or to start over (`seek`).
#[tauri::command]
pub fn live_overlay_send(
    path: String,
    cmd: String,
    t: f64,
    live: State<LiveOverlay>,
) -> Result<(), String> {
    let c = match cmd.as_str() {
        "playhead" => Cmd::Playhead(t),
        "seek" => Cmd::Seek(t),
        _ => return Err(format!("unknown command {cmd}")),
    };
    let mut running = live.running.lock_or_recover();
    let Some(r) = running.as_mut().filter(|r| r.path == path) else {
        return Ok(());
    };
    let gone = match &mut r.how {
        How::Python { stdin, .. } => {
            let msg = serde_json::json!({ "cmd": cmd, "t": t });
            writeln!(stdin, "{msg}")
                .and_then(|_| stdin.flush())
                .is_err()
        }
        How::Rust { cmds } => cmds.send(c).is_err(),
    };
    if gone {
        *running = None; // the session has ended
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
