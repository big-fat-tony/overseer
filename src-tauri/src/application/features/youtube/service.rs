//! The uploader: sign-in, the queue and the worker that uploads one recording at a time.
//!
//! Uploads pause while the recorder is recording or saving a game, so they never take
//! bandwidth from a game in progress, and resume from where they stopped.

use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::Wry;
use tauri_plugin_store::Store;
use tokio::net::TcpListener;
use tokio::sync::Notify;

use super::cleanup::{self, CleanupPlan};
use super::config::YouTubeConfig;
use super::edit;
use super::enrich;
use super::metadata::{self, ReviewNote, VideoMeta};
use super::oauth::{self, vault, SignedOut};
use super::overlay;
use super::probe;
use super::render;
use super::retry::{self, Note, Uploader};
use super::riot::{self, RiotError};
use super::upload::{self, SnippetError, Step, UploadError, VideoCheck};
use super::uploads::Edited;
use super::uploads::{
    is_riot_message, next_quota_reset, same_path, video_url, Enqueued, UploadBook, UploadEntry,
    UploadState,
};
use crate::application::features::recorder::config::default_folder;
use crate::application::features::recorder::game_info::{self, EditMark, GameInfo};
use crate::application::features::recorder::status::RecorderStatus;
use crate::domain::gameflow::in_game;
use crate::domain::match_stats::MatchRecord;
use crate::domain::match_stats_store::MatchStatsStore;
use crate::domain::ports::{ChampionResolverPort, LcuApiPort};
use crate::domain::sync_ext::LockExt;

const SETTINGS_PREFIX: &str = "feature.YouTube.";
const CHANNEL_KEY: &str = "youtube.channel";
/// When the Riot API key was saved (Unix seconds); development keys last 24 hours.
const RIOT_KEY_SAVED: &str = "youtube.riotKeySavedAt";
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);
/// How long after a recording is saved its upload waits for Match Stats' LP change.
const LP_WAIT: Duration = Duration::from_secs(6 * 60);

enum Lookup {
    NotFound,
    Found {
        lp_pending: bool,
        game_id: i64,
        champion_id: i64,
        /// How long the game was.
        duration_s: f64,
    },
}

/// The League server, as the client names it ("EUW1"), once learnt.
const PLATFORM_KEY: &str = "youtube.platform";
/// Recordings replaced by their edited version: normalised path → [`EditMark`]. Shown on the
/// page; the tag in the file itself is what keeps a video from being edited twice.
const EDITED_KEY: &str = "youtube.editedFiles";

/// What the overlay is drawn from: the game's data, the lane and the item notices.
type Page = (serde_json::Value, overlay::Lane, Vec<overlay::Notice>);

/// Why an edited copy could not be made yet.
enum EditWait {
    /// Try again later, with this message for the user.
    Later(String),
    /// Try again right away (the recording changed under us).
    Soon(String),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LocalEditState {
    Queued,
    Editing,
    Failed,
}

/// A recording to edit on disk only (the Edit button), without uploading it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalEdit {
    pub path: String,
    pub state: LocalEditState,
    pub message: Option<String>,
    /// Unix seconds before which a queued edit is not tried again.
    pub retry_after: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub path: String,
    pub title: String,
    pub sent: u64,
    pub total: u64,
    pub bytes_per_sec: f64,
    /// What is being done before the upload ("Editing the video…"); None while uploading.
    pub stage: Option<String>,
}

