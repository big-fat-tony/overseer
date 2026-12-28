//! Would their hook reach me right now, or is somebody in its way?
use super::{foes, team_of};
use crate::{Replay, UnitNow};
use ovr_format::*;

/// A spell that ends at the first it hits, as the game's data has it (`ovr_motion::throws`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throw {
    pub slot: u8,
    pub range: f64,
    /// Half as wide as what flies.
    pub half: f64,
    /// Walls stop it too.
    pub walls: bool,
}
/// Half of a body, more or less. (Big monsters are wider: at their edges they are missed.)
const BODY: f64 = 60.;
/// A spell this close to ready counts as ready.
const SOON: Ms = 500;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hook {
    pub by: u8,
    pub slot: u8,
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// Nobody is in its way, or it can be aimed past them and still hit.
    pub open: bool,
    /// Only so: somebody stands on the straight way.
    pub aside: bool,
    /// Only a jungle monster is.
    pub monster: bool,
    /// Only a wall is.
    pub wall: bool,
}

/// Is `q` in the way of a hook from `a` to `b` that hits so far to each side?
fn blocks(a: [f64; 2], b: [f64; 2], q: [f64; 2], wide: f64) -> bool {
    let d = (b[0] - a[0]).hypot(b[1] - a[1]);
    if d < 1. {
        return false;
    }
    let (u, v) = ([(b[0] - a[0]) / d, (b[1] - a[1]) / d], [q[0] - a[0], q[1] - a[1]]);
    let along = v[0] * u[0] + v[1] * u[1];
    0. < along && along < d - 30. && (v[0] * u[1] - v[1] * u[0]).abs() < wide
}

/// Is there an aim from `a` that still hits at `b` and gets by all of `q`? It hits so far to each side: at `b`, and of those in its way. Of what it could
/// just touch at `b` only `SURE` counts.
fn past(a: [f64; 2], b: [f64; 2], q: &[[f64; 2]], wide: f64) -> bool {
    let d = (b[0] - a[0]).hypot(b[1] - a[1]).max(1.);
    let side = [(b[1] - a[1]) / d, (a[0] - b[0]) / d];
    (-AIMS..=AIMS).any(|i| {
        let off = f64::from(i) / f64::from(AIMS) * SURE * wide;
        let at = [b[0] + off * side[0], b[1] + off * side[1]];
        q.iter().all(|q| !blocks(a, at, *q, wide))
    })
}
const AIMS: i32 = 6;
const SURE: f64 = 0.7;

/// Would this unit stop a hook thrown at somebody of `team`? Minions of theirs, and jungle monsters they see.
fn stops(u: &UnitNow, team: Team) -> bool {
    use UnitKind::*;
    match u.unit.kind {
        Melee | Caster | Siege | Super => u.unit.team == team,
        Monster | SmallMonster | Dragon | Baron | Herald | Grub | Scuttle => u.unit.team == Team::Neutral && u.seen[usize::from(team == Team::Red)],
        _ => false,
    }
}

type Wall<'a> = &'a dyn Fn([f64; 2], [f64; 2]) -> bool;

impl Replay {
    /// Every hook that is ready, in reach of `me` and thrown by somebody the team sees. `throws`: of a champion, by its name in small letters;
    /// `wall`: is there one between two places?
    pub fn hooks(&self, me: u8, t: f64, throws: &dyn Fn(&str) -> Vec<Throw>, wall: Wall) -> Vec<Hook> {
        let (ms, Some(m)) = (t.max(0.) as Ms, self.meta()) else { return vec![] };
        let of = |p: u8| m.players.get(usize::from(p)).map_or(vec![], |x| throws(&x.champion.to_lowercase()));
        let theirs: Vec<(u8, Throw)> = foes(me).flat_map(|p| of(p).into_iter().map(move |k| (p, k))).collect();
        if theirs.is_empty() {
            return vec![];
        }
        let sees = |p: u8| self.champions(t).iter().any(|c| c.player == p && c.seen_by_enemy);
        let ready = theirs.iter().filter(|(p, k)| self.key_left(*p, k.slot, ms).is_some_and(|left| left < SOON) && sees(*p));
        ready.filter_map(|(p, k)| self.in_way(*p, me, t, k, wall)).collect()
    }
    /// What a throw of `by` at `me` would meet; None: one of them is dead, or it does not get there.
    pub fn in_way(&self, by: u8, me: u8, t: f64, k: &Throw, wall: Wall) -> Option<Hook> {
        let all = self.champions(t);
        let at = |p: u8| all.iter().find(|c| c.player == p && !c.dead).map(|c| c.at);
        let (from, to) = (at(by)?, at(me)?);
        if (from[0] - to[0]).hypot(from[1] - to[1]) > k.range + BODY {
            return None;
        }
        let shuts = |q: [f64; 2]| blocks(from, to, q, k.half + BODY);
        let pals = all.iter().filter(|x| team_of(x.player) == team_of(me) && x.player != me && !x.dead).map(|x| x.at);
        let (minions, monsters): (Vec<_>, Vec<_>) = self.units(t).filter(|u| stops(u, team_of(me))).partition(|u| u.unit.team != Team::Neutral);
        let theirs: Vec<_> = pals.chain(minions.iter().map(|u| u.at)).collect();
        let all: Vec<_> = theirs.iter().copied().chain(monsters.iter().map(|u| u.at)).collect();
        let straight = all.iter().any(|q| shuts(*q));
        let free = !straight || past(from, to, &all, k.half + BODY);
        let monster = !free && !theirs.iter().any(|q| shuts(*q));
        let wall = free && k.walls && wall(from, to);
        Some(Hook { by, slot: k.slot, from, to, open: free && !wall, aside: free && straight, monster, wall })
    }
}

#[test]
fn who_is_in_the_way() {
    let (a, b) = ([0., 0.], [1000., 0.]);
    assert!(blocks(a, b, [500., 129.], 130.) && !blocks(a, b, [500., 131.], 130.));
    assert!(!blocks(a, b, [980., 0.], 130.) && !blocks(a, b, [-10., 0.], 130.) && !blocks(a, a, [0., 0.], 130.));
}
#[test]
fn a_hook_can_be_aimed_past_one() {
    let (a, b) = ([0., 0.], [1000., 0.]);
    assert!(past(a, b, &[[500., 100.]], 130.), "it stands at the edge of the way");
    assert!(!past(a, b, &[[500., 0.]], 130.) && !past(a, b, &[[500., 100.], [500., -100.]], 130.));
}
#[test]
fn minions_of_theirs_and_monsters_they_see_stop_it() {
    let unit = |kind, team| Unit {
        id: 1000,
        kind,
        team,
        name: None,
        owner: None,
        born: 0,
        gone: None,
        killer: None,
        legs: vec![],
        hp: Steps::default(),
        hp_max: Steps::default(),
        strikes: Default::default(),
        starts: Default::default(),
        slots: vec![],
        windups: vec![],
        walked: 0,
        seen: [vec![], vec![]],
    };
    let is = |kind, team, seen| stops(&UnitNow { unit: &unit(kind, team), at: [0.; 2], hp: None, hp_max: None, seen }, Team::Blue);
    assert!(is(UnitKind::Melee, Team::Blue, [true; 2]) && !is(UnitKind::Melee, Team::Red, [true; 2]));
    assert!(is(UnitKind::Monster, Team::Neutral, [true, false]) && !is(UnitKind::Monster, Team::Neutral, [false, true]));
    assert!(is(UnitKind::Scuttle, Team::Neutral, [true; 2]) && !is(UnitKind::WardControl, Team::Blue, [true; 2]));
}
