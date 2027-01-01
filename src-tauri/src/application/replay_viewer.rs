//! Files for the 3D replay viewer (`viewer/`): the decoded games in one folder, and a pack of
//! models in another one, both on this computer. The page reads them at `viewer://`.
//!
//! A pack made from League's files holds Riot's work. It is read here and nowhere else: overseer
//! neither ships nor sends one, and no path or file name of it goes to the log. Without a pack
//! the viewer draws its own models.
//!
//! A game that can't be watched yet is made ready here (`viewer_prepare`): its replay is
//! downloaded and decoded, or the answer says what stands in the way. The program that decodes
//! is not part of overseer (`decode.rs`).
//!
//! Folders and program are chosen on the Review page, or else found in `overseer-replays/viewer`
//! at the root of a drive or in the user's folder: the games in it, the models in `cache`, the
//! program in `tool`.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use ovr_format::{Mark, Reader, Section, Team};
use serde::{Deserialize, Serialize};
use tauri::http::{header, Response, StatusCode};
use tauri::{AppHandle, Manager, State, UriSchemeContext, UriSchemeResponder, Wry};
use tauri_plugin_store::Store;

use crate::adapters::outbound::processes::game_running;
use crate::application::features::cursor;
use crate::application::features::recorder::config::RecorderConfig;
use crate::application::features::recorder::room::{spare, Spare};
use crate::application::features::recorder::status::RecorderStatus;
use crate::application::features::replays::decode::{opens, Decode, DecodeHost, Decoder};
use crate::application::features::replays::decoder_update::{
    DecoderUpdate, DecoderUpdater, Files, Tried, UpdateHost,
};
use crate::application::features::replays::fetched::{server_state, Fetched, REACHABLE};
use crate::application::features::replays::file_server::{self, Access, Passwords, Vault};
use crate::application::features::replays::service::{
    complete_replay_version, Fetch, ReplayService,
};
use crate::domain::match_stats_store::MatchStatsStore;

pub const SCHEME: &str = "viewer";
const GAMES: &str = "replayViewer.games";
const MODELS: &str = "replayViewer.models";
const TOOL: &str = "replayViewer.decoder";
/// Whether new replays are decoded by themselves.
const AUTO: &str = "replayViewer.decodeNew";
/// How the last update of the decoder ended.
const TRIED: &str = "replayViewer.decoderUpdate";
/// The address of the user's server for the viewer's files.
const FILE_SERVER: &str = "replayViewer.fileServer";
/// The user's word for which game a recording shows: path to game id.
pub const VIDEOS: &str = "replayViewer.videos";
/// Every pack has this list of what is in it.
const PACK_LIST: &str = "index.ova";
/// The ground of the map (river, brush, walls), beside the decoded games. Without it the viewer
/// draws a simpler one.
const MAP: &str = "map11.ovmap";

/// Beside the decoded games: which of them the user played, and at what rank the others were.
/// Without it nobody asks whose they are.
const WHOSE: &str = "whose.json";

/// Where the viewer's files are found without being told.
const HOME: &str = "overseer-replays/viewer";

#[derive(Clone)]
pub struct ViewerFiles {
    settings: Arc<Store<Wry>>,
    /// Where decoded games go when there is no other folder.
    usual: PathBuf,
    found: Arc<OnceLock<Option<PathBuf>>>,
    /// What was read of each game's head, for as long as the file stays the same.
    heads: Arc<Heads>,
    notes: Arc<Notes>,
}

