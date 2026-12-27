//! Did the attacks of a game begin inside the circles that are drawn? For champions on champions (files with helpers only) and turrets on anybody.
//! cargo run --release -p ovr-player --example reach -- [--each] GAME.ovr ...
//! --each: also a line for every attack on a champion: game, player, champion, time, whom, distance, reach, slot, how far outside from where they land
use ovr_player::format::*;
use ovr_player::{ranges::TURRET, Replay};
use std::collections::BTreeMap;

/// Units a place in the file may be off: it is taken ten times a second.
const LOOSE: f64 = 25.;
/// Whoever is this much further on by the next place jumped there, and strikes from where he lands.
const JUMP: f64 = 150.;

#[derive(Default)]
struct Over(Vec<f64>);
impl Over {
    fn say(&mut self, name: &str) {
        self.0.sort_by(f64::total_cmp);
        let v = &self.0;
        if v.is_empty() {
            return println!("{name}: none");
        }
        let at = |k: f64| v[((v.len() - 1) as f64 * k) as usize];
        let n = |most: f64| v.iter().filter(|d| **d <= most).count();
        let share = |k: usize| 100. * k as f64 / v.len() as f64;
        println!(
            "{name}: {} attacks, inside {} ({:.1} %), within {LOOSE} units of it {} ({:.1} %); from the edge outward: middle {:.0}, 90 % {:.0}, 95 % {:.0}, 99 % {:.0}",
            v.len(),
            n(0.),
            share(n(0.)),
            n(LOOSE),
            share(n(LOOSE)),
            at(0.5),
            at(0.9),
            at(0.95),
            at(0.99)
        );
    }
}

fn main() {
    let (mut champions, mut on_champions, mut on_minions) = (Over::default(), Over::default(), Over::default());
    let mut by: BTreeMap<String, Over> = BTreeMap::new();
    let mut landed = Over::default();
    let (mut same, mut told, mut games, mut with) = (0, 0, 0, 0);
    let each = std::env::args().any(|a| a == "--each");
    for file in std::env::args().skip(1).filter(|a| a != "--each") {
        let mut r = Replay::default();
        if let Err(e) = r.push(&std::fs::read(&file).expect(&file)) {
            println!("{file}: {e}");
            continue;
        }
        games += 1;
        with += r.helpers().is_some() as u32;
        let place = |p: u8, t: f64| r.champions(t).iter().find(|c| c.player == p && !c.unsure).map(|c| c.at);
        // (whoever just jumped is always unsure)
        let after = |p: u8, t: f64| r.champions(t).iter().find(|c| c.player == p).map(|c| c.at);
        let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        for (p, a) in r.attacks() {
            // (one that was broken off, or whose hit nobody saw, may be a wrong start)
            let (Some(on), Some(_)) = (a.target.filter(|w| (*w as usize) < PLAYERS && (*w < 5) != (p < 5)), a.hit) else { continue };
            let t = a.t as f64;
            let (Some(x), Some(y), Some(reach)) = (place(p, t), place(on as u8, t), r.long_reach(p, on as u8, a.t).or(r.reach(p, Some(on as u8), a.t))) else { continue };
            // (or inside the circle of a soldier that stabs for him)
            let more = |t: f64, y: [f64; 2]| {
                r.more_circles(&r.champions(t), p, a.t).iter().filter(|c| c.who >= PLAYERS as Who).map(|c| far(c.at, y) - c.radius).fold(f64::MAX, f64::min)
            };
            let d = (far(x, y) - reach).min(more(t, y));
            let next = t + PLACE_MS as f64;
            landed.0.push(match (after(p, next), after(on as u8, next)) {
                (Some(x1), Some(y1)) if far(x, x1).max(far(y, y1)) > JUMP => d.min(far(x1, y1) - reach).min(more(next, y1)),
                _ => d,
            });
            champions.0.push(d);
            if each {
                let (m, l) = (r.meta().unwrap(), landed.0.last().unwrap());
                println!("each {} {p} {} {} {on} {:.0} {reach} {:?} {l:.0}", m.game, m.players[p as usize].champion, a.t, d + reach, a.slot);
            }
            by.entry(r.meta().unwrap().players[p as usize].champion.clone()).or_default().0.push(d);
        }
        for (i, b) in r.tables().unwrap().buildings.iter().enumerate() {
            for (t, on) in b.starts.rows() {
                let Some(at) = r.whereabouts(on, t as f64) else { continue };
                let d = far(b.at.map(f64::from), at) - TURRET;
                if (on as usize) < PLAYERS { &mut on_champions } else { &mut on_minions }.0.push(d);
                told += 1;
                // (the two are told up to a hundredth of a second apart)
                same += (r.buildings(t + 20).nth(i).unwrap().target == Some(on)) as u32;
            }
        }
    }
    println!("{games} games, {with} with helpers");
    champions.say("champions on champions");
    landed.say("the same, who jumps at that moment from where they land");
    on_champions.say("turrets on champions");
    on_minions.say("turrets on others");
    println!("the target said of the turret is the one it shoots at: {same} of {told}");
    let mut by: Vec<_> = by.into_iter().filter(|x| x.1 .0.len() >= 20).collect();
    let out = |o: &Over| o.0.iter().filter(|d| **d > LOOSE).count() as f64 / o.0.len() as f64;
    by.sort_by(|a, b| out(&b.1).total_cmp(&out(&a.1)));
    println!("furthest out, of those with 20 attacks or more:");
    by.iter_mut().take(12).for_each(|(n, o)| o.say(&format!("  {n}")));
}
