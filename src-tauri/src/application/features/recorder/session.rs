//! The recording loop: wait for a game, record it, then write its events as chapters.
//!
//! A game is detected through the Live Client API and the game window rather than LCU phases,
//! so turning the recorder on (or starting overseer) mid-game still records the rest of it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use tokio::time::sleep;

use super::chapters::{self, Roster};
use super::config::RecorderConfig;
use super::game_info;
use super::replay;
use super::room;
use super::status::RecorderStatus;
use crate::adapters::outbound::drive_room;
use crate::adapters::outbound::ffmpeg_chapter_writer::embed_chapters;
use crate::adapters::outbound::game_window;
use crate::adapters::outbound::live_client_api::LiveClientApi;
use crate::domain::ports::LcuApiPort;

/// How often it looks whether the next recording fits on its drive.
const ROOM_EVERY: Duration = Duration::from_secs(20);

/// The feature was turned off, or overseer is closing.
struct StopSignal {
    feature: Arc<AtomicBool>,
    status: Arc<RecorderStatus>,
}

impl StopSignal {
    fn is_set(&self) -> bool {
        self.feature.load(Ordering::SeqCst) || self.status.exiting()
    }
}

use super::chapters::LEAD_SECS as CHAPTER_LEAD_SECS;

/// The game in progress, from the League client.
pub(crate) struct CurrentGame {
    queue_id: i64,
    ranked: bool,
    queue_name: String,
    /// None when the client does not say.
    pub(crate) game_id: Option<i64>,
}

/// The queue and id of the game in progress, from the League client. None when the client
/// cannot be asked.
pub(crate) async fn current_game(lcu: &dyn LcuApiPort) -> Option<CurrentGame> {
    let session = lcu.get("/lol-gameflow/v1/session").await.ok()?;
    let game_id = session
        .pointer("/gameData/gameId")
        .and_then(serde_json::Value::as_i64)
        .filter(|&id| id > 0);
    let q = session.pointer("/gameData/queue")?;
    let id = q.get("id").and_then(serde_json::Value::as_i64)?;
    let ranked = q
        .get("isRanked")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let name = q
        .get("description")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("this queue")
        .to_string();
    Some(CurrentGame {
        queue_id: id,
        ranked,
        queue_name: name,
        game_id,
    })
}

pub async fn run(
    config: Arc<Mutex<RecorderConfig>>,
    status: Arc<RecorderStatus>,
    stop: Arc<AtomicBool>,
    lcu: Arc<dyn LcuApiPort>,
) {
    let stop = StopSignal {
        feature: stop,
        status: status.clone(),
    };
    let live = LiveClientApi::new();
    log::info!("recorder: waiting for a game");
    status.waiting();
    let mut looked: Option<Instant> = None;

    while !stop.is_set() {
        if looked.is_none_or(|t| t.elapsed() >= ROOM_EVERY) {
            look_for_room(&config, &status).await;
            looked = Some(Instant::now());
        }
        if let Ok(me) = live.active_player_name().await {
            if game_window::exists() {
                let cfg = config.lock().unwrap().clone();
                let game = current_game(lcu.as_ref()).await;
                let skip = match &game {
                    Some(g) if cfg.ranked_only && !g.ranked => Some(g.queue_name.clone()),
                    // the client cannot be asked: record rather than miss a ranked game
                    _ => None,
                };
                look_for_room(&config, &status).await;
                let result = match skip {
                    Some(name) => {
                        log::info!("recorder: not recording {name}: ranked games only");
                        status.finished(
                            None,
                            format!("Not recorded: {name} is not ranked (ranked games only)"),
                        );
                        None
                    }
                    None => Some(
                        record_game(
                            &live,
                            &cfg,
                            &me,
                            &status,
                            &stop,
                            game.as_ref().map(|g| g.queue_id),
                            game.as_ref().and_then(|g| g.game_id),
                        )
                        .await,
                    ),
                };
                match result {
                    None => {}
                    Some(result) => match result {
                        Ok((path, message)) => {
                            log::info!("recorder: {message}");
                            status.finished(Some(&path), message);
                            if cfg.download_replay {
                                let queue_id = game.as_ref().map(|g| g.queue_id);
                                let game_id = game.as_ref().and_then(|g| g.game_id);
                                tauri::async_runtime::spawn(fetch_replay(
                                    lcu.clone(),
                                    path,
                                    game_id,
                                    queue_id,
                                ));
                            }
                        }
                        Err(e) => {
                            log::error!("recorder: {e:#}");
                            status.finished(None, format!("Recording failed: {e:#}"));
                        }
                    },
                }
                status.waiting();
                looked = None;
                // one recording per game: wait for the window to close
                while !stop.is_set() && game_window::exists() {
                    sleep(Duration::from_secs(2)).await;
                }
                continue;
            }
        }
        sleep(Duration::from_secs(2)).await;
    }

    status.off();
    log::info!("recorder: stopped");
}

