//! Keeps the program that decodes replays (`decode.rs`) as new as overseer.
//!
//! Overseer ships none, but it knows which one it was made with: `src-tauri/decoder.json` names
//! two commits and a number for what its games have in them. The decoder on this computer has the
//! same three in `programs.json` beside it. When they differ, a second program beside it makes the
//! decoder that is wanted, called as
//!
//! `ovr-bring auto --viewer-commit ID --training-commit ID --data NUMBER`
//!
//! It is not started while a game is played, and waits by itself when one begins. It keeps the old
//! decoder until the new one works, and speaks as the decoder does: lines `progress <0 to 1> <what it does>`, and the last line it
//! writes as an error says why it failed. Where that program is missing, nothing happens.
//!
//! Overseer calls it once for each decoder that is wanted. When that fails, the next starts of
//! overseer try again, `TRIES` in all, and then only the user does. That it could not be fetched
//! doesn't count: this is tried again from time to time. Who goes back to the old one is left
//! with it.
//!
//! The looks of spells in the viewer's models come with it, but it doesn't wait for them. So
//! `programs.json` also names the looks that belong to it, and `looks.txt` those that are here.
//! While they differ, the same call gets only the looks: at each start of overseer and from time
//! to time, and nobody is told, for the viewer draws plain shapes until they are here. It is the same
//! with the program that asks a file server (`file_server.rs`), which is ready before there is one.
//! All sounds come from there in one go as soon as the password is right.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

use super::decode::{last_line, listen, quiet};
use super::fetched::{server_state, REACHABLE};
use super::file_server::{self, Access};
use crate::application::features::recorder::room::{Spare, TOO_FULL};
use crate::domain::sync_ext::LockExt;

/// Beside the decoder: which one it is. Older ones have no such file.
const HERE: &str = "programs.json";
/// Beside the decoder: which looks of spells are here.
const LOOKS: &str = "looks.txt";
/// What the program says when it could not fetch what it needs.
const OFFLINE: &str = "GitHub can't be reached";
/// How often it is asked again for what could not be fetched.
const AGAIN: Duration = if cfg!(test) {
    Duration::from_millis(1)
} else {
    Duration::from_secs(30 * 60)
};
/// An update writes at most so much: 1.8 GB when all programs are built for the first time, and
/// 0.2 GB of new programs and looks, for a while in three places.
const MOST: u64 = 2_500_000_000;
/// The same when only the looks come.
const LOOKS_MOST: u64 = 500_000_000;
/// What the program says when another one like it is at work.
const BUSY: &str = "runs already";
/// How long until it is asked again then.
const LATER: Duration = Duration::from_secs(60);
/// How often it looks whether the game is over.
const LOOK: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 10_000 });
/// How often it is tried without being asked, once at each start of overseer.
const TRIES: u32 = 3;

/// Which decoder.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Version {
    viewer: String,
    training: String,
    data: u32,
}

impl Version {
    fn wanted() -> Option<Self> {
        serde_json::from_str(crate::version().decoder).ok()
    }
    fn beside(program: &Path) -> Option<Self> {
        let file = std::fs::read(program.with_file_name(HERE)).ok()?;
        serde_json::from_slice(&file).ok()
    }
    /// Whether this decoder names looks that are not here. Older ones name none.
    fn lacks_looks(program: &Path) -> bool {
        #[derive(Deserialize)]
        struct Note {
            looks: Option<String>,
        }
        let note = std::fs::read(program.with_file_name(HERE)).ok();
        let note = note.and_then(|n| serde_json::from_slice::<Note>(&n).ok());
        let here = std::fs::read_to_string(program.with_file_name(LOOKS)).unwrap_or_default();
        note.and_then(|n| n.looks).is_some_and(|l| l != here.trim())
    }
    /// The number of the decoder that is here.
    pub(super) fn data(tool: &Path) -> Option<u32> {
        Some(Self::beside(tool)?.data)
    }
    fn args(&self) -> [String; 7] {
        [
            "auto".into(),
            "--viewer-commit".into(),
            self.viewer.clone(),
            "--training-commit".into(),
            self.training.clone(),
            "--data".into(),
            self.data.to_string(),
        ]
    }
}

