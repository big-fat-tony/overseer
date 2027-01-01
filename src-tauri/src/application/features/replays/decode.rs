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
//!
//! When there is nothing new, games that an older decoder made (`made.rs`) are made again, the
//! newest first. Nobody waits for them: the old file can be watched until the new one is there,
//! and stays if that one can't be made or has less in it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ovr_format::{Reader, Section};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use super::decoder_update::Version;
use super::made::{decoded, nothing_lost, List, Older, Round, Stays};
use super::service::complete_replay_version;
use crate::domain::sync_ext::LockExt;

/// How often it looks whether a game has started, or is over.
const LOOK: Duration = Duration::from_secs(2);
/// How often it looks for new replays.
const NEW: Duration = Duration::from_secs(30);

/// A game is some 5 MB. While it is decoded its packets need some 100 MB, and more when nothing was
/// learned of its patch yet.
const MOST: u64 = 1_000_000_000;

/// What it needs from the app around it. The answers may come from the disk.
pub trait DecodeHost: Send + Sync {
    /// The program, when it is on this computer.
    fn tool(&self) -> Option<PathBuf>;
    /// Where decoded games go.
    fn games(&self) -> PathBuf;
    /// Replays to decode without being asked: game id and file, newest first.
    fn new_replays(&self) -> Vec<(i64, PathBuf)>;
    /// More replays that are here, for games that are decoded already: an older decoder's may be
    /// made again from them.
    fn other_replays(&self) -> Vec<(i64, PathBuf)>;
    /// The champion the user played, by its number.
    fn champion(&self, game_id: i64) -> Option<i64>;
    /// Also while a game is recorded or its video saved.
    fn playing(&self) -> bool;
    /// Why so many bytes don't fit on the drive of this folder beside the next recordings. None: they do.
    fn no_room(&self, at: &Path, need: u64) -> Option<String>;
    /// The program itself is being updated: older games wait for the new one.
    fn updating(&self) -> bool;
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
    /// Asked for when the drive was too full. It is made by itself when there is room, if it is new.
    no_room: HashMap<i64, String>,
    held: bool,
    round: Round,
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
    read(file, whole, |_| ())
}

/// Reads a whole decoded game, one section after the other.
pub(super) fn sections(file: &Path, each: impl FnMut(&Section)) -> Result<(), String> {
    read(file, true, each)
}

fn read(file: &Path, whole: bool, mut each: impl FnMut(&Section)) -> Result<(), String> {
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
            each(&section);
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

#[derive(Debug, Clone, Copy, PartialEq)]
enum Why {
    Asked,
    New,
    /// An older decoder made it.
    Older,
}

/// What there is to do.
#[derive(Debug, PartialEq)]
enum Next {
    Game(i64, PathBuf, Why),
    /// Look on soon.
    Soon,
    Nothing,
}

/// A replay that is still being copied, perhaps: it is tried again after the next start.
fn cut_off(replay: &Path) -> bool {
    replay.is_file() && complete_replay_version(replay).is_none()
}

/// Takes away what was left of games that were stopped in the middle.
fn clear(games: &Path) {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let ours =
        |name: &str| (name.strip_prefix("new-")).is_some_and(|n| n.splitn(2, '-').all(number));
    for f in std::fs::read_dir(games).into_iter().flatten().flatten() {
        if f.file_name().to_str().is_some_and(ours) && f.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(f.path());
        }
    }
}

