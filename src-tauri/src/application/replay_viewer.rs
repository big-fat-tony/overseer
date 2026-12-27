//! Files for the 3D replay viewer (`viewer/`): the decoded games in one folder, and a pack of
//! models in another one, both on this computer. The page reads them at `viewer://`.
//!
//! A pack made from League's files holds Riot's work. It is read here and nowhere else: overseer
//! neither ships nor sends one, and no path or file name of it goes to the log. Without a pack
//! the viewer draws its own models.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::http::{header, Response, StatusCode};
use tauri::{AppHandle, Manager, State, UriSchemeContext, UriSchemeResponder, Wry};
use tauri_plugin_store::Store;

pub const SCHEME: &str = "viewer";
const GAMES: &str = "replayViewer.games";
const MODELS: &str = "replayViewer.models";
/// Every pack has this list of what is in it.
const PACK_LIST: &str = "index.ova";

pub struct ViewerFiles {
    settings: Arc<Store<Wry>>,
    /// Where decoded games are looked for until another folder is chosen.
    usual: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewerState {
    folder: String,
    models: Option<String>,
    /// The chosen folder holds a pack.
    models_ready: bool,
    games: Vec<DecodedGame>,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecodedGame {
    game_id: u64,
    bytes: u64,
}

impl ViewerFiles {
    pub fn new(settings: Arc<Store<Wry>>, usual: PathBuf) -> Self {
        ViewerFiles { settings, usual }
    }

    fn chosen(&self, key: &str) -> Option<PathBuf> {
        let v = self.settings.get(key)?;
        let v = v.as_str()?.trim();
        (!v.is_empty()).then(|| PathBuf::from(v))
    }

    fn games(&self) -> PathBuf {
        self.chosen(GAMES).unwrap_or_else(|| self.usual.clone())
    }

    fn file(&self, asked: &str) -> Option<PathBuf> {
        match wanted(asked)? {
            Wanted::Game(id) => Some(self.games().join(format!("{id}.ovr"))),
            Wanted::Model(name) => Some(self.chosen(MODELS)?.join(name)),
        }
    }
}

#[derive(Debug, PartialEq)]
enum Wanted<'a> {
    Game(u64),
    Model(&'a str),
}

/// What an address asks for: `/games/<id>` or `/models/<folder>/<name>.ova`. Nothing else is
/// served, and no name leaves its folder.
fn wanted(path: &str) -> Option<Wanted<'_>> {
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
            })
        })
        .collect();
    // the ids go up with time
    all.sort_by_key(|g| std::cmp::Reverse(g.game_id));
    all
}

fn answer(status: StatusCode, body: Vec<u8>) -> Response<Cow<'static, [u8]>> {
    let mut r = Response::new(Cow::Owned(body));
    *r.status_mut() = status;
    let h = r.headers_mut();
    let plain = header::HeaderValue::from_static;
    h.insert(
        header::CONTENT_TYPE,
        plain("application/octet-stream"),
    );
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
        let (folder, models) = (files.games(), files.chosen(MODELS));
        ViewerState {
            games: decoded(&folder),
            folder: folder.display().to_string(),
            models_ready: models.as_ref().is_some_and(|m| m.join(PACK_LIST).is_file()),
            models: models.map(|m| m.display().to_string()),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Chooses the folder of the decoded games or of the models; none: back to the usual.
#[tauri::command]
pub fn viewer_set_folder(
    files: State<ViewerFiles>,
    models: bool,
    folder: Option<String>,
) -> Result<(), String> {
    let key = if models { MODELS } else { GAMES };
    match folder.filter(|f| !f.trim().is_empty()) {
        Some(f) => files.settings.set(key, f),
        None => {
            files.settings.delete(key);
        }
    }
    files.settings.save().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_games_and_models_are_served() {
        assert_eq!(wanted("/games/123"), Some(Wanted::Game(123)));
        assert_eq!(
            wanted("/models/champion/ashe_8.ova"),
            Some(Wanted::Model("champion/ashe_8.ova"))
        );
        assert_eq!(wanted("/models/index.ova"), Some(Wanted::Model(PACK_LIST)));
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
            "",
        ] {
            assert_eq!(wanted(bad), None, "{bad}");
        }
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
