//! Stretches in which the viewer has nothing for the own player: dead, and which objectives come back without a time told.
//! cargo run --release -p ovr-player --example gaps -- GAME.ovr ...
//! `one` looks at one game and `Sum` adds them up: ovr-checks (private) asks all its checks of a game that is loaded once.
use ovr_player::Replay;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Sum {
    dead: u32,
    deaths: usize,
    played: u32,
    games: usize,
    camps: BTreeMap<String, [u32; 3]>,
    out: String,
}
pub fn one(r: &Replay) -> Sum {
    let mut n = Sum::default();
    n.games += 1;
    n.played += r.end() / 1000;
    if let Some(p) = r.meta().and_then(|m| m.pov).zip(r.tables()).and_then(|(me, t)| t.players.get(usize::from(me))) {
        n.deaths += p.dead.len();
        n.dead += p.dead.iter().map(|d| (d.1.unwrap_or(r.end()) - d.0) / 1000).sum::<u32>();
    }
    for c in r
        .shown()
        .map_or(&[][..], |s| &s.camps)
        .iter()
        .filter(|c| c.name.starts_with("dragon") || ["baron", "herald", "grubs", "elder"].contains(&c.name.as_str()))
    {
        let x = n.camps.entry(c.name.split('_').next().unwrap_or("").to_string()).or_default();
        x[0] += 1;
        x[1] += u32::from(c.cleared.is_some());
        x[2] += u32::from(c.cleared.is_some() && c.next.is_none());
        if c.name == "baron" && c.next.is_none() && c.cleared.is_some() {
            let up = c.cleared.unwrap_or(0) / 1000;
            n.out += &format!(
                "{}: Baron killed at {}:{:02}, no time for the next; {} s left to play\n",
                r.meta().map_or("", |m| &m.game),
                up / 60,
                up % 60,
                r.end() / 1000 - up
            );
        }
    }
    n
}
impl Sum {
    pub fn add(&mut self, o: Sum) {
        (self.dead, self.deaths, self.played, self.games) = (self.dead + o.dead, self.deaths + o.deaths, self.played + o.played, self.games + o.games);
        for (k, v) in o.camps {
            self.camps.entry(k).or_default().iter_mut().zip(v).for_each(|(a, b)| *a += b);
        }
        self.out += &o.out;
    }
    pub fn tell(&self) -> (String, bool) {
        let Sum { dead, deaths, played, games, camps, out } = self;
        let all = format!("{games} games, {} min played, the own player dead for {} min in {deaths} deaths\n", played / 60, dead / 60);
        let each = camps.iter().map(|(k, [all, cleared, silent])| format!("{k}: {all}, killed {cleared}, of these without a time for the next {silent}\n"));
        (format!("{out}{all}{}", each.collect::<String>()), true)
    }
}
fn main() {
    let mut all = Sum::default();
    for file in std::env::args().skip(1) {
        let mut r = Replay::default();
        if r.push(&std::fs::read(&file).expect(&file)).is_ok() {
            all.add(one(&r));
        }
    }
    print!("{}", all.tell().0);
}
