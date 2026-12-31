//! Skins in real games are switched off (`swap::IN_GAMES`): nothing here changes one of League's
//! files for a skin until it is on again. Putting League's own files back always works.
//!
//! When to swap the patched WADs in and out, from the client's gameflow phase and the game's
//! Live Client API: in during champion select (the game process does not exist yet), out a few
//! seconds after the match has loaded, and out again whenever the game is over or never came.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

use super::ddragon::DataDragon;
use super::skins::{builder, generate, normal_map, store};
use super::swap::{BuiltWad, Left, Swapper, IN_GAMES};
use crate::adapters::outbound::game_window::WINDOW_PROCESS;
use crate::adapters::outbound::live_client_api::LiveClientApi;
use crate::domain::ports::LcuApiPort;

#[cfg(windows)]
const CLIENT_PROCESS: &str = "LeagueClientUx.exe";
#[cfg(not(windows))]
const CLIENT_PROCESS: &str = "LeagueClientUx";
/// Where Riot's launcher writes where League is installed (`product_install_full_path`).
const PRODUCT_SETTINGS: &[&str] = &[
    "C:/ProgramData/Riot Games/Metadata/league_of_legends.live/league_of_legends.live.product_settings.yaml",
    "/Users/Shared/Riot Games/Metadata/league_of_legends.live/league_of_legends.live.product_settings.yaml",
];
/// Where League usually is, when nothing says otherwise.
const USUAL_GAME_DIRS: &[&str] = &[
    "C:/Riot Games/League of Legends",
    "D:/Riot Games/League of Legends",
    "C:/Program Files/Riot Games/League of Legends",
    "/Applications/League of Legends.app",
];

/// The folder holding `Game` for an install root: on macOS it's inside the app bundle.
pub fn game_root(install: &Path) -> PathBuf {
    if install.extension().is_some_and(|e| e == "app") {
        install.join("Contents").join("LoL")
    } else {
        install.to_path_buf()
    }
}

/// The install a DATA/FINAL folder belongs to: `game_root` undone.
fn install_of(final_dir: &Path) -> PathBuf {
    let root = final_dir
        .ancestors()
        .nth(3)
        .unwrap_or(final_dir)
        .to_path_buf();
    match root.parent() {
        Some(contents) if root.ends_with("Contents/LoL") => contents
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or(root.clone()),
        _ => root,
    }
}

/// The install folder Riot's launcher recorded, from its product settings file.
fn recorded_install(settings_file: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(settings_file).ok()?;
    text.lines().find_map(|l| {
        let v = l.trim().strip_prefix("product_install_full_path:")?;
        let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
        (!v.is_empty()).then(|| PathBuf::from(v))
    })
}

/// League installs the system knows of, as searching for the app would find them, running or
/// not: on Windows the install location it keeps for uninstalling League, on macOS Spotlight's
/// League of Legends.app.
fn searched_installs() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const KEY: &str =
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Riot Game league_of_legends.live";
        ["HKCU", "HKLM"]
            .iter()
            .filter_map(|hive| {
                let out = std::process::Command::new("reg")
                    .args(["query", &format!(r"{hive}\{KEY}"), "/v", "InstallLocation"])
                    .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                    .output()
                    .ok()?;
                reg_value(&String::from_utf8_lossy(&out.stdout))
            })
            .collect()
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("mdfind")
            .arg("kMDItemFSName == 'League of Legends.app'")
            .output()
            .map(|out| {
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Vec::new()
    }
}

/// The value of a `reg query ... /v Name` answer ("    InstallLocation    REG_SZ    C:\...").
#[cfg_attr(not(windows), allow(dead_code))]
fn reg_value(out: &str) -> Option<PathBuf> {
    out.lines().find_map(|l| {
        let (_, rest) = l.split_once("REG_SZ")?;
        let v = rest.trim();
        (!v.is_empty()).then(|| PathBuf::from(v))
    })
}

/// The one set by hand, the one Riot's launcher recorded, and the usual places.
fn known_installs(set: Option<&Path>) -> impl Iterator<Item = PathBuf> + '_ {
    let recorded = PRODUCT_SETTINGS.iter().map(Path::new);
    set.map(Path::to_path_buf)
        .into_iter()
        .chain(recorded.filter_map(recorded_install))
        .chain(USUAL_GAME_DIRS.iter().map(PathBuf::from))
}

/// The League folders worth trying, best first and cheapest first: the one set by hand, the one
/// Riot's launcher recorded, the usual places; then (only asked if none of those has the game)
/// a search of the system for the app, and the running client's folder.
fn install_candidates(set: Option<&Path>) -> impl Iterator<Item = PathBuf> + '_ {
    let quick = known_installs(set);
    let slow = std::iter::once(()).flat_map(|_| {
        let mut found = searched_installs();
        // the install holds the client: its folder on Windows, a few folders up on macOS
        // (`League of Legends.app/Contents/LoL/League of Legends.app/Contents/MacOS/`)
        if let Some(exe) = process_exe(CLIENT_PROCESS).flatten() {
            found.extend(exe.ancestors().skip(1).take(6).map(Path::to_path_buf));
        }
        found
    });
    quick.chain(slow)
}

/// The game's DATA/FINAL: the first candidate that has one (else the first candidate's, for
/// the messages that say it's missing). Candidates are looked at lazily, in order.
fn find_final_dir(candidates: impl IntoIterator<Item = PathBuf>) -> PathBuf {
    let final_of = |d: &PathBuf| game_root(d).join("Game").join("DATA").join("FINAL");
    let mut first = None;
    for c in candidates {
        let f = final_of(&c);
        if f.is_dir() {
            return f;
        }
        first.get_or_insert(f);
    }
    first.unwrap_or_default()
}
const DEFAULT_SWAP_DELAY_MS: u64 = 5_000;
/// How long a match may take to load before the swap-out waits for the game's exit instead.
const LOAD_WAIT_LIMIT: Duration = Duration::from_secs(15 * 60);
const POLL: Duration = Duration::from_secs(1);
const EXIT_POLL: Duration = Duration::from_secs(2);
/// For what could not be put back though no game runs.
const TRY_AGAIN: Duration = Duration::from_secs(10);
/// The map skins are built for ahead of a game: Summoner's Rift. Other maps build in champion
/// select, then are kept too.
const PREBUILD_MAP: u32 = 11;

