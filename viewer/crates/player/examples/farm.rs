//! Holds the last hits against what happened: `cargo run --release -p ovr-player --example farm -- GAME.ovr ...`: for the player the file is about, and for
//! the others by their role.
use ovr_player::format::{Mark, Who};
use ovr_player::{farm, Replay};
use std::collections::BTreeMap;

/// [said and so, said but not, not said but so, neither]
#[derive(Default)]
struct Check([usize; 4]);
impl Check {
    fn add(&mut self, said: bool, so: bool) {
        self.0[match (said, so) {
            (true, true) => 0,
            (true, false) => 1,
            (false, true) => 2,
            _ => 3,
        }] += 1;
    }
    fn say(&self, what: &str) {
        let [a, b, c, d] = self.0;
        println!(
            "{what}: right {} of {} ({:.1} %); said and died {a}, said and lived {b}, not said and died {c}, neither {d}",
            a + d,
            a + b + c + d,
            100. * (a + d) as f64 / (a + b + c + d).max(1) as f64
        );
    }
}

/// (the match record goes by role)
const ROLES: [&str; 5] = ["top", "jungle", "middle", "marksman", "support"];
/// Of the way the page asks: every so many milliseconds.
const LOOK: usize = 250;

#[derive(Default)]
struct Sum {
    games: usize,
    v: [Check; 3],
    off: Vec<i32>,
    paid: Check,
    tried: [[usize; 3]; 2],
    /// Moments with a ring; of those on a minion their team does not see, or that is not there.
    rings: [usize; 3],
}

fn main() {
    let mut all: BTreeMap<(usize, &str), Sum> = BTreeMap::new();
    for f in std::env::args().skip(1) {
        let mut r = Replay::default();
        r.push(&std::fs::read(&f).expect("a file")).expect("a replay");
        let own = r.helpers().and_then(|h| h.me).or(r.meta().and_then(|m| m.pov));
        for me in 0..10u8 {
            let role = me as usize % 5;
            let is_own = own == Some(me);
            if is_own || r.made(me).is_some() {
                one(&r, me, all.entry(if is_own { (0, "the file's own player") } else { (role + 1, ROLES[role]) }).or_default());
            }
        }
    }
    all.iter_mut().for_each(|((_, name), s)| s.say(name));
}

fn one(r: &Replay, me: u8, s: &mut Sum) {
    let farm = r.made(me).map(|h| &h.farm);
    s.games += 1;
    // every attack that began, also those that came too late: [not said, said] -> killed it, it lived, it died before
    for (on, began, fate) in r.tried(me) {
        if let (Some(left), Some(takes)) = (r.health(on, began as f64), r.takes(me, began as f64)) {
            s.tried[(left <= takes.from(on)) as usize][fate as usize] += 1;
        }
    }
    for g in farm.iter().flat_map(|f| &f.gone) {
        let gold = r.shown().and_then(|s| s.gold.get(me as usize)).is_some_and(|v| v.iter().any(|x| x.on == g.unit as Who && x.tenths > 0));
        match g.mark {
            Mark::Good => s.paid.add(true, gold),
            Mark::Bad | Mark::Unsure => s.paid.add(false, gold),
            Mark::None => {}
        }
    }
    let until = farm.and_then(|f| f.gone.last()).map_or(0, |g| g.t);
    for b in r.all_blows(me).iter().filter(|b| !b.crit) {
        let (Some(left), Some(takes)) = (b.left, r.takes(me, b.began as f64)) else { continue };
        s.v[0].add(left <= takes.from(b.on), b.killed);
        if !b.killed {
            s.off.push((takes.from(b.on) - b.took).abs());
        }
        if let Some(a) = farm.filter(|_| b.t < until).and_then(|f| f.autos.iter().rev().find(|a| a.t <= b.began)) {
            s.v[1].add(left <= takes.from(b.on), b.killed);
            s.v[2].add(left <= (if a.unit == b.on { a.same } else { a.new }) as i32, b.killed);
        }
    }
    let last = farm.and_then(|f| f.next.last()).map_or(0, |n| n.t1);
    for t in (0..last).step_by(LOOK) {
        for h in farm.iter().flat_map(|f| farm::next(f, t as f64)).take(1) {
            s.rings[0] += 1;
            match r.units(t as f64).find(|u| u.unit.id == h.unit) {
                Some(u) => s.rings[1] += !u.seen[(me >= 5) as usize] as usize,
                None => s.rings[2] += 1,
            }
        }
    }
}

impl Sum {
    fn say(&mut self, name: &str) {
        println!("--- {name}: {} games", self.games);
        for (n, c) in ["measured, whole game", "measured, while the file speaks", "the file, the same attacks"].iter().zip(&self.v) {
            c.say(n);
        }
        println!(
            "attacks by what the bar said as they began: killed it, it lived, it died before\n  one attack kills {:?}\n  one is not enough {:?}",
            self.tried[1], self.tried[0]
        );
        let [a, b, c, d] = self.paid.0;
        println!("got: {a} with gold, {b} without; missed or too late: {d} without gold, {c} with");
        println!("looks with a ring: {}; on a minion their team does not see {}, on none {}", self.rings[0], self.rings[1], self.rings[2]);
        self.off.sort_unstable();
        if let Some(n) = self.off.len().checked_sub(1) {
            println!("damage off by {} (median), {} (90 %)", self.off[n / 2], self.off[n * 9 / 10]);
        }
    }
}
