//! Who wins the fight if it began now, in words. Worked out beforehand (`format::Fights`), from what the player's team knew.
use crate::Replay;
use ovr_format::*;

/// Of `Fight::lead`: from here on the balance is all the way to one side (4 times as fast).
const MOST: f64 = 140.;
/// Of `Fight::kill`: not at all.
const NEVER: u16 = 1200;
/// Of a line of the card; the lines get lower once they are higher than this together, but no lower than that.
const ROW: f64 = 15.;
const ROWS: f64 = 120.;
const LOWEST: f64 = 12.;
/// All ten and a note.
const MOST_LINES: usize = 11;

/// `format::Rest` by player.
#[derive(Default)]
pub(crate) struct Others(Vec<(Fights, Vec<Span>)>);
impl From<Rest> for Others {
    fn from(r: Rest) -> Others {
        let mut all: Vec<_> = r.of.iter().map(|p| (Fights { me: Some(*p), ..Default::default() }, vec![])).collect();
        let of = |p: u8| r.of.iter().position(|x| *x == p);
        for (p, f) in r.cards {
            of(p).into_iter().for_each(|i| all[i].0.list.push(f.clone()));
        }
        for (p, s) in r.strips {
            of(p).into_iter().for_each(|i| all[i].1.push(s.clone()));
        }
        Others(all)
    }
}
impl Others {
    fn of(&self, p: u8) -> Option<&(Fights, Vec<Span>)> {
        self.0.iter().find(|x| x.0.me == Some(p))
    }
    pub(crate) fn spans(&self, p: u8) -> &[Span] {
        self.of(p).map_or(&[], |x| &x.1)
    }
}

impl Replay {
    fn dead_of(&self, f: &Fight, t: Ms) -> bool {
        self.champions(f64::from(t)).iter().any(|c| c.dead && f.sides.iter().flatten().any(|x| x.player == c.player))
    }
    /// Of the file's own player, else of the others.
    fn fights_of(&self, me: Option<u8>) -> Option<&Fights> {
        self.fights().filter(|f| f.me == me).or_else(|| self.rest.of(me?).map(|x| &x.0)).or(self.fights())
    }
    /// None: nobody is near enough to fight. Err: there is nothing for this player at any time, and why.
    pub fn fight(&self, me: Option<u8>, t: Ms) -> Result<Option<&Fight>, String> {
        let Some(f) = self.fights_of(me) else { return Err("This file does not have it".into()) };
        if f.me != me || me.is_none() {
            let whose = f.me.filter(|_| f.why_not.is_empty()).and_then(|p| self.meta()?.players.get(usize::from(p)));
            return Err(whose.map_or("Only worked out for the player of the replay".into(), |p| format!("Only worked out for {}", p.name)));
        }
        if !f.why_not.is_empty() {
            return Err(f.why_not.clone());
        }
        Ok(f.list[..f.list.partition_point(|x| x.t <= t)].last().filter(|x| t < x.t1))
    }
    /// The same, but what only flickers is not shown: while it changes, the last answer that held stays for a moment, with its own numbers. Not if
    /// somebody came or went. It stays as long when nothing can happen any more, unless one of them is dead.
    pub fn steady_fight(&self, me: Option<u8>, t: Ms) -> Result<Option<&Fight>, String> {
        let Some(now) = self.fight(me, t)?.filter(|f| changing(f) || f.why == APART) else { return self.fight(me, t) };
        let who = |f: &Fight| [0, 1].map(|i| f.sides[i].iter().map(|x| x.player).collect::<Vec<_>>());
        let list = self.fights_of(me).map_or(&[][..], |f| &f.list);
        let mut from = now;
        for f in list[..list.partition_point(|x| x.t < now.t)].iter().rev() {
            let others = if now.why == APART { self.dead_of(f, t) } else { who(f) != who(now) };
            if f.t1 != from.t || t - f.t1 >= STAYS || others {
                break;
            }
            if settled(f) {
                return Ok(Some(f));
            }
            from = f;
        }
        Ok(Some(now))
    }
}