/// The phases in which the game process runs, or is about to (the patched WADs stay in).
fn game_phase(phase: &str) -> bool {
    matches!(
        phase,
        "ChampSelect" | "GameStart" | "InProgress" | "Reconnect"
    )
}

#[derive(Clone, Default)]
struct Config {
    /// The skin to wear per champion, made from the game's own files: champion id -> skin id
    /// (champion id * 1000 + skin number, as the client numbers skins).
    skin_choices: HashMap<i64, i64>,
    /// The gear built into a skin with gears (MVP Miss Fortune's guns): champion id -> its index
    /// in the chosen skin's gears, its chromas' too; the first when unset.
    gear_choices: HashMap<i64, u32>,
    /// The other champions of a game in their default skins (for clarity); None: on.
    others_default: Option<bool>,
    /// The League install folder (the one holding `Game`), set by hand; found when unset.
    /// Filled in by `WadSwapService::config`.
    game_dir: Option<PathBuf>,
    /// Summoner's Rift in its usual look: the minions without their event (winter) skins.
    normal_map: bool,
    swap_delay_ms: Option<u64>,
}

/// A skin WAD Swap can make from the game's files.
pub struct SkinInfo {
    /// champion id * 1000 + skin number, as the client numbers skins
    pub id: i64,
    /// The skin's name; a chroma's own name (its skin's name is the `chroma_of` skin's)
    pub name: String,
    /// For a chroma: the skin it recolours.
    pub chroma_of: Option<i64>,
    /// For a chroma: its colours as CSS hex ("#C1A169"), for a swatch.
    pub colors: Vec<String>,
    /// For a chroma: a picture of it (Community Dragon's copy of the client's preview).
    pub image: Option<String>,
    /// For a skin with gears: their names, in the game's order (`gearChoices` holds an index).
    pub gears: Vec<String>,
    /// The skin's tier as the client names it ("Epic", "Legendary", "Mythic", "Ultimate"...);
    /// None for a standard skin, a chroma, or when unknown.
    pub tier: Option<String>,
    /// A legacy skin (no longer sold the usual way).
    pub legacy: bool,
}

pub struct WadSwapService {
    state_path: PathBuf,
    config: Mutex<Config>,
    /// The setting `gameDir`: the replay's recorder and the trainer need it too.
    game_dir: Box<dyn Fn() -> Option<Value> + Send + Sync>,
    phase: Mutex<String>,
    /// The map of the game in champion select (the skins' banks find lent slots by it).
    map_id: Mutex<Option<u32>>,
    lcu: Arc<dyn LcuApiPort>,
    /// The champion this player has locked in champion select (0: none yet).
    my_champion: Mutex<i64>,
    /// A skin for this game only, chosen in champion select: (champion id, skin id, gear).
    /// Dropped when the next champion select begins.
    game_override: Mutex<Option<(i64, i64, u32)>>,
    /// The other champions of this game known so far (allies and enemies), sorted.
    others: Mutex<Vec<i64>>,
    /// Champion id -> its name as the game's files write it (MonkeyKing for Wukong).
    aliases: Mutex<HashMap<i64, String>>,
    /// Champion and skin names per patch, for when the client isn't running.
    ddragon: DataDragon,
    /// Finished skin builds, one file per champion, skin and map (see `skins::store`).
    built_dir: PathBuf,
    /// The feature is on: builds ahead of a game only then.
    enabled: AtomicBool,
    /// Every change to the game's files, one at a time.
    busy: tokio::sync::Mutex<()>,
    watching_load: AtomicBool,
    /// One at a time puts League's files back.
    putting_back: AtomicBool,
    /// How the last try went.
    left: Mutex<Left>,
}

