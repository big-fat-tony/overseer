//! From a replay file to a game the 3D viewer can play, by a program of its own that is on this
//! computer or isn't: overseer ships none. It is called as
//!
//! `TOOL replay FILE --out FOLDER --progress [--me CHAMPION]`
//!
//! (the number of the champion the user played, for what is only worked out for one player) and writes `FOLDER/<game id>.ovr`. Lines `progress <0 to 1> <what it does>` say how far it
//! is; when it fails, the last line it wrote as an error says why.
//!
//! FOLDER is an empty one beside the decoded games. The game takes its place among them, and that of
//! an older file of it, only when it is whole and the viewer can read it.
//!
//! One game at a time, at low priority, and never while a game is being played: a decode that is
//! running when one starts is stopped and done again later.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ovr_format::{Reader, Section};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::domain::sync_ext::LockExt;

/// How often it looks whether a game has started, or is over.
const LOOK: Duration = Duration::from_secs(2);
/// How often it looks for new replays.
const NEW: Duration = Duration::from_secs(30);

/// What it needs from the app around it. The answers may come from the disk.
pub trait DecodeHost: Send + Sync {
    /// The program, when it is on this computer.
    fn tool(&self) -> Option<PathBuf>;
    /// Where decoded games go.
    fn games(&self) -> PathBuf;
    /// Replays to decode without being asked: game id and file, newest first.
    fn new_replays(&self) -> Vec<(i64, PathBuf)>;
    /// The champion the user played, by its number.
    fn champion(&self, game_id: i64) -> Option<i64>;
    fn playing(&self) -> bool;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Decode {
    /// `for_game`: held up by the game being played now.
    Waiting {
        for_game: bool,
    },
    Running {
        part: f32,
        what: String,
    },
    Failed(String),
}

#[derive(Default)]
struct Jobs {
    /// What the user asked for.
    asked: VecDeque<(i64, PathBuf)>,
    now: Option<(i64, f32, String)>,
    failed: HashMap<i64, String>,
    held: bool,
}

pub struct Decoder {
    host: Box<dyn DecodeHost>,
    jobs: Mutex<Jobs>,
    wake: Notify,
}

/// `progress 0.40 Reading the replay`
fn progress(line: &str) -> Option<(f32, String)> {
    let (part, what) = line.strip_prefix("progress ")?.split_once(' ')?;
    let part: f32 = part.parse().ok()?;
    Some((part.clamp(0., 1.), what.trim().to_string()))
}

/// Whether the viewer reads this decoded game, or why not. Its beginning tells the format; `whole`:
/// the rest is read too.
pub fn opens(file: &Path, whole: bool) -> Result<(), String> {
    use std::io::Read;
    let piece = if whole { 1 << 20 } else { 8 << 10 };
    let mut file = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let (mut reader, mut meta) = (Reader::default(), false);
    loop {
        let mut bytes = vec![];
        let more = (&mut file).take(piece).read_to_end(&mut bytes);
        if more.map_err(|e| e.to_string())? == 0 {
            break;
        }
        reader.push(&bytes);
        while let Some(section) = reader.next().map_err(|e| e.to_string())? {
            meta |= matches!(section, Section::Meta(_));
            if meta && !whole {
                return Ok(());
            }
        }
    }
    if meta && reader.rest() == 0 {
        Ok(())
    } else {
        Err("the file is cut off".into())
    }
}

/// Puts a new game in the place of the old one. One that can't be read leaves the old one there.
fn swap(new: &Path, old: &Path) -> Result<(), String> {
    opens(new, true).map_err(|e| format!("the decoder's file can't be opened: {e}"))?;
    std::fs::rename(new, old).map_err(|e| format!("the game can't be saved: {e}"))
}

enum End {
    Done,
    GameStarted,
    Failed(String),
}

impl Decoder {
    pub fn new(host: Box<dyn DecodeHost>) -> Arc<Self> {
        Arc::new(Self {
            host,
            jobs: Mutex::default(),
            wake: Notify::new(),
        })
    }

