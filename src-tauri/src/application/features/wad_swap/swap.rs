//! Putting League's own files back where Overseer swapped whole WADs of the game for patched ones.
//! The swapping itself is switched off (`IN_GAMES`): League's protection reports the changed files.
//!
//! Beside the game's WAD a swap keeps:
//!
//! - `<name>.overseer-orig`: a copy of the game's own file;
//! - `<name>.overseer-mod`: the patched file;
//! - `<name>.overseer-tmp`: a link on its way into the game's path.
//!
//! The game's path is a hard link to one of the first two, or a file that Riot's client put there
//! since (a repair, a new version). The state file says which WADs may hold the patched one. Every
//! WAD is judged on its own by what lies in its place, and nothing is touched while a game runs.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

pub const ORIG: &str = ".overseer-orig";
pub const MODDED: &str = ".overseer-mod";
const TMP: &str = ".overseer-tmp";
/// Whether skins go into real games. Every way to change one of League's files for a skin goes
/// through `prepare` and `swap_in`, and neither does anything while this is false.
pub const IN_GAMES: bool = false;
/// Disks round the time a file was written at.
const ROUNDED_NS: u64 = 2_000_000_000;

/// A file's size and modification time: which version of it this is.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub len: u64,
    pub mtime_ns: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> io::Result<Stamp> {
        let meta = fs::metadata(path)?;
        let mtime_ns = meta
            .modified()?
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        Ok(Stamp {
            len: meta.len(),
            mtime_ns,
        })
    }
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
struct State {
    /// The game's DATA/FINAL the paths below are relative to.
    final_dir: String,
    /// The game's own file of each WAD, as it was when `.overseer-orig` was copied from it.
    originals: BTreeMap<String, Stamp>,
    /// The patched file of each WAD, as it was written. Without `since` it means something else
    /// (from versions that copied WADs from a patched folder), and is not read.
    #[serde(default)]
    modded: BTreeMap<String, Stamp>,
    /// Of each WAD whose `.overseer-mod` was built from skins: the digest of the chunks written.
    #[serde(default)]
    built: BTreeMap<String, String>,
    /// The WADs whose game path holds the patched file now (or may, after a crash).
    swapped_in: Vec<String>,
    /// When the last swap wrote this file (nanoseconds). None: nothing has been put back since.
    #[serde(default)]
    since: Option<u64>,
    /// Files nobody can say whose they are, as they were looked at: not read again and again.
    #[serde(default)]
    unsure: BTreeMap<String, Stamp>,
}

impl State {
    /// Every WAD there is anything of, the champions' first: a champion's patched file may need
    /// what the patched hosts (Global, the maps) carry, never the other way round.
    fn all(&self) -> Vec<String> {
        let all: BTreeSet<_> = (self.swapped_in.iter())
            .chain(self.originals.keys())
            .chain(self.modded.keys())
            .chain(self.built.keys())
            .cloned()
            .collect();
        let mut all: Vec<_> = all.into_iter().collect();
        champions_last(&mut all);
        all.reverse();
        all
    }

    fn forget(&mut self, rel: &str) {
        self.originals.remove(rel);
        self.modded.remove(rel);
        self.built.remove(rel);
        self.unsure.remove(rel);
        self.swapped_in.retain(|r| r != rel);
    }
}

/// What is still to be done.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Left {
    /// This many of League's files are, or may be, still ours.
    pub ours: usize,
    /// Of this many the copies beside them are still there.
    pub copies: usize,
    /// A game runs: nothing was touched from then on.
    pub game_runs: bool,
    /// League isn't where it was.
    pub away: bool,
    /// Why, for the log.
    pub why: Vec<String>,
}

impl Left {
    pub fn nothing(&self) -> bool {
        *self == Left::default()
    }
}

/// Whose file lies in the game's place.
enum InPlace {
    /// League's own: the one that was there before, or one that Riot's client put there since.
    Leagues,
    Ours,
    Unsure(Stamp),
    Gone,
}

pub struct Swapper {
    final_dir: PathBuf,
    state_path: PathBuf,
    /// `link_into`; tests have one that refuses, as Windows does with a file in use.
    put: fn(&Path, &Path) -> io::Result<()>,
}

/// A game WAD's new chunks, built from skins: (path under DATA/FINAL, [(offset, bytes)]).
pub type BuiltWad = (String, Vec<(u64, Vec<u8>)>);

