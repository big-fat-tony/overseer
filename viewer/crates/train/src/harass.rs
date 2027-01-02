//! The enemy of a last-hitting round: what it decides ([`Mind`]) becomes orders, and shots that one can get out of as in the dodge trainer. Its spells come back
//! as in the game, whoever plays it.
use crate::book::Shot;
use crate::fight::{Fight, Order};
use crate::game::{Aimed, aside, react, thrown_at};
use crate::manner::{AIMS, LEVELS, Style, manner};
use crate::mind::{Act, Mind};
use crate::spells::{cooldown, icon, ranks};
use crate::stance::View;
use crate::{At, Dice, ahead, far};
use ovr_format::{PLAYERS, Who};
use ovr_scene::Stops;

/// The dodge trainer's level that leaves time like this, by rank. Not its hardest: the eyes are on the minions here.
const LEAVES: [u32; LEVELS as usize] = [2, 4, 6, 8];
/// The round begins without spells.
const PEACE: f64 = 9000.;
/// A shot that would leave no way out is tried again so much later.
const TRIES: f64 = 300.;
/// A minion with so many attacks left to it is one to step up for.
const SOON: f64 = 1.6;

/// Whether the player is stepping up for a last hit: in the windup, or on the way to a minion that is nearly ready.
pub fn steps_up(f: &Fight) -> bool {
    let me = &f.me;
    let soon = |w: Who| f.minion(w).is_some_and(|m| m.lives() && m.red && m.hp <= SOON * me.body.arm.ad);
    if me.winds(f.t()) {
        return me.swings.last().is_some_and(|s| s.on >= PLAYERS as Who);
    }
    if let Order::Attack(w) = me.order {
        return soon(w);
    }
    let (way, now) = (me.walk.goes(), f.t());
    !me.walk.stands()
        && f.of(true).any(|m| {
            let p = m.at(now);
            let d = [p[0] - me.walk.at[0], p[1] - me.walk.at[1]];
            m.hp <= SOON * me.body.arm.ad && far(p, me.walk.at) < me.reach(m.stats.radius) + 200. && d[0] * way[0] + d[1] * way[1] > 0.
        })
}
/// A minion of the player's side stands between, and the shot stops at the first it meets.
pub fn stopped_at(f: &Fight, shot: &Shot, at: At) -> bool {
    shot.area.stops == Stops::AtFirst && f.of(false).any(|m| far(m.at(f.t()), at) < shot.size() + m.stats.radius)
}
pub(crate) fn free(f: &Fight, shot: &Shot, from: At, to: At) -> bool {
    let long = far(from, to);
    shot.round() || shot.area.stops != Stops::AtFirst || (0..(long / 40.) as u32).all(|i| !stopped_at(f, shot, ahead(from, to, f64::from(i) * 40.)))
}

