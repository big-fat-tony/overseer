use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

const ID: i64 = 1_000_000_001;
/// When the games of the client's match history started.
const CREATED: i64 = 900_000_000_000;

/// A League client whose answers the test sets.
struct FakeClient {
    /// The client's default folder.
    folder: PathBuf,
    /// The folder in the client's settings, when one is set.
    chosen: Mutex<Option<String>>,
    open: AtomicBool,
    phase: Mutex<String>,
    state: Mutex<Option<&'static str>>,
    history: Mutex<Vec<(i64, &'static str)>>,
    posts: Mutex<Vec<String>>,
}

impl FakeClient {
    fn set(&self, state: Option<&'static str>) {
        *self.state.lock().unwrap() = state;
    }
    fn downloads(&self) -> usize {
        let posts = self.posts.lock().unwrap();
        posts.iter().filter(|p| p.contains("/download")).count()
    }
    fn file(&self, id: i64) -> PathBuf {
        PathBuf::from(self.path()).join(format!("EUW1-{id}.rofl"))
    }
    fn path(&self) -> String {
        let chosen = self.chosen.lock().unwrap().clone();
        chosen.unwrap_or_else(|| self.folder.to_string_lossy().into_owned())
    }
    fn choose(&self, folder: &Path) {
        std::fs::create_dir_all(folder).unwrap();
        *self.chosen.lock().unwrap() = Some(folder.to_string_lossy().into_owned());
    }
}

#[async_trait::async_trait]
impl LcuApiPort for FakeClient {
    async fn get(&self, path: &str) -> Result<Value> {
        if !self.open.load(Ordering::SeqCst) {
            return Err(anyhow!("closed"));
        }
        Ok(match path {
            "/lol-gameflow/v1/gameflow-phase" => json!(*self.phase.lock().unwrap()),
            "/lol-chat/v1/me" => json!({ "platformId": "EUW1" }),
            "/lol-replays/v1/configuration" => json!({ "gameVersion": "16.24.846.9498" }),
            "/lol-replays/v1/rofls/path" => json!(self.path()),
            "/lol-replays/v1/rofls/path/default" => json!(self.folder.to_string_lossy()),
            "/lol-settings/v2/local/lol-replays" => {
                json!({ "data": { "dontShowEogUsageTip": true }, "schemaVersion": 1 })
            }
            p if p.starts_with("/lol-match-history/v1/games/") => {
                let id: i64 = p.rsplit('/').next().unwrap().parse().unwrap();
                let history = self.history.lock().unwrap();
                let Some((id, v)) = history.iter().find(|h| h.0 == id) else {
                    return Err(anyhow!("404"));
                };
                json!({ "gameId": id, "queueId": 420, "gameVersion": v, "gameCreation": CREATED })
            }
            p if p.starts_with("/lol-match-history/") => {
                let games: Vec<Value> = (self.history.lock().unwrap().iter())
                    .map(|(id, v)| {
                        json!({ "gameId": id, "platformId": "EUW1", "queueId": 420, "gameVersion": v })
                    })
                    .collect();
                json!({ "games": { "games": games } })
            }
            p if p.starts_with("/lol-replays/v1/metadata/") => match *self.state.lock().unwrap() {
                Some(s) => json!({ "state": s, "downloadProgress": 0 }),
                None => return Err(anyhow!("404")),
            },
            p => return Err(anyhow!("unexpected GET {p}")),
        })
    }
    async fn post(&self, path: &str, _: Option<&Value>) -> Result<Option<Value>> {
        self.posts.lock().unwrap().push(path.to_string());
        Ok(None)
    }
    async fn put(&self, _: &str, _: Option<&Value>) -> Result<Option<Value>> {
        unreachable!()
    }
    async fn patch(&self, path: &str, body: Option<&Value>) -> Result<Option<Value>> {
        assert_eq!(path, "/lol-settings/v2/local/lol-replays");
        let folder = body.unwrap()["data"]["replays-folder-path"].as_str();
        *self.chosen.lock().unwrap() = Some(folder.unwrap().to_string());
        Ok(None)
    }
    async fn delete(&self, _: &str) -> Result<Option<Value>> {
        unreachable!("replays are never deleted")
    }
}

/// What the app around the service remembers and shows.
struct FakeHost {
    wanted: bool,
    own: PathBuf,
    previous: Mutex<Option<String>>,
    troubles: Mutex<Vec<Option<TroubleKind>>>,
}

impl ReplayHost for Arc<FakeHost> {
    fn wanted(&self) -> bool {
        self.wanted
    }
    fn folder(&self) -> PathBuf {
        self.own.clone()
    }
    fn previous_folder(&self) -> Option<String> {
        self.previous.lock().unwrap().clone()
    }
    fn remember_previous_folder(&self, folder: &str) {
        *self.previous.lock().unwrap() = Some(folder.to_string());
    }
    fn trouble(&self, trouble: Option<&ReplayTrouble>) {
        self.troubles.lock().unwrap().push(trouble.map(|t| t.kind));
    }
}

fn host(own: PathBuf, wanted: bool) -> Arc<FakeHost> {
    Arc::new(FakeHost {
        wanted,
        own,
        previous: Mutex::new(None),
        troubles: Mutex::new(Vec::new()),
    })
}

struct Rig {
    host: Arc<FakeHost>,
    client: Arc<FakeClient>,
    store: Arc<MatchStatsStore>,
    service: Arc<ReplayService>,
    now: i64,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.client.folder);
    }
}

