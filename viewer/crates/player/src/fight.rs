//! Who wins the fight if it began now, in words. Worked out beforehand (`format::Fights`), from what the player's team knew.
use crate::Replay;
use ovr_format::*;

/// Of `Fight::lead`: from here on the balance is all the way to one side (4 times as fast).
const MOST: f64 = 140.;
/// Of `Fight::kill`: not in time.
const NEVER: u16 = 300;

impl Replay {
    /// None: nobody is near enough to fight. Err: there is nothing for this player at any time, and why.
    pub fn fight(&self, me: Option<u8>, t: Ms) -> Result<Option<&Fight>, String> {
        let Some(f) = self.fights() else { return Err("This file does not have it".into()) };
        if f.me != me || me.is_none() {
            let whose = f.me.filter(|_| f.why_not.is_empty()).and_then(|p| self.meta()?.players.get(usize::from(p)));
            return Err(whose.map_or("Only worked out for the player of the replay".into(), |p| format!("Only worked out for {}", p.name)));
        }
        if !f.why_not.is_empty() {
            return Err(f.why_not.clone());
        }
        Ok(f.list[..f.list.partition_point(|x| x.t <= t)].last().filter(|x| t < x.t1))
    }
}

pub fn title(s: Says) -> &'static str {
    match s {
        Says::Winning => "Go in now: winning",
        Says::Ahead => "Go in now: slightly winning",
        Says::Even => "Go in now: even",
        Says::Behind => "Go in now: slightly losing",
        Says::Losing => "Go in now: losing",
    }
}
pub fn times(f: &Fight) -> String {
    let s = |x: u16| if x >= NEVER { "30+ s".into() } else { format!("{:.1} s", f64::from(x) / 10.) };
    format!("You kill in {}, they kill in {}", s(f.kill), s(f.die))
}
/// -1 (they are 4 times as fast) to 1.
pub fn balance(f: &Fight) -> f64 {
    (f64::from(f.lead) / MOST).clamp(-1., 1.)
}
/// What decides it most.
/// The word goes by the last moments, the times by this one: one side twice as fast now, but not for long enough to say so.
fn turning(f: &Fight) -> bool {
    let (a, b) = (f.kill.min(300), f.die.min(300));
    a.max(b) >= 2 * a.min(b) && a != b
}
pub fn reason(f: &Fight, t: Ms) -> String {
    let [us, them] = [0, 1].map(|i| f.sides[i].len());
    match f.back {
        Some(b) => format!("{}, {} s", f.why, b.saturating_sub(t).div_ceil(1000).max(1)),
        None if f.why.contains(" against ") => format!("{} have more people, {us} against {them}", if us > them { "You" } else { "They" }),
        None if !f.why.is_empty() => f.why.clone(),
        None => match f.says {
            Says::Winning => "Stronger overall",
            Says::Losing => "They are stronger overall",
            Says::Ahead => "A little stronger overall",
            Says::Behind => "They are a little stronger overall",
            Says::Even if turning(f) => "Just changed, too early to call",
            Says::Even => "Too close to call",
        }
        .into(),
    }
}
/// What the numbers leave out or take for granted. `name`: of a player.
pub fn notes(f: &Fight, name: &dyn Fn(u8) -> String) -> Vec<String> {
    let all = |who: &[u8]| who.iter().map(|p| name(*p)).collect::<Vec<_>>().join(", ");
    let mut out = vec![];
    if !f.unseen.is_empty() {
        out.push(format!("As last seen: {}", all(&f.unseen)));
    }
    if !f.gone.is_empty() {
        out.push(format!("Not seen, not counted: {}", all(&f.gone)));
    }
    if let Some(own) = f.turret {
        out.push(format!("{} turret not counted", if own { "Your" } else { "Their" }));
    }
    out
}
/// How an ability or summoner spell is written, and whether it is ready.
pub fn tool(x: &(Tool, Up), t: Ms) -> (String, bool) {
    let name = match x.0 {
        Tool::Q => "Q",
        Tool::W => "W",
        Tool::E => "E",
        Tool::R => "R",
        Tool::Ignite => "Ignite",
        Tool::Heal => "Heal",
        Tool::Barrier => "Barrier",
        Tool::Exhaust => "Exhaust",
        Tool::Cleanse => "Cleanse",
        Tool::Flash => "Flash",
    };
    match x.1 {
        Up::Ready => (name.into(), true),
        Up::Back(b) if b <= t => (name.into(), true),
        Up::Back(b) => (format!("{name} {}", (b - t).div_ceil(1000)), false),
        Up::NoMana => (format!("{name} mana"), false),
    }
}
/// The damage a fighter does, or why none.
pub fn damage(x: &Fighter) -> String {
    match x.does {
        Does::Late if x.damage == 0 => "too far".into(),
        Does::Leaves => "leaves".into(),
        _ => x.damage.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(t: Ms, t1: Ms) -> Fight {
        let side = |p| vec![Fighter { player: p, hp: 600, hp_max: 800, damage: 450, does: Does::Fights, ready: vec![] }];
        Fight {
            t,
            t1,
            says: Says::Ahead,
            lead: 40,
            kill: 42,
            die: 300,
            falls: [Some(8), None],
            why: String::new(),
            back: None,
            turret: None,
            sides: [side(3), side(8)],
            unseen: vec![],
            gone: vec![],
        }
    }
    fn game(f: Option<Fights>) -> Replay {
        let players = (0..10).map(|i| Player { name: format!("P{i}"), ..Default::default() }).collect();
        let b = write(&Meta { end: 60_000, players, ..Default::default() }, &Tables::default(), None, None, &[]);
        let mut r = Replay::default();
        r.push(&f.map_or(b.clone(), |f| with_fights(b, &f))).unwrap();
        r
    }

    #[test]
    fn by_time_alone() {
        let r = game(Some(Fights { me: Some(3), why_not: String::new(), list: vec![one(1000, 2000), one(5000, 5250)] }));
        let at = |t| r.fight(Some(3), t).unwrap().map(|f| f.t);
        assert_eq!([999, 1000, 1999, 2000, 5100, 5250].map(at), [None, Some(1000), Some(1000), None, Some(5000), None]);
    }
    #[test]
    fn says_why_there_is_nothing() {
        let made = || Fights { me: Some(3), why_not: String::new(), list: vec![one(1000, 2000)] };
        assert_eq!(game(Some(made())).fight(Some(4), 1500), Err("Only worked out for P3".into()));
        assert!(game(Some(made())).fight(None, 1500).is_err());
        assert!(game(None).fight(Some(3), 1500).is_err());
        let none = Fights { me: Some(3), why_not: "no".into(), list: vec![] };
        assert_eq!(game(Some(none.clone())).fight(Some(3), 0), Err("no".into()));
        assert_eq!(game(Some(none)).fight(Some(4), 0), Err("Only worked out for the player of the replay".into()));
    }
    #[test]
    fn in_words() {
        let mut f = one(1000, 2000);
        assert_eq!(times(&f), "You kill in 4.2 s, they kill in 30+ s");
        assert_eq!(reason(&f, 1000), "A little stronger overall");
        f.says = Says::Even;
        assert_eq!(reason(&f, 1000), "Just changed, too early to call");
        f.die = 60;
        assert_eq!(reason(&f, 1000), "Too close to call");
        (f.why, f.back) = ("Their E is down".into(), Some(4500));
        assert_eq!(reason(&f, 1000), "Their E is down, 4 s");
        (f.why, f.back) = ("2 against 1".into(), None);
        f.sides[0].push(f.sides[0][0].clone());
        assert_eq!(reason(&f, 1000), "You have more people, 2 against 1");
        assert_eq!((balance(&f) * 100.).round(), 29.);
        f.lead = -500;
        assert_eq!(balance(&f), -1.);
        (f.unseen, f.gone, f.turret) = (vec![8], vec![9, 6], Some(false));
        assert_eq!(notes(&f, &|p| format!("P{p}")), ["As last seen: P8", "Not seen, not counted: P9, P6", "Their turret not counted"]);
    }
    #[test]
    fn what_is_ready() {
        let at = |up| tool(&(Tool::R, up), 10_000);
        assert_eq!(at(Up::Ready), ("R".into(), true));
        assert_eq!(at(Up::Back(9000)), ("R".into(), true));
        assert_eq!(at(Up::Back(12_300)), ("R 3".into(), false));
        assert_eq!(at(Up::NoMana), ("R mana".into(), false));
    }
}
