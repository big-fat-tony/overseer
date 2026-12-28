//! Stretches in which the viewer has nothing for the own player: dead, and which objectives come back without a time told.
//! cargo run --release -p ovr-player --example gaps -- GAME.ovr ...
use ovr_player::Replay;
use std::collections::BTreeMap;

fn main() {
    let (mut dead, mut deaths, mut played, mut games) = (0, 0, 0, 0);
    let mut camps: BTreeMap<String, [u32; 3]> = BTreeMap::new();
    for file in std::env::args().skip(1) {
        let mut r = Replay::default();
        if r.push(&std::fs::read(&file).expect(&file)).is_err() {
            continue;
        }
        games += 1;
        played += r.end() / 1000;
        if let Some(p) = r.meta().and_then(|m| m.pov).zip(r.tables()).and_then(|(me, t)| t.players.get(usize::from(me))) {
            deaths += p.dead.len();
            dead += p.dead.iter().map(|d| (d.1.unwrap_or(r.end()) - d.0) / 1000).sum::<u32>();
        }
        for c in r
            .shown()
            .map_or(&[][..], |s| &s.camps)
            .iter()
            .filter(|c| c.name.starts_with("dragon") || ["baron", "herald", "grubs", "elder"].contains(&c.name.as_str()))
        {
            let x = camps.entry(c.name.split('_').next().unwrap_or("").to_string()).or_default();
            x[0] += 1;
            x[1] += u32::from(c.cleared.is_some());
            x[2] += u32::from(c.cleared.is_some() && c.next.is_none());
            if c.name == "baron" && c.next.is_none() && c.cleared.is_some() {
                let up = c.cleared.unwrap_or(0) / 1000;
                println!(
                    "{}: Baron killed at {}:{:02}, no time for the next; {} s left to play",
                    r.meta().map_or("", |m| &m.game),
                    up / 60,
                    up % 60,
                    r.end() / 1000 - up
                );
            }
        }
    }
    println!("{games} games, {} min played, the own player dead for {} min in {deaths} deaths", played / 60, dead / 60);
    for (k, [all, cleared, silent]) in camps {
        println!("{k}: {all}, killed {cleared}, of these without a time for the next {silent}");
    }
}
