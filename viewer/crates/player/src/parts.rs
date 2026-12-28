//! What the times on the card of the fight are made of (`format::Breakdown`), in rows and words. Nothing is worked out here: the times are the
//! card's own, the damage and health come from the file.
use crate::fight::{damage, said, seconds as after, title, times, NEVER};
use crate::whatif::Click;
use crate::Replay;
use ovr_format::*;

/// What is shown at a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// When it was worked out: `Replay::blow` and the like find a row again by it.
    pub t: Ms,
    /// As on the card, or as answered.
    pub title: String,
    /// It is not the fight as it was; why that could not be worked out.
    pub changed: bool,
    pub failed: String,
    /// What was clicked, and whether clicks are answered.
    pub clicks: Vec<Click>,
    pub asks: bool,
    pub times: [String; 2],
    /// Everybody's bars go by this damage.
    pub most: u16,
    /// What the own side does, what the others do.
    pub sides: [Column; 2],
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Column {
    pub people: Vec<Row>,
    /// Who does no damage in time: the place in `Side::people`, who, and why in the card's word.
    pub without: Vec<(usize, u8, String)>,
    /// What they have to get through.
    pub walls: Vec<Wall>,
    /// With only what always hits, and what the others' Exhaust takes.
    pub sure: String,
    pub cut: u16,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub player: u8,
    /// Its place in `Side::people`.
    pub at: usize,
    pub damage: u16,
    pub blows: Vec<Bar>,
    /// (place in `Part::blows`, name): in no bar, the reason is in its tooltip.
    pub idle: Vec<(usize, String)>,
    /// What comes on top on average: damage, share in percent.
    pub more: Option<(u16, u8)>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    /// Its place in `Part::blows`.
    pub at: usize,
    pub what: String,
    pub says: String,
    pub damage: u16,
    pub sure: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub player: u8,
    pub at: usize,
    pub lost: u16,
    pub whole: u16,
    pub says: String,
}

/// From tenths.
fn seconds(t: u16) -> String {
    format!("{:.1} s", f64::from(t) / 10.)
}
/// "autos" -> "Autos"
fn name(b: &Blow) -> String {
    let mut c = b.what.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}
/// It does something before the first of the others is dead.
fn counts(b: &Blow) -> bool {
    b.times > 0 || b.damage > 0
}
/// What stands on its bar beside the damage; empty for one hit, which is the damage itself.
fn says(d: &Breakdown, b: &Blow) -> String {
    match b.says {
        Some(w) => d.word(w).into(),
        None if b.times == 100 || b.times == 0 => String::new(),
        None => {
            let n = f64::from(b.times) / 100.;
            format!("{} x {:.0}", (10. * n).round() / 10., f64::from(b.damage) / n)
        }
    }
}
fn row(d: &Breakdown, at: usize, p: &Part, damage: u16) -> Row {
    let all = || p.blows.iter().enumerate();
    let mut blows: Vec<Bar> = all().filter(|x| counts(x.1)).map(|(at, b)| Bar { at, what: name(b), says: says(d, b), damage: b.damage, sure: b.sure }).collect();
    blows.sort_by_key(|b| std::cmp::Reverse(b.damage));
    let misses = |b: &Blow| b.says.is_some_and(|w| d.word(w) == "misses");
    let idle = all().filter(|x| !counts(x.1)).map(|(i, b)| (i, if misses(b) { format!("{} (misses)", name(b)) } else { name(b) })).collect();
    Row { player: p.player, at, damage, blows, idle, more: p.more.filter(|m| m.0 > 0).map(|m| (m.0, m.1)) }
}
fn wall(at: usize, p: &Part, first: bool) -> Wall {
    let says = match p.dies {
        Some(t) if first => format!("first, after {}", seconds(t)),
        Some(t) => format!("dies after {}", seconds(t)),
        None => format!("{} left", p.whole.saturating_sub(p.lost)),
    };
    Wall { player: p.player, at, lost: p.lost.min(p.whole), whole: p.whole, says }
}

