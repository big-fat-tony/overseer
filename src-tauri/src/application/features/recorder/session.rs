//! The recording loop: wait for a game, record it, then write its events as chapters.
//!
//! A game is detected through the Live Client API and the game window rather than LCU phases,
//! so turning the recorder on (or starting overseer) mid-game still records the rest of it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use tokio::time::sleep;

use super::chapters::{self, Roster};
use super::child::Child;
use super::config::RecorderConfig;
use super::ending::{self, Ending};
use super::game_info;
use super::keeper::{Keeper, Part};
use super::parts::{self, Saved};
use super::replay;
use super::room;
use super::status::RecorderStatus;
use super::worker::{Outside, Worker};
use crate::adapters::outbound::drive_room;
use crate::adapters::outbound::ffmpeg_chapter_writer::embed_chapters;
use crate::adapters::outbound::game_window;
use crate::adapters::outbound::live_client_api::LiveClientApi;
use crate::application::features::youtube::{probe, retry};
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

/// Closing the file of a long game takes a few seconds.
const STOP_LIMIT: Duration = Duration::from_secs(60);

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
                        Ok((saved, message)) => {
                            log::info!("recorder: {}", without_folder(&message, &cfg.folder));
                            // (one file: YouTube takes it by itself, and "Show" opens it)
                            let longest = parts::longest(&saved).map(|s| s.path.as_path());
                            status.finished(longest, message);
                            if cfg.download_replay {
                                let queue_id = game.as_ref().map(|g| g.queue_id);
                                let game_id = game.as_ref().and_then(|g| g.game_id);
                                tauri::async_runtime::spawn(fetch_replay(
                                    lcu.clone(),
                                    saved.into_iter().map(|s| s.path).collect(),
                                    game_id,
                                    queue_id,
                                ));
                            }
                        }
                        Err(e) => {
                            let why = format!("{e:#}");
                            log::error!("recorder: {}", without_folder(&why, &cfg.folder));
                            status.finished(None, format!("Recording failed: {why}"));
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

/// For the log, which has file names only: a folder may hold a name.
fn without_folder(message: &str, folder: &Path) -> String {
    let folder = folder.display().to_string();
    match folder.is_empty() {
        true => message.into(),
        false => message.replace(&folder, "…"),
    }
}

fn name_of(file: &Path) -> std::borrow::Cow<'_, str> {
    file.file_name().unwrap_or_default().to_string_lossy()
}

/// Download the replay of the game just recorded in `videos` and link it to each of them.
/// Runs in the background: the replay is ready a minute or two after the game.
async fn fetch_replay(
    lcu: Arc<dyn LcuApiPort>,
    videos: Vec<PathBuf>,
    game_id: Option<i64>,
    queue_id: Option<i64>,
) {
    let Some((video, others)) = videos.split_first() else {
        return;
    };
    let game_id = match game_id {
        Some(id) => id,
        None => match replay::game_id_now(lcu.as_ref()).await {
            Some(id) => id,
            None => {
                log::warn!("replay: no game id for {}; not downloading", name_of(video));
                return;
            }
        },
    };
    log::info!("replay: waiting for the replay of game {game_id}");
    match replay::fetch_and_link(
        lcu.as_ref(),
        &replay::REQUESTS,
        video,
        game_id,
        queue_id,
        replay::Timing::default(),
    )
    .await
    {
        Ok(rofl) => {
            log::info!("replay: saved {}", name_of(&rofl));
            for video in others {
                if let Err(e) = replay::link(video, game_id, &rofl) {
                    log::warn!("replay: {e:#}");
                }
            }
        }
        Err(e) => log::warn!("replay: {e:#}"),
    }
}

/// The recorder's process and its file.
struct Watched {
    child: Arc<OnceLock<Child>>,
    path: PathBuf,
}

impl Outside for Watched {
    fn gone(&self) -> bool {
        self.child.get().is_some_and(Child::gone)
    }

    /// (not what the folder lists: Windows updates that only once the file is closed)
    fn size(&self) -> Option<u64> {
        std::fs::metadata(&self.path).ok().map(|f| f.len())
    }

    fn file_closed(&self) -> bool {
        whole_within(&self.path, 5)
    }

