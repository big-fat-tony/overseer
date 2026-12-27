//! Holds the last hits against what happened: `cargo run --release -p ovr-player --example farm -- GAME.ovr ...`
use ovr_player::format::{Mark, Who};
use ovr_player::Replay;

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

fn main() {
    let mut v: Vec<(String, Check)> =
        ["measured, whole game", "measured, while the file speaks", "the file, the same attacks"].map(|s| (s.into(), Check::default())).into();
    let mut off = vec![];
    let mut paid = Check::default();
    let mut tried = [[0; 3]; 2];
    let mut games = 0;
    for f in std::env::args().skip(1) {
        let mut r = Replay::default();
        r.push(&std::fs::read(&f).expect("a file")).expect("a replay");
        let Some(me) = r.helpers().and_then(|h| h.me).or(r.meta().and_then(|m| m.pov)) else { continue };
        let farm = r.helpers().map(|h| &h.farm);
        games += 1;
        // every attack that began, also those that came too late: [not said, said] -> killed it, it lived, it died before
        for (on, began, fate) in r.tried(me) {
            if let (Some(left), Some(takes)) = (r.health(on, began as f64), r.takes(me, began as f64)) {
                tried[(left <= takes.from(on)) as usize][fate as usize] += 1;
            }
        }
        for g in farm.iter().flat_map(|f| &f.gone) {
            let gold = r.shown().and_then(|s| s.gold.get(me as usize)).is_some_and(|v| v.iter().any(|x| x.on == g.unit as Who && x.tenths > 0));
            match g.mark {
                Mark::Good => paid.add(true, gold),
                Mark::Bad | Mark::Unsure => paid.add(false, gold),
                Mark::None => {}
            }
        }
        let until = farm.and_then(|f| f.gone.last()).map_or(0, |g| g.t);
        for b in r.all_blows(me).iter().filter(|b| !b.crit) {
            let (Some(left), Some(takes)) = (b.left, r.takes(me, b.began as f64)) else { continue };
            v[0].1.add(left <= takes.from(b.on), b.killed);
            if !b.killed {
                off.push((takes.from(b.on) - b.took).abs());
            }
            if let Some(a) = farm.filter(|_| b.t < until).and_then(|f| f.autos.iter().rev().find(|a| a.t <= b.began)) {
                v[1].1.add(left <= takes.from(b.on), b.killed);
                v[2].1.add(left <= (if a.unit == b.on { a.same } else { a.new }) as i32, b.killed);
            }
        }
    }
    println!("{games} games");
    v.iter().for_each(|(n, c)| c.say(n));
    println!(
        "attacks by what the bar said as they began: killed it, it lived, it died before\n  one attack kills {:?}\n  one is not enough {:?}",
        tried[1], tried[0]
    );
    let [a, b, c, d] = paid.0;
    println!("got: {a} with gold, {b} without; missed or too late: {d} without gold, {c} with");
    off.sort_unstable();
    if let Some(n) = off.len().checked_sub(1) {
        println!("damage off by {} (median), {} (90 %)", off[n / 2], off[n * 9 / 10]);
    }
}
