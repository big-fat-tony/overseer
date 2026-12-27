//! Would their hook reach me right now, or is somebody in its way?
use super::{foes, team_of};
use crate::{Replay, UnitNow};
use ovr_format::*;

/// Champion, slot, how far. Only real hooks: in 71 games they hit 7 of 32 with somebody in the way and 103 of 205 with nobody there, but Ahri's and
/// Karma's shots 17 of 51 then, and of Xerath's and Vel'Koz's there were too few to tell.
const HOOKS: [(&str, u8, f64); 2] = [("thresh", 0, 1100.), ("blitzcrank", 0, 1080.)];
/// Half the hook and the body of a minion. (Big monsters are wider: at their edges they are missed.)
const WIDTH: f64 = 130.;
/// Two bodies, more or less.
const BODY: f64 = 60.;
/// A spell this close to ready counts as ready.
const SOON: Ms = 500;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hook {
    pub by: u8,
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// Nobody is in its way.
    pub open: bool,
    /// Only a jungle monster is.
    pub monster: bool,
}

/// Is `q` in the way of a hook from `a` to `b`?
fn blocks(a: [f64; 2], b: [f64; 2], q: [f64; 2]) -> bool {
    let d = (b[0] - a[0]).hypot(b[1] - a[1]);
    if d < 1. {
        return false;
    }
    let (u, v) = ([(b[0] - a[0]) / d, (b[1] - a[1]) / d], [q[0] - a[0], q[1] - a[1]]);
    let along = v[0] * u[0] + v[1] * u[1];
    0. < along && along < d - 30. && (v[0] * u[1] - v[1] * u[0]).abs() < WIDTH
}

/// Would this unit stop a hook thrown at somebody of `team`? Minions of theirs, and jungle monsters they see.
fn stops(u: &UnitNow, team: Team) -> bool {
    use UnitKind::*;
    match u.unit.kind {
        Melee | Caster | Siege | Super => u.unit.team == team,
        Monster | SmallMonster | Dragon | Baron | Herald | Grub | Scuttle => u.unit.team == Team::Neutral && u.seen[usize::from(team == Team::Red)],
        _ => false,
    }
}

impl Replay {
    /// Every hook that is ready, in reach of `me` and thrown by somebody the team sees.
    pub fn hooks(&self, me: u8, t: f64) -> Vec<Hook> {
        let (ms, Some(m)) = (t.max(0.) as Ms, self.meta()) else { return vec![] };
        let has = |p: u8| m.players.get(p as usize).and_then(|x| HOOKS.iter().find(|k| k.0 == x.champion.to_lowercase()));
        if !foes(me).any(|p| has(p).is_some()) {
            return vec![];
        }
        let all = self.champions(t);
        let Some(to) = all.iter().find(|c| c.player == me && !c.dead).map(|c| c.at) else { return vec![] };
        let throws = all.iter().filter(|c| foes(me).contains(&c.player) && !c.dead && c.seen_by_enemy).filter(|c| {
            let far = (c.at[0] - to[0]).hypot(c.at[1] - to[1]);
            has(c.player).is_some_and(|k| far <= k.2 + BODY && self.key_left(c.player, k.1, ms).is_some_and(|left| left < SOON))
        });
        throws
            .map(|c| {
                let pals = all.iter().filter(|x| team_of(x.player) == team_of(me) && x.player != me && !x.dead).map(|x| x.at);
                let (minions, monsters): (Vec<_>, Vec<_>) = self.units(t).filter(|u| stops(u, team_of(me))).partition(|u| u.unit.team != Team::Neutral);
                let shut = pals.chain(minions.iter().map(|u| u.at)).any(|q| blocks(c.at, to, q));
                let monster = !shut && monsters.iter().any(|u| blocks(c.at, to, u.at));
                Hook { by: c.player, from: c.at, to, open: !shut && !monster, monster }
            })
            .collect()
    }
}

#[test]
fn who_is_in_the_way() {
    let (a, b) = ([0., 0.], [1000., 0.]);
    assert!(blocks(a, b, [500., 129.]) && !blocks(a, b, [500., 131.]));
    assert!(!blocks(a, b, [980., 0.]) && !blocks(a, b, [-10., 0.]) && !blocks(a, a, [0., 0.]));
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
