use super::*;
use crate::domain::match_stats_store::replays::PENDING;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

const ID: i64 = 8_087_953_312;

/// A League client whose answers the test sets.
struct FakeClient {
    folder: PathBuf,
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
        self.folder.join(format!("EUW1-{id}.rofl"))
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
            "/lol-replays/v1/rofls/path" => json!(self.folder.to_string_lossy()),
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
    async fn patch(&self, _: &str, _: Option<&Value>) -> Result<Option<Value>> {
        unreachable!()
    }
    async fn delete(&self, _: &str) -> Result<Option<Value>> {
        unreachable!("replays are never deleted")
    }
}

struct Rig {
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

impl Rig {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("overseer-replays-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let client = Arc::new(FakeClient {
            folder,
            open: AtomicBool::new(true),
            phase: Mutex::new("Lobby".into()),
            state: Mutex::new(None),
            history: Mutex::new(Vec::new()),
            posts: Mutex::new(Vec::new()),
        });
        let store = Arc::new(MatchStatsStore::in_memory().unwrap());
        let service = ReplayService::new(client.clone(), store.clone(), Box::new(|| true));
        Self {
            client,
            store,
            service,
            now: 1_000_000_000_000,
        }
    }

    /// Overseer restarted: a new service on the same database.
    fn restart(&mut self) {
        self.service =
            ReplayService::new(self.client.clone(), self.store.clone(), Box::new(|| true));
    }

    /// Lets `ms` go by with a round every ten seconds.
    async fn pass(&mut self, ms: i64) {
        let end = self.now + ms;
        while self.now < end {
            self.now += POLL;
            self.service.tick(self.now).await.unwrap();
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

#[tokio::test]
async fn a_stuck_download_is_asked_for_again_with_growing_gaps() {
    let mut t = Rig::new("stuck");
    t.service.note_game(ID, 420, t.now).await.unwrap();
    t.client.set(Some("downloading"));
    t.pass(HOUR).await;
    // at 0, 3.5, 7.5, 12.5, 20.5, 33.5 and 56.5 minutes
    let first_hour = t.client.downloads();
    assert_eq!(first_hour, 7);
    t.pass(6 * HOUR).await;
    let later = t.client.downloads() - first_hour;
    assert!((5..=8).contains(&later), "{later}");
    assert_eq!(t.row(ID).status, PENDING);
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
    t.pass(20 * SECOND).await;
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
    let off = ReplayService::new(t.client.clone(), t.store.clone(), Box::new(|| false));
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
    let service = ReplayService::new(Arc::new(api), store.clone(), Box::new(|| true));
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