    pub fn file(&self, id: i64) -> PathBuf {
        self.host.games().join(format!("{id}.ovr"))
    }

    pub fn state(&self, id: i64) -> Option<Decode> {
        let jobs = self.jobs.lock_or_recover();
        if let Some((_, part, what)) = jobs.now.as_ref().filter(|n| n.0 == id) {
            return Some(Decode::Running {
                part: *part,
                what: what.clone(),
            });
        }
        if jobs.asked.iter().any(|a| a.0 == id) {
            return Some(Decode::Waiting {
                for_game: jobs.held,
            });
        }
        jobs.failed.get(&id).cloned().map(Decode::Failed)
    }

    /// Next in line, before the ones nobody asked for.
    pub fn ask(&self, id: i64, replay: PathBuf) {
        {
            let mut jobs = self.jobs.lock_or_recover();
            jobs.failed.remove(&id);
            let known = jobs.now.as_ref().is_some_and(|n| n.0 == id);
            if !known && !jobs.asked.iter().any(|a| a.0 == id) {
                jobs.asked.push_back((id, replay));
            }
        }
        self.wake.notify_one();
    }

    /// Something changed: see at once whether there is something to do.
    pub fn look(&self) {
        self.wake.notify_one();
    }

    fn next(&self) -> Option<(i64, PathBuf, bool)> {
        if let Some((id, file)) = self.jobs.lock_or_recover().asked.front().cloned() {
            return Some((id, file, true));
        }
        let new = self.host.new_replays();
        let jobs = self.jobs.lock_or_recover();
        new.into_iter()
            .find(|(id, _)| !jobs.failed.contains_key(id) && !self.file(*id).is_file())
            .map(|(id, file)| (id, file, false))
    }

    /// Runs for as long as overseer does.
    pub async fn run(self: Arc<Self>) {
        loop {
            let me = self.clone();
            let look = tokio::task::spawn_blocking(move || {
                let next = me.host.tool().zip(me.next());
                let playing = next.is_some() && me.host.playing();
                (next, playing)
            });
            let (next, playing) = look.await.unwrap_or((None, false));
            self.jobs.lock_or_recover().held = playing;
            let wait = match next {
                None => NEW,
                Some(_) if playing => LOOK,
                Some((tool, (id, file, asked))) => {
                    self.one(&tool, id, &file, asked).await;
                    continue;
                }
            };
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                () = self.wake.notified() => {}
            }
        }
    }

    async fn one(self: &Arc<Self>, tool: &Path, id: i64, file: &Path, asked: bool) {
        self.jobs.lock_or_recover().now = Some((id, 0., "Starting".into()));
        let end = self.decode(tool, id, file, asked).await;
        let mut jobs = self.jobs.lock_or_recover();
        jobs.now = None;
        if matches!(end, End::GameStarted) {
            jobs.held = true;
            log::info!("replays: decoding game {id} waits until the game being played is over");
            return;
        }
        jobs.asked.retain(|a| a.0 != id);
        if let End::Failed(why) = end {
            log::warn!("replays: game {id} could not be decoded: {why}");
            jobs.failed.insert(id, why);
        } else {
            log::info!("replays: game {id} is decoded");
        }
    }

    async fn decode(self: &Arc<Self>, tool: &Path, id: i64, file: &Path, asked: bool) -> End {
        let beside = self.host.games().join(format!("new-{id}"));
        // (one that was stopped in the middle may have left something)
        let _ = std::fs::remove_dir_all(&beside);
        if let Err(e) = std::fs::create_dir_all(&beside) {
            return End::Failed(format!("the game can't be saved: {e}"));
        }
        let mut end = self.decode_to(&beside, tool, id, file, asked).await;
        if matches!(end, End::Done) {
            let (new, old) = (beside.join(format!("{id}.ovr")), self.file(id));
            let swapped = tokio::task::spawn_blocking(move || swap(&new, &old)).await;
            if let Err(why) = swapped.unwrap_or_else(|e| Err(e.to_string())) {
                end = End::Failed(why);
            }
        }
        let _ = std::fs::remove_dir_all(&beside);
        end
    }