/// How big a file is and when it was written.
type Stamp = (u64, Option<SystemTime>);
/// By game; None: that file says nothing.
type Heads = Mutex<HashMap<u64, (Stamp, Option<Head>)>>;
/// The same for the coach's notes.
type Notes = Mutex<HashMap<u64, (Stamp, Option<Counts>)>>;
/// How many good and bad notes of each name a game has. The viewer reads this form
/// (`viewer/crates/player/contract/before.json`).
type Counts = Vec<(String, usize, usize)>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewerState {
    folder: String,
    folder_chosen: bool,
    /// None: overseer's own models.
    models: Option<String>,
    models_chosen: bool,
    /// The program that decodes, when there is one.
    decoder: Option<String>,
    decoder_chosen: bool,
    decode_new: bool,
    /// The chosen folder holds a pack.
    models_ready: bool,
    /// The user chose overseer's own although League's are here.
    own_instead: bool,
    /// Another one as soon as anything in the pack but a model has changed: the viewer keeps what
    /// it has read for the next replay only while this stays the same.
    models_version: Option<String>,
    /// The map's ground lies beside the games.
    map_ready: bool,
    games: Vec<DecodedGame>,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecodedGame {
    game_id: u64,
    bytes: u64,
    /// None: nothing here says whose games these are.
    whose: Option<Whose>,
    /// "Gold", of another player's game.
    rank: Option<String>,
    #[serde(skip)]
    written: Option<SystemTime>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Whose {
    Own,
    Other,
    Unknown,
}
#[derive(Deserialize, Debug)]
struct Listed {
    whose: Whose,
    rank: Option<String>,
}

/// What a decoded game says about itself, for a list of games.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Head {
    game_id: u64,
    /// "16.24"
    patch: String,
    seconds: u32,
    /// Blue's five from top to support, then red's.
    champions: Vec<String>,
    blue_won: Option<bool>,
}

impl ViewerFiles {
    pub fn new(settings: Arc<Store<Wry>>, usual: PathBuf) -> Self {
        ViewerFiles {
            settings,
            usual,
            found: Arc::default(),
            heads: Arc::default(),
            notes: Arc::default(),
        }
    }

    /// The viewer's place on this computer. Looked for once: drives take their time.
    fn home(&self) -> Option<&PathBuf> {
        let look = || {
            let disks = sysinfo::Disks::new_with_refreshed_list();
            let drives = disks.list().iter().filter(|d| !d.is_removable());
            (drives.map(|d| d.mount_point().to_path_buf()))
                .chain(dirs::home_dir())
                .map(|root| root.join(HOME))
                .find(|home| home.is_dir())
        };
        self.found.get_or_init(look).as_ref()
    }

    fn chosen(&self, key: &str) -> Option<PathBuf> {
        let v = self.settings.get(key)?;
        let v = v.as_str()?.trim();
        (!v.is_empty()).then(|| PathBuf::from(v))
    }

    fn games(&self) -> PathBuf {
        self.chosen(GAMES)
            .or_else(|| self.home().cloned())
            .unwrap_or_else(|| self.usual.clone())
    }

    /// The user chose overseer's own models.
    fn own_chosen(&self) -> bool {
        (self.settings.get(MODELS)).is_some_and(|v| v.as_str() == Some(""))
    }

    /// None: overseer's own, because the user chose them or nothing else is here.
    fn models(&self) -> Option<PathBuf> {
        if self.own_chosen() {
            return None;
        }
        (self.chosen(MODELS)).or_else(|| models_in(self.home()?))
    }

    fn own_instead(&self) -> bool {
        own_instead(self.own_chosen(), || self.home().cloned())
    }

    pub(crate) fn tool(&self) -> Option<PathBuf> {
        let name = format!("tool/ovr{}", std::env::consts::EXE_SUFFIX);
        self.chosen(TOOL)
            .or_else(|| Some(self.home()?.join(name)))
            .filter(|t| t.is_file())
    }

    fn heads(&self, games: &[u64]) -> Vec<Head> {
        read_heads(&self.games(), games, &self.heads)
    }

    /// What the recordings need.
    pub fn spare(&self) -> Spare {
        let get = |key: &str| self.settings.get(format!("feature.Recorder.{key}"));
        spare(&RecorderConfig::of(get))
    }

    fn decode_new(&self) -> bool {
        let v = self.settings.get(AUTO);
        v.and_then(|v| v.as_bool()).unwrap_or(true)
    }

    /// A whole replay of this game in a folder of replays beside the decoded games.
    fn in_library(&self, id: i64) -> Option<PathBuf> {
        let folders = beside(&self.games());
        folders.iter().find_map(|f| replay_in(f, id))
    }

    /// Where this decoded game is, if it is here.
    pub(crate) fn game(&self, id: u64) -> PathBuf {
        self.games().join(format!("{id}.ovr"))
    }

    fn file(&self, asked: &str) -> Option<PathBuf> {
        match wanted(asked)? {
            Wanted::Game(id) => Some(self.game(id)),
            Wanted::Model(name) => Some(self.models()?.join(name)),
            Wanted::Map => Some(self.games().join(MAP)),
        }
    }
}

/// League's models in the viewer's place, if they are there.
fn models_in(home: &Path) -> Option<PathBuf> {
    let found = home.join("cache");
    found.join(PACK_LIST).is_file().then_some(found)
}
/// Whether overseer's own are in use although League's are here.
fn own_instead(own_chosen: bool, home: impl FnOnce() -> Option<PathBuf>) -> bool {
    own_chosen && home().is_some_and(|h| models_in(&h).is_some())
}

#[derive(Debug, PartialEq)]
enum Wanted<'a> {
    Game(u64),
    Model(&'a str),
    Map,
}

/// The lists, timings, looks of spells and sounds of a pack, by when each file was written.
fn version_of(pack: &Path) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut all: Vec<_> = [
        pack.to_path_buf(),
        pack.join("effect"),
        pack.join("trainer"),
    ]
    .iter()
    .flat_map(|folder| std::fs::read_dir(folder).into_iter().flatten().flatten())
    .filter_map(|f| {
        let about = f.metadata().ok().filter(|m| m.is_file())?;
        Some((f.path(), about.len(), about.modified().ok()))
    })
    .collect();
    all.sort();
    let mut hash = DefaultHasher::new();
    all.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

/// What an address asks for: `/games/<id>`, `/models/<folder>/<name>.ova` or `/map11.ovmap`.
/// Nothing else is served, and no name leaves its folder.
fn wanted(path: &str) -> Option<Wanted<'_>> {
    if path.strip_prefix('/') == Some(MAP) {
        return Some(Wanted::Map);
    }
    if let Some(id) = path.strip_prefix("/games/") {
        return id.parse().ok().map(Wanted::Game);
    }
    let name = path.strip_prefix("/models/")?;
    let part = |p: &str| {
        !p.is_empty()
            && p.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    };
    let plain = name.strip_suffix(".ova")?.split('/').all(part);
    plain.then_some(Wanted::Model(name))
}

/// The decoded games in a folder, newest first.
fn decoded(folder: &Path) -> Vec<DecodedGame> {
    let mut all: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "ovr" {
                return None;
            }
            Some(DecodedGame {
                game_id: path.file_stem()?.to_str()?.parse().ok()?,
                bytes: e.metadata().ok()?.len(),
                whose: None,
                rank: None,
                written: e.metadata().ok()?.modified().ok(),
            })
        })
        .collect();
    // the ids go up with time
    all.sort_by_key(|g| std::cmp::Reverse(g.game_id));
    all
}

/// Says of each game whose it is, if the list beside them is there. `played`: overseer has it among
/// the user's own games. What neither knows is never called the user's own.
fn tell_whose(folder: &Path, games: &mut [DecodedGame], played: impl Fn(u64) -> bool) {
    let list = std::fs::read(folder.join(WHOSE)).ok();
    let Some(mut list) =
        list.and_then(|b| serde_json::from_slice::<HashMap<String, Listed>>(&b).ok())
    else {
        return;
    };
    for g in games {
        let (whose, rank) = match list.remove(&g.game_id.to_string()) {
            Some(l) => (l.whose, l.rank),
            None if played(g.game_id) => (Whose::Own, None),
            None => (Whose::Unknown, None),
        };
        (g.whose, g.rank) = (Some(whose), rank);
    }
}

