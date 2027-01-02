//! `ovr-laners games FOLDER`: how marksmen play in the recorded games of a folder, by their rank if a `whose.json` beside them says it.
//! `ovr-laners rounds TIMINGS [CHAMPION]`: the same numbers of the enemy in rounds of the last hit game, for each rank, and the aggressive one.
//! `ovr-laners both FOLDER TIMINGS`: one beside the other.
//! More words after these: `alone`, only while no support is near; `supports`, those beside the marksmen, by what they are; `styles`, by how much they trade and not by rank; `patch=16.24`, only its games; `spread=WORDS`, more of how
//! the numbers whose names begin so are spread.
use ovr_laners::{from_game, from_round, hands::Hands, measure, numbers::Numbers, supports::{self, Kind}, table::{spread, table}};
use ovr_player::Replay;
use ovr_scene::Timings;
use ovr_train::farm::{Farm, Settings};
use ovr_train::{book, game::Mode, lane, manner::{self, Style}};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// So many games at once, and so long a round.
const HANDS: usize = 6;
const ROUND: u32 = 360_000;
/// Before this the waves have hardly met.
const SKIP: u32 = 20_000;
type Groups = BTreeMap<String, Numbers>;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let (words, a): (Vec<&str>, Vec<&str>) = a.into_iter().partition(|x| ["alone", "styles", "supports"].contains(x) || x.starts_with("patch=") || x.starts_with("spread="));
    let how = How { alone: words.contains(&"alone"), styles: words.contains(&"styles"), supports: words.contains(&"supports"), patch: words.iter().find_map(|w| w.strip_prefix("patch=")).unwrap_or("") };
    let g = match a[..] {
        ["games", folder] => games(Path::new(folder), how),
        ["rounds", timings] => rounds(timings),
        ["both", folder, timings] => games(Path::new(folder), how).into_iter().chain(rounds(timings)).collect(),
        _ => return eprintln!("ovr-laners games FOLDER | rounds TIMINGS | both FOLDER TIMINGS   [alone] [styles] [supports] [patch=16.24]"),
    };
    let g: Vec<_> = g.into_iter().collect();
    println!("{}", table(&g));
    for begins in words.iter().filter_map(|w| w.strip_prefix("spread=")) {
        println!("{}", spread(&g, begins));
    }
}
#[derive(Clone, Copy)]
struct How<'a> {
    alone: bool,
    styles: bool,
    supports: bool,
    patch: &'a str,
}
fn class(champion: &str) -> String {
    match supports::kind(champion) {
        Kind::Engage(_) => "1 engage".into(),
        Kind::Enchant(..) => "2 enchanter".into(),
        Kind::Other => "3 others".into(),
    }
}
/// What sorts the laners by how much they trade.
const TRADES: &str = "attacks on the other marksman a minute";
/// The quarter that trades most, and the others.
fn by_style(mut all: Vec<Numbers>) -> Groups {
    let much = |n: &Numbers| n.get(TRADES).and_then(|x| x.told()).map_or(0., |x| x[1]);
    // (who was hardly there says nothing)
    all.retain(|n| n.get("minutes in the lane").and_then(|x| x.told()).is_some_and(|x| x[1] >= 1.5));
    all.sort_by(|a, b| much(a).total_cmp(&much(b)));
    let (of, mut g) = (all.len(), Groups::new());
    for (i, n) in all.into_iter().enumerate() {
        let style = if i * 4 >= of * 3 { "a the quarter that trades most" } else if i * 4 < of { "c the quarter that trades least" } else { "b the half between" };
        g.entry(style.into()).or_default().add(n.clone());
        g.entry("d all".into()).or_default().add(n);
    }
    g
}
fn group(whose: &serde_json::Value, game: &str) -> String {
    let g = &whose[game];
    if g["whose"] == "own" {
        return "1 own games".into();
    }
    match g["rank"].as_str().unwrap_or("") {
        "Iron" | "Bronze" | "Silver" => "2 up to Silver",
        "Gold" | "Platinum" => "3 Gold, Platinum",
        "Emerald" | "Diamond" => "4 Emerald, Diamond",
        "Master" | "Grandmaster" | "Challenger" => "5 Master and up",
        _ => "6 rank not known",
    }
    .into()
}
fn games(folder: &Path, how: How) -> Groups {
    let whose = std::fs::read(folder.join("whose.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder).expect("the folder").filter_map(|f| Some(f.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == "ovr")).collect();
    files.sort();
    let (files, all) = (Mutex::new(files), Mutex::new((Vec::<(String, Numbers)>::new(), 0, 0)));
    std::thread::scope(|s| {
        for _ in 0..HANDS {
            s.spawn(|| loop {
                let Some(p) = files.lock().unwrap().pop() else { break };
                let mut r = Replay::default();
                let read = std::fs::read(&p).is_ok_and(|b| r.push(&b).is_ok());
                let t = if read && r.meta().is_some_and(|m| m.patch.starts_with(how.patch)) { from_game::trace(&r) } else { None };
                let of = group(&whose, &p.file_stem().unwrap_or_default().to_string_lossy());
                if how.supports {
                    let v = t.iter().flat_map(|t| (0..t.laners.len()).filter(|l| !t.laners[*l].marksman).filter_map(move |l| Some((class(&t.laners[l].champion), supports::measure(t, l)?))));
                    let mut all = all.lock().unwrap();
                    all.0.extend(v.flat_map(|(c, n)| [(c.to_string(), n)]));
                    all.1 += 1;
                    continue;
                }
                let n: Vec<Numbers> = t.iter().flat_map(|t| t.pairs().into_iter().map(move |x| measure(t, x, how.alone))).collect();
                let mut all = all.lock().unwrap();
                *(if n.is_empty() { &mut all.2 } else { &mut all.1 }) += 1;
                all.0.extend(n.into_iter().map(|n| (of.clone(), n)));
            });
        }
    });
    let (v, used, left) = all.into_inner().unwrap();
    eprintln!("{used} games, {left} without two marksmen in the lane, of another patch or not readable");
    if how.styles {
        return by_style(v.into_iter().map(|x| x.1).collect());
    }
    let mut g = Groups::new();
    v.into_iter().for_each(|(of, n)| g.entry(of).or_default().add(n));
    g
}
fn rounds(timings: &str) -> Groups {
    let t = Timings::read(&std::fs::read(timings).expect("the timings")).expect("the timings");
    let all = book::book(&t);
    let foes = ["Ezreal", "Caitlyn", "Jinx", "Jhin", "Sivir", "Kaisa", "Kalista", "KogMaw"];
    let of = |(d, style): (u32, Style)| {
        let mut n = Numbers::default();
        for (seed, foe) in foes.iter().enumerate() {
            let s = Settings { mode: Mode::Practice(d), style, me: ("Ashe", "Ashe"), speed: 325., shots: lane::one(&all, Some(foe), 1), timings: &t, seed: seed as u64 };
            let mut g = Farm::new(s, Box::new(|_, _| true));
            let mut h = Hands::new(seed as u64 + 77, d);
            while g.now() < f64::from(SKIP) {
                h.act(&mut g);
                g.go_on(25.);
            }
            let t = from_round::trace(&mut g, ROUND, |g| h.act(g));
            n.add(measure(&t, (1, 0), false));
        }
        let much = if style == Style::Aggressive { ", aggressive" } else { "" };
        (format!("7 enemy, {d} {}{much}", manner::RANKS[d as usize - 1]), n)
    };
    (1..=manner::LEVELS).map(|d| (d, Style::Typical)).chain([(2, Style::Aggressive)]).map(of).collect()
}
