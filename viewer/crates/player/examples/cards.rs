//! Whether what the coach's card says is still true while it stands there: seconds in which it is not, and the longest of them.
//! cargo run --release -p ovr-player --example cards -- GAME.ovr ... [-f 0-9]
//! `one` looks at one game and `Sum` adds them up: ovr-checks (private) asks all its checks of a game that is loaded once.
use ovr_player::{format::*, Replay};
use std::collections::BTreeMap;

const STEP: Ms = 500;
/// How many steps, in which games, and each stretch: steps, game, when, words.
type Wrong = (u32, Vec<String>, Vec<(u32, String, Ms, String)>);

#[derive(Default)]
pub struct Sum {
    /// What is wrong.
    all: BTreeMap<&'static str, Wrong>,
    steps: u32,
    said: BTreeMap<&'static str, u32>,
}
pub fn one(r: &Replay, follow: Option<u8>) -> Sum {
    let mut n = Sum::default();
    let Some(me) = follow.or(r.meta().and_then(|m| m.pov)) else { return n };
    let game = r.meta().map_or(String::new(), |m| m.game.clone());
    let mut run: BTreeMap<&str, (u32, Ms, String)> = BTreeMap::new();
    for t in (0..r.end()).step_by(STEP as usize) {
        let now = r.advice(follow, t).map(|a| (a.now.clone(), a.why.clone()));
        let wrong = now.as_ref().map_or(vec![], |(now, why)| {
            n.steps += 1;
            look(r, me, t, now, why, &mut n.said)
        });
        for w in &wrong {
            let x = n.all.entry(w).or_default();
            x.0 += 1;
            if !x.1.contains(&game) {
                x.1.push(game.clone());
            }
            let words = now.as_ref().map_or(String::new(), |x| format!("{} | {}", x.0, x.1));
            run.entry(w).or_insert((0, t, words)).0 += 1;
        }
        let over: Vec<_> = run.keys().copied().filter(|k| !wrong.contains(k)).collect();
        for k in over {
            if let Some((long, from, words)) = run.remove(k) {
                n.all.entry(k).or_default().2.push((long, game.clone(), from, words));
            }
        }
    }
    n
}
impl Sum {
    pub fn add(&mut self, o: Sum) {
        self.steps += o.steps;
        for (k, (n, games, runs)) in o.all {
            let x = self.all.entry(k).or_default();
            x.0 += n;
            x.1.extend(games);
            x.2.extend(runs);
        }
        o.said.into_iter().for_each(|(k, n)| *self.said.entry(k).or_insert(0) += n);
    }
    pub fn tell(&self) -> (String, bool) {
        let Sum { all, steps, said } = self;
        let mut out = format!("{} s with a card\n", steps * STEP / 1000);
        for (k, n) in said {
            out += &format!("said for {} s: {k}\n", n * STEP / 1000);
        }
        for (k, (n, games, runs)) in all {
            let mut runs: Vec<_> = runs.iter().collect();
            runs.sort_by_key(|r| std::cmp::Reverse(r.0));
            out += &format!("{} s in {} games, {} stretches: {k}\n", n * STEP / 1000, games.len(), runs.len());
            for (n, game, t, words) in runs.iter().take(8) {
                out += &format!("    {game} {}:{:02} for {:.1} s: {words}\n", t / 60_000, t / 1000 % 60, f64::from(n * STEP) / 1000.);
            }
        }
        (out, true)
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
    let mut all = Sum::default();
    for file in files {
        let mut r = Replay::default();
        if r.push(&std::fs::read(&file).expect(&file)).is_ok() {
            all.add(one(&r, follow));
        }
    }
    print!("{}", all.tell().0);
}
fn look(r: &Replay, me: u8, t: Ms, now: &str, why: &str, said: &mut BTreeMap<&'static str, u32>) -> Vec<&'static str> {
    let mut out = vec![];
    let all = r.champions(f64::from(t));
    let Some(m) = all.iter().find(|c| c.player == me) else { return out };
    let mut say = |k| *said.entry(k).or_insert(0) += 1;
    let foes = if me < 5 { 5..10u8 } else { 0..5 };
    let far = |a: [f64; 2]| (a[0] - m.at[0]).hypot(a[1] - m.at[1]);
    let team = if me < 5 { Team::Blue } else { Team::Red };
    let near = |d: f64| all.iter().filter(|c| foes.contains(&c.player) && !c.dead && r.seen_by(Some(team), c, t) && far(c.at) < d).count();
    let named = |s: &str| r.meta().and_then(|m| m.players.iter().enumerate().position(|(i, p)| s.contains(&p.name) && foes.contains(&(i as u8))));
    let share = m.hp.zip(m.hp_max).map(|(h, f)| 100. * f64::from(h) / f64::from(f.max(1)));
    if m.dead && !now.starts_with("You are dead") {
        out.push("a word for one who is dead");
    }
    if let Some(n) =
        why.split("You are at ").nth(1).or(why.split("(").nth(1).filter(|x| x.contains("health"))).and_then(|x| x.split('%').next()?.parse::<f64>().ok())
    {
        say("a share of health");
        if share.is_some_and(|s| (s - n).abs() >= 8.) {
            out.push("health 8 points or more beside what it says");
        }
    }
    // (words without a number, as they are now)
    if let Some(n) = [("under half health", 50.), ("under 30% health", 30.)].iter().find(|x| why.ends_with(x.0)).map(|x| x.1) {
        say("under half or under 30 % of health");
        if share.is_some_and(|s| s > n + 2.) {
            out.push("not under the health it says");
        }
    }
    if why.ends_with(" is up") || why.ends_with("is almost back") {
        say("a key spell is up");
        if named(why).is_some_and(|p| all.iter().any(|c| usize::from(c.player) == p && c.dead)) {
            out.push("a key spell is up, of one who is dead");
        }
    }
    if ["was just seen coming", "is coming your way"].iter().any(|x| why.ends_with(x)) {
        say("their jungler was just seen coming");
        if let Some(c) = named(why).and_then(|p| all.iter().find(|c| usize::from(c.player) == p)) {
            if c.dead {
                out.push("their jungler was seen coming, and is dead");
            } else {
                let (now, before) = (far(c.at), r.place_of(u32::from(c.player), f64::from(t.saturating_sub(1500))));
                if now > 4500. {
                    out.push("their jungler was seen coming, and is more than 4500 away");
                } else if before.is_some_and(|b| far(b) + 250. < now) {
                    out.push("their jungler was seen coming, and walks away");
                }
            }
        }
    }
    if now.starts_with("Stay behind your minions") {
        say("stay behind your minions");
        // (the last two of a team are its marksman and its support)
        if foes.clone().skip(3).all(|p| all.iter().any(|c| c.player == p && c.dead)) {
            out.push("stay behind your minions, both of them dead");
        } else if near(2500.) == 0 {
            out.push("stay behind your minions, nobody in sight within 2500");
        }
        let minions = r
            .units(f64::from(t))
            .filter(|u| ovr_player::farm::is_lane_minion(u.unit.kind) && u.unit.team == team && u.hp.is_none_or(|h| h > 0) && far(u.at) < 1500.)
            .count();
        if minions == 0 {
            out.push("stay behind your minions, none of them within 1500");
        }
    }
    if now.starts_with("Keep your distance") {
        say("keep your distance");
        if near(2500.) == 0 {
            out.push("keep your distance, nobody in sight within 2500");
        }
    }
    if now.starts_with("Go back to lane") {
        say("go back to lane");
        let monster = r.units(f64::from(t)).find(|u| {
            matches!(u.unit.kind, UnitKind::Dragon | UnitKind::Grub | UnitKind::Herald | UnitKind::Baron) && u.hp.is_none_or(|h| h > 0) && far(u.at) < 1500.
        });
        let friends = |at: [f64; 2]| {
            all.iter().filter(|c| (c.player < 5) == (me < 5) && c.player != me && !c.dead && (c.at[0] - at[0]).hypot(c.at[1] - at[1]) < 1000.).count()
        };
        if monster.is_some_and(|u| friends(u.at) > 0) {
            out.push("go back to lane, beside a dragon or the like with a teammate at it");
        }
    }
    if now.starts_with("Get out now") {
        say("get out now");
        if near(2000.) == 0 {
            out.push("get out now, nobody in sight within 2000");
        }
    }
    out
}