/// How the last try ended, kept from one start of overseer to the next.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Tried {
    version: Version,
    /// None: it worked.
    why: Option<String>,
    /// How often it was tried.
    #[serde(default)]
    times: u32,
}

/// What it needs from the app around it. The answers may come from the disk.
pub trait UpdateHost: Send + Sync {
    /// The decoder, when it is on this computer.
    fn tool(&self) -> Option<PathBuf>;
    fn tried(&self) -> Option<Tried>;
    fn set_tried(&self, tried: Tried);
    /// Also while a game is recorded or its video saved.
    fn playing(&self) -> bool;
    /// What must stay free for recordings.
    fn spare(&self) -> Spare;
    /// Why so many bytes don't fit on the drive of this file beside them. None: they do.
    fn no_room(&self, at: &Path, need: u64) -> Option<String>;
    /// The server for the viewer's files, if the user has one.
    fn server(&self) -> Option<Access>;
}

/// What the Review page is told. Nothing, when the decoder is the one that is wanted.
#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum DecoderUpdate {
    /// `waiting`: until the game being played is over.
    Working {
        part: f32,
        what: String,
        waiting: bool,
    },
    Failed {
        why: String,
    },
    /// Another one is here, and the user is left with it.
    Other,
}

pub struct DecoderUpdater {
    host: Box<dyn UpdateHost>,
    wanted: Option<Version>,
    /// How far it is, while it works.
    now: Mutex<Option<(f32, String)>>,
    /// Wakes `keep_asking`.
    wake: tokio::sync::Notify,
    files: Mutex<Files>,
}

/// How far it is with everything that the file server has for this computer: the looks of spells,
/// and the sounds. Models never come from there.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Files {
    /// Not begun, or there is no server.
    #[default]
    Unknown,
    Fetching,
    Here,
    Failed(String),
}

/// Whether this goes by without anybody doing something about the decoder.
fn passes(why: &str) -> bool {
    why.contains(OFFLINE) || why.starts_with(TOO_FULL)
}

enum End {
    Done,
    Busy,
    Failed(String),
}

impl DecoderUpdater {
    pub fn new(host: Box<dyn UpdateHost>) -> Arc<Self> {
        Arc::new(Self {
            host,
            wanted: Version::wanted(),
            now: Mutex::default(),
            wake: Default::default(),
            files: Mutex::default(),
        })
    }

    /// The program to call, the decoder that is wanted, and whether that one is here.
    fn there(&self) -> Option<(PathBuf, Version, bool)> {
        let name = format!("ovr-bring{}", std::env::consts::EXE_SUFFIX);
        let program = self.host.tool()?.with_file_name(name);
        let wanted = self.wanted.clone().filter(|_| program.is_file())?;
        let right = Version::beside(&program).as_ref() == Some(&wanted);
        Some((program, wanted, right))
    }

    /// The program to call and the decoder it should make, when another one is here.
    fn needed(&self) -> Option<(PathBuf, Version)> {
        let (program, wanted, right) = self.there()?;
        (!right).then_some((program, wanted))
    }

    /// The same when the decoder is the right one, and only its looks are not here, or what asks a
    /// file server: that is made ready before there is one, so that a new password is tried at once.
    fn looks_needed(&self) -> Option<(PathBuf, Version)> {
        let (program, wanted, right) = self.there()?;
        let lacks =
            || Version::lacks_looks(&program) || !file_server::is_of(&program, &wanted.viewer);
        (right && !self.working() && lacks()).then_some((program, wanted))
    }

    pub fn working(&self) -> bool {
        self.now.lock_or_recover().is_some()
    }

