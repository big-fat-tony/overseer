//! What is new in each version. The tool (`main.rs`) writes it when a release is made, the app reads it: from the file built into it, and
//! from the updater's manifest. The manifest is not covered by the installer's signature, so what is read is cut to size and stays text.
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// So many versions are told, so that who skips some still sees all of it.
pub const VERSIONS: usize = 20;
/// Of one version.
pub const ENTRIES: usize = 40;
/// Letters of one text: two lines or so.
pub const LETTERS: usize = 300;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    New,
    Better,
    Fixed,
}

/// One file of `changes/next`. An unknown field or kind is an error there.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub kind: Kind,
    /// What is different, for a player
    pub text: String,
    /// Where in the app
    #[serde(rename = "where")]
    pub place: String,
    /// What to try
    pub test: String,
    /// What is known to be wrong still
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub version: String,
    /// 2026-12-28
    pub date: String,
    /// A few words about all of it: for stable releases, later
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub entries: Vec<Entry>,
}

/// As the app shows it: one line of plain text, not longer than `LETTERS`.
fn plain(v: &Value) -> Option<String> {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let s: String = v.as_str()?.chars().take(4 * LETTERS).map(|c| if hidden(c) { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = s.chars().take(LETTERS).collect();
    (!s.is_empty()).then(|| if short.len() < s.len() { short + "…" } else { short })
}
pub fn is_date(s: &str) -> bool {
    s.len() == 10 && s.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() })
}

/// Reads what may come from anywhere, or from a newer tool: what cannot be understood is left out, the rest is cut to size. Newest first.
pub fn read(v: &Value) -> Vec<Release> {
    let entry = |e: &Value| {
        Some(Entry {
            kind: serde_json::from_value(e["kind"].clone()).unwrap_or(Kind::Better),
            text: plain(&e["text"])?,
            place: plain(&e["where"]).unwrap_or_default(),
            test: plain(&e["test"]).unwrap_or_default(),
            known: plain(&e["known"]),
        })
    };
    let release = |r: &Value| {
        let version = r["version"].as_str().filter(|v| v.len() <= 40)?;
        let mut entries: Vec<Entry> = r["entries"].as_array()?.iter().filter_map(entry).take(ENTRIES).collect();
        entries.sort_by_key(|e| e.kind);
        let date = r["date"].as_str().filter(|d| is_date(d)).unwrap_or_default().to_string();
        Some((Version::parse(version).ok()?, Release { version: version.into(), date, summary: plain(&r["summary"]), entries }))
    };
    let mut all: Vec<_> = v.as_array().into_iter().flatten().take(4 * VERSIONS).filter_map(release).collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.dedup_by(|a, b| a.0 == b.0);
    all.into_iter().take(VERSIONS).map(|r| r.1).collect()
}

/// The versions after `from`, up to and with `to`. Numbers count as numbers: nightly.9 is before nightly.10.
pub fn between(all: &[Release], from: &str, to: &str) -> Vec<Release> {
    let (Ok(from), Ok(to)) = (Version::parse(from), Version::parse(to)) else { return vec![] };
    all.iter().filter(|r| Version::parse(&r.version).is_ok_and(|v| from < v && v <= to)).cloned().collect()
}

/// What to show once after an update: everything since the version that last showed it. Never shown before: a new installation has
/// nothing to compare with and gets nothing, one that is in use gets the news of this version.
pub fn once(all: &[Release], current: &str, seen: Option<&str>, in_use: bool) -> Vec<Release> {
    match seen {
        Some(seen) => between(all, seen, current),
        None if in_use => all.iter().filter(|r| r.version == current).cloned().collect(),
        None => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(version: &str) -> Release {
        Release { version: version.into(), date: "2026-12-28".into(), summary: None, entries: vec![] }
    }
    fn names(v: &[Release]) -> Vec<&str> {
        v.iter().map(|r| r.version.as_str()).collect()
    }

    #[test]
    fn nightlies_are_compared_as_numbers() {
        let all = read(&json!(["1.0.0-nightly.9", "1.0.0-nightly.11", "1.0.0-nightly.10"].map(|v| json!({"version": v, "entries": []}))));
        assert_eq!(names(&all), ["1.0.0-nightly.11", "1.0.0-nightly.10", "1.0.0-nightly.9"]);
        assert_eq!(names(&between(&all, "1.0.0-nightly.9", "1.0.0-nightly.10")), ["1.0.0-nightly.10"]);
        assert_eq!(names(&between(&all, "1.0.0-nightly.2", "1.0.0-nightly.11")).len(), 3);
        // back to an older stable release: nothing is new there
        assert!(between(&all, "1.0.0-nightly.11", "0.9.0").is_empty());
    }
    #[test]
    fn once_after_an_update_and_never_on_a_new_installation() {
        let all = ["1.0.0-nightly.3", "1.0.0-nightly.2", "1.0.0-nightly.1"].map(release);
        let now = "1.0.0-nightly.3";
        assert_eq!(names(&once(&all, now, Some("1.0.0-nightly.1"), true)), ["1.0.0-nightly.3", "1.0.0-nightly.2"]);
        assert!(once(&all, now, Some(now), true).is_empty());
        assert_eq!(names(&once(&all, now, None, true)), [now]);
        assert!(once(&all, now, None, false).is_empty());
    }
    #[test]
    fn what_comes_from_outside_is_cut_to_size() {
        let e = json!({"kind": "strange", "text": format!("a\u{202e}\n\tb{}", "x".repeat(999)), "more": 1});
        let all = read(&json!([{"version": "1.0.0", "date": "soon", "entries": vec![e; 99], "more": 1}, {"version": "x"}, 7]));
        assert_eq!((all.len(), all[0].entries.len(), all[0].date.as_str()), (1, ENTRIES, ""));
        let e = &all[0].entries[0];
        assert!(e.kind == Kind::Better && e.text.starts_with("a b") && e.text.chars().count() == LETTERS + 1);
        let many: Vec<_> = (0..99).map(|i| json!({"version": format!("1.0.{i}"), "entries": []})).collect();
        assert_eq!(read(&json!(many)).len(), VERSIONS);
        for v in [json!(null), json!("x"), json!({"version": "1.0.0"})] {
            assert!(read(&v).is_empty());
        }
    }
}
