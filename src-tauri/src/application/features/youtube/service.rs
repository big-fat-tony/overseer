//! The uploader: sign-in, the queue and the worker that uploads one recording at a time.
//!
//! Uploads pause while the recorder is recording or saving a game, so they never take
//! bandwidth from a game in progress, and resume from where they stopped.

use anyhow::{anyhow, bail, Result};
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
use super::metadata::{self, VideoMeta};
use super::oauth::{self, vault, SignedOut};
use super::overlay;
use super::probe;
use super::render;
use super::riot::{self, RiotError};
use super::upload::{self, Step, UploadError};
use super::uploads::Edited;
use super::uploads::{
    next_quota_reset, same_path, video_url, Enqueued, UploadBook, UploadEntry, UploadState,
};
use crate::application::features::recorder::config::default_folder;
use crate::application::features::recorder::game_info::{self, GameInfo};
use crate::application::features::recorder::status::RecorderStatus;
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
    },
}

/// The League server, as the client names it ("EUW1"), once learnt.
const PLATFORM_KEY: &str = "youtube.platform";

/// Why an edited copy could not be made yet.
enum EditWait {
    /// Try again later, with this message for the user.
    Later(String),
    Failed(String),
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
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupDone {
    pub deleted: usize,
    pub bytes: u64,
    pub errors: Vec<String>,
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
    pub url: Option<String>,
    /// A ranked game; None when its queue is not known.
    pub ranked: Option<bool>,
}

pub struct YouTubeService {
    http: reqwest::Client,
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
    cancel: Mutex<Option<String>>,
    running: AtomicBool,
    wake: Notify,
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
        Arc::new(Self {
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(20))
                .build()
                .expect("http client"),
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
            cancel: Mutex::new(None),
            running: AtomicBool::new(false),
            wake: Notify::new(),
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
            paused_for_game: self.recorder.busy() && !cfg.while_playing,
            queued,
            current: self.current.lock_or_recover().clone(),
        }
    }

    pub fn set_client_secret(&self, secret: &str) -> Result<()> {
        vault::set_client_secret(secret.trim())
    }