/// Of this test alone: the app's own would be shared by all tests of the program.
fn requests() -> &'static Requests {
    Box::leak(Box::default())
}

impl Rig {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("overseer-replays-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let host = host(folder.join("own"), true);
        let client = Arc::new(FakeClient {
            folder,
            chosen: Mutex::new(None),
            open: AtomicBool::new(true),
            phase: Mutex::new("Lobby".into()),
            state: Mutex::new(None),
            history: Mutex::new(Vec::new()),
            posts: Mutex::new(Vec::new()),
        });
        let store = Arc::new(MatchStatsStore::in_memory().unwrap());
        let service = ReplayService::new(
            client.clone(),
            store.clone(),
            Box::new(host.clone()),
            requests(),
        );
        Self {
            host,
            client,
            store,
            service,
            now: 1_000_000_000_000,
        }
    }

    /// Overseer restarted: a new service on the same database.
    fn restart(&mut self) {
        self.service = ReplayService::new(
            self.client.clone(),
            self.store.clone(),
            Box::new(self.host.clone()),
            requests(),
        );
    }

    /// Lets `ms` go by with a round every ten seconds.
    async fn pass(&mut self, ms: i64) {
        let end = self.now + ms;
        while self.now < end {
            self.now += POLL;
            self.service.tick(self.now).await.unwrap();
        }
    }

    /// As `ReplayService::run` does it: ten seconds after a round with something to do, else thirty.
    async fn pass_as_the_app(&mut self, ms: i64) {
        let end = self.now + ms;
        while self.now < end {
            let busy = self.service.tick(self.now).await.unwrap();
            self.now += if busy { POLL } else { 30 * SECOND };
        }
    }

    fn row(&self, id: i64) -> Replay {
        self.store.replay(id).unwrap().unwrap()
    }
}

/// A file with the layout `complete_replay_version` checks.
fn rofl() -> Vec<u8> {
    let mut b = b"RIOT\x02\0\0\0\0\0\0\0\0\0\x0d16.24.846.949".to_vec();
    b.resize(500, 7);
    let meta = br#"{"gameLength":1,"statsJson":"[]"}"#;
    b.extend_from_slice(meta);
    b.extend_from_slice(&u32::try_from(meta.len()).unwrap().to_le_bytes());
    b
}

