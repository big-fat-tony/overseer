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
//! Overseer calls it once for each decoder that is wanted. When that fails (the computer may have
//! been offline), the next starts of overseer try again, `TRIES` in all, and then only the user
//! does. Who goes back to the old one is left with it.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

use super::decode::{last_line, listen, quiet};
use crate::domain::sync_ext::LockExt;

const WANTED: &str = include_str!("../../../../decoder.json");
/// Beside the decoder: which one it is. Older ones have no such file.
const HERE: &str = "programs.json";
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
        serde_json::from_str(WANTED).ok()
    }
    fn beside(program: &Path) -> Option<Self> {
        let file = std::fs::read(program.with_file_name(HERE)).ok()?;
        serde_json::from_slice(&file).ok()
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
    fn playing(&self) -> bool;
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
        })
    }

    /// The program to call and the decoder it should make, when another one is here.
    fn needed(&self) -> Option<(PathBuf, Version)> {
        let name = format!("ovr-bring{}", std::env::consts::EXE_SUFFIX);
        let program = self.host.tool()?.with_file_name(name);
        let wanted = self.wanted.clone()?;
        (program.is_file() && Version::beside(&program).as_ref() != Some(&wanted))
            .then_some((program, wanted))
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

    async fn run(self: Arc<Self>, asked: bool) {
        let me = self.clone();
        let begun = tokio::task::spawn_blocking(move || me.begin(asked)).await;
        let Some((program, version)) = begun.ok().flatten() else {
            return;
        };
        log::info!("replays: another decoder is wanted, and is being made");
        let why = loop {
            self.no_game().await;
            match self.call(&program, &version).await {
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
        let times = before.map_or(0, |t| t.times) + 1;
        self.host.set_tried(Tried {
            version,
            why,
            times,
        });
        *self.now.lock_or_recover() = None;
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

    async fn call(self: &Arc<Self>, program: &Path, version: &Version) -> End {
        let mut command = Command::new(program);
        command
            .args(version.args())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        quiet(&mut command, false);
        let mut child = match command.spawn() {
            Ok(c) => c,
            Err(e) => return End::Failed(format!("It does not start: {e}")),
        };
        let me = self.clone();
        let said = listen(&mut child, move |part, what| {
            *me.now.lock_or_recover() = Some((part, what));
        });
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