    /// Check a Riot API key against Riot's status endpoint, then keep it in the credential
    /// store. An empty key removes the saved one.
    pub async fn set_riot_key(&self, key: &str) -> Result<()> {
        let key = key.trim();
        if key.is_empty() {
            vault::set_riot_api_key("")?;
            self.store.delete(RIOT_KEY_SAVED);
            return Ok(());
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
        Ok(())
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

    /// Ask YouTube about uploaded videos not yet confirmed; ones it removed or rejected fail,
    /// with the reason, so they can be retried.
    async fn check_uploads(&self) {
        let ids = self.book.lock_or_recover().unchecked_ids();
        if ids.is_empty() {
            return;
        }
        let checks = match self.access_token().await {
            Ok(token) => upload::video_checks(&self.http, &token, &ids).await,
            Err(e) => Err(e),
        };
        match checks {
            Ok(checks) => {
                let gone = self.edit_book(|b| b.apply_checks(&checks));
                if gone > 0 {
                    log::warn!(
                        "youtube: {gone} uploaded video(s) were removed or rejected by YouTube"
                    );
                    // a "too long" rejection means the channel cannot take long videos: ask again
                    *self.long_ok.lock_or_recover() = None;
                }
            }
            Err(e) => log::warn!("youtube: checking uploaded videos: {e:#}"),
        }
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
    pub fn play(&self, path: &str) -> Result<()> {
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
        tauri_plugin_opener::open_path(p, None::<&str>).map_err(|e| anyhow!("opening {path}: {e}"))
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
                done.deleted += 1;
                done.bytes += item.size;
            }
        }
        Ok(done)
    }

    /// A recording's game is ranked, or its queue is not known (so it is not held back).
    async fn ranked_or_unknown(&self, file: &str) -> bool {
        let p = PathBuf::from(file);
        let mut info = tokio::task::spawn_blocking(move || describe_recording(&p))
            .await
            .unwrap_or_default();
        self.enrich(&mut info, &self.history(), &mut HashMap::new())
            .await;
        enrich::is_ranked(&info) != Some(false)
    }

    /// Upload a finished video again as a new video, with the current privacy setting.
    pub fn reupload(&self, path: &str) -> bool {
        let privacy = self.config().privacy;
        let ok = self.edit_book(|b| b.reupload(path, &privacy));
        self.wake();
        ok
    }

    pub fn retry(&self, path: &str) -> bool {
        let ok = self.edit_book(|b| b.retry(path));
        self.wake();
        ok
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
        let history = self.history();
        let mut names = HashMap::new();
        let mut rows: Vec<RecordingRow> = Vec::with_capacity(files.len());
        for (p, m) in files {
            let path = p.display().to_string();
            let summary = game_info::read(&p);
            let upload = book.get(&path).cloned();
            let mut info = summary.clone().unwrap_or_else(|| info_from_name(&p));
            self.enrich(&mut info, &history, &mut names).await;
            let title = upload
                .as_ref()
                .and_then(|u| u.title.clone())
                .unwrap_or_else(|| metadata::title(&info));
            let ranked = enrich::is_ranked(&info);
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
                upload,
                path,
                ranked,
            });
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
                    has_summary: false,
                    recording: false,
                    url: e.url(),
                    upload: Some(e.clone()),
                    ranked: None,
                });
            }
        }
        rows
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
            };
        }
        Lookup::NotFound
    }

    // ---- the worker ----

    pub async fn run(self: Arc<Self>, stop: Arc<AtomicBool>) {
        self.running.store(true, Ordering::SeqCst);
        log::info!("youtube: uploader started");
        let mut seen = self.recorder.get().last_file;
        self.settle_legacy().await;
        let mut last_check: Option<Instant> = None;

        while !stop.load(Ordering::SeqCst) {
            // a newly saved game: `last_file` only changes when a recording was saved
            let last = self.recorder.get().last_file;
            if last != seen {
                seen = last.clone();
                if let (true, Some(file)) = (self.config().auto_upload, last) {
                    if self.config().ranked_only && !self.ranked_or_unknown(&file).await {
                        log::info!("youtube: not queued {file}: not a ranked game");
                    } else {
                        match self.enqueue(&file) {
                            Ok(r) => log::info!("youtube: {file}: {r:?}"),
                            Err(e) => log::warn!("youtube: not queued {file}: {e:#}"),
                        }
                    }
                }
            }

            // what YouTube made of finished uploads: every 2 minutes while some are unconfirmed
            if self.signed_in.load(Ordering::SeqCst)
                && last_check.is_none_or(|t| t.elapsed() > Duration::from_secs(120))
            {
                last_check = Some(Instant::now());
                self.check_uploads().await;
            }

            let ready = self.signed_in.load(Ordering::SeqCst)
                && (self.config().while_playing || !self.recorder.busy());
            let next = if ready {
                self.book
                    .lock_or_recover()
                    .next_ready(now())
                    .map(|e| e.path.clone())
            } else {
                None
            };
            if let Some(path) = next {
                self.upload_one(&path, &stop).await;
                *self.current.lock_or_recover() = None;
                continue;
            }

            tokio::select! {
                _ = self.wake.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(3)) => {}
            }
        }
        self.running.store(false, Ordering::SeqCst);
        log::info!("youtube: uploader stopped");
    }

    async fn upload_one(&self, path: &str, stop: &AtomicBool) {
        let file = PathBuf::from(path);
        if let Err(e) = std::fs::metadata(&file) {
            self.edit_book(|b| b.fail(path, &format!("cannot read the file: {e}")));
            return;
        }
        let entry = match self.book.lock_or_recover().get(path).cloned() {
            Some(e) => e,
            None => return,
        };
        let f = file.clone();
        let mut info = match tokio::task::spawn_blocking(move || describe_recording(&f)).await {
            Ok(info) => info,
            Err(e) => {
                self.edit_book(|b| b.fail(path, &format!("describing the recording: {e}")));
                return;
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
            self.edit_book(|b| b.defer(path, "Waiting for the game's LP change", now() + 20));
            return;
        }

        // YouTube removes videos over 15 minutes from channels that are not verified, after the
        // upload has used the quota: hold them until the channel is verified
        let f = file.clone();
        let duration = tokio::task::spawn_blocking(move || edit::probe(&f).map(|v| v.duration))
            .await
            .ok()
            .and_then(|r| r.ok());
        if duration.is_some_and(|d| d > 15.0 * 60.0) && !self.long_uploads_ok().await {
            self.edit_book(|b| {
                b.defer(
                    path,
                    "Waiting for the channel to be verified: YouTube removes videos over 15 minutes until it is                      (youtube.com/verify).",
                    now() + 10 * 60,
                )
            });
            return;
        }

        // the edited copy (loading screen cut, panels), made once and kept until uploaded
        let mut upload_file = file.clone();
        if self.config().edit_video || entry.edit.is_some() {
            match self.edited(path, &entry, &mut info, &lookup).await {
                Ok(Some(e)) => upload_file = PathBuf::from(&e.file),
                Ok(None) => {}
                Err(EditWait::Later(m)) => {
                    self.edit_book(|b| b.defer(path, &m, now() + 10 * 60));
                    return;
                }
                Err(EditWait::Failed(m)) => {
                    log::warn!("youtube: editing {path}: {m}");
                    self.edit_book(|b| {
                        b.retry_later(path, &format!("editing the video: {m}"), now())
                    });
                    return;
                }
            }
        }
        *self.current.lock_or_recover() = None;
        // taken off the queue (✕) while the copy was being made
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
                b.set_session(path, None);
                if let Some(e) = b.entries.iter_mut().find(|e| same_path(&e.path, path)) {
                    e.size = size;
                }
            });
        }
        let meta = metadata::build(&info);
        self.edit_book(|b| b.start(path, &meta.title));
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
            Ok(Some(id)) => {
                log::info!("youtube: uploaded {path}: {}", video_url(&id));
                let edited = self
                    .book
                    .lock_or_recover()
                    .get(path)
                    .and_then(|e| e.edit.clone());
                self.edit_book(|b| {
                    b.done(path, &id, now());
                    b.set_edit(path, None);
                });
                if let Some(thumb) = edited.as_ref().and_then(|e| e.thumb.clone()) {
                    let result = match self.access_token().await {
                        Ok(token) => {
                            upload::set_thumbnail(&self.http, &token, &id, Path::new(&thumb)).await
                        }
                        Err(e) => Err(format!("{e:#}")),
                    };
                    if let Err(m) = result {
                        log::warn!("youtube: thumbnail for {id}: {m}");
                        self.edit_book(|b| {
                            if let Some(e) = b.entries.iter_mut().find(|e| same_path(&e.path, path))
                            {
                                e.message =
                                    Some(format!("Uploaded, but the thumbnail was not set: {m}"));
                            }
                        });
                    } else {
                        log::info!("youtube: thumbnail set for {id}");
                    }
                }
                if let Some(e) = edited {
                    remove_edited(&e);
                }
            }
            Ok(None) => {} // paused or cancelled; the book says which
            Err(UploadError::Quota(m)) => {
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
            Err(UploadError::Fatal(m)) => {
                log::error!("youtube: {path}: {m}");
                self.edit_book(|b| b.fail(path, &m));
            }
            Err(UploadError::Auth(m)) if !self.signed_in.load(Ordering::SeqCst) => {
                self.edit_book(|b| {
                    b.defer(path, &format!("Sign in to YouTube to continue. {m}"), now())
                });
            }
            Err(e) => {
                log::warn!("youtube: {path}: {e}; will retry");
                self.edit_book(|b| b.retry_later(path, &e.to_string(), now()));
            }
        }
    }

    fn set_stage(&self, path: &str, title: &str, stage: &str) {
        *self.current.lock_or_recover() = Some(Progress {
            path: path.to_string(),
            title: title.to_string(),
            sent: 0,
            total: 0,
            bytes_per_sec: 0.0,
            stage: Some(stage.to_string()),
        });
    }

    /// The edited copy to upload, made now if need be; `info` is moved onto its timeline (the
    /// chapters and length, for the description). Ok(None): upload the recording as it is.
    async fn edited(
        &self,
        path: &str,
        entry: &UploadEntry,
        info: &mut GameInfo,
        lookup: &Lookup,
    ) -> Result<Option<Edited>, EditWait> {
        let video_time = info.game_start_s.is_some();
        if let Some(e) = entry.edit.clone().filter(|e| Path::new(&e.file).is_file()) {
            shift_info(info, &e, video_time);
            return Ok(Some(e));
        }
        let title = metadata::title(info);
        self.edit_book(|b| b.processing(path));
        self.set_stage(path, &title, "Getting the game's data from Riot…");

        // the overlay's data: none when the game is not known to Match Stats or Riot
        let mut page: Option<(serde_json::Value, overlay::Lane, Vec<overlay::Notice>)> = None;
        if let Lookup::Found {
            game_id,
            champion_id,
            ..
        } = lookup
        {
            match self.game_data(*game_id).await {
                Ok(game) => match overlay::lane(&game["match"], *champion_id) {
                    Some(lane) => {
                        let st = self
                            .static_data(game["match"]["gameVersion"].as_str().unwrap_or(""))
                            .await
                            .map_err(|e| EditWait::Failed(format!("Data Dragon: {e:#}")))?;
                        let notices = overlay::notices(&game["timeline"], &lane, |i| st.is_completed(i));
                        let mut data = overlay::page_data(&game, &lane, &notices, &st);
                        data["thumb"] = json!({
                            "result": info.result,
                            "lp": metadata::thumb_change_text(info),
                            // "Gold III, 1 LP": the rank after the game
                            "rank": info.rank_after,
                            // "Name#TAG" when played on an alt account
                            "alt": info.alt_account,
                        });
                        page = Some((data, lane, notices));
                    }
                    None => log::warn!("youtube: {path}: champion {champion_id} not in game {game_id}"),
                },
                Err(RiotError::NoKey) => {
                    return Err(EditWait::Later("Waiting for a Riot API key (YouTube page) to draw the overlay".into()))
                }
                Err(RiotError::KeyRejected) => {
                    return Err(EditWait::Later(
                        "Riot did not accept the API key; paste a fresh one on the YouTube page to continue".into(),
                    ))
                }
                Err(RiotError::NotFound(id)) => log::warn!("youtube: {path}: Riot has no game {id}; no overlay"),
                Err(e) => return Err(EditWait::Failed(e.to_string())),
            }
        } else {
            log::info!(
                "youtube: {path}: game not found in Match Stats; cutting the loading screen only"
            );
        }

        self.set_stage(path, &title, "Editing the video (loading screen, panels)…");
        let src = PathBuf::from(path);
        let known_start = info.game_start_s;
        let chapters: Vec<(f64, String)> = info
            .chapters
            .iter()
            .map(|c| (c.start, c.title.clone()))
            .collect();
        let job =
            tokio::task::spawn_blocking(move || make_edited(&src, known_start, chapters, page))
                .await
                .map_err(|e| EditWait::Failed(e.to_string()))?;
        let edited = match job {
            Ok(e) => e,
            Err(e) => return Err(EditWait::Failed(format!("{e:#}"))),
        };
        log::info!(
            "youtube: edited {path} -> {} (cut {:.1} s)",
            edited.file,
            edited.cut
        );
        self.edit_book(|b| {
            b.set_edit(path, Some(edited.clone()));
            b.set_session(path, None);
        });
        shift_info(info, &edited, video_time);
        Ok(Some(edited))
    }

    /// Riot's data for a game: the match and its timeline.
    async fn game_data(&self, game_id: i64) -> Result<serde_json::Value, RiotError> {
        let platform = self
            .platform(game_id)
            .await
            .map_err(|e| RiotError::Other(format!("{e:#}")))?;
        let key = vault::riot_api_key().ok().flatten();
        riot::game(
            &self.http,
            key.as_deref(),
            &self.cache_dir.join("matches"),
            &platform,
            game_id,
        )
        .await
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
            let token = match self.access_token().await {
                Ok(t) => t,
                Err(e) => {
                    return Err(if e.downcast_ref::<SignedOut>().is_some() {
                        UploadError::Auth(e.to_string())
                    } else {
                        UploadError::Retry(format!("{e:#}"))
                    })
                }
            };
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
                    self.edit_book(|b| b.set_session(path, None));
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
                self.edit_book(|b| b.set_session(path, Some(uri.clone())));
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
            self.edit_book(|b| b.progress(path, offset));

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
            if self.recorder.busy() && !self.config().while_playing {
                self.edit_book(|b| b.defer(path, "Paused while a game is recorded", now()));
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
                            if cancel || stop.load(Ordering::SeqCst) || (self.recorder.busy() && !self.config().while_playing) {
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

/// Move a recording's description onto the edited copy's timeline.
fn shift_info(info: &mut GameInfo, e: &Edited, video_time: bool) {
    let chapters: Vec<(f64, String)> = info
        .chapters
        .iter()
        .map(|c| (c.start, c.title.clone()))
        .collect();
    let shifted = edit::shift_chapters(&chapters, e.cut, e.game_start.unwrap_or(e.cut), video_time);
    for (c, (t, title)) in info.chapters.iter_mut().zip(
        shifted
            .iter()
            .chain(std::iter::repeat(&(f64::NAN, String::new()))),
    ) {
        c.start = *t;
        c.title = title.clone();
    }
    info.chapters.retain(|c| c.start.is_finite());
    info.duration_s = (info.duration_s - e.cut).max(0.0);
}

fn remove_edited(e: &Edited) {
    for f in std::iter::once(&e.file).chain(e.thumb.as_ref()) {
        let f = Path::new(f);
        if f.exists() {
            match std::fs::remove_file(f) {
                Ok(()) => log::info!("youtube: removed {}", f.display()),
                Err(err) => log::warn!("youtube: removing {}: {err}", f.display()),
            }
        }
    }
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

/// Where edited copies are made: a folder beside the recordings, on the same drive.
fn edit_dir(src: &Path) -> PathBuf {
    src.parent()
        .unwrap_or(Path::new("."))
        .join(".overseer-upload")
}

/// Cut the loading screen and draw the panels (blocking: ffmpeg and Edge).
fn make_edited(
    src: &Path,
    known_start: Option<f64>,
    chapters: Vec<(f64, String)>,
    page: Option<(serde_json::Value, overlay::Lane, Vec<overlay::Notice>)>,
) -> Result<Edited> {
    let info = edit::probe(src)?;
    let kf = edit::keyframes(src)?;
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
    if let Some((data, _, _)) = &page {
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
    };
    let made = edit::make(&job, &info);
    let _ = std::fs::remove_dir_all(&work);
    made?;
    Ok(Edited {
        file: out.display().to_string(),
        cut,
        game_start,
        thumb,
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
            )
        })
        .await
        .unwrap()
        .unwrap();
        println!("edited in {:.0} s: {e:?}", t.elapsed().as_secs_f64());
    }
}