#[tokio::test]
async fn a_finished_game_is_downloaded_once() {
    let mut t = Rig::new("once");
    *t.client.phase.lock().unwrap() = "InProgress".into();
    t.service.note_game(ID, 420, t.now).await.unwrap();
    t.pass(5 * MINUTE).await;
    assert!(t.client.posts.lock().unwrap().is_empty(), "asked mid-game");

    *t.client.phase.lock().unwrap() = "EndOfGame".into();
    t.pass(MINUTE).await;
    assert!(t.client.posts.lock().unwrap()[0].ends_with("/create"));
    t.client.set(Some("missingOrExpired"));
    t.pass(5 * MINUTE).await;
    assert_eq!(t.client.downloads(), 0);

    t.client.set(Some("download"));
    while t.client.downloads() == 0 {
        t.pass(POLL).await;
        assert!(t.row(ID).tries < 10, "never asked");
    }

    // half the file, then all of it
    t.client.set(Some("downloading"));
    std::fs::write(t.client.file(ID), &rofl()[..300]).unwrap();
    t.pass(2 * MINUTE).await;
    assert_eq!(t.row(ID).status, PENDING);
    std::fs::write(t.client.file(ID), rofl()).unwrap();
    t.client.set(Some("watch"));
    t.pass(20 * SECOND).await;
    let row = t.row(ID);
    assert_eq!(row.status, DONE);
    assert_eq!(row.patch.as_deref(), Some("16.24"));
    assert_eq!(row.path.map(PathBuf::from), Some(t.client.file(ID)));

    // never again, also after a restart with the game in match history
    *t.client.history.lock().unwrap() = vec![(ID, "16.24.846.9498")];
    t.restart();
    t.pass(HOUR).await;
    assert_eq!(t.client.downloads(), 1);
}

#[tokio::test]
async fn a_slow_download_is_noticed_within_a_minute() {
    let mut t = Rig::new("slow");
    t.service.note_game(ID, 420, t.now).await.unwrap();
    t.client.set(Some("downloading"));
    t.pass(5 * HOUR).await;
    std::fs::write(t.client.file(ID), rofl()).unwrap();
    t.client.set(Some("watch"));
    t.pass(80 * SECOND).await;
    assert_eq!(t.row(ID).status, DONE);
}

/// What happened on 2026-12-26: Windows kept the client from saving anything, and asking for
/// game after game used up Riot's limit.
#[tokio::test]
async fn a_blocked_folder_holds_up_every_download_and_is_told_once() {
    let mut t = Rig::new("blocked");
    for id in 1..=14 {
        t.service.note_game(id, 420, t.now).await.unwrap();
    }
    t.client.set(Some("downloading"));
    t.pass(3 * MINUTE).await;
    assert_eq!(t.client.downloads(), 1);
    assert!(t.service.trouble().is_none());
    t.pass(MINUTE).await;
    assert_eq!(t.service.trouble().unwrap().kind, TroubleKind::Blocked);
    // after 15, 30, 60 and then every 120 minutes, whatever the number of games
    t.pass(HOUR).await;
    assert_eq!(t.client.downloads(), 3);
    t.pass_as_the_app(24 * HOUR).await;
    let day = t.client.downloads();
    assert!((13..=17).contains(&day), "{day}");

    // the user lets the client through: this download works, and the rest follow
    t.client.set(Some("download"));
    t.service.change_trouble(Session::clear_hold);
    t.store.retry_replays_now("EUW1", t.now).unwrap();
    t.pass(20 * SECOND).await;
    assert_eq!(t.client.downloads(), day + 1);
    std::fs::write(t.client.file(14), rofl()).unwrap();
    t.pass(MINUTE).await;
    assert_eq!(t.row(14).status, DONE);
    assert_eq!(t.client.downloads(), day + 2);
    assert_eq!(t.host.troubles.lock().unwrap().last(), Some(&None));
}

