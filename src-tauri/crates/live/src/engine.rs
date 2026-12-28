//! The live analysis session: tools/live/live.py's `main` and `Analyzer` in Rust. Decodes the
//! recording in process (decode.rs), runs the champion detector and tracker on every analysed
//! frame, the minion layers on every second one (a worker), the minimap detector at 5 Hz and the
//! cast detectors at 15 Hz (workers skipped while busy), and emits the same JSON messages
//! (hello / reset / chunk / status / error) live.py wrote to stdout.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::abilities::{py_round, AbilityData};
use super::bytetrack::{ByteTracker, Settings as TrackSettings};
use super::camera::Camera;
use super::decode::{self, Crop, Decoder, Request};
use super::hb::Team;
use super::hooks::{self, CastDetector, CastMeta};
use super::image::Image;
use super::jungle::{JungleSettings, JungleWatch};
use super::jungle_track::{PlayersLog, Roles, TrackModel, Tracker};
use super::lasthits::{MinionAssets, MinionLayer};
use super::livecore::{self as lc, ChampLayer, ChampSetup};
use super::minimap::{MinimapDetector, MinimapModels, MinimapSettings, CROP as MINIMAP};
use super::minion_smooth::MinionSmoother;
use super::minions::MinionSettings;
use super::objects::{self, Group, Obj, ObjectDetector};
use super::onnx::{self, Prefer};
use super::playerstats::HUD_BAND;
use super::ui;
use super::waves::{self, WaveLive, WaveModel};
use super::yolo::{self, Nms, Yolo};
use crate::LockExt;
use ort::session::Session;

/// minion bars, popups and the CS counter at 15 of the 30 analysed fps
/// frames without the full-screen panel before the overlay comes back
const UI_CLEAR_AFTER: u32 = 3;
const LH_EVERY: i64 = 2;
/// champion identity runs on every this many frames (each track votes)
const ID_EVERY: i64 = 3;
const MM_HZ: f64 = 5.0;
const HOOK_WORKERS: usize = 2;
const STATS_EVERY_S: f64 = 1.0;
pub const TOOL: &str = "overseer (in-process)";

/// What the session loads and how it runs. `live.config.json` next to this crate (optional;
/// `OVERSEER_LIVE_DIR` moves it) overrides any of the defaults, paths relative to the tools folder.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Config {
    pub tools: PathBuf,
    /// the champion detector: class names from its sidecar JSON or ONNX metadata, any of "self",
    /// "ally", "enemy" (a model without "self" finds our champion by its yellow health bar)
    pub champions_model: PathBuf,
    /// the detector to fall back to if that one won't load
    pub champions_fallback: PathBuf,
    /// the champion identity CNN (names each champion box; `<model>.json` holds its vocab). Off
    /// (empty) by default for now: set it in live.config.json, e.g. "vision/models/champ_id_curve50.onnx"
    pub identity_model: PathBuf,
    pub identity_fallback: PathBuf,
    /// the one-stage champion detector (one class per champion) that names the boxes when no
    /// identity CNN is set: each track votes on its best-overlapping anchor's class scores
    pub names_model: PathBuf,
    pub camera: PathBuf,
    /// the minimap icon YOLO and portrait CNN (tools/minimap/export_onnx.py)
    pub minimap_icons: PathBuf,
    pub minimap_portraits: PathBuf,
    pub minimap_calib: PathBuf,
    /// the cast detectors (tools/vision/src/castdet/export_onnx.py)
    pub castdet_dir: PathBuf,
    pub stun_template: PathBuf,
    pub ddragon_cache: PathBuf,
    pub db: PathBuf,
    pub device: Prefer,
    /// CPU threads for the decoder's scaling and each model
    pub threads: usize,
    /// folders with the CUDA 13 and cuDNN 9 DLLs for the CUDA execution provider
    pub cuda_dirs: Vec<PathBuf>,
    pub fps: f64,
    pub height: usize,
    pub ahead: f64,
    pub chunk: f64,
    pub imgsz: usize,
    pub conf: f32,
    /// the champion detector's NMS overlap
    #[serde(default = "default_champ_iou")]
    pub champ_iou: f32,
    /// the champion tracker's motion term (bytetrack::Settings::motion_w; bar-team models only)
    pub track_motion: f64,
    /// the champion tracker uses time: the bar team gate, camera-pan compensation and taking our
    /// lost track back (bar-team models only)
    pub track_time: bool,
    pub lasthits: bool,
    pub jungle: bool,
    /// the jungle layer's movement model and gank-risk trees (assets/jgtrack_live.json, from
    /// overseer-training coach/jgtrack_export.py); missing: the reach circle alone
    #[serde(default)]
    pub jungle_model: PathBuf,
    /// how readily the jungle layer warns of a gank: "fewer" (as many ganks as the old reach
    /// circle, about 4.9 warnings per 10 lane-minutes vs its 6.8), "more" (the circle's warned
    /// time: 161 of 243 ganks vs 147, 5.8 a 10 min) or "circle" (the old reach circle, no model)
    #[serde(default = "default_jungle_warn")]
    pub jungle_warn: String,
    /// the bot lane wave from the minimap and the minion bars (waves.rs), its trees in
    /// assets/waves_live.json (overseer-training coach/waves/train_live.py); missing: off
    pub waves: bool,
    pub waves_model: PathBuf,
    pub hooks: bool,
    /// the many-class object detector (DLL labels: champions by name, minions, monsters, wards,
    /// structures, missiles...; objects.rs), its classes from `<model>.json`. Empty: off (the
    /// default until a model exists), e.g. "vision/models/dll_objects.onnx"
    pub objects_model: PathBuf,
    /// the minimap icon model (same sidecar, `"region": "minimap"` and its `crop`). Empty: off
    pub objects_minimap_model: PathBuf,
    /// the object detector's champions stand in for the champion detector's (teams from the
    /// health bars, names from its classes when no identity model is set); else it runs alongside
    pub objects_replace_champions: bool,
    /// the object detector runs on every this many analysed frames (its boxes stay up between)
    pub objects_every: i64,
}

impl Default for Config {
    fn default() -> Self {
        Self::in_tools(&default_tools())
    }
}

fn default_jungle_warn() -> String {
    "fewer".into()
}

/// Where an installed app may have files of its own: beside the program, and its data folder.
fn installed() -> Vec<PathBuf> {
    let program = std::env::current_exe().ok();
    let beside = program.and_then(|p| Some(p.parent()?.to_path_buf()));
    let data = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("bigfatlp.overseer"));
    beside.into_iter().chain(data).collect()
}

/// The folder that was chosen, else the first `name` in `roots` that has `needs` in it, else the
/// one in the source tree (only there on the computer the app was built on).
fn place(
    chosen: Option<PathBuf>,
    roots: &[PathBuf],
    (name, needs): (&str, &str),
    source: PathBuf,
) -> PathBuf {
    let here = || {
        let mut folders = roots.iter().map(|r| r.join(name));
        folders.find(|f| f.join(needs).is_dir())
    };
    chosen.or_else(here).unwrap_or(source)
}

/// The app's own live files: `live.config.json` and `assets/` (digit, popup and stun templates,
/// the minion-type table). `OVERSEER_LIVE_DIR`, else `live/` of the installed app, else this
/// crate's folder in the source tree.
pub fn live_dir() -> PathBuf {
    let chosen = std::env::var_os("OVERSEER_LIVE_DIR").map(PathBuf::from);
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    place(chosen, &installed(), ("live", "assets"), source)
}

/// The training repo's folder with the models (overseer-training, at `tools/` in the source
/// tree): `OVERSEER_TOOLS_DIR`, else `tools/` of the installed app, else the tools folder of the
/// source tree this app was built from.
pub fn default_tools() -> PathBuf {
    let chosen = std::env::var_os("OVERSEER_TOOLS_DIR").map(PathBuf::from);
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("tools");
    place(chosen, &installed(), ("tools", "vision/models"), source)
}

impl Config {
    /// Whether the champion detector is on this computer: nothing runs without it.
    pub fn ready(&self) -> bool {
        self.champions_model.is_file() || self.champions_fallback.is_file()
    }