/// Tells the player when the next recording may not fit.
async fn look_for_room(config: &Mutex<RecorderConfig>, status: &RecorderStatus) {
    let cfg = config.lock().unwrap().clone();
    let warning = tokio::task::spawn_blocking(move || room::warning(&cfg)).await;
    let warning = warning.ok().flatten();
    if let Some(w) = warning.as_ref().filter(|_| status.get().room.is_none()) {
        log::warn!("recorder: {w}");
    }
    status.room(warning);
}

/// Download the replay of the game just recorded at `video` and link it to the recording.
/// Runs in the background: the replay is ready a minute or two after the game.
async fn fetch_replay(
    lcu: Arc<dyn LcuApiPort>,
    video: PathBuf,
    game_id: Option<i64>,
    queue_id: Option<i64>,
) {
    let game_id = match game_id {
        Some(id) => id,
        None => match replay::game_id_now(lcu.as_ref()).await {
            Some(id) => id,
            None => {
                log::warn!(
                    "replay: no game id for {}; not downloading",
                    video.display()
                );
                return;
            }
        },
    };
    log::info!("replay: waiting for the replay of game {game_id}");
    match replay::fetch_and_link(
        lcu.as_ref(),
        &replay::REQUESTS,
        &video,
        game_id,
        queue_id,
        replay::Timing::default(),
    )
    .await
    {
        Ok(rofl) => log::info!("replay: saved {}", rofl.display()),
        Err(e) => log::warn!("replay: {e:#}"),
    }
}

async fn record_game(
    live: &LiveClientApi,
    cfg: &RecorderConfig,
    me: &str,
    status: &RecorderStatus,
    stop: &StopSignal,
    queue_id: Option<i64>,
    game_id: Option<i64>,
) -> Result<(PathBuf, String)> {
    let (width, height) = wait_for_window_size(stop).await?;
    let mut players = live.player_list().await.unwrap_or_default();
    let mut roster = Roster::new(me, &players);

    std::fs::create_dir_all(&cfg.folder)
        .map_err(|e| anyhow!("cannot create {}: {e}", cfg.folder.display()))?;
    let champion = roster
        .my_champion()
        .filter(|c| !c.is_empty())
        .unwrap_or("League");
    let name = format!(
        "{} {}",
        chrono::Local::now().format("%Y-%m-%d_%H-%M"),
        sanitize(champion)
    );
    let path = unique_path(&cfg.folder, &name);

    let (out_w, out_h) = cfg.output_size(width, height);
    let settings = obs::settings(cfg, (width, height), (out_w, out_h), &path);
    log::info!(
        "recorder: {width}x{height} -> {out_w}x{out_h} @ {} fps, CQP {}, {}",
        cfg.fps,
        cfg.cqp(),
        path.display()
    );

    // "recording" from here, so closing overseer waits for this game to be saved
    status.recording(&path);
    let recorder = tokio::task::spawn_blocking(move || obs::start(settings)).await??;
    let started = Instant::now();
    let started_at = chrono::Local::now().to_rfc3339();
    // the game clock read during the loading screen means nothing, so it is sampled all game
    // and the offset worked out at the end
    let mut clock: Vec<(f64, f64)> = Vec::new();

    let mut events = Vec::new();
    let mut window_missing = 0;
    let mut ticks: u32 = 0;
    loop {
        ticks += 1;
        sleep(Duration::from_secs(1)).await;
        if stop.is_set() {
            break;
        }
        if let Ok(ev) = live.events().await {
            events = ev;
        }
        if let Ok(t) = live.game_time().await {
            clock.push((started.elapsed().as_secs_f64(), t));
        }
        // scores for the game summary, and the roster if it was not ready at the start
        if roster.my_champion().is_none() || ticks.is_multiple_of(5) {
            if let Ok(list) = live.player_list().await {
                if roster.my_champion().is_none() {
                    roster = Roster::new(me, &list);
                }
                players = list;
            }
        }
        if game_window::exists() {
            window_missing = 0;
        } else {
            window_missing += 1;
            if window_missing >= 3 {
                break;
            }
        }
    }

    let duration = started.elapsed().as_secs_f64();
    status.saving(&path);
    tokio::task::spawn_blocking(move || obs::stop(recorder)).await?;

    if !path.exists() {
        bail!("the recorder wrote no file at {}", path.display());
    }

    // game time at the start of the video (negative: the video starts during loading)
    let offset = game_info::clock_offset(&clock).unwrap_or(0.0);
    let chapters = chapters::build(&events, &roster, offset, duration, CHAPTER_LEAD_SECS);
    let count = chapters.len();
    let mut info = game_info::build(me, &players, &events, &chapters, &started_at, duration);
    info.game_start_s = game_info::clock_offset(&clock).map(|o| -o);
    info.queue_id = queue_id;
    info.game_id = game_id;
    if let Err(e) = game_info::write(&path, &info) {
        log::warn!("recorder: could not write the game summary: {e:#}");
    }
    let meta = chapters::to_ffmetadata(&chapters, duration);
    let video = path.clone();
    let message =
        match tokio::task::spawn_blocking(move || embed_chapters(&video, &meta, drive_room::free))
            .await?
        {
            Ok(()) => format!("Saved {} with {count} chapters", path.display()),
            Err(e) => format!("Saved {} without chapters: {e:#}", path.display()),
        };
    Ok((path, message))
}

