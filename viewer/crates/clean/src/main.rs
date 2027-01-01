//! `ovr-clean repo [BASE]`: every file in every commit after BASE (all commits without one), and what git has staged.
//! `ovr-clean release FOLDER...`: every file that is about to be packed; and that the viewer in it is ours and whole.
//!
//! Fails if one of them is a file of the game, was made from one, or is a replay or a decoded one: by its ending, by how it begins, and for
//! programs and archives without compression by what lies inside.
//!
//! `repo` also refuses numbers of real matches, in the current files only (what is staged on top of the last commit): see `matches`;
//! and numbers of units out of decoded games in code outside of tests: see `units`. With BASE it names those in tests that BASE lacks.
use anyhow::{bail, ensure, Context, Result};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Endings of the game's files, of replays, of what the decoder writes and of what is made from them.
const ENDINGS: [&str; 19] =
    ["ova", "ovr", "ovmap", "rofl", "wad", "client", "skn", "skl", "anm", "scb", "sco", "mapgeo", "materials", "aimesh_ngrid", "bnk", "wpk", "dds", "tex", "npz"];
/// What lives in the private repository, from the top of this one (README, "Private files"): folders of the viewer, and the scripts nightlies are made with.
const PRIVATE: [&str; 7] = ["release/", "viewer/release/", "viewer/crates/cook/", "viewer/crates/export/", "viewer/crates/bring/", "viewer/crates/checks/", "viewer/DESIGN.md"];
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

/// Match numbers that may stay: file, number, and why it is harmless. (This file itself may hold what is listed here.)
const HARMLESS: &[(&str, &str, &str)] = &[];
const THIS: &str = "viewer/crates/clean/src/main.rs";
/// What Riot puts before a match number: the server it was played on.
const SERVERS: [&str; 18] = ["BR1", "EUN1", "EUW1", "JP1", "KR", "LA1", "LA2", "ME1", "NA1", "OC1", "PBE1", "PH2", "RU", "SG2", "TH2", "TR1", "TW2", "VN2"];
/// For tests and examples: 1000000001 and so on are never taken for a real match.
const INVENTED: std::ops::RangeInclusive<u64> = 1_000_000_000..=1_000_000_999;