/// The heads of these games, each file read once.
fn read_heads(folder: &Path, games: &[u64], known: &Heads) -> Vec<Head> {
    let asked: std::collections::HashSet<_> = games.iter().collect();
    let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
    (decoded(folder).into_iter())
        .filter(|g| asked.contains(&g.game_id))
        .filter_map(|g| {
            let stamp = (g.bytes, g.written);
            let old = known.get(&g.game_id).filter(|k| k.0 == stamp);
            if let Some((_, head)) = old {
                return head.clone();
            }
            let path = folder.join(format!("{}.ovr", g.game_id));
            let head = head(&path, g.game_id);
            known.insert(g.game_id, (stamp, head.clone()));
            head
        })
        .collect()
}

/// What went right and wrong in the user's own games before this one, oldest first; nothing for a
/// game that isn't their own. Each file is read once.
fn before(folder: &Path, game: u64, played: impl Fn(u64) -> bool, known: &Notes) -> Vec<Counts> {
    let mut games = decoded(folder);
    tell_whose(folder, &mut games, &played);
    // (without a list of whose they are, overseer's own word counts)
    games.retain(|g| match &g.whose {
        Some(whose) => *whose == Whose::Own,
        None => played(g.game_id),
    });
    if !games.iter().any(|g| g.game_id == game) {
        return vec![];
    }
    let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
    (games.iter().rev())
        .filter(|g| g.game_id < game)
        .filter_map(|g| {
            let stamp = (g.bytes, g.written);
            if let Some((_, notes)) = known.get(&g.game_id).filter(|k| k.0 == stamp) {
                return notes.clone();
            }
            let notes = notes(&folder.join(format!("{}.ovr", g.game_id)));
            known.insert(g.game_id, (stamp, notes.clone()));
            notes
        })
        .collect()
}

/// The coach's notes of a decoded game by name. None: there are none, or the game was over before
/// there was anything to say.
fn notes(path: &Path) -> Option<Counts> {
    let coach = first(path, |s| match s {
        Section::Coach(c) => Some(Some(c)),
        // (the game itself: the notes stand before it)
        Section::Segment(_) => Some(None),
        _ => None,
    })??;
    if coach.plan.is_empty() {
        return None;
    }
    let mut all = BTreeMap::<String, [usize; 2]>::new();
    for m in coach.moments {
        match m.mark {
            Mark::Good => all.entry(m.name).or_default()[0] += 1,
            Mark::Bad => all.entry(m.name).or_default()[1] += 1,
            _ => {}
        }
    }
    let all = all.into_iter();
    Some(all.map(|(name, [good, bad])| (name, good, bad)).collect())
}

/// The head of a decoded game.
fn head(path: &Path, game_id: u64) -> Option<Head> {
    first(path, |s| match s {
        Section::Meta(m) => Some(Some(Head {
            game_id,
            patch: m.patch,
            seconds: m.end / 1000,
            champions: m.players.into_iter().map(|p| p.name).collect(),
            blue_won: m.winner.map(|t| t == Team::Blue),
        })),
        _ => Some(None),
    })?
}

/// The first thing `want` takes from a decoded game: only the beginning of the file is read.
fn first<T>(path: &Path, want: impl Fn(Section) -> Option<T>) -> Option<T> {
    use std::io::Read;
    const PIECE: u64 = 8 << 10;
    const MOST: u64 = 1 << 20;
    let mut file = std::fs::File::open(path).ok()?;
    let mut reader = Reader::default();
    for _ in 0..MOST / PIECE {
        let mut piece = vec![];
        if (&mut file).take(PIECE).read_to_end(&mut piece).ok()? == 0 {
            return None;
        }
        reader.push(&piece);
        while let Some(section) = reader.next().ok()? {
            if let Some(found) = want(section) {
                return Some(found);
            }
        }
    }
    None
}

fn answer(status: StatusCode, body: Vec<u8>) -> Response<Cow<'static, [u8]>> {
    let mut r = Response::new(Cow::Owned(body));
    *r.status_mut() = status;
    let h = r.headers_mut();
    let plain = header::HeaderValue::from_static;
    h.insert(header::CONTENT_TYPE, plain("application/octet-stream"));
    // the page's own address is another one than this scheme's
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, plain("*"));
    // private files: not into the web view's cache on disk
    h.insert(header::CACHE_CONTROL, plain("no-store"));
    r
}

/// Answers one request of the page, off the main thread.
pub fn serve(
    ctx: UriSchemeContext<'_, Wry>,
    request: tauri::http::Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let file = app
            .try_state::<ViewerFiles>()
            .and_then(|f| f.file(request.uri().path()));
        responder.respond(match file.map(std::fs::read) {
            Some(Ok(bytes)) => answer(StatusCode::OK, bytes),
            _ => answer(StatusCode::NOT_FOUND, vec![]),
        });
    });
}

