//! Finished skin builds kept on disk, one file per champion, skin and map, so a skin is built
//! once per patch rather than in every champion select. Each file also holds the size and time
//! of every game file the build read: when a patch changes one of them, the file no longer
//! matches and the skin is built anew.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use super::super::swap::{BuiltWad, Stamp};

/// Bumped when builds change (2: gear shown, defaults padded; 3-5: animations, gear data; 6: whole gears; 7: gears hide by name;
/// 8: effects kept in a shared BIN):
/// older files are built anew.
const MAGIC: &[u8; 8] = b"OVSKIN8\n";

/// The file of one build: `<champion>-<skin>-<map>.bin` (map 0: none known), and for a gear
/// other than the first `<champion>-<skin>g<gear>-<map>.bin`.
pub fn path_of(dir: &Path, champion: &str, skin: u32, gear: u32, map: Option<u32>) -> PathBuf {
    let gear = if gear > 0 {
        format!("g{gear}")
    } else {
        String::new()
    };
    dir.join(format!(
        "{}-{skin}{gear}-{}.bin",
        champion.to_ascii_lowercase(),
        map.unwrap_or(0)
    ))
}

/// The champion, skin and gear a build file is for, from its name.
pub fn parse_name(file: &str) -> Option<(String, u32, u32)> {
    let stem = file.strip_suffix(".bin")?;
    let mut parts = stem.rsplitn(3, '-');
    let _map: u32 = parts.next()?.parse().ok()?;
    let skin_gear = parts.next()?;
    let (skin, gear) = match skin_gear.split_once('g') {
        Some((skin, gear)) => (skin.parse().ok()?, gear.parse().ok()?),
        None => (skin_gear.parse().ok()?, 0),
    };
    Some((parts.next()?.to_string(), skin, gear))
}

/// Size and time of each game file a build read, by its path under DATA/FINAL.
pub type ReadSet = Vec<(String, Stamp)>;

/// The stamps of `rels` under `final_dir` now; None when one is missing.
pub fn read_set(final_dir: &Path, rels: &[String]) -> Option<ReadSet> {
    rels.iter()
        .map(|rel| Some((rel.clone(), Stamp::of(&final_dir.join(rel)).ok()?)))
        .collect()
}

/// The build kept at `path`, if the game files it read are unchanged.
pub fn load(path: &Path, final_dir: &Path) -> Option<Vec<BuiltWad>> {
    let bytes = fs::read(path).ok()?;
    let (read, wads) = decode(&bytes).ok()?;
    let rels: Vec<String> = read.iter().map(|(r, _)| r.clone()).collect();
    (read_set(final_dir, &rels)? == read).then_some(wads)
}

/// Keep a build, with the game files it read.
pub fn save(path: &Path, read: &ReadSet, wads: &[BuiltWad]) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::File::create(&tmp)?.write_all(&encode(read, wads))?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    out.extend((s.len() as u32).to_le_bytes());
    out.extend(s.as_bytes());
}

fn encode(read: &ReadSet, wads: &[BuiltWad]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend((read.len() as u32).to_le_bytes());
    for (rel, s) in read {
        put_str(&mut out, rel);
        out.extend(s.len.to_le_bytes());
        out.extend(s.mtime_ns.to_le_bytes());
    }
    out.extend((wads.len() as u32).to_le_bytes());
    for (rel, chunks) in wads {
        put_str(&mut out, rel);
        out.extend((chunks.len() as u32).to_le_bytes());
        for (off, data) in chunks {
            out.extend(off.to_le_bytes());
            out.extend((data.len() as u64).to_le_bytes());
            out.extend(data);
        }
    }
    out
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        if self.0.len() < n {
            bail!("the build file is cut short");
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into()?))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into()?))
    }
    fn string(&mut self) -> Result<String> {
        let n = self.u32()? as usize;
        let mut s = String::new();
        self.take(n)?.read_to_string(&mut s)?;
        Ok(s)
    }
}

fn decode(bytes: &[u8]) -> Result<(ReadSet, Vec<BuiltWad>)> {
    let mut r = Reader(bytes);
    if r.take(MAGIC.len())? != MAGIC {
        bail!("not a skin build file");
    }
    let mut read = Vec::new();
    for _ in 0..r.u32()? {
        let rel = r.string()?;
        let len = r.u64()?;
        let mtime_ns = r.u64()?;
        read.push((rel, Stamp { len, mtime_ns }));
    }
    let mut wads = Vec::new();
    for _ in 0..r.u32()? {
        let rel = r.string()?;
        let mut chunks = Vec::new();
        for _ in 0..r.u32()? {
            let off = r.u64()?;
            let n = r.u64()? as usize;
            chunks.push((off, r.take(n)?.to_vec()));
        }
        wads.push((rel, chunks));
    }
    Ok((read, wads))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_build_comes_back_until_a_game_file_changes() {
        let dir = std::env::temp_dir().join(format!("skin-store-{}", std::process::id()));
        let final_dir = dir.join("FINAL");
        fs::create_dir_all(final_dir.join("Champions")).unwrap();
        fs::write(final_dir.join("Global.wad.client"), b"global").unwrap();
        fs::write(final_dir.join("Champions/Annie.wad.client"), b"annie").unwrap();

        let rels = vec![
            "Global.wad.client".to_string(),
            "Champions/Annie.wad.client".to_string(),
        ];
        let read = read_set(&final_dir, &rels).unwrap();
        let wads: Vec<BuiltWad> = vec![(
            "Champions/Annie.wad.client".into(),
            vec![(16, vec![1, 2, 3]), (64, vec![])],
        )];
        let path = path_of(&dir.join("built"), "Annie", 3, 0, Some(11));
        save(&path, &read, &wads).unwrap();
        assert_eq!(load(&path, &final_dir), Some(wads));

        // a patch: the champion's WAD changes
        fs::write(
            final_dir.join("Champions/Annie.wad.client"),
            b"annie, patched",
        )
        .unwrap();
        assert_eq!(load(&path, &final_dir), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn build_file_names_give_champion_and_skin() {
        let g = path_of(Path::new("/x"), "MissFortune", 69, 2, Some(11));
        let name = g.file_name().unwrap().to_str().unwrap();
        assert_eq!(parse_name(name), Some(("missfortune".into(), 69, 2)));
        let p = path_of(Path::new("/x"), "MonkeyKing", 12, 0, Some(11));
        let name = p.file_name().unwrap().to_str().unwrap();
        assert_eq!(name, "monkeyking-12-11.bin");
        assert_eq!(parse_name(name), Some(("monkeyking".into(), 12, 0)));
        assert_eq!(parse_name("notes.txt"), None);
    }
}
