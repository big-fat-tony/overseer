//! Last hits: what an attack takes from a lane minion, when to begin the next one, and what became of the minions that died.
use crate::more::team_of;
use crate::replay::{held, Replay};
use ovr_format::*;

/// A shot that is one of several of the same attack follows the first within this time.
const VOLLEY_MS: Ms = 210;
/// The numbers of an attack come at the moment it lands.
const SAME_MS: Ms = 5;
/// Older attacks say nothing any more: levels and items came in between.
const OLD_MS: Ms = 240_000;
/// A minion's death and the blow that caused it are told of within this time.
const DEATH_MS: Ms = 100;

pub fn is_lane_minion(k: UnitKind) -> bool {
    matches!(k, UnitKind::Melee | UnitKind::Caster | UnitKind::Siege | UnitKind::Super)
}

/// What the next attack takes from a lane minion if it is no critical one, going by the last ones that landed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Takes {
    /// The one attacked last: some champions do more to a new target.
    pub last: Option<Who>,
    pub same: i32,
    pub new: i32,
}
impl Takes {
    pub fn from(&self, unit: Who) -> i32 {
        if self.last == Some(unit) {
            self.same
        } else {
            self.new
        }
    }
}
/// An attack on a lane minion that landed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blow {
    pub began: Ms,
    pub t: Ms,
    pub on: Who,
    /// Another one than the attack before.
    pub new: bool,
    /// The damage as the game says it.
    pub took: i32,
    pub crit: bool,
    /// The minion's health right before it.
    pub left: Option<i32>,
    pub killed: bool,
}