/// Whether these digits, with what stands before and behind them, are the number of a match:
/// - after a server (`EUW1_` or `EUW1-`): 8 to 11 digits;
/// - alone, also written as 1_234_567_890: ten digits, and more than 32 bits hold. That is where the numbers of the large servers are, and
///   seconds since 1970 (ten digits too) and 32-bit hashes and seeds are not. Not the digits behind a decimal point, not a part of a hash
///   (16 or more hexadecimal digits in a row), and no round sizes (whole millions or MiB).
///
/// It misses: numbers of up to 4,294,967,295 without a server (all of Nordic & East, Brazil and other small servers), numbers written with
/// commas or spaces, put together by code, or inside compressed files, pictures, base64 or two-byte text, and one in a round million.
/// Commit messages and older commits are not looked at.
fn is_match(before: &[u8], digits: &[u8], behind: &[u8]) -> bool {
    let Some(n) = std::str::from_utf8(digits).ok().and_then(|d| d.replace('_', "").parse::<u64>().ok()) else { return false };
    if INVENTED.contains(&n) {
        return false;
    }
    let plain = !digits.contains(&b'_');
    if let Some((b'_' | b'-', name)) = before.split_last().map(|(l, r)| (*l, r)).filter(|_| plain && (8..=11).contains(&digits.len())) {
        let from = name.iter().rposition(|b| !b.is_ascii_alphanumeric()).map_or(0, |p| p + 1);
        if SERVERS.iter().any(|s| name[from..].eq_ignore_ascii_case(s.as_bytes())) {
            return true;
        }
    }
    let grouped = digits.len() == 13 && digits.iter().enumerate().all(|(i, b)| (*b == b'_') == (i % 4 == 1));
    if !(grouped || plain && digits.len() == 10) || digits[0] == b'0' || n <= u32::MAX.into() {
        return false;
    }
    let fraction = matches!(before, [.., d, b'.'] if d.is_ascii_digit());
    let hex = |b: &&u8| b.is_ascii_hexdigit();
    let hash = plain && digits.len() + before.iter().rev().take_while(hex).count() + behind.iter().take_while(hex).count() >= 16;
    !fraction && !hash && !n.is_multiple_of(1_000_000) && !n.is_multiple_of(1 << 20)
}
/// The lines (from 1) with match numbers in them, but for those that are listed as harmless.
fn matches(name: &str, b: &[u8], harmless: &[(&str, &str, &str)]) -> Vec<usize> {
    const NEAR: usize = 64;
    let (mut at, mut line, mut seen, mut found) = (0, 1, 0, vec![]);
    while at < b.len() {
        if !b[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        // a run of digits, single `_` between them included
        let mut end = at + 1;
        while end < b.len() && (b[end].is_ascii_digit() || b[end] == b'_' && b.get(end + 1).is_some_and(u8::is_ascii_digit)) {
            end += 1;
        }
        let run = &b[at..end];
        // `8_1234567890`: not grouped by thousands, so each part stands for itself
        let groups = run.iter().filter(|c| **c == b'_').count();
        let whole = groups == 0 || run.split(|c| *c == b'_').skip(1).all(|p| p.len() == 3);
        let mut from = at;
        for part in run.split(|c| *c == b'_' && !whole) {
            let to = from + part.len();
            // (only what is long enough is worth a closer look)
            if part.len() >= 8 && is_match(&b[from.saturating_sub(NEAR)..from], part, &b[to..b.len().min(to + NEAR)]) {
                let number: Vec<u8> = part.iter().copied().filter(|c| *c != b'_').collect();
                if !harmless.iter().any(|h| h.1.as_bytes() == number && [h.0, THIS].contains(&name)) {
                    line += b[seen..from].iter().filter(|c| **c == b'\n').count();
                    seen = from;
                    found.push(line);
                }
            }
            from = to + 1;
        }
        at = end;
    }
    found.dedup();
    found
}
/// What is wrong with a current file. The number itself is not said: the logs of CI are public.
fn numbers(name: &str, b: &[u8]) -> Vec<String> {
    let mut bad: Vec<String> = matches(name, b, HARMLESS).iter().map(|l| format!("{name}: a match number in line {l}")).collect();
    if !matches(name, name.as_bytes(), HARMLESS).is_empty() {
        bad.push(format!("{name}: a match number in its name"));
    }
    bad
}

/// Made up by us: the trainer's own units. File, and what is above `UNITS`.
const OURS: [(&str, u32); 4] =
    [("viewer/crates/player/src/twins.rs", 0x3000), ("viewer/crates/train/src/fight.rs", 0x11), ("viewer/crates/train/src/turret.rs", 1), ("viewer/crates/train/src/turret.rs", 2)];
/// Where a game begins to count its units; the number itself tells nothing about a game.
const UNITS: u64 = 0x4000_0000;
/// The files in which numbers of units are looked for.
const CODE: [&str; 15] = ["rs", "ts", "js", "mjs", "svelte", "wgsl", "json", "toml", "md", "py", "sh", "html", "yml", "yaml", "txt"];

/// The numbers of units in this text: line (from 1), and what is above `UNITS`. Also in decimal, with `_` anywhere and with a type behind.
fn units(text: &str) -> Vec<(usize, u32)> {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let of = |word: &str| {
        let plain = word.replace('_', "").to_lowercase();
        let digits = plain.split(['u', 'i']).next()?;
        let n = digits.strip_prefix("0x").map_or_else(|| digits.parse().ok(), |h| u64::from_str_radix(h, 16).ok())?;
        n.checked_sub(UNITS).filter(|n| (1..=0xffff).contains(n)).map(|n| n as u32)
    };
    let words = |(i, l): (usize, &str)| l.split(|c| !part(c)).filter_map(of).map(|n| (i + 1, n)).collect::<Vec<_>>();
    text.lines().enumerate().flat_map(words).collect()
}
/// The same text with blanks for comments, strings and characters, so that only real braces count.
fn bare(text: &str) -> Vec<u8> {
    let (b, mut out, mut at) = (text.as_bytes(), text.as_bytes().to_vec(), 0);
    while at < b.len() {
        let rest = &b[at..];
        let until = |end: &[u8], from: usize| rest[from..].windows(end.len()).position(|w| w == end).map_or(rest.len(), |p| from + p + end.len());
        let quoted = |q: u8| {
            let mut i = 1;
            while i < rest.len() && rest[i] != q {
                i += 1 + usize::from(rest[i] == b'\\');
            }
            (i + 1).min(rest.len())
        };
        let hashes = if rest[0] == b'r' { rest[1..].iter().take_while(|c| **c == b'#').count() } else { 0 };
        let long = match rest[0] {
            b'/' if rest.starts_with(b"//") => until(b"\n", 0) - 1,
            b'/' if rest.starts_with(b"/*") => until(b"*/", 2),
            b'r' if rest.get(1 + hashes) == Some(&b'"') => until(&[&b"\""[..], &b"#".repeat(hashes)].concat(), 2 + hashes),
            b'"' => quoted(b'"'),
            // (not the name of a lifetime)
            b'\'' if rest.get(1) == Some(&b'\\') || rest.iter().skip(2).take(3).any(|c| *c == b'\'') && !rest[1..].iter().take(2).all(|c| c.is_ascii_alphanumeric()) => quoted(b'\''),
            _ => 0,
        };
        out[at..at + long].iter_mut().filter(|c| **c != b'\n').for_each(|c| *c = b' ');
        at += long.max(1);
    }
    out
}
/// Whether a line (from 1) of this Rust file is only there for tests.
fn tested(text: &str) -> Vec<std::ops::RangeInclusive<usize>> {
    let b = bare(text);
    let line = |at: usize| 1 + b[..at.min(b.len())].iter().filter(|c| **c == b'\n').count();
    let begins = |at: &usize| [&b"#[cfg(test)]"[..], b"#[cfg(all(test", b"#[test]"].iter().any(|m| b[*at..].starts_with(m));
    let block = |at: usize| {
        let mut deep = 0;
        let end = b[at..].iter().position(|c| {
            deep += i32::from(*c == b'{') - i32::from(*c == b'}');
            deep == 0 && matches!(c, b'}' | b';')
        });
        line(at)..=line(at + end.unwrap_or(b.len()))
    };
    (0..b.len()).filter(begins).map(block).collect()
}
/// The numbers of units in a current file: whether it stands in a test, line, what is above `UNITS`.
fn unit_numbers(name: &str, b: &[u8]) -> Vec<(bool, usize, u32)> {
    let end = name.rsplit_once('.').map_or("", |n| n.1);
    let Some(text) = std::str::from_utf8(b).ok().filter(|_| CODE.contains(&end)) else { return vec![] };
    let mut found = units(text);
    found.retain(|(_, n)| !OURS.contains(&(name, *n)));
    if found.is_empty() {
        return vec![];
    }
    let whole = name.split('/').any(|p| ["tests", "tests.rs", "test", "__tests__", "fixtures", "examples", "benches"].contains(&p)) || name.contains(".test.") || name.contains(".spec.");
    let own = if end == "rs" && !whole { tested(text) } else { vec![] };
    found.into_iter().map(|(l, n)| (whole || own.iter().any(|o| o.contains(&l)), l, n)).collect()
}

fn git(args: &[&str]) -> Result<Vec<u8>> {
    let o = Command::new("git").args(args).stderr(Stdio::inherit()).output().context("git")?;
    ensure!(o.status.success(), "git {} failed", args.join(" "));
    Ok(o.stdout)
}
/// What `git ls-tree` says of all files of this tree, with their names from the top of the repository, wherever in it `dir` is.
fn files_of(dir: &str, tree: &str) -> Result<String> {
    Ok(String::from_utf8_lossy(&git(&["-C", dir, "ls-tree", "-r", "-z", "--full-tree", tree])?).into_owned())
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
    let (mut n, mut bad) = (0, vec![]);
    blobs(&files, |id, name, b| {
        n += 1;
        bad.extend(wrong(name, b).map(|w| format!("{name} ({}): {w}", &id[..10])));
    })?;
    let mut tests = vec![];
    // the current files, all of them, whatever BASE is; under every name: above, git names files with the same content only once
    let tree = files_of(".", staged.trim())?;
    let now: Vec<(&str, &str)> = tree.split('\0').filter_map(|l| l.split_once('\t')).filter_map(|(head, name)| Some((head.split(' ').nth(2)?, name))).collect();
    blobs(&now, |id, name, b| {
        bad.extend(wrong(name, b).map(|w| format!("{name} ({}): {w}", &id[..10])));
        bad.extend(numbers(name, b));
        for (test, line, n) in unit_numbers(name, b) {
            match test {
                true => tests.push((format!("{name}: line {line}"), n)),
                false => bad.push(format!("{name}: the number of a unit out of a game in line {line}")),
            }
        }
    })?;
    if let Some(base) = base {
        let tree = files_of(".", base)?;
        let then: Vec<(&str, &str)> = tree.split('\0').filter_map(|l| l.split_once('\t')).filter_map(|(head, name)| Some((head.split(' ').nth(2)?, name))).collect();
        let mut known = vec![];
        blobs(&then, |_, name, b| known.extend(unit_numbers(name, b).iter().map(|u| u.2)))?;
        for (at, _) in tests.iter().filter(|t| !known.contains(&t.1)) {
            println!("{at}: a number of a unit that is new in the tests: made up?");
        }
    }
    bad.sort();
    bad.dedup();
    Ok((n, bad))
}
/// Hands over the content of each of these files (id and name), as git has it.
fn blobs(files: &[(&str, &str)], mut each: impl FnMut(&str, &str, &[u8])) -> Result<()> {
    let mut cat = Command::new("git").args(["cat-file", "--batch"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut ask = cat.stdin.take().context("no pipe")?;
    let ids: Vec<String> = files.iter().map(|f| f.0.to_string()).collect();
    let writer = std::thread::spawn(move || ids.iter().try_for_each(|i| writeln!(ask, "{i}")));
    let mut out = std::io::BufReader::new(cat.stdout.take().context("no pipe")?);
    for (id, name) in files {
        let mut head = vec![];
        let mut one = [0];
        while out.read(&mut one)? == 1 && one[0] != b'\n' {
            head.push(one[0]);
        }
        let head = String::from_utf8(head)?;
        // (a commit of another repository is not here)
        if head.ends_with(" missing") {
            continue;
        }
        let [_, kind, size] = head.split(' ').collect::<Vec<_>>()[..] else { bail!("git cat-file: {head}") };
        let mut b = vec![0; size.parse::<usize>()? + 1];
        out.read_exact(&mut b)?;
        if kind == "blob" {
            b.pop();
            each(id, name, &b);
        }
    }
    writer.join().expect("the pipe")?;
    ensure!(cat.wait()?.success(), "git cat-file failed");
    Ok(())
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
    ensure!(bad.is_empty(), "{} findings in {n} files: this must not be published", bad.len());
    println!("{n} files, none from the game, no replay, no match number and no unit out of a game");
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
        for name in ["viewer/crates/cook/src/main.rs", "viewer/crates/export/Cargo.toml", "viewer/crates/bring/src/main.rs", "viewer/crates/checks/Cargo.toml", "viewer/DESIGN.md"] {
            assert!(wrong(name, b"").is_some(), "{name}");
        }
        for name in ["release/job.sh", "release/mac71/public/make.sh", "viewer/release/RUST.md"] {
            assert!(wrong(name, b"").is_some(), "{name}");
        }
        for name in ["docs/DESIGN.md", ".github/release.sh", ".github/workflows/release.yml", "src-tauri/target/release/overseer.exe", "viewer/release.md"] {
            assert_eq!(wrong(name, b""), None, "{name}");
        }
        for b in [&b"OVA1\x05\0\0\0..."[..], b"RIOT\0\0...", b"RW\x03\x04", b"OVRP\x04\0", b"DDS |", b"PROP\x03"] {
            assert!(wrong("harmless.txt", b).is_some(), "{b:?}");
        }
        let hidden = [&[7; 5000][..], b"OVA1\x05\0\0\0", &[1; 50]].concat();
        assert!(wrong("overseer.exe", &hidden).unwrap().contains("inside"));
    }
    /// The next number after what 32 bits hold: like one of a large server, and nobody's (these tests are looked at too).
    const REAL: u64 = u32::MAX as u64 + 654_321;
    fn finds(text: &str) -> bool {
        !matches("a.json", text.as_bytes(), &[]).is_empty()
    }
    #[test]
    fn refuses_match_numbers_with_and_without_a_server() {
        for text in [
            format!("{REAL}"),
            format!("[\"{REAL}\"]"),
            format!("cls_{REAL}.onnx"),
            format!("game {REAL}: 5"),
            format!("{REAL}i64"),
            format!("clip_12_{REAL}_{REAL}"),
            format!("EUW1_{REAL}"),
            format!("x/kr-{REAL}.rofl"),
            "EUN1_".to_owned() + "39876543" + "21",
            "oc1_".to_owned() + "6543" + "21987",
        ] {
            assert!(finds(&text), "{text}");
        }
        let d = REAL.to_string();
        assert!(finds(&format!("const ID: i64 = {}_{}_{}_{};", &d[..1], &d[1..4], &d[4..7], &d[7..])));
    }
    #[test]
    fn lets_other_numbers_through() {
        for text in [
            format!("ab12cd{REAL}ef34ab"),
            format!("sha256 {REAL}{REAL}"),
            format!("0.{REAL}"),
            format!("{REAL}123"),
            "1766912400".into(),
            "1766912400123".into(),
            "t: 1_766_912_400_123".into(),
            "2_166_136_261 4294967295".into(),
            "5_000_000_000 5368709120 8589934592".into(),
            "0123456789".into(),
            "XEUW1_12345678 EUW1_1234567".into(),
            "1000000001 EUW1_1000000001 1_000_000_002".into(),
        ] {
            assert!(!finds(&text), "{text}");
        }
    }
    #[test]
    fn says_the_line_and_knows_the_harmless_ones() {
        let (number, text) = (REAL.to_string(), format!("a\n\n{REAL} {REAL}\nb {REAL}"));
        let ok = [("a.json", number.as_str(), "a size")];
        assert_eq!(matches("a.json", text.as_bytes(), &[]), [3, 4]);
        assert!(matches("a.json", text.as_bytes(), &ok).is_empty());
        assert!(matches(THIS, text.as_bytes(), &ok).is_empty());
        assert_eq!(matches("b.json", text.as_bytes(), &ok), [3, 4]);
        assert_eq!(numbers(&format!("runs/{REAL}.json"), b"").len(), 1);
        assert!(!numbers("a.json", text.as_bytes())[0].contains(&number));
    }
    #[test]
    fn finds_units_of_a_game_in_code_but_not_in_tests() {
        let made = |n: u32| UNITS + u64::from(n);
        for word in ["0x4000_0abc", "0x40000ABC", "0x4000_0abcu32", "0x4000_0abc_u64", &made(0xabc).to_string()] {
            assert_eq!(units(&format!("\nlet a = [{word}];")), [(2, 0xabc)], "{word}");
        }
        assert!(units("0x4000_0000 1073741824 0x4001_0000 0x5000_0abc x0x40000abc 1.5 0x140000abc").is_empty());
        let code = "const A: u32 = 0x4000_0abc; // }\n#[cfg(test)]\nmod tests {\n    fn f<'a>() { let b = ('{', \"}\\\"}\", r#\"}\"#); }\n    const B: u32 = 0x4000_0abd;\n}\nconst C: u32 = 0x4000_0abe;";
        assert_eq!(unit_numbers("a/b.rs", code.as_bytes()), [(false, 1, 0xabc), (true, 5, 0xabd), (false, 7, 0xabe)]);
        assert!(unit_numbers("a/tests/b.rs", code.as_bytes()).iter().all(|u| u.0));
        assert!(unit_numbers("a/b.png", code.as_bytes()).is_empty());
        assert!(unit_numbers(OURS[1].0, b"0x4000_0011").is_empty());
    }
    #[test]
    fn names_files_from_the_top_wherever_it_is_started() {
        let top = std::env::temp_dir().join(format!("ovr-clean-top-{}", std::process::id()));
        let inner = top.join("viewer");
        std::fs::create_dir_all(&inner).unwrap();
        for file in [top.join("a.rs"), inner.join("b.rs")] {
            std::fs::write(file, "x").unwrap();
        }
        let top_name = top.to_str().unwrap();
        for args in [&["init", "-q"][..], &["add", "."]] {
            git(&[&["-C", top_name][..], args].concat()).unwrap();
        }
        let tree = String::from_utf8(git(&["-C", top_name, "write-tree"]).unwrap()).unwrap();
        let names = |dir: &Path| files_of(dir.to_str().unwrap(), tree.trim()).unwrap().split('\0').filter_map(|l| Some(l.split_once('\t')?.1.to_string())).collect::<Vec<_>>();
        assert_eq!(names(&inner), ["a.rs", "viewer/b.rs"]);
        assert_eq!(names(&inner), names(&top));
        std::fs::remove_dir_all(&top).unwrap();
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