#[tokio::test]
async fn riots_limit_holds_up_every_download_for_an_hour_then_is_tried_again() {
    let mut t = Rig::new("limit");
    t.service.note_game(1, 420, t.now).await.unwrap();
    t.service.note_game(2, 420, t.now).await.unwrap();
    t.client.set(Some("maxLimitReached"));
    t.pass(HOUR).await;
    assert_eq!(t.client.downloads(), 1);
    assert_eq!(t.service.trouble().unwrap().kind, TroubleKind::Limited);
    // a restarted client doesn't lift it
    t.client.open.store(false, Ordering::SeqCst);
    t.pass(10 * SECOND).await;
    t.client.open.store(true, Ordering::SeqCst);
    t.pass(20 * SECOND).await;
    assert_eq!(t.client.downloads(), 1);
    // the state stays as it is until the download is asked for again
    t.pass(15 * MINUTE).await;
    assert_eq!(t.client.downloads(), 2);
}

#[tokio::test]
async fn at_most_eight_downloads_are_asked_for_in_an_hour() {
    let mut t = Rig::new("cap");
    for id in 1..=12 {
        t.service.note_game(id, 420, t.now).await.unwrap();
    }
    t.client.set(Some("download"));
    let start = t.now;
    while t.now - start < 50 * MINUTE {
        t.pass(POLL).await;
        for id in 1..=12 {
            if t.row(id).requested_at.is_some() {
                std::fs::write(t.client.file(id), rofl()).unwrap();
            }
        }
    }
    assert_eq!(t.client.downloads(), 8);
    assert!(t.service.trouble().is_none());
}

#[tokio::test]
async fn the_client_is_given_overseers_folder_once() {
    let mut t = Rig::new("folder");
    let default = t.client.path();
    // downloaded before, but not known to overseer
    std::fs::write(t.client.file(5), rofl()).unwrap();
    let old = t.client.file(5);
    t.service.note_game(5, 420, t.now).await.unwrap();
    t.client.set(Some("download"));
    t.pass(20 * SECOND).await;
    let own = t.host.own.to_string_lossy().replace('\\', "/");
    assert_eq!(t.client.path(), own);
    assert!(t.host.own.is_dir());
    assert_eq!(t.host.previous_folder(), Some(default));
    // the old file stays where it is, and is known there
    assert_eq!(t.row(5).status, DONE);
    assert_eq!(t.row(5).path.map(PathBuf::from), Some(old.clone()));
    assert!(old.is_file());
    assert_eq!(t.client.downloads(), 0);

    // the user picks another folder, or the old one: it stays
    for folder in [t.client.folder.join("mine"), t.client.folder.clone()] {
        t.client.choose(&folder);
        t.restart();
        t.pass(2 * HOUR).await;
        assert_eq!(t.client.path(), folder.to_string_lossy());
    }
}

#[tokio::test]
async fn a_folder_the_user_chose_before_is_left_alone() {
    let mut t = Rig::new("chosen");
    let mine = t.client.folder.join("mine");
    t.client.choose(&mine);
    t.pass(HOUR).await;
    assert_eq!(t.client.path(), mine.to_string_lossy());
    assert_eq!(t.host.previous_folder(), None);
}

#[tokio::test]
async fn another_folder_ends_the_wait() {
    let mut t = Rig::new("moved");
    t.service.note_game(ID, 420, t.now).await.unwrap();
    t.client.set(Some("downloading"));
    t.pass(5 * HOUR).await;
    assert!(t.service.trouble().is_some());
    let before = t.client.downloads();
    t.client.choose(&t.client.folder.join("mine"));
    t.pass(20 * MINUTE).await;
    assert!(t.client.downloads() > before);
}

#[tokio::test]
async fn a_client_restart_tries_a_stuck_replay_at_once() {
    let mut t = Rig::new("reconnect");
    t.service.note_game(ID, 420, t.now).await.unwrap();
    t.client.set(Some("downloading"));
    t.pass(5 * HOUR).await;
    let before = t.client.downloads();
    t.client.open.store(false, Ordering::SeqCst);
    t.pass(MINUTE).await;
    assert_eq!(t.client.downloads(), before);
    t.client.open.store(true, Ordering::SeqCst);
    t.client.set(Some("download"));
    t.pass(10 * SECOND).await;
    assert_eq!(t.client.downloads(), before + 1);
}

