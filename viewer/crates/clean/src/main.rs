//! `ovr-clean repo [BASE]`: every file in every commit after BASE (all commits without one), and what git has staged.
//! `ovr-clean release FOLDER...`: every file that is about to be packed; and that the viewer in it is ours and whole.
//!
//! Fails if one of them is a file of the game, was made from one, or is a replay or a decoded one: by its ending, by how it begins, and for
//! programs and archives without compression by what lies inside.
use anyhow::{bail, ensure, Context, Result};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Endings of the game's files, of replays, of what the decoder writes and of what is made from them.
const ENDINGS: [&str; 19] =
    ["ova", "ovr", "ovmap", "rofl", "wad", "client", "skn", "skl", "anm", "scb", "sco", "mapgeo", "materials", "aimesh_ngrid", "bnk", "wpk", "dds", "tex", "npz"];
/// Folders of the viewer that live in the private repository (README, "Private files").
const PRIVATE: [&str; 4] = ["viewer/crates/cook/", "viewer/crates/export/", "viewer/crates/bring/", "viewer/DESIGN.md"];
/// How such files begin, whatever they are called.
const BEGINS: [(&[u8], &str); 13] = [
    (b"OVA1", "a model made from the game"),
    (b"OVRP", "a decoded replay"),
    (b"OVMP", "a map made from the game"),
    (b"RIOT", "a replay"),
    (b"RIOFL", "a replay"),
    (b"RW\x03", "an archive of the game"),
    (b"r3d2", "an animation or sound of the game"),
    (b"\x33\x22\x11\x00", "a mesh of the game"),
    (b"OEGM", "the game's map"),
    (b"TEX\0", "a picture of the game"),
    (b"DDS ", "a picture of the game"),
    (b"PROP", "a property file of the game"),
    (b"PTCH", "a property file of the game"),
];
/// The formats of the viewer with their version number behind them, as only a real file has them: looked for inside larger files.
fn inside(b: &[u8]) -> Option<&'static str> {
    let version = |n: usize, w: &[u8]| (w[n] < 64 && w[n + 1..].iter().all(|x| *x == 0)).then_some(());
    b.windows(8).find_map(|w| match &w[..4] {
        b"OVA1" => version(4, w).map(|_| "a model made from the game"),
        b"OVRP" => version(4, &w[..6]).map(|_| "a decoded replay"),
        b"OVMP" => version(4, &w[..6]).map(|_| "a map made from the game"),
        _ => None,
    })
}
/// The parts of the viewer in a release, and how large the largest may be: more would mean that something was packed into it.
const VIEWER: [&str; 4] = ["ovr_web.js", "ovr_web_bg.wasm", "ovr_web.d.ts", "ovr_web_bg.wasm.d.ts"];
const LARGEST: u64 = 8 << 20;

/// What is wrong with a file; None: nothing.
fn wrong(name: &str, b: &[u8]) -> Option<String> {
    let end = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ENDINGS.contains(&end.as_str()) {
        return Some(format!("ends in .{end}"));
    }
    if PRIVATE.iter().any(|p| name.starts_with(p)) {
        return Some("belongs in the private repository".into());
    }
    if let Some((_, what)) = BEGINS.iter().find(|(m, _)| b.starts_with(m)) {
        return Some(format!("begins like {what}"));
    }
    inside(b).map(|w| format!("has {w} inside"))
}