    pub fn in_tools(tools: &Path) -> Self {
        let mm = MinimapModels::in_tools(tools);
        let vision = tools.join("vision");
        let cuda = std::env::var_os("CUDA_PATH").map(PathBuf::from);
        let mut cuda_dirs: Vec<PathBuf> = cuda
            .iter()
            .flat_map(|c| [c.join("bin").join("x64"), c.join("bin")])
            .collect();
        // cuDNN 9: CUDNN_PATH (a system-wide install), else the old research venv's copy (torch)
        if let Some(c) = std::env::var_os("CUDNN_PATH").map(PathBuf::from) {
            cuda_dirs.extend([c.join("bin").join("x64"), c.join("bin")]);
        }
        cuda_dirs.push(tools.join("live/.venv/Lib/site-packages/torch/lib"));
        Self {
            tools: tools.to_path_buf(),
            // newest first: v3 (yolo26s) and v2 (YOLO11n) on the one-stage labels of all 23
            // training games, then the first ally/enemy detector, then the old three-class one
            champions_model: first_file(&[
                vision.join("models/champ_det_v3.onnx"),
                vision.join("models/champ_det_v2.onnx"),
                vision.join("models/champ_det.onnx"),
                vision.join("models/champs_y11n.onnx"),
            ]),
            champions_fallback: first_file(&[
                vision.join("models/champ_det_v2.onnx"),
                vision.join("models/champ_det.onnx"),
                vision.join("models/champs_y11n.onnx"),
            ]),
            identity_model: PathBuf::new(),
            identity_fallback: PathBuf::new(),
            names_model: first_file(&[vision.join("models/champ_names_v1.onnx")]),
            camera: if vision.join("camera_calib.json").exists() {
                vision.join("camera_calib.json")
            } else {
                vision.join("camera.json")
            },
            minimap_icons: mm.icons,
            minimap_portraits: mm.portraits,
            minimap_calib: mm.calib,
            castdet_dir: vision.join("out/castdet"),
            stun_template: live_dir().join("assets/tpl_stunned.png"),
            ddragon_cache: std::env::var_os("APPDATA")
                .map(|a| PathBuf::from(a).join("bigfatlp.overseer").join("ddragon"))
                .unwrap_or_else(|| std::env::temp_dir().join("overseer-ddragon")),
            db: std::env::var_os("APPDATA")
                .map(|a| {
                    PathBuf::from(a)
                        .join("bigfatlp.overseer")
                        .join("match-stats.db")
                })
                .unwrap_or_default(),
            device: Prefer::Gpu,
            threads: 2,
            cuda_dirs,
            fps: 30.0,
            height: 1080,
            ahead: 30.0,
            chunk: 0.5,
            imgsz: 960,
            // the operating point the detectors are scored at, and the tracker's high threshold
            conf: 0.25,
            champ_iou: default_champ_iou(),
            track_motion: 0.0,
            track_time: true,
            // the minion layers and hook detection belong to the retired first demo
            lasthits: false,
            jungle: true,
            jungle_model: live_dir().join("assets/jgtrack_live.json"),
            jungle_warn: default_jungle_warn(),
            waves: true,
            waves_model: live_dir().join("assets/waves_live.json"),
            hooks: false,
            objects_model: PathBuf::new(),
            objects_minimap_model: PathBuf::new(),
            objects_replace_champions: false,
            objects_every: 1,
        }
    }

    /// The defaults with the app's `live.config.json` on top (relative paths from the tools folder).
    pub fn load(tools: &Path) -> Result<Self> {
        Self::load_from(tools, &live_dir().join("live.config.json"))
    }

    /// The defaults with the config file at `path` on top (if it exists).
    pub fn load_from(tools: &Path, path: &Path) -> Result<Self> {
        let base = serde_json::to_value(ConfigPaths::from(&Self::in_tools(tools)))?;
        let mut v = base;
        if path.is_file() {
            let over: Value = serde_json::from_str(&std::fs::read_to_string(path)?)
                .with_context(|| format!("reading {}", path.display()))?;
            if let (Some(b), Some(o)) = (v.as_object_mut(), over.as_object()) {
                for (k, x) in o {
                    b.insert(k.clone(), x.clone());
                }
            }
        }
        let mut c: Config = serde_json::from_value(v)?;
        let abs = |p: &mut PathBuf| {
            if p.is_relative() && !p.as_os_str().is_empty() {
                *p = tools.join(&*p);
            }
        };
        for p in [
            &mut c.champions_model,
            &mut c.champions_fallback,
            &mut c.identity_model,
            &mut c.identity_fallback,
            &mut c.names_model,
            &mut c.camera,
            &mut c.minimap_icons,
            &mut c.minimap_portraits,
            &mut c.minimap_calib,
            &mut c.castdet_dir,
            &mut c.stun_template,
            &mut c.ddragon_cache,
            &mut c.objects_model,
            &mut c.objects_minimap_model,
            &mut c.jungle_model,
            &mut c.waves_model,
        ] {
            abs(p);
        }
        c.cuda_dirs.iter_mut().for_each(abs);
        c.tools = tools.to_path_buf();
        Ok(c)
    }
}

/// Config as JSON (for the override merge).
#[derive(serde::Serialize)]
struct ConfigPaths(Value);

impl From<&Config> for ConfigPaths {
    fn from(c: &Config) -> Self {
        ConfigPaths(json!({
            "tools": c.tools, "champions_model": c.champions_model, "champions_fallback": c.champions_fallback, "identity_model": c.identity_model, "names_model": c.names_model, "camera": c.camera,
            "minimap_icons": c.minimap_icons, "minimap_portraits": c.minimap_portraits,
            "minimap_calib": c.minimap_calib, "castdet_dir": c.castdet_dir,
            "stun_template": c.stun_template, "ddragon_cache": c.ddragon_cache, "db": c.db,
            "device": c.device, "threads": c.threads, "cuda_dirs": c.cuda_dirs, "fps": c.fps,
            "height": c.height, "ahead": c.ahead, "chunk": c.chunk, "imgsz": c.imgsz, "conf": c.conf, "champ_iou": c.champ_iou,
            "lasthits": c.lasthits, "jungle": c.jungle, "jungle_model": c.jungle_model, "jungle_warn": c.jungle_warn, "waves": c.waves, "waves_model": c.waves_model, "hooks": c.hooks,
            "objects_model": c.objects_model, "objects_minimap_model": c.objects_minimap_model,
            "objects_replace_champions": c.objects_replace_champions, "objects_every": c.objects_every,
        }))
    }
}

fn default_champ_iou() -> f32 {
    0.7
}

/// The first of these that exists, else the last.
fn first_file(paths: &[PathBuf]) -> PathBuf {
    paths
        .iter()
        .find(|p| p.is_file())
        .or(paths.last())
        .cloned()
        .unwrap_or_default()
}

/// A champion detector's class names -> the engine's classes (0 self, 1 ally, 2 enemy).
pub fn champion_classes(names: &[String]) -> Result<Vec<usize>> {
    names
        .iter()
        .map(|n| match n.to_ascii_lowercase().as_str() {
            "self" | "me" | "player" => Ok(0),
            "ally" => Ok(1),
            "enemy" => Ok(2),
            other => Err(anyhow!("unknown champion class {other:?}")),
        })
        .collect()
}

/// What the player tells the session (live_overlay_send).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Playhead(f64),
    Seek(f64),
    Stop,
}

/// Models that outlive a session (loading them is the slow part of starting).
pub struct Models {
    pub champions: Yolo,
    /// the detector's class -> the engine's (0 self, 1 ally, 2 enemy; hb::Team::from_class)
    pub champ_classes: Vec<usize>,
    /// names champion boxes (None: lane names only)
    pub identity: Option<crate::identity::Identity>,
    /// names champion boxes from the one-stage detector when there is no identity CNN
    pub namer: Option<crate::identity::Namer>,
    pub minion_assets: Option<Arc<MinionAssets>>,
    /// the many-class object detector and the minimap icon model (None: off)
    pub objects: Option<ObjectDetector>,
    pub objects_minimap: Option<ObjectDetector>,
    pub device: onnx::Device,
}

impl Models {
    pub fn load(cfg: &Config) -> Result<Models> {
        onnx::add_dll_dirs(&cfg.cuda_dirs);
        let load = |path: &Path| -> Result<(Session, onnx::Device, Vec<usize>, usize, f32)> {
            let (session, device) = onnx::session(path, cfg.device, cfg.threads)?;
            let names = yolo::class_names(&session, path)?;
            let map = champion_classes(&names)
                .with_context(|| format!("{}: classes {names:?}", path.display()))?;
            // a model runs at the size it was trained at (its sidecar), else the configured one
            let imgsz = yolo::trained_imgsz(path).unwrap_or(cfg.imgsz);
            // and at the cutoff it was scored at, unless OVERSEER_CHAMP_CONF says otherwise
            let conf = std::env::var("OVERSEER_CHAMP_CONF")
                .ok()
                .and_then(|v| v.parse().ok())
                .or_else(|| yolo::scored_conf(path))
                .unwrap_or(cfg.conf);
            log::info!(
                "live overlay: champion detector {} ({names:?}, {imgsz} px, conf {conf}) on {}",
                path.display(),
                device.name()
            );
            Ok((session, device, map, imgsz, conf))
        };
        let (session, device, champ_classes, imgsz, conf) = match load(&cfg.champions_model) {
            Ok(x) => x,
            Err(e) if cfg.champions_fallback != cfg.champions_model => {
                log::warn!(
                    "live overlay: {e:#}; using {}",
                    cfg.champions_fallback.display()
                );
                load(&cfg.champions_fallback)?
            }
            Err(e) => return Err(e),
        };
        let champions = Yolo {
            session,
            device,
            imgsz,
            nms: Nms {
                conf,
                iou: cfg.champ_iou,
                agnostic: true,
                max_det: 300,
            },
        };
        let minion_assets = if cfg.lasthits {
            match MinionAssets::load(&cfg.tools, &MinionSettings::default()) {
                Ok(a) => Some(Arc::new(a)),
                Err(e) => {
                    log::warn!("live overlay: minion layers off: {e:#}");
                    None
                }
            }
        } else {
            None
        };
        let identity = [&cfg.identity_model, &cfg.identity_fallback]
            .into_iter()
            .filter(|p| !p.as_os_str().is_empty())
            .find_map(
                |p| match crate::identity::Identity::load(p, cfg.device, cfg.threads) {
                    Ok(m) => {
                        log::info!("live overlay: champion identity {}", p.display());
                        Some(m)
                    }
                    Err(e) => {
                        log::warn!("live overlay: champion identity {}: {e:#}", p.display());
                        None
                    }
                },
            );
        let namer = if identity.is_some() || !cfg.names_model.is_file() {
            None
        } else {
            match crate::identity::Namer::load(&cfg.names_model, cfg.device, cfg.threads) {
                Ok(m) => {
                    log::info!(
                        "live overlay: champion names from {} ({} classes)",
                        cfg.names_model.display(),
                        m.vocab.len()
                    );
                    Some(m)
                }
                Err(e) => {
                    log::warn!(
                        "live overlay: champion names {}: {e:#}",
                        cfg.names_model.display()
                    );
                    None
                }
            }
        };
        let objects = load_objects(cfg, &cfg.objects_model, "object detector");
        let objects_minimap = load_objects(cfg, &cfg.objects_minimap_model, "minimap icons");
        Ok(Models {
            champions,
            champ_classes,
            identity,
            namer,
            minion_assets,
            objects,
            objects_minimap,
            device,
        })
    }
}