#[tokio::test]
async fn a_pending_game_survives_an_overseer_restart() {
    let mut t = Rig::new("restart");
    t.service.note_game(ID, 420, t.now).await.unwrap();
    t.restart();
    t.client.set(Some("download"));
    t.pass(10 * SECOND).await;
    assert_eq!(t.client.downloads(), 1);
}

#[tokio::test]
async fn missed_games_of_this_patch_are_caught_up_on_newest_first() {
    let mut t = Rig::new("missed");
    let mut history: Vec<_> = (0..15).map(|i| (200 - i, "16.24.846.9498")).collect();
    history[1].1 = "16.23.1.1";
    *t.client.history.lock().unwrap() = history;
    // one of them is on disk already
    std::fs::write(t.client.file(200), rofl()).unwrap();
    t.client.set(Some("download"));
    t.pass(10 * SECOND).await;
    assert_eq!(t.row(200).status, DONE);
    assert_eq!(t.client.downloads(), 0);
    assert!(t.store.replay(199).unwrap().is_none(), "older patch");
    assert_eq!(t.store.pending_replays("EUW1").unwrap().len(), 8);
    t.pass(MINUTE).await;
    let posts = t.client.posts.lock().unwrap().clone();
    assert_eq!(posts, ["/lol-replays/v1/rofls/198/download/graceful"]);
}

#[tokio::test]
async fn unsupported_is_final_and_missing_is_after_a_day() {
    let mut t = Rig::new("final");
    t.service.note_game(1, 0, t.now).await.unwrap();
    t.client.set(Some("unsupported"));
    t.pass(10 * SECOND).await;
    assert_eq!(t.row(1).status, UNAVAILABLE);

    t.service.note_game(2, 420, t.now).await.unwrap();
    t.client.set(Some("lost"));
    t.pass(23 * HOUR).await;
    assert_eq!(t.row(2).status, PENDING);
    t.pass(3 * HOUR).await;
    assert_eq!(t.row(2).status, UNAVAILABLE);
    assert_eq!(t.client.downloads(), 0);
}

#[tokio::test]
async fn nothing_happens_when_turned_off() {
    let t = Rig::new("off");
    let off = ReplayService::new(
        t.client.clone(),
        t.store.clone(),
        Box::new(host(t.client.folder.join("own"), false)),
        requests(),
    );
    *t.client.history.lock().unwrap() = vec![(ID, "16.24.846.9498")];
    off.note_game(ID, 420, t.now).await.unwrap();
    assert!(!off.tick(t.now).await.unwrap());
    assert!(t.store.replay(ID).unwrap().is_none());
}

#[test]
fn a_cut_off_file_is_not_complete() {
    let t = Rig::new("whole");
    let file = t.client.file(1);
    std::fs::write(&file, rofl()).unwrap();
    assert_eq!(
        complete_replay_version(&file).as_deref(),
        Some("16.24.846.949")
    );
    std::fs::write(&file, &rofl()[..510]).unwrap();
    assert_eq!(complete_replay_version(&file), None);
    std::fs::write(&file, b"").unwrap();
    assert_eq!(complete_replay_version(&file), None);
}

fn live() -> (Arc<MatchStatsStore>, Arc<ReplayService>) {
    use crate::adapters::inbound::league_lockfile_provider::LeagueLockfileProvider;
    use crate::adapters::outbound::lcu_api::LcuApiAdapter;
    let api = LcuApiAdapter::new(Arc::new(LeagueLockfileProvider::new(None))).unwrap();
    let store = Arc::new(MatchStatsStore::in_memory().unwrap());
    let service = ReplayService::new(
        Arc::new(api),
        store.clone(),
        Box::new(host(std::env::temp_dir(), true)),
        requests(),
    );
    (store, service)
}

#[tokio::test]
#[ignore = "needs the League client; only reads"]
async fn live_catch_up() {
    let (store, service) = live();
    service.catch_up(now_ms()).await.unwrap();
    let platform = service.platform().await.unwrap();
    for r in store.pending_replays(&platform).unwrap() {
        println!("{r:?}");
    }
}

