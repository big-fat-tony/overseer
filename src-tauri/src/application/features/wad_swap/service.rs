//! When to swap the patched WADs in and out, from the client's gameflow phase and the game's
//! Live Client API: in during champion select (the game process does not exist yet), out a few
//! seconds after the match has loaded, and out again whenever the game is over or never came.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

use super::swap::Swapper;
use crate::adapters::outbound::game_window::WINDOW_PROCESS;
use crate::adapters::outbound::live_client_api::LiveClientApi;

const CLIENT_PROCESS: &str = "LeagueClientUx.exe";
const DEFAULT_GAME_DIR: &str = "C:/Riot Games/League of Legends";
const DEFAULT_SWAP_DELAY_MS: u64 = 5_000;
/// How long a match may take to load before the swap-out waits for the game's exit instead.
const LOAD_WAIT_LIMIT: Duration = Duration::from_secs(15 * 60);
const POLL: Duration = Duration::from_secs(1);
const EXIT_POLL: Duration = Duration::from_secs(2);
/// How long the originals wait for a game that never exits (a feature turned off mid-game).
const EXIT_WAIT_LIMIT: Duration = Duration::from_secs(6 * 60 * 60);

/// The phases in which the game process runs, or is about to (the patched WADs stay in).
fn game_phase(phase: &str) -> bool {
    matches!(
        phase,
        "ChampSelect" | "GameStart" | "InProgress" | "Reconnect"
    )
}

#[derive(Clone, Default)]
struct Config {
    /// The patched WADs, laid out as under the game's DATA/FINAL (`Global.wad.client`,
    /// `Champions/Annie.wad.client`).
    patched_dir: Option<PathBuf>,
    /// The League install folder (the one holding `Game`); found from the client when unset.
    game_dir: Option<PathBuf>,
    swap_delay_ms: Option<u64>,
}

pub struct WadSwapService {
    state_path: PathBuf,
    config: Mutex<Config>,
    phase: Mutex<String>,
    /// Every change to the game's files, one at a time.
    busy: tokio::sync::Mutex<()>,
    watching_load: AtomicBool,
}

fn path_setting(settings: &Value, key: &str) -> Option<Option<PathBuf>> {
    settings.get(key).map(|v| {
        v.as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    })
}

/// The executable of a running process with this name (`Some(None)` when its path is hidden).
fn process_exe(name: &str) -> Option<Option<PathBuf>> {
    let mut sys = System::new_with_specifics(
        RefreshKind::nothing().with_processes(ProcessRefreshKind::everything()),
    );
    sys.refresh_processes(ProcessesToUpdate::All, true);
    sys.processes()
        .values()
        .find(|p| p.name().to_string_lossy().eq_ignore_ascii_case(name))
        .map(|p| p.exe().map(Path::to_path_buf))
}

fn game_running() -> bool {
    process_exe(WINDOW_PROCESS).is_some()
}