/// The word goes by the last moments, the times by this one, so for a moment they can tell two stories. One side this many times as fast is not
/// even (the same limit as the word's, `KNOWN` in the coach's program), and less than that is no lead.
const EVEN: f64 = 1.7;
const LEAD: f64 = 1.25;
/// How long an answer stays while it changes: as long as the moments the word goes by.
const STAYS: Ms = 1500;
/// It has only just turned: the word and the times do not go together, so neither is shown.
pub fn changing(f: &Fight) -> bool {
    if f.why == APART {
        return false;
    }
    let faster = f64::from(f.die.max(1)) / f64::from(f.kill.max(1));
    match f.says {
        Says::Even => faster.max(1. / faster) > EVEN,
        Says::Winning | Says::Ahead => faster < LEAD,
        Says::Behind | Says::Losing => faster > 1. / LEAD,
    }
}
pub fn title(f: &Fight) -> &'static str {
    match f.says {
        _ if f.why == APART => APART,
        _ if changing(f) => "Changing",
        Says::Winning => "If you go in: winning",
        Says::Ahead => "If you go in: slightly winning",
        Says::Even => "If you go in: even",
        Says::Behind => "If you go in: slightly losing",
        Says::Losing => "If you go in: losing",
    }
}
/// Who dies first on each side, and when. `me` in "you" only if they have a part in it.
pub fn times(f: &Fight, me: Option<u8>, name: &dyn Fn(u8) -> String) -> [String; 2] {
    if f.why == APART {
        return ["No fight from here".into(), String::new()];
    }
    if changing(f) {
        return ["Too early to say who wins".into(), String::new()];
    }
    let says = |who: &str, one: bool, after: u16, falls: Option<u8>| {
        let s = if one { "s" } else { "" };
        match falls {
            Some(p) => format!("{who} kill{s} {} in {:.1} s", if me == Some(p) { "you".into() } else { name(p) }, f64::from(after) / 10.),
            None if after >= NEVER => format!("{who} kill{s} nobody"),
            // (dead before that, or at the pace of the first 15 s)
            None => format!("{who} need{s} {:.1} s for a kill", f64::from(after) / 10.),
        }
    };
    let part = f.sides[0].len() == 1 || f.sides[0].iter().any(|x| Some(x.player) == me && x.does == Does::Fights && x.damage > 0);
    [says(if part { "You" } else { "Your team" }, !part, f.kill, f.falls[0]), says("They", false, f.die, f.falls[1])]
}
/// -1 (they are 4 times as fast) to 1.
pub fn balance(f: &Fight) -> f64 {
    (f64::from(f.lead) / MOST).clamp(-1., 1.)
}
/// There is a word and times to show.
pub fn settled(f: &Fight) -> bool {
    f.why != APART && !changing(f)
}
/// What decides it most; empty while there is no answer.
pub fn reason(f: &Fight, t: Ms) -> String {
    if !settled(f) {
        return String::new();
    }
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
/// How high a line is with so many players, and the notes that go under them. Everybody has a line: with many the lines get lower. Notes that
/// have no line of their own share the last one.
pub fn lines(players: usize, mut notes: Vec<String>) -> (f64, Vec<String>) {
    let room = MOST_LINES.saturating_sub(players).max(1);
    if notes.len() > room {
        let rest = notes.split_off(room - 1).join(". ");
        notes.push(rest);
    }
    let all = (players + notes.len()).max(1) as f64;
    ((ROWS / all).clamp(LOWEST, ROW), notes)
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
    fn stays_a_moment_when_nobody_is_in_reach() {
        let far = |t, t1| Fight { why: APART.into(), sides: [vec![], vec![]], ..one(t, t1) };
        let r = game(Some(Fights { me: Some(3), why_not: String::new(), list: vec![one(1000, 2000), far(2000, 2250), one(2250, 3000), far(3000, 9000)] }));
        let at = |t| r.steady_fight(Some(3), t).unwrap().map(|f| f.t);
        assert_eq!([2100, 2300, 4499, 4500, 8999, 9000].map(at), [Some(1000), Some(2250), Some(2250), Some(3000), Some(3000), None]);
    }
    #[test]
    fn everybody_has_their_own() {
        let players = (0..10).map(|i| Player { name: format!("P{i}"), ..Default::default() }).collect();
        let b = write(&Meta { end: 60_000, players, ..Default::default() }, &Tables::default(), None, None, &[]);
        let b = with_fights(b, &Fights { me: Some(3), why_not: String::new(), list: vec![one(1000, 2000)] });
        let go = Span { t: 95_000, t1: 99_000, kind: "go in".into(), mark: Mark::Good, words: String::new(), detail: "why".into() };
        let turns = Fight { says: Says::Losing, ..one(5000, 5250) };
        let mut r = Replay::default();
        r.push(&with_rest(b, &Rest { of: vec![4, 1], cards: vec![(1, one(1500, 2500)), (4, one(4000, 5000)), (4, turns)], strips: vec![(4, go)] })).unwrap();
        let at = |p, t| r.fight(Some(p), t).map(|f| f.map(|f| f.t));
        assert_eq!([at(3, 1500), at(1, 1500), at(4, 1500), at(4, 4500)], [Ok(Some(1000)), Ok(Some(1500)), Ok(None), Ok(Some(4000))]);
        assert_eq!(r.steady_fight(Some(4), 5100).unwrap().map(|f| f.t), Some(4000), "goes by their own list");
        assert_eq!(at(5, 1500), Err("Only worked out for P3".into()));
        assert_eq!((r.stretches(4).len(), r.stretches(1).len(), r.stretches(3).len()), (1, 0, 0));
        let until = |t| r.stretches_until(4, t).first().map(|s| (s.t1, s.mark));
        let going = |t: Ms| Some((t + 1, Mark::None));
        assert_eq!([97_999, 98_000, 99_999, 100_000, 101_000].map(until), [None, going(98_000), going(99_999), Some((99_000, Mark::None)), Some((99_000, Mark::Good))]);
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
        assert_eq!(reason(&f, 1000), "A little stronger overall");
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
    fn the_word_and_the_times_go_together() {
        let mut f = one(1000, 2000);
        let says = |f: &Fight| (title(f), times(f, Some(3), &|p| format!("P{p}")));
        let two = |a: &str, b: &str| [a.to_string(), b.to_string()];
        assert_eq!(says(&f), ("If you go in: slightly winning", two("You kill P8 in 4.2 s", "They need 30.0 s for a kill")));
        // even, but one side is twice as fast by now
        f.says = Says::Even;
        assert_eq!(says(&f), ("Changing", two("Too early to say who wins", "")));
        assert_eq!(reason(&f, 1000), "");
        (f.die, f.falls[1]) = (60, Some(3));
        assert_eq!(says(&f), ("If you go in: even", two("You kill P8 in 4.2 s", "They kill you in 6.0 s")));
        f.says = Says::Losing;
        assert!(changing(&f));
        (f.kill, f.falls[0]) = (1200, None);
        assert_eq!(says(&f).1[0], "You kill nobody");
        // others do it
        f.sides[0].push(Fighter { player: 4, ..f.sides[0][0].clone() });
        f.sides[0][0].does = Does::Late;
        (f.kill, f.falls) = (110, [Some(9), Some(4)]);
        assert_eq!(says(&f).1, two("Your team kills P9 in 11.0 s", "They kill P4 in 6.0 s"));
    }
    #[test]
    fn a_short_change_is_not_shown() {
        let turns = |t, t1| Fight { says: Says::Losing, ..one(t, t1) };
        let mut other = turns(5000, 6000);
        other.sides[1][0].player = 7;
        let list = vec![one(1000, 2000), turns(2000, 2250), turns(2250, 4000), one(4000, 5000), other];
        let r = game(Some(Fights { me: Some(3), why_not: String::new(), list }));
        let at = |t| r.steady_fight(Some(3), t).unwrap().map(|f| f.t);
        assert_eq!([1500, 2100, 3499, 3500, 4100, 5100, 6000].map(at), [Some(1000), Some(1000), Some(1000), Some(2250), Some(4000), Some(5000), None]);
    }
    #[test]
    fn no_word_on_going_in_without_anybody_in_reach() {
        let f = Fight { why: APART.into(), says: Says::Even, ..one(1000, 2000) };
        assert_eq!((title(&f), times(&f, Some(3), &|p| p.to_string())), (APART, ["No fight from here".to_string(), String::new()]));
        assert!(!settled(&f) && !changing(&f) && reason(&f, 1000).is_empty());
    }
    #[test]
    fn nobody_is_left_out() {
        let notes = |n: usize| (0..n).map(|i| format!("n{i}")).collect::<Vec<_>>();
        assert_eq!(lines(4, notes(2)), (15., notes(2)));
        assert_eq!(lines(8, notes(2)), (12., notes(2)));
        assert_eq!(lines(10, notes(0)), (12., vec![]));
        assert_eq!(lines(10, notes(3)), (12., vec!["n0. n1. n2".to_string()]));
        assert_eq!(lines(9, notes(3)).1, ["n0", "n1. n2"]);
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
