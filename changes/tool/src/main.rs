//! `overseer-news VERSION DATE OUT [--stable]`, from the top of the repository: what is new in this version, for `release.yml`.
//!
//! New is every file of `changes/next` that is not in the commit of the tag `nightly`, which is moved when a nightly is out. The versions
//! before are the message of that tag; `changes/past` has those from before there was one. So a nightly that failed or was stopped
//! changes nothing: its entries are still new for the next one. The same version once more gets what the tag has for it. A file that is
//! only corrected is not new again. Is the tag gone, or its message not to be read, the new version says that older notes are missing.
//!
//! Writes to OUT: `news.json` (the last versions; built into the app, in the updater's manifest, and the message of the tag),
//! `notes.txt` (for apps that only know a text) and `release.md` (for GitHub). The last line it prints is how many entries are new.
use anyhow::{ensure, Context, Result};
use overseer_news::{is_date, Entry, Kind, Release, ENTRIES, LETTERS, VERSIONS};
use semver::Version;
use std::{collections::BTreeSet, path::Path, process::Command};

const NEXT: &str = "changes/next";
const PAST: &str = "changes/past";
const TAG: &str = "refs/tags/nightly";

fn text(what: &str, s: &str) -> Result<()> {
    ensure!(!s.trim().is_empty(), "`{what}` is empty");
    ensure!(s.chars().count() <= LETTERS, "`{what}` has {} letters, {LETTERS} at most", s.chars().count());
    ensure!(!s.chars().any(char::is_control), "`{what}` has to be one line");
    Ok(())
}
fn valid(e: &Entry) -> Result<()> {
    [("text", &e.text), ("where", &e.place), ("test", &e.test)].iter().try_for_each(|(k, v)| text(k, v))?;
    e.known.iter().try_for_each(|k| text("known", k))
}
fn entry(s: &str) -> Result<Entry> {
    let e: Entry = toml::from_str(s)?;
    valid(&e).map(|()| e)
}
fn past(s: &str) -> Result<Release> {
    let r: Release = toml::from_str(s)?;
    Version::parse(&r.version)?;
    ensure!(is_date(&r.date), "`date` is like 2026-12-28");
    r.entries.iter().try_for_each(valid).map(|()| r)
}
/// Every .toml in a folder, by name. Anything else there is a mistake; no folder is an empty one.
fn files<T>(dir: &str, read: fn(&str) -> Result<T>) -> Result<Vec<(String, T)>> {
    let mut v = vec![];
    for f in Path::new(dir).read_dir().into_iter().flatten() {
        let name = f?.file_name().to_string_lossy().into_owned();
        let path = format!("{dir}/{name}");
        ensure!(name.ends_with(".toml"), "{path}: only .toml files belong here");
        v.push((path.clone(), read(&std::fs::read_to_string(&path)?).with_context(|| path)?));
    }
    v.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(v)
}

/// This version (None: `next` has nothing that is not `out` already, or this is a stable release) before those that were, the newest `VERSIONS`.
fn collect(version: &str, date: &str, next: Vec<(String, Entry)>, out: &BTreeSet<String>, before: Vec<Release>, stable: bool) -> Result<(usize, Vec<Release>)> {
    let now = Version::parse(version)?;
    ensure!(is_date(date), "the date is like 2026-12-28");
    // (this version again: its tag was moved, and then something went wrong)
    let again = before.iter().find(|r| !stable && r.version == version).map(|r| r.entries.clone());
    let mut entries: Vec<Entry> = again.unwrap_or_else(|| next.into_iter().filter(|(f, _)| !stable && !out.contains(f)).map(|e| e.1).collect());
    entries.sort_by_key(|e| e.kind);
    ensure!(entries.len() <= ENTRIES, "{} new entries, {ENTRIES} at most", entries.len());
    let new = entries.len();
    let mut all = vec![];
    for r in before {
        all.push((Version::parse(&r.version)?, r));
    }
    all.retain(|r| r.0 < now);
    if new > 0 {
        all.push((now, Release { version: version.into(), date: date.into(), summary: None, entries }));
    }
    // (sorted so that of two with the same number the first given stays: the tag's before the one in `past`)
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.dedup_by(|a, b| a.0 == b.0);
    Ok((new, all.into_iter().take(VERSIONS).map(|r| r.1).collect()))
}