/// The folders, and the decoded games that are there.
#[tauri::command]
pub async fn viewer_state(app: AppHandle) -> Result<ViewerState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let files = app.state::<ViewerFiles>();
        let (folder, models) = (files.games(), files.models());
        let store = app.state::<Arc<MatchStatsStore>>();
        let mut games = decoded(&folder);
        tell_whose(&folder, &mut games, |id| {
            i64::try_from(id).is_ok_and(|id| store.contains(id).unwrap_or(false))
        });
        ViewerState {
            games,
            map_ready: folder.join(MAP).is_file(),
            folder_chosen: files.chosen(GAMES).is_some(),
            models_chosen: files.settings.get(MODELS).is_some(),
            decoder: files.tool().map(|t| t.display().to_string()),
            decoder_chosen: files.chosen(TOOL).is_some(),
            decode_new: files.decode_new(),
            folder: folder.display().to_string(),
            models_ready: models.as_ref().is_some_and(|m| m.join(PACK_LIST).is_file()),
            own_instead: files.own_instead(),
            models_version: models.as_deref().map(version_of),
            models: models.map(|m| m.display().to_string()),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// What these games say about themselves. A file that can't be read is left out.
#[tauri::command]
pub async fn viewer_heads(app: AppHandle, games: Vec<u64>) -> Result<Vec<Head>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let files = app.state::<ViewerFiles>();
        files.heads(&games)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Gets League's sounds for these champions ("ashe", also "flash"), if they are not here. Gives the
/// names in the pack of those that are here afterwards: "sound/ashe.ova".
#[tauri::command]
pub async fn viewer_sounds(app: AppHandle, champions: Vec<String>) -> Result<Vec<String>, String> {
    let me = app.clone();
    let files = tauri::async_runtime::spawn_blocking(move || {
        let files = me.state::<ViewerFiles>();
        (files.tool(), files.spare(), files.file_server())
    });
    let (tool, spare, server) = files.await.map_err(|e| e.to_string())?;
    let fetched = app.state::<Fetched>();
    Ok(fetched
        .sounds(tool.as_deref(), &spare, server, &champions)
        .await)
}

/// The user's server for the viewer's files, as the settings show it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileServer {
    /// The one that is set.
    address: String,
    /// The one that the decoder knows, to be offered when none is set.
    known: Option<String>,
    /// Whether there is one for this host. What it is, no page is told.
    has_password: bool,
    /// How it is with the server, in the words of the program that asks it, or "fetching" or "here".
    state: String,
    /// What it has no files of for this version: "looks", "sounds", "chromas".
    missing: Vec<String>,
}

/// None: the decoder on this computer can use no server, so there is nothing to set.
#[tauri::command]
pub async fn viewer_file_server(app: AppHandle) -> Result<Option<FileServer>, String> {
    let updater = app.state::<Arc<DecoderUpdater>>().inner().clone();
    let files = tauri::async_runtime::spawn_blocking(move || {
        let files = app.state::<ViewerFiles>();
        let address = files.file_server_address();
        let host = file_server::host(&address);
        let has_password = host.is_some_and(|h| Vault.get(&h).is_some());
        (files.tool(), files.file_server(), address, has_password)
    });
    let (tool, server, address, has_password) = files.await.map_err(|e| e.to_string())?;
    let said = server_state(tool.as_deref(), server).await;
    Ok(said.map(|said| FileServer {
        address,
        known: said.known,
        has_password,
        state: with_files(said.state, updater.files()),
        missing: said.missing,
    }))
}

/// Once the server can be used, how far it is with the files says more.
fn with_files(state: String, files: Files) -> String {
    match files {
        _ if state != REACHABLE => state,
        Files::Unknown => state,
        Files::Fetching => "fetching".into(),
        Files::Here => "here".into(),
        Files::Failed(why) => why,
    }
}