    pub fn state(&self) -> Option<DecoderUpdate> {
        let now = self.now.lock_or_recover().clone();
        if let Some((part, what)) = now {
            let waiting = self.host.playing();
            return Some(DecoderUpdate::Working {
                part,
                what,
                waiting,
            });
        }
        let (_, wanted) = self.needed()?;
        let tried = self.host.tried().filter(|t| t.version == wanted);
        Some(match tried.and_then(|t| t.why) {
            Some(why) => DecoderUpdate::Failed { why },
            None => DecoderUpdate::Other,
        })
    }

    /// What there is to do; from here on it counts as at work. `asked`: by the user.
    fn begin(&self, asked: bool) -> Option<(PathBuf, Version)> {
        let mut now = self.now.lock_or_recover();
        if now.is_some() {
            return None;
        }
        let (program, wanted) = self.needed()?;
        let enough = |t: Tried| t.version == wanted && (t.why.is_none() || t.times >= TRIES);
        if !asked && self.host.tried().is_some_and(enough) {
            return None;
        }
        *now = Some((0., "Starting".into()));
        Some((program, wanted))
    }

    /// Once when overseer starts, and when the user asks for it. Comes back at once.
    pub fn start(self: &Arc<Self>, asked: bool) {
        let me = self.clone();
        tauri::async_runtime::spawn(async move { me.run(asked).await });
    }

    /// Whether nothing was wrong with the decoder that is wanted the last time: it could not be
    /// fetched, or the drive was too full.
    fn later(&self) -> bool {
        let tried = self
            .host
            .tried()
            .filter(|t| Some(&t.version) == self.wanted.as_ref());
        tried.and_then(|t| t.why).is_some_and(|w| passes(&w))
    }

    /// Asks again for what could not be fetched, for as long as overseer runs.
    pub async fn keep_asking(self: Arc<Self>) {
        let mut failed = false;
        loop {
            if let Some(end) = self.looks().await {
                match &end {
                    End::Done => log::info!("replays: the looks of spells are here"),
                    // (once, not every time)
                    End::Failed(why) if !failed => {
                        log::warn!("replays: no looks of spells for now: {why}");
                    }
                    _ => {}
                }
                failed = !matches!(end, End::Done);
            }
            // (once is enough until something fails: they only change with another overseer)
            if self.files() != Files::Here {
                self.fetch_files().await;
            }
            tokio::select! {
                () = tokio::time::sleep(AGAIN) => {}
                () = self.wake.notified() => self.set_files(Files::Unknown),
            }
            let me = self.clone();
            let later = tokio::task::spawn_blocking(move || me.later()).await;
            if later.unwrap_or(false) {
                self.clone().run(false).await;
            }
        }
    }

    /// The user has another file server: what it takes to ask it is done now, and not some time later.
    pub fn server_changed(&self) {
        self.wake.notify_one();
    }

    pub fn files(&self) -> Files {
        self.files.lock_or_recover().clone()
    }
    fn set_files(&self, files: Files) {
        *self.files.lock_or_recover() = files;
    }

    /// The program to call, once it can ask the server that the user has.
    fn can_fetch(&self) -> Option<(PathBuf, Access)> {
        let (program, wanted, right) = self.there()?;
        let ready = right && !self.working() && file_server::is_of(&program, &wanted.viewer);
        let server = self.host.server().filter(|_| ready)?;
        Some((program, server))
    }

    /// One try to get everything that is not here. First it asks whether the password is right, so
    /// that nothing is said to be on its way when it isn't.
    async fn fetch_files(self: &Arc<Self>) {
        let ready = || {
            let me = self.clone();
            tokio::task::spawn_blocking(move || me.can_fetch())
        };
        if !matches!(ready().await, Ok(Some(_))) {
            return;
        }
        self.no_game().await;
        let Ok(Some((program, server))) = ready().await else {
            return;
        };
        let said = server_state(Some(&program), Some(server)).await;
        if said.is_none_or(|s| s.state != REACHABLE) {
            // (why not, the settings ask themselves)
            return;
        }
        self.set_files(Files::Fetching);
        let args = ["sounds", "--every"].map(String::from);
        let done = loop {
            match self.call(&program, &args, LOOKS_MOST, |_, _| ()).await {
                End::Busy => tokio::time::sleep(LATER).await,
                done => break done,
            }
        };
        let mut end = Files::Here;
        if let End::Failed(why) = done {
            log::warn!("replays: not all sounds from the file server: {why}");
            end = Files::Failed(why);
        }
        // (they come before, together with what asks the server)
        if end == Files::Here && self.lacks_looks().await {
            end = Files::Failed("The looks of spells could not be fetched yet".into());
        }
        self.set_files(end);
    }

