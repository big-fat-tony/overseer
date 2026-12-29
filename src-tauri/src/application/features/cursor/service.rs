//! The switch, the game being played, and the thread that looks at the mouse.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Context, Result};
use tokio::time::{sleep, timeout};

use super::files;
use super::format::{Action, Tick};
use super::keys;
use super::settings;
use super::watch::{self, Heard, Look, World};
use crate::adapters::outbound::game_window;
use crate::adapters::outbound::live_client_api::LiveClientApi;
use crate::adapters::outbound::mouse::Mouse;
use crate::application::features::recorder::session::current_game;
use crate::application::features::wad_swap::service::{game_root, WadSwapService};
use crate::domain::ports::LcuApiPort;
use crate::domain::sync_ext::LockExt;

/// Between two looks: 60 a second.
const EVERY: Duration = Duration::from_micros(16_667);
const IDLE: Duration = Duration::from_secs(2);
/// The game's window may be gone for so many seconds before the run ends.
const GONE: u32 = 10;

pub struct MouseService {
    /// The switch, asked again and again.
    wanted: Box<dyn Fn() -> bool + Send + Sync>,
    dir: PathBuf,
    lcu: Arc<dyn LcuApiPort>,
    /// Knows where League is.
    league: Arc<WadSwapService>,
    trouble: Mutex<Option<String>>,
    keys_trouble: Arc<Mutex<Option<String>>>,
}

impl MouseService {
    pub fn new(
        wanted: Box<dyn Fn() -> bool + Send + Sync>,
        dir: PathBuf,
        lcu: Arc<dyn LcuApiPort>,
        league: Arc<WadSwapService>,
    ) -> Arc<Self> {
        Arc::new(Self {
            wanted,
            dir,
            lcu,
            league,
            trouble: Mutex::new(None),
            keys_trouble: Arc::default(),
        })
    }

    /// Why the last game's mouse was not saved, or not to its end.
    pub fn trouble(&self) -> Option<String> {
        self.trouble.lock_or_recover().clone()
    }

    /// Why the camera's keys, or some of them, were not saved in the last game.
    pub fn keys_trouble(&self) -> Option<String> {
        self.keys_trouble.lock_or_recover().clone()
    }

    pub async fn run(self: Arc<Self>) {
        let live = LiveClientApi::new();
        let mut on = false;
        loop {
            if (self.wanted)() != on {
                on = !on;
                log::info!("mouse recording: {}", if on { "on" } else { "off" });
            }
            if on && game_window::exists() {
                // (not in a replay: there nobody is the active player)
                if live.active_player_name().await.is_ok() {
                    self.play(&live).await;
                }
            } else if self.dir.exists() {
                let dir = self.dir.clone();
                let _ = tokio::task::spawn_blocking(move || files::keep_left_over(&dir)).await;
            }
            sleep(IDLE).await;
        }
    }

    async fn play(&self, live: &LiveClientApi) {
        let result = self.record(live).await;
        let failed = result.is_err();
        *self.trouble.lock_or_recover() = result.err().map(|e| {
            log::warn!("mouse recording: stopped: {e:#}");
            format!("{e:#}")
        });
        // not again and again in the same game
        while failed && game_window::exists() {
            sleep(IDLE).await;
        }
    }

    async fn record(&self, live: &LiveClientApi) -> Result<()> {
        std::fs::create_dir_all(&self.dir).context("could not make the folder")?;
        let began = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
        let part = files::part(&self.dir, began);
        let file = File::create_new(&part).context("could not make the file")?;
        let zero = Instant::now();
        let (tell, heard) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("mouse".into())
            .spawn(move || look_on(file, zero, began, heard))
            .context("could not begin")?;

        tauri::async_runtime::spawn(tell_settings(
            self.league.clone(),
            tell.clone(),
            self.keys_trouble.clone(),
        ));
        self.listen(live, zero, &tell, || thread.is_finished())
            .await;
        let _ = tell.send(Heard::Stop);
        tokio::task::spawn_blocking(move || {
            let looked = match thread.join() {
                Ok(r) => r.context("could not write the file"),
                Err(_) => Err(anyhow!("it broke off")),
            };
            // what there is up to then is good, whatever happened
            let kept = files::keep(&part).context("could not keep the file");
            looked.and(kept)
        })
        .await?
    }