/// A many-class detector, if one is set and loads (a failure is logged, the rest runs without it).
fn load_objects(cfg: &Config, path: &Path, what: &str) -> Option<ObjectDetector> {
    if path.as_os_str().is_empty() {
        return None;
    }
    match ObjectDetector::load(path, cfg.device, cfg.threads, cfg.imgsz, cfg.conf) {
        Ok(d) => {
            log::info!(
                "live overlay: {what} {} ({} classes, groups {:?}, {} px, conf {})",
                path.display(),
                d.side.classes.len(),
                d.side.groups(),
                d.yolo.imgsz,
                d.yolo.nms.conf
            );
            Some(d)
        }
        Err(e) => {
            log::warn!("live overlay: {what} {}: {e:#}", path.display());
            None
        }
    }
}

/// The object detector stands in for the champion detector.
fn replaces_champions(cfg: &Config, models: &Models) -> bool {
    cfg.objects_replace_champions && models.objects.is_some()
}

/// Achieved rate of a layer (runs per video second), for the status line.
#[derive(Default)]
struct Rate {
    n: u64,
    skipped: u64,
    t0: Option<f64>,
    t1: f64,
}

impl Rate {
    fn ran(&mut self, t: f64) {
        self.n += 1;
        self.t0.get_or_insert(t);
        self.t1 = t;
    }
    fn hz(&self) -> f64 {
        match self.t0 {
            Some(t0) if self.t1 > t0 => py_round(self.n as f64 / (self.t1 - t0), 1),
            _ => 0.0,
        }
    }
}

type Rates = Arc<Mutex<HashMap<&'static str, Rate>>>;

// --- workers -------------------------------------------------------------------------------------

struct MinionJob {
    t: f64,
    img: Arc<Image>,
    cam: (f64, f64),
    feet: Option<(f64, f64)>,
    pb: Option<[f64; 4]>,
    hud: Option<Image>,
}

type MinionOut = (Vec<Value>, Option<Option<Value>>);

/// The minion layer on its own thread (live.py's LH_POOL).
struct MinionWorker {
    tx: Sender<MinionJob>,
    rx: Receiver<MinionOut>,
    layer: Arc<Mutex<MinionLayer>>,
}

impl MinionWorker {
    fn new(assets: Arc<MinionAssets>, layer: MinionLayer, cam: Camera, rates: Rates) -> Self {
        let (tx, jobs) = channel::<MinionJob>();
        let (done, rx) = channel();
        let layer = Arc::new(Mutex::new(layer));
        let l = layer.clone();
        std::thread::Builder::new()
            .name("live-minions".into())
            .spawn(move || {
                for j in jobs {
                    let to_ground = |u: f64, v: f64| cam.to_ground(u, v);
                    let out = l.lock_or_recover().run(
                        &assets,
                        j.t,
                        &j.img,
                        j.cam,
                        j.feet,
                        j.pb,
                        j.hud.as_ref(),
                        &to_ground,
                    );
                    rates
                        .lock_or_recover()
                        .entry("minions")
                        .or_default()
                        .ran(j.t);
                    if done.send(out).is_err() {
                        break;
                    }
                }
            })
            .expect("minion thread");
        Self { tx, rx, layer }
    }
}

/// The enemy jungler's deaths in this recording's game come from the app's in-game players log
/// (`<APPDATA>/bigfatlp.overseer/logs/players-<day>.jsonl`, the start day and the next), read as
/// it grows.
fn jungler_log(side: &Value, lane: &lc::Lane) -> Option<PlayersLog> {
    let name = side["enemies"].as_array().and_then(|a| {
        a.iter()
            .find(|x| x["position"].as_str() == Some("JUNGLE"))
            .and_then(|x| x["champion"].as_str())
    })?;
    let start_ms = lc::started_ms(side, lane)?;
    let day = side["startedAt"]
        .as_str()
        .and_then(|s| chrono::NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok())?;
    let dir = PathBuf::from(std::env::var_os("APPDATA")?)
        .join("bigfatlp.overseer")
        .join("logs");
    // a game in progress has no length yet: allow a long one
    let len_s = side["durationS"].as_f64().unwrap_or(4.0 * 3600.0);
    let files = [Some(day), day.succ_opt()]
        .into_iter()
        .flatten()
        .map(|d| dir.join(format!("players-{}.jsonl", d.format("%Y-%m-%d"))))
        .collect();
    let known = side["gameStartS"].as_f64().is_some_and(|v| v != 0.0);
    let lag = if known {
        super::jungle_track::KNOWN_START
    } else {
        super::jungle_track::RECORDING_START
    };
    Some(PlayersLog::new(files, name, start_ms, len_s, lag))
}

/// The wave reader on its own thread, skipped while busy (2 samples a second; the minimap's
/// background median every 30 s takes longest).
struct WaveWorker {
    tx: Sender<(f64, Image, Image)>,
    busy: Arc<std::sync::atomic::AtomicBool>,
    live: Arc<Mutex<WaveLive>>,
}

impl WaveWorker {
    fn new(live: WaveLive, rates: Rates) -> Self {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (tx, jobs) = channel::<(f64, Image, Image)>();
        let busy = Arc::new(AtomicBool::new(false));
        let live = Arc::new(Mutex::new(live));
        let (b, l) = (busy.clone(), live.clone());
        std::thread::Builder::new()
            .name("live-waves".into())
            .spawn(move || {
                for (t, mm, play) in jobs {
                    l.lock_or_recover().feed(t, &mm, Some(&play));
                    rates.lock_or_recover().entry("waves").or_default().ran(t);
                    b.store(false, Ordering::SeqCst);
                }
            })
            .expect("waves thread");
        Self { tx, busy, live }
    }
}

/// The wave model, loaded once per file (checked against its own test rows).
fn wave_model(path: &Path) -> Result<Arc<WaveModel>> {
    static CACHE: Mutex<Option<(PathBuf, Arc<WaveModel>)>> = Mutex::new(None);
    let mut c = CACHE.lock_or_recover();
    if let Some((p, m)) = c.as_ref() {
        if p == path {
            return Ok(m.clone());
        }
    }
    let m = WaveModel::load(path)?;
    let diff = m.self_test();
    anyhow::ensure!(
        diff < 1e-3,
        "{} doesn't match its test rows ({diff})",
        path.display()
    );
    let m = Arc::new(m);
    *c = Some((path.to_path_buf(), m.clone()));
    Ok(m)
}

/// The jungle model, loaded once per file (2.7 MB of JSON; checked against its own test rows).
fn track_model(path: &Path) -> Result<Arc<TrackModel>> {
    static CACHE: Mutex<Option<(PathBuf, Arc<TrackModel>)>> = Mutex::new(None);
    let mut c = CACHE.lock_or_recover();
    if let Some((p, m)) = c.as_ref() {
        if p == path {
            return Ok(m.clone());
        }
    }
    let m = TrackModel::load(path)?;
    let diff = m.self_test();
    anyhow::ensure!(
        diff < 1e-3,
        "{} doesn't match its test rows ({diff})",
        path.display()
    );
    let m = Arc::new(m);
    *c = Some((path.to_path_buf(), m.clone()));
    Ok(m)
}

/// a minimap call's icons and its recording second
type MmLatest = (f64, Vec<crate::minimap::MmDet>);

/// The minimap detector on its own thread, skipped while busy (live.py's MM_POOL).
struct MinimapWorker {
    tx: Sender<(f64, Image)>,
    busy: Arc<std::sync::atomic::AtomicBool>,
    watch: Arc<Mutex<JungleWatch>>,
    /// the last call's icons and its recording second (the lane triangle places an unseen support
    /// from them, spacing.rs)
    latest: Arc<Mutex<Option<MmLatest>>>,
}

impl MinimapWorker {
    fn new(mut det: MinimapDetector, watch: JungleWatch, rates: Rates) -> Self {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (tx, jobs) = channel::<(f64, Image)>();
        let busy = Arc::new(AtomicBool::new(false));
        let watch = Arc::new(Mutex::new(watch));
        let latest = Arc::new(Mutex::new(None));
        let (b, w, l) = (busy.clone(), watch.clone(), latest.clone());
        std::thread::Builder::new()
            .name("live-minimap".into())
            .spawn(move || {
                // OVERSEER_MM_DUMP=<file.jsonl>: each call's icons, for measuring
                let dump = std::env::var_os("OVERSEER_MM_DUMP");
                for (t, mm) in jobs {
                    match det.detect(&mm) {
                        Ok(d) => {
                            if let Some(p) = &dump {
                                use std::io::Write;
                                let icons: Vec<Value> = d.iter().map(|m| json!({"c": m.champion, "x": m.px, "y": m.py, "conf": m.conf})).collect();
                                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                                    let _ = writeln!(f, "{}", json!({"t": t, "icons": icons}));
                                }
                            }
                            w.lock_or_recover().feed(t, &d);
                            *l.lock_or_recover() = Some((t, d));
                        }
                        Err(e) => log::warn!("live overlay: jungle: {e:#}"),
                    }
                    rates.lock_or_recover().entry("jungle").or_default().ran(t);
                    b.store(false, Ordering::SeqCst);
                }
            })
            .expect("minimap thread");
        Self {
            tx,
            busy,
            watch,
            latest,
        }
    }
}