/// A spell of the enemy's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spell {
    pub slot: u8,
    /// Data Dragon's picture; empty: there is none.
    pub icon: &'static str,
    /// 0: not learned.
    pub rank: u32,
    /// Milliseconds until it can be cast; and how much of the whole time that is, 0 to 1.
    pub left: f64,
    pub part: f64,
}
pub struct Harasser {
    pub shots: Vec<Shot>,
    /// When each can be cast again, and for how long it could not.
    ready: Vec<(f64, f64)>,
    mind: Mind,
    pub style: Style,
}
impl Harasser {
    pub fn new(shots: Vec<Shot>, style: Style, dice: &mut Dice) -> Harasser {
        Harasser { ready: vec![(PEACE, 0.); shots.len()], mind: Mind::new(shots.len(), dice), shots, style }
    }
    /// Each of its spells that can be thrown here, as it is at that level.
    pub fn spells(&self, champion: &str, level: u32, now: f64) -> Vec<Spell> {
        let ranks = ranks(champion, &self.shots, level);
        let one = |((s, rank), (at, long)): ((&Shot, u32), &(f64, f64))| {
            let left = if *long > 0. { (at - now).max(0.) } else { 0. };
            Spell { slot: s.slot, icon: icon(s), rank, left, part: if left > 0. { left / long } else { 0. } }
        };
        self.shots.iter().zip(ranks).zip(&self.ready).map(one).collect()
    }
    /// It died, and begins anew.
    pub fn rests(&mut self) {
        self.mind.forgets();
    }
    /// What it does in this step. A shot that it throws comes back, with its rank; its walk is told to `f`.
    pub(crate) fn acts(&mut self, f: &mut Fight, level: u32, dice: &mut Dice, open: &dyn Fn(At, At) -> bool) -> Option<(Aimed, u32)> {
        let now = f.t();
        let own = f.foe.as_ref().filter(|l| l.lives() && now >= l.busy)?;
        let ranks = ranks(own.champion, &self.shots, own.level);
        // (one learned later is ready since then; that it is not known here only makes it come a little sooner)
        let ready: Vec<_> = self.shots.iter().zip(&self.ready).zip(&ranks).map(|((s, r), rank)| (s, (*rank > 0 && now >= r.0).then_some(r.0))).collect();
        let m = manner(level, self.style);
        match self.mind.acts(&View { f, own, other: &f.me }, &m, &ready, dice, open)? {
            Act::Goes(order) => {
                let own = f.foe.as_mut().expect("just seen");
                if own.order != order {
                    own.tell(order, now);
                }
                None
            }
            Act::Casts(i) => {
                let (shot, from) = (&self.shots[i], own.walk.at);
                let to = beside(from, f.me.walk.at, f.me.walk.goes(), AIMS.at(dice.roll()));
                let leaves = react(LEAVES[level.clamp(1, LEVELS) as usize - 1]);
                let Some(a) = thrown_at(shot, now, (from, to), &f.me.walk, leaves, dice, open) else {
                    self.mind.waits(i, now + TRIES);
                    return None;
                };
                let long = cooldown(shot, ranks[i]);
                // (it runs from the end of the cast on, as in the game)
                self.ready[i] = (now + shot.cast + long, long);
                Some((a, ranks[i]))
            }
        }
    }
}
/// So far beside somebody, seen from `from`: to the side that they walk to, or below 0 to the other.
fn beside(from: At, at: At, goes: At, by: f64) -> At {
    let line = [at[0] - from[0], at[1] - from[1]];
    // (`aside` counts to the right)
    let right = line[1] * goes[0] - line[0] * goes[1];
    aside(from, at, if right < 0. { -by } else { by })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::{
        Deed, FOE, Laner, ME, along, how_far,
        tests::{alone, ashe, put},
    };
    use crate::shot::tests::named;
    use ovr_format::UnitKind;
    use ovr_scene::{Area, Timings};
    #[test]
    fn knows_when_the_player_steps_up() {
        let mut f = alone();
        f.me = ashe([1000., 1000.]);
        let m = put(&mut f, UnitKind::Caster, true, [1800., 1000.], 60.);
        assert!(!steps_up(&f));
        f.me.tell(Order::Go([1300., 1000.]), 0.);
        assert!(steps_up(&f), "towards one that is nearly dead");
        f.me.tell(Order::Go([500., 1000.]), 0.);
        assert!(!steps_up(&f), "away from it");
        f.me.tell(Order::Attack(m), 0.);
        assert!(steps_up(&f));
        f.minions[0].hp = 280.;
        assert!(!steps_up(&f), "that one lives much longer");
    }
    #[test]
    fn minions_stop_some_shots() {
        let mut f = alone();
        put(&mut f, UnitKind::Melee, false, [500., 0.], 400.);
        let hook = named("hook");
        let hook = Shot { area: Area { stops: Stops::AtFirst, ..hook.area.clone() }, ..hook };
        assert!(!free(&f, &hook, [0., 0.], [900., 0.]) && free(&f, &hook, [0., 0.], [0., 900.]));
        assert!(free(&f, &named("ball"), [0., 0.], [900., 0.]), "others go through");
    }
    fn against_lux(me: f64, foe: f64) -> Fight {
        let foe = Laner::new(FOE, ("Lux", "Lux"), 1, 335., along(foe), &Timings::default());
        Fight::new(ashe(along(me)), Some(foe), Timings::default())
    }
    /// Plays so many ms on; what it cast, when.
    fn plays(f: &mut Fight, h: &mut Harasser, ms: u32, deeds: &mut Vec<Deed>) -> Vec<(f64, u8)> {
        let (mut dice, mut cast) = (Dice::new(3), vec![]);
        for _ in 0..ms / crate::game::STEP {
            if let Some((x, _)) = h.acts(f, LEVELS, &mut dice, &|_, _| true) {
                cast.push((f.t(), x.live.shot.slot));
                let now = f.t();
                f.foe.as_mut().unwrap().busy = now + 250.;
            }
            f.step(&|_, _| true, deeds);
            f.me.hp = 600.;
        }
        cast
    }
    fn harasser(shots: Vec<Shot>, style: Style) -> Harasser {
        Harasser::new(shots, style, &mut Dice::new(1))
    }
    #[test]
    fn stays_out_of_the_reach_of_the_players_turret() {
        let mut f = against_lux(-2700., -900.);
        f.turrets = crate::turret::Turret::both(&Timings::default());
        put(&mut f, UnitKind::Siege, true, along(-1700.), 1e9);
        let mut h = harasser(vec![named("ball")], Style::Aggressive);
        let mut nearest = f64::MAX;
        for _ in 0..300 {
            plays(&mut f, &mut h, 200, &mut vec![]);
            let at = f.foe.as_ref().unwrap().walk.at;
            assert!(crate::turret::safe(&f.turrets[0], at));
            nearest = nearest.min(how_far(at));
        }
        assert!(nearest < -900., "but comes near: {nearest}");
    }
    #[test]
    fn no_spell_comes_before_its_cooldown_or_its_level() {
        let mut f = against_lux(-300., 500.);
        let mut h = harasser(vec![named("ball"), Shot { slot: 3, ..named("flash") }], Style::Aggressive);
        let mut cast = plays(&mut f, &mut h, 90_000, &mut vec![]);
        assert!(cast.iter().all(|c| c.1 == 0) && h.spells("Lux", 1, f.t()).iter().map(|s| s.rank).eq([1, 0]));
        f.foe.as_mut().unwrap().level = 6;
        cast.extend(plays(&mut f, &mut h, 90_000, &mut vec![]));
        let of = |slot: u8| cast.iter().filter(|c| c.1 == slot).map(|c| c.0).collect::<Vec<f64>>();
        assert!(of(0).len() >= 2 && !of(3).is_empty(), "{cast:?}");
        assert!([0, 3].iter().all(|s| of(*s).windows(2).all(|w| w[1] - w[0] >= 10_000.)) && of(0)[0] >= PEACE);
    }
    #[test]
    fn attacks_the_player_now_and_then_and_more_if_aggressive() {
        let hits = |style| {
            let (mut f, mut h, mut v) = (against_lux(0., 900.), harasser(vec![], style), vec![]);
            plays(&mut f, &mut h, 240_000, &mut v);
            v.iter().filter(|d| matches!(d, Deed::Hit { by: FOE, on: ME, .. })).count()
        };
        let (typical, aggressive) = (hits(Style::Typical), hits(Style::Aggressive));
        assert!(typical >= 2 && typical < 24 && aggressive > typical, "{typical} {aggressive}");
    }
    #[test]
    fn aims_beside_to_the_side_they_walk_to() {
        let to = |goes, by| beside([0., 0.], [0., 700.], goes, by)[0].round();
        assert_eq!([to([300., 0.], 50.), to([-300., 0.], 50.), to([300., 0.], -50.)], [50., -50., -50.]);
    }
}