/// Another address, an empty one for none. `password`: for this host alone, an empty one to forget
/// it; None: the one that this host has stays.
#[tauri::command]
pub async fn viewer_set_file_server(
    app: AppHandle,
    address: String,
    password: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let address = address.trim();
        if !address.is_empty() {
            let host = file_server::host(address)
                .ok_or("The address of the file server has to begin with https://")?;
            if let Some(password) = password {
                Vault.set(&host, &password)?;
            }
        }
        let files = app.state::<ViewerFiles>();
        files.settings.set(FILE_SERVER, address);
        files.settings.save().map_err(|e| e.to_string())?;
        app.state::<Arc<DecoderUpdater>>().server_changed();
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Chooses the folder of the decoded games (`games`) or of the models (`models`), or the program
/// that decodes (`decoder`). None: back to what is found; an empty one for the models: overseer's
/// own.
/// The coach's notes in the user's own games before this one, counted: from them the viewer finds
/// what to work on.
#[tauri::command]
pub async fn viewer_before(app: AppHandle, game_id: u64) -> Result<Vec<Counts>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let files = app.state::<ViewerFiles>();
        let store = app.state::<Arc<MatchStatsStore>>();
        let played =
            |id: u64| i64::try_from(id).is_ok_and(|id| store.contains(id).unwrap_or(false));
        before(&files.games(), game_id, played, &files.notes)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Where the user's mouse was in this game, as it was saved while they played: the viewer reads it.
/// Empty: it was not saved.
#[tauri::command]
pub async fn viewer_mouse(app: AppHandle, game_id: u64) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
        cursor::files::of(&cursor::service::folder(&data), game_id)
            .map(tauri::ipc::Response::new)
            .map_err(|e| {
                log::warn!("3D replay: the saved mouse can't be opened: {e}");
                e.to_string()
            })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn viewer_choose(
    files: State<ViewerFiles>,
    decoder: State<Arc<Decoder>>,
    what: &str,
    path: Option<String>,
) -> Result<(), String> {
    let key = match what {
        "games" => GAMES,
        "models" => MODELS,
        "decoder" => TOOL,
        _ => return Err(format!("nothing to choose: {what}")),
    };
    match path {
        Some(p) => files.settings.set(key, p),
        None => {
            files.settings.delete(key);
        }
    }
    decoder.look();
    files.settings.save().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn viewer_decode_new(
    files: State<ViewerFiles>,
    decoder: State<Arc<Decoder>>,
    on: bool,
) -> Result<(), String> {
    files.settings.set(AUTO, on);
    decoder.look();
    files.settings.save().map_err(|e| e.to_string())
}

/// How the update of the decoder is going. None: it is the right one.
#[tauri::command]
pub async fn viewer_decoder_update(app: AppHandle) -> Result<Option<DecoderUpdate>, String> {
    let updater = app.state::<Arc<DecoderUpdater>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || updater.state())
        .await
        .map_err(|e| e.to_string())
}

/// The user wants it updated, or tried again.
#[tauri::command]
pub fn viewer_update_decoder(updater: State<Arc<DecoderUpdater>>) {
    updater.start(true);
}

/// The user says which game a recording shows; none: not any more.
#[tauri::command]
pub fn viewer_link_video(
    files: State<ViewerFiles>,
    path: String,
    game_id: Option<i64>,
) -> Result<(), String> {
    let mut all = files.settings.get(VIDEOS).unwrap_or_default();
    if !all.is_object() {
        all = serde_json::json!({});
    }
    if let Some(all) = all.as_object_mut() {
        match game_id {
            Some(id) => all.insert(path, id.into()),
            None => all.remove(&path),
        };
    }
    files.settings.set(VIDEOS, all);
    files.settings.save().map_err(|e| e.to_string())
}

/// How deep folders of replays are looked through.
const DEEP: usize = 3;

/// The folders beside the decoded games, and those inside of them.
fn beside(games: &Path) -> Vec<PathBuf> {
    let inside = |at: &Path| {
        let all = std::fs::read_dir(at).into_iter().flatten().flatten();
        // (also one that is a link)
        let folders = all.map(|f| f.path()).filter(|f| f.is_dir());
        folders.collect::<Vec<_>>()
    };
    let mut all = vec![];
    let mut level = games.parent().map(inside).unwrap_or_default();
    level.retain(|f| f != games);
    for _ in 0..DEEP {
        let next = level.iter().flat_map(|f| inside(f)).collect();
        all.append(&mut level);
        level = next;
    }
    all
}

/// The replays in these folders by their games: of two of one game the larger file.
fn replays_in(folders: &[PathBuf]) -> BTreeMap<i64, PathBuf> {
    let mut all = BTreeMap::<i64, (u64, PathBuf)>::new();
    let files = folders.iter().filter_map(|f| std::fs::read_dir(f).ok());
    for file in files.flatten().flatten() {
        let name = file.file_name();
        let id = (name.to_str())
            .and_then(|n| n.strip_suffix(".rofl"))
            .and_then(|n| n.rsplit(['-', '_']).next()?.parse().ok());
        let (Some(id), Ok(about)) = (id, file.metadata()) else {
            continue;
        };
        if all.get(&id).is_none_or(|a| a.0 < about.len()) {
            all.insert(id, (about.len(), file.path()));
        }
    }
    all.into_iter().map(|(id, (_, path))| (id, path)).collect()
}

/// The complete replay of a game in this folder, whatever the server in its name.
fn replay_in(folder: &Path, id: i64) -> Option<PathBuf> {
    let (a, b) = (format!("-{id}.rofl"), format!("_{id}.rofl"));
    let files = std::fs::read_dir(folder).ok()?.flatten();
    files
        .filter(|f| {
            let name = f.file_name();
            name.to_str()
                .is_some_and(|n| n.ends_with(&a) || n.ends_with(&b))
        })
        .map(|f| f.path())
        .find(|f| complete_replay_version(f).is_some())
}

/// How far a game is on its way into the viewer, or why it isn't.
#[derive(Serialize, Debug, PartialEq)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Prepared {
    Ready,
    Downloading {
        /// 0 to 1
        part: f32,
    },
    /// Downloads are held up; `limited`: by Riot, or else the client can't save files.
    Held {
        until: i64,
        limited: bool,
    },
    /// Others are decoded before it.
    InLine,
    Decoding {
        part: f32,
        what: String,
    },
    /// Nothing is downloaded or decoded while a game is played.
    Playing,
    NoClient,
    OtherServer {
        server: Option<String>,
        /// The game is here in a format the viewer doesn't read any more.
        outdated: bool,
    },
    /// There is no replay to be had any more.
    Gone {
        /// As above.
        outdated: bool,
    },
    /// The replay is here, but not the program that decodes it.
    NoDecoder,
    Failed {
        why: String,
    },
}

/// Makes a game ready for the viewer. The page asks again and again until it is, and each time
/// gets how far it is. `again`, once for each time the user wants another try: also what failed
/// before, and a game whose file turns out to be damaged. One that can be read stays as it is.
#[tauri::command]
pub async fn viewer_prepare(
    app: AppHandle,
    game_id: i64,
    again: Option<bool>,
) -> Result<Prepared, String> {
    let again = again.unwrap_or(false);
    let files = app.state::<ViewerFiles>().inner().clone();
    let decoder = app.state::<Arc<Decoder>>().inner().clone();
    let replays = app.state::<Arc<ReplayService>>().inner().clone();
    let store = app.state::<Arc<MatchStatsStore>>().inner().clone();
    let file = decoder.file(game_id);
    let here = {
        let store = store.clone();
        tauri::async_runtime::spawn_blocking(move || here(&files, &decoder, &store, game_id, again))
            .await
            .map_err(|e| e.to_string())?
    };
    if let Some(p) = here {
        return Ok(p);
    }
    let played_at = store.played_at(game_id).ok().flatten();
    let fetch = replays.fetch(game_id, played_at, again).await;
    // (there is one, and it wasn't ready)
    let outdated = file.is_file();
    Ok(match fetch.map_err(|e| format!("{e:#}"))? {
        Fetch::NoClient => Prepared::NoClient,
        Fetch::OtherServer(server) => Prepared::OtherServer { server, outdated },
        Fetch::Playing => Prepared::Playing,
        Fetch::Gone => Prepared::Gone { outdated },
        Fetch::Held { until, limited } => Prepared::Held { until, limited },
        Fetch::Busy(n) => Prepared::Downloading {
            part: n as f32 / 100.,
        },
        // decoded from the next time on
        Fetch::Done => Prepared::InLine,
    })
}

/// What the page is told about a game, or None: it is to be decoded (again). `opens`: whether its
/// file is there and can be read, by its beginning or (true) the whole of it. A file in a format
/// the viewer doesn't know counts as not there. What was asked for once is under way or has failed,
/// so that nothing is decoded over and over.
fn step(state: Option<Decode>, opens: impl Fn(bool) -> bool, again: bool) -> Option<Prepared> {
    match state {
        Some(Decode::Running { part, what }) => Some(Prepared::Decoding { part, what }),
        Some(Decode::Waiting { for_game: true }) => Some(Prepared::Playing),
        Some(Decode::Waiting { .. }) => Some(Prepared::InLine),
        Some(Decode::Failed(_)) if opens(true) => Some(Prepared::Ready),
        Some(Decode::Failed(why)) => (!again).then_some(Prepared::Failed { why }),
        None => opens(again).then_some(Prepared::Ready),
    }
}