impl WadSwapService {
    pub fn new(state_path: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            state_path,
            config: Mutex::new(Config::default()),
            phase: Mutex::new(String::new()),
            busy: tokio::sync::Mutex::new(()),
            watching_load: AtomicBool::new(false),
        })
    }

    /// Apply whichever keys are present (all saved settings, or the one just changed).
    pub fn configure(&self, settings: &Value) {
        let mut config = self.config.lock().unwrap();
        if let Some(v) = path_setting(settings, "patchedDir") {
            config.patched_dir = v;
        }
        if let Some(v) = path_setting(settings, "gameDir") {
            config.game_dir = v;
        }
        if let Some(v) = settings.get("swapDelayMs").and_then(Value::as_u64) {
            config.swap_delay_ms = Some(v);
        }
    }

    fn final_dir(config: &Config) -> PathBuf {
        let game_dir = config
            .game_dir
            .clone()
            .or_else(|| {
                process_exe(CLIENT_PROCESS)
                    .flatten()
                    .and_then(|exe| exe.parent().map(Path::to_path_buf))
            })
            .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR));
        game_dir.join("Game").join("DATA").join("FINAL")
    }

    /// The swapper for the current settings; None while no patched folder is set.
    fn swapper(&self) -> Option<Swapper> {
        let config = self.config.lock().unwrap().clone();
        let patched = config.patched_dir.clone()?;
        let final_dir = Self::final_dir(&config);
        if !final_dir.is_dir() {
            log::warn!(
                "[WAD SWAP] No game files at {}: set the League folder",
                final_dir.display()
            );
            return None;
        }
        Some(Swapper::new(final_dir, patched, self.state_path.clone()))
    }

    /// A swapper that can only put originals back (needs no settings: the state knows where).
    fn restorer(&self) -> Swapper {
        let config = self.config.lock().unwrap().clone();
        Swapper::new(
            Self::final_dir(&config),
            config.patched_dir.unwrap_or_default(),
            self.state_path.clone(),
        )
    }

    fn phase(&self) -> String {
        self.phase.lock().unwrap().clone()
    }

    /// Called with every gameflow session update.
    pub fn on_gameflow_session(self: &Arc<Self>, session: &Value) {
        let phase = session
            .get("phase")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        {
            let mut last = self.phase.lock().unwrap();
            if *last == phase {
                return;
            }
            *last = phase.clone();
        }
        let me = self.clone();
        match phase.as_str() {
            "ChampSelect" => {
                tokio::spawn(async move { me.swap_in_for_game().await });
            }
            "GameStart" | "InProgress" => {
                tokio::spawn(async move { me.swap_out_when_loaded().await });
            }
            // The game crashed or the connection dropped: a WAD still swapped in stays for the
            // reconnect, which swaps it out once loaded like any game
            "Reconnect" => {}
            _ => {
                tokio::spawn(async move { me.put_originals_back(true).await });
            }
        }
    }

    /// Champion select: the patched WADs go in (copying only what changed since last time).
    async fn swap_in_for_game(self: Arc<Self>) {
        let busy = self.busy.lock().await;
        let Some(swapper) = self.swapper() else {
            return;
        };
        let result = tokio::task::spawn_blocking(move || -> anyhow::Result<usize> {
            if game_running() {
                anyhow::bail!("a game is running already");
            }
            swapper.swap_out()?; // anything an earlier game left in
            let ready = swapper.prepare()?;
            swapper.swap_in(&ready)?;
            Ok(ready.len())
        })
        .await;
        match result {
            Ok(Ok(0)) => log::info!("[WAD SWAP] No patched WAD to swap in"),
            Ok(Ok(n)) => log::info!("[WAD SWAP] {n} patched WAD(s) in for this game"),
            Ok(Err(e)) => log::warn!("[WAD SWAP] Nothing swapped in: {e:#}"),
            Err(e) => log::warn!("[WAD SWAP] Nothing swapped in: {e}"),
        }
        // Champion select ended (a dodge) while the files were copied
        if !game_phase(&self.phase()) {
            drop(busy);
            self.put_originals_back(true).await;
        }
    }

    /// The game runs: once its Live Client API reports a game time (the loading screen is over)
    /// and a few seconds more, the originals go back while the game keeps the patched files.
    async fn swap_out_when_loaded(self: Arc<Self>) {
        if self.watching_load.swap(true, Ordering::SeqCst) {
            return;
        }
        let loaded = self.wait_for_load().await;
        self.watching_load.store(false, Ordering::SeqCst);
        if !loaded {
            return;
        }
        let delay = self
            .config
            .lock()
            .unwrap()
            .swap_delay_ms
            .unwrap_or(DEFAULT_SWAP_DELAY_MS);
        tokio::time::sleep(Duration::from_millis(delay)).await;

        let _busy = self.busy.lock().await;
        let swapper = self.restorer();
        let result = tokio::task::spawn_blocking(move || -> anyhow::Result<bool> {
            if !swapper.is_swapped_in()? {
                return Ok(false);
            }
            swapper.swap_out()
        })
        .await;
        match result {
            Ok(Ok(true)) => {
                log::info!("[WAD SWAP] Match loaded: the game's own files are back on disk")
            }
            Ok(Ok(false)) => {}
            Ok(Err(e)) => log::info!(
                "[WAD SWAP] Could not put the originals back during the game ({e:#}): \
                 they go back when it exits"
            ),
            Err(e) => log::warn!("[WAD SWAP] Swap-out failed: {e}"),
        }
    }

    async fn wait_for_load(&self) -> bool {
        let live = LiveClientApi::new();
        let deadline = Instant::now() + LOAD_WAIT_LIMIT;
        while Instant::now() < deadline {
            if !game_phase(&self.phase()) {
                return false;
            }
            if matches!(live.game_time().await, Ok(t) if t > 0.0) {
                return true;
            }
            tokio::time::sleep(POLL).await;
        }
        log::info!(
            "[WAD SWAP] The match never reported as loaded: the originals go back at its exit"
        );
        false
    }

    /// Put the game's own files back as soon as no game holds them. With `while_no_game`, stops
    /// waiting when a new game begins (its champion select swaps in anew).
    pub async fn put_originals_back(self: Arc<Self>, while_no_game: bool) {
        let _busy = self.busy.lock().await;
        let deadline = Instant::now() + EXIT_WAIT_LIMIT;
        loop {
            let swapper = self.restorer();
            let result = tokio::task::spawn_blocking(move || -> anyhow::Result<Option<bool>> {
                if !swapper.is_swapped_in()? {
                    return Ok(None);
                }
                if game_running() {
                    return Ok(Some(false));
                }
                swapper.swap_out().map(Some)
            })
            .await;
            match result {
                Ok(Ok(None)) => return,
                Ok(Ok(Some(true))) => {
                    log::info!("[WAD SWAP] The game's own files are back");
                    return;
                }
                Ok(Ok(Some(false))) => {} // the game still runs
                Ok(Err(e)) => log::warn!("[WAD SWAP] Could not put the originals back yet: {e:#}"),
                Err(e) => log::warn!("[WAD SWAP] Could not put the originals back yet: {e}"),
            }
            if (while_no_game && game_phase(&self.phase())) || Instant::now() >= deadline {
                return;
            }
            tokio::time::sleep(EXIT_POLL).await;
        }
    }

    /// The feature was turned off: the originals go back, then the copies kept next to the
    /// game's files are deleted.
    pub async fn shut_down(self: Arc<Self>) {
        self.clone().put_originals_back(false).await;
        let _busy = self.busy.lock().await;
        let swapper = self.restorer();
        match tokio::task::spawn_blocking(move || swapper.forget()).await {
            Ok(Ok(())) => log::info!("[WAD SWAP] Off: the kept copies are deleted"),
            Ok(Err(e)) => log::warn!("[WAD SWAP] Off, but the kept copies stay: {e:#}"),
            Err(e) => log::warn!("[WAD SWAP] Off, but the kept copies stay: {e}"),
        }
    }
}