/// What became of a review sent to a recording's video.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "camelCase")]
pub enum ReviewOnVideo {
    /// In the uploaded video's description; the video's address.
    Updated(String),
    /// Kept for the description: the video is not uploaded yet.
    AtUpload,
    /// The recording is not queued for YouTube.
    NotQueued,
    /// Signed in before overseer could edit videos.
    SignInAgain,
    Failed(String),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YouTubeStatus {
    pub client_id: String,
    pub has_client_secret: bool,
    pub has_riot_key: bool,
    /// Unix seconds; a development key stops working 24 hours later.
    pub riot_key_saved_at: Option<i64>,
    pub signed_in: bool,
    pub channel_title: Option<String>,
    pub channel_id: Option<String>,
    pub signing_in: bool,
    /// The consent page, while signing in, in case the browser did not open.
    pub sign_in_url: Option<String>,
    /// The last sign-in or account problem.
    pub message: Option<String>,
    pub privacy: String,
    pub auto_upload: bool,
    /// The feature is on and its worker is running.
    pub running: bool,
    /// Uploads wait while a game is being recorded.
    pub paused_for_game: bool,
    pub queued: usize,
    pub current: Option<Progress>,
    /// The next upload's edit, while `current` uploads.
    pub preparing: Option<Progress>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupDone {
    pub deleted: usize,
    pub bytes: u64,
    pub errors: Vec<String>,
}

/// Where a recording plays from.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum VideoSource {
    File,
    /// `shift`: seconds the uploaded video starts later than the recording (the cut loading
    /// screen); the recording's chapters and times are that much earlier in it.
    #[serde(rename_all = "camelCase")]
    YouTube {
        links: super::stream::StreamLinks,
        shift: f64,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingRow {
    pub path: String,
    pub name: String,
    pub exists: bool,
    pub size: u64,
    /// Unix seconds.
    pub modified: i64,
    /// What the video would be called.
    pub title: String,
    /// The recorder wrote a game summary (result, KDA, matchup) for it.
    pub has_summary: bool,
    /// Still being recorded.
    pub recording: bool,
    pub upload: Option<UploadEntry>,
    /// What the row says about the upload, until it is done.
    pub note: Option<Note>,
    pub url: Option<String>,
    /// A ranked game; None when its queue is not known.
    pub ranked: Option<bool>,
    /// The file on disk is the edited video (loading screen cut, panels drawn in).
    pub edited: bool,
    /// Waiting for, or being given, the edit on disk (the Edit button).
    pub local_edit: Option<LocalEdit>,
    /// What is known of the game: the summary (or file name), filled in from Match Stats.
    pub info: GameInfo,
}

pub struct YouTubeService {
    http: reqwest::Client,
    /// Plays uploaded videos from YouTube once their recording is gone.
    relay: Arc<super::relay::Relay>,
    store: Arc<Store<Wry>>,
    recorder: Arc<RecorderStatus>,
    /// Match Stats history, to describe recordings made before game summaries existed.
    matches: Arc<MatchStatsStore>,
    champions: Arc<dyn ChampionResolverPort>,
    /// The League client, to learn which server the games were played on.
    lcu: Arc<dyn LcuApiPort>,
    /// Riot match data and Data Dragon files, kept so a game is fetched once.
    cache_dir: PathBuf,
    statics: tokio::sync::Mutex<HashMap<String, Arc<overlay::Static>>>,
    /// Whether the channel may upload videos over 15 minutes, and when that was asked.
    long_ok: Mutex<Option<(bool, Instant)>>,
    book: Mutex<UploadBook>,
    book_path: PathBuf,
    token: tokio::sync::Mutex<Option<(String, Instant)>>,
    signed_in: AtomicBool,
    signing_in: AtomicBool,
    sign_in_url: Mutex<Option<String>>,
    message: Mutex<Option<String>>,
    current: Mutex<Option<Progress>>,
    /// The next upload's edit, made while `current` uploads.
    preparing: Mutex<Option<Progress>>,
    preparing_path: Mutex<Option<String>>,
    /// Recordings edited before their LP change was known; their thumbnail is drawn again.
    early_edits: Mutex<std::collections::HashSet<String>>,
    cancel: Mutex<Option<String>>,
    running: AtomicBool,
    wake: Notify,
    /// Held while a recording is edited and replaced, so two never work on one file.
    editing: tokio::sync::Mutex<()>,
    local: Mutex<Vec<LocalEdit>>,
    /// A game runs, says the League client, recorded or not.
    in_game: AtomicBool,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

impl YouTubeService {
    pub fn new(
        app_data: &Path,
        store: Arc<Store<Wry>>,
        recorder: Arc<RecorderStatus>,
        matches: Arc<MatchStatsStore>,
        champions: Arc<dyn ChampionResolverPort>,
        lcu: Arc<dyn LcuApiPort>,
    ) -> Arc<Self> {
        let book_path = app_data.join("youtube-uploads.json");
        let mut book = UploadBook::load(&book_path).unwrap_or_else(|e| {
            log::error!("youtube: {e:#}; starting with an empty upload list");
            UploadBook::default()
        });
        book.set_channel(
            store
                .get(CHANNEL_KEY)
                .and_then(|c| c.get("id").and_then(Value::as_str).map(str::to_string)),
        );
        let signed_in = match vault::refresh_token() {
            Ok(t) => t.is_some(),
            Err(e) => {
                log::error!("youtube: {e:#}");
                false
            }
        };
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .build()
            .expect("http client");
        Arc::new(Self {
            relay: super::relay::Relay::new(
                Arc::new(super::stream::YtDlp::new(
                    &app_data.join("tools"),
                    http.clone(),
                )),
                http.clone(),
            ),
            http,
            store,
            recorder,
            matches,
            champions,
            lcu,
            cache_dir: app_data.join("youtube-cache"),
            statics: tokio::sync::Mutex::new(HashMap::new()),
            long_ok: Mutex::new(None),
            book: Mutex::new(book),
            book_path,
            token: tokio::sync::Mutex::new(None),
            signed_in: AtomicBool::new(signed_in),
            signing_in: AtomicBool::new(false),
            sign_in_url: Mutex::new(None),
            message: Mutex::new(None),
            current: Mutex::new(None),
            preparing: Mutex::new(None),
            preparing_path: Mutex::new(None),
            early_edits: Mutex::new(Default::default()),
            cancel: Mutex::new(None),
            running: AtomicBool::new(false),
            wake: Notify::new(),
            editing: tokio::sync::Mutex::new(()),
            local: Mutex::new(Vec::new()),
            in_game: AtomicBool::new(false),
        })
    }

    /// Settings straight from the store, so they hold whether or not the feature is on.
    pub fn config(&self) -> YouTubeConfig {
        let mut map = serde_json::Map::new();
        for (k, v) in self.store.entries() {
            if let Some(key) = k.strip_prefix(SETTINGS_PREFIX) {
                map.insert(key.to_string(), v);
            }
        }
        let mut c = YouTubeConfig::default();
        c.apply(&Value::Object(map));
        c
    }

    pub fn wake(&self) {
        self.wake.notify_one();
    }

    fn set_message(&self, m: Option<String>) {
        *self.message.lock_or_recover() = m;
    }

    fn save_book(&self, book: &UploadBook) {
        if let Err(e) = book.save(&self.book_path) {
            log::error!("youtube: {e:#}");
        }
    }

    fn edit_book<T>(&self, f: impl FnOnce(&mut UploadBook) -> T) -> T {
        let mut book = self.book.lock_or_recover();
        let out = f(&mut book);
        self.save_book(&book);
        out
    }

    /// Where the recorder writes, from its settings.
    pub fn recorder_folder(&self) -> PathBuf {
        self.store
            .get("feature.Recorder.folder")
            .and_then(|v| {
                v.as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
            })
            .unwrap_or_else(default_folder)
    }

    fn edited_files(&self) -> serde_json::Map<String, Value> {
        match self.store.get(EDITED_KEY) {
            Some(Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        }
    }

    fn remember_edited(&self, path: &str, mark: Option<EditMark>) {
        let mut m = self.edited_files();
        let key = path_key(path);
        match mark {
            Some(mark) => {
                if m.contains_key(&key) {
                    return;
                }
                m.insert(key, json!(mark));
            }
            None => {
                if m.remove(&key).is_none() {
                    return;
                }
            }
        }
        self.store.set(EDITED_KEY, Value::Object(m));
    }

    /// A game is played or recorded, and uploads are not to run beside it.
    fn waits_for_game(&self) -> bool {
        let in_game = self.in_game.load(Ordering::SeqCst);
        retry::waits(self.recorder.busy(), in_game, self.config().while_playing)
    }

    /// Without a League client there is no game.
    async fn look_for_game(&self) {
        let phase = self.lcu.get("/lol-gameflow/v1/gameflow-phase");
        let phase = tokio::time::timeout(Duration::from_secs(2), phase).await;
        let on = matches!(phase, Ok(Ok(p)) if in_game(p.as_str().unwrap_or("")));
        self.in_game.store(on, Ordering::SeqCst);
    }

    /// What the video list says about every upload that is not done.
    pub fn notes(&self) -> Vec<Note> {
        let u = self.uploader();
        let book = self.book.lock_or_recover();
        book.mine().filter_map(|e| retry::note(e, &u)).collect()
    }

    fn uploader(&self) -> Uploader {
        let mut u = Uploader {
            now: now(),
            running: self.running.load(Ordering::SeqCst),
            signed_in: self.signed_in.load(Ordering::SeqCst),
            game: self.waits_for_game(),
            at_work: Vec::new(),
        };
        for slot in [&self.current, &self.preparing] {
            if let Some(p) = slot.lock_or_recover().clone() {
                let percent = p.sent * 100 / p.total.max(1);
                u.at_work.push((p.path, p.stage, percent));
            }
        }
        u
    }

    /// A line in the uploads' log, beside the upload book.
    fn note_down(&self, path: &str, what: &str, why: &str) {
        let attempt = (self.book.lock_or_recover().get(path)).map_or(0, |e| e.attempts + 1);
        let file = self.book_path.with_extension("log");
        retry::log(&file, Path::new(path), attempt, what, why);
    }

    pub fn status(&self) -> YouTubeStatus {
        let cfg = self.config();
        let channel = self.store.get(CHANNEL_KEY).unwrap_or(Value::Null);
        let str_at = |k: &str| channel.get(k).and_then(Value::as_str).map(str::to_string);
        let queued = self
            .book
            .lock_or_recover()
            .mine()
            .filter(|e| {
                matches!(
                    e.state,
                    UploadState::Queued | UploadState::Processing | UploadState::Uploading
                )
            })
            .count();
        YouTubeStatus {
            client_id: cfg.client_id,
            has_client_secret: vault::client_secret().ok().flatten().is_some(),
            has_riot_key: vault::riot_api_key().ok().flatten().is_some(),
            riot_key_saved_at: self.store.get(RIOT_KEY_SAVED).and_then(|v| v.as_i64()),
            signed_in: self.signed_in.load(Ordering::SeqCst),
            channel_title: str_at("title"),
            channel_id: str_at("id"),
            signing_in: self.signing_in.load(Ordering::SeqCst),
            sign_in_url: self.sign_in_url.lock_or_recover().clone(),
            message: self.message.lock_or_recover().clone(),
            privacy: cfg.privacy,
            auto_upload: cfg.auto_upload,
            running: self.running.load(Ordering::SeqCst),
            paused_for_game: self.waits_for_game(),
            queued,
            current: self.current.lock_or_recover().clone(),
            preparing: self.preparing.lock_or_recover().clone(),
        }
    }

    pub fn set_client_secret(&self, secret: &str) -> Result<()> {
        vault::set_client_secret(secret.trim())
    }

    /// Check a Riot API key against Riot's status endpoint, then keep it in the credential
    /// store. An empty key removes the saved one.
    /// Returns how many uploads and edits that were stopped by Riot start again with it.
    pub async fn set_riot_key(&self, key: &str) -> Result<usize> {
        let key = key.trim();
        if key.is_empty() {
            vault::set_riot_api_key("")?;
            self.store.delete(RIOT_KEY_SAVED);
            return Ok(0);
        }
        let r = self
            .http
            .get("https://euw1.api.riotgames.com/lol/status/v4/platform-data")
            .header("X-Riot-Token", key)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| anyhow!("reaching Riot's API: {e}"))?;
        match r.status().as_u16() {
            200..=299 => {}
            401 | 403 => bail!("Riot did not accept that key (expired or mistyped?)"),
            s => bail!("Riot's API answered {s}; try again in a moment"),
        }
        vault::set_riot_api_key(key)?;
        self.store.set(RIOT_KEY_SAVED, json!(now()));
        Ok(self.retry_riot())
    }

    /// Starts again, now, every upload and on-disk edit that is waiting or failed because of
    /// Riot's API.
    fn retry_riot(&self) -> usize {
        let uploads = self.edit_book(|b| b.retry_riot());
        let mut edits = 0;
        for l in self.local.lock_or_recover().iter_mut() {
            if matches!(l.state, LocalEditState::Queued | LocalEditState::Failed)
                && l.message.as_deref().is_some_and(is_riot_message)
            {
                l.state = LocalEditState::Queued;
                l.retry_after = None;
                edits += 1;
            }
        }
        if uploads + edits > 0 {
            log::info!("youtube: new Riot key; retrying {uploads} uploads and {edits} edits");
            self.wake();
        }
        uploads + edits
    }

    // ---- sign-in ----

    pub async fn sign_in(&self) -> Result<String> {
        if self.signing_in.swap(true, Ordering::SeqCst) {
            bail!("a sign-in is already waiting in the browser");
        }
        let result = self.sign_in_inner().await;
        self.signing_in.store(false, Ordering::SeqCst);
        *self.sign_in_url.lock_or_recover() = None;
        match &result {
            Ok(title) => {
                self.set_message(None);
                log::info!("youtube: signed in as {title}");
                self.wake();
            }
            Err(e) => self.set_message(Some(format!("{e:#}"))),
        }
        result
    }

    async fn sign_in_inner(&self) -> Result<String> {
        let cfg = self.config();
        if cfg.client_id.is_empty() {
            bail!("enter your OAuth client ID first");
        }
        let secret = vault::client_secret()?
            .ok_or_else(|| anyhow!("enter your OAuth client secret first"))?;

        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
        let pkce = oauth::Pkce::new();
        let state = oauth::random_string(32);
        let url = oauth::auth_url(&cfg.client_id, &redirect, &pkce.challenge, &state);
        *self.sign_in_url.lock_or_recover() = Some(url.clone());
        if let Err(e) = tauri_plugin_opener::open_url(&url, None::<&str>) {
            log::warn!("youtube: could not open the browser: {e}");
        }

        let code = oauth::wait_for_code(listener, &state, SIGN_IN_TIMEOUT).await?;
        let tokens = oauth::exchange_code(
            &self.http,
            &cfg.client_id,
            &secret,
            &code,
            &pkce.verifier,
            &redirect,
        )
        .await?;
        let refresh = tokens.refresh_token.clone().ok_or_else(|| {
            anyhow!("Google sent no refresh token; remove overseer at myaccount.google.com/permissions and sign in again")
        })?;
        vault::set_refresh_token(&refresh)?;
        self.signed_in.store(true, Ordering::SeqCst);
        *self.token.lock().await = Some((
            tokens.access_token.clone(),
            Instant::now()
                + Duration::from_secs(tokens.expires_in.unwrap_or(3600).max(120) as u64 - 60),
        ));

        let (id, title) = upload::my_channel(&self.http, &tokens.access_token).await?;
        self.store
            .set(CHANNEL_KEY, json!({ "id": id, "title": title }));
        self.edit_book(|b| b.set_channel(Some(id)));
        self.settle_legacy().await;
        Ok(title)
    }

    pub async fn sign_out(&self) -> Result<()> {
        if let Ok(Some(t)) = vault::refresh_token() {
            oauth::revoke(&self.http, &t).await;
        }
        vault::clear_refresh_token()?;
        *self.token.lock().await = None;
        self.signed_in.store(false, Ordering::SeqCst);
        self.store.delete(CHANNEL_KEY);
        self.edit_book(|b| b.set_channel(None));
        self.set_message(None);
        Ok(())
    }

    /// Uploads from before overseer recorded channels: ask YouTube which channel each video is
    /// on. Needs a sign-in; tried again on the next start if it fails.
    async fn settle_legacy(&self) {
        let ids = self.book.lock_or_recover().legacy_ids();
        if ids.is_empty() || !self.signed_in.load(Ordering::SeqCst) {
            return;
        }
        let owners = match self.access_token().await {
            Ok(token) => upload::video_channels(&self.http, &token, &ids).await,
            Err(e) => Err(e),
        };
        match owners {
            Ok(owners) => {
                let n = self.edit_book(|b| b.assign_legacy(&owners));
                log::info!("youtube: worked out the channel of {n} earlier uploads ({} on a channel this sign-in sees)", owners.len());
            }
            Err(e) => log::warn!("youtube: could not check the channel of earlier uploads: {e:#}"),
        }
    }

    /// Ask YouTube about uploaded videos: the ones not confirmed yet, or with `all` every one
    /// (a confirmed video can be deleted later). Ones it removed or rejected fail, with the
    /// reason, so they can be retried. Returns how many were found gone.
    pub async fn check_uploads(&self, all: bool) -> Result<usize> {
        let ids = {
            let book = self.book.lock_or_recover();
            if all {
                book.uploaded_ids()
            } else {
                book.unchecked_ids()
            }
        };
        if ids.is_empty() {
            return Ok(0);
        }
        let checks = match self.access_token().await {
            Ok(token) => upload::video_checks(&self.http, &token, &ids).await,
            Err(e) => Err(e),
        };
        let checks = checks.map_err(|e| anyhow!("checking uploaded videos: {e:#}"))?;
        let gone = self.edit_book(|b| b.apply_checks(&checks));
        if gone > 0 {
            log::warn!("youtube: {gone} uploaded video(s) were removed or rejected by YouTube");
            // a "too long" rejection means the channel cannot take long videos: ask again
            *self.long_ok.lock_or_recover() = None;
        }
        Ok(gone)
    }

    /// Whether the channel may upload videos over 15 minutes; asked at most every 10 minutes.
    /// Assumed yes when YouTube cannot be asked, so a hiccup does not hold uploads back.
    async fn long_uploads_ok(&self) -> bool {
        if let Some((ok, at)) = *self.long_ok.lock_or_recover() {
            if at.elapsed() < Duration::from_secs(600) {
                return ok;
            }
        }
        let ok = match self.access_token().await {
            Ok(token) => upload::long_uploads_allowed(&self.http, &token).await,
            Err(e) => Err(e),
        };
        let ok = ok.unwrap_or_else(|e| {
            log::warn!("youtube: checking whether the channel may upload long videos: {e:#}");
            true
        });
        *self.long_ok.lock_or_recover() = Some((ok, Instant::now()));
        ok
    }

    async fn access_token(&self) -> Result<String> {
        let mut cached = self.token.lock().await;
        if let Some((t, until)) = cached.as_ref() {
            if Instant::now() < *until {
                return Ok(t.clone());
            }
        }
        let cfg = self.config();
        let refresh =
            vault::refresh_token()?.ok_or_else(|| SignedOut("not signed in to YouTube".into()))?;
        let secret =
            vault::client_secret()?.ok_or_else(|| anyhow!("the OAuth client secret is missing"))?;
        match oauth::refresh(&self.http, &cfg.client_id, &secret, &refresh).await {
            Ok(tokens) => {
                let ttl = tokens.expires_in.unwrap_or(3600).max(120) as u64 - 60;
                *cached = Some((
                    tokens.access_token.clone(),
                    Instant::now() + Duration::from_secs(ttl),
                ));
                Ok(tokens.access_token)
            }
            Err(e) => {
                if e.downcast_ref::<SignedOut>().is_some() {
                    let _ = vault::clear_refresh_token();
                    self.signed_in.store(false, Ordering::SeqCst);
                    self.set_message(Some(e.to_string()));
                }
                Err(e)
            }
        }
    }

    async fn forget_token(&self) {
        *self.token.lock().await = None;
    }

    // ---- the queue ----

    pub fn enqueue(&self, path: &str) -> Result<Enqueued> {
        let p = Path::new(path);
        let meta = std::fs::metadata(p).map_err(|e| anyhow!("{path}: {e}"))?;
        if !meta.is_file() {
            bail!("{path} is not a file");
        }
        if self
            .recorder
            .get()
            .current_file
            .as_deref()
            .is_some_and(|c| same_path(c, path))
        {
            bail!("that game is still being recorded");
        }
        let privacy = self.config().privacy;
        let out = self.edit_book(|b| b.enqueue(path, meta.len(), &privacy, now()));
        self.wake();
        Ok(out)
    }

    /// Open a recording in the default video player. Only MP4 files the uploader knows of
    /// (in the recorder's folder, or in its upload list) are opened.
    /// Puts a finished review on the recording's YouTube video: into the description of the
    /// uploaded video now, or kept for the description when it is uploaded.
    pub async fn add_review(&self, path: &str, note: ReviewNote) -> ReviewOnVideo {
        let Some(entry) = self.edit_book(|b| {
            let e = b.entries.iter_mut().find(|e| same_path(&e.path, path))?;
            e.review = Some(note.clone());
            Some(e.clone())
        }) else {
            return ReviewOnVideo::NotQueued;
        };
        let Some(id) = entry.video_id.clone() else {
            return ReviewOnVideo::AtUpload;
        };
        // where the uploaded video's game clock starts: kept at upload, else worked out the way
        // the upload did (an edited copy is the recording with its start cut)
        let game_start_s = match entry.game_start_s {
            Some(s) => Some(s),
            None => {
                let p = PathBuf::from(path);
                let info = tokio::task::spawn_blocking(move || describe_recording(&p))
                    .await
                    .ok();
                match &entry.edit {
                    Some(e) if !e.in_place => e.game_start.map(|g| g - e.cut),
                    _ => info.and_then(|i| i.game_start_s),
                }
            }
        };
        let block = metadata::review_block(&note, game_start_s);
        let token = match self.access_token().await {
            Ok(t) => t,
            Err(e) => return ReviewOnVideo::Failed(format!("{e:#}")),
        };
        match upload::update_description(&self.http, &token, &id, |d| {
            metadata::with_review(d, &block)
        })
        .await
        {
            Ok(()) => {
                log::info!("youtube: review added to {}", video_url(&id));
                ReviewOnVideo::Updated(video_url(&id))
            }
            Err(SnippetError::Scope) => ReviewOnVideo::SignInAgain,
            Err(e) => {
                log::warn!("youtube: adding the review to {id}: {e}");
                ReviewOnVideo::Failed(e.to_string())
            }
        }
    }

    /// What the player plays for a recording: the file, or once it is gone the uploaded video,
    /// streamed from YouTube.
    pub async fn source(&self, path: &str) -> Result<VideoSource> {
        if Path::new(path).is_file() {
            return Ok(VideoSource::File);
        }
        let entry = self
            .book
            .lock_or_recover()
            .get(path)
            .cloned()
            .ok_or_else(|| anyhow!("{path} is gone and was not uploaded"))?;
        let id = entry
            .video_id
            .clone()
            .ok_or_else(|| anyhow!("{path} is gone and its upload did not finish"))?;
        // yt-dlp first (it finds out now if the video can't be played), then the relay's
        // addresses, which fetch from the links in chunks YouTube accepts
        let found = self.relay.links(&id).await?;
        let links = super::stream::StreamLinks {
            video: self.relay.url(&id, false).await?,
            audio: match found.audio {
                Some(_) => Some(self.relay.url(&id, true).await?),
                None => None,
            },
            height: found.height,
        };
        // an edited copy went up: the loading screen cut off its start
        let shift = entry
            .edit
            .as_ref()
            .filter(|e| !e.in_place)
            .map_or(0.0, |e| e.cut);
        Ok(VideoSource::YouTube { links, shift })
    }

    pub fn play(&self, path: &str) -> Result<()> {
        let p = self.check_recording(path)?;
        tauri_plugin_opener::open_path(p, None::<&str>).map_err(|e| anyhow!("opening {path}: {e}"))
    }

    /// `path` is an existing recording: an MP4 in the recordings folder, or one in the upload
    /// book. What may be played, in the app or outside it.
    pub fn check_recording<'a>(&self, path: &'a str) -> Result<&'a Path> {
        let p = Path::new(path);
        let is_mp4 = p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("mp4"));
        let in_folder = p.parent().is_some_and(|d| {
            same_path(
                &d.display().to_string(),
                &self.recorder_folder().display().to_string(),
            )
        });
        let known = self.book.lock_or_recover().get(path).is_some();
        if !is_mp4 || !(in_folder || known) {
            bail!("not a recording: {path}");
        }
        if !p.is_file() {
            bail!("{path} no longer exists");
        }
        Ok(p)
    }

    /// Which uploaded recordings can be deleted from disk, checked against YouTube.
    pub async fn cleanup_plan(&self) -> Result<CleanupPlan> {
        let entries: Vec<UploadEntry> = self.book.lock_or_recover().mine().cloned().collect();
        let ids: Vec<String> = entries
            .iter()
            .filter(|e| e.state == UploadState::Done && Path::new(&e.path).is_file())
            .filter_map(|e| e.video_id.clone())
            .collect();
        if ids.is_empty() {
            return Ok(CleanupPlan::default());
        }
        let token = self.access_token().await?;
        let statuses = upload::video_statuses(&self.http, &token, &ids)
            .await
            .map_err(|e| anyhow!("asking YouTube about the uploaded videos: {e}"))?;
        Ok(cleanup::plan(&entries, &statuses, |p| {
            std::fs::metadata(p)
                .ok()
                .filter(|m| m.is_file())
                .map(|m| m.len())
        }))
    }

    /// Delete the given recordings (and their summary and chapter files) from disk, if YouTube
    /// still reports them as processed. Returns how many were deleted, the bytes freed and
    /// any problems.
    pub async fn cleanup(&self, paths: &[String]) -> Result<CleanupDone> {
        let plan = self.cleanup_plan().await?;
        let mut done = CleanupDone::default();
        for item in plan
            .delete
            .iter()
            .filter(|i| paths.iter().any(|p| same_path(p, &i.path)))
        {
            let mut ok = true;
            for f in cleanup::files_of(Path::new(&item.path)) {
                if f.exists() {
                    if let Err(e) = std::fs::remove_file(&f) {
                        done.errors.push(format!("{}: {e}", f.display()));
                        ok = false;
                    }
                }
            }
            if ok {
                log::info!("youtube: deleted {} (on YouTube)", item.path);
                self.remember_edited(&item.path, None);
                done.deleted += 1;
                done.bytes += item.size;
            }
        }
        Ok(done)
    }

    /// Why a newly saved game isn't queued on its own: with "ranked only", a game known not to
    /// be ranked (an unknown queue is not held back). None to queue it.
    async fn auto_skip(&self, file: &str) -> Option<&'static str> {
        let p = PathBuf::from(file);
        let mut info = tokio::task::spawn_blocking(move || describe_recording(&p))
            .await
            .unwrap_or_default();
        // remakes are queued: whether one is uploaded waits for its LP change (see `prepare`)
        self.enrich(&mut info, &self.history(), &mut HashMap::new())
            .await;
        if self.config().ranked_only && enrich::is_ranked(&info) == Some(false) {
            return Some("not a ranked game");
        }
        None
    }