    async fn lacks_looks(self: &Arc<Self>) -> bool {
        let me = self.clone();
        let lacks = move || me.there().is_some_and(|t| Version::lacks_looks(&t.0));
        tokio::task::spawn_blocking(lacks).await.unwrap_or(true)
    }

    /// One try to get them. None: there was nothing to do.
    async fn looks(self: &Arc<Self>) -> Option<End> {
        let needed = || {
            let me = self.clone();
            tokio::task::spawn_blocking(move || me.looks_needed())
        };
        needed().await.ok()??;
        self.no_game().await;
        // (a game takes its time, and the decoder may be another one by now)
        let (program, version) = needed().await.ok()??;
        Some(
            self.call(&program, &version.args(), LOOKS_MOST, |_, _| ())
                .await,
        )
    }

    async fn run(self: Arc<Self>, asked: bool) {
        let me = self.clone();
        let begun = tokio::task::spawn_blocking(move || me.begin(asked)).await;
        let Some((program, version)) = begun.ok().flatten() else {
            return;
        };
        log::info!("replays: another decoder is wanted, and is being made");
        let why = loop {
            self.no_game().await;
            let me = self.clone();
            let heard = move |part, what| *me.now.lock_or_recover() = Some((part, what));
            match self.call(&program, &version.args(), MOST, heard).await {
                End::Done if Version::beside(&program).as_ref() == Some(&version) => break None,
                End::Done => break Some("The old decoder is still in its place".into()),
                End::Failed(why) => break Some(why),
                End::Busy => tokio::time::sleep(LATER).await,
            }
        };
        match &why {
            None => log::info!("replays: the new decoder is in place"),
            Some(why) => log::warn!("replays: no new decoder: {why}"),
        }
        let before = self.host.tried().filter(|t| t.version == version);
        let counts = !why.as_deref().is_some_and(passes);
        let made = why.is_none();
        let times = before.map_or(0, |t| t.times) + u32::from(counts);
        self.host.set_tried(Tried {
            version,
            why,
            times,
        });
        *self.now.lock_or_recover() = None;
        // (what belongs to the new one: its looks, and what asks a file server)
        if made {
            self.wake.notify_one();
        }
    }

    /// Comes back when no game is played.
    async fn no_game(self: &Arc<Self>) {
        loop {
            let me = self.clone();
            let playing = tokio::task::spawn_blocking(move || me.host.playing()).await;
            if !playing.unwrap_or(true) {
                return;
            }
            tokio::time::sleep(LOOK).await;
        }
    }