/// A folder set by hand, as the settings have it.
fn folder_setting(v: Option<Value>) -> Option<PathBuf> {
    let v = v?;
    let v = v.as_str()?.trim();
    (!v.is_empty()).then(|| PathBuf::from(v))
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

/// Whether the game itself is open, played or watched.
pub fn game_running() -> bool {
    process_exe(WINDOW_PROCESS).is_some()
}

impl WadSwapService {
    pub fn new(
        state_path: PathBuf,
        lcu: Arc<dyn LcuApiPort>,
        game_dir: impl Fn() -> Option<Value> + Send + Sync + 'static,
    ) -> Arc<Self> {
        let data_dir = state_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        Arc::new(Self {
            ddragon: DataDragon::new(data_dir.join("ddragon")),
            built_dir: data_dir.join("skins-built"),
            enabled: AtomicBool::new(false),
            state_path,
            lcu,
            my_champion: Mutex::new(0),
            others: Mutex::new(Vec::new()),
            aliases: Mutex::new(HashMap::new()),
            config: Mutex::new(Config::default()),
            game_dir: Box::new(game_dir),
            phase: Mutex::new(String::new()),
            map_id: Mutex::new(None),
            busy: tokio::sync::Mutex::new(()),
            watching_load: AtomicBool::new(false),
            putting_back: AtomicBool::new(false),
            left: Mutex::default(),
            game_override: Mutex::new(None),
        })
    }

    /// Apply whichever keys are present (all saved settings, or the one just changed).
    pub fn configure(&self, settings: &Value) {
        let mut config = self.config.lock().unwrap();
        if let Some(v) = settings.get("skinChoices") {
            config.skin_choices = v
                .as_object()
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| Some((k.parse().ok()?, v.as_i64()?)))
                        .filter(|(_, skin): &(i64, i64)| skin % 1000 > 0)
                        .collect()
                })
                .unwrap_or_default();
        }
        if let Some(v) = settings.get("gearChoices") {
            config.gear_choices = v
                .as_object()
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| Some((k.parse().ok()?, v.as_u64()? as u32)))
                        .collect()
                })
                .unwrap_or_default();
        }
        if let Some(v) = settings.get("normalMap").and_then(Value::as_bool) {
            config.normal_map = v;
        }
        if let Some(v) = settings.get("othersDefault").and_then(Value::as_bool) {
            config.others_default = Some(v);
        }
        if let Some(v) = settings.get("swapDelayMs").and_then(Value::as_u64) {
            config.swap_delay_ms = Some(v);
        }
    }

    fn config(&self) -> Config {
        Config {
            game_dir: folder_setting((self.game_dir)()),
            ..self.config.lock().unwrap().clone()
        }
    }

    fn final_dir(config: &Config) -> PathBuf {
        find_final_dir(install_candidates(config.game_dir.as_deref()))
    }

    /// The League install in use (the folder a person would recognise: the `.app` on macOS),
    /// or None when none was found.
    pub async fn league_folder(&self) -> Option<PathBuf> {
        let config = self.config();
        let final_dir = tokio::task::spawn_blocking(move || Self::final_dir(&config))
            .await
            .ok()?;
        final_dir.is_dir().then(|| install_of(&final_dir))
    }

    /// Whether there is anything to swap in: a chosen skin, others in their default skins, or
    /// the usual Summoner's Rift.
    fn wanted(config: &Config) -> bool {
        !config.skin_choices.is_empty()
            || config.others_default.unwrap_or(true)
            || config.normal_map
    }

    /// The swapper and the game's DATA/FINAL; None while nothing is wanted or no League found.
    fn swapper(&self) -> Option<(Swapper, PathBuf)> {
        let config = self.config();
        if !Self::wanted(&config) && self.game_override.lock().unwrap().is_none() {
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
        let swapper = Swapper::new(final_dir.clone(), self.state_path.clone());
        Some((swapper, final_dir))
    }

    /// For putting originals back. The state knows where League is; without one it is looked for
    /// in the known places.
    fn restorer(&self) -> Swapper {
        let set = folder_setting((self.game_dir)());
        let known = find_final_dir(known_installs(set.as_deref()));
        Swapper::new(known, self.state_path.clone())
    }

    /// Every skin of `champion` made its default skin (for another player's champion): the kept
    /// build while the champion's WAD is unchanged, else built now and kept.
    fn defaults_build(&self, final_dir: &Path, champion: &str) -> anyhow::Result<BuiltWad> {
        let path = store::path_of(&self.built_dir, champion, 0, 0, None);
        if let Some(mut wads) = store::load(&path, final_dir) {
            if let Some(wad) = wads.pop() {
                return Ok(wad);
            }
        }
        let started = Instant::now();
        let (wad, changed, left) = generate::defaults(final_dir, champion)?;
        log::info!(
            "[SKINS] {champion}: {changed} skins made the default ({left} too small, left) in {:.1} s",
            started.elapsed().as_secs_f32()
        );
        match store::read_set(final_dir, std::slice::from_ref(&wad.0)) {
            Some(read) => {
                if let Err(e) = store::save(&path, &read, std::slice::from_ref(&wad)) {
                    log::warn!("[SKINS] {champion}'s defaults not kept: {e:#}");
                }
            }
            None => log::warn!("[SKINS] {champion}'s defaults not kept: its WAD is gone"),
        }
        Ok(wad)
    }

    /// The usual Summoner's Rift (no event minions): the kept build while the game's map and
    /// Global WADs are unchanged, else built now and kept. Run while the game's paths hold the
    /// game's own files.
    fn normal_map_build(&self, final_dir: &Path) -> anyhow::Result<Vec<BuiltWad>> {
        let path = self
            .built_dir
            // "-ground": the build with the usual ground; older (minions only) builds are not reused
            .join(format!("normal-map-ground-{PREBUILD_MAP}.bin"));
        if let Some(wads) = store::load(&path, final_dir) {
            return Ok(wads);
        }
        let started = Instant::now();
        let wads = normal_map::build(final_dir)?;
        log::info!(
            "[MAP] Usual minions built into {} WAD(s) in {:.1} s",
            wads.len(),
            started.elapsed().as_secs_f32()
        );
        let read = [
            "Global.wad.client".to_string(),
            normal_map::MAP_WAD.to_string(),
        ];
        match store::read_set(final_dir, &read) {
            Some(set) => {
                if let Err(e) = store::save(&path, &set, &wads) {
                    log::warn!("[MAP] Could not keep the usual minions' build: {e:#}");
                }
            }
            None => log::warn!("[MAP] A WAD the build read is gone: the usual minions not kept"),
        }
        Ok(wads)
    }

    /// The build of one skin made from the game's files: the kept one while the game files it
    /// read are unchanged, else built now and kept. Run while the game's paths hold the game's
    /// own files.
    fn chosen_skin_build(
        &self,
        final_dir: &Path,
        champion: &str,
        n: u32,
        gear: u32,
        map_id: Option<u32>,
    ) -> anyhow::Result<Vec<BuiltWad>> {
        let path = store::path_of(&self.built_dir, champion, n, gear, map_id);
        if let Some(wads) = store::load(&path, final_dir) {
            log::info!("[SKINS] {champion} skin {n}: built before for this patch");
            return Ok(wads);
        }
        let started = Instant::now();
        let mut b = builder::Builder::new(final_dir, map_id)?;
        let pkg = generate::skin_package(final_dir, champion, n, gear as usize)?;
        b.add_package(&pkg, &format!("{champion} skin {n}"));
        let build = b.finish()?;
        if build.skins.is_empty() {
            anyhow::bail!("the skin could not be placed (see the log above)");
        }
        log::info!(
            "[SKINS] Built {champion} skin {n} into {} WAD(s) in {:.1} s",
            build.wads.len(),
            started.elapsed().as_secs_f32()
        );
        // what the build read: the WADs it writes, the champion's, Global and the map's
        let rel = |p: &Path| {
            p.strip_prefix(final_dir)
                .ok()
                .map(|r| r.to_string_lossy().replace('\\', "/"))
        };
        let mut read: Vec<String> = build.wads.iter().map(|(r, _)| r.clone()).collect();
        if let Some(r) = generate::champion_wad(final_dir, champion)
            .ok()
            .and_then(|p| rel(&p))
        {
            read.push(r);
        }
        read.push("Global.wad.client".into());
        if let Some(m) = map_id {
            read.push(format!("Maps/Shipping/Map{m}.wad.client"));
        }
        read.sort();
        read.dedup();
        match store::read_set(final_dir, &read) {
            Some(set) => {
                if let Err(e) = store::save(&path, &set, &build.wads) {
                    log::warn!("[SKINS] Could not keep the build of {champion} skin {n}: {e:#}");
                }
            }
            None => {
                log::warn!("[SKINS] A WAD the build read is gone: {champion} skin {n} not kept")
            }
        }
        Ok(build.wads)
    }

    /// Build every chosen skin ahead of a game, for Summoner's Rift, unless kept for this patch
    /// already; and drop the kept builds of skins no longer chosen. Stops when a game begins.
    pub async fn prebuild(self: Arc<Self>) {
        if !IN_GAMES || !self.enabled.load(Ordering::SeqCst) {
            return;
        }
        let config = self.config();
        let final_dir = Self::final_dir(&config);
        if !final_dir.is_dir() {
            return;
        }
        let mut wanted: Vec<(String, u32, u32)> = Vec::new();
        for (champion_id, skin) in &config.skin_choices {
            if game_phase(&self.phase()) {
                return;
            }
            let Some(alias) = self.alias(*champion_id).await else {
                log::warn!(
                    "[SKINS] No name for champion {champion_id}: its skin isn't built ahead"
                );
                continue;
            };
            let n = (skin % 1000) as u32;
            let gear = config.gear_choices.get(champion_id).copied().unwrap_or(0);
            wanted.push((alias.to_ascii_lowercase(), n, gear));
            let _busy = self.busy.lock().await;
            let me = self.clone();
            let dir = final_dir.clone();
            let result = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                if game_running() || me.restorer().is_swapped_in()? {
                    anyhow::bail!("a game holds the game's files");
                }
                me.chosen_skin_build(&dir, &alias, n, gear, Some(PREBUILD_MAP))
                    .map(|_| ())
            })
            .await;
            match result {
                Ok(Ok(())) => {}
                Ok(Err(e)) => log::warn!("[SKINS] Not built ahead: {e:#}"),
                Err(e) => log::warn!("[SKINS] Not built ahead: {e}"),
            }
        }
        if config.normal_map && !game_phase(&self.phase()) {
            let _busy = self.busy.lock().await;
            let me = self.clone();
            let dir = final_dir.clone();
            let result = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                if game_running() || me.restorer().is_swapped_in()? {
                    anyhow::bail!("a game holds the game's files");
                }
                me.normal_map_build(&dir).map(|_| ())
            })
            .await;
            match result {
                Ok(Ok(())) => {}
                Ok(Err(e)) => log::warn!("[MAP] Not built ahead: {e:#}"),
                Err(e) => log::warn!("[MAP] Not built ahead: {e}"),
            }
        }
        // the kept builds of skins no longer chosen
        for e in std::fs::read_dir(&self.built_dir)
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(key) = store::parse_name(&name) {
                // other champions' defaults stay while they match this patch's files
                let keep = if key.1 == 0 && key.2 == 0 {
                    store::load(&e.path(), &final_dir).is_some()
                } else {
                    wanted.contains(&key)
                };
                if !keep {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::SeqCst);
    }

    /// Champion id -> its name in the game's files: from the client's champion summary when it
    /// runs, else from Data Dragon.
    async fn alias(&self, id: i64) -> Option<String> {
        if let Some(a) = self.aliases.lock().unwrap().get(&id) {
            return Some(a.clone());
        }
        let found: HashMap<i64, String> = match self
            .lcu
            .get("/lol-game-data/assets/v1/champion-summary.json")
            .await
        {
            Ok(summary) => summary
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| {
                    Some((
                        c.get("id")?.as_i64()?,
                        c.get("alias")?.as_str()?.to_string(),
                    ))
                })
                .collect(),
            Err(_) => match self.ddragon.aliases().await {
                Ok(a) => a,
                Err(e) => {
                    log::warn!("[SKINS] No champion names: the client isn't running and Data Dragon failed: {e:#}");
                    HashMap::new()
                }
            },
        };
        let mut aliases = self.aliases.lock().unwrap();
        aliases.extend(found);
        aliases.get(&id).cloned()
    }

    /// The skins of a champion the game's files have (chromas included), named as the client
    /// names them when it runs.
    pub async fn champion_skins(&self, champion_id: i64) -> anyhow::Result<Vec<SkinInfo>> {
        let alias = self
            .alias(champion_id)
            .await
            .ok_or_else(|| anyhow::anyhow!("no champion with id {champion_id} (no client, and Data Dragon couldn't be reached)"))?;
        let final_dir = Self::final_dir(&self.config());
        let numbers = {
            let alias = alias.clone();
            tokio::task::spawn_blocking(move || generate::skin_numbers(&final_dir, &alias))
                .await??
        };
        // The client's names and chromas; with no client, the same data from Community
        // Dragon; failing that, Data Dragon's skin names (no chromas).
        let data = match self
            .lcu
            .get(&format!(
                "/lol-game-data/assets/v1/champions/{champion_id}.json"
            ))
            .await
        {
            Ok(c) => Ok(c),
            Err(_) => self.ddragon.champion(champion_id).await,
        };
        let tiers = data.as_ref().map(skin_tiers).unwrap_or_default();
        let mut known = match data {
            Ok(c) => named_skins(&c),
            Err(e) => {
                log::warn!("[SKINS] No chromas for {alias}: {e:#}");
                match self.ddragon.skins(&alias).await {
                    Ok(skins) => {
                        let mut list: Vec<SkinInfo> = skins
                            .into_iter()
                            .filter(|(n, _)| *n > 0 && numbers.contains(n))
                            .map(|(n, name)| SkinInfo {
                                id: champion_id * 1000 + n as i64,
                                name,
                                chroma_of: None,
                                colors: Vec::new(),
                                image: None,
                                gears: Vec::new(),
                                tier: None,
                                legacy: false,
                            })
                            .collect();
                        list.sort_by_key(|s| s.id);
                        return Ok(list);
                    }
                    Err(e) => {
                        log::warn!("[SKINS] No skin names for {alias}: {e:#}");
                        HashMap::new()
                    }
                }
            }
        };
        // the gears of skins that have them (read from the game's files)
        let gears = {
            let final_dir = Self::final_dir(&self.config());
            let (alias, numbers) = (alias.clone(), numbers.clone());
            tokio::task::spawn_blocking(move || {
                generate::skins_gears(&final_dir, &alias, &numbers).unwrap_or_default()
            })
            .await
            .unwrap_or_default()
        };
        Ok(numbers
            .into_iter()
            .map(|n| {
                let id = champion_id * 1000 + n as i64;
                let (name, chroma_of, colors, image) = known
                    .remove(&id)
                    .unwrap_or_else(|| (format!("{alias} skin {n}"), None, Vec::new(), None));
                SkinInfo {
                    id,
                    name,
                    chroma_of,
                    colors,
                    image,
                    gears: gears.get(&n).cloned().unwrap_or_default(),
                    tier: tiers.get(&id).and_then(|t| t.0.clone()),
                    legacy: tiers.get(&id).is_some_and(|t| t.1),
                }
            })
            .collect())
    }

    /// The skin that goes in for `champion_id` this game: (skin id, gear, chosen for this game
    /// only). The default skin (champion id * 1000) when none is chosen.
    pub fn game_skin(&self, champion_id: i64) -> (i64, u32, bool) {
        if let Some((c, skin, gear)) = *self.game_override.lock().unwrap() {
            if c == champion_id {
                return (skin, gear, true);
            }
        }
        let config = self.config.lock().unwrap();
        let skin = config
            .skin_choices
            .get(&champion_id)
            .copied()
            .unwrap_or(champion_id * 1000);
        let gear = config.gear_choices.get(&champion_id).copied().unwrap_or(0);
        (skin, gear, false)
    }

    /// A skin for this game only (None: the usual one again). In champion select with that
    /// champion locked, it goes in now.
    pub fn set_game_override(self: &Arc<Self>, champion_id: i64, skin: Option<(i64, u32)>) {
        if !IN_GAMES {
            return;
        }
        *self.game_override.lock().unwrap() = skin.map(|(s, g)| (champion_id, s, g));
        log::info!(
            "[SKINS] This game's skin for champion {champion_id}: {}",
            match skin {
                Some((s, g)) => format!("skin {} gear {g}", s % 1000),
                None => "the usual one".into(),
            }
        );
        if self.phase() == "ChampSelect" && *self.my_champion.lock().unwrap() == champion_id {
            let me = self.clone();
            tokio::spawn(async move { me.swap_in_for_game().await });
        }
    }

    /// Called with every champion select session update: this player locking (or changing) a
    /// champion builds that champion's skin and swaps it in.
    pub fn on_champ_select_session(self: &Arc<Self>, session: &Value) {
        if !IN_GAMES {
            return;
        }
        let Some(cell) = session.get("localPlayerCellId").and_then(Value::as_i64) else {
            return;
        };
        let champion = session
            .get("myTeam")
            .and_then(Value::as_array)
            .and_then(|team| {
                team.iter()
                    .find(|p| p.get("cellId").and_then(Value::as_i64) == Some(cell))
            })
            .and_then(|p| p.get("championId"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let others: Vec<i64> = ["myTeam", "theirTeam"]
            .iter()
            .filter_map(|team| session.get(*team).and_then(Value::as_array))
            .flatten()
            .filter(|p| p.get("cellId").and_then(Value::as_i64) != Some(cell))
            .filter_map(|p| p.get("championId").and_then(Value::as_i64))
            .collect();
        self.champions_seen(champion, others);
    }

    /// The champions of this game as now known: when this player's champion or the others
    /// change, what goes in for the game is made anew.
    fn champions_seen(self: &Arc<Self>, mine: i64, others: Vec<i64>) {
        let mut others: Vec<i64> = others
            .into_iter()
            .filter(|c| *c > 0 && *c != mine)
            .collect();
        others.sort_unstable();
        others.dedup();
        let config = self.config();
        let mut changed = false;
        if mine > 0 {
            let mut m = self.my_champion.lock().unwrap();
            if *m != mine {
                *m = mine;
                changed =
                    !config.skin_choices.is_empty() || self.game_override.lock().unwrap().is_some();
            }
        }
        if config.others_default.unwrap_or(true) {
            let mut o = self.others.lock().unwrap();
            if *o != others {
                *o = others;
                changed = true;
            }
        }
        if changed {
            let me = self.clone();
            tokio::spawn(async move { me.swap_in_for_game().await });
        }
    }

    /// The champions of a starting game, from its gameflow session (in blind pick the enemies
    /// are known only now).
    fn game_champions(session: &Value) -> Vec<i64> {
        ["teamOne", "teamTwo"]
            .iter()
            .filter_map(|team| session.pointer(&format!("/gameData/{team}")))
            .filter_map(Value::as_array)
            .flatten()
            .filter_map(|p| p.get("championId").and_then(Value::as_i64))
            .collect()
    }

    fn phase(&self) -> String {
        self.phase.lock().unwrap().clone()
    }

    /// Called with every gameflow session update.
    pub fn on_gameflow_session(self: &Arc<Self>, session: &Value) {
        if !IN_GAMES {
            return;
        }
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
                *self.my_champion.lock().unwrap() = 0;
                *self.game_override.lock().unwrap() = None;
                self.others.lock().unwrap().clear();
                tokio::spawn(async move { me.swap_in_for_game().await });
            }
            "GameStart" | "InProgress" => {
                // enemies not seen in champion select (blind pick) go in now, if still in time
                let mine = *self.my_champion.lock().unwrap();
                self.champions_seen(mine, Self::game_champions(session));
                tokio::spawn(async move { me.swap_out_when_loaded().await });
            }
            // The game crashed or the connection dropped: a WAD still swapped in stays for the
            // reconnect, which swaps it out once loaded like any game
            "Reconnect" => {}
            _ => {
                tokio::spawn(async move {
                    me.clone().put_originals_back().await;
                    // no game: a good time to build the chosen skins for this patch
                    me.prebuild().await;
                });
            }
        }
    }

    /// Champion select: the patched WADs go in (copying only what changed since last time).
    async fn swap_in_for_game(self: Arc<Self>) {
        if !IN_GAMES {
            return;
        }
        let busy = self.busy.lock().await;
        let Some((swapper, final_dir)) = self.swapper() else {
            return;
        };
        let champion_id = *self.my_champion.lock().unwrap();
        let chosen = {
            let (skin, gear, _) = self.game_skin(champion_id);
            (skin % 1000 > 0).then_some(((skin % 1000) as u32, gear))
        };
        let champion = if champion_id > 0 {
            self.alias(champion_id).await
        } else {
            None
        };
        let mut others = Vec::new();
        if self.config.lock().unwrap().others_default.unwrap_or(true) {
            let ids = self.others.lock().unwrap().clone();
            for id in ids {
                match self.alias(id).await {
                    Some(a) if Some(&a) != champion.as_ref() => others.push(a),
                    Some(_) => {} // the same champion as this player's (blind pick)
                    None => log::warn!("[SKINS] No name for champion {id}: left in its skin"),
                }
            }
        }
        let me = self.clone();
        let result = tokio::task::spawn_blocking(move || -> anyhow::Result<usize> {
            if game_running() {
                anyhow::bail!("a game is running already");
            }
            // Anything an earlier game left in goes first: the build reads the game's own files
            if !swapper.put_back(&game_running)?.nothing() {
                anyhow::bail!("not all of the game's own files are back yet");
            }
            let map_id = *me.map_id.lock().unwrap();
            let mut built = match (&champion, chosen) {
                (Some(champion), Some((n, gear))) => {
                    match me.chosen_skin_build(&final_dir, champion, n, gear, map_id) {
                        Ok(b) => b,
                        Err(e) => {
                            log::warn!("[SKINS] No skin for this game: {e:#}");
                            Vec::new()
                        }
                    }
                }
                _ => Vec::new(), // no skin chosen for this champion
            };
            for other in &others {
                match me.defaults_build(&final_dir, other) {
                    Ok(wad) if !built.iter().any(|(r, _)| r.eq_ignore_ascii_case(&wad.0)) => {
                        built.push(wad);
                    }
                    Ok(_) => {}
                    Err(e) => log::warn!("[SKINS] {other} stays in its skin: {e:#}"),
                }
            }
            // the usual Summoner's Rift: its WADs' chunks join the skins'
            let normal_map = me.config.lock().unwrap().normal_map;
            if normal_map && map_id.unwrap_or(PREBUILD_MAP) == PREBUILD_MAP {
                match me.normal_map_build(&final_dir) {
                    Ok(wads) => normal_map::merge_into(&mut built, wads),
                    Err(e) => log::warn!("[MAP] The map stays as the game has it: {e:#}"),
                }
            }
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
            self.put_originals_back().await;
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
            Ok(swapper.put_back(&|| false)?.ours == 0)
        })
        .await;
        match result {
            Ok(Ok(true)) => {
                log::info!("[WAD SWAP] Match loaded: the game's own files are back on disk")
            }
            Ok(Ok(false)) => {}
            Ok(Err(e)) => log::warn!(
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

    /// One try to put League's own files back, whether or not the feature is on: what lies on the
    /// disk alone decides. What is left is tried again by `put_originals_back`.
    async fn put_back_once(self: &Arc<Self>, game_runs: fn() -> bool) -> Left {
        let _busy = self.busy.lock().await;
        let me = self.clone();
        let result = tokio::task::spawn_blocking(move || me.restorer().put_back(&game_runs)).await;
        let left = match result {
            Ok(Ok(left)) => left,
            Ok(Err(e)) => Left {
                copies: 1,
                why: vec![format!("{e:#}")],
                ..Left::default()
            },
            Err(e) => Left {
                copies: 1,
                why: vec![e.to_string()],
                ..Left::default()
            },
        };
        let mut last = self.left.lock().unwrap();
        // (tried again and again: said once)
        if last.why != left.why {
            for why in &left.why {
                log::warn!("[WAD SWAP] Not put back yet: {why}");
            }
        }
        if left.nothing() && !last.nothing() {
            log::info!("[WAD SWAP] All of the game's files are its own");
        }
        *last = left.clone();
        left
    }

    /// Puts League's own files back as soon as no game runs, and tries again until all are.
    pub async fn put_originals_back(self: Arc<Self>) {
        if self.putting_back.swap(true, Ordering::SeqCst) {
            return;
        }
        while !self.put_back_once(game_running).await.nothing() {
            let game_runs = self.left.lock().unwrap().game_runs;
            tokio::time::sleep(if game_runs { EXIT_POLL } else { TRY_AGAIN }).await;
        }
        self.putting_back.store(false, Ordering::SeqCst);
    }

    /// How many of League's files could not be put back, though no game runs.
    pub fn not_put_back(&self) -> usize {
        let left = self.left.lock().unwrap();
        if left.game_runs || left.away {
            return 0;
        }
        left.ours
    }

    /// The feature was turned off.
    pub async fn shut_down(self: Arc<Self>) {
        self.put_originals_back().await;
    }
}

/// A skin's name; for a chroma also the skin it recolours, its colours and its picture.
type Named = (String, Option<i64>, Vec<String>, Option<String>);

/// Where Community Dragon keeps a client asset ("/lol-game-data/assets/ASSETS/...").
fn asset_url(path: &str) -> Option<String> {
    let rest = path.strip_prefix("/lol-game-data/assets/")?;
    Some(format!(
        "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/{}",
        rest.to_lowercase()
    ))
}

/// Skin id -> its tier ("kEpic" read as "Epic"; None for a standard skin) and whether it's a
/// legacy skin, from a champion's data as the client (or Community Dragon) has it.
fn skin_tiers(champion: &Value) -> HashMap<i64, (Option<String>, bool)> {
    champion
        .get("skins")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|skin| {
            let id = skin.get("id").and_then(Value::as_i64)?;
            let tier = skin
                .get("rarity")
                .and_then(Value::as_str)
                .map(|r| r.strip_prefix('k').unwrap_or(r))
                .filter(|r| !r.is_empty() && *r != "NoRarity" && *r != "Default")
                .map(str::to_string);
            let legacy = skin
                .get("isLegacy")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            Some((id, (tier, legacy)))
        })
        .collect()
}

/// Skin id -> its name, and for a chroma its skin, colours and picture, from a champion's
/// data as the client (or Community Dragon) has it.
fn named_skins(champion: &Value) -> HashMap<i64, Named> {
    let mut known = HashMap::new();
    for skin in champion
        .get("skins")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(base_id) = skin.get("id").and_then(Value::as_i64) else {
            continue;
        };
        let name = skin.get("name").and_then(Value::as_str).unwrap_or("");
        known.insert(base_id, (name.to_string(), None, Vec::new(), None));
        for chroma in skin
            .get("chromas")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(id) = chroma.get("id").and_then(Value::as_i64) else {
                continue;
            };
            let name = chroma
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Chroma");
            let colors = chroma
                .get("colors")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_str().map(str::to_string))
                .collect();
            let image = chroma
                .get("chromaPath")
                .and_then(Value::as_str)
                .and_then(asset_url);
            known.insert(id, (name.to_string(), Some(base_id), colors, image));
        }
    }
    known
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_install_folder_riot_recorded() {
        let dir = std::env::temp_dir().join(format!("riot-meta-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("league_of_legends.live.product_settings.yaml");
        std::fs::write(
            &file,
            "product_install_full_path: \"D:/Games/Riot Games/League of Legends\"\nproduct_install_root: \"D:/Games\"\n",
        )
        .unwrap();
        assert_eq!(
            recorded_install(&file),
            Some(PathBuf::from("D:/Games/Riot Games/League of Legends"))
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_the_install_location_from_a_reg_query() {
        let out = "\r\nHKEY_CURRENT_USER\\Software\\...\\Riot Game league_of_legends.live\r\n    InstallLocation    REG_SZ    D:\\Riot Games\\League of Legends\r\n\r\n";
        assert_eq!(
            reg_value(out),
            Some(PathBuf::from(r"D:\Riot Games\League of Legends"))
        );
        assert_eq!(
            reg_value("ERROR: The system was unable to find the specified registry key"),
            None
        );
    }

    #[test]
    fn a_mac_install_keeps_the_game_inside_the_app() {
        assert_eq!(
            game_root(Path::new("/Applications/League of Legends.app")),
            PathBuf::from("/Applications/League of Legends.app/Contents/LoL")
        );
        assert_eq!(
            game_root(Path::new("C:/Riot Games/League of Legends")),
            PathBuf::from("C:/Riot Games/League of Legends")
        );
    }

    /// Against the League installed on this computer: finds it like the app does, lists a
    /// champion's skins and builds one (reads the game's files, writes nothing to them).
    /// `cargo test --lib real_install -- --ignored --nocapture` (`LEAGUE_CHAMPION`, default Ashe).
    #[test]
    #[ignore = "needs League installed"]
    fn real_install_lists_and_builds_a_skin() {
        let final_dir = find_final_dir(install_candidates(None));
        assert!(
            final_dir.is_dir(),
            "no League found ({})",
            final_dir.display()
        );
        println!("game files: {}", final_dir.display());
        let champion = std::env::var("LEAGUE_CHAMPION").unwrap_or_else(|_| "Ashe".into());
        let numbers = generate::skin_numbers(&final_dir, &champion).unwrap();
        println!("{champion}: {} skin BINs: {numbers:?}", numbers.len());
        assert!(!numbers.is_empty());
        let n = numbers[0];
        let started = Instant::now();
        let mut b = builder::Builder::new(&final_dir, Some(PREBUILD_MAP)).unwrap();
        let pkg = generate::skin_package(&final_dir, &champion, n, 0).unwrap();
        b.add_package(&pkg, &format!("{champion} skin {n}"));
        let build = b.finish().unwrap();
        println!(
            "built {:?} into {:?} in {:.1} s",
            build.skins,
            build
                .wads
                .iter()
                .map(|(r, c)| (r.as_str(), c.len()))
                .collect::<Vec<_>>(),
            started.elapsed().as_secs_f32()
        );
        assert!(!build.skins.is_empty(), "the skin was not placed");
    }

    #[test]
    fn tiers_are_read_as_the_client_names_them() {
        let c = serde_json::json!({"skins": [
            {"id": 21000, "rarity": "kNoRarity", "isLegacy": false},
            {"id": 21069, "rarity": "kMythic", "isLegacy": true},
            {"id": 99007, "rarity": "kUltimate"}
        ]});
        let t = skin_tiers(&c);
        assert_eq!(t[&21000], (None, false));
        assert_eq!(t[&21069], (Some("Mythic".into()), true));
        assert_eq!(t[&99007], (Some("Ultimate".into()), false));
    }

    #[test]
    fn chromas_are_read_under_their_skin_with_a_picture() {
        let c = serde_json::json!({"skins": [
            {"id": 22000, "name": "Ashe"},
            {"id": 22011, "name": "Cosmic Queen Ashe", "chromas": [{
                "id": 22012, "name": "Cosmic Queen Ashe (Obsidian)",
                "chromaPath": "/lol-game-data/assets/ASSETS/Characters/Ashe/Skins/Skin12/ChromaPreview.png",
                "colors": ["#27211C", "#27211C"]
            }]}
        ]});
        let known = named_skins(&c);
        assert_eq!(
            known[&22011],
            ("Cosmic Queen Ashe".into(), None, vec![], None)
        );
        let (name, of, colors, image) = &known[&22012];
        assert_eq!(name, "Cosmic Queen Ashe (Obsidian)");
        assert_eq!(*of, Some(22011));
        assert_eq!(colors, &["#27211C", "#27211C"]);
        assert_eq!(
            image.as_deref(),
            Some("https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/assets/characters/ashe/skins/skin12/chromapreview.png")
        );
    }

    #[test]
    fn the_install_is_named_by_its_own_folder() {
        assert_eq!(
            install_of(Path::new(
                "/Applications/League of Legends.app/Contents/LoL/Game/DATA/FINAL"
            )),
            PathBuf::from("/Applications/League of Legends.app")
        );
        assert_eq!(
            install_of(Path::new("C:/Riot Games/League of Legends/Game/DATA/FINAL")),
            PathBuf::from("C:/Riot Games/League of Legends")
        );
    }

    #[test]
    fn the_first_folder_with_game_files_wins() {
        let dir = std::env::temp_dir().join(format!("league-dirs-{}", std::process::id()));
        let good = dir.join("good");
        std::fs::create_dir_all(good.join("Game/DATA/FINAL")).unwrap();
        let found = find_final_dir([dir.join("missing"), good.clone()]);
        assert_eq!(found, good.join("Game").join("DATA").join("FINAL"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    struct NoClient;
    #[async_trait::async_trait]
    impl LcuApiPort for NoClient {
        async fn get(&self, _: &str) -> anyhow::Result<Value> {
            anyhow::bail!("no client")
        }
        async fn post(&self, _: &str, _: Option<&Value>) -> anyhow::Result<Option<Value>> {
            anyhow::bail!("no client")
        }
        async fn put(&self, _: &str, _: Option<&Value>) -> anyhow::Result<Option<Value>> {
            anyhow::bail!("no client")
        }
        async fn patch(&self, _: &str, _: Option<&Value>) -> anyhow::Result<Option<Value>> {
            anyhow::bail!("no client")
        }
        async fn delete(&self, _: &str) -> anyhow::Result<Option<Value>> {
            anyhow::bail!("no client")
        }
    }

    /// Everything on, a champion locked, a game begun: not one file of League's changes, and none
    /// comes beside them.
    #[tokio::test]
    async fn no_setting_and_no_game_changes_leagues_files() {
        let dir = std::env::temp_dir().join(format!("overseer-skins-off-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let final_dir = dir.join("League/Game/DATA/FINAL");
        std::fs::create_dir_all(final_dir.join("Champions")).unwrap();
        for wad in ["Global.wad.client", "Champions/Ashe.wad.client"] {
            std::fs::write(final_dir.join(wad), "original").unwrap();
        }
        let files = || {
            let mut all: Vec<_> = [final_dir.clone(), final_dir.join("Champions")]
                .iter()
                .flat_map(|d| std::fs::read_dir(d).unwrap().flatten())
                // (a folder has no time here: Windows lists it late, from before its files came)
                .map(|f| {
                    let file = std::fs::read(f.path()).ok();
                    let at = std::fs::metadata(f.path()).unwrap().modified().unwrap();
                    (f.path(), file.map(|what| (what, at)))
                })
                .collect();
            all.sort();
            all
        };
        let before = files();
        assert_eq!(before.iter().filter(|(_, file)| file.is_some()).count(), 2);
        let league = serde_json::json!(dir.join("League"));
        let state = dir.join("data/wad-swap.json");
        let service = WadSwapService::new(state, Arc::new(NoClient), move || Some(league.clone()));
        service.configure(&serde_json::json!({
            "skinChoices": { "22": 22011 }, "normalMap": true, "othersDefault": true
        }));
        service.set_enabled(true);
        let phase = |p: &str| {
            serde_json::json!({ "phase": p, "gameData": {
                "queue": { "mapId": 11 }, "teamTwo": [{ "championId": 99 }]
            }})
        };
        let me = serde_json::json!({ "cellId": 0, "championId": 22 });
        let session = serde_json::json!({ "localPlayerCellId": 0, "myTeam": [me] });
        service.on_gameflow_session(&phase("ChampSelect"));
        service.on_champ_select_session(&session);
        service.set_game_override(22, Some((22011, 0)));
        for p in ["GameStart", "InProgress", "Reconnect", "InProgress", "None"] {
            service.on_gameflow_session(&phase(p));
        }
        service.clone().prebuild().await;
        service.clone().swap_in_for_game().await;
        assert!(service.put_back_once(|| false).await.nothing());
        assert_eq!(files(), before);
        assert_eq!(service.not_put_back(), 0);
        assert!(!dir.join("data").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