    async fn decode_to(
        self: &Arc<Self>,
        out: &Path,
        tool: &Path,
        id: i64,
        file: &Path,
        asked: bool,
    ) -> End {
        let made = out.join(format!("{id}.ovr"));
        let mut command = Command::new(tool);
        command
            .arg("replay")
            .arg(file)
            .arg("--out")
            .arg(out)
            .arg("--progress");
        if let Some(champion) = self.host.champion(id) {
            command.arg("--me").arg(champion.to_string());
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        quiet(&mut command, asked);
        let mut child = match command.spawn() {
            Ok(c) => c,
            Err(e) => return End::Failed(format!("the decoder does not start: {e}")),
        };
        let me = self.clone();
        let said = listen(&mut child, move |part, what| {
            if let Some(now) = &mut me.jobs.lock_or_recover().now {
                if now.0 == id {
                    (now.1, now.2) = (part, what);
                }
            }
        });
        let status = loop {
            tokio::select! {
                status = child.wait() => break status,
                () = tokio::time::sleep(LOOK) => {
                    let me = self.clone();
                    let playing = tokio::task::spawn_blocking(move || me.host.playing());
                    if playing.await.unwrap_or(false) {
                        stop(&mut child).await;
                        return End::GameStarted;
                    }
                }
            }
        };
        let said = said.await.unwrap_or_default();
        match status {
            Ok(s) if s.success() && made.is_file() => End::Done,
            Ok(_) => End::Failed(last_line(&said)),
            Err(e) => End::Failed(e.to_string()),
        }
    }
}

/// Hears how far a program is, and gives all that it wrote as errors when it is over.
pub(super) fn listen(
    child: &mut Child,
    mut heard: impl FnMut(f32, String) + Send + 'static,
) -> JoinHandle<String> {
    if let Some(out) = child.stdout.take() {
        tokio::spawn(async move {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some((part, what)) = progress(&line) {
                    heard(part, what);
                }
            }
        });
    }
    let err = child.stderr.take();
    tokio::spawn(async move {
        let mut said = vec![];
        if let Some(mut err) = err {
            let _ = err.read_to_end(&mut said).await;
        }
        String::from_utf8_lossy(&said).into_owned()
    })
}

/// Why it failed: the last line that says something.
pub(super) fn last_line(said: &str) -> String {
    let last = said.lines().rev().find(|l| !l.trim().is_empty());
    last.unwrap_or("it did not say why").trim().to_string()
}

/// No window, and behind everything else on the computer; its own programs inherit that.
pub(super) fn quiet(command: &mut Command, asked: bool) {
    #[cfg(windows)]
    {
        const NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL: u32 = 0x4000;
        const IDLE: u32 = 0x40;
        command.creation_flags(NO_WINDOW | if asked { BELOW_NORMAL } else { IDLE });
    }
    #[cfg(unix)]
    {
        let _ = asked;
        command.process_group(0);
    }
}