    /// Calls the program, unless there is no room for the `most` that it writes.
    async fn call(
        self: &Arc<Self>,
        program: &Path,
        args: &[String],
        most: u64,
        heard: impl FnMut(f32, String) + Send + 'static,
    ) -> End {
        let (me, at) = (self.clone(), program.to_path_buf());
        let room =
            tokio::task::spawn_blocking(move || (me.host.no_room(&at, most), me.host.spare()));
        let spare = match room.await {
            Ok((None, spare)) => spare,
            Ok((Some(why), _)) => return End::Failed(why),
            Err(e) => return End::Failed(e.to_string()),
        };
        // (one from before there were servers takes no such words)
        let (me, there) = (self.clone(), program.to_path_buf());
        let server = tokio::task::spawn_blocking(move || {
            let knows = me.there().is_some_and(|t| t.2) || file_server::known(&there);
            me.host.server().filter(|_| knows)
        });
        let server = server.await.ok().flatten();
        let mut command = Command::new(program);
        // (it looks at the other drives it writes to, and again while it works)
        command
            .env("OVERSEER_RECORDINGS", &spare.recordings)
            .env("OVERSEER_SPARE", spare.bytes.to_string())
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(server) = &server {
            server.tell(&mut command);
        }
        quiet(&mut command, false);
        let mut child = match command.spawn() {
            Ok(c) => c,
            Err(e) => return End::Failed(format!("It does not start: {e}")),
        };
        if let Some(server) = &server {
            server.hand_over(&mut child).await;
        }
        let said = listen(&mut child, heard);
        let status = child.wait().await;
        let said = said.await.unwrap_or_default();
        match status {
            Ok(s) if s.success() => End::Done,
            Ok(_) => match last_line(&said) {
                why if why.contains(BUSY) => End::Busy,
                why => End::Failed(why),
            },
            Err(e) => End::Failed(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        folder: PathBuf,
        tried: Mutex<Option<Tried>>,
        game: std::sync::atomic::AtomicBool,
        full: std::sync::atomic::AtomicBool,
        server: Mutex<String>,
    }
    impl UpdateHost for Arc<Fake> {
        fn tool(&self) -> Option<PathBuf> {
            Some(self.folder.join("ovr"))
        }
        fn tried(&self) -> Option<Tried> {
            self.tried.lock().unwrap().clone()
        }
        fn set_tried(&self, tried: Tried) {
            *self.tried.lock().unwrap() = Some(tried);
        }
        fn playing(&self) -> bool {
            self.game.load(std::sync::atomic::Ordering::SeqCst)
        }
        fn spare(&self) -> Spare {
            Spare {
                recordings: self.folder.clone(),
                bytes: 7,
            }
        }
        fn no_room(&self, _: &Path, _: u64) -> Option<String> {
            let full = self.full.load(std::sync::atomic::Ordering::SeqCst);
            full.then(|| format!("{TOO_FULL}: 1 GB"))
        }
        fn server(&self) -> Option<Access> {
            let kept = file_server::tests::Kept::default();
            Access::to(&self.server.lock().unwrap(), &kept)
        }
    }

    /// A folder with a decoder and this program beside it.
    fn with(name: &str, program: &str) -> (Arc<Fake>, Arc<DecoderUpdater>) {
        let name = format!("overseer-decoder-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join(format!("ovr-bring{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&file, program).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let host = Arc::new(Fake {
            folder,
            ..Default::default()
        });
        (host.clone(), DecoderUpdater::new(Box::new(host)))
    }
    fn note(host: &Fake, version: &Version) {
        let text = serde_json::to_string(version).unwrap();
        std::fs::write(host.folder.join(HERE), text).unwrap();
    }
    /// What asks a file server is of this commit.
    fn fetcher(host: &Fake, commit: &str) {
        let name = format!("ovr-fetch{}", std::env::consts::EXE_SUFFIX);
        std::fs::write(host.folder.join(name), "").unwrap();
        std::fs::write(host.folder.join("ovr-fetch.txt"), commit).unwrap();
    }

    #[test]
    fn the_release_names_whole_commits() {
        let v = Version::wanted().expect("decoder.json has another form");
        for id in [&v.viewer, &v.training] {
            let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
            assert!(id.len() == 40 && id.bytes().all(hex), "{id}");
        }
        assert_ne!(v.viewer, v.training);
        assert!(v.data > 0);
    }

    #[test]
    fn by_itself_it_tries_each_decoder_until_it_worked_and_three_times_at_most() {
        let (host, update) = with("once", "");
        let wanted = Version::wanted().unwrap();
        // one that says nothing about itself is an older one
        assert_eq!(update.state(), Some(DecoderUpdate::Other));
        assert!(update.begin(false).is_some());
        assert!(update.begin(true).is_none(), "it is at work already");
        *update.now.lock().unwrap() = None;

        for times in 1..=TRIES {
            host.set_tried(Tried {
                version: wanted.clone(),
                why: Some("No".into()),
                times,
            });
            let failed = DecoderUpdate::Failed { why: "No".into() };
            assert_eq!(update.state(), Some(failed));
            assert_eq!(update.begin(false).is_some(), times < TRIES);
            *update.now.lock().unwrap() = None;
        }
        assert!(update.begin(true).is_some());
        *update.now.lock().unwrap() = None;

        // it worked, and then the user went back to the one before
        host.set_tried(Tried {
            version: wanted.clone(),
            why: None,
            times: 1,
        });
        assert_eq!(update.state(), Some(DecoderUpdate::Other));
        assert!(update.begin(false).is_none());

        // what was tried for another release doesn't count
        let before = Version { data: 0, ..wanted };
        host.set_tried(Tried {
            version: before.clone(),
            why: None,
            times: 1,
        });
        note(&host, &before);
        assert!(update.begin(false).is_some());
        std::fs::remove_dir_all(&host.folder).unwrap();
    }

    #[test]
    fn nothing_to_do_with_the_right_one_or_without_the_program() {
        let (host, update) = with("none", "");
        note(&host, &Version::wanted().unwrap());
        assert_eq!((update.state(), update.begin(true)), (None, None));
        std::fs::remove_dir_all(&host.folder).unwrap();
        assert_eq!((update.state(), update.begin(true)), (None, None));
    }

    #[test]
    fn what_asks_a_server_is_made_ready_and_used_only_with_one() {
        let (host, update) = with("server", "");
        let wanted = Version::wanted().unwrap();
        note(&host, &wanted);
        assert!(update.looks_needed().is_some(), "also without a server");
        fetcher(&host, "another");
        assert!(update.looks_needed().is_some());
        *host.server.lock().unwrap() = "https://a.b".into();
        assert!(update.can_fetch().is_none());
        fetcher(&host, &wanted.viewer);
        assert!(update.looks_needed().is_none());

        assert!(update.can_fetch().is_some());
        *host.server.lock().unwrap() = String::new();
        assert!(update.can_fetch().is_none());
        std::fs::remove_dir_all(&host.folder).unwrap();
    }

    /// The contract with the program, and what the settings are told.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_new_password_is_tried_and_then_everything_is_fetched() {
        let program = "#!/bin/sh\ncd \"${0%/*}\"\ncat > /dev/null\nall=\"$*\"; echo \"${all%% --server*}\" >> called\n\
            [ $1 = server ] && { cat state; exit; }\n[ -e good ] || { echo The connection broke off >&2; exit 1; }\n";
        let (host, update) = with("files", program);
        let wanted = Version::wanted().unwrap();
        note(&host, &wanted);
        fetcher(&host, &wanted.viewer);
        let write = |name: &str, s: &str| std::fs::write(host.folder.join(name), s).unwrap();
        let called = || {
            let all = std::fs::read_to_string(host.folder.join("called")).unwrap_or_default();
            let _ = std::fs::remove_file(host.folder.join("called"));
            all
        };
        write("state", "wrong");
        update.fetch_files().await;
        assert_eq!((called().as_str(), update.files()), ("", Files::Unknown));
        *host.server.lock().unwrap() = "https://a.b".into();
        update.fetch_files().await;
        assert_eq!(
            (called().as_str(), update.files()),
            ("server\n", Files::Unknown)
        );
        write("state", "reachable");
        update.fetch_files().await;
        assert_eq!(called(), "server\nsounds --every\n");
        assert_eq!(
            update.files(),
            Files::Failed("The connection broke off".into())
        );

        // and while overseer runs, without a new start
        write("good", "");
        let keep = tokio::spawn(update.clone().keep_asking());
        while update.files() != Files::Here {
            tokio::time::sleep(LOOK).await;
        }
        assert_eq!(called(), "server\nsounds --every\n");
        tokio::time::sleep(AGAIN * 20).await;
        assert_eq!(called(), "", "once is enough");
        update.server_changed();
        while called().is_empty() {
            tokio::time::sleep(LOOK).await;
        }
        keep.abort();
        std::fs::remove_dir_all(&host.folder).unwrap();
    }

    /// The contract with the program: how it is called, and what it says.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_program_is_called_and_heard() {
        let wanted = Version::wanted().unwrap();
        let asked = format!(
            "auto --viewer-commit {} --training-commit {} --data {}",
            wanted.viewer, wanted.training, wanted.data
        );
        let (host, update) = with(
            "called",
            &format!("#!/bin/sh\n[ \"$*\" = '{asked}' ] || exit 3\necho 'story' >&2\necho 'Rust is missing' >&2\nexit 1\n"),
        );
        update.clone().run(false).await;
        let why = "Rust is missing".to_string();
        assert_eq!(update.state(), Some(DecoderUpdate::Failed { why }));

        let text = serde_json::to_string(&wanted).unwrap();
        let program = host.folder.join("ovr-bring");
        let good =
            format!("#!/bin/sh\necho 'progress 0.5 Half'\necho '{text}' > \"${{0%/*}}/{HERE}\"\n");
        std::fs::write(&program, good).unwrap();
        // the next start of overseer
        update.clone().run(false).await;
        assert_eq!(update.state(), None);
        let (version, why, times) = (wanted, None, 2);
        assert_eq!(
            host.tried(),
            Some(Tried {
                version,
                why,
                times
            })
        );
        std::fs::remove_dir_all(&host.folder).unwrap();
    }

    /// Not even the program that waits by itself.
    #[cfg(unix)]
    #[tokio::test]
    async fn nothing_is_started_while_a_game_is_played() {
        use std::sync::atomic::Ordering::SeqCst;
        let (host, update) = with(
            "game",
            "#!/bin/sh\necho x >> \"${0%/*}/called\"\necho No >&2\nexit 1\n",
        );
        let called = || std::fs::read_to_string(host.folder.join("called")).unwrap_or_default();
        for asked in [false, true] {
            let before = called();
            host.game.store(true, SeqCst);
            let run = tokio::spawn(update.clone().run(asked));
            tokio::time::sleep(LOOK * 20).await;
            assert!(!run.is_finished());
            assert_eq!(called(), before);
            let state = update.state();
            assert!(
                matches!(state, Some(DecoderUpdate::Working { waiting: true, .. })),
                "{state:?}"
            );
            host.game.store(false, SeqCst);
            run.await.unwrap();
            assert_eq!(called(), before + "x\n");
        }
        std::fs::remove_dir_all(&host.folder).unwrap();
    }

    /// The decoder is the right one, and the network was down when its looks were fetched.
    #[cfg(unix)]
    #[tokio::test]
    async fn looks_are_asked_for_until_they_are_here_and_nobody_is_told() {
        use std::sync::atomic::Ordering::SeqCst;
        let wanted = Version::wanted().unwrap();
        // fails twice, the second time because another one is at work, and then brings them
        let program = "#!/bin/sh\ncd \"${0%/*}\"\necho x >> called\necho 'progress 0.5 Half'\n\
            case $(wc -l < called) in *1) echo No >&2; exit 1;; *2) echo 'ovr-bring runs already' >&2; exit 1;; esac\n\
            echo abc > looks.txt\n";
        let (host, update) = with("looks", program);
        let called = || std::fs::read_to_string(host.folder.join("called")).unwrap_or_default();
        let named = |looks: &str| {
            let mut note = serde_json::to_value(&wanted).unwrap();
            note["looks"] = looks.into();
            std::fs::write(host.folder.join(HERE), note.to_string()).unwrap();
        };
        // a decoder that names none lacks none, and another decoder is not asked for its looks
        note(&host, &wanted);
        fetcher(&host, &wanted.viewer);
        assert!(update.looks().await.is_none());
        named("abc");
        assert!(update.looks_needed().is_some());
        *update.now.lock().unwrap() = Some((0., String::new()));
        assert!(update.looks_needed().is_none(), "it is at work");
        *update.now.lock().unwrap() = None;

        host.game.store(true, SeqCst);
        let keep = tokio::spawn(update.clone().keep_asking());
        tokio::time::sleep(LOOK * 20).await;
        assert_eq!(called(), "", "a game is played");
        host.game.store(false, SeqCst);
        while update.looks_needed().is_some() {
            assert_eq!((update.state(), host.tried()), (None, None));
            tokio::time::sleep(LOOK).await;
        }
        tokio::time::sleep(AGAIN * 20).await;
        assert_eq!(called(), "x\n".repeat(3), "and then no more");
        keep.abort();
        std::fs::remove_dir_all(&host.folder).unwrap();
    }

    /// What can't be fetched is asked for until it comes; what is really wrong is not.
    #[cfg(unix)]
    #[tokio::test]
    async fn only_a_decoder_that_could_not_be_fetched_is_tried_again_while_overseer_runs() {
        let wanted = Version::wanted().unwrap();
        let (host, update) = with(
            "offline",
            "#!/bin/sh\ncd \"${0%/*}\"\necho x >> called\n[ $(wc -l < called) -gt 5 ] || { echo \"It has no access, or GitHub can't be reached\" >&2; exit 1; }\n\
             echo 'It could not be built' >&2\nexit 1\n",
        );
        let called = || std::fs::read_to_string(host.folder.join("called")).unwrap_or_default();
        update.clone().run(false).await;
        assert!(update.later());
        assert_eq!(host.tried().unwrap().times, 0);
        let keep = tokio::spawn(update.clone().keep_asking());
        while update.later() || update.working() {
            tokio::time::sleep(LOOK).await;
        }
        // five times nothing came, which is more than `TRIES`; the sixth time it could not be built
        tokio::time::sleep(AGAIN * 20).await;
        assert_eq!(called(), "x\n".repeat(6), "it is not built in circles");
        let (version, why, times) = (wanted, Some("It could not be built".into()), 1);
        let tried = Tried {
            version,
            why,
            times,
        };
        assert_eq!(host.tried(), Some(tried));
        assert!(update.begin(false).is_some(), "at the next start");
        keep.abort();
        std::fs::remove_dir_all(&host.folder).unwrap();
    }

    /// Nothing is started that would fill the drive, and it goes on by itself when there is room.
    #[cfg(unix)]
    #[tokio::test]
    async fn without_room_for_recordings_the_update_waits_and_says_so() {
        use std::sync::atomic::Ordering::SeqCst;
        let (host, update) = with(
            "full",
            "#!/bin/sh\necho \"$OVERSEER_SPARE $OVERSEER_RECORDINGS\" >> \"${0%/*}/called\"\necho No >&2\nexit 1\n",
        );
        host.full.store(true, SeqCst);
        update.clone().run(false).await;
        let called = || std::fs::read_to_string(host.folder.join("called")).unwrap_or_default();
        assert_eq!((called(), host.tried().unwrap().times), (String::new(), 0));
        let Some(DecoderUpdate::Failed { why }) = update.state() else {
            panic!("nobody is told");
        };
        assert!(why.starts_with(TOO_FULL));
        let keep = tokio::spawn(update.clone().keep_asking());
        tokio::time::sleep(AGAIN * 20).await;
        assert_eq!(called(), "");
        host.full.store(false, SeqCst);
        while update.later() || update.working() {
            tokio::time::sleep(LOOK).await;
        }
        assert_eq!(called(), format!("7 {}\n", host.folder.display()));
        keep.abort();
        std::fs::remove_dir_all(&host.folder).unwrap();
    }

    /// The contract with the page: exactly the file its tests read.
    #[test]
    fn the_page_gets_the_form_it_reads() {
        let working = |waiting| DecoderUpdate::Working {
            part: 0.25,
            what: "Building the new decoder, 1 of 9".into(),
            waiting,
        };
        let why = "Rust is missing on this PC, so the new decoder can't be built".into();
        let sent = [
            None,
            Some(working(false)),
            Some(working(true)),
            Some(DecoderUpdate::Failed { why }),
            Some(DecoderUpdate::Other),
        ];
        let form: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../src/lib/review/decoderUpdate.example.json"
        ))
        .unwrap();
        assert_eq!(serde_json::to_value(sent).unwrap(), form);
    }
}
