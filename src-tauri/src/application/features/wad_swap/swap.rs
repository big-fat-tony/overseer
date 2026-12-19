//! Swapping whole game WADs for patched ones around a game, and back once the match has loaded.
//!
//! Every file this keeps lives next to the game's WAD it stands for, on the same volume, so
//! putting one in place is a hard link and a rename, never a copy:
//!
//! - `<name>.overseer-orig`: the game's own file, copied once (again after a game update);
//! - `<name>.overseer-mod`: the patched file, copied from the patched folder when it changes;
//! - `<name>.overseer-tmp`: a link on its way into the game's path.
//!
//! The game's path is a link to one of the first two. The state file says which WADs hold the
//! patched one: it is written before the first one goes in, so whatever is left swapped in by a
//! crash goes back at the next start. Putting the original back while the game runs works only
//! when the game opened its WADs sharing them for deletion (Windows refuses the rename
//! otherwise); then the original goes back once the game has exited.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

pub const ORIG: &str = ".overseer-orig";
pub const MODDED: &str = ".overseer-mod";
const TMP: &str = ".overseer-tmp";
const WAD_EXT: &str = ".wad.client";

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

#[derive(Serialize, Deserialize, Default, Debug)]
struct State {
    /// The game's DATA/FINAL the paths below are relative to.
    final_dir: String,
    /// The game's own file of each WAD, as it was when `.overseer-orig` was copied from it.
    originals: BTreeMap<String, Stamp>,
    /// The patched folder's file of each WAD, as it was when `.overseer-mod` was copied from it.
    modded: BTreeMap<String, Stamp>,
    /// The WADs whose game path holds the patched file now (or may, after a crash).
    swapped_in: Vec<String>,
}

pub struct Swapper {
    final_dir: PathBuf,
    patched_dir: PathBuf,
    state_path: PathBuf,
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
    copy.sync_all()?;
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
    }
    fs::rename(&tmp, dst).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

impl Swapper {
    pub fn new(final_dir: PathBuf, patched_dir: PathBuf, state_path: PathBuf) -> Self {
        Self {
            final_dir,
            patched_dir,
            state_path,
        }
    }

