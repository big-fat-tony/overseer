//! Crowd control that stands over a champion who cannot be held any more: it stays past a death, or the champion walks on under it.
//! cargo run --release -p ovr-player --example held -- GAME.ovr ...
use ovr_player::{format::*, Replay};
use std::collections::{BTreeMap, BTreeSet};

const STEP: Ms = 250;
/// Nobody walks under these.
const HELD: [&str; 6] = ["stun", "root", "knock up", "suppress", "suppression", "sleep"];

struct Run {
    from: Ms,
    way: f64,
    died: bool,
}

fn main() {
    let mut found: Vec<(Ms, String, String, Run)> = vec![];
    let (mut own, mut runs, mut files, mut lengths) = (0, 0, 0, BTreeMap::<String, u32>::new());
    for file in std::env::args().skip(1) {
        let mut r = Replay::default();
        if r.push(&std::fs::read(&file).expect(&file)).is_err() {
            continue;
        }
        files += 1;
        let (game, names, me) =
            r.meta().map_or_else(Default::default, |m| (m.game.clone(), m.players.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), m.pov));
        let mut open: BTreeMap<(u8, String), Run> = BTreeMap::new();
        let mut last: BTreeMap<u8, [f64; 2]> = BTreeMap::new();
        for t in (0..r.end()).step_by(STEP as usize) {
            let mut now = BTreeSet::new();
            for c in r.champions(f64::from(t)) {
                let step = last.insert(c.player, c.at).map_or(0., |a| (c.at[0] - a[0]).hypot(c.at[1] - a[1]));
                for w in c.control.iter().filter(|w| HELD.contains(w)) {
                    let k = (c.player, w.to_string());
                    let x = open.entry(k.clone()).or_insert(Run { from: t, way: 0., died: false });
                    // (what is faster than anybody walks is a jump, a dash or a throw)
                    x.way += if step < 200. { step } else { 0. };
                    x.died |= c.dead;
                    now.insert(k);
                }
            }
            for k in open.keys().filter(|k| !now.contains(*k)).cloned().collect::<Vec<_>>() {
                let Some(x) = open.remove(&k) else { continue };
                runs += 1;
                if t - x.from >= 4000 {
                    *lengths.entry(k.1.clone()).or_insert(0) += 1;
                    own += u32::from(me == Some(k.0));
                    found.push((t - x.from, game.clone(), format!("{} {}", names.get(usize::from(k.0)).map_or("?", |n| n), k.1), x));
                }
            }
        }
    }
    found.sort_by_key(|x| std::cmp::Reverse(x.0));
    let games: BTreeSet<_> = found.iter().map(|x| &x.1).collect();
    let past = found.iter().filter(|x| x.3.died).count();
    println!("{files} games, {runs} times held; for 4 s or longer: {} in {} games, {past} of them past a death, {own} over the own champion; {} s in all; {lengths:?}", found.len(), games.len(), found.iter().map(|x| x.0 / 1000).sum::<Ms>());
    for (long, game, who, x) in found.iter().take(40) {
        println!(
            "{game} {}:{:02} for {} s, walks {:.0}: {who}{}",
            x.from / 60_000,
            x.from / 1000 % 60,
            long / 1000,
            x.way,
            if x.died { ", past a death" } else { "" }
        );
    }
}