const KINDS: [(Kind, &str); 3] = [(Kind::New, "New"), (Kind::Better, "Better"), (Kind::Fixed, "Fixed")];
fn notes(r: &Release) -> String {
    let line = |e: &Entry| format!("{}: {}\n", KINDS[e.kind as usize].1, e.text);
    r.entries.iter().map(line).collect()
}
/// GitHub's text. Nothing in an entry is taken for a sign of Markdown, a link or somebody's name.
fn markdown(r: &Release) -> String {
    let e = |s: &str| {
        s.chars().flat_map(|c| [(c.is_ascii_punctuation() && !".,:;!?'()-%/\"".contains(c)).then_some('\\'), Some(c)]).flatten().collect::<String>().replace("\\@", "@\u{200b}")
    };
    let mut s = r.summary.as_ref().map(|x| format!("{}\n\n", e(x))).unwrap_or_default();
    for (kind, title) in KINDS {
        let of: Vec<_> = r.entries.iter().filter(|e| e.kind == kind).collect();
        if !of.is_empty() {
            s += &format!("### {title}\n\n");
        }
        for x in of {
            s += &format!("- {} ({})\n  - **To test:** {}\n", e(&x.text), e(&x.place), e(&x.test));
            s += &x.known.as_ref().map(|k| format!("  - Known: {}\n", e(k))).unwrap_or_default();
        }
        s += if s.is_empty() || s.ends_with("\n\n") { "" } else { "\n" };
    }
    s
}