struct FeatJob {
    meta: Arc<CastMeta>,
    f: Arc<Image>,
    prev: Arc<Image>,
    feet: (f64, f64),
    s: f64,
    reply: Sender<Vec<f32>>,
}

enum Feat {
    None,
    Pending(Receiver<Vec<f32>>),
    Failed,
    Done(Vec<f32>),
}

impl Feat {
    fn poll(&mut self, wait: bool) -> bool {
        if let Feat::Pending(rx) = self {
            let r = if wait {
                rx.recv().map_err(|_| TryRecvError::Disconnected)
            } else {
                rx.try_recv()
            };
            match r {
                Ok(v) => *self = Feat::Done(v),
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => *self = Feat::Failed,
            }
        }
        true
    }
}

/// Two feature workers for the cast detectors (live.py's HOOK_POOL).
fn hook_pool() -> Sender<FeatJob> {
    let (tx, rx) = channel::<FeatJob>();
    let rx = Arc::new(Mutex::new(rx));
    for k in 0..HOOK_WORKERS {
        let rx = rx.clone();
        std::thread::Builder::new()
            .name(format!("live-hooks-{k}"))
            .spawn(move || loop {
                let job = { rx.lock_or_recover().recv() };
                let Ok(j) = job else { break };
                let v = hooks::features_with(&j.meta, &j.f, Some(&j.prev), j.feet, j.s);
                let _ = j.reply.send(v);
            })
            .expect("hook thread");
    }
    tx
}

// --- the per-game analyser -----------------------------------------------------------------------

struct Game {
    lane: lc::Lane,
    dd_version: String,
    champions: Map<String, Value>,
    levels_source: lc::Levels,
    me_id: String,
    allies: Vec<String>,
    enemies: Vec<String>,
    jungler: Option<String>,
    roles: Roles,
    /// the enemy jungler's deaths come from the app's in-game players log
    jungler_log: Option<PlayersLog>,
    ranges: HashMap<String, i64>,
}

fn champ_id(name: &str, champions: &Map<String, Value>) -> String {
    for c in champions.values() {
        if c["name"].as_str() == Some(name) || c["id"].as_str() == Some(name) {
            return c["id"].as_str().unwrap_or(name).to_string();
        }
    }
    name.replace([' ', '\'', '.'], "")
}

pub struct Analyzer {
    cfg: Config,
    w: usize,
    h: usize,
    src_h: usize,
    s: f64,
    scale: f64,
    game: Game,
    champ: ChampLayer,
    tracker: Option<ByteTracker>,
    minions: Option<MinionWorker>,
    lh_job: Option<usize>,
    stats_t: f64,
    /// our champion has been seen in a game frame: before that (loading screen, the first
    /// seconds) the HUD readout isn't drawn
    me_seen: bool,
    /// the camera pan (px) at the last tracked frame
    cam_prev: Option<[f64; 2]>,
    /// a champion health bar has been seen (the game is on screen)
    bar_seen: bool,
    /// steadies the minion units for drawing (minion_smooth.rs)
    msmooth: MinionSmoother,
    /// the last steadied minion units, for frames between minion steps
    last_minions: Vec<Value>,
    /// a full-screen panel (scoreboard, shop) is up: steps since it was last seen
    ui_clear: u32,
    mm: Option<MinimapWorker>,
    mm_t: f64,
    waves: Option<WaveWorker>,
    casts: Vec<CastDetector>,
    metas: Vec<Arc<CastMeta>>,
    hook_tx: Option<Sender<FeatJob>>,
    hook_t: f64,
    hook_prev: Option<Arc<Image>>,
    hook_q: VecDeque<(f64, Vec<Feat>)>,
    rates: Rates,
    pub lasthits_stats: Value,
    /// the object detector's last result, drawn on the frames between its runs
    objs: Vec<Obj>,
    /// the minimap icon model's last result and when it ran
    mm_objs: Vec<Obj>,
    mm_obj_t: f64,
}

