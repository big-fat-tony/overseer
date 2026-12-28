//! What the minion waves of a lane do, and what to do about it: pushing, crashing, coming, frozen, neutral. The rules and their numbers are those of
//! the coach for the bottom lane, here for every lane and worked out as the game goes.
//! Read from the minions at that second and the ones before it, never from what comes after, and only from what the player's team sees: where their
//! minions out of sight could make it another word, it is not known.
use crate::farm::is_lane_minion;
use crate::more::{foes, team_of};
use crate::now::ChampionNow;
use crate::replay::on_legs;
use crate::Replay;
use ovr_format::*;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Where the two long lanes turn.
const TOP_CORNER: P = [1700., 12_900.];
const BOT_CORNER: P = [12_900., 1700.];
/// Minions this close to a turret are at it once it has aimed at one of them, and until so long after.
const TURRET: f64 = 1000.;
const AIMED_MS: Ms = 1000;
/// Minions this close to where the waves meet are in the fight; fronts this close have met.
const FIGHT: f64 = 1200.;
const MEET: f64 = 900.;
/// Seconds looked back on.
const BACK: u32 = 12;
/// Minions more from which a wave pushes, and down to which it goes on pushing.
const LEAD: i32 = 2;
const STAY: i32 = 1;
/// Minions killed by champions in BACK seconds from which a push is a fast one.
const FAST: usize = 5;
/// With more than this a wave is not held, it goes in.
const HELD: i32 = 3;
/// A held wave moves less than this in BACK seconds, with a champion this close to it.
const STILL: f64 = 450.;
const BY: f64 = 1500.;
/// The own half and theirs, as shares of the way between the outer turrets, for a held wave; the own half for a freeze.
const OWN: f64 = 0.42;
const THEIRS: f64 = 0.58;
const FREEZE_OWN: f64 = 0.45;
/// Closer to the own turret than this it is no freeze.
const FREEZE_FROM: f64 = 700.;
/// Their minions more than ours that make a freeze; with more it has to be trimmed first.
const FREEZE: std::ops::RangeInclusive<i32> = 4..=6;
/// Farther from the lane than this is not in it; so far behind an outer turret still is.
const OFF: f64 = 1500.;
const BEHIND: f64 = 1800.;
/// A new state counts once it has stood so many seconds.
const SHORT: usize = 4;
/// A line stands at least so long, s, and the next one must have been true for a moment.
const READ: u32 = 5;
const HOLDS: u32 = 2;
/// The minions of one wave leave the base within this time; the next wave comes later.
const WAVE_MS: Ms = 10_000;
/// Their minion that died where nobody saw it is not known to be dead for so long.
const UNSURE_MS: Ms = 30_000;
/// The lane as the coach sees it: from here on, until its first outer turret falls, at the latest until then.
const FROM: u32 = 90;
const TO: u32 = 14 * 60;

type P = [f64; 2];
/// Ours, place along the lane, born, seen.
type Minion = (bool, f64, Ms, bool);
pub const LANES: [Lane; 3] = [Lane::Top, Lane::Mid, Lane::Bot];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// No two minions fight: the waves are on their way.
    Apart,
    /// Their minions out of sight could make it one thing or another.
    Unknown,
    Even,
    SlowPush,
    FastPush,
    /// Our minions are at their turret.
    Crash,
    Coming,
    /// Their champions push it fast.
    ComingFast,
    /// Their minions are at our turret.
    AtOurs,
    /// The waves stand still on our half with theirs a little bigger, and one of us is there.
    Hold,
    /// The same on their half.
    Held,
}
/// Which way it goes next, for the player. A wave that crashes dies at the turret, and the other one comes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Goes {
    ToThem,
    ToUs,
    Stays,
    /// Neither way, or nobody can tell.
    Open,
}
/// The words for one second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub name: &'static str,
    pub say: &'static str,
    pub goes: Goes,
    pub tone: Tone,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub line: Line,
    /// The way it goes on the map, one unit long; None: it stays, or nobody can tell.
    pub way: Option<P>,
}

/// One second of a lane, seen from one side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Second {
    /// Where the waves meet: units along the lane from our outer turret.
    pub meet: Option<f64>,
    /// Their minions more than ours in the whole lane, up to the last wave in the fight: at least and at most.
    pub extra: [i32; 2],
    at_theirs: bool,
    at_ours: bool,
    /// Killed by our champions, by theirs, in the last BACK seconds.
    kills: [usize; 2],
    /// A champion of ours, of theirs, is at the fight.
    by: [bool; 2],
}

/// What there is at a second, for all lanes and both sides.
struct Look<'a> {
    s: u32,
    placed: Vec<Placed<'a>>,
    /// The champions, once somebody asked for them.
    there: OnceCell<Vec<ChampionNow<'a>>>,
}
struct Placed<'a> {
    u: &'a Unit,
    /// Dead by then.
    gone: Option<Ms>,
    lane: Lane,
    along: Along,
}
/// The seconds of a game, each worked out once: for checks that ask for the waves of many players and moments.
pub struct Lanes<'a> {
    r: &'a Replay,
    ways: Option<Ways>,
    /// By second: for blue's side and for red's, by place in LANES.
    seconds: Vec<OnceLock<[[Second; 3]; 2]>>,
}
impl Lanes<'_> {
    pub fn of(r: &Replay) -> Lanes<'_> {
        Lanes { r, ways: r.ways(), seconds: (0..=r.end() / 1000).map(|_| OnceLock::new()).collect() }
    }
    fn second(&self, me: u8, ways: &Ways, lane: Lane, s: u32) -> Second {
        let work_out = || {
            let look = self.r.look(ways, s);
            [true, false].map(|blue| LANES.map(|l| self.r.second_of(blue, l, ways, &look, false)))
        };
        let i = LANES.iter().position(|l| *l == lane).unwrap_or(0);
        self.seconds.get(s as usize).map_or_else(work_out, |x| *x.get_or_init(work_out))[(me >= 5) as usize][i]
    }
    /// What `Replay::wave` says.
    pub fn wave(&self, me: u8, t: f64) -> Option<Wave> {
        let ways = self.ways.as_ref()?;
        self.r.wave_by(ways, me, t, |lane, s| self.second(me, ways, lane, s))
    }
    /// What `Replay::wave_again` says, with what it remembers.
    pub fn wave_again(&self, memo: &mut Memo, me: u8, t: f64) -> Option<Wave> {
        let ways = self.ways.as_ref()?;
        self.r.wave_again_by(memo, ways, me, t, |lane, s| self.second(me, ways, lane, s))
    }
}