    /// Upload a finished video again as a new video, with the current privacy setting.
    pub fn reupload(&self, path: &str) -> bool {
        let privacy = self.config().privacy;
        let ok = self.edit_book(|b| b.reupload(path, &privacy));
        self.wake();
        ok
    }

    pub fn retry(&self, path: &str, anyway: bool) -> bool {
        let ok = self.edit_book(|b| b.retry(path, anyway));
        self.wake();
        ok
    }

    pub fn retry_all(&self) -> usize {
        let n = self.edit_book(|b| b.retry_all());
        self.wake();
        n
    }

    /// Take an upload off the queue; one in progress stops after its current chunk.
    pub fn remove(&self, path: &str) -> bool {
        let uploading =
            self.book.lock_or_recover().get(path).is_some_and(|e| {
                matches!(e.state, UploadState::Uploading | UploadState::Processing)
            });
        if uploading {
            *self.cancel.lock_or_recover() = Some(path.to_string());
            return true;
        }
        let edited = self
            .book
            .lock_or_recover()
            .get(path)
            .and_then(|e| e.edit.clone());
        let removed = self.edit_book(|b| b.remove(path));
        if removed {
            if let Some(e) = edited {
                remove_edited(&e);
            }
        }
        removed
    }

    pub async fn recordings(&self) -> Vec<RecordingRow> {
        let folder = self.recorder_folder();
        let recording = self.recorder.get().current_file;
        let mut files: Vec<(PathBuf, std::fs::Metadata)> = std::fs::read_dir(&folder)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| {
                        let name = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("")
                            .to_lowercase();
                        name.ends_with(".mp4") && !name.ends_with(".tmp.mp4")
                    })
                    .filter_map(|p| std::fs::metadata(&p).ok().map(|m| (p, m)))
                    .collect()
            })
            .unwrap_or_default();
        files.sort_by_key(|(_, m)| std::cmp::Reverse(m.modified().ok()));
        files.truncate(200);

        let book = self.book.lock_or_recover().clone();
        let uploader = self.uploader();
        let edited_files = self.edited_files();
        let cfg = self.config();
        let local = self.local.lock_or_recover().clone();
        let history = self.history();
        let mut names = HashMap::new();
        let mut rows: Vec<RecordingRow> = Vec::with_capacity(files.len());
        for (p, m) in files {
            let path = p.display().to_string();
            let summary = game_info::read(&p);
            let upload = book.get(&path).cloned();
            let mut info = summary.clone().unwrap_or_else(|| info_from_name(&p));
            self.enrich(&mut info, &history, &mut names).await;
            if info.game_id.is_none() {
                let said = self.store.get(crate::application::replay_viewer::VIDEOS);
                info.game_id = said.and_then(|v| v.get(&path)?.as_i64());
            }
            info.alt_account = cfg.alt_account(info.account.as_deref());
            let title = upload
                .as_ref()
                .and_then(|u| u.title.clone())
                .unwrap_or_else(|| metadata::title(&info));
            let ranked = enrich::is_ranked(&info);
            let edited = summary.as_ref().is_some_and(|s| s.edited.is_some())
                || edited_files.contains_key(&path_key(&path))
                || upload
                    .as_ref()
                    .and_then(|u| u.edit.as_ref())
                    .is_some_and(|e| e.in_place);
            let local_edit = local.iter().find(|l| same_path(&l.path, &path)).cloned();
            rows.push(RecordingRow {
                name: p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string(),
                exists: true,
                size: m.len(),
                modified: m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0),
                title,
                has_summary: summary.is_some(),
                recording: recording.as_deref().is_some_and(|c| same_path(c, &path)),
                url: upload.as_ref().and_then(UploadEntry::url),
                note: upload.as_ref().and_then(|e| retry::note(e, &uploader)),
                upload,
                path,
                ranked,
                edited,
                local_edit,
                info,
            });
        }
        // a video without details is not a game's when another has them: the recorder died in that
        // game, and could not finish this one
        let known: Vec<i64> = (rows.iter())
            .filter(|r| r.has_summary)
            .filter_map(|r| r.info.game_id)
            .collect();
        for r in rows.iter_mut().filter(|r| !r.has_summary) {
            r.info.game_id.take_if(|id| known.contains(id));
        }
        // uploads whose file has since moved or been deleted
        let mine: Vec<&UploadEntry> = book.mine().collect();
        for e in mine.into_iter().rev() {
            if !rows.iter().any(|r| same_path(&r.path, &e.path)) {
                let p = Path::new(&e.path);
                rows.push(RecordingRow {
                    path: e.path.clone(),
                    name: p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_string(),
                    exists: p.exists(),
                    size: e.size,
                    modified: e.finished_at.unwrap_or(e.queued_at),
                    title: e.title.clone().unwrap_or_default(),
                    has_summary: game_info::read(p).is_some(),
                    recording: false,
                    url: e.url(),
                    note: retry::note(e, &uploader),
                    upload: Some(e.clone()),
                    ranked: None,
                    edited: false,
                    local_edit: None,
                    // the summary stays when "Free up space" deletes the video
                    info: game_info::read(p).unwrap_or_else(|| info_from_name(p)),
                });
            }
        }
        rows
    }

    /// Write the game details (summary and chapters) of a recording that has none, from the
    /// League client's match history: the game is found by the recording's start time, and the
    /// game start in the video from the edit's mark or the loading screen's end. Returns how
    /// many chapters it has.
    pub async fn rebuild_details(&self, path: &str) -> Result<usize> {
        use crate::application::features::recorder::chapters::{self, Roster};
        use crate::application::features::recorder::rebuild;
        use crate::domain::match_timeline::positions_from_timeline;

        let video = PathBuf::from(path);
        if !video.exists() {
            bail!("the video is not on disk");
        }
        if game_info::read(&video).is_some() {
            bail!("this recording already has its game details");
        }
        let guess = info_from_name(&video);
        let start = enrich::started_ms(&guess)
            .ok_or_else(|| anyhow!("the file name does not say when the game was recorded"))?;
        let history = self.history();
        let mut names = HashMap::new();
        let mut found = None;
        for rec in enrich::candidates(&history, start) {
            let mine = self.champion_name(rec.me.champion_id, &mut names).await;
            if guess.champion.is_empty()
                || mine
                    .as_deref()
                    .is_some_and(|m| enrich::same_champion(m, &guess.champion))
            {
                found = Some(rec.clone());
                break;
            }
        }
        let rec = found.ok_or_else(|| {
            anyhow!("Match Stats has no game of yours that started when this was recorded")
        })?;

        let client = |what: &str| {
            format!(
                "open the League client: it has the game's {what} ({})",
                rec.game_id
            )
        };
        let game = self
            .lcu
            .get(&format!("/lol-match-history/v1/games/{}", rec.game_id))
            .await
            .with_context(|| client("players"))?;
        let timeline = self
            .lcu
            .get(&format!(
                "/lol-match-history/v1/game-timelines/{}",
                rec.game_id
            ))
            .await
            .with_context(|| client("timeline"))?;
        let ids: Vec<i64> = game["participants"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["championId"].as_i64())
            .collect();
        let mut champion_names = HashMap::new();
        for id in ids {
            if let Some(n) = self.champion_name(id, &mut names).await {
                champion_names.insert(id, n);
            }
        }
        let positions = positions_from_timeline(&game, &timeline);
        let shape = rebuild::live_shape(
            &game,
            &timeline,
            rec.me.champion_id,
            &champion_names,
            &positions,
        )
        .ok_or_else(|| anyhow!("you are not in game {}", rec.game_id))?;

        // the game time at the start of the video
        let probe_path = video.clone();
        let (info, keyframes) = tokio::task::spawn_blocking(move || -> Result<_> {
            let info = edit::probe(&probe_path)?;
            let kf = if info.edited.is_some() {
                Vec::new()
            } else {
                edit::keyframes(&probe_path, &AtomicBool::new(false))?
            };
            Ok((info, kf))
        })
        .await??;
        let offset = match &info.edited {
            // edited in place: the video starts at the cut
            Some(m) => m.cut - m.game_start.unwrap_or(m.cut),
            None => -edit::scene_keyframe(&keyframes, None).ok_or_else(|| {
                anyhow!("could not find where the loading screen ends in the video")
            })?,
        };

        let roster = Roster::new(&shape.active_name, &shape.players);
        let chapters = chapters::build(
            &shape.events,
            &roster,
            offset,
            info.duration,
            chapters::LEAD_SECS,
        );
        let mut details = game_info::build(
            &shape.active_name,
            &shape.players,
            &shape.events,
            &chapters,
            &guess.started_at,
            info.duration,
        );
        details.game_start_s = Some(-offset);
        details.queue_id = Some(rec.queue_id);
        details.edited = info.edited;
        game_info::write(&video, &details)?;
        log::info!(
            "youtube: rebuilt the details of {} from game {} ({} chapters, game start {:.1} s)",
            video.display(),
            rec.game_id,
            chapters.len(),
            -offset
        );
        Ok(chapters.len())
    }

    fn history(&self) -> Vec<MatchRecord> {
        self.matches.list().unwrap_or_else(|e| {
            log::warn!("youtube: reading match stats: {e:#}");
            Vec::new()
        })
    }

    async fn champion_name(
        &self,
        id: i64,
        names: &mut HashMap<i64, Option<String>>,
    ) -> Option<String> {
        if let Some(n) = names.get(&id) {
            return n.clone();
        }
        let n = match i32::try_from(id) {
            Ok(i) if i > 0 => self.champions.resolve_name(i).await,
            _ => None,
        };
        names.insert(id, n.clone());
        n
    }

    /// Fill in result, KDA, lane opponent and LP change from Match Stats where the recording
    /// lacks them. Returns whether the matching game was found, and if so whether its LP change
    /// is still to come.
    async fn enrich(
        &self,
        info: &mut GameInfo,
        history: &[MatchRecord],
        names: &mut HashMap<i64, Option<String>>,
    ) -> Lookup {
        let Some(start) = enrich::started_ms(info) else {
            return Lookup::NotFound;
        };
        for rec in enrich::candidates(history, start) {
            let mine = self.champion_name(rec.me.champion_id, names).await;
            if let (Some(m), false) = (&mine, info.champion.is_empty()) {
                if !enrich::same_champion(m, &info.champion) {
                    continue;
                }
            }
            let opponent = match &rec.opponent {
                Some(o) => self.champion_name(o.champion_id, names).await,
                None => None,
            };
            enrich::apply(info, rec, mine.as_deref(), opponent.as_deref());
            return Lookup::Found {
                lp_pending: enrich::lp_pending(rec),
                game_id: rec.game_id,
                champion_id: rec.me.champion_id,
                duration_s: rec.duration_s as f64,
            };
        }
        Lookup::NotFound
    }

    // ---- the worker ----

    pub async fn run(self: Arc<Self>, stop: Arc<AtomicBool>) {
        self.running.store(true, Ordering::SeqCst);
        log::info!("youtube: uploader started");
        let mut seen = self.recorder.get().last_file;
        self.sweep_edit_dir();
        self.settle_legacy().await;
        let mut last_check: Option<Instant> = None;

        while !stop.load(Ordering::SeqCst) {
            // a newly saved game: `last_file` only changes when a recording was saved
            let last = self.recorder.get().last_file;
            if last != seen {
                seen = last.clone();
                if let (true, Some(file)) = (self.config().auto_upload, last) {
                    if let Some(why) = self.auto_skip(&file).await {
                        log::info!("youtube: not queued {file}: {why}");
                    } else {
                        match self.enqueue(&file) {
                            Ok(r) => log::info!("youtube: {file}: {r:?}"),
                            Err(e) => log::warn!("youtube: not queued {file}: {e:#}"),
                        }
                    }
                }
            }

            // what YouTube made of finished uploads: every 2 minutes while some are unconfirmed.
            // Confirmed ones are only asked about again from the Check YouTube button.
            if self.signed_in.load(Ordering::SeqCst)
                && last_check.is_none_or(|t| t.elapsed() > Duration::from_secs(120))
            {
                last_check = Some(Instant::now());
                if let Err(e) = self.check_uploads(false).await {
                    log::warn!("youtube: {e:#}");
                }
            }

            self.look_for_game().await;
            let ready = self.signed_in.load(Ordering::SeqCst) && !self.waits_for_game();
            let next = if ready {
                self.book
                    .lock_or_recover()
                    .next_ready(now())
                    .map(|e| e.path.clone())
            } else {
                None
            };
            if let Some(path) = next {
                let done = AtomicBool::new(false);
                tokio::join!(
                    async {
                        self.upload_one(&path, &stop).await;
                        done.store(true, Ordering::SeqCst);
                    },
                    self.prepare_next(&path, &done),
                    async {
                        while !done.load(Ordering::SeqCst) {
                            tokio::time::sleep(Duration::from_secs(1)).await;
                            self.look_for_game().await;
                        }
                    }
                );
                *self.current.lock_or_recover() = None;
                continue;
            }

            // recordings to edit on disk only (the Edit button), between uploads
            if !self.waits_for_game() {
                if let Some(path) = self.next_local(now()) {
                    self.edit_local_one(&path).await;
                    *self.current.lock_or_recover() = None;
                    continue;
                }
            }

            tokio::select! {
                _ = self.wake.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(3)) => {}
            }
        }
        self.running.store(false, Ordering::SeqCst);
        log::info!("youtube: uploader stopped");
    }

    /// Everything before the upload itself: describe the recording, wait for Match Stats, make
    /// the edited video. None: not to be uploaded now (waiting, failed; the book says which).
    async fn prepare(&self, path: &str) -> Option<(UploadEntry, GameInfo, PathBuf)> {
        let file = PathBuf::from(path);
        let entry = self.book.lock_or_recover().get(path).cloned()?;
        if self.settled(path, &entry).await {
            return None;
        }
        let entry = self.book.lock_or_recover().get(path).cloned()?;
        let unfit = match std::fs::File::open(&file).and_then(|mut f| retry::playable(&mut f)) {
            Ok(true) => None,
            Ok(false) => Some("the video file has no index: it was not finished".to_string()),
            Err(e) => Some(format!("cannot read the file: {e}")),
        };
        if let Some(m) = unfit {
            self.stopped(path, UploadError::Fatal(m));
            return None;
        }
        // already replaced by its edited version? (also brings its summary onto that timeline)
        let f = file.clone();
        let mark = tokio::task::spawn_blocking(move || edit_mark(&f))
            .await
            .ok()
            .flatten();
        let f = file.clone();
        let mut info = match tokio::task::spawn_blocking(move || describe_recording(&f)).await {
            Ok(info) => info,
            Err(e) => {
                self.edit_book(|b| b.fail(path, &format!("describing the recording: {e}")));
                return None;
            }
        };
        let mut names = HashMap::new();
        let lookup = self.enrich(&mut info, &self.history(), &mut names).await;
        info.alt_account = self.config().alt_account(info.account.as_deref());
        // Match Stats records a game a minute or two after it ends and its LP change a little
        // later; the title cannot change once the upload starts, so a fresh recording waits for
        // them (but not forever: Match Stats may be off).
        let age = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .unwrap_or(Duration::MAX);
        let waiting = match &lookup {
            Lookup::NotFound => true,
            Lookup::Found { lp_pending, .. } => *lp_pending,
        };
        if waiting && age < LP_WAIT && entry.bytes_sent == 0 && entry.session_uri.is_none() {
            // only the title and thumbnail need the LP change: edit the recording now, so it can
            // be reviewed edited right after the game, and draw the thumbnail again at upload
            if let Lookup::Found { game_id, .. } = lookup {
                if self.config().edit_video
                    && entry.edit.is_none()
                    && mark.is_none()
                    && self.game_data(game_id).await.is_ok()
                {
                    let in_place = self.config().edit_in_place();
                    let mut early = info.clone();
                    match self
                        .edited(path, &entry, &mut early, &lookup, None, in_place)
                        .await
                    {
                        Ok(Some(_)) => {
                            log::info!("youtube: edited {path} before its LP change is known");
                            self.early_edits.lock_or_recover().insert(path.to_string());
                        }
                        Ok(None) => {}
                        Err(EditWait::Later(m) | EditWait::Soon(m) | EditWait::Failed(m)) => {
                            log::info!("youtube: early edit of {path} not made: {m}")
                        }
                    }
                }
            }
            self.edit_book(|b| b.defer(path, "Waiting for the game's LP change", now() + 20));
            return None;
        }

        // A remake is only worth a video when it cost LP (you were the one who left).
        if info.result.as_deref() == Some("Remake") && info.lp_delta.unwrap_or(0) == 0 {
            log::info!("youtube: {path} is a remake that cost no LP: not uploaded");
            self.remove(path);
            return None;
        }

        // YouTube removes videos over 15 minutes from channels that are not verified, after the
        // upload has used the quota: hold them until the channel is verified
        let f = file.clone();
        let duration = tokio::task::spawn_blocking(move || edit::probe(&f).map(|v| v.duration))
            .await
            .ok()
            .and_then(|r| r.ok());
        let game_s = match lookup {
            Lookup::Found { duration_s, .. } => duration_s,
            Lookup::NotFound => 0.0,
        };
        let short = duration.and_then(|d| retry::too_short(d, game_s));
        if let Some(m) = short.filter(|_| !entry.short_ok) {
            self.stopped(path, UploadError::Fatal(m));
            return None;
        }
        if duration.is_some_and(|d| d > 15.0 * 60.0) && !self.long_uploads_ok().await {
            self.edit_book(|b| {
                b.defer(
                    path,
                    "Waiting for the channel to be verified: YouTube removes videos over 15 minutes until it is                      (youtube.com/verify).",
                    now() + 10 * 60,
                )
            });
            return None;
        }

        // the edited video (loading screen cut, panels): made once, either a copy kept until
        // uploaded or the recording itself, replaced
        let mut upload_file = file.clone();
        if self.config().edit_video || entry.edit.is_some() || mark.is_some() {
            let in_place = self.config().edit_in_place();
            match self
                .edited(path, &entry, &mut info, &lookup, mark, in_place)
                .await
            {
                Ok(Some(e)) => {
                    upload_file = PathBuf::from(&e.file);
                    // edited before the LP change was known: its thumbnail lacks it
                    if self.early_edits.lock_or_recover().remove(path) && e.thumb.is_some() {
                        let title = metadata::title(&info);
                        if let Some(thumb) = self.thumbnail_only(path, &info, &lookup, &title).await
                        {
                            self.edit_book(|b| {
                                if let Some(x) =
                                    b.entries.iter_mut().find(|x| same_path(&x.path, path))
                                {
                                    if let Some(ed) = x.edit.as_mut() {
                                        ed.thumb = Some(thumb.clone());
                                    }
                                }
                            });
                        }
                    }
                }
                Ok(None) => {}
                Err(EditWait::Later(m)) => {
                    let full = retry::reason(&m) == retry::Reason::DiskFull;
                    let wait = if full { 60 } else { 10 * 60 };
                    if entry.message.as_ref() != Some(&m) {
                        self.note_down(path, "waits", &m);
                    }
                    self.edit_book(|b| b.defer(path, &m, now() + wait));
                    return None;
                }
                Err(EditWait::Soon(m)) => {
                    self.edit_book(|b| b.defer(path, &m, now()));
                    return None;
                }
                Err(EditWait::Failed(m)) => {
                    log::warn!("youtube: editing {path}: {m}");
                    self.note_down(path, "failed", &format!("editing the video: {m}"));
                    self.edit_book(|b| {
                        b.retry_later(path, &format!("editing the video: {m}"), now())
                    });
                    return None;
                }
            }
        }
        Some((entry, info, upload_file))
    }

    /// What an earlier try left open is settled first, so that nothing goes up twice. True:
    /// there is nothing to upload now, as YouTube has it or that can't be told.
    async fn settled(&self, path: &str, entry: &UploadEntry) -> bool {
        let begun = entry.session_uri.is_some() && entry.bytes_sent > 0;
        if !begun && !entry.unsure && entry.was.is_none() {
            return false;
        }
        let mut found = self.find(path).await;
        if matches!(found, Err(UploadError::Auth(_))) {
            self.forget_token().await;
            found = self.find(path).await;
        }
        match found {
            Ok(None) => return false,
            Ok(Some(id)) => self.uploaded(path, &id).await,
            Err(e) => self.stopped(path, e),
        }
        true
    }

    /// The video an earlier try became. An error too when that can't be told.
    async fn find(&self, path: &str) -> Result<Option<String>, UploadError> {
        let entry = || self.book.lock_or_recover().get(path).cloned();
        let Some(e) = entry() else { return Ok(None) };
        let token = self.token().await?;
        if let Some(id) = e.was {
            let checks = upload::video_checks(&self.http, &token, std::slice::from_ref(&id))
                .await
                .map_err(|e| UploadError::Retry(format!("{e:#}")))?;
            if !matches!(checks.get(&id), Some(VideoCheck::Gone(_)) | None) {
                return Ok(Some(id));
            }
            self.edit_book(|b| b.really_gone(path));
        }
        if let Some(uri) = e.session_uri {
            match upload::query(&self.http, &token, &uri, e.size).await {
                Ok(Step::Done(id)) => return Ok(Some(id)),
                Ok(Step::Next(o)) => self.edit_book(|b| b.arrived(path, o)),
                Err(UploadError::SessionGone) => self.edit_book(|b| b.drop_session(path)),
                Err(e) => return Err(e),
            }
        }
        let Some(e) = entry().filter(|e| e.unsure) else {
            return Ok(None);
        };
        let mut list = upload::latest(&self.http, &token).await?;
        // another recording's: two of one game (the recorder died in it) have the same title
        let others: Vec<String> = (self.book.lock_or_recover().entries.iter())
            .filter(|o| o.path != e.path)
            .filter_map(|o| o.video_id.clone())
            .collect();
        list.retain(|(id, ..)| !others.contains(id));
        let since = e.opened_at.unwrap_or(e.queued_at);
        match retry::same_video(&list, e.title.as_deref().unwrap_or(""), since) {
            Some(id) => Ok(Some(id)),
            None => Err(UploadError::Fatal(retry::UNSURE.into())),
        }
    }

    /// Takes an upload off the queue if it was cancelled (✕) while its edit was being made.
    fn drop_if_cancelled(&self, path: &str) -> bool {
        let cancelled = {
            let mut c = self.cancel.lock_or_recover();
            let hit = c.as_deref().is_some_and(|p| same_path(p, path));
            if hit {
                *c = None;
            }
            hit
        };
        if cancelled {
            let edited = self
                .book
                .lock_or_recover()
                .get(path)
                .and_then(|e| e.edit.clone());
            self.edit_book(|b| {
                b.defer(path, "cancelled", now());
                b.remove(path);
            });
            if let Some(e) = edited {
                remove_edited(&e);
            }
        }
        cancelled
    }

    /// While `uploading` is being sent, makes the edited video for the next upload in the queue,
    /// so it is ready when this one is done. `done` is set once the upload is over.
    async fn prepare_next(&self, uploading: &str, done: &AtomicBool) {
        // only once the upload itself has started, after its own edit
        loop {
            if done.load(Ordering::SeqCst) {
                return;
            }
            let sending = self
                .book
                .lock_or_recover()
                .get(uploading)
                .is_some_and(|e| e.state == UploadState::Uploading);
            if sending {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        if self.waits_for_game() {
            return;
        }
        let next = self
            .book
            .lock_or_recover()
            .next_ready_except(now(), uploading)
            .map(|e| e.path.clone());
        let Some(next) = next else { return };
        log::info!("youtube: preparing {next} while {uploading} uploads");
        *self.preparing_path.lock_or_recover() = Some(next.clone());
        let prepared = self.prepare(&next).await.is_some();
        *self.preparing_path.lock_or_recover() = None;
        *self.preparing.lock_or_recover() = None;
        if prepared && !self.drop_if_cancelled(&next) {
            self.edit_book(|b| b.prepared(&next));
        }
    }

    async fn upload_one(&self, path: &str, stop: &AtomicBool) {
        let Some((entry, info, upload_file)) = self.prepare(path).await else {
            return;
        };
        *self.current.lock_or_recover() = None;
        if self.drop_if_cancelled(path) {
            return;
        }

        let size = match std::fs::metadata(&upload_file) {
            Ok(m) => m.len(),
            Err(e) => {
                self.edit_book(|b| {
                    b.fail(path, &format!("cannot read {}: {e}", upload_file.display()))
                });
                return;
            }
        };
        if entry.size != size {
            // a different file than the session was opened for: start over
            self.edit_book(|b| {
                b.drop_session(path);
                if let Some(e) = b.entries.iter_mut().find(|e| same_path(&e.path, path)) {
                    e.size = size;
                }
            });
        }
        if (self.book.lock_or_recover().get(path)).is_some_and(|e| e.unsure) {
            self.stopped(path, UploadError::SessionGone);
            return;
        }
        let mut meta = metadata::build(&info);
        // reviewed before it went up: the review goes in now
        if let Some(note) = &entry.review {
            meta.description = metadata::with_review(
                &meta.description,
                &metadata::review_block(note, info.game_start_s),
            );
        }
        let game_start_s = info.game_start_s;
        self.edit_book(|b| {
            b.start(path, &meta.title);
            if let Some(e) = b.entries.iter_mut().find(|e| same_path(&e.path, path)) {
                e.game_start_s = game_start_s;
            }
        });
        log::info!(
            "youtube: uploading {} as \"{}\" ({})",
            upload_file.display(),
            meta.title,
            entry.privacy
        );

        match self
            .upload_loop(path, &upload_file, size, &meta, &entry.privacy, stop)
            .await
        {
            Ok(Some(id)) => self.uploaded(path, &id).await,
            Ok(None) => {} // paused or cancelled; the book says which
            Err(e) => self.stopped(path, e),
        }
    }

    /// It is on YouTube: its thumbnail, and the edited copy goes.
    async fn uploaded(&self, path: &str, id: &str) {
        log::info!("youtube: uploaded {path}: {}", video_url(id));
        self.note_down(path, "uploaded", "");
        let edited = self
            .book
            .lock_or_recover()
            .get(path)
            .and_then(|e| e.edit.clone());
        self.edit_book(|b| {
            b.done(path, id, now());
            b.set_edit(path, None);
        });
        if let Some(thumb) = edited.as_ref().and_then(|e| e.thumb.clone()) {
            let result = match self.access_token().await {
                Ok(token) => upload::set_thumbnail(&self.http, &token, id, Path::new(&thumb)).await,
                Err(e) => Err(format!("{e:#}")),
            };
            if let Err(m) = result {
                log::warn!("youtube: thumbnail for {id}: {m}");
                self.edit_book(|b| {
                    if let Some(e) = b.entries.iter_mut().find(|e| same_path(&e.path, path)) {
                        e.message = Some(format!("Uploaded, but the thumbnail was not set: {m}"));
                    }
                });
            } else {
                log::info!("youtube: thumbnail set for {id}");
            }
        }
        if let Some(e) = edited {
            // a copy uploaded because the recording could not be replaced before: try
            // again now, so the recording on disk is the uploaded video
            let e = if !e.in_place && self.config().edit_in_place() {
                match self.put_in_place(path, e.clone()).await {
                    Ok(placed) => {
                        let size = std::fs::metadata(path).map(|m| m.len()).ok();
                        self.edit_book(|b| {
                            if let Some(x) = b.entries.iter_mut().find(|x| same_path(&x.path, path))
                            {
                                x.size = size.unwrap_or(x.size);
                            }
                        });
                        placed
                    }
                    Err(m) => {
                        self.edit_book(|b| {
                            if let Some(x) =
                                b.entries.iter_mut().find(|x| same_path(&x.path, path))
                            {
                                x.message = Some(format!(
                                    "Uploaded, but the recording on disk was not replaced with the edited video: {m}"
                                ));
                            }
                        });
                        e
                    }
                }
            } else {
                e
            };
            remove_edited(&e);
        }
    }

    /// What becomes of an upload that stopped.
    fn stopped(&self, path: &str, why: UploadError) {
        self.note_down(path, "failed", &why.to_string());
        match why {
            UploadError::Quota(m) => {
                let until = next_quota_reset(now());
                let local = chrono::DateTime::from_timestamp(until, 0)
                    .map(|t| t.with_timezone(&chrono::Local).format("%H.%M").to_string())
                    .unwrap_or_default();
                log::warn!("youtube: quota: {m}");
                self.edit_book(|b| {
                    b.defer(
                        path,
                        &format!(
                            "YouTube's daily upload limit is used up; continues after {local}. {m}"
                        ),
                        until,
                    )
                });
            }
            UploadError::Fatal(m) => {
                log::error!("youtube: {path}: {m}");
                self.edit_book(|b| b.fail(path, &m));
            }
            UploadError::Auth(m) if !self.signed_in.load(Ordering::SeqCst) => {
                self.edit_book(|b| {
                    b.defer(path, &format!("Sign in to YouTube to continue. {m}"), now())
                });
            }
            // all of it may be there: that is looked up before anything else (see `settled`)
            UploadError::SessionGone => {
                self.edit_book(|b| b.defer(path, "Looking for it on your channel", now()))
            }
            e => {
                log::warn!("youtube: {path}: {e}");
                self.edit_book(|b| b.retry_later(path, &e.to_string(), now()));
            }
        }
    }

    fn set_stage(&self, path: &str, title: &str, stage: &str) {
        let preparing = self
            .preparing_path
            .lock_or_recover()
            .as_deref()
            .is_some_and(|p| same_path(p, path));
        let slot = if preparing {
            &self.preparing
        } else {
            &self.current
        };
        *slot.lock_or_recover() = Some(Progress {
            path: path.to_string(),
            title: title.to_string(),
            sent: 0,
            total: 0,
            bytes_per_sec: 0.0,
            stage: Some(stage.to_string()),
        });
    }

    /// The edited video to upload, made now if need be; `info` is moved onto its timeline (the
    /// chapters and length, for the description) unless it already describes it. `mark`: the
    /// recording was already replaced by its edited version, so it is uploaded as it is.
    /// `in_place`: a new edit replaces the recording. Ok(None): upload the recording as it is.
    async fn edited(
        &self,
        path: &str,
        entry: &UploadEntry,
        info: &mut GameInfo,
        lookup: &Lookup,
        mark: Option<EditMark>,
        in_place: bool,
    ) -> Result<Option<Edited>, EditWait> {
        if let Some(e) = entry.edit.clone().filter(|e| Path::new(&e.file).is_file()) {
            if e.in_place {
                // the recording itself: described on the edited timeline already
                return Ok(Some(e));
            }
            if mark.is_none() {
                // a copy made earlier
                shift_info(info, e.cut, e.game_start);
                if !in_place {
                    return Ok(Some(e));
                }
                let _guard = self.editing.lock().await;
                return Ok(Some(match self.put_in_place(path, e.clone()).await {
                    Ok(placed) => {
                        self.edit_book(|b| b.set_edit(path, Some(placed.clone())));
                        placed
                    }
                    Err(m) => {
                        log::warn!("youtube: {m}; uploading the edited copy");
                        e
                    }
                }));
            }
            // the recording was edited on disk since (the Edit button): the copy is not needed
            remove_edited(&e);
            self.edit_book(|b| b.set_edit(path, None));
        }

        let title = metadata::title(info);
        if let Some(m) = mark {
            // already edited: upload it as it is, with a thumbnail when the game's data is there
            self.edit_book(|b| b.processing(path));
            let thumb = self.thumbnail_only(path, info, lookup, &title).await;
            let e = Edited {
                file: path.to_string(),
                cut: m.cut,
                game_start: m.game_start,
                thumb,
                in_place: true,
            };
            self.remember_edited(path, Some(m));
            self.edit_book(|b| b.set_edit(path, Some(e.clone())));
            return Ok(Some(e));
        }

        let _guard = self.editing.lock().await;
        // edited on disk while this upload was being described
        let f = PathBuf::from(path);
        if tokio::task::spawn_blocking(move || edit_mark(&f))
            .await
            .ok()
            .flatten()
            .is_some()
        {
            return Err(EditWait::Soon(
                "The recording was just edited; starting over".into(),
            ));
        }
        self.edit_book(|b| b.processing(path));
        self.set_stage(path, &title, "Getting the game's data from Riot…");
        let page = self.page(path, lookup).await?;
        let page = page.map(|(mut data, lane, notices)| {
            data["thumb"] = thumb_data(info);
            (data, lane, notices)
        });

        self.set_stage(path, &title, "Editing the video (loading screen, panels)…");
        let edited = self.make(path, info, page, true).await?;
        log::info!(
            "youtube: edited {path} -> {} (cut {:.1} s)",
            edited.file,
            edited.cut
        );
        let edited = if in_place {
            self.set_stage(
                path,
                &title,
                "Replacing the recording with the edited video…",
            );
            match self.put_in_place(path, edited.clone()).await {
                Ok(placed) => placed,
                Err(m) => {
                    // uploaded from the copy; replaced once the upload is done, if it can be
                    log::warn!("youtube: {m}; uploading the edited copy");
                    edited
                }
            }
        } else {
            edited
        };
        self.edit_book(|b| {
            b.set_edit(path, Some(edited.clone()));
            b.drop_session(path);
        });
        shift_info(info, edited.cut, edited.game_start);
        Ok(Some(edited))
    }

    /// Cut and draw the recording into a copy beside it (blocking work, off the runtime).
    async fn make(
        &self,
        path: &str,
        info: &GameInfo,
        page: Option<Page>,
        thumbnail: bool,
    ) -> Result<Edited, EditWait> {
        let src = PathBuf::from(path);
        let at = src.clone();
        let lacks = tokio::task::spawn_blocking(move || retry::lacks_room(&at)).await;
        if let Ok(Some(m)) = lacks {
            return Err(EditWait::Later(m));
        }
        let known_start = info.game_start_s;
        let chapters: Vec<(f64, String)> = info
            .chapters
            .iter()
            .map(|c| (c.start, c.title.clone()))
            .collect();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let mut work = tokio::task::spawn_blocking(move || {
            let made = make_edited(&src, known_start, chapters, page, thumbnail, &stopped);
            if made.is_err() {
                // half a copy on a full drive leaves no room for the next
                let (dir, stem) = (edit_dir(&src), file_stem(&src));
                let _ = std::fs::remove_dir_all(dir.join(&stem));
                let _ = std::fs::remove_file(dir.join(format!("{stem}.thumb.jpg")));
                let _ = edit::edited_name(&src).map(|n| std::fs::remove_file(dir.join(n)));
            }
            made
        });
        // a game that starts now needs the drive and the processor for itself
        let made = loop {
            tokio::select! {
                made = &mut work => break made,
                _ = tokio::time::sleep(Duration::from_secs(1)) => {
                    self.look_for_game().await;
                    if self.waits_for_game() {
                        stop.store(true, Ordering::SeqCst);
                    }
                }
            }
        };
        let made = made.map_err(|e| EditWait::Failed(e.to_string()))?;
        if made.is_err() && stop.load(Ordering::SeqCst) {
            log::info!("youtube: {path}: a game started; its copy is made after it");
            return Err(EditWait::Soon("Goes on after the game".into()));
        }
        made.map_err(|e| EditWait::Failed(format!("{e:#}")))
    }

    /// Replace the recording with an edited copy, once the copy checks out. Err: why not; the
    /// copy and the recording are then as they were.
    async fn put_in_place(&self, path: &str, copy: Edited) -> Result<Edited, String> {
        let src = PathBuf::from(path);
        let placed = tokio::task::spawn_blocking(move || apply_in_place(&src, &copy))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("{e:#}"))?;
        log::info!("youtube: {path} replaced by its edited version");
        self.remember_edited(
            path,
            Some(EditMark {
                cut: placed.cut,
                game_start: placed.game_start,
            }),
        );
        Ok(placed)
    }

    /// The overlay's data: none when the game is not known to Match Stats or Riot.
    async fn page(&self, path: &str, lookup: &Lookup) -> Result<Option<Page>, EditWait> {
        let Lookup::Found {
            game_id,
            champion_id,
            ..
        } = lookup
        else {
            log::info!(
                "youtube: {path}: game not found in Match Stats; cutting the loading screen only"
            );
            return Ok(None);
        };
        match self.game_data(*game_id).await {
            Ok(game) => match overlay::lane(&game["match"], *champion_id) {
                Some(lane) => {
                    let st = self
                        .static_data(game["match"]["gameVersion"].as_str().unwrap_or(""))
                        .await
                        .map_err(|e| EditWait::Failed(format!("Data Dragon: {e:#}")))?;
                    let notices =
                        overlay::notices(&game["timeline"], &lane, |i| st.is_completed(i));
                    let data = overlay::page_data(&game, &lane, &notices, &st);
                    Ok(Some((data, lane, notices)))
                }
                None => {
                    log::warn!("youtube: {path}: champion {champion_id} not in game {game_id}");
                    Ok(None)
                }
            },
            Err(RiotError::NoKey) => Err(EditWait::Later(
                "Waiting for a Riot API key (YouTube page) to draw the overlay".into(),
            )),
            Err(RiotError::KeyRejected) => Err(EditWait::Later(
                "Riot did not accept the API key; paste a fresh one on the YouTube page to continue"
                    .into(),
            )),
            Err(RiotError::NotFound(id)) => {
                log::warn!("youtube: {path}: Riot has no game {id}; no overlay");
                Ok(None)
            }
            Err(e) => Err(EditWait::Failed(e.to_string())),
        }
    }

    /// The thumbnail alone, for a recording edited earlier; none when the game's data can't be
    /// had (the upload goes ahead without it).
    async fn thumbnail_only(
        &self,
        path: &str,
        info: &GameInfo,
        lookup: &Lookup,
        title: &str,
    ) -> Option<String> {
        self.set_stage(path, title, "Drawing the thumbnail…");
        let (mut data, _, _) = match self.page(path, lookup).await {
            Ok(Some(p)) => p,
            Ok(None) => return None,
            Err(EditWait::Later(m) | EditWait::Soon(m) | EditWait::Failed(m)) => {
                log::warn!("youtube: no thumbnail for {path}: {m}");
                return None;
            }
        };
        data["thumb"] = thumb_data(info);
        let src = PathBuf::from(path);
        tokio::task::spawn_blocking(move || {
            let dir = edit_dir(&src);
            let stem = file_stem(&src);
            let jpg = dir.join(format!("{stem}.thumb.jpg"));
            let work = dir.join(&stem);
            let made = std::fs::create_dir_all(&work)
                .map_err(anyhow::Error::from)
                .and_then(|_| make_thumbnail(&work.join("thumb"), &data, &jpg));
            let _ = std::fs::remove_dir_all(&work);
            match made {
                Ok(()) => Some(jpg.display().to_string()),
                Err(e) => {
                    log::warn!("youtube: thumbnail for {}: {e:#}", src.display());
                    None
                }
            }
        })
        .await
        .ok()
        .flatten()
    }

    // ---- editing on disk only (the Edit button) ----

    /// Queue a recording to be replaced by its edited version, without uploading it.
    pub fn edit_locally(&self, path: &str) -> Result<()> {
        let p = Path::new(path);
        if !p.is_file() {
            bail!("{path} no longer exists");
        }
        let in_folder = p.parent().is_some_and(|d| {
            same_path(
                &d.display().to_string(),
                &self.recorder_folder().display().to_string(),
            )
        });
        let known = self.book.lock_or_recover().get(path).is_some();
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !(in_folder || known) || !name.ends_with(".mp4") || name.ends_with(".tmp.mp4") {
            bail!("not a recording: {path}");
        }
        if self
            .recorder
            .get()
            .current_file
            .as_deref()
            .is_some_and(|c| same_path(c, path))
        {
            bail!("that game is still being recorded");
        }
        if !self.running.load(Ordering::SeqCst) {
            bail!("turn YouTube Uploads on in Features to edit recordings");
        }
        {
            let mut local = self.local.lock_or_recover();
            match local.iter_mut().find(|l| same_path(&l.path, path)) {
                Some(l) if l.state == LocalEditState::Failed => {
                    l.state = LocalEditState::Queued;
                    l.message = None;
                    l.retry_after = None;
                }
                Some(_) => {}
                None => local.push(LocalEdit {
                    path: path.to_string(),
                    state: LocalEditState::Queued,
                    message: None,
                    retry_after: None,
                }),
            }
        }
        self.wake();
        Ok(())
    }

    fn next_local(&self, now: i64) -> Option<String> {
        self.local
            .lock_or_recover()
            .iter()
            .find(|l| l.state == LocalEditState::Queued && l.retry_after.is_none_or(|t| t <= now))
            .map(|l| l.path.clone())
    }

    fn set_local(&self, path: &str, f: impl FnOnce(&mut LocalEdit)) {
        if let Some(l) = self
            .local
            .lock_or_recover()
            .iter_mut()
            .find(|l| same_path(&l.path, path))
        {
            f(l);
        }
    }

    async fn edit_local_one(&self, path: &str) {
        self.set_local(path, |l| {
            l.state = LocalEditState::Editing;
            l.message = None;
        });
        match self.edit_local(path).await {
            Ok(()) => self
                .local
                .lock_or_recover()
                .retain(|l| !same_path(&l.path, path)),
            Err(EditWait::Later(m)) => self.set_local(path, |l| {
                l.state = LocalEditState::Queued;
                l.message = Some(m);
                l.retry_after = Some(now() + 2 * 60);
            }),
            Err(EditWait::Soon(m)) => self.set_local(path, |l| {
                l.state = LocalEditState::Queued;
                l.message = Some(m);
                l.retry_after = None;
            }),
            Err(EditWait::Failed(m)) => {
                log::warn!("youtube: editing {path} on disk: {m}");
                self.set_local(path, |l| {
                    l.state = LocalEditState::Failed;
                    l.message = Some(m);
                })
            }
        }
    }

    async fn edit_local(&self, path: &str) -> Result<(), EditWait> {
        let file = PathBuf::from(path);
        if !file.is_file() {
            return Err(EditWait::Failed("the file no longer exists".into()));
        }
        if self
            .recorder
            .get()
            .current_file
            .as_deref()
            .is_some_and(|c| same_path(c, path))
        {
            return Err(EditWait::Later(
                "Waiting for the game to finish recording".into(),
            ));
        }
        let _guard = self.editing.lock().await;
        let f = file.clone();
        if let Some(m) = tokio::task::spawn_blocking(move || edit_mark(&f))
            .await
            .ok()
            .flatten()
        {
            self.remember_edited(path, Some(m));
            return Ok(());
        }
        // an upload's edited copy, made earlier: put that in place instead of editing again
        let copy = self
            .book
            .lock_or_recover()
            .get(path)
            .and_then(|e| e.edit.clone())
            .filter(|e| !e.in_place && Path::new(&e.file).is_file());
        if let Some(copy) = copy {
            let placed = self
                .put_in_place(path, copy)
                .await
                .map_err(EditWait::Failed)?;
            self.edit_book(|b| b.set_edit(path, Some(placed)));
            return Ok(());
        }

        let f = file.clone();
        let mut info = tokio::task::spawn_blocking(move || describe_recording(&f))
            .await
            .map_err(|e| EditWait::Failed(e.to_string()))?;
        let lookup = self
            .enrich(&mut info, &self.history(), &mut HashMap::new())
            .await;
        // Match Stats records a game a minute or two after it ends: wait for it, for the panels
        let age = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .unwrap_or(Duration::MAX);
        if matches!(lookup, Lookup::NotFound) && age < LP_WAIT {
            return Err(EditWait::Later(
                "Waiting for Match Stats to record the game".into(),
            ));
        }
        let title = metadata::title(&info);
        self.set_stage(path, &title, "Getting the game's data from Riot…");
        let page = self.page(path, &lookup).await?;
        self.set_stage(
            path,
            &title,
            "Editing the video on disk (loading screen, panels)…",
        );
        let copy = self.make(path, &info, page, false).await?;
        match self.put_in_place(path, copy.clone()).await {
            Ok(_) => Ok(()),
            Err(m) => {
                remove_edited(&copy);
                Err(EditWait::Failed(m))
            }
        }
    }

    /// Edited copies and work folders left behind (an older version, a crash, uploads taken
    /// off the queue): everything in the edit folder no upload still needs.
    fn sweep_edit_dir(&self) {
        let dir = self.recorder_folder().join(EDIT_DIR);
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return;
        };
        let needed: Vec<String> = self
            .book
            .lock_or_recover()
            .entries
            .iter()
            .filter_map(|e| e.edit.as_ref())
            .flat_map(|e| std::iter::once(e.file.clone()).chain(e.thumb.clone()))
            .collect();
        for entry in rd.filter_map(|e| e.ok()) {
            let p = entry.path();
            let s = p.display().to_string();
            if needed.iter().any(|n| same_path(n, &s)) {
                continue;
            }
            let gone = if p.is_dir() {
                std::fs::remove_dir_all(&p)
            } else {
                std::fs::remove_file(&p)
            };
            match gone {
                Ok(()) => log::info!("youtube: removed leftover {s}"),
                Err(e) => log::warn!("youtube: removing leftover {s}: {e}"),
            }
        }
        let _ = std::fs::remove_dir(&dir); // only when empty
    }

    /// Riot's data for a game: the match and its timeline.
    async fn game_data(&self, game_id: i64) -> Result<serde_json::Value, RiotError> {
        let platform = self
            .platform(game_id)
            .await
            .map_err(|e| RiotError::Other(format!("{e:#}")))?;
        let key = vault::riot_api_key().ok().flatten();
        riot::game_near(
            &self.http,
            key.as_deref(),
            &self.cache_dir.join("matches"),
            &platform,
            game_id,
        )
        .await
        .map(|(_, v)| v)
    }

    /// The server a game was played on. Asked of the League client for every game, since the
    /// player may have accounts on several servers (EUW1, EUN1, ...); the last server seen is
    /// remembered for when the client can't be asked.
    async fn platform(&self, game_id: i64) -> Result<String> {
        let remembered = self
            .store
            .get(PLATFORM_KEY)
            .and_then(|v| v.as_str().map(str::to_string));
        let asked = self
            .lcu
            .get(&format!("/lol-match-history/v1/games/{game_id}"))
            .await
            .map_err(|e| anyhow!("{e:#}"))
            .and_then(|g| {
                g["platformId"]
                    .as_str()
                    .filter(|p| !p.is_empty())
                    .map(str::to_string)
                    .ok_or_else(|| anyhow!("the League client named no server"))
            });
        match asked {
            Ok(p) => {
                if remembered.as_deref() != Some(p.as_str()) {
                    self.store.set(PLATFORM_KEY, json!(p));
                }
                Ok(p)
            }
            Err(e) => match remembered {
                Some(p) => {
                    log::warn!("youtube: server of game {game_id} unknown ({e:#}); trying {p}");
                    Ok(p)
                }
                None => Err(anyhow!(
                    "open the League client, so overseer learns which server game {game_id} was on ({e:#})"
                )),
            },
        }
    }

    /// Data Dragon's champions, runes and items for a game version.
    async fn static_data(&self, game_version: &str) -> Result<Arc<overlay::Static>> {
        let mut cache = self.statics.lock().await;
        if let Some(s) = cache.get(game_version) {
            return Ok(s.clone());
        }
        let st = Arc::new(fetch_static(&self.http, game_version).await?);
        cache.insert(game_version.to_string(), st.clone());
        Ok(st)
    }

    async fn token(&self) -> Result<String, UploadError> {
        self.access_token().await.map_err(|e| {
            if e.downcast_ref::<SignedOut>().is_some() {
                UploadError::Auth(e.to_string())
            } else {
                UploadError::Retry(format!("{e:#}"))
            }
        })
    }

    /// Ok(Some(id)) when done, Ok(None) when paused or cancelled.
    async fn upload_loop(
        &self,
        path: &str,
        file: &Path,
        size: u64,
        meta: &VideoMeta,
        privacy: &str,
        stop: &AtomicBool,
    ) -> Result<Option<String>, UploadError> {
        let mut auth_retried = false;
        let mut session_restarted = false;

        loop {
            let token = self.token().await?;
            let result = self
                .send(path, file, size, meta, privacy, &token, stop)
                .await;
            match result {
                Err(UploadError::Auth(m)) => {
                    self.forget_token().await;
                    if auth_retried {
                        return Err(UploadError::Retry(m));
                    }
                    auth_retried = true;
                }
                Err(UploadError::SessionGone) => {
                    self.edit_book(|b| b.drop_session(path));
                    if self
                        .book
                        .lock_or_recover()
                        .get(path)
                        .is_some_and(|e| e.unsure)
                    {
                        return Err(UploadError::SessionGone);
                    }
                    if session_restarted {
                        return Err(UploadError::Retry(
                            "the upload session expired twice".into(),
                        ));
                    }
                    session_restarted = true;
                }
                other => return other,
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn send(
        &self,
        path: &str,
        file: &Path,
        size: u64,
        meta: &VideoMeta,
        privacy: &str,
        token: &str,
        stop: &AtomicBool,
    ) -> Result<Option<String>, UploadError> {
        let session = self
            .book
            .lock_or_recover()
            .get(path)
            .and_then(|e| e.session_uri.clone());
        let (uri, mut offset) = match session {
            Some(uri) => match upload::query(&self.http, token, &uri, size).await? {
                Step::Done(id) => return Ok(Some(id)),
                Step::Next(o) => (uri, o),
            },
            None => {
                let uri = upload::start_session(&self.http, token, meta, privacy, size).await?;
                self.edit_book(|b| b.open_session(path, uri.clone(), now()));
                (uri, 0)
            }
        };
        loop {
            let progress = |sent: u64, rate: f64| Progress {
                path: path.to_string(),
                title: meta.title.clone(),
                sent,
                total: size,
                bytes_per_sec: rate,
                stage: None,
            };
            *self.current.lock_or_recover() = Some(progress(offset, 0.0));
            self.edit_book(|b| b.arrived(path, offset));

            let cancelled = {
                let mut c = self.cancel.lock_or_recover();
                if c.as_deref().is_some_and(|p| same_path(p, path)) {
                    *c = None;
                    true
                } else {
                    false
                }
            };
            if cancelled {
                self.edit_book(|b| {
                    b.defer(path, "cancelled", now());
                    b.remove(path);
                });
                return Ok(None);
            }
            if stop.load(Ordering::SeqCst) {
                self.edit_book(|b| {
                    b.defer(path, "Paused: the YouTube feature was turned off", now())
                });
                return Ok(None);
            }
            if self.waits_for_game() {
                self.edit_book(|b| b.defer(path, "Paused while a game is played", now()));
                return Ok(None);
            }
            if offset >= size {
                // everything sent but no answer with the video id yet: ask again
                return match upload::query(&self.http, token, &uri, size).await? {
                    Step::Done(id) => Ok(Some(id)),
                    Step::Next(_) => Err(UploadError::Retry(
                        "YouTube has the whole file but did not finish".into(),
                    )),
                };
            }

            // the rest of the file in one request, watched once a second
            let counter = Arc::new(AtomicU64::new(0));
            let started_at = Instant::now();
            let outcome = {
                let put =
                    upload::put_rest(&self.http, token, &uri, file, offset, size, counter.clone());
                tokio::pin!(put);
                let mut tick = tokio::time::interval(Duration::from_secs(1));
                let mut window: std::collections::VecDeque<(Instant, u64)> = Default::default();
                let mut last_moved = Instant::now();
                let mut last_count = 0;
                let mut last_saved = Instant::now();
                loop {
                    tokio::select! {
                        r = &mut put => break Some(r),
                        _ = tick.tick() => {
                            let n = counter.load(Ordering::Relaxed);
                            let now_i = Instant::now();
                            window.push_back((now_i, n));
                            while window.len() > 6 {
                                window.pop_front();
                            }
                            let (t0, n0) = window.front().copied().unwrap_or((started_at, 0));
                            let secs = now_i.duration_since(t0).as_secs_f64();
                            let rate = if secs > 0.0 { (n - n0) as f64 / secs } else { 0.0 };
                            *self.current.lock_or_recover() = Some(progress(offset + n, rate));
                            if last_saved.elapsed() >= Duration::from_secs(15) {
                                self.edit_book(|b| b.progress(path, offset + n));
                                last_saved = Instant::now();
                            }
                            if n != last_count {
                                last_count = n;
                                last_moved = now_i;
                            } else if last_moved.elapsed() >= Duration::from_secs(120) && n < size - offset {
                                break Some(Err(UploadError::Retry("the upload stalled for 2 minutes".into())));
                            }
                            let cancel = self.cancel.lock_or_recover().as_deref().is_some_and(|p| same_path(p, path));
                            if cancel || stop.load(Ordering::SeqCst) || self.waits_for_game() {
                                break None;
                            }
                        }
                    }
                }
            }; // the request is dropped (aborted) here if it did not finish
            let secs = started_at.elapsed().as_secs_f64();
            let n = counter.load(Ordering::Relaxed);
            log::info!(
                "youtube: sent {:.0} MB in {secs:.0} s ({:.1} MB/s)",
                n as f64 / 1e6,
                n as f64 / 1e6 / secs.max(0.001)
            );
            self.edit_book(|b| b.progress(path, offset + n));

            let step = match outcome {
                Some(r) => r,
                // paused or cancelled: learn how far YouTube got; the checks above then decide
                None => upload::query(&self.http, token, &uri, size).await,
            };
            match step? {
                Step::Done(id) => {
                    *self.current.lock_or_recover() = Some(progress(size, 0.0));
                    return Ok(Some(id));
                }
                Step::Next(o) => offset = o,
            }
        }
    }
}

fn info_from_name(p: &Path) -> GameInfo {
    metadata::info_from_file_name(p.file_stem().and_then(|s| s.to_str()).unwrap_or(""))
}

/// The game summary, or for an older recording what the file name, the leftover chapters file
/// or ffprobe can tell.
pub fn describe_recording(p: &Path) -> GameInfo {
    if let Some(info) = game_info::read(p) {
        return info;
    }
    let mut info = info_from_name(p);
    if let Some((duration, chapters)) = probe::probe(p) {
        info.duration_s = duration;
        info.chapters = chapters;
    }
    if info.chapters.is_empty() {
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if let Ok(text) = std::fs::read_to_string(p.with_file_name(format!("{stem}.chapters.txt")))
        {
            info.chapters = probe::parse_ffmetadata(&text);
        }
    }
    info
}

/// Move a recording's description onto the edited video's timeline: `cut` seconds off the
/// start, the game clock at 0:00 `game_start` seconds into the recording.
fn shift_info(info: &mut GameInfo, cut: f64, game_start: Option<f64>) {
    let video_time = info.game_start_s.is_some();
    let chapters: Vec<(f64, String)> = info
        .chapters
        .iter()
        .map(|c| (c.start, c.title.clone()))
        .collect();
    let shifted = edit::shift_chapters(&chapters, cut, game_start.unwrap_or(cut), video_time);
    for (c, (t, title)) in info.chapters.iter_mut().zip(
        shifted
            .iter()
            .chain(std::iter::repeat(&(f64::NAN, String::new()))),
    ) {
        c.start = *t;
        c.title = title.clone();
    }
    info.chapters.retain(|c| c.start.is_finite());
    info.duration_s = (info.duration_s - cut).max(0.0);
    info.game_start_s = info.game_start_s.map(|g| g - cut);
}

/// What the thumbnail shows besides the champions.
fn thumb_data(info: &GameInfo) -> Value {
    json!({
        "result": info.result,
        "lp": metadata::thumb_change_text(info),
        // "Gold III, 1 LP": the rank after the game
        "rank": info.rank_after,
        // "Name#TAG" when played on an alt account
        "alt": info.alt_account,
    })
}

/// A path as a key: without regard to case or slash direction, as [`same_path`] compares.
fn path_key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

fn file_stem(p: &Path) -> String {
    p.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("recording")
        .to_string()
}

/// Delete an edited copy and its thumbnail; the recording itself (an edit in place) stays.
fn remove_edited(e: &Edited) {
    let file = (!e.in_place).then_some(&e.file);
    for f in file.into_iter().chain(e.thumb.as_ref()) {
        let f = Path::new(f);
        if f.exists() {
            match std::fs::remove_file(f) {
                Ok(()) => log::info!("youtube: removed {}", f.display()),
                Err(err) => log::warn!("youtube: removing {}: {err}", f.display()),
            }
        }
    }
}

/// How the recording was edited, if it already is its edited version: the tag in the file
/// says so, or (the file can't be read) the game summary. A summary still on the recording's
/// timeline (overseer closed between replacing the video and updating it) is moved now.
fn edit_mark(src: &Path) -> Option<EditMark> {
    let summary = game_info::read(src);
    let tagged = edit::probe(src).ok().and_then(|i| i.edited);
    match (tagged, summary) {
        (Some(m), Some(s)) if s.edited.is_none() => {
            if let Err(e) = mark_summary(src, m) {
                log::warn!("youtube: updating the summary of {}: {e:#}", src.display());
            }
            Some(m)
        }
        (Some(m), _) => Some(m),
        (None, s) => s.and_then(|s| s.edited),
    }
}

/// Move the game summary beside the recording onto the edited video's timeline, and mark it.
/// Done once: a marked summary is left alone.
fn mark_summary(src: &Path, mark: EditMark) -> Result<()> {
    let Some(mut info) = game_info::read(src) else {
        return Ok(());
    };
    if info.edited.is_some() {
        return Ok(());
    }
    shift_info(&mut info, mark.cut, mark.game_start);
    info.edited = Some(mark);
    let path = game_info::sidecar_path(src);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&info)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Replace the recording with its edited copy (blocking): checked first, renamed over it, then
/// the game summary moved onto the new timeline and the recorder's leftover chapters file (in
/// the old timeline; the chapters are in the video now) removed.
fn apply_in_place(src: &Path, copy: &Edited) -> Result<Edited> {
    let original = edit::probe(src).context("reading the recording")?;
    if original.edited.is_some() {
        remove_edited(copy);
        bail!("{} was already edited", src.display());
    }
    let file = Path::new(&copy.file);
    edit::verify(file, &original, copy.cut)?;
    edit::replace(src, file)?;
    let mark = EditMark {
        cut: copy.cut,
        game_start: copy.game_start,
    };
    if let Err(e) = mark_summary(src, mark) {
        log::warn!("youtube: updating the summary of {}: {e:#}", src.display());
    }
    let chapters = src.with_file_name(format!("{}.chapters.txt", file_stem(src)));
    if chapters.is_file() {
        let _ = std::fs::remove_file(&chapters);
    }
    Ok(Edited {
        file: src.display().to_string(),
        in_place: true,
        ..copy.clone()
    })
}

/// Draw the thumbnail (the `thumb` panel) into `work` and save it as a 1280x720 JPEG at `out`,
/// well under YouTube's 2 MB limit.
fn make_thumbnail(work: &Path, data: &serde_json::Value, out: &Path) -> Result<()> {
    let png = render::render(
        work,
        data,
        &[render::Panel {
            name: "thumb".into(),
            query: "panel=thumb".into(),
        }],
    )?;
    let mut cmd = std::process::Command::new("ffmpeg");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let o = cmd
        .args(["-hide_banner", "-v", "error", "-y", "-i"])
        .arg(&png[0])
        .args(["-vf", "scale=1280:720:flags=lanczos", "-q:v", "3"])
        .arg(out)
        .output()?;
    if !o.status.success() {
        anyhow::bail!(
            "saving the thumbnail: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(())
}

/// The folder beside the recordings where edited copies are made.
const EDIT_DIR: &str = ".overseer-upload";

/// Where edited copies are made: a folder beside the recordings, on the same drive, so a copy
/// can replace its recording by a rename.
fn edit_dir(src: &Path) -> PathBuf {
    src.parent().unwrap_or(Path::new(".")).join(EDIT_DIR)
}

/// Cut the loading screen and draw the panels (blocking: ffmpeg and Edge).
fn make_edited(
    src: &Path,
    known_start: Option<f64>,
    chapters: Vec<(f64, String)>,
    page: Option<Page>,
    thumbnail: bool,
    stop: &AtomicBool,
) -> Result<Edited> {
    let info = edit::probe(src)?;
    if info.edited.is_some() {
        bail!("{} is already edited", src.display());
    }
    let kf = edit::keyframes(src, stop)?;
    let cut = edit::cut_point(&kf, known_start);
    // older recordings: the scene-change keyframe is where the game clock starts
    let game_start = known_start.or(if cut > 0.0 { Some(cut) } else { None });

    let dir = edit_dir(src);
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("recording")
        .to_string();
    let work = dir.join(&stem);
    std::fs::create_dir_all(&work)?;
    let out = dir.join(edit::edited_name(src)?);

    let mut overlays = Vec::new();
    let mut blur = None;
    if let Some((data, lane, notices)) = &page {
        let mut panels = vec![render::Panel {
            name: "runes".into(),
            query: "panel=runes".into(),
        }];
        let gold = lane.opp.is_some();
        if gold {
            panels.push(render::Panel {
                name: "gold".into(),
                query: "panel=gold".into(),
            });
        }
        // notices only when the game's start in the video is known
        let notice_at: Vec<(usize, f64)> = match game_start {
            Some(g) => notices
                .iter()
                .enumerate()
                .map(|(i, n)| (i, g + n.t))
                .filter(|(_, t)| *t > cut + 10.5 && *t + overlay::NOTICE_SECS < info.duration)
                .collect(),
            None => Vec::new(),
        };
        for (i, _) in &notice_at {
            panels.push(render::Panel {
                name: format!("item{i}"),
                query: format!("panel=item&n={i}"),
            });
        }
        let pngs = render::render(&work, data, &panels)?;
        overlays.push(edit::Overlay {
            png: pngs[0].clone(),
            start: cut,
            duration: 5.0,
        });
        let mut next = 1;
        if gold {
            overlays.push(edit::Overlay {
                png: pngs[1].clone(),
                start: cut + 5.0,
                duration: 5.0,
            });
            next = 2;
        }
        blur = Some((cut, cut + if gold { 10.0 } else { 5.0 }));
        for (k, (_, t)) in notice_at.iter().enumerate() {
            overlays.push(edit::Overlay {
                png: pngs[next + k].clone(),
                start: *t,
                duration: overlay::NOTICE_SECS,
            });
        }
    }

    // the thumbnail; a failure only costs the thumbnail
    let mut thumb = None;
    if let (Some((data, _, _)), true) = (&page, thumbnail) {
        let jpg = dir.join(format!("{stem}.thumb.jpg"));
        match make_thumbnail(&work.join("thumb"), data, &jpg) {
            Ok(()) => thumb = Some(jpg.display().to_string()),
            Err(e) => log::warn!("youtube: thumbnail for {}: {e:#}", src.display()),
        }
    }

    let shifted = edit::shift_chapters(
        &chapters,
        cut,
        game_start.unwrap_or(cut),
        known_start.is_some(),
    );
    let job = edit::Job {
        src,
        work: &work,
        out: &out,
        cut,
        keyframes: &kf,
        overlays,
        blur,
        chapters: shifted,
        mark: EditMark { cut, game_start },
        stop,
    };
    let made = edit::make(&job, &info);
    let _ = std::fs::remove_dir_all(&work);
    made?;
    Ok(Edited {
        file: out.display().to_string(),
        cut,
        game_start,
        thumb,
        in_place: false,
    })
}

async fn fetch_static(http: &reqwest::Client, game_version: &str) -> Result<overlay::Static> {
    let dd = "https://ddragon.leagueoflegends.com";
    let get = |url: String| async move {
        let v: serde_json::Value = http
            .get(&url)
            .timeout(Duration::from_secs(30))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        anyhow::Ok(v)
    };
    let versions: Vec<String> =
        serde_json::from_value(get(format!("{dd}/api/versions.json")).await?)?;
    let version = overlay::dd_version(game_version, &versions)
        .ok_or_else(|| anyhow!("no Data Dragon versions"))?;
    let base = format!("{dd}/cdn/{version}/data/en_US");
    Ok(overlay::Static::from_json(
        &version,
        &get(format!("{base}/champion.json")).await?,
        &get(format!("{base}/runesReforged.json")).await?,
        &get(format!("{base}/item.json")).await?,
    ))
}

#[cfg(test)]
mod edit_tests {
    use super::*;

    use crate::application::features::recorder::game_info::ChapterMark;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("overseer-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn summary(duration: f64) -> GameInfo {
        GameInfo {
            champion: "Jinx".into(),
            game_start_s: Some(3.0),
            started_at: "2026-12-14T20:31:00+01:00".into(),
            duration_s: duration,
            chapters: vec![
                ChapterMark {
                    start: 0.0,
                    title: "Start".into(),
                },
                ChapterMark {
                    start: 5.0,
                    title: "Kill".into(),
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn the_summary_moves_to_the_edited_timeline_once() {
        let dir = temp("mark-summary");
        let video = dir.join("2026-12-14_20-31 Jinx.mp4");
        std::fs::write(&video, b"not a video").unwrap();
        game_info::write(&video, &summary(8.0)).unwrap();
        let mark = EditMark {
            cut: 3.0,
            game_start: Some(3.0),
        };
        mark_summary(&video, mark).unwrap();
        mark_summary(&video, mark).unwrap(); // a second time changes nothing
        let s = game_info::read(&video).unwrap();
        assert_eq!(s.edited, Some(mark));
        assert_eq!(s.duration_s, 5.0);
        assert_eq!(s.game_start_s, Some(0.0));
        assert_eq!(
            s.chapters
                .iter()
                .map(|c| (c.start, c.title.as_str()))
                .collect::<Vec<_>>(),
            [(0.0, "Start"), (2.0, "Kill")]
        );
        // the file can't be read, the summary says it is edited: edited
        assert_eq!(edit_mark(&video), Some(mark));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_edit_in_place_is_never_deleted() {
        let dir = temp("remove-edited");
        let video = dir.join("a.mp4");
        let thumb = dir.join("a.thumb.jpg");
        std::fs::write(&video, b"v").unwrap();
        std::fs::write(&thumb, b"t").unwrap();
        remove_edited(&Edited {
            file: video.display().to_string(),
            cut: 1.0,
            game_start: None,
            thumb: Some(thumb.display().to_string()),
            in_place: true,
        });
        assert!(video.is_file() && !thumb.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Both on PATH. Not started: each start costs a good part of what the test may take.
    fn have_ffmpeg() -> bool {
        let path = std::env::var_os("PATH").unwrap_or_default();
        ["ffmpeg", "ffprobe"].iter().all(|t| {
            let file = format!("{t}{}", std::env::consts::EXE_SUFFIX);
            std::env::split_paths(&path).any(|dir| dir.join(&file).is_file())
        })
    }

    /// A tiny synthetic recording is cut, checked and put in its own place; it is then never
    /// edited again. Skipped without ffmpeg.
    #[test]
    fn a_recording_is_replaced_by_its_edit_once() {
        if !have_ffmpeg() {
            eprintln!("no ffmpeg on PATH; skipped");
            return;
        }
        let dir = temp("edit-in-place");
        let video = dir.join("2026-12-14_20-31 Jinx.mp4");
        let made = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-v", "error", "-y"])
            .args(["-f", "lavfi", "-i", "testsrc=size=64x48:rate=10"])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=8000"])
            .args([
                "-t",
                "8",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
            ])
            .args([
                "-g",
                "10",
                "-keyint_min",
                "10",
                "-sc_threshold",
                "0",
                "-c:a",
                "aac",
            ])
            .arg(&video)
            .output()
            .unwrap();
        assert!(
            made.status.success(),
            "{}",
            String::from_utf8_lossy(&made.stderr)
        );
        game_info::write(&video, &summary(8.0)).unwrap();
        std::fs::write(
            dir.join("2026-12-14_20-31 Jinx.chapters.txt"),
            ";FFMETADATA1\n",
        )
        .unwrap();
        let modified = std::fs::metadata(&video).unwrap().modified().unwrap();

        // (what starts ffprobe and does not wait for the other runs at the same time)
        let chapters = vec![(0.0, "Start".to_string()), (5.0, "Kill".to_string())];
        let (mark, copy) = std::thread::scope(|s| {
            let mark = s.spawn(|| edit_mark(&video));
            let copy = make_edited(
                &video,
                Some(3.0),
                chapters.clone(),
                None,
                false,
                &AtomicBool::new(false),
            );
            (mark.join().unwrap(), copy.unwrap())
        });
        assert_eq!(mark, None);
        assert!((copy.cut - 3.0).abs() < 0.05, "{copy:?}");
        let placed = apply_in_place(&video, &copy).unwrap();
        assert!(placed.in_place && same_path(&placed.file, &video.display().to_string()));
        assert!(
            !Path::new(&copy.file).exists(),
            "the copy became the recording"
        );
        assert!(!dir.join("2026-12-14_20-31 Jinx.chapters.txt").exists());
        assert_eq!(
            std::fs::metadata(&video).unwrap().modified().unwrap(),
            modified
        );

        // (again at the same time)
        let (info, marks, again, twice) = std::thread::scope(|s| {
            let info = s.spawn(|| edit::probe(&video));
            let marks = s.spawn(|| probe::probe(&video));
            let again = s.spawn(|| edit_mark(&video));
            let twice = make_edited(
                &video,
                Some(3.0),
                chapters,
                None,
                false,
                &AtomicBool::new(false),
            );
            let (info, marks) = (info.join().unwrap(), marks.join().unwrap());
            (info, marks, again.join().unwrap(), twice)
        });
        let info = info.unwrap();
        assert!((info.duration - 5.0).abs() < 0.5, "{}", info.duration);
        let mark = info.edited.expect("tagged");
        assert!((mark.cut - copy.cut).abs() < 1e-3);
        let (_, ch) = marks.unwrap();
        assert_eq!(ch.len(), 2);
        assert!((ch[1].start - (5.0 - copy.cut)).abs() < 0.01, "{ch:?}");
        let s = game_info::read(&video).unwrap();
        assert!(s.edited.is_some() && (s.duration_s - (8.0 - copy.cut)).abs() < 1e-6);

        // never twice
        assert!(again.is_some() && twice.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Draws the thumbnail of a real game: OVERSEER_THUMB_TEST="<out.jpg>|<platform>|<game id>|<champion id>".
    #[tokio::test]
    #[ignore]
    async fn thumbnail_of_a_real_game() {
        let spec = std::env::var("OVERSEER_THUMB_TEST").expect("OVERSEER_THUMB_TEST");
        let p: Vec<&str> = spec.split('|').collect();
        let http = reqwest::Client::new();
        let key = vault::riot_api_key().unwrap();
        let cache = std::env::temp_dir().join("overseer-edit-test");
        let game = riot::game(&http, key.as_deref(), &cache, p[1], p[2].parse().unwrap())
            .await
            .unwrap();
        let lane = overlay::lane(&game["match"], p[3].parse().unwrap()).unwrap();
        let st = fetch_static(&http, game["match"]["gameVersion"].as_str().unwrap())
            .await
            .unwrap();
        let mut data = overlay::page_data(&game, &lane, &[], &st);
        data["thumb"] = json!({ "result": "Lose", "lp": "−18 LP", "rank": "Gold IV, 22 LP" });
        make_thumbnail(&cache.join("thumb"), &data, Path::new(p[0])).unwrap();
    }

    /// Makes a real edited copy: OVERSEER_EDIT_TEST="<mp4>|<platform>|<game id>|<champion id>".
    /// Uses the saved Riot key, Edge and ffmpeg; uploads nothing.
    #[tokio::test]
    #[ignore]
    async fn edit_a_real_recording() {
        let spec = std::env::var("OVERSEER_EDIT_TEST").expect("OVERSEER_EDIT_TEST");
        let p: Vec<&str> = spec.split('|').collect();
        let (src, platform, game_id, champ) = (
            PathBuf::from(p[0]),
            p[1],
            p[2].parse::<i64>().unwrap(),
            p[3].parse::<i64>().unwrap(),
        );
        let http = reqwest::Client::new();
        let key = vault::riot_api_key().unwrap();
        let cache = std::env::temp_dir().join("overseer-edit-test");
        let game = riot::game(&http, key.as_deref(), &cache, platform, game_id)
            .await
            .unwrap();
        let lane = overlay::lane(&game["match"], champ).unwrap();
        let st = fetch_static(&http, game["match"]["gameVersion"].as_str().unwrap())
            .await
            .unwrap();
        let notices = overlay::notices(&game["timeline"], &lane, |i| st.is_completed(i));
        println!("lane {lane:?}, {} notices", notices.len());
        let data = overlay::page_data(&game, &lane, &notices, &st);
        let info = describe_recording(&src);
        let chapters: Vec<(f64, String)> = info
            .chapters
            .iter()
            .map(|c| (c.start, c.title.clone()))
            .collect();
        let t = Instant::now();
        let e = tokio::task::spawn_blocking(move || {
            make_edited(
                &src,
                info.game_start_s,
                chapters,
                Some((data, lane, notices)),
                true,
                &AtomicBool::new(false),
            )
        })
        .await
        .unwrap()
        .unwrap();
        println!("edited in {:.0} s: {e:?}", t.elapsed().as_secs_f64());
    }
}