impl Analyzer {
    fn new(
        cfg: &Config,
        models: &Models,
        recording: &Path,
        src: (usize, usize),
    ) -> Result<(Analyzer, Value)> {
        let side = lc::read_sidecar(recording)
            .map_err(|e| anyhow!("no game details beside the recording ({e:#})"))?;
        let lane = lc::lane_of(&side);
        let (dd_version, champions) = lc::ddragon(&cfg.ddragon_cache);
        let champs = vec![
            Some(lane.player.clone()),
            lane.support.clone(),
            lane.enemy_adc.clone(),
            lane.enemy_sup.clone(),
        ];
        let ranges = lc::ranges_for(&champs, &champions);
        let resources: HashMap<String, Option<String>> = champs
            .iter()
            .flatten()
            .map(|c| (c.clone(), lc::resource_of(c, &champions)))
            .collect();
        let icons: HashMap<String, HashMap<String, String>> = champs
            .iter()
            .flatten()
            .map(|c| (c.clone(), lc::spell_icons(c, &champions)))
            .collect();
        let levels = lc::Levels::from_db(&cfg.db, &lane, lc::started_ms(&side, &lane));
        let (src_w, src_h) = src;
        let h = cfg.height.min(src_h);
        let w = ((src_w as f64 * h as f64 / src_h as f64 / 2.0).round() as usize) * 2;
        let cam = Camera::load(&cfg.camera, w as f64, h as f64)?;
        let mut header = lc::header(
            recording,
            src_w,
            src_h,
            cfg.fps,
            &lane,
            &dd_version,
            &levels,
            if models.device == onnx::Device::Cpu {
                "cpu"
            } else {
                "cuda"
            },
            0.0,
            TOOL,
        );
        // the object layers the frontend can offer (each group once)
        let mut groups: Vec<Group> = Vec::new();
        for d in [&models.objects, &models.objects_minimap]
            .into_iter()
            .flatten()
        {
            for g in d.side.groups() {
                if !groups.contains(&g) {
                    groups.push(g);
                }
            }
        }
        if !groups.is_empty() {
            header["object_groups"] = json!(groups);
        }
        let ids = |team: &str| -> Vec<String> {
            side[team]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x["champion"].as_str())
                        .map(|n| champ_id(n, &champions))
                        .collect()
                })
                .unwrap_or_default()
        };
        let allies = ids("allies");
        let enemies = ids("enemies");
        let jungler = side["enemies"].as_array().and_then(|a| {
            a.iter()
                .find(|x| x["position"].as_str() == Some("JUNGLE"))
                .and_then(|x| x["champion"].as_str())
                .map(|n| champ_id(n, &champions))
        });
        let me_id = champ_id(&lane.player, &champions);
        let at = |team: &str, p: &str| -> Option<String> {
            side[team].as_array().and_then(|a| {
                a.iter()
                    .find(|x| x["position"].as_str() == Some(p))
                    .and_then(|x| x["champion"].as_str())
                    .map(|n| champ_id(n, &champions))
            })
        };
        let roles = Roles {
            me: me_id.clone(),
            support: lane.support.as_deref().map(|n| champ_id(n, &champions)),
            my_jungler: at("allies", "JUNGLE"),
            jungler: jungler.clone().unwrap_or_default(),
            enemy_adc: lane.enemy_adc.as_deref().map(|n| champ_id(n, &champions)),
            enemy_support: lane.enemy_sup.as_deref().map(|n| champ_id(n, &champions)),
            enemy_mid: at("enemies", "MIDDLE"),
            enemy_top: at("enemies", "TOP"),
        };
        let jungler_log = jungler_log(&side, &lane);
        let mut champ = ChampLayer::new(ChampSetup {
            lane: lane.clone(),
            cam,
            levels: lc::Levels::from_db(&cfg.db, &lane, lc::started_ms(&side, &lane)),
            ranges: ranges.clone(),
            resources,
            icons,
            mana_costs: lc::mana_costs(&champs, &champions),
            fps: cfg.fps,
            w,
            h,
            src_h,
            data: Arc::new(AbilityData::built_in()),
            stun_template: Some(cfg.stun_template.clone()),
        });
        // the object detector has no self / ally / enemy classes: the bars give the team
        champ.self_from_bar = replaces_champions(cfg, models) || !models.champ_classes.contains(&0);
        let names = |team: &str| -> Vec<String> {
            side[team]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x["champion"].as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default()
        };
        champ.roster = [names("allies"), names("enemies")];
        let casts = if cfg.hooks {
            let enemies_lane = [lane.enemy_adc.as_deref(), lane.enemy_sup.as_deref()];
            hooks::detectors_for(
                &enemies_lane,
                |n| champ_id(n, &champions),
                &cfg.castdet_dir,
                cfg.device,
                cfg.threads,
            )
            .into_iter()
            .filter(|d| d.usable())
            .collect()
        } else {
            Vec::new()
        };
        let metas = casts
            .iter()
            .map(|d: &CastDetector| Arc::new(d.meta.clone()))
            .collect();
        let game = Game {
            lane,
            dd_version,
            champions,
            levels_source: levels,
            me_id,
            allies,
            enemies,
            jungler,
            roles,
            jungler_log,
            ranges,
        };
        let an = Analyzer {
            cfg: cfg.clone(),
            w,
            h,
            src_h,
            s: h as f64 / 1440.0,
            scale: src_h as f64 / h as f64,
            game,
            champ,
            tracker: None,
            minions: None,
            lh_job: None,
            stats_t: -1e9,
            me_seen: false,
            cam_prev: None,
            bar_seen: false,
            msmooth: MinionSmoother::new(),
            last_minions: Vec::new(),
            ui_clear: UI_CLEAR_AFTER,
            mm: None,
            waves: None,
            mm_t: -1e9,
            casts,
            metas,
            hook_tx: None,
            hook_t: -1e9,
            hook_prev: None,
            hook_q: VecDeque::new(),
            rates: Arc::new(Mutex::new(HashMap::new())),
            lasthits_stats: Value::Null,
            objs: Vec::new(),
            mm_objs: Vec::new(),
            mm_obj_t: -1e9,
        };
        Ok((an, header))
    }

    /// A new session: what was seen is forgotten (live.py's Analyzer.reset).
    /// A catch-up jump: what was drawn stays, but nothing may be carried across the gap (a track
    /// would slide its box from where the champion was seconds ago).
    fn jumped(&mut self) {
        self.objs.clear();
        self.mm_objs.clear();
        self.mm_obj_t = -1e9;
        self.champ.forget_tracks();
        self.tracker = None;
        self.cam_prev = None;
        self.msmooth.reset();
        self.last_minions.clear();
    }

    fn reset(&mut self, models: &Models) {
        self.objs.clear();
        self.mm_objs.clear();
        self.mm_obj_t = -1e9;
        self.champ.reset();
        self.tracker = None;
        self.lh_job = None;
        self.stats_t = -1e9;
        self.me_seen = false;
        self.cam_prev = None;
        self.bar_seen = false;
        self.msmooth.reset();
        self.last_minions.clear();
        self.ui_clear = UI_CLEAR_AFTER;
        self.mm_t = -1e9;
        self.hook_t = -1e9;
        self.hook_prev = None;
        self.hook_q.clear();
        for d in &mut self.casts {
            d.reset();
        }
        *self.rates.lock_or_recover() = HashMap::new();
        self.minions = models.minion_assets.as_ref().map(|a| {
            let layer = MinionLayer::new(
                a,
                self.s,
                self.scale,
                self.game.lane.game_start_s,
                &self.game.me_id,
                self.game
                    .ranges
                    .get(&self.game.lane.player)
                    .map(|r| *r as f64),
            );
            MinionWorker::new(
                a.clone(),
                layer,
                self.champ.g.cam.clone(),
                self.rates.clone(),
            )
        });
        self.waves = None;
        let bot = matches!(self.game.lane.position.as_str(), "BOTTOM" | "UTILITY");
        if self.cfg.waves && bot && self.cfg.waves_model.is_file() {
            match wave_model(&self.cfg.waves_model) {
                Ok(m) => {
                    let wl = WaveLive::new(m, self.game.lane.game_start_s);
                    self.waves = Some(WaveWorker::new(wl, self.rates.clone()));
                }
                Err(e) => log::warn!("live overlay: wave model: {e:#}"),
            }
        }
        self.mm = None;
        if self.cfg.jungle && !self.game.allies.is_empty() && !self.game.enemies.is_empty() {
            if let Some(j) = self.game.jungler.clone() {
                let models = MinimapModels {
                    icons: self.cfg.minimap_icons.clone(),
                    portraits: self.cfg.minimap_portraits.clone(),
                    calib: self.cfg.minimap_calib.clone(),
                };
                match MinimapDetector::load(
                    &self.game.allies,
                    &self.game.enemies,
                    &models,
                    MinimapSettings {
                        // OVERSEER_MM_TRACK=0 turns icon tracking off (for measuring)
                        track: std::env::var("OVERSEER_MM_TRACK").map_or(true, |v| v != "0"),
                        ..MinimapSettings::default()
                    },
                    self.cfg.device,
                    self.cfg.threads,
                ) {
                    Ok(det) => {
                        let mut watch = JungleWatch::new(
                            &j,
                            &self.game.me_id,
                            det.cal,
                            self.scale * self.s,
                            JungleSettings::default(),
                        );
                        // the movement model warns for bot lane players only (it learned bot lane ganks)
                        let bot = matches!(self.game.lane.position.as_str(), "BOTTOM" | "UTILITY");
                        if bot
                            && self.cfg.jungle_warn != "circle"
                            && self.cfg.jungle_model.is_file()
                        {
                            match track_model(&self.cfg.jungle_model) {
                                Ok(m) => {
                                    let track = Tracker::new(
                                        m,
                                        self.game.roles.clone(),
                                        self.game.lane.game_start_s,
                                    )
                                    .with_level(&self.cfg.jungle_warn);
                                    let track = match self.game.jungler_log.clone() {
                                        Some(log) => track.with_log(log),
                                        None => track,
                                    };
                                    watch = watch.with_track(track);
                                }
                                Err(e) => log::warn!("live overlay: jungle model: {e:#}"),
                            }
                        }
                        if let Some(w) = &self.waves {
                            watch = watch.with_wave(w.live.lock_or_recover().now());
                        }
                        self.mm = Some(MinimapWorker::new(det, watch, self.rates.clone()));
                    }
                    Err(e) => log::warn!("live overlay: minimap detector: {e:#}"),
                }
            }
        }
        if !self.casts.is_empty() && self.hook_tx.is_none() {
            self.hook_tx = Some(hook_pool());
        }
    }

    /// One analysed frame at recording second t -> the overlay frame {t, units}.
    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self,
        models: &mut Models,
        frames: &mut Vec<Value>,
        t: f64,
        f: Image,
        hud: Option<Image>,
        mm: Option<Image>,
        play: Option<Image>,
    ) -> Result<()> {
        // the scoreboard or shop covers the game: draw nothing, read nothing (its portraits and
        // bars are not champions or minions); back once it has been gone for a few frames
        if ui::panel_up(&f) {
            self.ui_clear = 0;
        } else if self.ui_clear < UI_CLEAR_AFTER {
            self.ui_clear += 1;
        }
        if self.ui_clear < UI_CLEAR_AFTER {
            frames.push(json!({"t": py_round(t, 3), "units": [], "ui": true}));
            return Ok(());
        }
        let f = Arc::new(f);
        let i = self.champ.begin(&f);
        self.objects(models, i, t, &f);
        let replace = replaces_champions(&self.cfg, models);
        let mut raw = if replace {
            // the object detector's champions, back in analysed pixels; the team from the bars
            self.objs
                .iter()
                .filter(|o| o.group == Group::Champion)
                .map(|o| yolo::Det {
                    xyxy: o.bbox.map(|v| (v as f64 / self.scale) as f32),
                    conf: o.score as f32,
                    cls: 2,
                    team: None,
                })
                .collect()
        } else {
            let mut raw = models.champions.detect(&f)?;
            for d in &mut raw {
                d.cls = models.champ_classes.get(d.cls).copied().unwrap_or(2);
            }
            raw
        };
        if self.champ.self_from_bar {
            // one champion per health bar: a second box on a bar is a duplicate
            let xy: Vec<[f32; 4]> = raw.iter().map(|d| d.xyxy).collect();
            let found = crate::bars::find(&f, &xy);
            self.champ.palette.see(&found);
            let of_box = crate::bars::assign(&xy, &found, f.h);
            // each box's team from its bar, for the tracker's team gate
            for (d, j) in raw.iter_mut().zip(&of_box) {
                d.team = j.map(|j| match self.champ.palette.team(found[j].fill) {
                    Team::Me => 0,
                    Team::Ally => 1,
                    Team::Enemy => 2,
                });
            }
            let keep = crate::bars::keep(&xy, &of_box);
            let mut k = keep.into_iter();
            raw.retain(|_| k.next().unwrap_or(true));
            self.champ.bars = found;
        }
        let gated = self.champ.self_from_bar && self.cfg.track_time;
        let track_motion = self.cfg.track_motion;
        let tracker = self.tracker.get_or_insert_with(|| {
            ByteTracker::new(TrackSettings {
                // tracks follow motion and keep their team through stacks (bars give the team)
                team_gate: gated,
                motion_w: if gated { track_motion } else { 0.0 },
                team_reid: gated,
                ..TrackSettings::default()
            })
        });
        // the camera moved since the last frame: so did every track
        let cam = self.champ.pan.cam_px;
        if gated {
            if let Some(prev) = self.cam_prev {
                tracker.shift(cam[0] - prev[0], cam[1] - prev[1]);
            }
        }
        self.cam_prev = Some(cam);
        let boxes: Vec<lc::Tracked> = tracker
            .update(&raw)
            .into_iter()
            .map(|b| lc::Tracked {
                xyxy: b.xyxy,
                cls: b.cls,
                id: b.id,
            })
            .collect();
        self.champ.id_logits.clear();
        if let Some(idm) = models.identity.as_mut().filter(|_| i % ID_EVERY == 0) {
            let xy: Vec<[f32; 4]> = boxes.iter().map(|b| b.xyxy).collect();
            match idm.logits(&f, &xy) {
                Ok(l) => {
                    self.champ.id_vocab.clone_from(&idm.vocab);
                    self.champ.id_logits = l;
                }
                Err(e) => log::warn!("live overlay: champion identity: {e:#}"),
            }
        } else if let Some(nm) = models.namer.as_mut().filter(|_| i % ID_EVERY == 0) {
            let xy: Vec<[f32; 4]> = boxes.iter().map(|b| b.xyxy).collect();
            match nm.logits(&f, &xy) {
                Ok(l) => {
                    self.champ.id_vocab.clone_from(&nm.vocab);
                    self.champ.id_logits = l;
                }
                Err(e) => log::warn!("live overlay: champion names: {e:#}"),
            }
        } else if replace && i % ID_EVERY == 0 {
            let xy: Vec<[f32; 4]> = boxes.iter().map(|b| b.xyxy).collect();
            let (vocab, l) = objects::champion_logits(&self.objs, &xy, self.scale);
            if !vocab.is_empty() {
                self.champ.id_vocab = vocab;
                self.champ.id_logits = l;
            }
        }
        let dets = self.champ.detections(i, &f, &boxes);
        self.hooks(t, &f, &dets);
        self.apply_casts()?;
        if let Some(w) = &self.mm {
            self.champ.minimap = w.latest.lock_or_recover().clone();
        }
        let units = self.champ.finish(t, &f, &dets);
        let mut out = json!({"t": py_round(t, 3), "units": units});
        if models.objects.is_some() || models.objects_minimap.is_some() {
            let all: Vec<&Obj> = self.objs.iter().chain(&self.mm_objs).collect();
            out["objects"] = json!(all);
        }
        // "?" boxes only once a health bar has shown the game is on (the loading screen's
        // champion cards come before)
        self.bar_seen |= !self.champ.bars.is_empty();
        if let Some(u) = out["units"].as_array_mut().filter(|_| self.bar_seen) {
            u.extend(self.champ.unknown_units());
        }
        self.waves(t, mm.as_ref(), play);
        self.jungle(t, mm);
        if self.minions.is_some() && i % LH_EVERY == 0 {
            self.drain(frames);
            if let Some(mw) = &self.minions {
                self.me_seen |= dets.iter().any(|d| d.team == Team::Me);
                let stats_now = hud.is_some() && self.me_seen && t - self.stats_t >= STATS_EVERY_S;
                if stats_now {
                    self.stats_t = t;
                    out["player"] = Value::Null;
                }
                let me = dets.iter().find(|d| d.team == Team::Me);
                let pb = me.map(|m| {
                    let b = m.bbox;
                    [
                        b[0] as f64,
                        b[1] as f64,
                        b[2] as f64,
                        b[1] as f64 + 30.0 * self.s,
                    ]
                });
                let feet = me.map(|m| (m.feet.0 as f64, m.feet.1 as f64));
                let cam = self.champ.pan.cam_px;
                let job = MinionJob {
                    t,
                    img: f.clone(),
                    cam: (cam[0], cam[1]),
                    feet,
                    pb,
                    hud: if stats_now { hud } else { None },
                };
                if mw.tx.send(job).is_ok() {
                    self.lh_job = Some(frames.len());
                }
            }
        }
        // between minion steps: the last step's minions, unless a step is pending (drain fills
        // this frame in with its result)
        if self.lh_job.is_none() && !self.last_minions.is_empty() {
            if let Some(arr) = out["units"].as_array_mut() {
                arr.extend(self.last_minions.iter().cloned());
            }
        }
        frames.push(out);
        Ok(())
    }

    /// Waits for the minion layer's last job and adds its units, steadied, to its frame and to
    /// the frames after it (the layer runs on every 2nd frame; a frame without minions would
    /// make them blink).
    fn drain(&mut self, frames: &mut [Value]) {
        let Some(k) = self.lh_job.take() else { return };
        let Some(mw) = &self.minions else { return };
        if k >= frames.len() {
            return;
        }
        match mw.rx.recv() {
            Ok((units, player)) => {
                let t = frames[k]["t"].as_f64().unwrap_or(0.0);
                let units = self.msmooth.step(t, units);
                self.last_minions = units.clone();
                for f in frames[k + 1..].iter_mut().filter(|f| f.get("ui").is_none()) {
                    if let Some(arr) = f["units"].as_array_mut() {
                        arr.extend(units.iter().cloned());
                    }
                }
                let out = &mut frames[k];
                if let Some(arr) = out["units"].as_array_mut() {
                    arr.extend(units);
                }
                if let Some(o) = out.as_object_mut() {
                    if o.contains_key("player") {
                        match player {
                            Some(Some(p)) => {
                                o.insert("player".into(), p);
                            }
                            _ => {
                                o.remove("player");
                            }
                        }
                    }
                }
            }
            Err(_) => {
                if let Some(o) = frames[k].as_object_mut() {
                    o.remove("player");
                }
            }
        }
    }

    /// The many-class detectors on this frame: the object detector every `objects_every` frames,
    /// the minimap icon model at the minimap's rate; their last results stay up between runs.
    fn objects(&mut self, models: &mut Models, i: i64, t: f64, f: &Image) {
        if let Some(d) = models.objects.as_mut() {
            if i % self.cfg.objects_every.max(1) == 0 {
                match d.detect(f, self.scale) {
                    Ok(o) => self.objs = o,
                    Err(e) => {
                        log::warn!("live overlay: object detector: {e:#}");
                        self.objs.clear();
                    }
                }
                self.rates
                    .lock_or_recover()
                    .entry("objects")
                    .or_default()
                    .ran(t);
            }
        }
        if let Some(d) = models.objects_minimap.as_mut() {
            if t - self.mm_obj_t >= 1.0 / MM_HZ {
                self.mm_obj_t = t;
                match d.detect(f, self.scale) {
                    Ok(o) => self.mm_objs = o,
                    Err(e) => {
                        log::warn!("live overlay: minimap icons: {e:#}");
                        self.mm_objs.clear();
                    }
                }
            }
        }
    }

    /// A wave sample: the minimap and the screen, on the frames the decoder cut the screen for.
    fn waves(&mut self, t: f64, mm: Option<&Image>, play: Option<Image>) {
        use std::sync::atomic::Ordering;
        let (Some(w), Some(mm), Some(play)) = (&self.waves, mm, play) else {
            return;
        };
        if play.is_empty() || mm.is_empty() {
            return;
        }
        if w.busy.load(Ordering::SeqCst) {
            self.rates
                .lock_or_recover()
                .entry("waves")
                .or_default()
                .skipped += 1;
            return;
        }
        w.busy.store(true, Ordering::SeqCst);
        if w.tx.send((t, mm.clone(), play)).is_err() {
            w.busy.store(false, Ordering::SeqCst);
        }
    }

    fn jungle(&mut self, t: f64, mm: Option<Image>) {
        use std::sync::atomic::Ordering;
        let (Some(w), Some(mm)) = (&self.mm, mm) else {
            return;
        };
        if t - self.mm_t < 1.0 / MM_HZ {
            return;
        }
        if w.busy.load(Ordering::SeqCst) {
            self.rates
                .lock_or_recover()
                .entry("jungle")
                .or_default()
                .skipped += 1;
            return;
        }
        self.mm_t = t;
        w.busy.store(true, Ordering::SeqCst);
        if w.tx.send((t, mm)).is_err() {
            w.busy.store(false, Ordering::SeqCst);
        }
    }

    fn hooks(&mut self, t: f64, f: &Arc<Image>, dets: &[lc::Champ]) {
        let Some(tx) = self.hook_tx.clone() else {
            return;
        };
        if self.casts.is_empty() {
            return;
        }
        let _ = self.hook_drain(false);
        if t - self.hook_t < 1.0 / hooks::RATE_HZ - 1e-3 {
            return;
        }
        self.hook_t = t;
        let prev = self.hook_prev.replace(f.clone());
        let mut busy = self
            .hook_q
            .iter()
            .flat_map(|(_, j)| j.iter())
            .filter(|j| matches!(j, Feat::Pending(_)))
            .count();
        let feet: HashMap<&str, (f32, f32)> = dets
            .iter()
            .filter(|d| d.team == Team::Enemy)
            .map(|d| (d.name.as_str(), d.feet))
            .collect();
        let mut jobs = Vec::with_capacity(self.casts.len());
        for (k, det) in self.casts.iter().enumerate() {
            let ft = feet.get(det.champion.as_str());
            match (ft, &prev) {
                (Some(ft), Some(prev)) if busy < HOOK_WORKERS => {
                    let (reply, rx) = channel();
                    let job = FeatJob {
                        meta: self.metas[k].clone(),
                        f: f.clone(),
                        prev: prev.clone(),
                        feet: (ft.0 as f64, ft.1 as f64),
                        s: self.s,
                        reply,
                    };
                    if tx.send(job).is_ok() {
                        jobs.push(Feat::Pending(rx));
                        busy += 1;
                    } else {
                        jobs.push(Feat::None);
                    }
                }
                (ft, _) => {
                    if ft.is_some() {
                        self.rates
                            .lock_or_recover()
                            .entry("hooks")
                            .or_default()
                            .skipped += 1;
                    }
                    jobs.push(Feat::None);
                }
            }
        }
        self.hook_q.push_back((t, jobs));
    }

    /// Scores finished samples in order; found casts are applied on the next frame.
    fn hook_drain(&mut self, wait: bool) -> Result<()> {
        while let Some((_, jobs)) = self.hook_q.front_mut() {
            let mut all = true;
            for j in jobs.iter_mut() {
                all &= j.poll(wait);
            }
            if !all {
                return Ok(());
            }
            let (t, jobs) = self.hook_q.pop_front().expect("front exists");
            let mut ran = false;
            for (k, j) in jobs.into_iter().enumerate() {
                let ff = match j {
                    Feat::Done(v) => {
                        ran = true;
                        Some(v)
                    }
                    _ => None,
                };
                let det = &mut self.casts[k];
                if let Some(c) = det.push(t, ff)? {
                    let (champ, key) = (det.champion.clone(), det.key.clone());
                    self.champ
                        .add_cast(&champ, &key, c.t, "castdet", Some(c.peak));
                }
            }
            if ran {
                self.rates
                    .lock_or_recover()
                    .entry("hooks")
                    .or_default()
                    .ran(t);
            }
        }
        Ok(())
    }

    fn apply_casts(&mut self) -> Result<()> {
        // casts are applied as found in hook_drain (live.py queued them for this point)
        Ok(())
    }

    fn chunk(&mut self, session: u64, frames: Vec<Value>) -> Value {
        let jungle = self
            .mm
            .as_ref()
            .map(|w| {
                let mut w = w.watch.lock_or_recover();
                let mut v: Vec<Value> = w
                    .flush()
                    .iter()
                    .filter_map(|s| serde_json::to_value(s).ok())
                    .collect();
                v.extend(w.flush_heat());
                Value::Array(v)
            })
            .unwrap_or_else(|| json!([]));
        let waves = self
            .waves
            .as_ref()
            .map(|w| json!(w.live.lock_or_recover().flush()))
            .unwrap_or_else(|| json!([]));
        json!({"type": "chunk", "session": session, "frames": frames,
               "rows": self.champ.segments.flush(), "flags": self.champ.spans.flush(),
               "jungle": jungle, "waves": waves, "casts": self.champ.casts_flush()})
    }

    fn dirty(&self) -> bool {
        self.champ.dirty()
            || self
                .mm
                .as_ref()
                .is_some_and(|w| w.watch.lock_or_recover().dirty())
            || self
                .waves
                .as_ref()
                .is_some_and(|w| w.live.lock_or_recover().dirty())
    }

    fn rate_status(&self) -> Value {
        let r = self.rates.lock_or_recover();
        let mut m = Map::new();
        for k in ["minions", "jungle", "waves", "hooks"] {
            m.insert(k.into(), json!(r.get(k).map(|x| x.hz()).unwrap_or(0.0)));
        }
        // the object detector only when it runs (it is off by default)
        if let Some(x) = r.get("objects") {
            m.insert("objects".into(), json!(x.hz()));
        }
        Value::Object(m)
    }

    fn skipped(&self) -> Value {
        let r = self.rates.lock_or_recover();
        let mut m = Map::new();
        for k in ["minions", "jungle", "waves", "hooks"] {
            m.insert(k.into(), json!(r.get(k).map(|x| x.skipped).unwrap_or(0)));
        }
        Value::Object(m)
    }

    /// End of a session: close open runs (a cast still above threshold, the jungle span).
    fn finish(&mut self) -> Result<()> {
        self.hook_drain(true)?;
        if let Some(w) = &self.mm {
            use std::sync::atomic::Ordering;
            while w.busy.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        for k in 0..self.casts.len() {
            if let Some(c) = self.casts[k].events.flush() {
                let (champ, key) = (self.casts[k].champion.clone(), self.casts[k].key.clone());
                self.champ
                    .add_cast(&champ, &key, c.t, "castdet", Some(c.peak));
            }
        }
        if let Some(mw) = &self.minions {
            self.lasthits_stats = serde_json::to_value(&mw.layer.lock_or_recover().lasthits.stats)
                .unwrap_or(Value::Null);
        }
        Ok(())
    }
}