    fn kill(&self) -> bool {
        match self.child.get().map(Child::end) {
            Some(Ok(())) => log::warn!("recorder: its process was ended from outside"),
            Some(Err(e)) => {
                log::error!("recorder: {e:#}");
                return false;
            }
            None => return false,
        }
        true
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
) -> Result<(Vec<Saved>, String)> {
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
    let path = unique_path(&cfg.folder, &name, &[]);

    let (out_w, out_h) = cfg.output_size(width, height);
    let begin = |path: &Path| {
        let settings = obs::settings(cfg, (width, height), (out_w, out_h), path);
        let child = Arc::new(OnceLock::new());
        let (path, its) = (path.to_path_buf(), child.clone());
        let outside = Watched {
            child,
            path: path.clone(),
        };
        Worker::spawn(move || obs::start(settings, path, its), outside)
    };
    log::info!(
        "recorder: {width}x{height} -> {out_w}x{out_h} @ {} fps, CQP {}, {}",
        cfg.fps,
        cfg.cqp(),
        name_of(&path)
    );

    // "recording" from here, so closing overseer waits for this game to be saved
    status.recording(&path);
    let mut first = begin(&path);
    let (first, started) =
        tokio::task::spawn_blocking(move || first.begun().map(|at| (first, at))).await??;
    log::info!("recorder: records");
    let mut keeper = Keeper::new(first, path, |parts: &[Part]| {
        let path = unique_path(&cfg.folder, &name, parts);
        (begin(&path), path)
    });
    // the game clock read during the loading screen means nothing, so it is sampled all game
    // and the offset worked out at the end
    let mut clock: Vec<(f64, f64)> = Vec::new();

    let mut events = Vec::new();
    let mut ending = Ending::default();
    let mut ticks: u32 = 0;
    loop {
        ticks += 1;
        sleep(Duration::from_secs(1)).await;
        if stop.is_set() {
            break;
        }
        if ending.asks() {
            if let Ok(ev) = live.events().await {
                events = ev;
            }
            let ended = ending::has_ended(&events);
            if let Ok(t) = live.game_time().await {
                clock.push((started.elapsed().as_secs_f64(), t));
            }
            // scores for the game summary, and the roster if it was not ready at the start
            if ended || roster.my_champion().is_none() || ticks.is_multiple_of(5) {
                if let Ok(list) = live.player_list().await {
                    if roster.my_champion().is_none() {
                        roster = Roster::new(me, &list);
                    }
                    players = list;
                }
            }
            if ended {
                log::info!("recorder: the game is over");
                ending.ended();
            }
        }
        if ending.look(game_window::exists()) {
            break;
        }
        keeper.look(started.elapsed().as_secs_f64(), ending.window());
        if let Some(file) = keeper.file() {
            status.recording(file);
        }
        if let Some(what) = keeper.trouble() {
            status.trouble(&what);
        }
    }

    let duration = started.elapsed().as_secs_f64();
    if let Some(file) = keeper.file() {
        status.saving(file);
    }
    let (mut files, recorder) = keeper.finish(duration);
    log::info!("recorder: stops after {duration:.0} s");
    if let Some(recorder) = recorder {
        let stopped = tokio::task::spawn_blocking(move || recorder.stop(STOP_LIMIT)).await?;
        if let (Err(e), Some(last)) = (stopped, files.last_mut()) {
            log::error!("recorder: died before it was stopped: {e:#}");
            last.lost = Some(format!("{e:#}"));
        }
    }

    let game = parts::Game {
        me,
        players: &players,
        events: &events,
        roster: &roster,
        clock: &clock,
        queue_id,
        game_id,
    };
    let (mut saved, mut broken) = (Vec::new(), Vec::new());
    let stops = files.iter().filter(|p| p.lost.is_some()).count();
    let mut whole = Vec::new();
    for part in &files {
        match length_of(part, duration).await? {
            Some(length) => whole.push((part, length)),
            None if files.len() == 1 && !part.path.exists() => {
                bail!("the recorder wrote no file at {}", part.path.display())
            }
            None => broken.push(part.path.clone()),
        }
    }
    // the longest last: where one video of a game is wanted, the newest file is taken
    whole.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (part, length) in whole {
        status.saving(&part.path);
        let (info, chapters) = game.of(part, length);
        if let Err(e) = game_info::write(&part.path, &info) {
            log::warn!("recorder: could not write the game summary: {e:#}");
        }
        let meta = chapters::to_ffmetadata(&chapters, length);
        let video = part.path.clone();
        let embedded =
            tokio::task::spawn_blocking(move || embed_chapters(&video, &meta, drive_room::free))
                .await?;
        saved.push(Saved {
            path: part.path.clone(),
            length,
            chapters: embedded.map(|()| chapters.len()),
        });
    }
    let message = parts::message(&saved, &broken, duration, stops);
    if saved.is_empty() {
        bail!(message);
    }
    Ok((saved, message))
}

/// How long the video is. None: it can't be played.
async fn length_of(part: &Part, end: f64) -> Result<Option<f64>> {
    let path = part.path.clone();
    if part.lost.is_none() {
        return Ok(path.exists().then_some(end - part.from));
    }
    // the program that writes the file is another one, and closes it when the recorder is gone
    let known = part.seen - part.from;
    let look = move || {
        whole_within(&path, 10).then(|| {
            let probed = probe::probe(&path).map(|(length, _)| length);
            probed.filter(|l| *l > 0.0).unwrap_or(known)
        })
    };
    Ok(tokio::task::spawn_blocking(look).await?)
}

/// Waits up to so many seconds until the video can be played.
fn whole_within(path: &Path, seconds: u32) -> bool {
    let whole = || std::fs::File::open(path).and_then(|mut f| retry::playable(&mut f));
    (0..=seconds * 4).any(|look| {
        if look > 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
        whole().unwrap_or(false)
    })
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
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::{Arc, OnceLock};
    use std::time::Duration;

    use anyhow::{anyhow, bail, Result};
    use ipc_link::{IpcCommand, IpcResponse};
    use libobs_recorder::settings::{
        AudioSource, Encoder, Framerate, RateControl, RecorderSettings, Resolution, Window,
    };

    use super::super::child::Child;
    use super::super::link::Link;
    use super::super::worker::{self, Process, Steps};
    use super::{whole_within, RecorderConfig};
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

    pub fn start(
        settings: RecorderSettings,
        path: PathBuf,
        child: Arc<OnceLock<Child>>,
    ) -> Result<Obs> {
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

        let its = child.get_or_init(|| Child::before(&exe));
        let mut rec =
            Talk::start(&exe).map_err(|e| anyhow!("starting the recorder process: {e}"))?;
        if its.found().is_none() {
            log::warn!("recorder: its process was not found, so it ends by itself");
        }
        if let Err(e) = rec.does(&IpcCommand::Configure(settings)) {
            let _ = rec.shutdown();
            bail!("configuring the recorder: {e}");
        }
        log::info!(
            "recorder: adapter {:?}, encoder {:?}",
            rec.adapter(),
            rec.encoder()
        );
        if let Err(e) = rec.does(&IpcCommand::StartRecording) {
            let _ = rec.does(&IpcCommand::StopRecording);
            let _ = rec.shutdown();
            bail!("starting the recording: {e}");
        }
        Ok(Obs { rec, path, child })
    }

    /// The recorder's process. What is said to it, and in which order, is as in `libobs_recorder`,
    /// which reads what the process writes only while it waits for an answer.
    struct Talk(Link<IpcResponse>);

    impl Talk {
        fn start(exe: &Path) -> Result<Self> {
            let exe = exe.canonicalize()?;
            let mut program = Command::new(&exe);
            program
                .current_dir(exe.parent().unwrap_or(Path::new("\\")))
                .creation_flags(CREATE_NO_WINDOW);
            let log = |line| log::info!("[rec]: {line}");
            let mut talk = Self(Link::start(&mut program, log)?);
            talk.does(&IpcCommand::Init {
                libobs_data_path: None,
                plugin_bin_path: None,
                plugin_data_path: None,
            })?;
            Ok(talk)
        }

        fn does(&mut self, command: &IpcCommand) -> Result<()> {
            let done = |a: &IpcResponse| matches!(a, IpcResponse::Ok);
            self.ask(command, None, done).map(|_| ())
        }

        /// Err, too, when it could not do it. An answer that is still owed may be such an Err.
        fn ask(
            &mut self,
            command: &IpcCommand,
            limit: Option<Duration>,
            fits: impl Fn(&IpcResponse) -> bool,
        ) -> Result<IpcResponse> {
            let failed = |a: &IpcResponse| matches!(a, IpcResponse::Err(_));
            let fits = |a: &IpcResponse, owed: bool| fits(a) || (failed(a) && !owed);
            match self.0.ask(command, limit, fits)? {
                IpcResponse::Err(e) => bail!(e),
                answer => Ok(answer),
            }
        }

        fn adapter(&mut self) -> Result<IpcResponse> {
            let fits = |a: &IpcResponse| matches!(a, IpcResponse::Adapter(_));
            self.ask(&IpcCommand::Adapter, None, fits)
        }

        fn encoder(&mut self) -> Result<Encoder> {
            let fits = |a: &IpcResponse| matches!(a, IpcResponse::Encoders { .. });
            match self.ask(&IpcCommand::Encoders, None, fits)? {
                IpcResponse::Encoders { selected, .. } => Ok(selected),
                _ => bail!("no encoder"),
            }
        }

        /// (with a limit: the end of the game must not wait behind it)
        fn is_recording(&mut self) -> Result<bool> {
            let fits = |a: &IpcResponse| matches!(a, IpcResponse::Recording(_));
            let answer = self.ask(&IpcCommand::IsRecording, Some(ANSWER), fits)?;
            Ok(matches!(answer, IpcResponse::Recording(true)))
        }

        fn shutdown(mut self) -> Result<()> {
            self.does(&IpcCommand::Shutdown)?;
            self.does(&IpcCommand::Exit)
        }
    }

    impl Drop for Talk {
        fn drop(&mut self) {
            use IpcCommand::{Exit, Shutdown, StopRecording};
            for last in [StopRecording, Shutdown, Exit] {
                let _ = self.0.tell(&last);
            }
            self.0.leave(Duration::from_secs(3));
        }
    }

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    /// Shorter than what the keeper waits.
    const ANSWER: Duration = Duration::from_secs(20);

    pub struct Obs {
        rec: Talk,
        path: PathBuf,
        child: Arc<OnceLock<Child>>,
    }

    impl Process for Obs {
        fn is_recording(&mut self) -> Result<bool> {
            self.rec.is_recording()
        }

        fn stop(self) -> Result<()> {
            worker::stop(self)
        }
    }

    impl Steps for Obs {
        fn stop_recording(&mut self) -> Result<()> {
            self.rec.does(&IpcCommand::StopRecording)
        }

        fn let_go(&mut self) -> Result<()> {
            self.rec.does(&IpcCommand::ReleaseCapture)
        }

        fn file_closed(&self) -> bool {
            whole_within(&self.path, 5)
        }

        fn end(&self) -> Result<()> {
            match self.child.get() {
                Some(child) => child.end(),
                None => bail!("its process is not known"),
            }
        }

        fn shut_down(self) -> Result<()> {
            self.rec.shutdown()
        }
    }
}

/// Elsewhere there is no libobs: starting a recording fails with a message saying so.
#[cfg(not(windows))]
mod obs {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, OnceLock};

    use anyhow::{bail, Result};

    use super::super::child::Child;
    use super::super::worker::Process;
    use super::RecorderConfig;

    pub struct Settings;
    pub enum Recorder {}

    pub fn settings(_: &RecorderConfig, _: (u32, u32), _: (u32, u32), _: &Path) -> Settings {
        Settings
    }

    pub fn start(_: Settings, _: PathBuf, _: Arc<OnceLock<Child>>) -> Result<Recorder> {
        bail!("recording is only supported on Windows")
    }

    impl Process for Recorder {
        fn is_recording(&mut self) -> Result<bool> {
            match *self {}
        }
        fn stop(self) -> Result<()> {
            match self {}
        }
    }
}

fn sanitize(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .collect()
}

/// A name no file has, and none of the game's own that may not be on the drive yet.
fn unique_path(folder: &Path, name: &str, parts: &[Part]) -> PathBuf {
    let mut path = folder.join(format!("{name}.mp4"));
    let mut n = 2;
    while path.exists() || parts.iter().any(|p| p.path == path) {
        path = folder.join(format!("{name} ({n}).mp4"));
        n += 1;
    }
    path
}