    /// Asks the game for its time once a second and the League client for the match, until the game
    /// is over, the switch is off or nobody listens any more.
    async fn listen(
        &self,
        live: &LiveClientApi,
        zero: Instant,
        tell: &Sender<Heard>,
        over: impl Fn() -> bool,
    ) {
        let ms = |d: Duration| d.as_millis() as u32;
        let (mut known, mut gone, mut n) = (false, 0, 0u32);
        while (self.wanted)() && gone < GONE && !over() {
            let asked = zero.elapsed();
            if let Ok(t) = live.game_time().await {
                let took = zero.elapsed() - asked;
                let _ = tell.send(Heard::Tick(Tick {
                    t: ms(asked + took / 2),
                    game_ms: (t * 1000.) as u32,
                    took: ms(took),
                }));
            }
            if !known && n.is_multiple_of(5) {
                let game = timeout(Duration::from_secs(1), current_game(self.lcu.as_ref()));
                if let Some(id) = game.await.ok().flatten().and_then(|g| g.game_id) {
                    known = tell.send(Heard::Match(id as u64)).is_ok();
                }
            }
            gone = if game_window::exists() { 0 } else { gone + 1 };
            n += 1;
            sleep(Duration::from_secs(1)).await;
        }
    }
}

/// Once, beside the rest: finding League may take a moment. Without the settings the recording is
/// as good as it was.
async fn tell_settings(
    league: Arc<WadSwapService>,
    tell: Sender<Heard>,
    trouble: Arc<Mutex<Option<String>>>,
) {
    let Some(install) = league.league_folder().await else {
        *trouble.lock_or_recover() = keys::Keys::default().trouble();
        return;
    };
    let _ = tokio::task::spawn_blocking(move || {
        let config = game_root(&install).join("Config");
        let all = settings::read(&config);
        log::info!("mouse recording: {} of League's settings", all.len());
        if !all.is_empty() {
            let _ = tell.send(Heard::Settings(all));
        }
        // (how many, never which)
        let keys = keys::read(&config);
        log::info!("mouse recording: {} camera keys known", keys.known.len());
        *trouble.lock_or_recover() = keys.trouble();
        if !keys.known.is_empty() {
            let _ = tell.send(Heard::Keys(keys));
        }
    })
    .await;
}

/// The thread's whole life.
fn look_on(
    mut file: File,
    zero: Instant,
    began: u64,
    heard: Receiver<Heard>,
) -> std::io::Result<()> {
    let mut world = Desk {
        zero,
        due: zero.elapsed(),
        heard,
        // here, because Windows ties what it says about pixels to the thread that asks
        mouse: Mouse::new(),
    };
    watch::run(&mut world, began, &mut file)?;
    file.sync_all()
}

/// The real world.
struct Desk {
    zero: Instant,
    due: Duration,
    heard: Receiver<Heard>,
    mouse: Mouse,
}

impl World for Desk {
    fn next(&mut self) -> u32 {
        self.due += EVERY;
        let now = self.zero.elapsed();
        match self.due.checked_sub(now) {
            Some(left) => std::thread::sleep(left),
            // late: no hurrying after what is past
            None => self.due = now,
        }
        self.zero.elapsed().as_millis() as u32
    }
    fn look(&mut self) -> Look {
        self.mouse.look()
    }
    fn held(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.mouse.held)
    }
    fn heard(&mut self) -> Option<Heard> {
        match self.heard.try_recv() {
            Ok(h) => {
                if let Heard::Keys(k) = &h {
                    self.mouse.watch(k.clone());
                }
                Some(h)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Heard::Stop),
        }
    }
}

/// The folder of the recordings, beside the app's other data about games.
pub fn folder(app_data: &Path) -> PathBuf {
    app_data.join("mouse")
}