// --- the session loop ----------------------------------------------------------------------------

/// Options for a run (live.py's command line).
#[derive(Clone, Debug, Default)]
pub struct RunOpts {
    pub start: f64,
    /// stop at this recording second (tests)
    pub until: Option<f64>,
    /// ignore the player: run flat out (tests)
    pub no_control: bool,
}

/// Analyses `recording` from `opts.start`, sending each message to `emit`, until stopped, the
/// command channel closes, or (no_control) the end. Errors are sent as `error` messages too.
pub fn run(
    cfg: &Config,
    models: &mut Models,
    recording: &Path,
    opts: RunOpts,
    cmds: &Receiver<Cmd>,
    emit: &mut dyn FnMut(Value),
) -> Result<()> {
    let r = run_inner(cfg, models, recording, opts, cmds, emit);
    if let Err(e) = &r {
        emit(json!({"type": "error", "message": format!("{e:#}")}));
    }
    r
}

fn run_inner(
    cfg: &Config,
    models: &mut Models,
    recording: &Path,
    opts: RunOpts,
    cmds: &Receiver<Cmd>,
    emit: &mut dyn FnMut(Value),
) -> Result<()> {
    let path = recording.to_string_lossy().into_owned();
    let src = decode::probe(&path)?;
    let (mut an, mut hello) = Analyzer::new(cfg, models, recording, src)?;
    hello["start"] = json!(opts.start);
    emit(hello);
    log::info!(
        "live overlay: lane {:?}, levels from {}, analysing {}x{}@{} on {}",
        an.game.lane,
        an.game.levels_source.source(),
        an.w,
        an.h,
        cfg.fps,
        models.device.name()
    );
    let k = an.src_h as f64 / 1440.0;
    let rect = |r: (usize, usize, usize, usize)| Crop {
        x: (r.0 as f64 * k).round() as usize,
        y: (r.1 as f64 * k).round() as usize,
        w: (r.2 as f64 * k).round() as usize,
        h: (r.3 as f64 * k).round() as usize,
        out: (r.2, r.3),
        per_s: 0,
    };
    let mut crops = vec![rect(HUD_BAND), rect(MINIMAP)];
    if cfg.waves {
        // the screen at 1440p for the minion bars, twice a second
        crops.push(Crop {
            per_s: waves::SAMPLE_HZ as u32,
            ..rect(waves::PLAY)
        });
    }
    let mut playhead = opts.start;
    let mut start = opts.start;
    let mut session = 0u64;
    let mut stop = false;
    // takes pending commands; returns a seek if one came
    let poll = |playhead: &mut f64, stop: &mut bool| -> Option<f64> {
        let mut seek = None;
        if opts.no_control {
            return None;
        }
        loop {
            match cmds.try_recv() {
                Ok(Cmd::Playhead(t)) => *playhead = t,
                Ok(Cmd::Seek(t)) => {
                    *playhead = t;
                    seek = Some(t);
                }
                Ok(Cmd::Stop) | Err(TryRecvError::Disconnected) => {
                    *stop = true;
                    return seek;
                }
                Err(TryRecvError::Empty) => return seek,
            }
        }
    };
    // a catch-up jump (fallen behind the playhead) keeps the session: what was analysed stays drawn
    let mut keep = false;
    // analyse every frame, or every 2nd when the playhead is catching up (hysteresis on the lead)
    let mut stride = 1u64;
    while !stop {
        if !keep {
            session += 1;
            an.reset(models);
            emit(json!({"type": "reset", "session": session, "start": py_round(start, 3)}));
        }
        keep = false;
        let mut decoded = 0u64;
        let dec = Decoder::open(Request {
            path: path.clone(),
            start,
            fps: cfg.fps,
            w: an.w,
            h: an.h,
            crops: crops.clone(),
            threads: cfg.threads,
        });
        let mut frames: Vec<Value> = Vec::new();
        let (mut last_flush, mut t_last) = (start, start);
        let (t0, mut n, mut rate, mut last_status) = (
            Instant::now(),
            0u64,
            0.0f64,
            Instant::now() - Duration::from_secs(2),
        );
        let mut state = "analysing";
        let mut restart = None;
        let mut catch_up = None;
        let status = |state: &str, t: f64, rate: f64, playhead: f64| json!({"type": "status", "state": state, "t": py_round(t, 2), "fps": py_round(rate, 1), "lead": py_round(t - playhead, 1)});
        loop {
            if let Some(sk) = poll(&mut playhead, &mut stop) {
                restart = Some(sk);
                break;
            }
            if stop {
                break;
            }
            let Some(item) = dec.get() else {
                state = "ended";
                break;
            };
            let fr = item?;
            let t = fr.t;
            let mut crops = fr.crops.into_iter();
            let (hud, mm, play) = (crops.next(), crops.next(), crops.next());
            if opts.until.is_some_and(|u| t > u) {
                state = "ended";
                break;
            }
            if !opts.no_control {
                // too far ahead: wait for the video; fallen behind: jump to the playhead
                let mut sk = None;
                while t > playhead + cfg.ahead && !stop {
                    if state != "waiting" {
                        state = "waiting";
                        emit(status(state, t, rate, playhead));
                    }
                    std::thread::sleep(Duration::from_millis(50));
                    if let Some(s) = poll(&mut playhead, &mut stop) {
                        sk = Some(s);
                        break;
                    }
                }
                if sk.is_some() || stop {
                    restart = sk;
                    break;
                }
                if playhead - t > 3.0 {
                    // jump ahead of the playhead, keeping the state and what was drawn
                    state = "behind";
                    emit(status(state, t, rate, playhead));
                    catch_up = Some(playhead + 2.0);
                    break;
                }
                state = "analysing";
                let lead = t - playhead;
                if stride == 1 && lead < 1.0 && n > 30 {
                    stride = 2;
                } else if stride == 2 && lead > 6.0 {
                    stride = 1;
                }
                decoded += 1;
                if stride > 1 && !decoded.is_multiple_of(stride) {
                    continue;
                }
            }
            if let Err(e) = an.frame(
                models,
                &mut frames,
                t,
                fr.img,
                if cfg.lasthits { hud } else { None },
                if cfg.jungle || cfg.waves { mm } else { None },
                play,
            ) {
                // one bad frame shouldn't end the session
                log::warn!("live overlay: frame {t:.2}: {e:#}");
            }
            n += 1;
            t_last = t;
            let el = t0.elapsed().as_secs_f64();
            if el > 0.5 {
                rate = n as f64 / el;
            }
            if t - last_flush >= cfg.chunk {
                an.drain(&mut frames);
                emit(an.chunk(session, std::mem::take(&mut frames)));
                last_flush = t;
            }
            if last_status.elapsed() > Duration::from_secs(1) {
                last_status = Instant::now();
                let mut st = status(state, t, rate, playhead);
                st["rates"] = an.rate_status();
                emit(st);
            }
        }
        drop(dec);
        if let Some(c) = catch_up {
            if !frames.is_empty() {
                an.drain(&mut frames);
                emit(an.chunk(session, std::mem::take(&mut frames)));
            }
            start = c;
            keep = true;
            an.jumped();
            continue;
        }
        an.drain(&mut frames);
        an.finish()?;
        if !frames.is_empty() || an.dirty() {
            emit(an.chunk(session, std::mem::take(&mut frames)));
        }
        let (warn, total) = an
            .mm
            .as_ref()
            .map(|w| {
                let w = w.watch.lock_or_recover();
                (w.warn_s, w.total_s)
            })
            .unwrap_or((0.0, 0.0));
        let mut st = status(state, t_last, rate, playhead);
        st["casts"] = serde_json::to_value(&an.champ.casts)?;
        st["lasthits"] = an.lasthits_stats.clone();
        st["rates"] = an.rate_status();
        st["skipped"] = an.skipped();
        st["jungle_warn_share"] = if total > 0.0 {
            json!(py_round(warn / total, 3))
        } else {
            Value::Null
        };
        emit(st);
        if let Some(r) = restart {
            start = r.max(0.0);
            continue;
        }
        if state == "ended" {
            if opts.no_control {
                break;
            }
            // the end of the video: wait for a seek
            loop {
                match cmds.recv_timeout(Duration::from_millis(200)) {
                    Ok(Cmd::Seek(s)) => {
                        start = s;
                        playhead = s;
                        break;
                    }
                    Ok(Cmd::Playhead(p)) => playhead = p,
                    Ok(Cmd::Stop) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        stop = true;
                        break;
                    }
                    Err(_) => {}
                }
            }
        }
    }
    let _ = &an.game.champions;
    let _ = &an.game.dd_version;
    Ok(())
}

