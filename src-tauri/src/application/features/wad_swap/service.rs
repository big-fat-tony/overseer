//! When to swap the patched WADs in and out, from the client's gameflow phase and the game's
//! Live Client API: in during champion select (the game process does not exist yet), out a few
//! seconds after the match has loaded, and out again whenever the game is over or never came.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

use super::skins::builder;
use super::swap::{BuiltWad, Stamp, Swapper};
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
    /// Skin packages (.fantome / .zip), each made the champion's skin 0, built into the game's
    /// WADs for every game (Rose's skin rules).
    skins_dir: Option<PathBuf>,
    /// The League install folder (the one holding `Game`); found from the client when unset.
    game_dir: Option<PathBuf>,
    swap_delay_ms: Option<u64>,
}

/// The last skins build, and what it was made from: reused while nothing of it changed.
struct CachedBuild {
    packages: Vec<(PathBuf, Option<Stamp>)>,
    map_id: Option<u32>,
    /// The game's WADs it read or wrote, as they were then.
    wads: Vec<(PathBuf, Option<Stamp>)>,
    built: Vec<BuiltWad>,
}

fn stamps(paths: impl IntoIterator<Item = PathBuf>) -> Vec<(PathBuf, Option<Stamp>)> {
    paths
        .into_iter()
        .map(|p| {
            let s = Stamp::of(&p).ok();
            (p, s)
        })
        .collect()
}

/// The skin packages in `dir` (and its subfolders), in a stable order.
fn skin_packages(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p
                .extension()
                .map(|x| x.eq_ignore_ascii_case("fantome") || x.eq_ignore_ascii_case("zip"))
                .unwrap_or(false)
            {
                found.push(p);
            }
        }
    }
    found.sort();
    found
}

pub struct WadSwapService {
    state_path: PathBuf,
    config: Mutex<Config>,
    phase: Mutex<String>,
    /// The map of the game in champion select (the skins' banks find lent slots by it).
    map_id: Mutex<Option<u32>>,
    last_build: Mutex<Option<CachedBuild>>,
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
            map_id: Mutex::new(None),
            last_build: Mutex::new(None),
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
        if let Some(v) = path_setting(settings, "skinsDir") {
            config.skins_dir = v;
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

    /// The swapper for the current settings, the game's DATA/FINAL and the skins folder; None
    /// while neither a patched folder nor a skins folder is set.
    fn swapper(&self) -> Option<(Swapper, PathBuf, Option<PathBuf>)> {
        let config = self.config.lock().unwrap().clone();
        if config.patched_dir.is_none() && config.skins_dir.is_none() {
            return None;
        }
        let final_dir = Self::final_dir(&config);
        if !final_dir.is_dir() {
            log::warn!(
                "[WAD SWAP] No game files at {}: set the League folder",
                final_dir.display()
            );
            return None;
        }
        let swapper = Swapper::new(
            final_dir.clone(),
            config.patched_dir.clone(),
            self.state_path.clone(),
        );
        Some((swapper, final_dir, config.skins_dir))
    }

    /// A swapper that can only put originals back (needs no settings: the state knows where).
    fn restorer(&self) -> Swapper {
        let config = self.config.lock().unwrap().clone();
        Swapper::new(
            Self::final_dir(&config),
            config.patched_dir,
            self.state_path.clone(),
        )
    }

    /// The skins built into the game's WADs, for this map: the last build while nothing of it
    /// changed (the packages, the map, the game's WADs), else a new one. Run while the game's
    /// paths hold the game's own files.
    fn built_skins(&self, final_dir: &Path, skins_dir: &Path) -> anyhow::Result<Vec<BuiltWad>> {
        let packages = skin_packages(skins_dir);
        if packages.is_empty() {
            return Ok(Vec::new());
        }
        let map_id = *self.map_id.lock().unwrap();
        let package_stamps = stamps(packages.iter().cloned());
        if let Some(c) = self.last_build.lock().unwrap().as_ref() {
            let wads_now = stamps(c.wads.iter().map(|(p, _)| p.clone()));
            if c.packages == package_stamps && c.map_id == map_id && c.wads == wads_now {
                log::info!("[SKINS] Nothing changed since the last build: reusing it");
                return Ok(c.built.clone());
            }
        }
        let started = Instant::now();
        let build = builder::build(final_dir, map_id, &packages)?;
        log::info!(
            "[SKINS] Built {} of {} skin package(s) into {} WAD(s) in {:.1} s",
            build.skins.len(),
            packages.len(),
            build.wads.len(),
            started.elapsed().as_secs_f32()
        );
        let mut read: Vec<PathBuf> = build
            .wads
            .iter()
            .map(|(rel, _)| final_dir.join(rel))
            .collect();
        read.push(final_dir.join("Global.wad.client"));
        if let Some(m) = map_id {
            read.push(
                final_dir
                    .join("Maps")
                    .join("Shipping")
                    .join(format!("Map{m}.wad.client")),
            );
        }
        *self.last_build.lock().unwrap() = Some(CachedBuild {
            packages: package_stamps,
            map_id,
            wads: stamps(read),
            built: build.wads.clone(),
        });
        Ok(build.wads)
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
        if let Some(map) = session
            .get("gameData")
            .and_then(|d| d.get("queue"))
            .and_then(|q| q.get("mapId"))
            .and_then(Value::as_u64)
            .filter(|m| *m > 0)
        {
            *self.map_id.lock().unwrap() = Some(map as u32);
        }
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
        let Some((swapper, final_dir, skins_dir)) = self.swapper() else {
            return;
        };
        let me = self.clone();
        let result = tokio::task::spawn_blocking(move || -> anyhow::Result<usize> {
            if game_running() {
                anyhow::bail!("a game is running already");
            }
            // Anything an earlier game left in goes first: the build reads the game's own files
            swapper.swap_out()?;
            let built = match &skins_dir {
                Some(dir) => me.built_skins(&final_dir, dir)?,
                None => Vec::new(),
            };
            let ready = swapper.prepare(&built)?;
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