/// What can be said without the League client; None: the replay is still to be downloaded.
fn here(
    files: &ViewerFiles,
    decoder: &Decoder,
    store: &MatchStatsStore,
    id: i64,
    again: bool,
) -> Option<Prepared> {
    let file = decoder.file(id);
    let said = step(
        decoder.state(id),
        |whole| opens(&file, whole).is_ok(),
        again,
    );
    if said.is_some() {
        return said;
    }
    let known = store.replay(id).ok().flatten().and_then(|r| r.path);
    let replay = known
        .map(PathBuf::from)
        .filter(|p| complete_replay_version(p).is_some())
        .or_else(|| files.in_library(id))?;
    if files.tool().is_none() {
        return Some(Prepared::NoDecoder);
    }
    decoder.ask(id, replay);
    Some(Prepared::InLine)
}

/// Gives the decoder its program, its folder and the new replays.
pub struct AppDecodeHost {
    pub files: ViewerFiles,
    pub store: Arc<MatchStatsStore>,
    pub updater: Arc<DecoderUpdater>,
    pub recorder: Arc<RecorderStatus>,
}
/// Gives the updater of the decoder what it needs.
pub struct AppUpdateHost {
    pub files: ViewerFiles,
    pub recorder: Arc<RecorderStatus>,
}
/// Also while the video is still saved after a game.
fn playing(recorder: &RecorderStatus) -> bool {
    recorder.busy() || game_running()
}

impl DecodeHost for AppDecodeHost {
    fn tool(&self) -> Option<PathBuf> {
        self.files.tool()
    }
    fn games(&self) -> PathBuf {
        self.files.games()
    }
    fn new_replays(&self) -> Vec<(i64, PathBuf)> {
        if !self.files.decode_new() {
            return vec![];
        }
        let done = self.store.done_replays().unwrap_or_default();
        done.into_iter()
            .map(|(id, path)| (id, PathBuf::from(path)))
            .filter(|(_, path)| path.is_file())
            .collect()
    }
    fn other_replays(&self) -> Vec<(i64, PathBuf)> {
        if !self.files.decode_new() {
            return vec![];
        }
        let all = replays_in(&beside(&self.games()));
        all.into_iter().rev().collect()
    }
    fn champion(&self, game_id: i64) -> Option<i64> {
        self.store.champion(game_id).ok().flatten()
    }
    fn updating(&self) -> bool {
        self.updater.working()
    }
    fn playing(&self) -> bool {
        playing(&self.recorder)
    }
    fn no_room(&self, at: &Path, need: u64) -> Option<String> {
        self.files.spare().lacks(at, need)
    }
}

impl ViewerFiles {
    fn file_server_address(&self) -> String {
        let address = self.settings.get(FILE_SERVER);
        address
            .and_then(|a| Some(a.as_str()?.to_string()))
            .unwrap_or_default()
    }
    pub(crate) fn file_server(&self) -> Option<Access> {
        Access::to(&self.file_server_address(), &Vault)
    }
}

