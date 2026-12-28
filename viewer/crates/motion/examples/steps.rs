//! "Where to step": for how many shots the arrow shows, how many of those hit, and that it knows nothing from later.
//! cargo run --release -p ovr-motion --example steps -- TIMINGS.ova MAP.ovmap GAME.ovr ...   (CUTS=40 moments a game are held against a game that
//! ends there; LIST=1: every arrow of the files' own players)
use ovr_motion::{step, Step};
use ovr_player::format::*;
use ovr_player::Replay;
use ovr_scene::Timings;
use std::collections::BTreeMap;

#[path = "../../player/examples/cut.rs"]
#[allow(dead_code)]
mod cut;

/// An arrow, from its first moment to its last.
struct Shown {
    by: u8,
    root: String,
    spell: String,
    from: f64,
    last: f64,
    hits: f64,
    shows: usize,
    to: [f64; 2],
}
#[derive(Default)]
struct Sum {
    /// Of the list: how many have an arrow, and of those that hit.
    before: [usize; 2],
    after: [usize; 2],
    /// Samples with an arrow; times it came back; times it pointed elsewhere by more than 150 units.
    shows: [usize; 3],
    /// Hits by spells that can be told, and those an arrow was there for at some time in the last second and a half.
    hits: [usize; 2],
    /// Of the list's arrows: those with one now too, while the shot comes.
    still: usize,
}
fn main() {
    let cuts: usize = std::env::var("CUTS").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let mut args = std::env::args().skip(1);
    let timings: Timings = ovr_scene::from_bytes(&std::fs::read(args.next().expect("the timings")).unwrap()).unwrap();
    let floor = ovr_map::Floor::new(&ovr_map::RiftMap::decode(&std::fs::read(args.next().expect("the map")).unwrap()).unwrap());
    let at = |r: &Replay, me: u8, t: Ms| format!("{:?}", step(r, &timings, me, t as f64, &|a, b| floor.open(a, b)));
    let mut sums: [Sum; 2] = Default::default();
    let mut spells = BTreeMap::<String, [usize; 3]>::new();
    let (mut ends, mut moved) = ([0usize; 2], BTreeMap::<String, usize>::new());
    let mut slow = 0;
    let (mut asked, mut slowest, mut took, mut off, mut held, mut games) = (0usize, 0f64, 0f64, 0, 0, 0);
    for file in args {
        let bytes = std::fs::read(&file).unwrap();
        let open = |b: &[u8]| {
            let mut r = Replay::default();
            r.push(b).unwrap();
            r
        };
        let r = open(&bytes);
        games += 1;
        let own = r.helpers().and_then(|h| h.me);
        let mut moments = vec![];
        // the file moves the end of what follows somebody to where that one is hit: not of straight ones, or the way would tell it
        for t in (0..r.end() - 1).step_by(100) {
            for m in r.shots_since(t as f64 + 1., t as f64 + 100.).filter(|m| ovr_motion::straight(&r, &timings, m).is_some()) {
                let Some(e) = m.end.map(f64::from) else { continue };
                ends[0] += 1;
                let near = |h: u8| r.place_of(h.into(), e).is_some_and(|p| (p[0] - m.to[0] as f64).hypot(p[1] - m.to[1] as f64) < 4.);
                if (0..PLAYERS as u8).any(|h| (h < 5) != (m.by < 5) && near(h)) {
                    ends[1] += 1;
                    *moved.entry(m.spell.clone()).or_default() += 1;
                }
            }
        }
        for me in 0..PLAYERS as u8 {
            let mut all: Vec<Shown> = vec![];
            let root = |by: u8, n: &str| {
                timings.of(&r.meta()?.players[by as usize].champion.to_lowercase())?.spell(n).map(|s| s.root.clone()).filter(|s| !s.is_empty())
            };
            for k in 1..(r.end() - 1500) / PLACE_MS {
                let t = (k * PLACE_MS) as f64;
                let began = std::time::Instant::now();
                let now: Option<Step> = step(&r, &timings, me, t, &|a, b| floor.open(a, b));
                let ms = began.elapsed().as_secs_f64() * 1000.;
                (asked, took, slowest) = (asked + 1, took + ms, slowest.max(ms));
                slow += usize::from(ms > 4.);
                let Some(s) = now else { continue };
                moments.push((me, t as Ms));
                let name = root(s.by, s.spell).unwrap_or(s.spell.into());
                match all.iter_mut().rev().find(|x| x.by == s.by && x.root == name && t - x.last < 700.) {
                    Some(x) => {
                        for n in sums.iter_mut().skip(usize::from(own != Some(me))) {
                            n.shows[1] += usize::from(t - x.last > 150.);
                            n.shows[2] += usize::from(t - x.last < 150. && (s.to[0] - x.to[0]).hypot(s.to[1] - x.to[1]) > 150.);
                        }
                        (x.last, x.hits, x.shows, x.to) = (t, s.hits, x.shows + 1, s.to);
                    }
                    None => all.push(Shown { by: s.by, root: name, spell: s.spell.into(), from: t, last: t, hits: s.hits, shows: 1, to: s.to }),
                }
            }
            let dealt =
                |by: u8, a: f64, b: f64| r.dealt(by, a, b).filter(|h| h.to == me as Who).filter_map(|h| root(by, h.spell.as_deref()?)).collect::<Vec<_>>();
            // (the damage of some has another name than the spell)
            let dealt_then = |by: u8, t: f64| {
                let named = |h: &Dealt| h.to == me as Who && h.spell.as_ref().is_some_and(|n| !n.to_lowercase().contains("attack"));
                r.dealt(by, t - 100., t + 100.).any(named)
            };
            for x in &all {
                let hit = dealt(x.by, x.from, x.hits + 400.).contains(&x.root) || dealt_then(x.by, x.hits);
                if std::env::var("LIST").is_ok() && own == Some(me) {
                    println!(
                        "arrow {} {me} {:.1}-{:.1} s {} by {} {}",
                        r.meta().unwrap().game,
                        x.from / 1000.,
                        x.last / 1000.,
                        x.spell,
                        x.by,
                        if hit { "hit" } else { "missed" }
                    );
                }
                for n in sums.iter_mut().skip(usize::from(own != Some(me))) {
                    n.after[0] += 1;
                    n.after[1] += usize::from(hit);
                    n.shows[0] += x.shows;
                }
                let row = spells.entry(format!("{} {}", r.meta().unwrap().players[x.by as usize].champion, x.spell)).or_default();
                row[0] += 1;
                row[1] += usize::from(hit);
            }
            let mut last: BTreeMap<(u8, String), Ms> = BTreeMap::new();
            for by in (0..PLAYERS as u8).filter(|b| (*b < 5) != (me < 5)) {
                for t in (0..r.end() - 1000).step_by(1000) {
                    for h in r.dealt(by, t as f64, t as f64 + 999.).filter(|h| h.to == me as Who) {
                        let Some(name) = h.spell.as_deref().and_then(|n| root(by, n)).filter(|n| spells.keys().any(|k| k.contains(n.as_str()))) else {
                            continue;
                        };
                        // (one that goes on is one hit)
                        if last.insert((by, name.clone()), h.t).is_some_and(|l| h.t < l + 1500) {
                            continue;
                        }
                        let there = all.iter().any(|x| x.by == by && x.root == name && x.from <= h.t as f64 && x.last + 1500. > h.t as f64);
                        for n in sums.iter_mut().skip(usize::from(own != Some(me))) {
                            n.hits[0] += 1;
                            n.hits[1] += usize::from(there);
                        }
                    }
                }
            }
            for d in r.made(me).into_iter().flat_map(|h| &h.dodge) {
                for n in sums.iter_mut().skip(usize::from(own != Some(me))) {
                    let arrow = matches!(d.way, Way::Walk | Way::Spot) && d.to.is_some();
                    n.before[0] += usize::from(arrow);
                    n.before[1] += usize::from(arrow);
                    n.still += usize::from(arrow && all.iter().any(|x| d.by == Some(x.by) && x.from <= d.t1 as f64 && x.last + 100. >= d.t as f64));
                }
            }
        }
        // the same moments in a game that ends there, where also the speed of what is in the air, and what is broken off later, is another one
        if cuts > 0 {
            let (mut reader, mut parts) = (Reader::default(), vec![]);
            reader.push(&bytes);
            while let Ok(Some(s)) = reader.next() {
                parts.push(s);
            }
            for (me, t) in moments.iter().step_by(moments.len().checked_div(cuts).unwrap_or(1).max(1)) {
                let mut then = parts.clone();
                for s in &mut then {
                    if let Section::Segment(s) = s {
                        s.projectiles.iter_mut().filter(|p| p.end.is_none_or(|e| e > *t)).for_each(|p| p.speed = p.speed / 3 * 2 + 1);
                        s.casts.iter_mut().filter(|c| c.until.is_some_and(|u| u > *t)).for_each(|c| c.stopped = !c.stopped);
                    }
                }
                let then = open(&cut::until(&then, *t));
                for p in 0..PLAYERS as u8 {
                    let (a, b) = (at(&r, p, *t), at(&then, p, *t));
                    held += 1;
                    if a != b {
                        off += 1;
                        if off <= 12 {
                            println!("player {p} (of {me}) at {t} in {}\n  whole: {a}\n  then:  {b}", file.rsplit('/').next().unwrap_or(""));
                        }
                    }
                }
            }
        }
    }
    println!("{games} games; cut off at the moment: {off} of {held} answers differ");
    println!("{} straight shots, {} end just where an enemy stands: {moved:?}", ends[0], ends[1]);
    println!("asked {asked} times, {:.4} ms each, {slowest:.2} at most, {slow} over 4 ms", took / asked.max(1) as f64);
    for (n, who) in sums.iter().zip(["the files' own players", "all ten"]) {
        let share = |a: usize, b: usize| 100. * a as f64 / b.max(1) as f64;
        println!(
            "{who}: before {} shots with an arrow, {} of them hit ({:.0} %); now {}, {} hit ({:.0} %)",
            n.before[0],
            n.before[1],
            share(n.before[1], n.before[0]),
            n.after[0],
            n.after[1],
            share(n.after[1], n.after[0])
        );
        println!("  of the {} before {} have one now too", n.before[0], n.still);
        println!(
            "  an arrow is there for {:.2} s; {} came back after a break, {} turned elsewhere; of {} hits by those spells {} had one",
            n.shows[0] as f64 / 10. / n.after[0].max(1) as f64,
            n.shows[1],
            n.shows[2],
            n.hits[0],
            n.hits[1]
        );
    }
    let mut all: Vec<_> = spells.into_iter().collect();
    all.sort_by_key(|x| std::cmp::Reverse(x.1[0]));
    all.iter().for_each(|(k, v)| println!("  {k}: {} shown, {} hit ({:.0} %)", v[0], v[1], 100. * v[1] as f64 / v[0] as f64));
}
