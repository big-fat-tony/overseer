//! Swapping whole game WADs for patched ones around a game, and back once the match has loaded.
//!
//! Every file this keeps lives next to the game's WAD it stands for, on the same volume, so
//! putting one in place is a hard link and a rename, never a copy:
//!
//! - `<name>.overseer-orig`: the game's own file, copied once (again after a game update);
//! - `<name>.overseer-mod`: the patched file, the original with a skin's chunks written in;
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
    /// Kept so state files from versions that copied WADs from a patched folder still load.
    #[serde(default)]
    modded: BTreeMap<String, Stamp>,
    /// Of each WAD whose `.overseer-mod` was built from skins: the digest of the chunks written.
    #[serde(default)]
    built: BTreeMap<String, String>,
    /// The WADs whose game path holds the patched file now (or may, after a crash).
    swapped_in: Vec<String>,
}

pub struct Swapper {
    final_dir: PathBuf,
    state_path: PathBuf,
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
    }
    fs::rename(&tmp, dst).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

impl Swapper {
    pub fn new(final_dir: PathBuf, state_path: PathBuf) -> Self {
        Self {
            final_dir,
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

    /// Whether any WAD may hold the patched file now.
    pub fn is_swapped_in(&self) -> Result<bool> {
        Ok(!self.load()?.swapped_in.is_empty())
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
    pub fn prepare(&self, built: &[BuiltWad]) -> Result<Vec<String>> {
        let mut state = self.load()?;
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

    pub fn swap_out_and_report(&self) -> std::result::Result<String, String> {
        let mut order = self.load().map_err(|e| format!("{e:#}"))?.swapped_in;
        champions_last(&mut order);
        order.reverse();
        let result = self.swap_out();
        let Err(error) = result else {
            return Ok(format!(
                "{} files are back: {}",
                order.len(),
                order.join(", ")
            ));
        };
        let still_patched = self.load().map(|s| s.swapped_in).unwrap_or_default();
        let (not_back, back): (Vec<String>, Vec<String>) = order
            .into_iter()
            .partition(|rel| still_patched.contains(rel));
        let system_error = error.chain().find_map(|e| e.downcast_ref::<io::Error>());
        let code = system_error.and_then(io::Error::raw_os_error);
        let (failed, not_tried) = match not_back.split_first() {
            Some((failed, not_tried)) => (failed.as_str(), not_tried),
            None => ("unknown file", &[][..]),
        };
        Err(format!(
            "failed at {failed}, error code {}: {error:#}. Already back ({}): {}. Not tried ({}): {}",
            code.map_or("none".into(), |c| c.to_string()),
            back.len(),
            back.join(", "),
            not_tried.len(),
            not_tried.join(", "),
        ))
    }

    /// Delete everything this keeps next to the game's files (the feature was turned off).
    /// Refused while a WAD still holds a patched file.
    /// Delete the copies kept of the WADs in `rels` (other champions', after a game); refused
    /// while any WAD is swapped in.
    pub fn forget_wads(&self, rels: &[String]) -> Result<()> {
        let mut state = self.load()?;
        if !state.swapped_in.is_empty() {
            bail!("a patched WAD is still in");
        }
        let final_dir = self.state_final_dir(&state);
        for rel in rels {
            let game = Self::game_path(&final_dir, rel);
            for suffix in [ORIG, MODDED, TMP] {
                let _ = fs::remove_file(with_suffix(&game, suffix));
            }
            state.originals.remove(rel);
            state.modded.remove(rel);
            state.built.remove(rel);
        }
        self.save(&state)
    }

    pub fn forget(&self) -> Result<()> {
        let state = self.load()?;
        if !state.swapped_in.is_empty() {
            bail!("a patched WAD is still in");
        }
        let final_dir = self.state_final_dir(&state);
        for rel in state
            .originals
            .keys()
            .chain(state.modded.keys())
            .chain(state.built.keys())
        {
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

    #[test]
    fn swaps_in_and_back_out() {
        let s = setup();
        let ready = s.swapper.prepare(&skin()).unwrap();
        assert_eq!(
            ready,
            vec!["Global.wad.client", "Champions/Annie.wad.client"]
        );

        s.swapper.swap_in(&ready).unwrap();
        assert!(s.swapper.is_swapped_in().unwrap());
        assert_eq!(
            read(s.final_dir.join("Global.wad.client")),
            "global PATCHED!"
        );
        assert_eq!(
            read(s.final_dir.join("Champions/Annie.wad.client")),
            "annie PATCHED!"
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
        let ready = s.swapper.prepare(&skin()).unwrap();
        s.swapper.swap_in(&ready).unwrap();
        let mut held = fs::File::open(s.final_dir.join("Global.wad.client")).unwrap();

        s.swapper.swap_out().unwrap();

        let mut seen = String::new();
        held.read_to_string(&mut seen).unwrap();
        assert_eq!(seen, "global PATCHED!");
        assert_eq!(
            read(s.final_dir.join("Global.wad.client")),
            "global original"
        );
    }

    #[test]
    fn a_second_game_copies_nothing() {
        let s = setup();
        let ready = s.swapper.prepare(&skin()).unwrap();
        s.swapper.swap_in(&ready).unwrap();
        s.swapper.swap_out().unwrap();
        let orig = with_suffix(&s.final_dir.join("Global.wad.client"), ORIG);
        let before = Stamp::of(&orig).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));

        s.swapper.prepare(&skin()).unwrap();
        assert_eq!(Stamp::of(&orig).unwrap(), before);
    }

    #[test]
    fn a_game_update_is_copied_again() {
        let s = setup();
        s.swapper.prepare(&skin()).unwrap();
        let global = s.final_dir.join("Global.wad.client");
        fs::remove_file(&global).unwrap(); // the patcher writes a new file
        fs::write(&global, b"global updated, longer").unwrap();

        let ready = s.swapper.prepare(&skin()).unwrap();
        s.swapper.swap_in(&ready).unwrap();
        assert_eq!(read(global.clone()), "global PATCHED! longer");
        s.swapper.swap_out().unwrap();
        assert_eq!(read(global), "global updated, longer");
    }

    #[test]
    fn a_crash_while_swapped_in_is_undone_by_a_new_swapper() {
        let s = setup();
        let ready = s.swapper.prepare(&skin()).unwrap();
        s.swapper.swap_in(&ready).unwrap();
        let again = Swapper::new(s.final_dir.clone(), s.swapper.state_path.clone());
        assert!(again.swap_out().unwrap());
        assert_eq!(
            read(s.final_dir.join("Global.wad.client")),
            "global original"
        );
    }

    #[test]
    fn nothing_is_swapped_in_over_an_earlier_game() {
        let s = setup();
        let ready = s.swapper.prepare(&skin()).unwrap();
        s.swapper.swap_in(&ready).unwrap();
        assert!(s.swapper.prepare(&skin()).is_err());
    }

    #[test]
    fn a_damaged_original_is_never_put_back() {
        let s = setup();
        let ready = s.swapper.prepare(&skin()).unwrap();
        s.swapper.swap_in(&ready).unwrap();
        let orig = with_suffix(&s.final_dir.join("Champions/Annie.wad.client"), ORIG);
        fs::write(&orig, b"x").unwrap();
        assert!(s.swapper.swap_out().is_err());
        assert_eq!(
            read(s.final_dir.join("Champions/Annie.wad.client")),
            "annie PATCHED!"
        );
        assert!(s.swapper.is_swapped_in().unwrap());
    }

    #[test]
    fn a_refused_file_is_reported_with_its_error_code() {
        let s = setup();
        let mut built = skin();
        built.push((
            "Champions/Ahri.wad.client".to_string(),
            vec![(5u64, b"XY".to_vec())],
        ));
        let ready = s.swapper.prepare(&built).unwrap();
        s.swapper.swap_in(&ready).unwrap();
        let refused = s.final_dir.join("Champions/Ahri.wad.client");
        fs::remove_file(&refused).unwrap();
        fs::create_dir_all(refused.join("in the way")).unwrap();
        let code = fs::rename(s.final_dir.join("Global.wad.client"), &refused)
            .unwrap_err()
            .raw_os_error()
            .unwrap();

        let report = s.swapper.swap_out_and_report().unwrap_err();

        assert!(
            report.starts_with(&format!(
                "failed at Champions/Ahri.wad.client, error code {code}: "
            )),
            "{report}"
        );
        assert!(
            report.ends_with(
                "Already back (1): Champions/Annie.wad.client. Not tried (1): Global.wad.client"
            ),
            "{report}"
        );
        let mut still_patched = s.swapper.load().unwrap().swapped_in;
        still_patched.sort();
        assert_eq!(
            still_patched,
            ["Champions/Ahri.wad.client", "Global.wad.client"]
        );
    }

    #[test]
    fn a_full_restore_is_reported_with_its_number_of_files() {
        let s = setup();
        let ready = s.swapper.prepare(&skin()).unwrap();
        s.swapper.swap_in(&ready).unwrap();
        assert_eq!(
            s.swapper.swap_out_and_report().unwrap(),
            "2 files are back: Champions/Annie.wad.client, Global.wad.client"
        );
    }

    #[test]
    fn a_wad_the_game_lacks_is_left_out() {
        let s = setup();
        let mut built = skin();
        built.push((
            "Champions/NotAChamp.wad.client".to_string(),
            vec![(0u64, b"?".to_vec())],
        ));
        assert_eq!(s.swapper.prepare(&built).unwrap().len(), 2);
    }

    #[test]
    fn built_skins_are_written_into_a_copy_of_the_original() {
        let s = setup();
        let built = vec![(
            "Champions/Ahri.wad.client".to_string(),
            vec![(5u64, b"XY".to_vec())],
        )];
        let ready = s.swapper.prepare(&built).unwrap();
        assert!(ready.contains(&"Champions/Ahri.wad.client".to_string()));
        s.swapper.swap_in(&ready).unwrap();
        assert_eq!(
            read(s.final_dir.join("Champions/Ahri.wad.client")),
            "ahri XYiginal"
        );
        s.swapper.swap_out().unwrap();
        assert_eq!(
            read(s.final_dir.join("Champions/Ahri.wad.client")),
            "ahri original"
        );

        // The same chunks again: nothing is written; other chunks: written anew
        let modded = with_suffix(&s.final_dir.join("Champions/Ahri.wad.client"), MODDED);
        let before = Stamp::of(&modded).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        s.swapper.prepare(&built).unwrap();
        assert_eq!(Stamp::of(&modded).unwrap(), before);
        s.swapper
            .prepare(&[(
                "Champions/Ahri.wad.client".to_string(),
                vec![(0u64, b"Q".to_vec())],
            )])
            .unwrap();
        assert_eq!(read(modded), "Qhri original");
    }

    #[test]
    fn a_chunk_past_the_end_is_refused() {
        let s = setup();
        let built = vec![(
            "Champions/Ahri.wad.client".to_string(),
            vec![(1000u64, b"XY".to_vec())],
        )];
        assert!(s.swapper.prepare(&built).is_err());
        assert_eq!(
            read(s.final_dir.join("Champions/Ahri.wad.client")),
            "ahri original"
        );
    }

    #[test]
    fn forget_wads_removes_only_their_copies() {
        let s = setup();
        let ready = s.swapper.prepare(&skin()).unwrap();
        s.swapper.swap_in(&ready).unwrap();
        let annie = vec!["Champions/Annie.wad.client".to_string()];
        assert!(s.swapper.forget_wads(&annie).is_err());
        s.swapper.swap_out().unwrap();
        s.swapper.forget_wads(&annie).unwrap();
        let annie_game = s.final_dir.join("Champions/Annie.wad.client");
        assert!(!with_suffix(&annie_game, ORIG).exists());
        assert!(!with_suffix(&annie_game, MODDED).exists());
        assert_eq!(read(annie_game), "annie original");
        assert!(with_suffix(&s.final_dir.join("Global.wad.client"), ORIG).exists());
        // and it is made again next time
        let ready = s.swapper.prepare(&skin()).unwrap();
        s.swapper.swap_in(&ready).unwrap();
        assert_eq!(
            read(s.final_dir.join("Champions/Annie.wad.client")),
            "annie PATCHED!"
        );
    }

    #[test]
    fn forget_removes_the_kept_copies() {
        let s = setup();
        let ready = s.swapper.prepare(&skin()).unwrap();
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