/// Stops it with the programs it has started.
async fn stop(child: &mut Child) {
    if let Some(id) = child.id() {
        #[cfg(windows)]
        let mut kill = {
            let mut c = Command::new("taskkill");
            c.args(["/T", "/F", "/PID", &id.to_string()])
                .creation_flags(0x0800_0000);
            c
        };
        #[cfg(unix)]
        let mut kill = {
            let mut c = Command::new("kill");
            c.args(["-9", "--", &format!("-{id}")]);
            c
        };
        let _ = kill
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }
    let _ = child.kill().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn progress_lines_are_read() {
        assert_eq!(
            progress("progress 0.40 Reading the replay"),
            Some((0.4, "Reading the replay".into()))
        );
        assert_eq!(progress("progress 7 x").map(|p| p.0), Some(1.));
        assert_eq!(progress("1 of 1 decoded now, 25 s"), None);
        assert_eq!(progress("progress soon"), None);
    }

    /// A whole decoded game, and the same in the format before.
    fn game() -> (Vec<u8>, Vec<u8>) {
        let new = ovr_format::write(&Default::default(), &Default::default(), None, None, &[]);
        let mut old = new.clone();
        old[4..6].copy_from_slice(&(ovr_format::VERSION - 1).to_le_bytes());
        (new, old)
    }

    #[test]
    fn a_new_file_takes_the_place_of_the_old_one_only_when_it_can_be_read() {
        let dir = std::env::temp_dir().join(format!("overseer-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (new, old) = (dir.join("new.ovr"), dir.join("1.ovr"));
        let (good, before) = game();
        std::fs::write(&old, &before).unwrap();
        assert!(opens(&old, false).unwrap_err().contains("version"));
        for bad in [&before[..], &good[..good.len() - 1], b"x", b""] {
            std::fs::write(&new, bad).unwrap();
            assert!(swap(&new, &old).is_err());
            assert_eq!(std::fs::read(&old).unwrap(), before, "the old one stays");
        }
        std::fs::write(&new, &good).unwrap();
        assert_eq!(swap(&new, &old), Ok(()));
        assert_eq!((opens(&old, false), opens(&old, true)), (Ok(()), Ok(())));
        // the beginning alone doesn't show that the end is missing
        std::fs::write(&old, &good[..good.len() - 1]).unwrap();
        assert_eq!(opens(&old, false), Ok(()));
        assert!(opens(&old, true).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    struct Fake {
        folder: PathBuf,
        new: Vec<(i64, PathBuf)>,
        playing: Arc<AtomicBool>,
    }
    impl DecodeHost for Fake {
        fn tool(&self) -> Option<PathBuf> {
            Some(self.folder.join("not-there"))
        }
        fn games(&self) -> PathBuf {
            self.folder.clone()
        }
        fn new_replays(&self) -> Vec<(i64, PathBuf)> {
            self.new.clone()
        }
        fn champion(&self, _: i64) -> Option<i64> {
            None
        }
        fn playing(&self) -> bool {
            self.playing.load(Ordering::SeqCst)
        }
    }

    // (paused: the looks below are not counted against a slow machine)
    #[tokio::test(start_paused = true)]
    async fn asked_for_first_then_new_ones_that_are_not_decoded() {
        let dir = std::env::temp_dir().join(format!("overseer-decode-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("3.ovr"), "x").unwrap();
        let playing = Arc::new(AtomicBool::new(true));
        let d = Decoder::new(Box::new(Fake {
            folder: dir.clone(),
            new: vec![(3, "3".into()), (2, "2".into())],
            playing: playing.clone(),
        }));
        assert_eq!(d.next().unwrap(), (2, PathBuf::from("2"), false));
        d.ask(1, "1".into());
        d.ask(1, "1".into());
        assert_eq!(d.next().unwrap().0, 1);

        // nothing starts while a game is played
        let work = tokio::spawn(d.clone().run());
        for _ in 0..200 {
            if d.state(1) == Some(Decode::Waiting { for_game: true }) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(d.state(1), Some(Decode::Waiting { for_game: true }));

        // and one that can't be decoded says so, once, and is not tried by itself again
        playing.store(false, Ordering::SeqCst);
        d.wake.notify_one();
        for _ in 0..400 {
            if matches!(d.state(2), Some(Decode::Failed(_))) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(matches!(d.state(1), Some(Decode::Failed(_))));
        assert!(matches!(d.state(2), Some(Decode::Failed(_))));
        assert_eq!(d.next(), None);
        work.abort();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
