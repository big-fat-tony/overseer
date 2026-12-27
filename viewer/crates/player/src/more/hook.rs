//! Would their hook reach me right now, or is somebody in its way?
use super::{foes, team_of};
use crate::Replay;
use ovr_format::*;

/// Champion, slot, how far: only spells that stop at the first they hit. In 81 decoded games none of them hit a champion behind a minion.
const HOOKS: [(&str, u8, f64); 6] =
    [("thresh", 0, 1100.), ("blitzcrank", 0, 1080.), ("xerath", 2, 1125.), ("karma", 0, 950.), ("ahri", 2, 1000.), ("velkoz", 0, 1100.)];
/// Half the hook and the body of a minion.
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
        let minion = |k: UnitKind| matches!(k, UnitKind::Melee | UnitKind::Caster | UnitKind::Siege | UnitKind::Super);
        throws
            .map(|c| {
                let pals = all.iter().filter(|x| team_of(x.player) == team_of(me) && x.player != me && !x.dead).map(|x| x.at);
                let minions = self.units(t).filter(|u| u.unit.team == team_of(me) && minion(u.unit.kind)).map(|u| u.at);
                Hook { by: c.player, from: c.at, to, open: !pals.chain(minions).any(|q| blocks(c.at, to, q)) }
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
