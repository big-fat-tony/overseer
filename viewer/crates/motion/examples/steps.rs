//! "Where to step": for how many shots the arrow shows, how many of those hit, and that it knows nothing from later.
//! cargo run --release -p ovr-motion --example steps -- TIMINGS.ova MAP.ovmap GAME.ovr ...   (CUTS=40 moments a game are held against a game that
//! ends there; LIST=1: every arrow of the files' own players)
//! `one` looks at one game and `Sum` adds them up: ovr-checks (private) asks all its checks of a game that is loaded once.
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
/// So many differences are written out.
const TOLD: usize = 12;
#[derive(Default)]
struct Counts {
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
/// What hit one player, by spell, and how often an arrow was there for it. Only spells that some arrow was ever for count, in this game or one before.
struct Hits {
    own: bool,
    /// The arrows of this game up to this player.
    spells: Vec<String>,
    hits: BTreeMap<String, [usize; 2]>,
}
#[derive(Default)]
pub struct Sum {
    games: usize,
    sums: [Counts; 2],
    /// Not yet counted in `sums`.
    hits: Vec<Hits>,
    spells: BTreeMap<String, [usize; 3]>,
    ends: [usize; 2],
    moved: BTreeMap<String, usize>,
    asked: usize,
    slowest: f64,
    took: f64,
    slow: usize,
    off: usize,
    held: usize,
    told: Vec<String>,
    out: String,
}
/// `cuts`: so many moments are held against a game that ends there; `list`: every arrow of the file's own player.
pub fn one(name: &str, bytes: &[u8], r: &Replay, (timings, floor): (&Timings, &ovr_map::Floor), cuts: usize, list: bool) -> Sum {
    let mut n = Sum { games: 1, ..Default::default() };
    let at = |r: &Replay, me: u8, t: Ms| format!("{:?}", step(r, timings, me, t as f64, &|a, b| floor.open(a, b), &|_, _| true));
    let own = r.helpers().and_then(|h| h.me);
    let mut moments = vec![];
    // the file moves the end of what follows somebody to where that one is hit: not of straight ones, or the way would tell it
    for t in (0..r.end() - 1).step_by(100) {
        for m in r.shots_since(t as f64 + 1., t as f64 + 100.).filter(|m| ovr_motion::straight(r, timings, m).is_some()) {
            let Some(e) = m.end.map(f64::from) else { continue };
            n.ends[0] += 1;
            let near = |h: u8| r.place_of(h.into(), e).is_some_and(|p| (p[0] - m.to[0] as f64).hypot(p[1] - m.to[1] as f64) < 4.);
            if (0..PLAYERS as u8).any(|h| (h < 5) != (m.by < 5) && near(h)) {
                n.ends[1] += 1;
                *n.moved.entry(m.spell.clone()).or_default() += 1;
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
            let now: Option<Step> = step(r, timings, me, t, &|a, b| floor.open(a, b), &|_, _| true);
            let ms = began.elapsed().as_secs_f64() * 1000.;
            (n.asked, n.took, n.slowest) = (n.asked + 1, n.took + ms, n.slowest.max(ms));
            n.slow += usize::from(ms > 4.);
            let Some(s) = now else { continue };
            moments.push((me, t as Ms));
            let name = root(s.by, s.spell).unwrap_or(s.spell.into());
            match all.iter_mut().rev().find(|x| x.by == s.by && x.root == name && t - x.last < 700.) {
                Some(x) => {
                    for c in n.sums.iter_mut().skip(usize::from(own != Some(me))) {
                        c.shows[1] += usize::from(t - x.last > 150.);
                        c.shows[2] += usize::from(t - x.last < 150. && (s.to[0] - x.to[0]).hypot(s.to[1] - x.to[1]) > 150.);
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
            if list && own == Some(me) {
                n.out += &format!(
                    "arrow {} {me} {:.1}-{:.1} s {} by {} {}\n",
                    r.meta().unwrap().game,
                    x.from / 1000.,
                    x.last / 1000.,
                    x.spell,
                    x.by,
                    if hit { "hit" } else { "missed" }
                );
            }
            for c in n.sums.iter_mut().skip(usize::from(own != Some(me))) {
                c.after[0] += 1;
                c.after[1] += usize::from(hit);
                c.shows[0] += x.shows;
            }
            let row = n.spells.entry(format!("{} {}", r.meta().unwrap().players[x.by as usize].champion, x.spell)).or_default();
            row[0] += 1;
            row[1] += usize::from(hit);
        }
        let mut last: BTreeMap<(u8, String), Ms> = BTreeMap::new();
        let mut hits = BTreeMap::<String, [usize; 2]>::new();
        for by in (0..PLAYERS as u8).filter(|b| (*b < 5) != (me < 5)) {
            for t in (0..r.end() - 1000).step_by(1000) {
                for h in r.dealt(by, t as f64, t as f64 + 999.).filter(|h| h.to == me as Who) {
                    let Some(name) = h.spell.as_deref().and_then(|n| root(by, n)) else {
                        continue;
                    };
                    // (one that goes on is one hit)
                    if last.insert((by, name.clone()), h.t).is_some_and(|l| h.t < l + 1500) {
                        continue;
                    }
                    let there = all.iter().any(|x| x.by == by && x.root == name && x.from <= h.t as f64 && x.last + 1500. > h.t as f64);
                    let x = hits.entry(name).or_insert([0; 2]);
                    (x[0], x[1]) = (x[0] + 1, x[1] + usize::from(there));
                }
            }
        }
        n.hits.push(Hits { own: own == Some(me), spells: n.spells.keys().cloned().collect(), hits });
        for d in r.made(me).into_iter().flat_map(|h| &h.dodge) {
            for c in n.sums.iter_mut().skip(usize::from(own != Some(me))) {
                let arrow = matches!(d.way, Way::Walk | Way::Spot) && d.to.is_some();
                c.before[0] += usize::from(arrow);
                c.before[1] += usize::from(arrow);
                c.still += usize::from(arrow && all.iter().any(|x| d.by == Some(x.by) && x.from <= d.t1 as f64 && x.last + 100. >= d.t as f64));
            }
        }
    }
    // the same moments in a game that ends there, where also the speed of what is in the air, and what is broken off later, is another one
    if cuts > 0 {
        let (mut reader, mut parts) = (Reader::default(), vec![]);
        reader.push(bytes);
        while let Ok(Some(s)) = reader.next() {
            parts.push(s);
        }
        for (me, t) in moments.iter().step_by(moments.len().checked_div(cuts).unwrap_or(1).max(1)) {
            let mut then = parts.clone();
            for s in &mut then {
                if let Section::Segment(s) = s {
                    s.projectiles.iter_mut().filter(|p| p.end.is_none_or(|e| e > *t)).for_each(|p| p.speed = p.speed / 3 * 2 + 1);
                    s.casts.iter_mut().filter(|c| c.until.is_some_and(|u| u > *t)).for_each(|c| c.stopped = false);
                }
            }
            let then = cut::game(&then, *t);
            for p in 0..PLAYERS as u8 {
                let (a, b) = (at(r, p, *t), at(&then, p, *t));
                n.held += 1;
                if a != b {
                    n.off += 1;
                    if n.told.len() < TOLD {
                        n.told.push(format!("player {p} (of {me}) at {t} in {}\n  whole: {a}\n  then:  {b}\n", name.rsplit('/').next().unwrap_or("")));
                    }
                }
            }
        }
    }
    n
}
impl Sum {
    /// In the order of the files.
    pub fn add(&mut self, o: Sum) {
        for h in o.hits {
            h.spells.into_iter().for_each(|k| _ = self.spells.entry(k).or_default());
            for (_, [all, there]) in h.hits.iter().filter(|(name, _)| self.spells.keys().any(|k| k.contains(name.as_str()))) {
                for c in self.sums.iter_mut().skip(usize::from(!h.own)) {
                    (c.hits[0], c.hits[1]) = (c.hits[0] + all, c.hits[1] + there);
                }
            }
        }
        for (a, b) in self.sums.iter_mut().zip(o.sums) {
            a.before.iter_mut().zip(b.before).for_each(|(a, b)| *a += b);
            a.after.iter_mut().zip(b.after).for_each(|(a, b)| *a += b);
            a.shows.iter_mut().zip(b.shows).for_each(|(a, b)| *a += b);
            a.still += b.still;
        }
        for (k, v) in o.spells {
            self.spells.entry(k).or_default().iter_mut().zip(v).for_each(|(a, b)| *a += b);
        }
        o.moved.into_iter().for_each(|(k, v)| *self.moved.entry(k).or_default() += v);
        self.ends.iter_mut().zip(o.ends).for_each(|(a, b)| *a += b);
        (self.games, self.asked, self.slow) = (self.games + o.games, self.asked + o.asked, self.slow + o.slow);
        (self.took, self.slowest) = (self.took + o.took, self.slowest.max(o.slowest));
        (self.off, self.held) = (self.off + o.off, self.held + o.held);
        self.out += &o.out;
        let more = TOLD - self.told.len();
        for x in o.told.into_iter().take(more) {
            self.out += &x;
            self.told.push(x);
        }
    }
    pub fn tell(&self) -> (String, bool) {
        let Sum { games, sums, spells, ends, moved, asked, slowest, took, slow, off, held, .. } = self;
        let mut out = self.out.clone();
        out += &format!("{games} games; cut off at the moment: {off} of {held} answers differ\n");
        out += &format!("{} straight shots, {} end just where an enemy stands: {moved:?}\n", ends[0], ends[1]);
        out += &format!("asked {asked} times, {:.4} ms each, {slowest:.2} at most, {slow} over 4 ms\n", took / *asked.max(&1) as f64);
        for (n, who) in sums.iter().zip(["the files' own players", "all ten"]) {
            let share = |a: usize, b: usize| 100. * a as f64 / b.max(1) as f64;
            out += &format!(
                "{who}: before {} shots with an arrow, {} of them hit ({:.0} %); now {}, {} hit ({:.0} %)\n",
                n.before[0],
                n.before[1],
                share(n.before[1], n.before[0]),
                n.after[0],
                n.after[1],
                share(n.after[1], n.after[0])
            );
            out += &format!("  of the {} before {} have one now too\n", n.before[0], n.still);
            out += &format!(
                "  an arrow is there for {:.2} s; {} came back after a break, {} turned elsewhere; of {} hits by those spells {} had one\n",
                n.shows[0] as f64 / 10. / n.after[0].max(1) as f64,
                n.shows[1],
                n.shows[2],
                n.hits[0],
                n.hits[1]
            );
        }
        let mut all: Vec<_> = spells.iter().collect();
        all.sort_by_key(|x| std::cmp::Reverse(x.1[0]));
        all.iter().for_each(|(k, v)| out += &format!("  {k}: {} shown, {} hit ({:.0} %)\n", v[0], v[1], 100. * v[1] as f64 / v[0] as f64));
        (out, *off == 0)
    }
}
fn main() {
    let cuts: usize = std::env::var("CUTS").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let mut args = std::env::args().skip(1);
    let timings: Timings = ovr_scene::from_bytes(&std::fs::read(args.next().expect("the timings")).unwrap()).unwrap();
    let floor = ovr_map::Floor::new(&ovr_map::RiftMap::decode(&std::fs::read(args.next().expect("the map")).unwrap()).unwrap());
    let mut all = Sum::default();
    for file in args {
        let bytes = std::fs::read(&file).unwrap();
        let mut r = Replay::default();
        r.push(&bytes).unwrap();
        all.add(one(&file, &bytes, &r, (&timings, &floor), cuts, std::env::var("LIST").is_ok()));
    }
    print!("{}", all.tell().0);
}
