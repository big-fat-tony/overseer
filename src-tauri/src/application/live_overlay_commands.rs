//! Live review overlay: analyses a recording while it plays and passes the output to the player
//! line by line as `live-overlay` events (`{ path, run, line }`; each line is one JSON message, see
//! `overseer_live::engine`). The analysis runs in-process (crates/live, ONNX models on the GPU).
//! One session at a time: starting another stops the last.

use std::path::PathBuf;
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
    cmds: Sender<Cmd>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.cmds.send(Cmd::Stop);
    }
}

#[derive(Clone, Serialize)]
struct Line<'a> {
    path: &'a str,
    /// the player's number for this session, so a late line from a stopped one is ignored
    run: u64,
    line: &'a str,
}

/// Whether the models are on this computer (overseer ships none): without them the player doesn't
/// offer the overlay. A config that can't be read is said when the analysis starts.
#[tauri::command]
pub async fn live_overlay_ready() -> bool {
    let load = || Config::load(&engine::default_tools()).map(|cfg| cfg.ready());
    let ready = tauri::async_runtime::spawn_blocking(load).await;
    matches!(ready, Ok(Ok(true) | Err(_)))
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
    if !cfg.ready() {
        return Err("The live analysis needs models that are not on this computer. They are not part of Overseer.".into());
    }
    let run = run.unwrap_or(0);
    let start = start.max(0.0);
    // replacing the last session drops it, which stops it
    *live.running.lock_or_recover() = None;
    let cmds = start_rust(cfg, &path, start, run, app, live.models.clone());
    *live.running.lock_or_recover() = Some(Running { path, cmds });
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
) -> Sender<Cmd> {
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
    tx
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
    if r.cmds.send(c).is_err() {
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