fn chunks_digest(chunks: &[(u64, Vec<u8>)]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for (off, data) in chunks {
        h.update(off.to_le_bytes());
        h.update((data.len() as u64).to_le_bytes());
        h.update(data);
    }
    format!("{:x}", h.finalize())
}

/// `orig` with `chunks` written over it, as `dst` (whole or not at all).
fn write_built(orig: &Path, dst: &Path, chunks: &[(u64, Vec<u8>)]) -> Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let tmp = with_suffix(dst, TMP);
    let _ = fs::remove_file(&tmp);
    let result = (|| -> Result<()> {
        fs::copy(orig, &tmp).with_context(|| format!("copying {}", orig.display()))?;
        let mut f = fs::OpenOptions::new().write(true).open(&tmp)?;
        let len = f.metadata()?.len();
        for (off, data) in chunks {
            if off + data.len() as u64 > len {
                bail!("a chunk runs past the end of {}", orig.display());
            }
            f.seek(SeekFrom::Start(*off))?;
            f.write_all(data)?;
        }
        super::on_disk(&f)?;
        drop(f);
        fs::rename(&tmp, dst).with_context(|| format!("putting {} in place", dst.display()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Champions' WADs are swapped in last and taken out first: a champion's patched BIN may link
/// to files the patched hosts (Global, the maps) carry, never the other way round.
fn champions_last(rels: &mut [String]) {
    rels.sort_by_key(|r| {
        (
            r.to_ascii_lowercase().starts_with("champions/"),
            r.to_ascii_lowercase(),
        )
    });
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Copy `src` to `dst` whole or not at all (through `dst`'s temporary name).
fn copy_whole(src: &Path, dst: &Path) -> Result<()> {
    let tmp = with_suffix(dst, TMP);
    let _ = fs::remove_file(&tmp);
    fs::copy(src, &tmp).with_context(|| format!("copying {}", src.display()))?;
    // The copy keeps the source's time (Windows' copy does already): its stamp is the source's
    let copy = fs::OpenOptions::new().write(true).open(&tmp)?;
    copy.set_modified(fs::metadata(src)?.modified()?)?;
    super::on_disk(&copy)?;
    drop(copy);
    if let Err(e) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("putting {} in place", dst.display()));
    }
    Ok(())
}

/// Make `dst` the file `src` is: a hard link renamed over it (a copy where links are refused).
/// `dst`'s path is never left empty: it is the old file until the rename, then the new one.
fn link_into(src: &Path, dst: &Path) -> io::Result<()> {
    let tmp = with_suffix(dst, TMP);
    let _ = fs::remove_file(&tmp);
    if fs::hard_link(src, &tmp).is_err() {
        fs::copy(src, &tmp)?;
        // (the time says which version of a file it is)
        let copy = fs::OpenOptions::new().write(true).open(&tmp)?;
        copy.set_modified(fs::metadata(src)?.modified()?)?;
    }
    fs::rename(&tmp, dst).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// Whether two files hold the same. A file that isn't there holds nothing.
fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    use std::io::Read;
    const PIECE: u64 = 1 << 20;
    let open = |p: &Path| match fs::File::open(p) {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    let (Some(mut a), Some(mut b)) = (open(a)?, open(b)?) else {
        return Ok(false);
    };
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![], vec![]);
    loop {
        x.clear();
        y.clear();
        (&mut a).take(PIECE).read_to_end(&mut x)?;
        (&mut b).take(PIECE).read_to_end(&mut y)?;
        if x != y {
            return Ok(false);
        }
        if x.is_empty() {
            return Ok(true);
        }
    }
}

/// None: there is no such file.
fn stamp_of(path: &Path) -> io::Result<Option<Stamp>> {
    match Stamp::of(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

impl Swapper {
    pub fn new(final_dir: PathBuf, state_path: PathBuf) -> Self {
        Self {
            final_dir,
            state_path,
            put: link_into,
        }
    }

    /// What the state file says. Without one that can be read: what lies beside the game's files.
    /// None: there is nothing.
    fn load(&self) -> Result<Option<State>> {
        let bytes = match fs::read(&self.state_path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(self.strays()),
            Err(e) => return Err(e).context("reading the WAD swap state"),
        };
        let Ok(mut state) = serde_json::from_slice::<State>(&bytes) else {
            return Ok(self.strays());
        };
        if state.since.is_none() {
            let since = Stamp::of(&self.state_path)?.mtime_ns;
            state.since = Some(since);
            // The patched files were written before it. One written later was changed by somebody
            // else since, through the game's path, as that is the same file.
            state.modded.clear();
            let dir = self.state_final_dir(&state);
            for rel in state.built.keys() {
                let modded = Stamp::of(&with_suffix(&Self::game_path(&dir, rel), MODDED));
                let before = |m: &Stamp| m.mtime_ns <= since.saturating_add(ROUNDED_NS);
                if let Some(m) = modded.ok().filter(before) {
                    state.modded.insert(rel.clone(), m);
                }
            }
        }
        Ok(Some(state))
    }

    /// Our copies beside the game's files, when no state file tells of them. What their originals
    /// were is not known then, so none of them is ever put back.
    fn strays(&self) -> Option<State> {
        let mut state = State {
            final_dir: self.final_dir.to_string_lossy().into_owned(),
            since: Some(0),
            ..State::default()
        };
        for folder in ["", "Champions/", "Maps/Shipping/"] {
            let files = fs::read_dir(self.final_dir.join(folder));
            for f in files.into_iter().flatten().flatten() {
                let name = f.file_name().to_string_lossy().into_owned();
                let ours = [ORIG, MODDED, TMP];
                let Some(wad) = ours.iter().find_map(|s| name.strip_suffix(s)) else {
                    continue;
                };
                let rel = format!("{folder}{wad}");
                let game = Self::game_path(&self.final_dir, &rel);
                let now = Stamp::of(&game).ok();
                let modded = Stamp::of(&with_suffix(&game, MODDED)).ok();
                if now.is_some() && now == modded && !state.swapped_in.contains(&rel) {
                    state.swapped_in.push(rel.clone());
                }
                state.built.insert(rel, String::new());
            }
        }
        (!state.built.is_empty()).then_some(state)
    }

    fn save(&self, state: &State) -> Result<()> {
        if let Some(dir) = self.state_path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = with_suffix(&self.state_path, ".tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(state)?)?;
        // flushed through a writable handle: Windows refuses to flush a read-only one
        super::on_disk(&fs::OpenOptions::new().write(true).open(&tmp)?)?;
        fs::rename(&tmp, &self.state_path)?;
        Ok(())
    }

    /// The final dir the recorded state's paths are relative to (that of an earlier install
    /// when the game has moved since).
    fn state_final_dir(&self, state: &State) -> PathBuf {
        if state.final_dir.is_empty() {
            self.final_dir.clone()
        } else {
            PathBuf::from(&state.final_dir)
        }
    }

    fn game_path(final_dir: &Path, rel: &str) -> PathBuf {
        rel.split('/')
            .fold(final_dir.to_path_buf(), |p, part| p.join(part))
    }

    /// Whose file lies at the game's path now. A patched file is as long as its original.
    ///
    /// The path may be the same file as one of our copies, and then whoever writes into it in
    /// place changes that copy too: it proves something only while it is as it was recorded.
    fn in_place(state: &State, rel: &str, game: &Path) -> io::Result<InPlace> {
        let Some(now) = stamp_of(game)? else {
            return Ok(InPlace::Gone);
        };
        let original = state.originals.get(rel);
        if original.is_some_and(|o| *o == now || o.len != now.len) {
            return Ok(InPlace::Leagues);
        }
        let written = state.modded.get(rel);
        if written == Some(&now) {
            return Ok(InPlace::Ours);
        }
        if state.unsure.get(rel) == Some(&now) {
            return Ok(InPlace::Unsure(now));
        }
        // As long as ours, but written at another time: only what is in it can tell
        if same_bytes(game, &with_suffix(game, ORIG))? {
            return Ok(InPlace::Leagues);
        }
        let ours = with_suffix(game, MODDED);
        Ok(match stamp_of(&ours)? {
            // (perhaps one and the same file, written into since)
            Some(m) if m == now => InPlace::Unsure(now),
            Some(_) if same_bytes(game, &ours)? => InPlace::Ours,
            Some(m) if written.is_none_or(|w| *w == m) => InPlace::Leagues,
            _ => InPlace::Unsure(now),
        })
    }

    /// Whether the game got a new version since the last swap; also when nobody can say.
    fn new_version(state: &State, final_dir: &Path) -> bool {
        let game = final_dir.ancestors().nth(2).unwrap_or(final_dir);
        let version = Stamp::of(&game.join("content-metadata.json"));
        version.map_or(true, |v| v.mtime_ns > state.since.unwrap_or(0))
    }

    /// Puts League's own file back wherever ours still lies, and deletes our copies beside every
    /// file that is League's own. One that fails doesn't stop the others. Nothing is touched while
    /// `game_runs`.
    pub fn put_back(&self, game_runs: &dyn Fn() -> bool) -> Result<Left> {
        let mut left = Left::default();
        let Some(mut state) = self.load()? else {
            return Ok(left);
        };
        let final_dir = self.state_final_dir(&state);
        if !final_dir.is_dir() {
            left.away = !state.all().is_empty();
            return Ok(left);
        }
        // (first, as `load` reads the time of the file as it was)
        let mut saved = State::default();
        for rel in state.all() {
            if state != saved {
                self.save_if_new(&state)?;
                saved = state.clone();
            }
            if game_runs() {
                left.game_runs = true;
                break;
            }
            let game = Self::game_path(&final_dir, &rel);
            match self.put_one_back(&mut state, &rel, &game, &final_dir, game_runs) {
                Ok(true) => {}
                Ok(false) => left.copies += 1,
                Err(e) => left.why.push(format!("{rel}: {e:#}")),
            }
        }
        left.ours = state.swapped_in.len();
        if state.all().is_empty() {
            match fs::remove_file(&self.state_path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        } else {
            self.save_if_new(&state)?;
        }
        Ok(left)
    }

    /// (tried again and again, it says the same most of the time)
    fn save_if_new(&self, state: &State) -> Result<()> {
        if fs::read(&self.state_path).ok() == Some(serde_json::to_vec_pretty(state)?) {
            return Ok(());
        }
        self.save(state)
    }

    /// True: League's own file is in its place, and nothing of ours is left. False: ours isn't
    /// in its place, but copies are still there.
    fn put_one_back(
        &self,
        state: &mut State,
        rel: &str,
        game: &Path,
        final_dir: &Path,
        game_runs: &dyn Fn() -> bool,
    ) -> Result<bool> {
        let swapped_in = state.swapped_in.iter().any(|r| r == rel);
        let orig = with_suffix(game, ORIG);
        let recorded = state.originals.get(rel).copied();
        let good = recorded.is_some() && Stamp::of(&orig).ok() == recorded;
        match Self::in_place(state, rel, game).context("it can't be read")? {
            InPlace::Leagues => {}
            InPlace::Unsure(now) => {
                state.unsure.insert(rel.into(), now);
                if swapped_in {
                    bail!("nobody can tell whose file this is: Riot's client has to repair it");
                }
                return Ok(false);
            }
            // Riot's client is about to write it, or somebody deleted it
            InPlace::Gone if !(swapped_in && good) || Self::new_version(state, final_dir) => {
                state.swapped_in.retain(|r| r != rel);
                return Ok(false);
            }
            InPlace::Gone | InPlace::Ours => {
                if !swapped_in {
                    state.swapped_in.push(rel.into());
                }
                if !good {
                    bail!(
                        "the kept original is missing or damaged: Riot's client has to repair it"
                    );
                }
                if game_runs() {
                    bail!("a game has begun");
                }
                (self.put)(&orig, game).context("the original can't be put back")?;
                if Stamp::of(game).ok() != recorded {
                    bail!("the original was put back, but something else lies there");
                }
                log::info!("[WAD SWAP] {rel}: the game's own file is back");
            }
        }
        // League's own file is in its place
        state.swapped_in.retain(|r| r != rel);
        for suffix in [MODDED, ORIG, TMP] {
            match fs::remove_file(with_suffix(game, suffix)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Ok(false),
                _ => {}
            }
        }
        state.forget(rel);
        Ok(true)
    }
}

/// Swapping patched files in. Off: see `IN_GAMES`.
impl Swapper {
    /// Whether any WAD may hold the patched file now.
    pub fn is_swapped_in(&self) -> Result<bool> {
        Ok(self.load()?.is_some_and(|s| !s.swapped_in.is_empty()))
    }

    /// The state for a swap. `load` finds out the rest from what is on the disk afterwards.
    fn swapping_state(&self) -> Result<State> {
        Ok(State {
            since: None,
            ..self.load()?.unwrap_or_default()
        })
    }

    pub fn prepare(&self, built: &[BuiltWad]) -> Result<Vec<String>> {
        if !IN_GAMES {
            bail!("skins in real games are switched off");
        }
        self.prepare_files(built)
    }

    pub fn swap_in(&self, rels: &[String]) -> Result<()> {
        if !IN_GAMES {
            bail!("skins in real games are switched off");
        }
        self.swap_files_in(rels)
    }

    /// Keep a copy of the game's own file of `rel` next to it, unless the one kept is current.
    fn ensure_original(&self, state: &mut State, rel: &str) -> Result<()> {
        let game = Self::game_path(&self.final_dir, rel);
        let orig = with_suffix(&game, ORIG);
        let game_now = Stamp::of(&game)?;
        let orig_ok = state.originals.get(rel) == Some(&game_now)
            && Stamp::of(&orig)
                .map(|s| s.len == game_now.len)
                .unwrap_or(false);
        if !orig_ok {
            log::info!("[WAD SWAP] {rel}: keeping a copy of the game's file");
            copy_whole(&game, &orig)?;
            state.originals.insert(rel.to_string(), game_now);
            self.save(state)?;
        }
        Ok(())
    }

    /// Get the original and the patched copy of every WAD in `built` (WADs made from skins)
    /// ready next to the game's file. Writes only what changed since the last time (a game
    /// update, other skins). Returns the WADs that are ready.
    fn prepare_files(&self, built: &[BuiltWad]) -> Result<Vec<String>> {
        let mut state = self.swapping_state()?;
        if !state.swapped_in.is_empty() {
            bail!("the patched WADs of an earlier game are still in: put the originals back first");
        }
        state.final_dir = self.final_dir.to_string_lossy().into_owned();
        let mut ready = Vec::new();
        for (rel, chunks) in built {
            if !Self::game_path(&self.final_dir, rel).is_file() {
                log::warn!("[WAD SWAP] {rel}: the game has no such WAD, left out");
                continue;
            }
            self.ensure_original(&mut state, rel)?;
            let game = Self::game_path(&self.final_dir, rel);
            let modded = with_suffix(&game, MODDED);
            let digest = chunks_digest(chunks);
            let modded_ok = state.built.get(rel) == Some(&digest)
                && Stamp::of(&modded)
                    .map(|s| Some(s.len) == state.originals.get(rel).map(|o| o.len))
                    .unwrap_or(false);
            if !modded_ok {
                log::info!("[WAD SWAP] {rel}: writing the skins' {} slot(s) into a copy of the game's file", chunks.len());
                write_built(&with_suffix(&game, ORIG), &modded, chunks)?;
                state.modded.remove(rel);
                state.built.insert(rel.clone(), digest);
                self.save(&state)?;
            }
            ready.push(rel.clone());
        }
        champions_last(&mut ready);
        self.save(&state)?;
        Ok(ready)
    }

    /// Put the patched file at the game's path of every WAD in `rels` (hosts first). Recorded
    /// before anything changes; on an error the WADs already swapped in stay recorded, for
    /// `swap_out`.
    fn swap_files_in(&self, rels: &[String]) -> Result<()> {
        let mut state = self.swapping_state()?;
        let mut rels = rels.to_vec();
        champions_last(&mut rels);
        for rel in &rels {
            if !state.swapped_in.contains(rel) {
                state.swapped_in.push(rel.clone());
            }
        }
        self.save(&state)?;
        for rel in &rels {
            let game = Self::game_path(&self.final_dir, rel);
            link_into(&with_suffix(&game, MODDED), &game)
                .with_context(|| format!("swapping in {rel}"))?;
            log::info!("[WAD SWAP] {rel}: patched file in");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod tempdir {
        use std::path::PathBuf;
        use std::sync::atomic::{AtomicU32, Ordering};

        static N: AtomicU32 = AtomicU32::new(0);

        pub struct Dir(pub PathBuf);

        impl Dir {
            pub fn new() -> Dir {
                let p = std::env::temp_dir().join(format!(
                    "overseer-wad-swap-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::SeqCst)
                ));
                std::fs::create_dir_all(&p).unwrap();
                Dir(p)
            }
        }

        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    struct Setup {
        _tmp: tempdir::Dir,
        final_dir: PathBuf,
        swapper: Swapper,
    }

    fn setup() -> Setup {
        let tmp = tempdir::Dir::new();
        let final_dir = tmp.0.join("Game/DATA/FINAL");
        fs::create_dir_all(final_dir.join("Champions")).unwrap();
        fs::write(final_dir.join("Global.wad.client"), b"global original").unwrap();
        fs::write(
            final_dir.join("Champions/Annie.wad.client"),
            b"annie original",
        )
        .unwrap();
        fs::write(
            final_dir.join("Champions/Ahri.wad.client"),
            b"ahri original",
        )
        .unwrap();
        let swapper = Swapper::new(final_dir.clone(), tmp.0.join("state/wad-swap.json"));
        Setup {
            _tmp: tmp,
            final_dir,
            swapper,
        }
    }

    /// A skin's build: "original" overwritten with "PATCHED!" in Global and Annie's WAD.
    fn skin() -> Vec<BuiltWad> {
        vec![
            (
                "Champions/Annie.wad.client".to_string(),
                vec![(6u64, b"PATCHED!".to_vec())],
            ),
            (
                "Global.wad.client".to_string(),
                vec![(7u64, b"PATCHED!".to_vec())],
            ),
        ]
    }

    fn read(p: PathBuf) -> String {
        String::from_utf8(fs::read(p).unwrap()).unwrap()
    }

    const GLOBAL: &str = "Global.wad.client";
    const ANNIE: &str = "Champions/Annie.wad.client";
    const NO_GAME: &dyn Fn() -> bool = &|| false;

    fn aged(path: &Path, hours: u64) {
        let then = std::time::SystemTime::now() - std::time::Duration::from_secs(hours * 3600);
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(then).unwrap();
    }

    impl Setup {
        fn at(&self, rel: &str) -> PathBuf {
            self.final_dir.join(rel)
        }
        fn has(&self, rel: &str) -> String {
            read(self.at(rel))
        }
        fn left(&self) -> Left {
            self.swapper.put_back(NO_GAME).unwrap()
        }
        /// Nothing of ours is anywhere.
        fn clean(&self) -> bool {
            let ours = |f: &String| f.contains(".overseer-");
            !self.files().keys().any(ours) && !self.swapper.state_path.exists()
        }
        /// Every file of the game, by name.
        fn files(&self) -> BTreeMap<String, Vec<u8>> {
            let folders = ["", "Champions"].map(|f| self.at(f));
            let files = folders.iter().flat_map(|f| fs::read_dir(f).unwrap());
            let files = files.map(|f| f.unwrap().path()).filter(|f| f.is_file());
            files
                .map(|f| (f.display().to_string(), fs::read(f).unwrap()))
                .collect()
        }
    }

    /// What a version that still swapped left behind: Global and Annie patched, an hour ago.
    fn left_in() -> Setup {
        let s = setup();
        for f in [GLOBAL, ANNIE] {
            aged(&s.at(f), 3);
        }
        let version = s.final_dir.join("../../content-metadata.json");
        fs::write(&version, "{}").unwrap();
        aged(&version, 3);
        let ready = s.swapper.prepare_files(&skin()).unwrap();
        assert_eq!(ready, [GLOBAL, ANNIE]);
        for f in [GLOBAL, ANNIE] {
            aged(&with_suffix(&s.at(f), MODDED), 2);
        }
        s.swapper.swap_files_in(&ready).unwrap();
        // the form such a version wrote
        let state = fs::read(&s.swapper.state_path).unwrap();
        let mut state: serde_json::Value = serde_json::from_slice(&state).unwrap();
        let fields = state.as_object_mut().unwrap();
        fields.retain(|k, _| k != "since" && k != "unsure");
        assert_eq!(fields.len(), 5);
        fs::write(&s.swapper.state_path, state.to_string()).unwrap();
        aged(&s.swapper.state_path, 1);
        assert_eq!(s.has(GLOBAL), "global PATCHED!");
        assert_eq!(s.has(ANNIE), "annie PATCHED!");
        s
    }

    /// Riot's client writes a file anew, or into the one that is there.
    fn riot_writes(path: &Path, what: &str, in_place: bool) {
        if !in_place {
            fs::remove_file(path).unwrap();
        }
        fs::write(path, what).unwrap();
    }

    #[test]
    fn nothing_goes_into_real_games() {
        let s = setup();
        let before = s.files();
        assert!(s.swapper.prepare(&skin()).is_err());
        assert!(s.swapper.swap_in(&[GLOBAL.into()]).is_err());
        assert_eq!(s.files(), before);
        assert!(!s.swapper.state_path.exists());
    }

    #[test]
    fn what_an_earlier_version_left_goes_back() {
        let s = left_in();
        let original = s.swapper.old_original(GLOBAL);
        assert!(s.left().nothing());
        assert_eq!(s.has(GLOBAL), "global original");
        assert_eq!(s.has(ANNIE), "annie original");
        assert_eq!(Stamp::of(&s.at(GLOBAL)).unwrap(), original);
        assert!(s.clean());
        assert!(s.left().nothing(), "and again");
    }

    #[test]
    fn nothing_is_touched_while_a_game_runs() {
        let s = left_in();
        let before = s.files();
        let left = s.swapper.put_back(&|| true).unwrap();
        assert!(left.game_runs && left.ours == 2);
        assert_eq!(s.files(), before);
        // one that begins in between: what was done stays done, and no more is
        let asked = std::cell::Cell::new(0);
        let begins = || asked.replace(asked.get() + 1) > 1;
        assert_eq!(s.swapper.put_back(&begins).unwrap().ours, 1);
        assert_eq!(s.has(ANNIE), "annie original");
        assert_eq!(s.has(GLOBAL), "global PATCHED!");
        assert!(s.left().nothing() && s.clean());
    }

    #[test]
    fn a_file_that_riot_repaired_stays() {
        for in_place in [false, true] {
            let s = left_in();
            riot_writes(&s.at(GLOBAL), "global original", in_place);
            let repaired = Stamp::of(&s.at(GLOBAL)).unwrap();
            assert!(s.left().nothing());
            assert_eq!(Stamp::of(&s.at(GLOBAL)).unwrap(), repaired);
            assert_eq!(s.has(GLOBAL), "global original");
            assert_eq!(s.has(ANNIE), "annie original");
            assert!(s.clean());
        }
    }

    #[test]
    fn a_new_version_of_a_file_stays() {
        for in_place in [false, true] {
            let s = left_in();
            riot_writes(&s.at(GLOBAL), "global of a new version", in_place);
            assert!(s.left().nothing());
            assert_eq!(s.has(GLOBAL), "global of a new version");
            assert!(s.clean());
        }
        // also when it is just as long
        let s = left_in();
        riot_writes(&s.at(GLOBAL), "global newfile!", false);
        assert!(s.left().nothing());
        assert_eq!(s.has(GLOBAL), "global newfile!");
        assert!(s.clean());
    }

    #[test]
    fn a_file_nobody_can_tell_is_left_for_the_repair() {
        // written into the file that is our copy too, and as long as it was
        let s = left_in();
        riot_writes(&s.at(GLOBAL), "global newfile!", true);
        for _ in 0..2 {
            let left = s.left();
            assert_eq!((left.ours, left.why.len()), (1, 1));
            assert_eq!(s.has(GLOBAL), "global newfile!");
            assert_eq!(s.has(ANNIE), "annie original");
        }
        riot_writes(&s.at(GLOBAL), "global original", false);
        assert!(s.left().nothing() && s.clean());
        assert_eq!(s.has(GLOBAL), "global original");
    }

    #[test]
    fn a_damaged_original_is_never_put_back() {
        // another length, the same length at another time, and gone
        for damage in [Some("x"), Some("annie 0riginal"), None] {
            let s = left_in();
            let orig = with_suffix(&s.at(ANNIE), ORIG);
            match damage {
                Some(d) => fs::write(&orig, d).unwrap(),
                None => fs::remove_file(&orig).unwrap(),
            }
            assert_eq!(s.left().ours, 1);
            assert_eq!(s.has(ANNIE), "annie PATCHED!");
            assert_eq!(s.has(GLOBAL), "global original", "the other one is back");
            riot_writes(&s.at(ANNIE), "annie original", false);
            assert!(s.left().nothing() && s.clean());
            assert_eq!(s.has(ANNIE), "annie original");
        }
    }

    #[test]
    fn one_that_is_in_use_does_not_stop_the_others() {
        let mut s = left_in();
        s.swapper.put = |from, to| {
            if to.to_string_lossy().contains("Annie") {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            link_into(from, to)
        };
        for _ in 0..2 {
            assert_eq!(s.left().ours, 1);
            assert_eq!(s.has(ANNIE), "annie PATCHED!");
            assert_eq!(s.has(GLOBAL), "global original");
            assert!(with_suffix(&s.at(ANNIE), ORIG).exists());
        }
        s.swapper.put = link_into;
        assert!(s.left().nothing() && s.clean());
        assert_eq!(s.has(ANNIE), "annie original");
    }

    #[test]
    fn a_crash_in_the_middle_is_undone() {
        // recorded as swapped in, but only one of them was
        let s = left_in();
        let global = s.at(GLOBAL);
        link_into(&with_suffix(&global, ORIG), &global).unwrap();
        fs::write(with_suffix(&global, TMP), "half").unwrap();
        assert!(s.left().nothing() && s.clean());
        assert_eq!(s.has(GLOBAL), "global original");
        assert_eq!(s.has(ANNIE), "annie original");
    }

    #[test]
    fn without_a_state_file_nothing_is_put_back() {
        for broken in [false, true] {
            let s = left_in();
            // (Annie's went back before the state file was lost)
            let annie = s.at(ANNIE);
            link_into(&with_suffix(&annie, ORIG), &annie).unwrap();
            match broken {
                true => fs::write(&s.swapper.state_path, "{ half").unwrap(),
                false => fs::remove_file(&s.swapper.state_path).unwrap(),
            }
            assert_eq!(s.left().ours, 1);
            assert_eq!(s.has(GLOBAL), "global PATCHED!");
            assert_eq!(s.has(ANNIE), "annie original");
            assert!(!with_suffix(&annie, ORIG).exists());
            riot_writes(&s.at(GLOBAL), "global original", false);
            assert!(s.left().nothing() && s.clean());
        }
    }

    #[test]
    fn a_missing_file_comes_back_only_in_its_version() {
        let s = left_in();
        fs::remove_file(s.at(GLOBAL)).unwrap();
        assert!(s.left().nothing() && s.clean());
        assert_eq!(s.has(GLOBAL), "global original");

        let s = left_in();
        fs::remove_file(s.at(GLOBAL)).unwrap();
        aged(&s.final_dir.join("../../content-metadata.json"), 0);
        let left = s.left();
        assert_eq!((left.ours, left.copies), (0, 1));
        assert!(!s.at(GLOBAL).exists(), "Riot's client writes it");
        riot_writes(&s.at(ANNIE), "annie original", false);
        fs::write(s.at(GLOBAL), "global of a new version").unwrap();
        assert!(s.left().nothing() && s.clean());
        assert_eq!(s.has(GLOBAL), "global of a new version");
    }

    #[test]
    fn a_patched_file_with_another_time_is_still_ours() {
        // (League copied to another disk)
        let s = left_in();
        riot_writes(&s.at(GLOBAL), "global PATCHED!", false);
        assert!(s.left().nothing() && s.clean());
        assert_eq!(s.has(GLOBAL), "global original");
    }

    #[test]
    fn copies_beside_files_that_are_not_swapped_go_too() {
        let s = setup();
        s.swapper.prepare_files(&skin()).unwrap();
        let theirs = s.at("Global.wad.client.bak");
        fs::write(&theirs, "not ours").unwrap();
        assert!(with_suffix(&s.at(ANNIE), MODDED).exists());
        assert!(s.left().nothing() && s.clean());
        assert_eq!(read(theirs), "not ours");
        assert_eq!(s.has(ANNIE), "annie original");
    }

    #[test]
    fn a_league_that_is_away_is_waited_for() {
        let s = left_in();
        let elsewhere = s.final_dir.with_file_name("gone");
        fs::rename(&s.final_dir, &elsewhere).unwrap();
        let left = s.left();
        assert!(left.away && !left.nothing());
        fs::rename(&elsewhere, &s.final_dir).unwrap();
        assert!(s.left().nothing() && s.clean());
        assert_eq!(s.has(GLOBAL), "global original");
    }

    #[test]
    fn a_chunk_past_the_end_is_refused() {
        let s = setup();
        let built = vec![(ANNIE.to_string(), vec![(1000u64, b"XY".to_vec())])];
        assert!(s.swapper.prepare_files(&built).is_err());
        assert_eq!(s.has(ANNIE), "annie original");
    }

    impl Swapper {
        fn old_original(&self, rel: &str) -> Stamp {
            self.load().unwrap().unwrap().originals[rel]
        }
    }
}