/// The seconds worked out so far, for one side of one game. A second costs a look at every minion near it, and each line looks back on up to 90 of them.
#[derive(Default)]
pub struct Memo {
    /// Game, how much of it is loaded, whether blue's.
    of: Option<(String, Ms, bool)>,
    /// By place in LANES and second.
    seconds: HashMap<(usize, u32), Second>,
}
/// Seconds of the other lanes worked out ahead each time, so that a change of lane costs no more than going on.
const AHEAD: usize = 4;

fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// (units along a lane, distance from it)
type Along = (f64, f64);
const NOWHERE: Along = (0., f64::INFINITY);
/// Units, far more than the last digits of a distance on the map.
const ROUNDING: f64 = 1e-3;

/// A lane as a line from blue's inhibitor turret over the two outer ones to red's.
pub struct Way {
    at: Vec<P>,
    /// How long each piece of it is.
    long: Vec<f64>,
    /// Units along it to blue's outer turret, and from there to red's.
    first: f64,
    pub len: f64,
    /// The outer turrets, blue's and red's.
    outer: [Who; 2],
}
impl Way {
    /// (units along it, distance from it), if that is less than this one's.
    fn along(&self, p: P, than: Along) -> Along {
        let (mut best, mut start) = (than, 0.);
        for (w, l) in self.at.windows(2).zip(&self.long) {
            let (a, b) = (w[0], w[1]);
            let u = (((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (l * l)).clamp(0., 1.);
            let q = [a[0] + u * (b[0] - a[0]), a[1] + u * (b[1] - a[1])];
            // (squares tell enough of what is clearly further off; the exact distance is slow)
            let (rough, most) = ((p[0] - q[0]) * (p[0] - q[0]) + (p[1] - q[1]) * (p[1] - q[1]), best.1 + ROUNDING);
            if rough <= most * most {
                let off = far(p, q);
                if off < best.1 {
                    best = (start + u * l, off);
                }
            }
            start += l;
        }
        best
    }
    /// Units from the outer turret of that side towards the other one; None: not in this lane.
    pub fn from(&self, p: P, blue: bool) -> Option<f64> {
        self.units(self.along(p, NOWHERE), blue)
    }
    fn units(&self, (u, off): Along, blue: bool) -> Option<f64> {
        (off < OFF).then_some(if blue { u - self.first } else { self.len - (u - self.first) })
    }
    /// The way to the other side at that place of the lane.
    fn ahead(&self, u: f64, blue: bool) -> P {
        let mut left = self.first + if blue { u } else { self.len - u };
        let n = self.at.len() - 1;
        let i = (0..n)
            .find(|i| {
                let l = far(self.at[*i], self.at[*i + 1]);
                left -= l;
                left < 0.
            })
            .unwrap_or(n - 1);
        let (a, b, l) = (self.at[i], self.at[i + 1], far(self.at[i], self.at[i + 1]));
        let k = if blue { 1. / l } else { -1. / l };
        [(b[0] - a[0]) * k, (b[1] - a[1]) * k]
    }
}

/// The three lanes of a game.
pub struct Ways([(Lane, Way); 3]);
impl Ways {
    pub fn get(&self, lane: Lane) -> &Way {
        &self.0[LANES.iter().position(|l| *l == lane).unwrap_or(0)].1
    }
    /// The lane whose line is nearest.
    pub fn nearest(&self, p: P) -> Lane {
        self.find(p).0
    }
    /// That lane, and where in it.
    fn find(&self, p: P) -> (Lane, Along) {
        self.0.iter().fold((self.0[0].0, NOWHERE), |best, (l, w)| {
            let x = w.along(p, best.1);
            // (of two as near the first)
            if x.1 < best.1 .1 {
                (*l, x)
            } else {
                best
            }
        })
    }
}

/// Whether the turret aims at one of these, or did a moment ago.
fn aimed(target: &[(Ms, Option<Who>)], t: Ms, is: impl Fn(Who) -> bool) -> bool {
    let last = target.partition_point(|x| x.0 <= t);
    // (a turret also stops between two targets)
    target[..last].iter().enumerate().rev().take(4).any(|(i, x)| x.1.is_some_and(&is) && target[..last].get(i + 1).is_none_or(|y| t < y.0 + AIMED_MS))
}

/// The state of a second if they have so many minions more; `before`: that second and the BACK ones before it.
fn read(s: &Second, before: &[Second], extra: i32, last: State, len: f64) -> State {
    if s.at_theirs {
        return State::Crash;
    }
    if s.at_ours {
        return State::AtOurs;
    }
    let Some(m) = s.meet else { return State::Apart };
    let lead = -extra;
    let still = before.len() > BACK as usize && before.iter().all(|x| x.meet.is_some_and(|y| (y - m).abs() < STILL));
    if still && m < len * OWN && (1..=HELD).contains(&extra) && s.by[0] {
        State::Hold
    } else if still && m > len * THEIRS && (1..=HELD).contains(&lead) && s.by[1] {
        State::Held
    } else if lead >= if matches!(last, State::SlowPush | State::FastPush | State::Held) { STAY } else { LEAD } {
        if s.kills[0] >= FAST {
            State::FastPush
        } else {
            State::SlowPush
        }
    } else if extra >= if matches!(last, State::Coming | State::ComingFast | State::Hold) { STAY } else { LEAD } {
        if s.kills[1] >= FAST {
            State::ComingFast
        } else {
            State::Coming
        }
    } else {
        State::Even
    }
}
/// The states of seconds in a row: a new one counts once it has stood SHORT seconds.
fn settle(v: &[Second], len: f64) -> Vec<State> {
    let (mut raw, mut now) = (vec![], State::Apart);
    let mut out = vec![];
    for (i, s) in v.iter().enumerate() {
        let last = raw.last().copied().unwrap_or(State::Apart);
        let of = |extra| read(s, &v[i.saturating_sub(BACK as usize)..=i], extra, last, len);
        let first = of(s.extra[0]);
        raw.push(if (s.extra[0] + 1..=s.extra[1]).all(|x| of(x) == first) { first } else { State::Unknown });
        if raw.len() >= SHORT && raw[raw.len() - SHORT..].iter().all(|x| *x == raw[i]) {
            now = raw[i];
        }
        out.push(now);
    }
    out
}

fn line(name: &'static str, say: &'static str, goes: Goes, tone: Tone) -> Option<Line> {
    Some(Line { name, say, goes, tone })
}
/// What is written; `down`: their laner is dead and the player is in the lane. The coach words some of it by who is ahead in gold: the player cannot see
/// their gold, so here is what holds for all.
fn words(state: State, s: &Second, extra: i32, len: f64, down: bool) -> Option<Line> {
    use Goes::*;
    let free = |name| line(name, "their laner is dead, crash the wave, then go home", ToThem, Tone::Go);
    match state {
        State::Crash if down => return line("Crash", "their laner is dead, go home now", ToUs, Tone::Go),
        State::Even if down => return free("Neutral"),
        State::SlowPush if down => return free("Slow push"),
        State::FastPush if down => return free("Fast push"),
        State::Held if down => return free("Frozen on their side"),
        _ => {}
    }
    let own_half = s.meet.is_some_and(|m| FREEZE_FROM < m && m < len * FREEZE_OWN) && !s.at_ours;
    if own_half && !matches!(state, State::ComingFast | State::AtOurs | State::Apart | State::Unknown) {
        if FREEZE.contains(&extra) {
            return line("Freeze", "they have 4 extra or more, hold it before your turret", Stays, Tone::Ours);
        }
        if extra > *FREEZE.end() {
            return line("Big slow push to you", "trim it to 4 extra, then freeze", ToUs, Tone::Theirs);
        }
    }
    match state {
        State::Apart => None,
        State::Unknown => line("Not known", "some of their minions are out of sight", Open, Tone::Plain),
        State::Even if extra > 0 => line("Neutral", "they have more minions, it leans to you", ToUs, Tone::Plain),
        State::Even if extra < 0 => line("Neutral", "you have more minions, it leans to them", ToThem, Tone::Plain),
        State::Even => line("Neutral", "nobody is pushing", Open, Tone::Plain),
        State::SlowPush => line("Slow push", "crash it with the next wave", ToThem, Tone::Go),
        State::FastPush => line("Fast push", "get it into the turret", ToThem, Tone::Go),
        State::Crash => line("Crash", "time to go home or move, it bounces back", ToUs, Tone::Go),
        State::Coming => line("Slow push to you", "let it come", ToUs, Tone::Ours),
        State::ComingFast => line("Fast push to you", "take it safely, don't trade in it", ToUs, Tone::Theirs),
        State::AtOurs => line("Crash on you", "last hit under the turret, it bounces back", ToThem, Tone::Theirs),
        State::Hold => line("Short freeze", "only last hit, they have to walk up", Stays, Tone::Ours),
        State::Held => line("Frozen on their side", "push it in", Stays, Tone::Theirs),
    }
}
/// The line that stands at the end: it changes when the next one has been true for HOLDS seconds and the old one has stood for READ.
fn calm(v: &[Option<Line>]) -> Option<Line> {
    let (mut now, mut stood, mut held) = (None, READ, 0);
    for (i, x) in v.iter().enumerate() {
        held = if i > 0 && v[i - 1] == *x { held + 1 } else { 1 };
        stood += 1;
        if *x != now && held >= HOLDS && stood >= READ {
            (now, stood) = (*x, 0);
        }
    }
    now
}

impl Replay {
    /// None: the turrets are not in the file.
    pub fn ways(&self) -> Option<Ways> {
        let of = |l| Some((l, self.way(l)?));
        Some(Ways([of(LANES[0])?, of(LANES[1])?, of(LANES[2])?]))
    }
    fn way(&self, lane: Lane) -> Option<Way> {
        let b = &self.tables()?.buildings;
        let of = |team, kind| b.iter().find(|b| b.lane == lane && b.team == team && b.kind == kind).map(|b| (b.id, b.at.map(f64::from)));
        let [from, blue, red, to] = [
            of(Team::Blue, BuildingKind::Inhibitor)?,
            of(Team::Blue, BuildingKind::Outer)?,
            of(Team::Red, BuildingKind::Outer)?,
            of(Team::Red, BuildingKind::Inhibitor)?,
        ];
        let corner = match lane {
            Lane::Top => Some(TOP_CORNER),
            Lane::Bot => Some(BOT_CORNER),
            _ => None,
        };
        let mut at = vec![from.1, blue.1];
        at.extend(corner);
        at.extend([red.1, to.1]);
        let long: Vec<f64> = at.windows(2).map(|w| far(w[0], w[1])).collect();
        Some(Way { first: long[0], len: long[1..long.len() - 1].iter().sum(), outer: [blue.0, red.0], at, long })
    }
    /// The lane somebody stands in; None: dead, in a base or in the jungle.
    pub fn stands_in(&self, ways: &Ways, h: u8, t: f64) -> Option<Lane> {
        let at = self.champions(t).iter().find(|c| c.player == h && !c.dead)?.at;
        let lane = ways.nearest(at);
        let w = ways.get(lane);
        w.from(at, true).filter(|u| -BEHIND < *u && *u < w.len + BEHIND).map(|_| lane)
    }
    /// Seconds from and to which something is said of a lane: until the first outer turret of it has fallen, not up to a second before.
    pub fn laning(&self, lane: Lane) -> (u32, u32) {
        let falls = |e: &&Event| matches!(e.what, What::Building { kind: BuildingKind::Outer, lane: l, .. } if l == lane);
        let first = self.tables().and_then(|x| x.events.iter().find(falls)).map_or(TO, |e| e.t.div_ceil(1000));
        (FROM, first.min(TO).min(self.end() / 1000))
    }
    /// One second of a lane for the side of `me`. `all`: with their minions and champions nobody of the team sees, for checks.
    pub fn second(&self, me: u8, lane: Lane, ways: &Ways, s: u32, all: bool) -> Second {
        self.second_of(me < 5, lane, ways, &self.look(ways, s), all)
    }
    fn look(&self, ways: &Ways, s: u32) -> Look<'_> {
        Look { s, placed: self.placed(ways, s), there: OnceCell::new() }
    }
    /// The minions there are at that second, or were a moment ago, and where in which lane.
    fn placed(&self, ways: &Ways, s: u32) -> Vec<Placed<'_>> {
        let t = s * 1000;
        let mut out = vec![];
        // (some of the dead are only in the part before)
        let parts = [t.saturating_sub(SEGMENT_MS), t].map(|t| t / SEGMENT_MS);
        for (i, p) in parts.iter().enumerate().filter(|(i, k)| *i == 1 || **k != parts[1]).filter_map(|(i, k)| Some((i, self.parts.get(k)?))) {
            for u in p.s.units.iter().filter(|u| is_lane_minion(u.kind) && u.team != Team::Neutral && u.born < t) {
                let gone = u.gone.filter(|g| *g <= t);
                if gone.is_some_and(|g| g + UNSURE_MS < t) || gone.is_none() && i == 0 {
                    continue;
                }
                if i == 0 && self.parts.get(&parts[1]).is_some_and(|q| q.unit.contains_key(&u.id)) {
                    continue;
                }
                let (lane, along) = ways.find(on_legs(&u.legs, gone.unwrap_or(t) as f64));
                out.push(Placed { u, gone, lane, along });
            }
        }
        out
    }
    /// It depends on the side and not on the player.
    fn second_of<'a>(&'a self, blue: bool, lane: Lane, ways: &Ways, look: &Look<'a>, all: bool) -> Second {
        let w = ways.get(lane);
        let (t, mine) = (look.s * 1000, if blue { Team::Blue } else { Team::Red });
        let eye = !blue as usize;
        let (mut here, mut kills, mut unsure): (Vec<Minion>, _, Vec<Ms>) = (vec![], [0; 2], vec![]);
        let mut names = [vec![], vec![]];
        for Placed { u, gone, along, .. } in look.placed.iter().filter(|p| p.lane == lane) {
            let ours = u.team == mine;
            names[!ours as usize].push(u.id);
            let seen = |t: Ms| ours || all || u.seen[eye].iter().any(|x| x.0 <= t && t < x.1);
            if let Some(g) = *gone {
                if g + BACK * 1000 > t && u.killer.is_some_and(|k| k < PLAYERS as Who && team_of(k as u8) != u.team) {
                    kills[ours as usize] += 1;
                }
                // (the look ends with the minion)
                if !seen(g.saturating_sub(200)) && !seen(g) && !u.killer.is_some_and(|k| k < PLAYERS as Who) {
                    unsure.push(u.born);
                }
            } else {
                here.push((ours, w.units(*along, blue).unwrap_or(f64::NAN), u.born, seen(t)));
            }
        }
        let known = || here.iter().filter(|m| m.3 && !m.1.is_nan());
        let us = known().filter(|m| m.0).map(|m| m.1).fold(f64::NEG_INFINITY, f64::max);
        let them = known().filter(|m| !m.0).map(|m| m.1).fold(f64::INFINITY, f64::min);
        let meet = (them - us < MEET).then_some((us + them) / 2.);
        let near = |u: f64| meet.is_some_and(|m| (u - m).abs() < FIGHT);
        let last = known().filter(|m| near(m.1)).map(|m| m.2).max().map_or(0, |b| b + WAVE_MS);
        let count = |ours: bool, seen: bool| here.iter().filter(|m| m.0 == ours && m.3 == seen && m.2 <= last).count() as i32;
        let least = count(false, true) - count(true, true);
        let hidden = count(false, false) + unsure.iter().filter(|b| **b <= last).count() as i32;
        let turret = |id: Who| self.tables().and_then(|x| x.buildings.iter().find(|b| b.id == id)).map_or(&[][..], |b| &b.target);
        let at = |ours: bool| {
            known().any(|m| m.0 == ours && if ours { m.1 > w.len - TURRET } else { m.1 < TURRET })
                && aimed(turret(w.outer[(ours == blue) as usize]), t, |x| names[!ours as usize].contains(&x))
        };
        // (where the waves do not meet nobody is by them)
        let champions = if meet.is_some() { &look.there.get_or_init(|| self.champions(t as f64))[..] } else { &[] };
        let by = |ours: bool| {
            let mut side =
                champions.iter().filter(|c| !c.dead && if ours { team_of(c.player) == mine } else { team_of(c.player) != mine && (c.seen_by_enemy || all) });
            side.any(|c| w.from(c.at, blue).zip(meet).is_some_and(|(u, m)| -BEHIND < u && u < w.len + BEHIND && (u - m).abs() < BY))
        };
        Second { meet, extra: [least, least + hidden], at_theirs: at(true), at_ours: at(false), kills, by: [by(true), by(false)] }
    }
    /// The seconds from one to another and what is true of each; `all` as in `second`.
    pub fn told(&self, ways: &Ways, me: u8, lane: Lane, from: u32, to: u32, all: bool) -> (Vec<Second>, Vec<Option<Line>>) {
        let v: Vec<Second> = (from..=to).map(|s| self.second(me, lane, ways, s, all)).collect();
        let lines = self.lines(ways, me, lane, from, &v);
        (v, lines)
    }
    /// What is true of each of these seconds, the first of them `from`.
    fn lines(&self, ways: &Ways, me: u8, lane: Lane, from: u32, v: &[Second]) -> Vec<Option<Line>> {
        let w = ways.get(lane);
        let states = settle(v, w.len);
        let dead =
            |h: u8, t: Ms| self.tables().and_then(|x| x.players.get(h as usize)).is_some_and(|p| p.dead.iter().any(|d| d.0 <= t && d.1.is_none_or(|b| t < b)));
        let laner = foes(me).start
            + match lane {
                Lane::Top => 0,
                Lane::Mid => 2,
                _ => 3,
            };
        let there = |t: Ms| self.stands_in(ways, me, t as f64) == Some(lane);
        let lines = v.iter().zip(&states).enumerate().map(|(i, (x, state))| {
            let t = (from + i as u32) * 1000;
            if from + (i as u32) < FROM || dead(me, t) {
                return None;
            }
            let down = dead(laner, t) && there(t);
            let first = words(*state, x, x.extra[0], w.len, down);
            if (x.extra[0] + 1..=x.extra[1]).all(|e| words(*state, x, e, w.len, down) == first) {
                first
            } else {
                words(State::Unknown, x, 0, w.len, false)
            }
        });
        lines.collect()
    }
    /// What to say of a lane for `me`, wherever they are; `all` as in `second`. None: nothing to say, or the lane phase is over.
    pub fn wave_in(&self, ways: &Ways, me: u8, lane: Lane, t: f64, all: bool) -> Option<Wave> {
        self.wave_with(ways, me, lane, t, |lane, s| self.second(me, lane, ways, s, all))
    }
    fn wave_with(&self, ways: &Ways, me: u8, lane: Lane, t: f64, second: impl Fn(Lane, u32) -> Second) -> Option<Wave> {
        let seconds = self.looks_back(lane, (t.max(0.) / 1000.) as u32)?;
        let v: Vec<Second> = seconds.clone().map(|s| second(lane, s)).collect();
        self.wave_of(ways, me, lane, *seconds.start(), &v)
    }
    /// The seconds a line is made from; always from the same one on, so that a jump shows what playing shows.
    fn looks_back(&self, lane: Lane, s: u32) -> Option<std::ops::RangeInclusive<u32>> {
        let (from, to) = self.laning(lane);
        (from <= s && s < to).then_some((s / 30 * 30).saturating_sub(60)..=s)
    }
    fn wave_of(&self, ways: &Ways, me: u8, lane: Lane, from: u32, v: &[Second]) -> Option<Wave> {
        let line = calm(&self.lines(ways, me, lane, from, v))?;
        let sign = match line.goes {
            Goes::ToThem => 1.,
            Goes::ToUs => -1.,
            _ => 0.,
        };
        // (at a turret there may be nobody left to fight)
        let last = v.last()?;
        let at = if last.at_theirs {
            Some(ways.get(lane).len)
        } else if last.at_ours {
            Some(0.)
        } else {
            v.iter().rev().find_map(|x| x.meet)
        };
        let way = at.filter(|_| sign != 0.).map(|m| ways.get(lane).ahead(m, me < 5).map(|x| x * sign));
        Some(Wave { line, way })
    }
    /// The same for the lane `me` stands in.
    pub fn wave(&self, me: u8, t: f64) -> Option<Wave> {
        let ways = self.ways()?;
        self.wave_by(&ways, me, t, |lane, s| self.second(me, lane, &ways, s, false))
    }
    fn wave_by(&self, ways: &Ways, me: u8, t: f64, second: impl Fn(Lane, u32) -> Second) -> Option<Wave> {
        // (by whole seconds, as everything here)
        self.wave_with(ways, me, self.stands_in(ways, me, (t / 1000.).floor() * 1000.)?, t, second)
    }
    /// The same answer as `wave`, for somebody who asks again and again.
    pub fn wave_again(&self, memo: &mut Memo, me: u8, t: f64) -> Option<Wave> {
        let ways = self.ways()?;
        self.wave_again_by(memo, &ways, me, t, |lane, s| self.second(me, lane, &ways, s, false))
    }
    fn wave_again_by(&self, memo: &mut Memo, ways: &Ways, me: u8, t: f64, second: impl Fn(Lane, u32) -> Second) -> Option<Wave> {
        let of = (self.meta()?.game.clone(), self.loaded(), me < 5);
        if memo.of.as_ref() != Some(&of) {
            *memo = Memo { of: Some(of), ..Default::default() };
        }
        let s = (t.max(0.) / 1000.) as u32;
        let stands = self.stands_in(ways, me, (t / 1000.).floor() * 1000.);
        let now = stands.and_then(|lane| {
            let seconds = self.looks_back(lane, s)?;
            let i = LANES.iter().position(|l| *l == lane)?;
            let v: Vec<Second> = seconds.clone().map(|s| *memo.seconds.entry((i, s)).or_insert_with(|| second(lane, s))).collect();
            self.wave_of(ways, me, lane, *seconds.start(), &v)
        });
        let others = LANES.iter().enumerate().filter(|(_, l)| Some(**l) != stands).filter_map(|(i, l)| Some((i, *l, self.looks_back(*l, s)?)));
        let missing: Vec<_> =
            others.flat_map(|(i, l, r)| r.map(move |s| (i, l, s))).filter(|(i, _, s)| !memo.seconds.contains_key(&(*i, *s))).take(AHEAD).collect();
        for (i, lane, s) in missing {
            memo.seconds.insert((i, s), second(lane, s));
        }
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_format::write;

    /// Two minutes of a middle lane that runs straight to the right, the outer turrets at 3000 and 7000. (blue, place, seen by the other side)
    /// `aims`: red's outer turret at the first minion, blue's at the first of red's. Blue's middle laner stands at `me`.
    fn game(minions: &[(bool, i16, bool)], aims: bool, me: Option<i16>, fallen: Option<Ms>) -> Replay {
        with(minions, aims, me, fallen, |_| ())
    }
    fn with(minions: &[(bool, i16, bool)], aims: bool, me: Option<i16>, fallen: Option<Ms>, change: impl Fn(&mut Vec<Unit>)) -> Replay {
        let all = vec![(0, 200_000)];
        let id = |i: usize| 0x4000_0000 + i as Who;
        let first = |blue: bool| minions.iter().position(|m| m.0 == blue).filter(|_| aims).map(id);
        let turret = |n: Who, team, kind, lane, at: Point, target: Option<Who>| Building {
            id: n,
            team,
            kind,
            lane,
            at,
            hp: Steps::default(),
            hp_max: None,
            standing: vec![],
            target: target.map(|t| (0, Some(t))).into_iter().collect(),
            strikes: Marks::default(),
            starts: Marks::default(),
            windups: vec![],
        };
        use BuildingKind::*;
        let mut buildings = vec![];
        for (n, (lane, y)) in [(Lane::Top, 12_000), (Lane::Mid, 5000), (Lane::Bot, 0)].into_iter().enumerate() {
            let mid = lane == Lane::Mid;
            for (i, (team, kind, x, at)) in [
                (Team::Blue, Inhibitor, 1000, None),
                (Team::Blue, Outer, 3000, first(false)),
                (Team::Red, Outer, 7000, first(true)),
                (Team::Red, Inhibitor, 9000, None),
            ]
            .into_iter()
            .enumerate()
            {
                buildings.push(turret((n * 10 + i) as Who, team, kind, lane, [x, y], at.filter(|_| mid)));
            }
        }
        let mut units: Vec<Unit> = minions
            .iter()
            .enumerate()
            .map(|(i, (blue, x, seen))| Unit {
                id: id(i),
                kind: UnitKind::Melee,
                team: if *blue { Team::Blue } else { Team::Red },
                name: None,
                owner: None,
                born: 1000 + i as Ms,
                gone: None,
                killer: None,
                legs: vec![Leg { t: 0, speed: 0, path: vec![[*x, 5000]], dash: false }],
                hp: Steps::default(),
                hp_max: Steps::default(),
                strikes: Marks::default(),
                starts: Marks::default(),
                slots: vec![],
                windups: vec![],
                walked: 0,
                seen: if *seen { [all.clone(), all.clone()] } else { [vec![], vec![]] },
            })
            .collect();
        change(&mut units);
        let part = |k: Ms| {
            let mut champions = vec![Champion::default(); 10];
            champions[2].places = Places::new(&me.map_or(vec![], |x| vec![[x, 5000]; 301]));
            Segment { t0: k * SEGMENT_MS, champions, units: units.clone(), ..Default::default() }
        };
        let events = fallen.map(|t| Event { t, at: None, what: What::Building { kind: Outer, lane: Lane::Mid, team: Team::Red, killer: None } });
        let tables = Tables { players: vec![PlayerTable::default(); 10], buildings, events: events.into_iter().collect(), items: vec![] };
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 120_000, players: vec![Player::default(); 10], ..Default::default() }, &tables, None, None, &[0, 1, 2, 3].map(part)))
            .unwrap();
        r
    }
    fn says(r: &Replay, me: u8) -> Option<(&'static str, Option<P>)> {
        r.wave_in(&r.ways().unwrap(), me, Lane::Mid, 110_000., false).map(|w| (w.line.name, w.way))
    }

    #[test]
    fn places_along_a_lane() {
        let r = game(&[], false, Some(4000), None);
        let ways = r.ways().unwrap();
        let w = ways.get(Lane::Mid);
        assert_eq!((w.len, w.from([4000., 5100.], true), w.from([4000., 5100.], false)), (4000., Some(1000.), Some(3000.)));
        assert_eq!((w.from([4000., 6600.], true), w.ahead(500., true), w.ahead(500., false)), (None, [1., 0.], [-1., 0.]));
        assert_eq!((r.stands_in(&ways, 2, 5000.), r.stands_in(&ways, 3, 5000.)), (Some(Lane::Mid), None));
        assert_eq!(r.stands_in(&game(&[], false, Some(1100), None).ways().unwrap(), 2, 5000.), Some(Lane::Mid));
        assert_eq!(game(&[], false, Some(900), None).wave(2, 110_000.), None, "in the base");
    }
    #[test]
    fn the_nearest_lane_is_the_one_the_exact_distances_say() {
        let ways = game(&[], false, None, None).ways().unwrap();
        // every piece of every lane by itself, as slow as can be
        let slow = |w: &Way, p: P| {
            let (mut best, mut start) = (NOWHERE, 0.);
            for x in w.at.windows(2) {
                let (a, b, l) = (x[0], x[1], far(x[0], x[1]));
                let u = (((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (l * l)).clamp(0., 1.);
                let off = far(p, [a[0] + u * (b[0] - a[0]), a[1] + u * (b[1] - a[1])]);
                if off < best.1 {
                    best = (start + u * l, off);
                }
                start += l;
            }
            best
        };
        let mut found = [0; 3];
        // (a grid with many places as far from two lanes)
        for p in (0..150).flat_map(|x| (0..150).map(move |y| [f64::from(x) * 100., f64::from(y) * 100. + f64::from(x % 3) * 0.1])) {
            let all: Vec<Along> = ways.0.iter().map(|(_, w)| slow(w, p)).collect();
            let i = (0..3).min_by(|a, b| all[*a].1.total_cmp(&all[*b].1)).unwrap();
            assert_eq!(ways.find(p), (LANES[i], all[i]), "{p:?}");
            found[i] += 1;
        }
        assert!(found.iter().all(|n| *n > 1000), "{found:?}");
    }
    #[test]
    fn two_more_push_and_the_other_side_hears_the_opposite() {
        let r = game(&[(true, 4900, true), (true, 4900, true), (true, 4800, true), (false, 5100, true)], false, Some(4000), None);
        assert_eq!(says(&r, 2), Some(("Slow push", Some([1., 0.]))));
        assert_eq!(says(&r, 7), Some(("Slow push to you", Some([1., 0.]))), "the same way on the map");
        assert_eq!(r.wave(2, 110_500.).map(|w| w.line.name), Some("Slow push"), "he stands in it");
        assert_eq!(r.wave(3, 110_500.), None, "nobody knows where that one is");
    }
    #[test]
    fn asked_again_and_again_it_says_the_same() {
        let r = game(&[(true, 4900, true), (true, 4900, true), (true, 4800, true), (false, 5100, true)], false, Some(4000), None);
        let mut memo = Memo::default();
        // on, a jump back, the other side, somebody who stands nowhere
        for (me, s) in (85..119).map(|s| (2, s)).chain([(2, 95), (7, 110), (2, 111), (3, 111)]) {
            assert_eq!(r.wave_again(&mut memo, me, s as f64 * 1000.), r.wave(me, s as f64 * 1000.), "{me} at {s}");
        }
        assert!(r.wave_again(&mut memo, 2, 110_000.).is_some());
        // and from seconds that are worked out once for all of them
        let (lanes, mut memo) = (Lanes::of(&r), Memo::default());
        for (me, s) in (80..119).flat_map(|s| (0..10).map(move |me| (me, s))) {
            let (t, plain) = (f64::from(s) * 1000., r.wave(me, f64::from(s) * 1000.));
            assert_eq!((lanes.wave(me, t), lanes.wave_again(&mut memo, me, t)), (plain, plain), "{me} at {s}");
        }
    }
    #[test]
    fn a_second_is_the_same_whenever_and_for_whomever_it_is_worked_out() {
        let r = game(&[(true, 4900, true), (true, 4800, true), (false, 5100, true), (false, 5200, false)], true, Some(4000), None);
        let ways = r.ways().unwrap();
        let every: Vec<(u32, Lane, u8)> = (60..119).flat_map(|s| LANES.into_iter().flat_map(move |l| [2, 7].map(|me| (s, l, me)))).collect();
        // one table from the first second on, one from the last one back, one from somewhere in between
        let tables = [0, 1, 2].map(|way| {
            let (lanes, mut order) = (Lanes::of(&r), every.clone());
            match way {
                0 => {}
                1 => order.reverse(),
                _ => order.rotate_left(100),
            }
            for (s, l, me) in order {
                lanes.second(me, &ways, l, s);
            }
            lanes
        });
        for (s, l, me) in every {
            let plain = r.second(me, l, &ways, s, false);
            assert_eq!(plain, r.second(me, l, &ways, s, false), "worked out twice");
            assert_eq!(plain, r.second(me - 2, l, &ways, s, false), "for another one of the team");
            assert!(tables.iter().all(|t| t.second(me, &ways, l, s) == plain), "{me} in {l:?} at {s}");
        }
        // (the two sides do not see the same)
        assert_ne!(r.second(2, Lane::Mid, &ways, 110, false), r.second(7, Lane::Mid, &ways, 110, false));
    }
    #[test]
    fn what_nobody_sees_is_not_known() {
        let v =
            |hidden: bool| [(true, 4900, true), (true, 4900, true), (true, 4800, true), (false, 5100, true), (false, 5200, !hidden), (false, 5200, !hidden)];
        assert_eq!(says(&game(&v(false), false, None, None), 2).unwrap().0, "Neutral");
        assert_eq!(says(&game(&v(true), false, None, None), 2), Some(("Not known", None)));
        assert_eq!(says(&game(&v(true), false, None, None), 7).unwrap().0, "Neutral", "they know their own");
        // the front of theirs out of sight: no fight as far as anyone knows
        assert_eq!(says(&game(&[(true, 4900, true), (false, 5100, false)], false, None, None), 2), None);
    }
    #[test]
    fn a_wave_of_later_is_not_known() {
        // the last two of red's come, die or go out of sight at that moment; blue has two more without them
        let v = [(true, 4900, true), (true, 4900, true), (true, 4800, true), (false, 5100, true), (false, 5200, true), (false, 5200, true)];
        let at = |x: Ms, t: f64, change: fn(&mut Unit, Ms)| {
            let r = with(&v, false, None, None, |units| units[4..].iter_mut().for_each(|u| change(u, x)));
            r.wave_in(&r.ways().unwrap(), 2, Lane::Mid, t, false).map(|w| w.line.name)
        };
        type Way = (fn(&mut Unit, Ms), &'static str, &'static str);
        let ways: [Way; 3] = [
            (|u, x| u.born = x, "Slow push", "Neutral"),
            (|u, x| u.gone = Some(x), "Neutral", "Slow push"),
            (|u, x| u.seen = [vec![(0, x)], vec![(0, x)]], "Neutral", "Not known"),
        ];
        for (i, (change, before, after)) in ways.into_iter().enumerate() {
            assert_eq!([at(100_100, 100_000., change), at(100_100, 118_000., change)], [Some(before), Some(after)], "{i}");
        }
    }
    #[test]
    fn a_crash_is_when_the_turret_aims() {
        let v = [(true, 6500, true), (true, 6400, true), (true, 6400, true)];
        assert_eq!(says(&game(&v, true, None, None), 2), Some(("Crash", Some([-1., 0.]))), "next it comes back");
        assert_eq!(says(&game(&v, true, None, None), 7).unwrap().0, "Crash on you");
        assert_eq!(says(&game(&v, false, None, None), 2), None);
    }
    #[test]
    fn four_more_on_your_half_can_be_frozen() {
        let v = |n: usize| [vec![(true, 4200, true)], vec![(false, 4400, true); n]].concat();
        let name = |n| says(&game(&v(n), false, None, None), 2);
        assert_eq!([name(4), name(5), name(7), name(8)].map(|x| x.unwrap().0), ["Slow push to you", "Freeze", "Freeze", "Big slow push to you"]);
        assert_eq!(name(5).unwrap().1, None, "it stays");
        // one or two more, it stands still, and he is there
        assert_eq!(says(&game(&v(3), false, Some(4000), None), 2).unwrap().0, "Short freeze");
        assert_eq!(says(&game(&v(3), false, None, None), 2).unwrap().0, "Slow push to you");
    }
    #[test]
    fn only_while_the_turrets_stand() {
        let v = [(true, 4900, true), (false, 5100, true)];
        assert_eq!(says(&game(&v, false, None, Some(100_000)), 2), None);
        assert_eq!(says(&game(&v, false, None, Some(115_000)), 2), Some(("Neutral", None)));
    }
    #[test]
    fn until_the_turret_falls_and_not_up_to_a_second_less() {
        let v = [(true, 4900, true), (false, 5100, true)];
        let at = |falls, t| {
            let r = game(&v, false, None, Some(falls));
            r.wave_in(&r.ways().unwrap(), 2, Lane::Mid, t, false).is_some()
        };
        assert_eq!([at(110_500, 110_000.), at(110_500, 110_499.), at(110_500, 111_000.)], [true, true, false], "within a second");
        assert_eq!([at(110_000, 109_999.), at(110_000, 110_000.)], [true, false], "on a second");
    }
    #[test]
    fn a_turret_aims_until_it_turns_away() {
        let v = [(1000, Some(7)), (2000, None), (5000, Some(8))];
        assert_eq!([500, 1000, 2900, 3000, 5000, 9000].map(|t| aimed(&v, t, |x| x == 7)), [false, true, true, false, false, false]);
        assert!(aimed(&v, 9000, |x| x == 8));
    }
    #[test]
    fn short_states_and_lines_are_left_out() {
        let s = |crash| Second { meet: Some(2000.), extra: [0, 0], at_theirs: crash, at_ours: false, kills: [0; 2], by: [false; 2] };
        let v: Vec<Second> = [false, false, false, false, true, false, true, true, true, true].map(s).to_vec();
        use State::*;
        assert_eq!(settle(&v, 4000.), [Apart, Apart, Apart, Even, Even, Even, Even, Even, Even, Crash]);
        let l = |c: char| match c {
            'a' => line("a", "", Goes::Open, Tone::Plain),
            'b' => line("b", "", Goes::Open, Tone::Plain),
            _ => None,
        };
        let at = |s: &str| calm(&s.chars().map(l).collect::<Vec<_>>()).map_or("-", |l| l.name);
        assert_eq!(["a", "aa", "aaaaaab", "aaaaaabb", "aabb", "aabbbbb", "aaaaaa..", "aaaaaab."].map(at), ["-", "a", "a", "b", "a", "b", "-", "a"]);
    }
}