#[cfg(test)]
mod parity {
    use super::*;
    use std::io::Write;

    /// Runs the in-process pipeline over a stretch of a recording, flat out, and writes its
    /// messages as JSON lines (compare with live.py's: tools/live/compare_rust.py).
    /// `OVERSEER_PARITY="<recording>|<start>|<until>|<out.jsonl>" cargo test --release --lib live::engine::parity -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn run_a_stretch() {
        let spec = std::env::var("OVERSEER_PARITY").expect("OVERSEER_PARITY");
        let p: Vec<&str> = spec.split('|').collect();
        let (rec, start, until, out) = (p[0], p[1].parse().unwrap(), p[2].parse().unwrap(), p[3]);
        let mut cfg = Config::load(&default_tools()).unwrap();
        if let Some(m) = std::env::var_os("OVERSEER_CHAMP_MODEL") {
            cfg.champions_model = m.into();
        }
        let num = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok());
        if let Some(c) = num("OVERSEER_CHAMP_CONF") {
            cfg.conf = c;
        }
        if let Some(c) = num("OVERSEER_CHAMP_IOU") {
            cfg.champ_iou = c;
        }
        if std::env::var("OVERSEER_TRACK_TIME").is_ok_and(|v| v == "0") {
            cfg.track_time = false;
        }
        if let Some(c) = num("OVERSEER_TRACK_MOTION") {
            cfg.track_motion = c as f64;
        }
        // OVERSEER_OBJECTS_MODEL=<onnx> runs the many-class detector too; OVERSEER_OBJECTS_REPLACE=1
        // in place of the champion detector
        if let Some(m) = std::env::var_os("OVERSEER_OBJECTS_MODEL") {
            cfg.objects_model = m.into();
        }
        cfg.objects_replace_champions |=
            std::env::var("OVERSEER_OBJECTS_REPLACE").is_ok_and(|v| v == "1");
        let t0 = Instant::now();
        let mut models = Models::load(&cfg).unwrap();
        println!(
            "models on {:?} in {:.1} s",
            models.device,
            t0.elapsed().as_secs_f64()
        );
        let (_tx, rx) = channel();
        let mut f = std::fs::File::create(out).unwrap();
        let t1 = Instant::now();
        run(
            &cfg,
            &mut models,
            Path::new(rec),
            RunOpts {
                start,
                until: Some(until),
                no_control: true,
            },
            &rx,
            &mut |v| {
                if v["type"] == "status" {
                    println!("{}", v);
                }
                writeln!(f, "{v}").unwrap();
            },
        )
        .unwrap();
        println!(
            "ran {:.1} s of video in {:.1} s",
            until - start,
            t1.elapsed().as_secs_f64()
        );
    }

    #[test]
    fn an_installed_app_looks_beside_itself_and_in_its_data_folder_first() {
        let dir = std::env::temp_dir().join(format!("overseer-place-{}", std::process::id()));
        let roots = [dir.join("program"), dir.join("data")];
        let look = |chosen: Option<PathBuf>| {
            place(chosen, &roots, ("tools", "vision/models"), "source".into())
        };
        assert_eq!(look(None), PathBuf::from("source"));
        // an empty folder of that name is not it
        std::fs::create_dir_all(roots[0].join("tools")).unwrap();
        std::fs::create_dir_all(roots[1].join("tools/vision/models")).unwrap();
        assert_eq!(look(None), roots[1].join("tools"));
        std::fs::create_dir_all(roots[0].join("tools/vision/models")).unwrap();
        assert_eq!(look(None), roots[0].join("tools"));
        assert_eq!(look(Some("chosen".into())), PathBuf::from("chosen"));

        // the overlay is offered only with a model to run
        assert!(!Config::in_tools(&look(None)).ready());
        let model = roots[0].join("tools/vision/models/champ_det_v2.onnx");
        std::fs::write(model, b"").unwrap();
        assert!(Config::in_tools(&look(None)).ready());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_object_detector_is_off_until_the_config_names_one() {
        let dir = std::env::temp_dir().join(format!("overseer-objcfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("live.config.json");
        let off = Config::load_from(&dir, &file).unwrap();
        assert!(off.objects_model.as_os_str().is_empty());
        assert!(off.objects_minimap_model.as_os_str().is_empty());
        assert!(!off.objects_replace_champions);
        std::fs::write(
            &file,
            r#"{"objects_model": "vision/models/dll_objects.onnx", "objects_replace_champions": true, "objects_every": 2}"#,
        )
        .unwrap();
        let on = Config::load_from(&dir, &file).unwrap();
        assert_eq!(on.objects_model, dir.join("vision/models/dll_objects.onnx"));
        assert!(on.objects_replace_champions);
        assert_eq!(on.objects_every, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detector_classes_map_to_the_engine_order() {
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            champion_classes(&names(&["ally", "enemy"])).unwrap(),
            [1, 2]
        );
        assert_eq!(
            champion_classes(&names(&["self", "ally", "enemy"])).unwrap(),
            [0, 1, 2]
        );
        assert!(champion_classes(&names(&["minion"])).is_err());
    }

    /// A playhead running 4x real time: the session falls behind, jumps ahead without a reset
    /// (what was drawn stays) and keeps going. 10 s of the Ashe recording.
    #[test]
    #[ignore]
    fn falling_behind_jumps_ahead_without_a_reset() {
        let rec = r"A:\Videos\league_recordings\2026-12-18_17-03 Ashe.mp4";
        let cfg = Config::load(&default_tools()).unwrap();
        let mut models = Models::load(&cfg).unwrap();
        let (tx, rx) = channel();
        let clock = std::thread::spawn(move || {
            let t0 = Instant::now();
            loop {
                let p = 370.0 + t0.elapsed().as_secs_f64() * 4.0;
                if p > 380.0 {
                    let _ = tx.send(Cmd::Stop);
                    return;
                }
                let _ = tx.send(Cmd::Playhead(p));
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        let (mut resets, mut behind, mut ts) = (0, 0, Vec::new());
        let opts = RunOpts {
            start: 370.0,
            ..Default::default()
        };
        run(
            &cfg,
            &mut models,
            Path::new(rec),
            opts,
            &rx,
            &mut |v| match v["type"].as_str() {
                Some("reset") => resets += 1,
                Some("status") if v["state"] == "behind" => behind += 1,
                Some("chunk") => ts.extend(
                    v["frames"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|f| f["t"].as_f64().unwrap()),
                ),
                _ => {}
            },
        )
        .unwrap();
        clock.join().unwrap();
        println!(
            "resets {resets}, behind {behind}, frames {} from {:?} to {:?}",
            ts.len(),
            ts.first(),
            ts.last()
        );
        assert_eq!(resets, 1);
        assert!(behind >= 1);
        assert!(ts.windows(2).all(|w| w[1] > w[0]), "frames go forward");
        assert!(*ts.last().unwrap() > 376.0);
    }
}