fn git(args: &[&str]) -> Result<String> {
    let o = Command::new("git").args(args).output().context("git")?;
    ensure!(o.status.success(), "git {}: {}", args.join(" "), String::from_utf8_lossy(&o.stderr));
    Ok(String::from_utf8(o.stdout)?)
}
/// The versions told of in the tag's message. Err: they are missing, and why.
fn told(kind: &str, message: &str, out: &BTreeSet<String>) -> Result<Vec<Release>, String> {
    match kind {
        "" => Err("there is no tag `nightly`".into()),
        "tag" => serde_json::from_str(message).map_err(|e| format!("the message of the tag `nightly` cannot be read: {e}")),
        // a tag without a message, on a commit from before there were any entries: the first time
        _ if out.is_empty() => Ok(vec![]),
        _ => Err("the tag `nightly` has no message".into()),
    }
}
const MISSING: &str = "The notes of some older versions are missing here.";

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (version, date, dir, stable) = match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [v, d, o] => (v, d, Path::new(o), false),
        [v, d, o, "--stable"] => (v, d, Path::new(o), true),
        _ => anyhow::bail!("overseer-news VERSION DATE OUT [--stable]"),
    };
    let kind = git(&["for-each-ref", "--format=%(objecttype)", TAG])?;
    let out: BTreeSet<String> = match kind.trim() {
        "" => Default::default(),
        _ => git(&["ls-tree", "-r", "-z", "--name-only", TAG, "--", NEXT])?.split_terminator('\0').map(Into::into).collect(),
    };
    let told = told(kind.trim(), &git(&["for-each-ref", "--format=%(contents)", TAG])?, &out);
    if let Err(why) = &told {
        eprintln!("::warning::Older versions are missing in what is new: {why}");
    }
    let missing = told.is_err();
    let mut before = told.unwrap_or_default();
    before.extend(files(PAST, past)?.into_iter().map(|r| r.1));
    let (new, mut all) = collect(version, date, files(NEXT, entry)?, &out, before, stable)?;
    if let Some(this) = all.first_mut().filter(|_| missing && new > 0) {
        this.summary = Some(MISSING.into());
    }
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("news.json"), serde_json::to_string(&all)?)?;
    let this = all.first().filter(|_| new > 0);
    std::fs::write(dir.join("notes.txt"), this.map(notes).unwrap_or_default())?;
    std::fs::write(dir.join("release.md"), this.map(markdown).unwrap_or_default())?;
    println!("{new}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("../example.json");
    const GOOD: &str = "kind = \"fixed\"\ntext = \"It works\"\nwhere = \"Videos\"\ntest = \"Try it\"\n";

    fn next(names: &[&str]) -> Vec<(String, Entry)> {
        names.iter().map(|n| (n.to_string(), Entry { text: n.to_string(), ..entry(GOOD).unwrap() })).collect()
    }
    fn list(all: &[Release]) -> Vec<(&str, Vec<&str>)> {
        all.iter().map(|r| (r.version.as_str(), r.entries.iter().map(|e| e.text.as_str()).collect())).collect()
    }

    #[test]
    fn a_wrong_entry_is_an_error() {
        assert!(entry(GOOD).is_ok());
        for (from, to) in [("fixed", "broken"), ("where", "place"), ("Try it", " "), ("It works", "a\\nb"), ("test = \"Try it\"\n", ""), ("Try it\"", "Try it\"\nmore = \"x\"")] {
            assert!(entry(&GOOD.replace(from, to)).is_err(), "{to}");
        }
        assert!(entry(&GOOD.replace("It works", &"x".repeat(LETTERS + 1))).is_err());
    }
    /// What the nightly's job would stop at, before it is pushed.
    #[test]
    fn the_entries_here_can_be_told() {
        files("../next", entry).unwrap_or_else(|e| panic!("{e:#}"));
        files("../past", past).unwrap_or_else(|e| panic!("{e:#}"));
    }
    #[test]
    fn new_is_what_is_not_out() {
        let day = "2026-12-28";
        let (n, a) = collect("1.0.0-nightly.9", day, next(&["a", "b"]), &BTreeSet::new(), vec![], false).unwrap();
        assert_eq!((n, list(&a)), (2, vec![("1.0.0-nightly.9", vec!["a", "b"])]));
        // stopped before it was out: the next one tells all of it
        let (_, b) = collect("1.0.0-nightly.10", day, next(&["a", "b", "c"]), &BTreeSet::new(), vec![], false).unwrap();
        assert_eq!(list(&b), [("1.0.0-nightly.10", vec!["a", "b", "c"])]);
        // it was out
        let out = ["a", "b"].map(String::from).into();
        let (_, c) = collect("1.0.0-nightly.10", day, next(&["a", "b", "c"]), &out, a.clone(), false).unwrap();
        assert_eq!(list(&c), [("1.0.0-nightly.10", vec!["c"]), ("1.0.0-nightly.9", vec!["a", "b"])]);
        // the same version again after its tag was moved: the same entries; another one without news: none
        assert_eq!(collect("1.0.0-nightly.9", day, next(&["a", "b"]), &out, a.clone(), false).unwrap(), (2, a.clone()));
        assert_eq!(collect("1.0.0-nightly.10", day, next(&["a", "b"]), &out, a.clone(), false).unwrap().0, 0);
        // a stable release tells what was out, and is not told of itself
        assert_eq!(collect("1.0.0", day, next(&["a", "b", "c"]), &out, a.clone(), true).unwrap(), (0, a));
    }
    #[test]
    fn a_lost_history_is_not_silent() {
        let some: BTreeSet<String> = ["changes/next/a.toml".to_string()].into();
        assert_eq!(told("commit", "Any text", &BTreeSet::new()), Ok(vec![]));
        assert_eq!(told("tag", EXAMPLE, &some).unwrap().len(), 2);
        for (kind, message) in [("", ""), ("commit", "Any text"), ("tag", "Any text"), ("tag", "")] {
            assert!(told(kind, message, &some).is_err(), "{kind} {message}");
        }
    }
    #[test]
    fn the_last_versions_stay() {
        let before = (1..50).map(|i| Release { version: format!("1.0.0-nightly.{i}"), date: String::new(), summary: None, entries: vec![] }).collect();
        let (_, all) = collect("1.0.0-nightly.50", "2026-12-28", next(&["a"]), &BTreeSet::new(), before, false).unwrap();
        assert_eq!((all.len(), all[0].version.as_str(), all[19].version.as_str()), (VERSIONS, "1.0.0-nightly.50", "1.0.0-nightly.31"));
    }
    /// The app reads exactly what the tool writes; the page's test (src/lib/news.test.js) reads the same file.
    #[test]
    fn the_example_is_written_and_read() {
        let before: Vec<Release> = serde_json::from_str(EXAMPLE).unwrap();
        let mut entries: Vec<_> = before[0].entries.iter().cloned().map(|e| (e.text.clone(), e)).collect();
        entries.reverse();
        let (_, all) = collect(&before[0].version, &before[0].date, entries, &BTreeSet::new(), before[1..].to_vec(), false).unwrap();
        assert_eq!(serde_json::to_string_pretty(&all).unwrap(), EXAMPLE.trim_end());
        assert_eq!(overseer_news::read(&serde_json::from_str(EXAMPLE).unwrap()), all);
    }
    #[test]
    fn texts_stay_texts_on_github() {
        let r = Release { version: "1.0.0".into(), date: String::new(), summary: None, entries: vec![entry(&GOOD.replace("It works", "<b>*it* @works, ok.")).unwrap()] };
        assert_eq!(notes(&r), "Fixed: <b>*it* @works, ok.\n");
        assert_eq!(markdown(&r), "### Fixed\n\n- \\<b\\>\\*it\\* @\u{200b}works, ok. (Videos)\n  - **To test:** Try it\n\n");
    }
}