fn git(args: &[&str]) -> Result<Vec<u8>> {
    let o = Command::new("git").args(args).stderr(Stdio::inherit()).output().context("git")?;
    ensure!(o.status.success(), "git {} failed", args.join(" "));
    Ok(o.stdout)
}
fn repo(base: Option<&str>) -> Result<(usize, Vec<String>)> {
    ensure!(String::from_utf8(git(&["rev-parse", "--is-shallow-repository"])?)?.trim() == "false", "only a part of the history is here: fetch all of it first");
    let range = base.map_or("HEAD".to_string(), |b| format!("{b}..HEAD"));
    // (the tree of what is staged stands in for the commit to come)
    let staged = String::from_utf8(git(&["write-tree"])?)?;
    let mut list = String::from_utf8_lossy(&git(&["rev-list", "--objects", &range])?).into_owned();
    if base.is_none() {
        list += &String::from_utf8_lossy(&git(&["rev-list", "--objects", staged.trim()])?);
    } else {
        for line in String::from_utf8_lossy(&git(&["diff", "--cached", "--raw", "--no-abbrev", "--no-renames", "HEAD"])?).lines() {
            let mut p = line.split_whitespace();
            if let (Some(id), Some(name)) = (p.nth(3), line.split('\t').nth(1)) {
                list += &format!("{id} {name}\n");
            }
        }
    }
    let mut files: Vec<(&str, &str)> = list.lines().filter_map(|l| l.split_once(' ')).filter(|f| !f.1.is_empty() && f.0.bytes().any(|b| b != b'0')).collect();
    files.sort();
    files.dedup();
    let mut cat = Command::new("git").args(["cat-file", "--batch"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut ask = cat.stdin.take().context("no pipe")?;
    let ids: Vec<String> = files.iter().map(|f| f.0.to_string()).collect();
    let writer = std::thread::spawn(move || ids.iter().try_for_each(|i| writeln!(ask, "{i}")));
    let mut out = std::io::BufReader::new(cat.stdout.take().context("no pipe")?);
    let (mut n, mut bad) = (0, vec![]);
    for (id, name) in &files {
        let mut head = vec![];
        let mut one = [0];
        while out.read(&mut one)? == 1 && one[0] != b'\n' {
            head.push(one[0]);
        }
        let head = String::from_utf8(head)?;
        let [_, kind, size] = head.split(' ').collect::<Vec<_>>()[..] else { bail!("git cat-file: {head}") };
        let mut b = vec![0; size.parse::<usize>()? + 1];
        out.read_exact(&mut b)?;
        if kind == "blob" {
            n += 1;
            b.pop();
            bad.extend(wrong(name, &b).map(|w| format!("{name} ({}): {w}", &id[..10])));
        }
    }
    writer.join().expect("the pipe")?;
    ensure!(cat.wait()?.success(), "git cat-file failed");
    Ok((n, bad))
}

fn walk(p: &Path, all: &mut Vec<PathBuf>) -> Result<()> {
    if p.is_dir() {
        for e in std::fs::read_dir(p)? {
            walk(&e?.path(), all)?;
        }
    } else {
        ensure!(p.is_file(), "{} is not there", p.display());
        all.push(p.into());
    }
    Ok(())
}
fn release(what: &[String]) -> Result<(usize, Vec<String>)> {
    ensure!(!what.is_empty(), "release FOLDER...");
    let (mut files, mut bad, mut viewer) = (vec![], vec![], vec![]);
    for w in what {
        walk(Path::new(w), &mut files)?;
    }
    for f in &files {
        let name = f.to_string_lossy().replace('\\', "/");
        let b = std::fs::read(f).with_context(|| name.clone())?;
        bad.extend(wrong(&name, &b).map(|w| format!("{name}: {w}")));
        if let Some((_, part)) = name.rsplit_once("/viewer/") {
            viewer.push(part.to_string());
            if !VIEWER.contains(&part) {
                bad.push(format!("{name}: not a part of the viewer"));
            }
            if b.len() as u64 > LARGEST {
                bad.push(format!("{name}: {} MB, too large for a viewer without models in it", b.len() >> 20));
            }
        }
    }
    for part in &VIEWER[..2] {
        if !viewer.iter().any(|v| v == part) {
            bad.push(format!("viewer/{part} is missing: run `pnpm viewer` before the build"));
        }
    }
    Ok((files.len(), bad))
}

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (n, bad) = match a.first().map(String::as_str) {
        Some("repo") => repo(a.get(1).map(String::as_str))?,
        Some("release") => release(&a[1..])?,
        _ => bail!("ovr-clean repo [BASE] | release FOLDER..."),
    };
    bad.iter().for_each(|b| eprintln!("{b}"));
    ensure!(bad.is_empty(), "{} of {n} files must not be published", bad.len());
    println!("{n} files, none from the game and no replay");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_must_not_get_out() {
        for name in ["a/x.ova", "8.OVR", "g.rofl", "Ashe.wad.client", "ashe.skn", "labels.npz"] {
            assert!(wrong(name, b"").is_some(), "{name}");
        }
        for name in ["viewer/crates/cook/src/main.rs", "viewer/crates/export/Cargo.toml", "viewer/crates/bring/src/main.rs", "viewer/DESIGN.md"] {
            assert!(wrong(name, b"").is_some(), "{name}");
        }
        assert_eq!(wrong("docs/DESIGN.md", b""), None);
        for b in [&b"OVA1\x05\0\0\0..."[..], b"RIOT\0\0...", b"RW\x03\x04", b"OVRP\x04\0", b"DDS |", b"PROP\x03"] {
            assert!(wrong("harmless.txt", b).is_some(), "{b:?}");
        }
        let hidden = [&[7; 5000][..], b"OVA1\x05\0\0\0", &[1; 50]].concat();
        assert!(wrong("overseer.exe", &hidden).unwrap().contains("inside"));
    }
    #[test]
    fn lets_the_viewer_itself_through() {
        for b in [&b"let MAGIC = *b\"OVA1\"; let other = b\"OVRP\";"[..], b"\0asm\x01\0\0\0 OVA1OVRPOVMPnot a file", b"\x89PNG\r\n", b""] {
            assert_eq!(wrong("ovr_web_bg.wasm", b), None);
        }
        assert_eq!(wrong("src/lib.rs", b"fn main() {}"), None);
    }
    #[test]
    fn a_release_needs_the_viewer_and_nothing_more_in_its_folder() {
        let dir = std::env::temp_dir().join(format!("ovr-clean-{}", std::process::id()));
        let viewer = dir.join("viewer");
        std::fs::create_dir_all(&viewer).unwrap();
        let of = || release(&[dir.to_string_lossy().into_owned()]).unwrap().1;
        assert_eq!(of().len(), 2, "both parts are missing");
        std::fs::write(viewer.join("ovr_web.js"), "x").unwrap();
        std::fs::write(viewer.join("ovr_web_bg.wasm"), "\0asm").unwrap();
        assert!(of().is_empty());
        std::fs::write(viewer.join("extra.bin"), "x").unwrap();
        assert_eq!(of().len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
