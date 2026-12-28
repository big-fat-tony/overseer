//! Everything a reader is told, in the order of the clock, for whoever is followed: what to do now, notes, words and rings on the ground, skill shots, last hits,
//! fights, what happened. To read a whole game, or to count over many.
//! cargo run --release -p ovr-player --example story -- GAME.ovr [-f 0-9] ... ; one line each: game, whom it is for, seconds, until, what, words
//! `one` looks at one game and `Sum` adds them up: ovr-checks (private) asks all its checks of a game that is loaded once.
use ovr_player::{fight, format::*, Replay};

/// The lines of all games.
#[derive(Default)]
pub struct Sum(String);
impl Sum {
    pub fn add(&mut self, o: Sum) {
        self.0 += &o.0;
    }
    pub fn tell(&self) -> (String, bool) {
        (self.0.clone(), true)
    }
}
fn main() {
    let (mut files, mut follow) = (vec![], None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-f" => follow = args.next().and_then(|x| x.parse::<u8>().ok()),
            _ => files.push(a),
        }
    }
    for file in files {
        let mut r = Replay::default();
        if let Err(e) = r.push(&std::fs::read(&file).expect(&file)) {
            eprintln!("{file}: {e}");
            continue;
        }
        print!("{}", one(&r, follow).0);
    }
}
pub fn one(r: &Replay, follow: Option<u8>) -> Sum {
    let mut text = String::new();
    let Some(m) = r.meta() else { return Sum(text) };
    let Some(me) = follow.or(m.pov) else { return Sum(text) };
    let name = |p: u8| m.players.get(p as usize).map_or("?".into(), |p| p.name.clone());
    let mut out: Vec<(Ms, Ms, &str, String)> = vec![];
    let one = |s: &str| s.replace(['\n', '\t'], " / ");
    out.push((
        0,
        m.end,
        "game",
        format!("{}, winner {:?}, patch {}, {}", name(me), m.winner, m.patch, m.players.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")),
    ));
    for x in &m.missing {
        out.push((0, 0, "missing", format!("{}: {}", x.what, x.why)));
    }
    let c = r.coach(follow);
    for a in &c.plan {
        let next = a.next.as_ref().map_or(String::new(), |n| format!("{} {}", n.0 / 1000, n.1));
        out.push((a.t, a.t1, "plan", one(&format!("{} | {} | {next} | {}", a.now, a.why, a.did.as_deref().unwrap_or("")))));
    }
    for x in &c.moments {
        out.push((x.t, x.t1, "note", one(&format!("{} {:?} | {} | {} | {}", x.tool, x.mark, x.name, x.detail, x.ask.as_deref().unwrap_or("")))));
    }
    for d in &c.draws {
        let (kind, at) = match d.shape {
            Shape::Ring { at, r } => ("ring", format!("{at:?} {r}")),
            Shape::Line { from, to, half } => ("line", format!("{from:?} {to:?} {half}")),
            Shape::Say => ("say", String::new()),
        };
        out.push((d.t, d.t1, kind, one(&format!("{:?} {} {at}", d.tone, d.text))));
    }
    if let Some(h) = r.made(me) {
        for d in &h.dodge {
            out.push((d.t, d.t1, "dodge", one(&format!("{:?} | {} {:?} | {}", d.way, d.by.map_or("?".into(), name), d.slot, d.detail))));
        }
        for g in &h.farm.gone {
            out.push((g.t, g.t, "minion", one(&format!("{:?} | {} | {:?}", g.mark, g.why, g.late))));
        }
    }
    for e in r.tables().map_or(&[][..], |t| &t.events) {
        out.push((e.t, e.t, "event", format!("{:?} at {:?}", e.what, e.at)));
    }
    let mut last = String::new();
    for t in (0..m.end).step_by(500) {
        let Ok(Some(f)) = r.steady_fight(Some(me), t) else { continue };
        let words = format!("{} | {} | {}", fight::title(f), fight::times(f, Some(me), &name).join(", "), fight::reason(f, t));
        if words != last {
            out.push((t, t, "fight", one(&words)));
            last = words;
        }
    }
    for t in (0..m.end).step_by(30_000) {
        let gold = |of: std::ops::Range<u8>| of.filter_map(|p| r.score(p, t).gold).sum::<i32>();
        let s = r.score(me, t);
        let at = r.champions(f64::from(t)).iter().find(|c| c.player == me).map(|c| (c.at.map(|v| v as i32), c.hp, c.hp_max, c.dead));
        out.push((t, t, "score", format!("{} cs {} gold {:?} level {:?}, blue {} red {}, at {at:?}", s.kda(), s.cs, s.gold, s.level, gold(0..5), gold(5..10))));
    }
    out.sort_by_key(|x| x.0);
    for (t, t1, kind, words) in out {
        text += &format!("{}\t{me}\t{:.1}\t{:.1}\t{kind}\t{words}\n", m.game, f64::from(t) / 1000., f64::from(t1) / 1000.);
    }
    Sum(text)
}
