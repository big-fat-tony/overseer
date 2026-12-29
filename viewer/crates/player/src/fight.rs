//! Who wins the fight if it began now, in words. Worked out beforehand (`format::Fights`), from what the player's team knew.
use crate::{ChampionNow, Replay};
use ovr_format::*;

/// Of `Fight::lead`: from here on the balance is all the way to one side (4 times as fast).
const MOST: f64 = 140.;
/// Of `Fight::kill`: not at all.
pub(crate) const NEVER: u16 = 1200;
/// How long a fight is followed: at most 15 s.
const FOLLOWED: u16 = 150;
/// Of a line of the card; the lines get lower once they are higher than this together, but no lower than that.
const ROW: f64 = 15.;
const ROWS: f64 = 120.;
const LOWEST: f64 = 12.;
/// Out of sight for less than this is not worth a word.
const BLINK: Ms = 1000;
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
    pub(crate) fn has(&self, p: u8) -> bool {
        self.of(p).is_some()
    }
    pub(crate) fn spans(&self, p: u8) -> &[Span] {
        self.of(p).map_or(&[], |x| &x.1)
    }
}

impl Replay {
    /// `steady_fight` as it is at this moment, not as of the last calculation: everybody's health as on their bar (of an enemy out of sight as last
    /// seen), who is in sight, and a reason that goes with the table. None as well for the moment in which one of them has just died.
    pub fn fight_card(&self, me: Option<u8>, t: Ms) -> Result<Option<Fight>, String> {
        if self.still { self.fight_now(me, t) } else { self.as_it_stands(self.steady_fight(me, t)?, me, t) }
    }
    /// The same, always of this very moment: for what is read line by line, beside the health bars and the advice.
    pub fn fight_now(&self, me: Option<u8>, t: Ms) -> Result<Option<Fight>, String> {
        let advice = self.advice(me, t).map_or("", |a| a.now.as_str());
        Ok(self.as_it_stands(self.fight(me, t)?, me, t)?.map(|f| of_its_times(f, advice)))
    }
    /// Whether it is paused.
    pub fn set_still(&mut self, on: bool) {
        self.still = on;
    }
    fn as_it_stands(&self, f: Option<&Fight>, me: Option<u8>, t: Ms) -> Result<Option<Fight>, String> {
        let Some(mut f) = f.cloned() else { return Ok(None) };
        if self.dead_of(&f, t) {
            return Ok(None);
        }
        let all = self.champions(f64::from(t));
        let ours = |p: u8| me.is_some_and(|me| (me < 5) == (p < 5));
        for x in f.sides.iter_mut().flatten() {
            let health = |c: &ChampionNow| Some((c.hp?.max(0) as u16, c.hp_max?.max(1) as u16));
            let now = all.iter().find(|c| c.player == x.player);
            let known = if ours(x.player) || now.is_some_and(|c| c.seen_by_enemy) {
                now.and_then(health)
            } else {
                // (a moment before they were gone, but never older than what the calculation knew)
                let last = self.last_sight(x.player, t).filter(|l| *l > f.t).map(|l| l - 1);
                last.and_then(|l| self.champions(f64::from(l)).iter().find(|c| c.player == x.player).and_then(health))
            };
            (x.hp, x.hp_max) = known.unwrap_or((x.hp, x.hp_max));
        }
        if f.why == APART {
            return Ok(Some(f));
        }
        let sees = |p: u8| all.iter().any(|c| c.player == p && c.seen_by_enemy);
        let away = |p: u8| !sees(p) && self.last_sight(p, t).is_none_or(|l| t.saturating_sub(l) >= BLINK);
        f.unseen = f.sides[1].iter().map(|x| x.player).filter(|p| away(*p)).collect();
        f.gone.retain(|p| !sees(*p) && all.iter().any(|c| c.player == *p && !c.dead));
        self.reason_as_in_the_table(&mut f, me, t);
        if let Some((who, _)) = f.why.strip_suffix(" %").and_then(|w| w.rsplit_once(" at ")) {
            let name = |p: u8| self.meta().and_then(|m| m.players.get(usize::from(p))).map_or("", |p| &p.name);
            let is = |x: &&Fighter| if who == "You are" { Some(x.player) == me } else { name(x.player) == who };
            if let Some(x) = f.sides.iter().flatten().find(is) {
                f.why = format!("{who} at {:.0} %", 100. * f64::from(x.hp) / f64::from(x.hp_max.max(1)));
            }
        }
        Ok(Some(f))
    }
    /// The reason is looked for once a second, the table is newer.
    fn reason_as_in_the_table(&self, f: &mut Fight, me: Option<u8>, t: Ms) {
        let name = |p: u8| self.meta().and_then(|m| m.players.get(usize::from(p))).map_or("", |p| &p.name);
        let of = |who: &str| f.sides.iter().flatten().find(|x| if ["You", "Your"].contains(&who) { Some(x.player) == me } else { name(x.player) == who });
        let who = f.why.split_once(" get").filter(|w| w.1.ends_with("there too late")).map(|w| w.0);
        match who.and_then(of).map(|x| x.does) {
            // (after the first of his side is dead, but not too late for a kill)
            Some(Does::Fights) => f.why = f.why.replace(" too late", " late"),
            Some(Does::Leaves) => f.why = if f.why.starts_with("You ") { "You leave".into() } else { f.why.replace(" gets there too late", " leaves") },
            _ => {}
        }
        let Some((who, what)) = f.why.strip_suffix(" down").and_then(|w| w.rsplit_once(' ')) else { return };
        let row = of(who).and_then(|x| x.ready.iter().find(|k| tool(&(k.0, Up::Ready), t).0 == what));
        match row.map(|k| k.1) {
            Some(Up::Back(b)) if b > t => f.back = Some(b),
            Some(Up::Back(_) | Up::Ready) => (f.why, f.back) = (String::new(), None),
            _ => {}
        }
    }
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
        let Some(now) = self.fight(me, t)?.filter(|f| changing(f) || slow(f) || f.why == APART) else { return self.fight(me, t) };
        let who = |f: &Fight| [0, 1].map(|i| f.sides[i].iter().map(|x| x.player).collect::<Vec<_>>());
        let list = self.fights_of(me).map_or(&[][..], |f| &f.list);
        let mut from = now;
        for f in list[..list.partition_point(|x| x.t < now.t)].iter().rev() {
            let others = if now.why == APART { self.dead_of(f, t) } else { who(f) != who(now) };
            if f.t1 != from.t || t - f.t1 >= STAYS || others {
                break;
            }
            if settled(f) && !(slow(f) && slow(now)) {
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
/// From here on the times of one moment are clear on their own.
const CLEAR: f64 = 1.5;
/// How long an answer stays while it changes: as long as the moments the word goes by.
const STAYS: Ms = 1500;
/// Nobody on either side dies in the time it is followed: more seconds than that are only its pace drawn on, and nobody wins such a fight.
fn slow(f: &Fight) -> bool {
    f.why != APART && f.kill.min(f.die) > FOLLOWED
}
const SLOW: &str = "If you go in: nobody dies soon";
/// It has only just turned: the word and the times do not go together, so neither is shown.
pub fn changing(f: &Fight) -> bool {
    if f.why == APART || slow(f) {
        return false;
    }
    let faster = f64::from(f.die.max(1)) / f64::from(f.kill.max(1));
    match f.says {
        Says::Even => faster.max(1. / faster) > EVEN,
        Says::Winning | Says::Ahead => faster < LEAD,
        Says::Behind | Says::Losing => faster > 1. / LEAD,
    }
}
/// A word that has not caught up with the times of its moment gives way to them if they are clear: one side is that much faster, or only one kills
/// anybody in time. No word says the opposite of `advice`, what the coach says to do at that moment.
fn of_its_times(mut f: Fight, advice: &str) -> Fight {
    if f.why == APART || slow(&f) {
        return f;
    }
    let faster = f64::from(f.die.max(1)) / f64::from(f.kill.max(1));
    let clear = faster.max(1. / faster) >= CLEAR || f.falls[0].is_some() != f.falls[1].is_some();
    let against = |s: Says| match advice {
        "Get out now" => matches!(s, Says::Winning | Says::Ahead),
        "Go in" => matches!(s, Says::Behind | Says::Losing),
        _ => false,
    };
    if changing(&f) && clear {
        let says = match faster {
            x if x >= EVEN => Says::Winning,
            x if x >= LEAD => Says::Ahead,
            x if x > 1. / LEAD => Says::Even,
            x if x > 1. / EVEN => Says::Behind,
            _ => Says::Losing,
        };
        if !against(says) {
            // (the reason was the old word's)
            (f.says, f.why, f.back) = (says, String::new(), None);
            f.lead = (100. * faster.ln()).round() as _;
        }
    } else if against(f.says) {
        // (neither is told: with the other word they do not go together)
        f.says = if faster >= 1. { Says::Losing } else { Says::Winning };
    }
    f
}
pub fn title(f: &Fight) -> &'static str {
    match f.says {
        _ if f.why == APART => APART,
        _ if slow(f) => SLOW,
        _ if changing(f) => "Changing",
        _ => said(f.says),
    }
}
pub fn said(s: Says) -> &'static str {
    match s {
        Says::Winning => "If you go in: winning",
        Says::Ahead => "If you go in: slightly winning",
        Says::Even => "If you go in: even",
        Says::Behind => "If you go in: slightly losing",
        Says::Losing => "If you go in: losing",
    }
}
/// Who dies first on each side, and when. It is "you" who kills only if `me` does most of the damage.
pub fn times(f: &Fight, me: Option<u8>, name: &dyn Fn(u8) -> String) -> [String; 2] {
    if f.why == APART {
        return ["No fight from here".into(), String::new()];
    }
    if changing(f) {
        return ["Too early to say who'd win".into(), String::new()];
    }
    seconds(f, me, name)
}
/// The same however the word came about.
pub fn seconds(f: &Fight, me: Option<u8>, name: &dyn Fn(u8) -> String) -> [String; 2] {
    let says = |who: &str, one: bool, after: u16, falls: Option<u8>| {
        let s = if one { "s" } else { "" };
        match falls {
            Some(p) => format!("{who} kill{s} {} in {:.1} s", if me == Some(p) { "you".into() } else { name(p) }, f64::from(after) / 10.),
            None if after >= NEVER => format!("{who} kill{s} nobody"),
            // (its pace would get there, but nobody of its side is left by then)
            None if after < FOLLOWED => format!("{who} need{s} {:.1} s: too late", f64::from(after) / 10.),
            // (at the pace of the first 15 s)
            None => format!("{who} need{s} {:.1} s for a kill", f64::from(after) / 10.),
        }
    };
    let does = |x: &Fighter| if x.does == Does::Fights { u32::from(x.damage) } else { 0 };
    let mine: u32 = f.sides[0].iter().filter(|x| Some(x.player) == me).map(does).sum();
    let part = f.sides[0].len() == 1 || 2 * mine > f.sides[0].iter().map(does).sum();
    [says(if part { "You" } else { "Your team" }, !part, f.kill, f.falls[0]), says("They", false, f.die, f.falls[1])]
}
/// -1 (they are 4 times as fast) to 1.
pub fn balance(f: &Fight) -> f64 {
    if slow(f) {
        return 0.;
    }
    (f64::from(f.lead) / MOST).clamp(-1., 1.)
}
/// There is a word and times to show.
pub fn settled(f: &Fight) -> bool {
    f.why != APART && !changing(f)
}
/// What decides it most; empty while there is no answer.
pub fn reason(f: &Fight, t: Ms) -> String {
    if !settled(f) || slow(f) {
        return String::new();
    }
    // (who leaves or is too far is not one of them: the table says so)
    let [us, them] = [0, 1].map(|i| f.sides[i].iter().filter(|x| x.does == Does::Fights).count());
    let more = match f.says {
        Says::Winning | Says::Ahead => us > them && them > 0,
        Says::Behind | Says::Losing => us < them && us > 0,
        Says::Even => false,
    };
    let people = f.why.contains(" against ");
    match f.back {
        Some(b) => format!("{}, {} s", f.why, b.saturating_sub(t).div_ceil(1000).max(1)),
        None if people && more => format!("{} have more people, {us} against {them}", if us > them { "You" } else { "They" }),
        None if !people && !f.why.is_empty() => f.why.clone(),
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
/// The damage a fighter does, or why none. (Who runs and is killed all the same does not leave.)
pub fn damage(f: &Fight, x: &Fighter) -> String {
    match x.does {
        Does::Leaves if settled(f) && f.falls.contains(&Some(x.player)) => "runs".into(),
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
    fn you_only_if_you_do_most_of_it() {
        let side = |mine, other| {
            let who = |player, damage| Fighter { player, hp: 600, hp_max: 800, damage, does: Does::Fights, ready: vec![] };
            let f = Fight { sides: [vec![who(3, mine), who(4, other)], one(0, 1).sides[1].clone()], ..one(0, 1) };
            times(&f, Some(3), &|p| format!("P{p}"))[0].clone()
        };
        assert_eq!([side(27, 900), side(500, 499)], ["Your team kills P8 in 4.2 s", "You kill P8 in 4.2 s"]);
    }
    #[test]
    fn health_as_on_the_bar() {
        let players = (0..10).map(|i| Player { name: format!("P{i}"), ..Default::default() }).collect();
        // P3 and P8 lose health at 1.5 s; P8 is out of sight from 1.2 s on
        let champion = |p: u8| Champion {
            places: Places::new(&[[100, 100]; 301]),
            hp: Steps::new([(0, 608), (1500, 232)]),
            hp_max: Steps::new([(0, 800)]),
            seen: if p == 8 { vec![(0, 1200)] } else { vec![] },
            ..Default::default()
        };
        let part = Segment { champions: (0..10).map(champion).collect(), ..Default::default() };
        let b = write(&Meta { end: 30_000, players, ..Default::default() }, &Tables::default(), None, None, &[part]);
        let f = Fight { why: "You are at 40 %".into(), ..one(1000, 2000) };
        let mut r = Replay::default();
        r.push(&with_fights(b, &Fights { me: Some(3), why_not: String::new(), list: vec![f] })).unwrap();
        let at = |t| r.fight_card(Some(3), t).unwrap().map(|f| (f.sides[0][0].hp, f.sides[1][0].hp, f.why)).unwrap();
        assert_eq!(at(1100), (608, 608, "You are at 76 %".into()));
        assert_eq!(at(1600), (232, 608, "You are at 29 %".into()), "what nobody saw is not told");
    }
    #[test]
    fn words_go_with_the_table() {
        // who leaves or is too far is not counted
        let who = |player, does| Fighter { player, hp: 600, hp_max: 800, damage: if does == Does::Fights { 300 } else { 0 }, does, ready: vec![] };
        let two = |a| Fight { why: "2 against 1".into(), sides: [vec![who(3, Does::Fights), who(4, a)], vec![who(8, Does::Fights)]], ..one(1000, 2000) };
        assert_eq!(reason(&two(Does::Fights), 1000), "You have more people, 2 against 1");
        assert_eq!([Does::Leaves, Does::Late].map(|d| reason(&two(d), 1000)), ["A little stronger overall"; 2]);
        let f = Fight { falls: [Some(8), None], sides: [vec![who(3, Does::Fights)], vec![who(8, Does::Leaves), who(9, Does::Leaves)]], ..one(1000, 2000) };
        assert_eq!([0, 1].map(|i| damage(&f, &f.sides[1][i])), ["runs", "leaves"]);
        // an ability is back when the table says so
        let down = |back: Up, t: Ms| {
            let mut f = Fight { why: "P8 E down".into(), back: Some(9000), ..one(1000, 60_000) };
            f.sides[1][0].ready = vec![(Tool::E, back)];
            game(None).reason_as_in_the_table(&mut f, Some(3), t);
            reason(&f, t)
        };
        assert_eq!(
            [down(Up::Back(7000), 2000), down(Up::Back(7000), 7000), down(Up::Ready, 2000)],
            ["P8 E down, 5 s", "A little stronger overall", "A little stronger overall"]
        );
        let mut late = Fight { why: "You get there too late".into(), ..one(1000, 2000) };
        game(None).reason_as_in_the_table(&mut late, Some(3), 1000);
        assert_eq!(late.why, "You get there late", "the table has him in the fight");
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
        let mut quiet = Replay::default();
        let players = vec![Player::default(); 10];
        let own = Helpers { me: Some(3), ..Default::default() };
        let b = with_helpers(write(&Meta { players, ..Default::default() }, &Tables::default(), None, None, &[]), &own);
        quiet.push(&with_rest(b, &Rest { of: vec![0, 1], ..Default::default() })).unwrap();
        assert_eq!([0, 1, 2].map(|p| quiet.no_strip(p).is_some()), [false, true, true], "an empty strip, a jungler, not worked out");
        let until = |t| r.stretches_until(4, t).first().map(|s| (s.t1, s.mark));
        let going = |t: Ms| Some((t + 1, Mark::None));
        let ended = |m| Some((99_000, m));
        assert_eq!([97_999, 98_000, 99_999].map(until), [None, going(98_000), going(99_999)]);
        assert_eq!([100_000, 101_000].map(until), [ended(Mark::None), ended(Mark::Good)]);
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
        assert_eq!(says(&f), ("Changing", two("Too early to say who'd win", "")));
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
    fn a_kill_that_comes_after_the_own_death_is_no_kill() {
        // Vayne has 29 health left when both of the own side are dead
        let mut f = Fight { says: Says::Losing, kill: 41, die: 18, falls: [None, Some(3)], ..one(1000, 2000) };
        let says = |f: &Fight| (title(f), times(f, Some(3), &|p| format!("P{p}"))[0].clone());
        assert_eq!(says(&f), ("If you go in: losing", "You need 4.1 s: too late".into()));
        f.kill = 150;
        assert_eq!(says(&f).1, "You need 15.0 s for a kill", "nobody dies in the 15 s it is followed");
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
    fn a_paused_card_is_of_its_moment() {
        // (the word has turned, the times have not)
        let turns = Fight { says: Says::Losing, ..one(2000, 9000) };
        let mut r = game(Some(Fights { me: Some(3), why_not: String::new(), list: vec![one(1000, 2000), turns] }));
        let at = |r: &Replay| [r.fight_card(Some(3), 2100), r.fight_now(Some(3), 2100)].map(|f| f.unwrap().unwrap().t);
        assert_eq!(at(&r), [1000, 2000], "while it plays the card does not flicker");
        r.set_still(true);
        assert_eq!(at(&r), [2000, 2000]);
    }
    #[test]
    fn clear_times_decide_a_word_that_lags_behind() {
        let says = |says, kill, die, falls, advice: &str| title(&of_its_times(Fight { says, kill, die, falls, why: "2 against 1".into(), ..one(0, 1) }, advice));
        let (us, them) = (Some(8), Some(3));
        // 4.1 s for nobody against 1.8 s, still called even
        assert_eq!(says(Says::Even, 41, 18, [None, them], "Get out now"), "If you go in: losing");
        assert_eq!(says(Says::Losing, 40, 62, [us, them], ""), "If you go in: slightly winning");
        // close: 1.4 times as fast, both kill
        assert_eq!(says(Says::Losing, 40, 56, [us, them], ""), "Changing");
        // only one side kills in time: 1.4 times as fast, and hardly faster
        let one_side = |kill, die| [says(Says::Losing, kill, die, [us, None], ""), says(Says::Winning, die, kill, [None, them], "")];
        assert_eq!(one_side(120, 168), ["If you go in: slightly winning", "If you go in: slightly losing"]);
        assert_eq!(one_side(140, 160), ["If you go in: even"; 2]);
        // a word that goes with its times stays
        assert_eq!(says(Says::Even, 40, 62, [us, them], ""), "If you go in: even");
    }
    #[test]
    fn nobody_wins_where_nobody_dies_in_time() {
        for says in [Says::Winning, Says::Even, Says::Losing] {
            // half a minute for a kill against none at all, as it plays and paused
            let f = Fight { says, kill: 333, die: NEVER, falls: [None, None], ..one(1000, 2000) };
            for f in [f.clone(), of_its_times(f, "")] {
                assert_eq!((title(&f), balance(&f), reason(&f, 1000)), (SLOW, 0., String::new()));
                assert_eq!(times(&f, Some(3), &|p| p.to_string()), ["You need 33.3 s for a kill", "They kill nobody"]);
            }
        }
        // one side is quick enough
        let quick = Fight { says: Says::Winning, kill: FOLLOWED, die: NEVER, ..one(1000, 2000) };
        assert_eq!(title(&quick), "If you go in: winning");
    }
    #[test]
    fn a_coach_that_calls_a_slow_fight_won_is_not_repeated() {
        // the games made until data 4 have the word with these times
        let slow = |t, t1| Fight { says: Says::Winning, lead: 128, kill: 333, die: NEVER, falls: [None, None], why: "2 against 1".into(), ..one(t, t1) };
        let card = |list: Vec<Fight>, still: bool, t: Ms| {
            let mut r = game(Some(Fights { me: Some(3), why_not: String::new(), list }));
            r.set_still(still);
            title(&r.fight_card(Some(3), t).unwrap().unwrap())
        };
        assert_eq!([false, true].map(|still| card(vec![slow(1000, 9000)], still, 1200)), [SLOW; 2], "playing and paused");
        // after a quick one: while it plays that one stays for a moment, and half a second of it is not shown
        let after = || vec![one(1000, 2000), slow(2000, 2500), slow(2500, 9000)];
        assert_eq!([2100, 3499, 3500, 8000].map(|t| card(after(), false, t)), ["If you go in: slightly winning", "If you go in: slightly winning", SLOW, SLOW]);
        assert_eq!(card(after(), true, 2100), SLOW, "paused it is of its moment");
    }
    #[test]
    fn no_word_against_the_advice() {
        for (kill, die) in [(18, 60), (60, 18), (40, 62), (62, 40), (50, 50)] {
            for says in [Says::Winning, Says::Ahead, Says::Even, Says::Behind, Says::Losing] {
                let word = |advice: &str| told(title(&of_its_times(Fight { says, kill, die, falls: [Some(8), Some(3)], ..one(0, 1) }, advice)));
                assert!(word("Get out now") != Some(1) && word("Go in") != Some(-1), "{says:?} {kill} {die}");
            }
        }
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
    /// What the headline says of who is faster: 1 you, -1 they, 0 as good as even; None: it does not say.
    fn told(title: &str) -> Option<i32> {
        [("slightly winning", 1), ("slightly losing", -1), ("winning", 1), ("losing", -1), ("even", 0)].iter().find(|x| title.ends_with(x.0)).map(|x| x.1)
    }
    #[test]
    fn a_headline_never_contradicts_the_times_under_it() {
        // (tenths of a second; whoever kills nobody has no time)
        let seconds = |line: &str| line.split_whitespace().filter_map(|w| w.parse::<f64>().ok()).next_back().unwrap_or(120.);
        let times_of = [1, 20, 25, 34, 42, 60, 72, 110, 300, 1199, 1200];
        for says in [Says::Winning, Says::Ahead, Says::Even, Says::Behind, Says::Losing] {
            let mut said = 0;
            for (kill, die) in times_of.iter().flat_map(|k| times_of.map(|d| (*k, d))) {
                let f = Fight { says, kill, die, falls: [None, None], ..one(0, 1) };
                let (word, [a, b]) = (title(&f), times(&f, Some(3), &|p| format!("P{p}")));
                // (that one and no other where nobody dies in 15 s)
                assert_eq!(word == SLOW, kill.min(die) > 150, "{word}: {a}, {b}");
                if word == SLOW {
                    continue;
                }
                let Some(who) = told(word) else {
                    assert_eq!((word, a.as_str(), b.as_str()), ("Changing", "Too early to say who'd win", ""));
                    continue;
                };
                said += 1;
                let (a, b) = (seconds(&a), seconds(&b));
                assert!(match who { 0 => a.max(b) / a.min(b) < 1.71, 1 => a < b, _ => b < a }, "{word}: {a} s and {b} s");
            }
            assert!(said > 9, "{says:?} says nothing at all");
        }
    }
    #[test]
    fn a_headline_changes_with_what_it_says_and_not_a_moment_too_late() {
        // the word turns at 2 s: the last answer stays 1.5 s while it cannot be told, and not at all once it can
        let turns = |die| Fight { says: Says::Losing, kill: 100, die, ..one(2000, 9000) };
        let at = |die, t| {
            let r = game(Some(Fights { me: Some(3), why_not: String::new(), list: vec![one(1000, 2000), turns(die)] }));
            title(r.steady_fight(Some(3), t).unwrap().unwrap())
        };
        assert_eq!([1999, 2000].map(|t| at(42, t)), ["If you go in: slightly winning", "If you go in: losing"]);
        assert_eq!([2000, 3499, 3500].map(|t| at(130, t)), ["If you go in: slightly winning", "If you go in: slightly winning", "Changing"]);
    }
}