enum End {
    Done,
    GameStarted,
    /// The user asked for another one.
    GivesWay,
    Failed(String),
    /// The new one of an older game lacks something that the old one has.
    LessInIt,
    /// It is made, but can't take its place now.
    NotSaved(String),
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
        let why = jobs.failed.get(&id).or_else(|| jobs.no_room.get(&id));
        why.cloned().map(Decode::Failed)
    }

    /// Next in line, before the ones nobody asked for.
    pub fn ask(&self, id: i64, replay: PathBuf) {
        {
            let mut jobs = self.jobs.lock_or_recover();
            jobs.failed.remove(&id);
            jobs.no_room.remove(&id);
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

    fn next(&self, tool: &Path) -> Next {
        if let Some((id, file)) = self.jobs.lock_or_recover().asked.front().cloned() {
            return Next::Game(id, file, Why::Asked);
        }
        let mut replays = self.host.new_replays();
        let failed: HashSet<i64> = (self.jobs.lock_or_recover().failed.keys().copied()).collect();
        let mut left = replays.iter().filter(|(id, _)| !failed.contains(id));
        let new = left.find(|(id, _)| !self.file(*id).is_file());
        if let Some((id, file)) = new.cloned() {
            return Next::Game(id, file, Why::New);
        }
        if self.host.updating() || self.host.playing() {
            return Next::Nothing;
        }
        let Some(data) = Version::data(tool) else {
            return Next::Nothing;
        };
        let mut others = self.host.other_replays();
        others.retain(|(id, _)| !replays.iter().any(|r| r.0 == *id));
        replays.extend(others);
        replays.retain(|(id, _)| self.file(*id).is_file());
        replays.sort_by_key(|r| std::cmp::Reverse(r.0));
        let (games, with) = (self.host.games(), replays.len());
        replays.retain(|(id, _)| !failed.contains(id));
        let older = List::read(&games).older(replays, data);
        let without = || decoded(&games).saturating_sub(with);
        match older {
            Older::Game(id, file) => {
                let without = without();
                let mut jobs = self.jobs.lock_or_recover();
                jobs.round.begins(with, without, data);
                Next::Game(id, file, Why::Older)
            }
            Older::Look => Next::Soon,
            Older::None => {
                let without = without();
                let mut jobs = self.jobs.lock_or_recover();
                jobs.round.over(with, without, data);
                Next::Nothing
            }
        }
    }

    /// Nothing, when there is no room to decode this game. Who asked for it is told.
    fn if_it_fits(&self, next: Next) -> Next {
        let Next::Game(id, _, why) = &next else {
            return next;
        };
        let places = [self.host.games(), std::env::temp_dir()];
        let Some(full) = places.iter().find_map(|at| self.host.no_room(at, MOST)) else {
            self.jobs.lock_or_recover().no_room.clear();
            return next;
        };
        if *why != Why::Asked {
            if *why == Why::Older {
                self.jobs.lock_or_recover().round.no_room();
            }
            return Next::Nothing;
        }
        let mut jobs = self.jobs.lock_or_recover();
        jobs.asked.retain(|a| a.0 != *id);
        jobs.no_room.insert(*id, full);
        // (somebody may have asked for another one)
        Next::Soon
    }

    /// Runs for as long as overseer does.
    pub async fn run(self: Arc<Self>) {
        loop {
            let me = self.clone();
            let look = tokio::task::spawn_blocking(move || {
                let tool = me.host.tool()?;
                let next = me.next(&tool);
                let playing = next != Next::Nothing && me.host.playing();
                let next = if playing { next } else { me.if_it_fits(next) };
                Some((tool, next, playing))
            });
            let look = look.await.ok().flatten();
            let playing = look.as_ref().is_some_and(|l| l.2);
            self.jobs.lock_or_recover().held = playing;
            let wait = match look {
                None | Some((_, Next::Nothing, _)) => NEW,
                Some((tool, Next::Game(id, file, why), false)) => {
                    self.one(&tool, id, &file, why).await;
                    continue;
                }
                Some(_) => LOOK,
            };
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                () = self.wake.notified() => {}
            }
        }
    }

    async fn one(self: &Arc<Self>, tool: &Path, id: i64, file: &Path, why: Why) {
        let older = why == Why::Older;
        // (of an older one nothing is told: it can be watched meanwhile)
        if !older {
            self.jobs.lock_or_recover().now = Some((id, 0., "Starting".into()));
        }
        // (the decoder may be another one by the time it is done)
        let data = Version::data(tool);
        let end = self.decode(tool, id, file, why).await;
        let tried = match end {
            End::Done => true,
            End::Failed(_) => older && !cut_off(file),
            End::LessInIt => older,
            _ => false,
        };
        if let Some(data) = data.filter(|_| tried) {
            List::read(&self.host.games()).set(id, data);
        }
        let mut jobs = self.jobs.lock_or_recover();
        jobs.now = None;
        if older {
            match &end {
                End::Done => jobs.round.made(),
                End::Failed(_) => jobs.round.stays(Stays::NotDecoded),
                End::LessInIt => jobs.round.stays(Stays::LessInIt),
                End::NotSaved(_) => jobs.round.stays(Stays::NotSaved),
                End::GameStarted | End::GivesWay => {}
            }
        }
        match end {
            End::GameStarted => {
                jobs.held = true;
                log::info!("replays: decoding game {id} waits until the game being played is over");
                return;
            }
            End::GivesWay => return,
            End::Done => log::info!("replays: game {id} is decoded"),
            End::LessInIt => {
                log::warn!("replays: game {id} stays as it was: the new one has less in it");
                jobs.failed.insert(id, "the new one has less in it".into());
            }
            End::Failed(e) | End::NotSaved(e) => {
                log::warn!("replays: game {id} could not be decoded: {e}");
                jobs.failed.insert(id, e);
            }
        }
        // (one that was asked for while it was made again is not left out)
        if !older {
            jobs.asked.retain(|a| a.0 != id);
        }
    }

    async fn decode(self: &Arc<Self>, tool: &Path, id: i64, file: &Path, why: Why) -> End {
        let games = self.host.games();
        clear(&games);
        // (a decoder from before overseer was closed may still write: never into the same folder)
        let begun = SystemTime::now().duration_since(UNIX_EPOCH);
        let begun = begun.map_or(0, |t| t.as_nanos());
        let beside = games.join(format!("new-{id}-{begun}"));
        if let Err(e) = std::fs::create_dir_all(&beside) {
            return End::Failed(format!("the game can't be saved: {e}"));
        }
        let mut end = self.decode_to(&beside, tool, id, file, why).await;
        if matches!(end, End::Done) {
            let (new, old) = (beside.join(format!("{id}.ovr")), self.file(id));
            let swapped = tokio::task::spawn_blocking(move || {
                if let Err(e) = opens(&new, true) {
                    return End::Failed(format!("the decoder's file can't be opened: {e}"));
                }
                if why == Why::Older && !nothing_lost(&old, &new) {
                    return End::LessInIt;
                }
                swap(&new, &old).map_or_else(End::NotSaved, |()| End::Done)
            });
            end = (swapped.await).unwrap_or_else(|e| End::NotSaved(e.to_string()));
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
        why: Why,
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
        quiet(&mut command, why == Why::Asked);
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
                    if why == Why::Older && !self.jobs.lock_or_recover().asked.is_empty() {
                        stop_and_clear(&mut child, id).await;
                        return End::GivesWay;
                    }
                    let me = self.clone();
                    let playing = tokio::task::spawn_blocking(move || me.host.playing());
                    if playing.await.unwrap_or(false) {
                        stop_and_clear(&mut child, id).await;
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
pub(crate) fn quiet(command: &mut Command, asked: bool) {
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

/// Stops a decoder, and takes away its folder of temporary files, which it does itself only when it
/// comes to its end. What can't be taken away now goes when the next one starts.
async fn stop_and_clear(child: &mut Child, id: i64) {
    let folder = |process| std::env::temp_dir().join(format!("ovr-{id}-{process}"));
    let folder = child.id().map(folder);
    stop(child).await;
    let Some(folder) = folder else { return };
    // (Windows may hold its files for a moment longer; a link is not followed)
    for _ in 0..5 {
        if !std::fs::symlink_metadata(&folder).is_ok_and(|f| f.is_dir())
            || std::fs::remove_dir_all(&folder).is_ok()
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Stops it with the programs it has started.
pub(crate) async fn stop(child: &mut Child) {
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

    /// Lets nobody else move or replace the file meanwhile, as other programs may do.
    #[cfg(windows)]
    fn open_alone(file: &Path) -> std::io::Result<std::fs::File> {
        use std::os::windows::fs::OpenOptionsExt;
        const OTHERS_MAY_READ: u32 = 1;
        let mut open = std::fs::OpenOptions::new();
        open.read(true).share_mode(OTHERS_MAY_READ).open(file)
    }

    /// The viewer opens a game, reads it and closes it (`replay_viewer.rs`): the new file may come
    /// in the middle of that.
    #[test]
    fn a_game_that_is_being_read_is_replaced_or_stays_as_it_was() {
        use std::io::Read;
        type Open = fn(&Path) -> std::io::Result<std::fs::File>;
        let ways: &[Open] = &[
            |file| std::fs::File::open(file),
            #[cfg(windows)]
            open_alone,
        ];
        let dir = std::env::temp_dir().join(format!("overseer-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (new, old) = (dir.join("new.ovr"), dir.join("1.ovr"));
        let before = game().0;
        let after = ovr_format::with(before.clone(), &Section::Ranks(Default::default()));
        for open in ways {
            std::fs::write(&old, &before).unwrap();
            std::fs::write(&new, &after).unwrap();
            let mut reading = open(&old).unwrap();
            let mut read = vec![0; 8];
            reading.read_exact(&mut read).unwrap();

            let swapped = swap(&new, &old);
            let there = if swapped.is_ok() { &after } else { &before };
            assert!(std::fs::read(&old).unwrap() == *there, "{swapped:?}");
            assert_eq!(opens(&old, true), Ok(()), "{swapped:?}");
            // who was reading gets to the end of the game they began with
            reading.read_to_end(&mut read).unwrap();
            assert!(read == before, "{swapped:?}");

            // nobody reads any longer: the next try works
            drop(reading);
            std::fs::write(&new, &after).unwrap();
            assert_eq!(swap(&new, &old), Ok(()));
            assert!(std::fs::read(&old).unwrap() == after);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[derive(Default)]
    struct Fake {
        folder: PathBuf,
        others: Vec<(i64, PathBuf)>,
        new: Vec<(i64, PathBuf)>,
        playing: Arc<AtomicBool>,
        full: Arc<AtomicBool>,
    }
    impl DecodeHost for Fake {
        fn no_room(&self, _: &Path, _: u64) -> Option<String> {
            let full = self.full.load(Ordering::SeqCst);
            full.then(|| "too little room".into())
        }
        fn tool(&self) -> Option<PathBuf> {
            Some(self.folder.join("not-there"))
        }
        fn games(&self) -> PathBuf {
            self.folder.clone()
        }
        fn new_replays(&self) -> Vec<(i64, PathBuf)> {
            self.new.clone()
        }
        fn other_replays(&self) -> Vec<(i64, PathBuf)> {
            self.others.clone()
        }
        fn champion(&self, _: i64) -> Option<i64> {
            None
        }
        fn playing(&self) -> bool {
            self.playing.load(Ordering::SeqCst)
        }
        fn updating(&self) -> bool {
            false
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
            full: Arc::default(),
            ..Fake::default()
        }));
        let tool = dir.join("not-there");
        assert_eq!(d.next(&tool), Next::Game(2, "2".into(), Why::New));
        d.ask(1, "1".into());
        d.ask(1, "1".into());
        assert_eq!(d.next(&tool), Next::Game(1, "1".into(), Why::Asked));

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
        assert_eq!(d.next(&tool), Next::Nothing);
        work.abort();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn without_room_who_asked_is_told_and_new_games_wait() {
        let dir = std::env::temp_dir().join(format!("overseer-full-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let full = Arc::new(AtomicBool::new(true));
        let d = Decoder::new(Box::new(Fake {
            folder: dir.clone(),
            new: vec![(2, "2".into())],
            playing: Arc::default(),
            full: full.clone(),
            ..Fake::default()
        }));
        let tool = dir.join("not-there");
        let new = Next::Game(2, "2".into(), Why::New);
        d.ask(1, "1".into());
        assert_eq!(d.if_it_fits(d.next(&tool)), Next::Soon);
        let Some(Decode::Failed(why)) = d.state(1) else {
            panic!("nobody is told");
        };
        assert!(why.contains("too little room"), "{why}");
        assert_eq!(d.next(&tool), new);
        assert_eq!(d.if_it_fits(d.next(&tool)), Next::Nothing);
        assert_eq!(d.state(2), None);
        // room was made
        full.store(false, Ordering::SeqCst);
        assert_eq!(d.if_it_fits(d.next(&tool)), new);
        assert_eq!(d.state(1), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn older_games_are_also_made_again_from_replays_in_other_folders() {
        let dir = std::env::temp_dir().join(format!("overseer-others-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = r#"{"viewer":"a","training":"b","data":2}"#;
        std::fs::write(dir.join("programs.json"), text).unwrap();
        for id in [1, 2, 3] {
            std::fs::write(dir.join(format!("{id}.ovr")), game().0).unwrap();
        }
        let d = Decoder::new(Box::new(Fake {
            folder: dir.clone(),
            new: vec![(2, "own".into())],
            // (9 is not decoded, and nobody asked for it)
            others: vec![(9, "9".into()), (3, "3".into()), (2, "other".into())],
            ..Fake::default()
        }));
        let tool = dir.join("not-there");
        for (id, replay) in [(3, "3"), (2, "own")] {
            assert_eq!(d.next(&tool), Next::Game(id, replay.into(), Why::Older));
            List::read(&dir).set(id, 2);
        }
        // 1 has no replay: it stays as it is
        assert_eq!(d.next(&tool), Next::Nothing);
        assert_eq!(opens(&d.file(1), true), Ok(()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// One that an older decoder made: tried once by itself, and to be watched all the while.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_older_game_is_made_again_and_the_old_file_stays_until_then() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("overseer-older-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (tool, file) = (dir.join("ovr"), dir.join("1.ovr"));
        let program = |what: &str| {
            std::fs::write(&tool, format!("#!/bin/sh\n{what}\n")).unwrap();
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let data = |n: u32| {
            let text = format!(r#"{{"viewer":"a","training":"b","data":{n}}}"#);
            std::fs::write(dir.join("programs.json"), text).unwrap();
        };
        let old = game().0;
        std::fs::write(&file, &old).unwrap();
        let d = Decoder::new(Box::new(Fake {
            folder: dir.clone(),
            new: vec![(1, "1".into())],
            playing: Arc::default(),
            full: Arc::default(),
            ..Fake::default()
        }));
        let older = Next::Game(1, "1".into(), Why::Older);
        // (a decoder that doesn't say what it is makes nothing again)
        assert_eq!(d.next(&tool), Next::Nothing);
        data(1);
        assert_eq!(d.next(&tool), older);

        program("echo 'no patch' >&2; exit 1");
        d.one(&tool, 1, Path::new("1"), Why::Older).await;
        assert_eq!(std::fs::read(&file).unwrap(), old);
        d.jobs.lock().unwrap().failed.clear(); // as after a new start
        assert_eq!(d.next(&tool), Next::Nothing, "not over and over");

        data(2);
        assert_eq!(d.next(&tool), older);
        // (half of the replay: it may be there later)
        let half = dir.join("half.rofl");
        std::fs::write(&half, "RIOT").unwrap();
        d.one(&tool, 1, &half, Why::Older).await;
        d.jobs.lock().unwrap().failed.clear();
        assert_eq!(d.next(&tool), older);
        let new = ovr_format::with(old.clone(), &Section::Ranks(Default::default()));
        std::fs::write(dir.join("made"), &new).unwrap();
        program("cp \"${0%/*}/made\" \"$4/1.ovr\"");
        d.one(&tool, 1, Path::new("1"), Why::Older).await;
        assert_eq!(std::fs::read(&file).unwrap(), new);
        assert_eq!((d.next(&tool), d.state(1)), (Next::Nothing, None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A game of League starts while an older game is made again: that stops, no other begins, and
    /// all goes on when it is over.
    // (paused: it looks at once whether a game has started)
    #[cfg(unix)]
    #[tokio::test(start_paused = true)]
    async fn older_games_wait_while_a_game_is_played() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("overseer-played-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let tool = dir.join("ovr");
        let program = "#!/bin/sh\ntouch \"${0%/*}/begun\"; sleep 30\n";
        std::fs::write(&tool, program).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let text = r#"{"viewer":"a","training":"b","data":2}"#;
        std::fs::write(dir.join("programs.json"), text).unwrap();
        let old = game().0;
        for id in [1, 2] {
            std::fs::write(dir.join(format!("{id}.ovr")), &old).unwrap();
        }
        let playing = Arc::new(AtomicBool::new(false));
        let d = Decoder::new(Box::new(Fake {
            folder: dir.clone(),
            others: vec![(2, "2".into()), (1, "1".into())],
            playing: playing.clone(),
            ..Fake::default()
        }));
        let first = Next::Game(2, "2".into(), Why::Older);
        assert_eq!(d.next(&tool), first);
        let (one, program) = (d.clone(), tool.clone());
        let work =
            tokio::spawn(async move { one.one(&program, 2, Path::new("2"), Why::Older).await });
        while !dir.join("begun").is_file() {
            tokio::task::yield_now().await;
        }
        playing.store(true, Ordering::SeqCst);
        work.await.unwrap();
        assert_eq!(d.next(&tool), Next::Nothing, "none begins");
        assert!(d.state(2).is_none() && std::fs::read(d.file(2)).unwrap() == old);
        playing.store(false, Ordering::SeqCst);
        assert_eq!(d.next(&tool), first, "the same one once more");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The decoder says that all went well, but its file is no good: tried once, also after a new start.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_older_game_stays_when_the_new_file_is_cut_off_or_has_less_in_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("overseer-less-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let tool = dir.join("ovr");
        std::fs::write(&tool, "#!/bin/sh\ncp \"${0%/*}/made\" \"$4/$2.ovr\"\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let text = r#"{"viewer":"a","training":"b","data":2}"#;
        std::fs::write(dir.join("programs.json"), text).unwrap();
        let less = game().0;
        let old = ovr_format::with(less.clone(), &Section::Ranks(Default::default()));
        for id in [1, 2, 3] {
            std::fs::write(dir.join(format!("{id}.ovr")), &old).unwrap();
        }
        let start = || {
            Decoder::new(Box::new(Fake {
                folder: dir.clone(),
                new: [3, 2, 1].map(|id| (id, id.to_string().into())).to_vec(),
                playing: Arc::default(),
                full: Arc::default(),
                ..Fake::default()
            }))
        };
        // (cut off in a part that the old one doesn't have: what the old one has is all there)
        let more = ovr_format::with(old.clone(), &Section::Aims(Default::default()));
        for (id, bad) in [(3, &less[..]), (2, &more[..more.len() - 1]), (1, b"")] {
            let (d, replay) = (start(), PathBuf::from(id.to_string()));
            assert_eq!(d.next(&tool), Next::Game(id, replay.clone(), Why::Older));
            std::fs::write(dir.join("made"), bad).unwrap();
            d.one(&tool, id, &replay, Why::Older).await;
            assert!(std::fs::read(d.file(id)).unwrap() == old, "{id} is another");
            assert_eq!(opens(&d.file(id), true), Ok(()));
        }
        assert_eq!(start().next(&tool), Next::Nothing, "not over and over");
        let left = std::fs::read_dir(&dir).unwrap().flatten();
        assert_eq!(left.filter(|f| f.path().is_dir()).count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Overseer ends when the new file is in its place and the list doesn't say so yet.
    #[cfg(unix)]
    #[tokio::test]
    async fn switched_off_before_it_is_noted_a_game_is_made_once_more_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("overseer-noted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let tool = dir.join("ovr");
        std::fs::write(&tool, "#!/bin/sh\ncp \"${0%/*}/made\" \"$4/1.ovr\"\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let text = r#"{"viewer":"a","training":"b","data":2}"#;
        std::fs::write(dir.join("programs.json"), text).unwrap();
        let (file, new) = (dir.join("1.ovr"), game().0);
        for f in [&file, &dir.join("made")] {
            std::fs::write(f, &new).unwrap();
        }
        // (the list was being written)
        std::fs::write(dir.join("made.json.new"), "{\"1\":{\"da").unwrap();
        let start = || {
            Decoder::new(Box::new(Fake {
                folder: dir.clone(),
                new: vec![(1, "1".into())],
                playing: Arc::default(),
                full: Arc::default(),
                ..Fake::default()
            }))
        };
        let d = start();
        assert_eq!(d.next(&tool), Next::Game(1, "1".into(), Why::Older));
        d.one(&tool, 1, Path::new("1"), Why::Older).await;
        assert!(std::fs::read(&file).unwrap() == new);
        assert_eq!(start().next(&tool), Next::Nothing);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Overseer ends without a word to the decoder, which may go on for a while.
    #[cfg(unix)]
    #[tokio::test]
    async fn switched_off_in_the_middle_it_goes_on_with_the_same_game() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("overseer-off-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let program = |name: &str, what: &str| {
            let tool = dir.join(name);
            std::fs::write(&tool, format!("#!/bin/sh\n{what}\n")).unwrap();
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
            tool
        };
        let text = r#"{"viewer":"a","training":"b","data":2}"#;
        std::fs::write(dir.join("programs.json"), text).unwrap();
        let (file, old) = (dir.join("2.ovr"), game().0);
        let new = ovr_format::with(old.clone(), &Section::Ranks(Default::default()));
        std::fs::write(dir.join("made"), &new).unwrap();
        for id in [1, 2] {
            std::fs::write(dir.join(format!("{id}.ovr")), &old).unwrap();
        }
        let start = || {
            Decoder::new(Box::new(Fake {
                folder: dir.clone(),
                new: vec![(2, "2".into()), (1, "1".into())],
                playing: Arc::default(),
                full: Arc::default(),
                ..Fake::default()
            }))
        };

        let slow = program(
            "slow",
            "touch \"$4/begun\"; sleep 0.05; echo half >\"$4/2.ovr\"",
        );
        let d = start();
        let work = tokio::spawn(async move { d.one(&slow, 2, Path::new("2"), Why::Older).await });
        let left = || {
            let all = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.path());
            all.filter(|f| f.is_dir()).collect::<Vec<_>>()
        };
        while !left().iter().any(|d| d.join("begun").is_file()) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        work.abort();
        let _ = work.await;
        assert_eq!(std::fs::read(&file).unwrap(), old);

        // the next start: the one from before still writes
        let d = start();
        let good = program("good", "cp \"${0%/*}/made\" \"$4/2.ovr\"; sleep 0.12");
        assert_eq!(d.next(&good), Next::Game(2, "2".into(), Why::Older));
        std::fs::create_dir_all(dir.join("new-folder of the user")).unwrap();
        d.one(&good, 2, Path::new("2"), Why::Older).await;
        assert_eq!(left(), [dir.join("new-folder of the user")]);
        assert!(d.state(2).is_none() && std::fs::read(&file).unwrap() == new);
        assert_eq!(d.next(&good), Next::Game(1, "1".into(), Why::Older));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_stopped_decoder_leaves_no_folder() {
        let mut command = Command::new("sh");
        command
            .args(["-c", "mkdir -p \"$0/ovr-5-$$/store\"; sleep 9"])
            .arg(std::env::temp_dir());
        quiet(&mut command, false);
        let mut child = command.spawn().unwrap();
        let of = |id: i64| std::env::temp_dir().join(format!("ovr-{id}-{}", child.id().unwrap()));
        let (its, other) = (of(5), of(6));
        std::fs::create_dir_all(&other).unwrap();
        while !its.join("store").is_dir() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        stop_and_clear(&mut child, 5).await;
        assert!(!its.exists() && other.is_dir());
        std::fs::remove_dir_all(&other).unwrap();
    }
}