    fn load(&self) -> Result<State> {
        match fs::read(&self.state_path) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("reading the WAD swap state"),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(State {
                final_dir: self.final_dir.to_string_lossy().into_owned(),
                ..State::default()
            }),
            Err(e) => Err(e).context("reading the WAD swap state"),
        }
    }

    fn save(&self, state: &State) -> Result<()> {
        if let Some(dir) = self.state_path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = with_suffix(&self.state_path, ".tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(state)?)?;
        fs::File::open(&tmp)?.sync_all()?;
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

    /// Whether any WAD may hold the patched file now.
    pub fn is_swapped_in(&self) -> Result<bool> {
        Ok(!self.load()?.swapped_in.is_empty())
    }

    /// The patched folder's WADs (relative paths with `/`) that the game has too.
    pub fn patched_wads(&self) -> Result<Vec<String>> {
        let mut found = Vec::new();
        let mut dirs = vec![self.patched_dir.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
                let entry = entry?;
                let path = entry.path();
                if entry.file_type()?.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let Ok(rel) = path.strip_prefix(&self.patched_dir) else {
                    continue;
                };
                let rel = rel.to_string_lossy().replace('\\', "/");
                if !rel.to_ascii_lowercase().ends_with(WAD_EXT) {
                    continue;
                }
                if Self::game_path(&self.final_dir, &rel).is_file() {
                    found.push(rel);
                } else {
                    log::warn!("[WAD SWAP] {rel}: the game has no such WAD, left out");
                }
            }
        }
        champions_last(&mut found);
        Ok(found)
    }

    /// Get the original and the patched copy of every patched WAD ready next to the game's
    /// file. Copies only what changed since the last time (a game update, a new patched file).
    /// Returns the WADs that are ready.
    pub fn prepare(&self) -> Result<Vec<String>> {
        let mut state = self.load()?;
        if !state.swapped_in.is_empty() {
            bail!("the patched WADs of an earlier game are still in: put the originals back first");
        }
        state.final_dir = self.final_dir.to_string_lossy().into_owned();
        let mut ready = Vec::new();
        for rel in self.patched_wads()? {
            let game = Self::game_path(&self.final_dir, &rel);
            let orig = with_suffix(&game, ORIG);
            let modded = with_suffix(&game, MODDED);
            let source = Self::game_path(&self.patched_dir, &rel);

            let game_now = Stamp::of(&game)?;
            let orig_ok = state.originals.get(&rel) == Some(&game_now)
                && Stamp::of(&orig)
                    .map(|s| s.len == game_now.len)
                    .unwrap_or(false);
            if !orig_ok {
                log::info!("[WAD SWAP] {rel}: keeping a copy of the game's file");
                copy_whole(&game, &orig)?;
                state.originals.insert(rel.clone(), game_now);
                self.save(&state)?;
            }

            let source_now = Stamp::of(&source)?;
            let modded_ok = state.modded.get(&rel) == Some(&source_now)
                && Stamp::of(&modded)
                    .map(|s| s.len == source_now.len)
                    .unwrap_or(false);
            if !modded_ok {
                log::info!("[WAD SWAP] {rel}: copying the patched file next to the game's");
                copy_whole(&source, &modded)?;
                state.modded.insert(rel.clone(), source_now);
                self.save(&state)?;
            }
            ready.push(rel);
        }
        self.save(&state)?;
        Ok(ready)
    }

    /// Put the patched file at the game's path of every WAD in `rels` (hosts first). Recorded
    /// before anything changes; on an error the WADs already swapped in stay recorded, for
    /// `swap_out`.
    pub fn swap_in(&self, rels: &[String]) -> Result<()> {
        let mut state = self.load()?;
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

    /// Put the game's own file back at every swapped-in WAD's path (champions first). Stops at
    /// the first WAD it cannot put back (most often: the game holds it), which stays recorded.
    /// True when no WAD holds a patched file anymore.
    pub fn swap_out(&self) -> Result<bool> {
        let mut state = self.load()?;
        if state.swapped_in.is_empty() {
            return Ok(true);
        }
        let final_dir = self.state_final_dir(&state);
        let mut rels = state.swapped_in.clone();
        champions_last(&mut rels);
        rels.reverse();
        for rel in rels {
            let game = Self::game_path(&final_dir, &rel);
            let orig = with_suffix(&game, ORIG);
            let recorded = state
                .originals
                .get(&rel)
                .ok_or_else(|| anyhow!("{rel}: no original is recorded"))?;
            // Never put back anything but the copy made of the game's file
            if Stamp::of(&orig).map(|s| s.len).ok() != Some(recorded.len) {
                bail!("{rel}: the kept original is missing or damaged (repair the game)");
            }
            if let Err(e) = link_into(&orig, &game) {
                self.save(&state)?;
                return Err(e).with_context(|| format!("putting the original of {rel} back"));
            }
            state.swapped_in.retain(|r| r != &rel);
            self.save(&state)?;
            log::info!("[WAD SWAP] {rel}: the game's own file is back");
        }
        Ok(true)
    }

    /// Delete everything this keeps next to the game's files (the feature was turned off).
    /// Refused while a WAD still holds a patched file.
    pub fn forget(&self) -> Result<()> {
        let state = self.load()?;
        if !state.swapped_in.is_empty() {
            bail!("a patched WAD is still in");
        }
        let final_dir = self.state_final_dir(&state);
        for rel in state.originals.keys().chain(state.modded.keys()) {
            let game = Self::game_path(&final_dir, rel);
            for suffix in [ORIG, MODDED, TMP] {
                let _ = fs::remove_file(with_suffix(&game, suffix));
            }
        }
        let _ = fs::remove_file(&self.state_path);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Setup {
        _tmp: tempdir::Dir,
        final_dir: PathBuf,
        patched: PathBuf,
        swapper: Swapper,
    }

    // A temporary folder without a dev-dependency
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

    fn setup() -> Setup {
        let tmp = tempdir::Dir::new();
        let final_dir = tmp.0.join("Game/DATA/FINAL");
        let patched = tmp.0.join("patched");
        fs::create_dir_all(final_dir.join("Champions")).unwrap();
        fs::create_dir_all(patched.join("Champions")).unwrap();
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
        fs::write(patched.join("Global.wad.client"), b"global PATCHED").unwrap();
        fs::write(patched.join("Champions/Annie.wad.client"), b"annie PATCHED").unwrap();
        let swapper = Swapper::new(
            final_dir.clone(),
            patched.clone(),
            tmp.0.join("state/wad-swap.json"),
        );
        Setup {
            _tmp: tmp,
            final_dir,
            patched,
            swapper,
        }
    }

    fn read(p: PathBuf) -> String {
        String::from_utf8(fs::read(p).unwrap()).unwrap()
    }

    #[test]
    fn swaps_in_and_back_out() {
        let s = setup();
        let ready = s.swapper.prepare().unwrap();
        assert_eq!(
            ready,
            vec!["Global.wad.client", "Champions/Annie.wad.client"]
        );

        s.swapper.swap_in(&ready).unwrap();
        assert!(s.swapper.is_swapped_in().unwrap());
        assert_eq!(
            read(s.final_dir.join("Global.wad.client")),
            "global PATCHED"
        );
        assert_eq!(
            read(s.final_dir.join("Champions/Annie.wad.client")),
            "annie PATCHED"
        );
        assert_eq!(
            read(s.final_dir.join("Champions/Ahri.wad.client")),
            "ahri original"
        );

        assert!(s.swapper.swap_out().unwrap());
        assert!(!s.swapper.is_swapped_in().unwrap());
        assert_eq!(
            read(s.final_dir.join("Global.wad.client")),
            "global original"
        );
        assert_eq!(
            read(s.final_dir.join("Champions/Annie.wad.client")),
            "annie original"
        );
    }

    #[test]
    fn the_game_keeps_reading_the_patched_file_it_opened() {
        use std::io::Read;
        let s = setup();
        let ready = s.swapper.prepare().unwrap();
        s.swapper.swap_in(&ready).unwrap();
        let mut held = fs::File::open(s.final_dir.join("Global.wad.client")).unwrap();

        s.swapper.swap_out().unwrap();

        let mut seen = String::new();
        held.read_to_string(&mut seen).unwrap();
        assert_eq!(seen, "global PATCHED");
        assert_eq!(
            read(s.final_dir.join("Global.wad.client")),
            "global original"
        );
    }

    #[test]
    fn a_second_game_copies_nothing() {
        let s = setup();
        let ready = s.swapper.prepare().unwrap();
        s.swapper.swap_in(&ready).unwrap();
        s.swapper.swap_out().unwrap();
        let orig = with_suffix(&s.final_dir.join("Global.wad.client"), ORIG);
        let before = Stamp::of(&orig).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));

        s.swapper.prepare().unwrap();
        assert_eq!(Stamp::of(&orig).unwrap(), before);
    }

    #[test]
    fn a_game_update_is_copied_again() {
        let s = setup();
        s.swapper.prepare().unwrap();
        let global = s.final_dir.join("Global.wad.client");
        fs::remove_file(&global).unwrap(); // the patcher writes a new file
        fs::write(&global, b"global updated, longer").unwrap();

        let ready = s.swapper.prepare().unwrap();
        s.swapper.swap_in(&ready).unwrap();
        s.swapper.swap_out().unwrap();
        assert_eq!(read(global), "global updated, longer");
    }

    #[test]
    fn a_new_patched_file_is_copied_again() {
        let s = setup();
        s.swapper.prepare().unwrap();
        fs::write(s.patched.join("Global.wad.client"), b"global PATCHED v2!").unwrap();
        let ready = s.swapper.prepare().unwrap();
        s.swapper.swap_in(&ready).unwrap();
        assert_eq!(
            read(s.final_dir.join("Global.wad.client")),
            "global PATCHED v2!"
        );
    }

    #[test]
    fn a_crash_while_swapped_in_is_undone_by_a_new_swapper() {
        let s = setup();
        let ready = s.swapper.prepare().unwrap();
        s.swapper.swap_in(&ready).unwrap();
        let again = Swapper::new(
            s.final_dir.clone(),
            s.patched.clone(),
            s.swapper.state_path.clone(),
        );
        assert!(again.swap_out().unwrap());
        assert_eq!(
            read(s.final_dir.join("Global.wad.client")),
            "global original"
        );
    }

    #[test]
    fn nothing_is_swapped_in_over_an_earlier_game() {
        let s = setup();
        let ready = s.swapper.prepare().unwrap();
        s.swapper.swap_in(&ready).unwrap();
        assert!(s.swapper.prepare().is_err());
    }

    #[test]
    fn a_damaged_original_is_never_put_back() {
        let s = setup();
        let ready = s.swapper.prepare().unwrap();
        s.swapper.swap_in(&ready).unwrap();
        let orig = with_suffix(&s.final_dir.join("Champions/Annie.wad.client"), ORIG);
        fs::write(&orig, b"x").unwrap();
        assert!(s.swapper.swap_out().is_err());
        assert_eq!(
            read(s.final_dir.join("Champions/Annie.wad.client")),
            "annie PATCHED"
        );
        assert!(s.swapper.is_swapped_in().unwrap());
    }

    #[test]
    fn a_wad_the_game_lacks_is_left_out() {
        let s = setup();
        fs::write(s.patched.join("Champions/NotAChamp.wad.client"), b"?").unwrap();
        fs::write(s.patched.join("readme.txt"), b"?").unwrap();
        assert_eq!(s.swapper.patched_wads().unwrap().len(), 2);
    }

    #[test]
    fn forget_removes_the_kept_copies() {
        let s = setup();
        let ready = s.swapper.prepare().unwrap();
        s.swapper.swap_in(&ready).unwrap();
        assert!(s.swapper.forget().is_err());
        s.swapper.swap_out().unwrap();
        s.swapper.forget().unwrap();
        assert!(!with_suffix(&s.final_dir.join("Global.wad.client"), ORIG).exists());
        assert!(!with_suffix(&s.final_dir.join("Global.wad.client"), MODDED).exists());
        assert_eq!(
            read(s.final_dir.join("Global.wad.client")),
            "global original"
        );
    }
}