impl Replay {
    /// The attacks of a champion on lane minions that began in one segment, by time, those of which the game told the damage.
    fn blows(&self, h: u8, k: u32) -> Vec<Blow> {
        let (Some(p), Some(shown)) = (self.parts.get(&k), self.shown()) else { return vec![] };
        let Some(c) = p.s.champions.get(h as usize) else { return vec![] };
        let inside = |a: &&Attack| p.s.t0 <= a.t && a.t < p.s.t0 + SEGMENT_MS;
        let mut before = None;
        let mut out = vec![];
        // (those just before the segment are in it too)
        for a in c.attacks.iter().filter(|a| a.fired.is_some() || a.hit.is_some()) {
            let was = std::mem::replace(&mut before, a.target);
            let (Some(on), Some(t), true) = (a.target, a.hit, inside(&a)) else { continue };
            let Some(&i) = p.unit.get(&on) else { continue };
            let u = &p.s.units[i];
            if !is_lane_minion(u.kind) {
                continue;
            }
            let from = shown.hits.partition_point(|x| x.t + SAME_MS < t);
            let mine = shown.hits[from..].iter().take_while(|x| x.t <= t + VOLLEY_MS).filter(|x| x.by == h as Who && x.to == on);
            let (mut took, mut crit, mut first) = (0, false, None);
            for x in mine {
                if x.t <= t + SAME_MS {
                    took += x.amount as i32;
                    crit |= x.crit;
                    if x.kind == Hurt::Physical && first.is_none_or(|f| f < x.amount) {
                        first = Some(x.amount);
                    }
                } else if a.slot.is_some_and(|s| s < SLOT_ATTACK) && x.kind == Hurt::Physical && first.is_some_and(|f| f.abs_diff(x.amount) <= 1) {
                    took += x.amount as i32;
                }
            }
            if took > 0 {
                let killed = u.killer == Some(h as Who) && u.gone.is_some_and(|g| g.abs_diff(t) <= DEATH_MS);
                out.push(Blow { began: a.t, t, on, new: was != Some(on), took, crit, left: held(&p.units[i][0], t.saturating_sub(1)), killed });
            }
        }
        out
    }
    /// None: not one of its attacks on a lane minion is known.
    pub fn takes(&self, h: u8, t: f64) -> Option<Takes> {
        let ms = t.max(0.) as Ms;
        let now = ms / SEGMENT_MS;
        let last = [now, now.saturating_sub(1)].into_iter().find_map(|k| {
            let c = self.parts.get(&k)?.s.champions.get(h as usize)?;
            c.attacks.iter().rev().find(|a| a.fired.or(a.hit).is_some_and(|f| f <= ms))
        });
        // of attacks on the same target as before, on a new one: the last three
        let mut of: [Vec<i32>; 2] = Default::default();
        for k in (ms.saturating_sub(OLD_MS) / SEGMENT_MS..=now).rev() {
            for b in self.blows(h, k).iter().rev().filter(|b| b.t <= ms && b.usual()) {
                let v = &mut of[b.new as usize];
                if v.len() < 3 {
                    v.push(b.took);
                }
            }
            if of.iter().all(|v| v.len() == 3) {
                break;
            }
        }
        if of.iter().all(|v| v.is_empty()) {
            // nothing yet: the first one to come says it
            let b = self.parts.range(now..).find_map(|(k, _)| self.blows(h, *k).into_iter().find(|b| b.t > ms && b.usual()))?;
            of[0].push(b.took);
        }
        let [same, new] = of.map(|mut v| {
            v.sort_unstable();
            v.get(v.len() / 2).copied()
        });
        Some(Takes { last: last.and_then(|a| a.target), same: same.or(new)?, new: new.or(same)? })
    }
    /// Every attack of a champion on lane minions of which the damage is known, by time.
    pub fn all_blows(&self, h: u8) -> Vec<Blow> {
        self.parts.keys().flat_map(|k| self.blows(h, *k)).collect()
    }
    /// How many lane minions `p` killed after `since`, until `t`. Of the other team nobody is told.
    pub fn last_hits(&self, team: Option<Team>, p: u8, since: f64, t: f64) -> usize {
        if team.is_some_and(|x| x != team_of(p)) {
            return 0;
        }
        let of = |t: f64| t.max(0.) as Ms / SEGMENT_MS;
        let mine = |u: &Unit, k: u32| {
            u.killer == Some(p.into()) && is_lane_minion(u.kind) && u.gone.is_some_and(|g| since < f64::from(g) && f64::from(g) <= t && g / SEGMENT_MS == k)
        };
        // (it can be in two segments, and dies in one)
        self.parts.range(of(since)..=of(t).max(of(since))).map(|(k, x)| x.s.units.iter().filter(|u| mine(u, *k)).count()).sum()
    }
    /// Every attack of a champion on lane minions that was not broken off, by time: (on whom, when it began, what came of it).
    pub fn tried(&self, h: u8) -> Vec<(Who, Ms, Fate)> {
        let of = |p: &crate::replay::Part| -> Vec<_> {
            let inside =
                p.s.champions
                    .get(h as usize)
                    .into_iter()
                    .flat_map(|c| &c.attacks)
                    .filter(|a| p.s.t0 <= a.t && a.t < p.s.t0 + SEGMENT_MS && a.stopped.is_none());
            let fate = |a: &Attack| {
                let u = &p.s.units[*p.unit.get(&a.target?)?];
                let gone = u.gone.unwrap_or(Ms::MAX);
                let mine = u.killer == Some(h as Who);
                let fate = match a.hit.or(a.fired.map(|f| f + DEATH_MS)) {
                    Some(t) if mine && gone.abs_diff(t) <= DEATH_MS => Fate::Killed,
                    Some(t) if gone > t => Fate::Lived,
                    _ if gone == Ms::MAX => Fate::Lived,
                    _ => Fate::Before,
                };
                is_lane_minion(u.kind).then_some((u.id, a.t, fate))
            };
            inside.filter_map(fate).collect()
        };
        self.parts.values().flat_map(|p| of(p)).collect()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    Killed,
    Lived,
    /// Dead before the attack landed.
    Before,
}
impl Blow {
    /// Says what others will do. The last blow may lack a part: what a first part killed doesn't take the second one.
    fn usual(&self) -> bool {
        !self.crit && !self.killed
    }
}

// ---------------------------------------------------------------------------------------------- worked out beforehand
/// In which a clock fills before the attack has to begin.
pub const CLOCK_MS: f64 = 2000.;
/// An attack advised for so soon is one for now.
const NOW_MS: f64 = 150.;

/// A minion to hit next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hint {
    pub unit: Who,
    /// The last hit; else one before it, as under a turret.
    pub kills: bool,
    /// Of the first one: how full its clock is, 1: begin the attack. None: comes later.
    pub share: Option<f64>,
    pub now: bool,
}
/// The minions to hit next, in order, each once.
pub fn next(f: &Farm, t: f64) -> Vec<Hint> {
    let row = f.next.partition_point(|r| r.t as f64 <= t).checked_sub(1).map(|i| &f.next[i]).filter(|r| t < r.t1 as f64);
    let mut out: Vec<Hint> = vec![];
    for (i, &(unit, when, kills)) in row.iter().flat_map(|r| &r.hits).enumerate() {
        if out.iter().all(|h| h.unit != unit) {
            let left = when as f64 - t;
            out.push(Hint { unit, kills, share: (i == 0).then(|| (1. - left / CLOCK_MS).clamp(0., 1.)), now: i == 0 && left <= NOW_MS });
        }
    }
    out
}
/// The health at which an attack begun at `t` takes the last of it, for others hit it before that attack lands.
pub fn enough(f: &Farm, unit: Who, t: f64) -> Option<i32> {
    let v = &f.enough.iter().find(|e| e.0 == unit)?.1;
    v.partition_point(|x| x.0 as f64 <= t).checked_sub(1).map(|i| v[i].1 as i32)
}
/// Whether to begin the last hit on a minion with `hp` left now: its time has come in the list, and what others do to it before the attack lands and the
/// attack itself are enough. Where there is no list, or the lane is over: whether one attack, that takes `one`, kills it.
pub fn ripe(f: Option<&Farm>, unit: Who, hp: i32, one: i32, t: f64) -> bool {
    let Some(f) = f.filter(|f| in_lane(f, t)) else { return hp <= one };
    let row = f.next.partition_point(|r| r.t as f64 <= t).checked_sub(1).map(|i| &f.next[i]).filter(|r| t < r.t1 as f64);
    let now = row.is_some_and(|r| r.hits.iter().any(|&(u, when, kills)| u == unit && kills && when as f64 <= t + NOW_MS));
    // (one more: both are whole numbers)
    now && hp <= enough(f, unit, t).unwrap_or(one) + 1
}
/// The minions that died in the last `back` milliseconds and could have been had, or were tried for.
pub fn missed(f: &Farm, t: f64, back: Ms) -> impl Iterator<Item = &Gone> {
    let from = f.gone.partition_point(|g| g.t as f64 <= t - back as f64);
    f.gone[from..].iter().take_while(move |g| g.t as f64 <= t).filter(|g| g.late.is_some() || g.mark == Mark::Bad)
}
/// Why it was missed, for people.
pub fn why(g: &Gone) -> String {
    match g.late {
        Some(ms) => format!("Too late by {:.1} s", (ms as f64 / 1000.).max(0.1)),
        None if g.why.is_empty() => "Missed".into(),
        None => format!("Missed: {}", g.why),
    }
}
/// Whether the lane goes on: a minute after its last minion the count says nothing about now.
pub fn in_lane(f: &Farm, t: f64) -> bool {
    f.gone.last().is_some_and(|g| t < (g.t + 60_000) as f64)
}
/// Up to a moment: got, missed without a try, tried too late.
pub fn tally(f: &Farm, t: f64) -> [usize; 3] {
    let mut n = [0; 3];
    for g in f.gone.iter().take_while(|g| g.t as f64 <= t) {
        match (g.late, g.mark) {
            (Some(_), _) => n[2] += 1,
            (_, Mark::Good) => n[0] += 1,
            (_, Mark::Bad) => n[1] += 1,
            _ => {}
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: Who = 0x4000_0001;
    const B: Who = 0x4000_0002;

    fn farm() -> Farm {
        let gone = |t, mark, why: &str, late| Gone { t, unit: A, at: [0, 0], mark, why: why.into(), late };
        Farm {
            enough: vec![(A, vec![(1000, 65), (2000, 90)])],
            next: vec![Next { t: 1000, t1: 3000, hits: vec![(A, 2500, false), (B, 3500, true), (A, 4500, true)] }],
            gone: vec![
                gone(1000, Mark::Good, "", None),
                gone(2000, Mark::Bad, "you did not hit it", None),
                gone(3000, Mark::Unsure, "", Some(40)),
                gone(4000, Mark::None, "", None),
            ],
            ..Default::default()
        }
    }
    #[test]
    fn the_count_goes_when_the_lane_is_over() {
        let f = farm();
        assert_eq!([0., 63_999., 64_000.].map(|t| in_lane(&f, t)), [true, true, false]);
        assert!(!in_lane(&Farm::default(), 0.));
    }
    #[test]
    fn the_clock_fills_until_the_attack_begins() {
        let f = farm();
        assert!(next(&f, 999.).is_empty() && next(&f, 3000.).is_empty());
        let at = |t| next(&f, t).iter().map(|h| (h.unit, h.kills, h.share, h.now)).collect::<Vec<_>>();
        assert_eq!(at(1500.), [(A, false, Some(0.5), false), (B, true, None, false)], "one that wants two attacks has one clock");
        assert_eq!(at(2400.)[0], (A, false, Some(0.95), true));
        assert_eq!(at(2900.)[0].2, Some(1.));
    }
    #[test]
    fn enough_holds_until_it_changes() {
        let f = farm();
        assert_eq!([(A, 999.), (A, 1000.), (A, 2500.), (B, 2500.)].map(|(u, t)| enough(&f, u, t)), [None, Some(65), Some(90), None]);
    }
    #[test]
    fn the_health_turns_gold_when_it_is_time() {
        // B is to be hit from 3.5 s on; A once before its last hit at 4.5 s
        let mut f = farm();
        f.next[0].t1 = 5000;
        let at = |unit, hp, t| ripe(Some(&f), unit, hp, 60, t);
        assert_eq!([3300., 3400.].map(|t| at(B, 60, t)), [false, true], "one attack would kill it all the while");
        assert_eq!([61, 62].map(|hp| at(B, hp, 3400.)), [true, false]);
        assert!(!at(A, 60, 2500.), "that is not its last hit yet");
        // others take some of A before the attack lands: 90 is low enough then
        assert_eq!([91, 92].map(|hp| at(A, hp, 4400.)), [true, false]);
        assert!(!at(B, 60, 5000.), "the list has nothing any more");
        // no list, or the lane is over: one attack
        assert_eq!([60, 61].map(|hp| ripe(None, B, hp, 60, 3300.)), [true, false]);
        assert!(at(B, 60, 64_000.));
    }
    #[test]
    fn what_became_of_them() {
        let f = farm();
        let said = |t| missed(&f, t, 1500).map(why).collect::<Vec<_>>();
        assert_eq!(
            (said(1999.), said(3000.), said(3500.)),
            (vec![], vec!["Missed: you did not hit it".to_string(), "Too late by 0.1 s".into()], vec!["Too late by 0.1 s".into()])
        );
        assert_eq!([500., 2000., 9000.].map(|t| tally(&f, t)), [[0, 0, 0], [1, 1, 0], [1, 1, 1]]);
    }

    /// Champion 0 attacks A at 1, 2 and 3 s and B at 4 s: 60 each time, 20 more on a new one; the third is a critical hit.
    fn game() -> Replay {
        let hit = |t, to, amount, kind, crit| Hit { t, by: 0, to, amount, kind, crit };
        let attack = |t, on| Attack { t, target: Some(on), fired: Some(t + 200), hit: Some(t + 300), stopped: None, slot: Some(SLOT_ATTACK), spell: None };
        let unit = |id, hp: &[(Ms, i32)], gone| Unit {
            id,
            kind: UnitKind::Melee,
            team: Team::Red,
            name: None,
            owner: None,
            born: 0,
            gone,
            killer: gone.map(|_| 0),
            legs: vec![Leg { t: 0, speed: 0, path: vec![[0, 0]], dash: false }],
            hp: Steps::new(hp.iter().copied()),
            hp_max: Steps::new([(0, 465)]),
            strikes: Marks::default(),
            starts: Marks::default(),
            slots: vec![],
            windups: vec![],
            walked: 0,
            seen: [vec![], vec![]],
        };
        let s = Segment {
            champions: vec![Champion { attacks: vec![attack(1000, A), attack(2000, A), attack(3000, A), attack(4000, B)], ..Default::default() }],
            units: vec![unit(A, &[(0, 465), (1300, 385), (2300, 325), (3300, 205)], None), unit(B, &[(0, 70), (4300, 0)], Some(4300))],
            ..Default::default()
        };
        let mut hits = vec![hit(1300, A, 60, Hurt::Physical, false), hit(1300, A, 20, Hurt::Magic, false), hit(2300, A, 60, Hurt::Physical, false)];
        hits.extend([hit(2350, A, 60, Hurt::Physical, false), hit(3300, A, 120, Hurt::Physical, true), hit(4300, B, 80, Hurt::Physical, false)]);
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 5000, ..Default::default() }, &Tables::default(), None, Some(&Shown { hits, ..Default::default() }), &[s])).unwrap();
        r
    }
    #[test]
    fn a_last_hit_is_told_once_and_only_to_its_team() {
        let r = game();
        let n = |team, p, since, t| r.last_hits(team, p, since, t);
        assert_eq!([n(None, 0, 4290., 4299.), n(None, 0, 4299., 4310.), n(None, 0, 4310., 4330.)], [0, 1, 0]);
        assert_eq!([n(Some(Team::Blue), 0, 4299., 4310.), n(Some(Team::Red), 0, 4299., 4310.)], [1, 0]);
        assert_eq!(n(None, 1, 4299., 4310.), 0, "somebody else's");
    }
    #[test]
    fn an_attack_takes_what_the_last_ones_took() {
        let r = game();
        let all: Vec<_> = r.all_blows(0).iter().map(|b| (b.on, b.new, b.took, b.crit, b.left, b.killed)).collect();
        // (another shot 50 ms later counts only for attacks of several shots)
        assert_eq!(
            all,
            [
                (A, true, 80, false, Some(465), false),
                (A, false, 60, false, Some(385), false),
                (A, false, 120, true, Some(325), false),
                (B, true, 80, false, Some(70), true)
            ]
        );
        let at = |t| r.takes(0, t).map(|x| (x.last, x.from(A), x.from(B)));
        assert_eq!(at(500.), Some((None, 80, 80)), "before the first one: that one");
        assert_eq!(at(1500.), Some((Some(A), 80, 80)));
        assert_eq!(at(3900.), Some((Some(A), 60, 80)), "a critical hit is no promise");
        assert_eq!(r.takes(1, 1500.), None);
        assert_eq!(r.tried(0).iter().map(|x| x.2).collect::<Vec<_>>(), [Fate::Lived, Fate::Lived, Fate::Lived, Fate::Killed]);
    }
}