/// `OVERSEER_LIVE_GAME=<game id>`: downloads that game's replay, giving it a minute and a half.
#[tokio::test]
#[ignore = "needs the League client; downloads one replay"]
async fn live_download() {
    let id: i64 = std::env::var("OVERSEER_LIVE_GAME")
        .expect("OVERSEER_LIVE_GAME")
        .parse()
        .unwrap();
    let (store, service) = live();
    service.note_game(id, 420, now_ms()).await.unwrap();
    *service.session.lock().unwrap() = Session {
        platform: Some(service.platform().await.unwrap()),
        caught_up_at: now_ms(),
        ..Session::default()
    };
    for _ in 0..18 {
        service.tick(now_ms()).await.unwrap();
        let r = store.replay(id).unwrap().unwrap();
        println!("{r:?}");
        if r.status != PENDING {
            break;
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
    assert_eq!(store.replay(id).unwrap().unwrap().status, DONE);
}

/// The user opens a game overseer never noted, with "Download the replay after each game" off.
#[tokio::test]
async fn a_game_the_user_wants_to_see_is_downloaded() {
    let mut t = Rig::new("wanted");
    t.host = host(t.client.folder.join("own"), false);
    t.restart();
    let ask = |t: &Rig| {
        let service = t.service.clone();
        async move { service.fetch(ID, Some(CREATED), false).await.unwrap() }
    };
    t.client.open.store(false, Ordering::SeqCst);
    assert_eq!(ask(&t).await, Fetch::NoClient);
    t.client.open.store(true, Ordering::SeqCst);
    assert_eq!(
        ask(&t).await,
        Fetch::OtherServer(None),
        "not in this history"
    );
    *t.client.history.lock().unwrap() = vec![(ID, "16.24.846.9498"), (5, "16.24.846.9498")];
    *t.client.phase.lock().unwrap() = "InProgress".into();
    assert_eq!(ask(&t).await, Fetch::Playing);
    *t.client.phase.lock().unwrap() = "Lobby".into();

    t.client.set(Some("download"));
    assert_eq!(ask(&t).await, Fetch::Busy(0));
    t.now = now_ms();
    t.pass(MINUTE).await;
    assert_eq!(t.client.downloads(), 1);
    std::fs::write(t.client.file(ID), rofl()).unwrap();
    t.client.set(Some("watch"));
    t.pass(MINUTE).await;
    assert_eq!(ask(&t).await, Fetch::Done);
    assert!(
        t.store.replay(5).unwrap().is_none(),
        "only the one asked for"
    );
}

#[tokio::test]
async fn a_replay_that_is_gone_is_said_to_be_gone_within_a_minute() {
    let mut t = Rig::new("gone");
    *t.client.history.lock().unwrap() = vec![(ID, "16.20.1.1")];
    t.client.set(Some("missingOrExpired"));
    let ask = |t: &Rig, again| {
        let service = t.service.clone();
        async move { service.fetch(ID, Some(CREATED), again).await.unwrap() }
    };
    assert_eq!(ask(&t, false).await, Fetch::Busy(0));
    t.now = now_ms();
    t.pass(MINUTE).await;
    assert_eq!(ask(&t, false).await, Fetch::Gone);
    assert_eq!(t.client.downloads(), 0);
    // another try starts over
    assert_eq!(ask(&t, true).await, Fetch::Busy(0));
}

#[tokio::test]
async fn a_game_of_another_server_is_not_looked_for_on_this_one() {
    let t = Rig::new("server");
    t.store.add_replay(ID, "EUN1", 420, None, 0).unwrap();
    let fetch = t.service.fetch(ID, None, false).await.unwrap();
    assert_eq!(fetch, Fetch::OtherServer(Some("EUN1".into())));
    // the same number, but this server's game of it was at another time
    *t.client.history.lock().unwrap() = vec![(5, "16.24.846.9498")];
    let fetch = t
        .service
        .fetch(5, Some(CREATED + DAY), false)
        .await
        .unwrap();
    assert_eq!(fetch, Fetch::OtherServer(None));
}