async fn wait_for_window_size(stop: &StopSignal) -> Result<(u32, u32)> {
    for _ in 0..60 {
        if let Some(size) = game_window::client_size() {
            return Ok(size);
        }
        if stop.is_set() || !game_window::exists() {
            break;
        }
        sleep(Duration::from_millis(500)).await;
    }
    bail!("could not read the game window's size (minimized?)")
}

/// libobs, which records the game window: Windows only.
#[cfg(windows)]
mod obs {
    use std::path::Path;

    use anyhow::{anyhow, bail, Result};
    use libobs_recorder::settings::{
        AudioSource, Framerate, RateControl, RecorderSettings, Resolution, Window,
    };
    use libobs_recorder::Recorder as ObsRecorder;

    use super::RecorderConfig;
    use crate::adapters::outbound::game_window::{WINDOW_CLASS, WINDOW_PROCESS, WINDOW_TITLE};

    pub fn settings(
        cfg: &RecorderConfig,
        (width, height): (u32, u32),
        (out_w, out_h): (u32, u32),
        path: &Path,
    ) -> RecorderSettings {
        let mut settings = RecorderSettings::new(
            Window::new(
                WINDOW_TITLE,
                Some(WINDOW_CLASS.into()),
                Some(WINDOW_PROCESS.into()),
            ),
            Resolution::new(width, height),
            Resolution::new(out_w, out_h),
            path,
        );
        settings.set_framerate(Framerate::new(cfg.fps, 1));
        settings.set_rate_control(RateControl::CQP(cfg.cqp()));
        settings.set_audio_source(AudioSource::APPLICATION);
        settings
    }

    pub fn start(settings: RecorderSettings) -> Result<ObsRecorder> {
        let exe = std::env::current_exe()?
            .parent()
            .ok_or_else(|| anyhow!("overseer.exe has no folder"))?
            .join("libobs")
            .join("extprocess_recorder.exe");
        if !exe.exists() {
            bail!(
                "{} is missing; rebuild overseer so libobs is copied next to it",
                exe.display()
            );
        }

        let mut rec = ObsRecorder::new_with_paths(Some(&exe), None, None, None)
            .map_err(|e| anyhow!("starting the recorder process: {e}"))?;
        if let Err(e) = rec.configure(&settings) {
            let _ = rec.shutdown();
            bail!("configuring the recorder: {e}");
        }
        log::info!(
            "recorder: adapter {:?}, encoder {:?}",
            rec.adapter_info(),
            rec.selected_encoder()
        );
        if let Err(e) = rec.start_recording() {
            let _ = rec.stop_recording();
            let _ = rec.shutdown();
            bail!("starting the recording: {e}");
        }
        Ok(rec)
    }

    pub fn stop(mut rec: ObsRecorder) {
        if let Err(e) = rec.stop_recording() {
            log::error!("recorder: stop_recording failed: {e}");
        }
        if let Err(e) = rec.shutdown() {
            // the recorder process often exits before answering the final Exit (EOF): harmless
            log::info!("recorder: shutdown: {e}");
        }
    }
}

/// Elsewhere there is no libobs: starting a recording fails with a message saying so.
#[cfg(not(windows))]
mod obs {
    use std::path::Path;

    use anyhow::{bail, Result};

    use super::RecorderConfig;

    pub struct Settings;
    pub struct Recorder;

    pub fn settings(_: &RecorderConfig, _: (u32, u32), _: (u32, u32), _: &Path) -> Settings {
        Settings
    }

    pub fn start(_: Settings) -> Result<Recorder> {
        bail!("recording is only supported on Windows")
    }

    pub fn stop(_: Recorder) {}
}

fn sanitize(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .collect()
}

fn unique_path(folder: &Path, name: &str) -> PathBuf {
    let mut path = folder.join(format!("{name}.mp4"));
    let mut n = 2;
    while path.exists() {
        path = folder.join(format!("{name} ({n}).mp4"));
        n += 1;
    }
    path
}