impl UpdateHost for AppUpdateHost {
    fn server(&self) -> Option<Access> {
        self.files.file_server()
    }
    fn tool(&self) -> Option<PathBuf> {
        self.files.tool()
    }
    fn tried(&self) -> Option<Tried> {
        serde_json::from_value(self.files.settings.get(TRIED)?).ok()
    }
    fn set_tried(&self, tried: Tried) {
        let settings = &self.files.settings;
        settings.set(TRIED, serde_json::json!(tried));
        if let Err(e) = settings.save() {
            log::warn!("replays: the end of the decoder's update can't be saved: {e}");
        }
    }
    fn playing(&self) -> bool {
        playing(&self.recorder)
    }
    fn spare(&self) -> Spare {
        self.files.spare()
    }
    fn no_room(&self, at: &Path, need: u64) -> Option<String> {
        self.files.spare().lacks(at, need)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_password_is_said_whatever_came_before() {
        let wrong = "The file server did not accept the password";
        assert_eq!(with_files(wrong.into(), Files::Here), wrong);
        let say = |files| with_files(REACHABLE.into(), files);
        let all = [Files::Unknown, Files::Fetching, Files::Here].map(say);
        assert_eq!(all, [REACHABLE, "fetching", "here"]);
        assert_eq!(say(Files::Failed("No room".into())), "No room");
    }

    #[test]
    fn only_games_models_and_the_map_are_served() {
        assert_eq!(wanted("/map11.ovmap"), Some(Wanted::Map));
        assert_eq!(wanted("/games/123"), Some(Wanted::Game(123)));
        assert_eq!(
            wanted("/models/champion/ashe_8.ova"),
            Some(Wanted::Model("champion/ashe_8.ova"))
        );
        assert_eq!(wanted("/models/index.ova"), Some(Wanted::Model(PACK_LIST)));
        // all that a pack has beside the models
        for name in [
            "book.ova",
            "timings-8.ova",
            "terrain.ova",
            "land-1.ova",
            "land-1/things.ova",
            "land-1/153.ova",
        ] {
            assert_eq!(
                wanted(&format!("/models/{name}")),
                Some(Wanted::Model(name))
            );
        }
        for bad in [
            "/games/../x",
            "/games/1.ovr",
            "/games/",
            "/models/../secret.ova",
            "/models/a/../../b.ova",
            "/models/a%2f..%2fb.ova",
            "/models/c:/x.ova",
            "/models/a\\b.ova",
            "/models//etc.ova",
            "/models/x.json",
            "/models/.ova",
            "/overseer.json",
            "map11.ovmap",
            "/map12.ovmap",
            "/map11.ovmap/",
            "/../map11.ovmap",
            "/games/map11.ovmap",
            "/models/map11.ovmap",
            "",
        ] {
            assert_eq!(wanted(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_pack_has_another_version_when_a_look_changed() {
        let dir = folder("pack-version");
        std::fs::create_dir_all(dir.join("effect")).unwrap();
        let write = |f: &str, s: &str| std::fs::write(dir.join(f), s).unwrap();
        write("effects-3.ova", "list");
        write("effect/a_0.ova", "a");
        let first = version_of(&dir);
        assert_eq!(version_of(&dir), first);
        // the same name and size, written later
        let file = std::fs::File::options()
            .write(true)
            .open(dir.join("effect/a_0.ova"));
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        file.unwrap().set_modified(later).unwrap();
        let second = version_of(&dir);
        assert_ne!(second, first);
        write("timings-9.ova", "t");
        let third = version_of(&dir);
        assert_ne!(third, second);
        std::fs::create_dir_all(dir.join("trainer")).unwrap();
        write("trainer/flash.ova", "f");
        assert_ne!(version_of(&dir), third, "a sound counts too");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A decoded game with these champions, as the decoder writes it.
    fn game(champions: &[&str]) -> Vec<u8> {
        let player = |name: &&str| ovr_format::Player {
            champion: name.to_string(),
            name: name.to_string(),
            ..Default::default()
        };
        let meta = ovr_format::Meta {
            game: "1".into(),
            patch: "16.24".into(),
            icons: String::new(),
            end: 1_800_500,
            players: champions.iter().map(player).collect(),
            pov: None,
            winner: Some(Team::Red),
            missing: vec![],
        };
        ovr_format::write(&meta, &Default::default(), None, None, &[])
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("overseer-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn own_models_are_told_of_only_when_leagues_are_here() {
        let home = folder("own-instead");
        let there = || Some(home.clone());
        assert!(!own_instead(true, || None), "no place");
        assert!(!own_instead(true, there), "nothing in it");
        std::fs::create_dir_all(home.join("cache")).unwrap();
        assert!(!own_instead(true, there), "no list");
        std::fs::write(home.join("cache").join(PACK_LIST), b"x").unwrap();
        assert!(own_instead(true, there));
        assert!(!own_instead(false, there), "League's are in use");
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_game_is_decoded_again_when_its_file_cant_be_read_and_only_once() {
        let good = |_: bool| true;
        let unknown_format = |_: bool| false;
        let damaged = |whole: bool| !whole;
        // one that reads fine is left alone, whatever is asked
        assert_eq!(step(None, good, false), Some(Prepared::Ready));
        assert_eq!(step(None, good, true), Some(Prepared::Ready));
        // a format that isn't known, or no file: decoded
        assert_eq!(step(None, unknown_format, false), None);
        // damage shows when the user wants another try
        assert_eq!(step(None, damaged, false), Some(Prepared::Ready));
        assert_eq!(step(None, damaged, true), None);
        // from then on the page hears how it goes, and nothing is asked for twice
        for file in [unknown_format, damaged] {
            let waiting = Some(Decode::Waiting { for_game: false });
            assert_eq!(step(waiting, file, false), Some(Prepared::InLine));
            let why = || "no".to_string();
            assert_eq!(
                step(Some(Decode::Failed(why())), file, false),
                Some(Prepared::Failed { why: why() })
            );
            assert_eq!(step(Some(Decode::Failed(why())), file, true), None);
        }
    }

    /// What `wordsFor` (src/lib/review/prepare.js) reads; its tests have the same.
    #[test]
    fn the_page_hears_of_an_old_format() {
        let said = |p| serde_json::to_value(p).unwrap();
        let gone = serde_json::json!({ "state": "gone", "outdated": true });
        assert_eq!(said(Prepared::Gone { outdated: true }), gone);
        let other = Prepared::OtherServer {
            server: None,
            outdated: true,
        };
        let json = serde_json::json!({ "state": "otherServer", "server": null, "outdated": true });
        assert_eq!(said(other), json);
    }

    #[test]
    fn whose_a_game_is() {
        let dir = folder("whose");
        for id in 1..=4 {
            std::fs::write(dir.join(format!("{id}.ovr")), b"x").unwrap();
        }
        let told = || {
            let mut games = decoded(&dir);
            tell_whose(&dir, &mut games, |id| id == 3);
            let all = games.into_iter().map(|g| (g.game_id, g.whose, g.rank));
            all.collect::<Vec<_>>()
        };
        assert!(told().iter().all(|g| g.1.is_none()), "no list: as before");
        std::fs::write(dir.join(WHOSE), b"{ half").unwrap();
        assert!(told().iter().all(|g| g.1.is_none()), "a broken list");
        let list = r#"{"1":{"whose":"own","rank":null},"2":{"whose":"other","rank":"Gold"}}"#;
        std::fs::write(dir.join(WHOSE), list).unwrap();
        let gold = Some("Gold".to_string());
        assert_eq!(
            told(),
            [
                (4, Some(Whose::Unknown), None),
                (3, Some(Whose::Own), None),
                (2, Some(Whose::Other), gold),
                (1, Some(Whose::Own), None),
            ]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn heads_are_read_once() {
        let dir = folder("heads");
        std::fs::write(dir.join("7.ovr"), game(&["Ashe", "Braum"])).unwrap();
        std::fs::write(dir.join("8.ovr"), b"OVRP").unwrap();
        std::fs::write(dir.join("9.ovr"), game(&["Jinx"])).unwrap();
        let known = Mutex::default();
        let first = read_heads(&dir, &[7, 8, 99], &known);
        let want = Head {
            game_id: 7,
            patch: "16.24".into(),
            seconds: 1800,
            champions: vec!["Ashe".into(), "Braum".into()],
            blue_won: Some(false),
        };
        assert_eq!(first, [want]);
        assert_eq!(
            known.lock().unwrap().len(),
            2,
            "the broken one is known too"
        );
        known.lock().unwrap().get_mut(&7).unwrap().1 = None;
        assert_eq!(read_heads(&dir, &[7], &known), [], "not read again");
        std::fs::write(dir.join("7.ovr"), game(&["Ashe", "Braum", "Lux"])).unwrap();
        assert_eq!(read_heads(&dir, &[7], &known)[0].champions.len(), 3);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_notes_of_the_users_own_games_before_this_one() {
        let dir = folder("before");
        let coached = |notes: &[(&str, Mark)], plan: usize| {
            let moment = |&(name, mark): &(&str, Mark)| ovr_format::Moment {
                t: 1,
                t1: 2,
                name: name.into(),
                detail: String::new(),
                ask: None,
                mark,
                tool: String::new(),
            };
            let line = ovr_format::Advice {
                t: 0,
                t1: 1,
                now: String::new(),
                why: String::new(),
                next: None,
                mark: Mark::None,
                did: None,
            };
            let coach = ovr_format::Coach {
                moments: notes.iter().map(moment).collect(),
                plan: vec![line; plan],
                draws: vec![],
            };
            ovr_format::write(
                &Default::default(),
                &Default::default(),
                Some(&coach),
                None,
                &[],
            )
        };
        let caught = [
            ("Caught out", Mark::Bad),
            ("Caught, got away", Mark::Good),
            ("Caught out", Mark::Unsure),
            ("Caught out", Mark::Bad),
        ];
        let well = [("Plan followed", Mark::Good); 3];
        for (id, file) in [
            (1, coached(&caught, 1)),
            (2, coached(&caught, 1)),
            (3, coached(&caught, 0)),
            (4, game(&["Ashe"])),
            (5, coached(&well, 1)),
            (6, coached(&well, 1)),
            (7, coached(&well, 1)),
        ] {
            std::fs::write(dir.join(format!("{id}.ovr")), file).unwrap();
        }
        // 2 is somebody else's, 3 has no plan, 4 no notes, and 7 comes after it
        let (played, known) = (|id| id != 2, Mutex::default());
        let told = |game| serde_json::to_value(before(&dir, game, played, &known)).unwrap();
        let form = include_str!("../../../viewer/crates/player/contract/before.json");
        let form: serde_json::Value = serde_json::from_str(form).unwrap();
        assert_eq!(told(6), form, "the form the viewer reads");
        assert_eq!(told(2), serde_json::json!([]), "not the user's game");
        assert_eq!(told(1), serde_json::json!([]), "their first one");
        // the list beside the games has the last word
        std::fs::write(dir.join(WHOSE), r#"{"1":{"whose":"other","rank":null}}"#).unwrap();
        assert_eq!(told(6).as_array().unwrap().len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn replays_are_found_in_the_folders_beside_the_decoded_games() {
        let dir = folder("library");
        let games = dir.join("viewer");
        for at in ["viewer/inside", "mine", "top/a/b/too-deep"] {
            std::fs::create_dir_all(dir.join(at)).unwrap();
        }
        std::fs::create_dir_all(dir.join("by-tier/gold")).unwrap();
        let put = |at: &str, size: usize| std::fs::write(dir.join(at), vec![0; size]).unwrap();
        put("mine/EUW1-11.rofl", 1);
        put("by-tier/gold/EUW1_12.rofl", 1);
        put("by-tier/EUW1-11.rofl", 2);
        for at in ["viewer/EUW1-13.rofl", "viewer/inside/EUW1-14.rofl"] {
            put(at, 1);
        }
        put("top/a/b/EUW1-15.rofl", 1);
        put("top/a/b/too-deep/EUW1-16.rofl", 1);
        put("mine/notes.txt", 1);
        let want = [
            (11, dir.join("by-tier/EUW1-11.rofl")),
            (12, dir.join("by-tier/gold/EUW1_12.rofl")),
            (15, dir.join("top/a/b/EUW1-15.rofl")),
        ];
        assert_eq!(replays_in(&beside(&games)), BTreeMap::from(want));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_replay_is_known_by_its_game_id() {
        let dir = std::env::temp_dir().join(format!("overseer-rofl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut whole = b"RIOT\x02\0\0\0\0\0\0\0\0\0\x0e16.24.846.9498".to_vec();
        whole.resize(100, 0);
        whole.extend(b"{}");
        whole.extend(2u32.to_le_bytes());
        std::fs::write(dir.join("EUW1-123.rofl"), &whole).unwrap();
        std::fs::write(dir.join("EUW1-9123.rofl"), &whole).unwrap();
        std::fs::write(dir.join("EUN1-45.rofl"), b"RIOT cut off").unwrap();
        assert_eq!(replay_in(&dir, 123), Some(dir.join("EUW1-123.rofl")));
        assert_eq!(replay_in(&dir, 23), None);
        assert_eq!(replay_in(&dir, 45), None, "not whole");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_page_gets_the_state_by_name() {
        let json = |p| serde_json::to_value(p).unwrap();
        assert_eq!(json(Prepared::NoDecoder)["state"], "noDecoder");
        let held = json(Prepared::Held {
            until: 5,
            limited: true,
        });
        assert_eq!(
            (&held["state"], &held["until"]),
            (&"held".into(), &5.into())
        );
    }

    #[test]
    fn lists_decoded_games_newest_first() {
        let dir = std::env::temp_dir().join(format!("overseer-viewer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, n) in [("5.ovr", 3), ("70.ovr", 1), ("notes.ovr", 1), ("9.rofl", 1)] {
            std::fs::write(dir.join(name), vec![0; n]).unwrap();
        }
        let games = decoded(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        let ids: Vec<_> = games.iter().map(|g| (g.game_id, g.bytes)).collect();
        assert_eq!(ids, [(70, 1), (5, 3)]);
        assert!(decoded(&dir).is_empty(), "no folder, no games");
    }
}