/// The times of a changed fight. Whoever kills nobody in the 15 s it runs has none: at the pace until then it could come sooner by a miss.
fn in_time(f: &Fight, me: Option<u8>, name: &dyn Fn(u8) -> String) -> [String; 2] {
    let of = |falls: Option<u8>, after| if falls.is_none() { NEVER } else { after };
    let f = Fight { kill: of(f.falls[0], f.kill), die: of(f.falls[1], f.die), ..f.clone() };
    after(&f, me, name).map(|s| if s.ends_with(" nobody") { s + " within 15 s" } else { s })
}

impl Replay {
    /// Whether this player's fights say what they are made of.
    pub fn has_parts(&self, me: Option<u8>) -> bool {
        self.breakdown.is_some() && me.is_some() && self.fights().is_some_and(|f| f.me == me && f.why_not.is_empty())
    }
    /// The game is from before there was a breakdown: this player's fights have none until it has been made again.
    pub fn lacks_parts(&self, me: Option<u8>) -> bool {
        self.finish().is_ok() && self.breakdown.is_none() && me.is_some() && self.fights().is_some_and(|f| f.me == me && f.why_not.is_empty() && !f.list.is_empty())
    }
    /// What the card of this moment is made of. None: there is no fight on it.
    pub fn parts(&self, me: Option<u8>, t: Ms, name: &dyn Fn(u8) -> String) -> Option<Shown> {
        let d = self.breakdown.as_ref().filter(|_| self.has_parts(me))?;
        let f = self.fight_now(me, t).ok()??;
        let (changed, clicks) = (self.changed(f.t), self.clicks(f.t));
        let (f, d) = changed.map_or((&f, d), |x| (&x.0, &x.1));
        let sides = &d.at(f.t).filter(|_| f.why != APART)?.sides;
        let column = |i: usize| {
            let (own, others) = (&sides[i], &sides[1 - i]);
            let mut c = Column { cut: own.cut, ..Column::default() };
            for (at, p) in own.people.iter().enumerate() {
                let Some(x) = f.sides[i].iter().find(|x| x.player == p.player) else { continue };
                if x.damage > 0 {
                    let mut r = row(d, at, p, x.damage);
                    // (a blow that still hits after the click was not ready before)
                    for b in r.blows.iter_mut().filter(|b| changed.is_some() && clicks.contains(&Click::Blow(p.player, b.at))) {
                        b.says = ["if ready", &b.says].join(" ").trim_end().into();
                    }
                    c.people.push(r);
                } else {
                    let out = changed.is_some() && clicks.contains(&Click::Whole(p.player));
                    let why = if out { "taken out".into() } else if x.does == Does::Fights { "no damage in time".into() } else { damage(f, x) };
                    c.without.push((at, p.player, why));
                }
            }
            c.people.sort_by_key(|r| std::cmp::Reverse(r.damage));
            c.walls = others.people.iter().enumerate().map(|(at, p)| wall(at, p, f.falls[i] == Some(p.player))).collect();
            c.sure = own.sure.map_or("nobody in time".into(), |(t, p)| format!("{} in {}", name(p), seconds(t)));
            c
        };
        let sides = [column(0), column(1)];
        let most = sides.iter().flat_map(|c: &Column| &c.people).map(|r| r.damage).max().unwrap_or(0).max(1);
        let (title, times) = match changed {
            Some(_) => (said(f.says).replace("If you go in", "What if"), in_time(f, me, name)),
            None => (title(f).into(), times(f, me, name)),
        };
        let failed = if clicks.is_empty() { String::new() } else { self.changed.failed.clone() };
        Some(Shown { t: f.t, title, changed: changed.is_some(), failed, clicks: clicks.to_vec(), asks: self.can_ask(me), times, most, sides })
    }
    fn person(&self, t: Ms, side: usize, at: usize) -> Option<(&Breakdown, &Part)> {
        let d = self.changed(t).map(|x| &x.1).or(self.breakdown.as_ref())?;
        Some((d, d.at(t)?.sides.get(side)?.people.get(at)?))
    }
    /// One blow in words: its name, when it is back, and the lines, a name and a value with a tab between.
    pub fn blow(&self, t: Ms, side: usize, at: usize, i: usize) -> Option<(String, String, Vec<String>)> {
        let (d, p) = self.person(t, side, at)?;
        let b = p.blows.get(i)?;
        let kind = match b.kind {
            Hurt::Physical => "physical",
            Hurt::Magic => "magic",
            Hurt::True => "true",
        };
        let back = b.back.map_or(String::new(), |x| format!("back in {} s", x.saturating_sub(t).div_ceil(1000).max(1)));
        let mut out = vec![];
        if b.damage > 0 {
            out.push(format!("Damage\t{}", b.damage));
        }
        if let Some(w) = b.says {
            out.push(format!("In this fight\t{}", d.word(w)));
        }
        if b.raw > 0 {
            out.push(format!("One hit, before armor\t{} {kind}", b.raw));
            if b.times > 0 && b.damage > 0 && b.kind != Hurt::True {
                out.push(format!("One hit gets through\t{:.0}", f64::from(b.damage) * 100. / f64::from(b.times)));
            }
        }
        out.push(d.word(b.how).into());
        out.extend(b.notes.iter().map(|w| d.word(*w).into()));
        out.extend(self.hint(t, Click::Blow(p.player, i), if b.back.is_some() { "it were ready" } else { "it misses" }));
        Some((name(b), back, out))
    }
    /// What a click does; None: nobody answers.
    fn hint(&self, t: Ms, c: Click, what: &str) -> Option<String> {
        let back = self.clicks(t).contains(&c);
        (self.changed.answers && self.asks).then(|| if back { "Click: back as it was".into() } else { format!("Click: what if {what}?") })
    }
    /// What comes on top on average.
    pub fn on_top(&self, t: Ms, side: usize, at: usize) -> Option<Vec<String>> {
        let (d, p) = self.person(t, side, at)?;
        let (damage, share, of) = p.more?;
        Some(vec![format!("Damage\t{damage}"), format!("Of the rest\t~{share} %"), d.word(of).into(), "An average of many games, not read from this moment.".into()])
    }
    /// Somebody's health in this fight, and what is to know of them.
    /// `aim`: it stands among those to get through, not among those who hit.
    pub fn wall(&self, t: Ms, side: usize, at: usize, aim: bool) -> Option<(u8, Vec<String>)> {
        let (d, p) = self.person(t, side, at)?;
        let mut out = vec![format!("Health\t{} of {}", p.hp, p.hp_max)];
        if p.shield > 0 {
            out.push(format!("Shield\t{}", p.shield));
        }
        out.push(format!("To get through\t{}", p.whole));
        // (a long name leaves no room for it on the bar)
        if let Some(t) = p.dies {
            out.push(format!("Dies after\t{}", seconds(t)));
        }
        out.push(format!("Armor, magic resist\t{}, {}", p.armor, p.resist));
        if let Some(j) = p.joins.filter(|j| *j >= 10) {
            out.push(format!("Hits first after\t{}", seconds(j)));
        }
        out.extend(p.guards.iter().chain(&p.notes).map(|w| d.word(*w).into()));
        let hits = p.blows.iter().any(|b| b.damage > 0);
        let (c, what) = if aim { (Click::Aim(p.player), "they went for this one first") } else { (Click::Whole(p.player), if hits { "they were not in the fight" } else { "they were in the fight" }) };
        out.extend(self.hint(t, c, what));
        Some((p.player, out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(what: &str, times: u16, damage: u16) -> Blow {
        Blow { what: what.into(), kind: Hurt::Magic, times, damage, raw: 100, sure: false, back: None, says: None, how: 0, notes: vec![] }
    }
    fn part(player: u8, blows: Vec<Blow>) -> Part {
        Part { player, hp: 500, hp_max: 900, whole: 600, lost: 350, blows, ..Default::default() }
    }
    /// P3 and P4 against P8 from 1 s to 2 s, P8 dies after 4.2 s.
    fn game() -> Replay {
        let who = |player, damage, does| Fighter { player, hp: 500, hp_max: 900, damage, does, ready: vec![] };
        let sides = [vec![who(3, 600, Does::Fights), who(4, 0, Does::Late)], vec![who(8, 350, Does::Fights)]];
        let f = Fight { t: 1000, t1: 2000, says: Says::Ahead, lead: 40, kill: 42, die: 80, falls: [Some(8), None], why: String::new(), back: None, turret: None, sides, unseen: vec![], gone: vec![] };
        let late = Blow { says: Some(1), back: Some(4500), ..hit("R", 0, 0) };
        let mine = part(3, vec![hit("autos", 300, 240), late, hit("Q", 100, 340), hit("W", 40, 20)]);
        let foe = Part { dies: Some(42), lost: 700, ..part(8, vec![hit("Q", 250, 350)]) };
        let ours = Side { sure: Some((61, 8)), cut: 0, people: vec![mine, part(4, vec![])] };
        let moments = vec![Parts { t: 1000, sides: [ours, Side { people: vec![foe], ..Default::default() }] }];
        let d = Breakdown { words: vec!["100 base.".into(), "too late".into()], moments };
        let players = (0..10).map(|i| Player { name: format!("P{i}"), ..Default::default() }).collect();
        let b = write(&Meta { end: 60_000, players, ..Default::default() }, &Tables::default(), None, None, &[]);
        let mut r = Replay::default();
        r.push(&with_breakdown(with_fights(b, &Fights { me: Some(3), why_not: String::new(), list: vec![f] }), &d)).unwrap();
        r
    }
    fn name(p: u8) -> String {
        format!("P{p}")
    }
    fn shown() -> Shown {
        game().parts(Some(3), 1500, &name).unwrap()
    }

    #[test]
    fn its_times_are_the_cards() {
        let (r, s) = (game(), shown());
        let f = r.fight_card(Some(3), 1500).unwrap().unwrap();
        assert_eq!((s.title.as_str(), s.times.clone()), (title(&f), times(&f, Some(3), &name)));
        assert_eq!((s.times[0].as_str(), s.sides[0].walls[0].says.as_str()), ("You kill P8 in 4.2 s", "first, after 4.2 s"));
    }
    /// On the bars of either column, in the tooltip of each bar and from either side's view: P2 1.2 s, P3 5.2 s, P7 2.2 s, P8 lives.
    #[test]
    fn everybody_dies_when_they_die() {
        let (blue, red) = ([(2, Some(12)), (3, Some(52))], [(7, Some(22)), (8, None)]);
        for (own, others) in [(blue, red), (red, blue)] {
            let me = Some(own[0].0);
            let who = |player| Fighter { player, hp: 500, hp_max: 900, damage: 100, does: Does::Fights, ready: vec![] };
            let one = |(player, dies): (u8, Option<u16>)| Part { dies, whole: 600 + u16::from(player), ..part(player, vec![hit("Q", 100, 100)]) };
            let f = Fight { t: 1000, t1: 2000, says: Says::Even, lead: 0, kill: 22, die: 12, falls: [Some(others[0].0), Some(own[0].0)], why: String::new(), back: None, turret: None, sides: [own, others].map(|s| s.map(|x| who(x.0)).to_vec()), unseen: vec![], gone: vec![] };
            let sides = [own, others].map(|s| Side { people: s.map(one).to_vec(), ..Default::default() });
            let players = (0..10).map(|i| Player { name: format!("P{i}"), ..Default::default() }).collect();
            let b = write(&Meta { end: 60_000, players, ..Default::default() }, &Tables::default(), None, None, &[]);
            let d = Breakdown { words: vec!["100 base.".into()], moments: vec![Parts { t: 1000, sides }] };
            let mut r = Replay::default();
            r.push(&with_breakdown(with_fights(b, &Fights { me, why_not: String::new(), list: vec![f] }), &d)).unwrap();
            let s = r.parts(me, 1500, &name).unwrap();
            let mut said = vec![];
            for (i, c) in s.sides.iter().enumerate() {
                for w in &c.walls {
                    // (the bar's tooltip is asked for by the other side and the place in it)
                    let (whose, lines) = r.wall(s.t, 1 - i, w.at, true).unwrap();
                    assert_eq!((whose, lines[1].clone()), (w.player, format!("To get through\t{}", 600 + u16::from(w.player))));
                    let dies = lines.iter().find_map(|l| l.strip_prefix("Dies after\t"));
                    assert!(dies.map_or(w.says.ends_with(" left"), |t| w.says.ends_with(&format!(" after {t}"))), "{} {lines:?}", w.says);
                    said.push((w.player, w.says.clone()));
                }
            }
            said.sort();
            assert_eq!(said, [(2, "first, after 1.2 s"), (3, "dies after 5.2 s"), (7, "first, after 2.2 s"), (8, "258 left")].map(|x| (x.0, x.1.to_string())));
        }
    }
    #[test]
    fn an_older_game_says_that_it_has_none_once_it_is_all_there() {
        let one = Fight { t: 1000, t1: 2000, says: Says::Even, lead: 0, kill: 40, die: 40, falls: [None; 2], why: String::new(), back: None, turret: None, sides: [vec![], vec![]], unseen: vec![], gone: vec![] };
        let load = |list: Vec<Fight>, new: bool, end: Ms| {
            let b = write(&Meta { end, players: vec![Player::default(); 10], ..Default::default() }, &Tables::default(), None, None, &[]);
            let b = with_fights(b, &Fights { me: Some(3), why_not: String::new(), list });
            let mut r = Replay::default();
            r.push(&if new { with_breakdown(b, &Breakdown::default()) } else { b }).unwrap();
            r
        };
        let says = |r: &Replay| [Some(3), Some(4), None].map(|p| r.lacks_parts(p));
        assert_eq!(says(&load(vec![one.clone()], false, 60_000)), [false; 3], "it may still come");
        let old = load(vec![one.clone()], false, 0);
        assert_eq!((says(&old), old.has_parts(Some(3)), old.parts(Some(3), 1500, &name)), ([true, false, false], false, None));
        for (list, new) in [(vec![one], true), (vec![], false)] {
            assert_eq!(says(&load(list, new, 0)), [false; 3], "a new one, and one without fights");
        }
    }
    #[test]
    fn only_while_there_is_a_fight_and_only_of_whom_it_is_about() {
        let r = game();
        assert_eq!([r.parts(Some(3), 2500, &name), r.parts(Some(4), 1500, &name), r.parts(None, 1500, &name)], [None, None, None]);
        assert_eq!([Some(3), Some(4), None].map(|p| r.has_parts(p)), [true, false, false]);
    }
    #[test]
    fn the_most_damage_first_and_what_hits_nobody_apart() {
        let s = shown();
        let me = &s.sides[0].people[0];
        assert_eq!(me.blows.iter().map(|b| (b.at, b.what.as_str(), b.says.as_str())).collect::<Vec<_>>(), [(2, "Q", ""), (0, "Autos", "3 x 80"), (3, "W", "0.4 x 50")]);
        assert_eq!((me.idle.clone(), s.sides[0].without.clone()), (vec![(1, "R".to_string())], vec![(1, 4, "too far".to_string())]));
        assert_eq!((s.most, s.sides[1].people[0].blows[0].says.as_str()), (600, "2.5 x 140"));
    }
    #[test]
    fn a_wall_never_loses_more_than_it_is() {
        let s = shown();
        assert_eq!((s.sides[0].walls[0].lost, s.sides[1].walls[0].says.as_str()), (600, "250 left"));
        assert_eq!([&s.sides[0].sure, &s.sides[1].sure], ["P8 in 6.1 s", "nobody in time"]);
    }
    #[test]
    fn a_blow_in_words() {
        let r = game();
        assert_eq!(r.blow(1000, 0, 0, 1).unwrap(), ("R".into(), "back in 4 s".into(), ["In this fight\ttoo late", "One hit, before armor\t100 magic", "100 base."].map(String::from).to_vec()));
        assert_eq!(r.blow(1000, 0, 0, 0).unwrap().2[2], "One hit gets through\t80");
        assert_eq!((r.blow(1000, 0, 0, 9), r.blow(1500, 0, 0, 0), r.wall(1000, 2, 0, true)), (None, None, None));
    }
}
