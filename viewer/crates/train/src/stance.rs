//! Where somebody stands in the lane and how they walk there: a wished distance that drifts, gone to in short ways with turns, as real players do.
use crate::fight::{Fight, Laner, Order, along, how_far};
use crate::manner::{ASIDE, FORGETS, Manner, Spread};
use crate::reckon::out_of_turrets;
use crate::{At, BODY, Dice, ahead, far};

/// How far behind the foremost of their minions they stand (games).
const BEHIND: Spread = Spread([-532., -163., 208., 490., 781., 1105., 1251.]);
/// Who is kept at a distance lets them come so much nearer to that front than they would stand by themselves.
const FORWARD: f64 = 250.;
/// Without a wave they wait about here, and nobody waits farther back than that.
const WAITS: f64 = 800.;
const BACK: f64 = 2900.;
/// They stop instead of going another way so often, and for so long, in ms (games: 200 to 300 each time; most stops come from attacks).
const STOPS: f64 = 0.16;
const STOP: [f64; 2] = [200., 300.];
/// A way leads past the place they go to by so much, and beside it by such a turn: nobody stands still on a spot.
const PAST: f64 = 170.;
const TURN: f64 = 0.85;
/// They stand so far inside their reach before a last hit (games: 97 a second before, 138 when they attack).
const READY: f64 = 170.;

/// Somebody, and whom they have against them.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub f: &'a Fight,
    pub own: &'a Laner,
    pub other: &'a Laner,
}
impl View<'_> {
    /// How far outside the other one's reach they are; below 0: inside.
    pub fn outside(&self) -> f64 {
        far(self.own.walk.at, self.other.walk.at) - self.own.reach(BODY)
    }
    /// How far back towards their own side a place is.
    fn back(&self, at: At) -> f64 {
        if self.own.red() { how_far(at) } else { -how_far(at) }
    }
    fn place(&self, back: f64, side: f64) -> At {
        let s = if self.own.red() { back } else { -back };
        let (p, q) = (along(s), along(s + 10.));
        [p[0] + (q[1] - p[1]) / 10. * side, p[1] - (q[0] - p[0]) / 10. * side]
    }
}
/// The share of all that are below, for something spread as [`Dice::bell`].
fn below(x: f64) -> f64 {
    1. / (1. + (-1.702 * x).exp())
}

pub struct Stance {
    /// Where among all the distances, and among the places to the side, they would like to be: both drift.
    ease: f64,
    side: f64,
    looked: f64,
    goes: Order,
    until: f64,
}
impl Stance {
    pub fn new(dice: &mut Dice) -> Stance {
        Stance { ease: dice.bell(), side: dice.bell(), looked: 0., goes: Order::Stand, until: 0. }
    }
    fn drifts(&mut self, now: f64, dice: &mut Dice) {
        let keeps = (-(now - self.looked).max(0.) / FORGETS).exp();
        self.looked = now;
        let more = (1. - keeps * keeps).sqrt();
        (self.ease, self.side) = (self.ease * keeps + more * dice.bell(), self.side * keeps + more * dice.bell());
    }
    /// They feel fine half way to where they are now: after an attack nobody runs back at once (games: 0 away in the middle).
    pub fn stays(&mut self, v: &View, m: &Manner) {
        let away = far(v.own.walk.at, v.other.walk.at) - v.other.reach(BODY);
        let share = m.share(away, v.other.hp / v.other.body.hp);
        self.ease = (self.ease + (share / (1. - share)).ln() / 1.702) / 2.;
    }
    /// Where they would like to be.
    pub fn wish(&self, v: &View, m: &Manner) -> At {
        let (share, side) = (below(self.ease), self.side * ASIDE);
        let front = v.f.of(v.own.red()).map(|x| v.back(x.at(v.f.t()))).fold(f64::MAX, f64::min);
        let wave = if front == f64::MAX { WAITS } else { front + BEHIND.at(share) };
        let back = if v.other.lives() {
            let at = v.other.walk.at;
            let away = v.other.reach(BODY) + m.away(share, v.other.hp / v.other.body.hp);
            (v.back(at) + (away * away - side * side).max(0.).sqrt()).max(wave - FORWARD)
        } else {
            wave
        };
        // (back until no turret reaches them)
        let clear = |b: &f64| out_of_turrets(v.f, v.own.red(), v.place(*b - 60., 0.)) && out_of_turrets(v.f, v.own.red(), v.place(*b, side));
        let back = back.min(BACK);
        v.place((0..60).map(|i| back + 40. * f64::from(i)).find(clear).unwrap_or(back), side)
    }
    /// What they do next to get where they wish. `ready`: somebody so wide there is to be in reach.
    pub fn walks(&mut self, v: &View, m: &Manner, ready: Option<(At, f64)>, dice: &mut Dice, open: &dyn Fn(At, At) -> bool) -> Order {
        let (now, at) = (v.f.t(), v.own.walk.at);
        self.drifts(now, dice);
        // (an attack in between ends a way)
        if now < self.until && v.own.order == self.goes && (self.goes == Order::Stand || !v.own.walk.stands()) {
            return self.goes;
        }
        let long = m.straight.at(dice.roll());
        if dice.roll() < STOPS {
            (self.goes, self.until) = (Order::Stand, now + dice.between(STOP[0], STOP[1]));
            return self.goes;
        }
        let wish = self.wish(v, m);
        let wish = ready.map_or(wish, |(p, wide)| {
            let reach = v.own.reach(wide) - READY;
            if far(p, wish) > reach { ahead(p, wish, reach) } else { wish }
        });
        let way = (v.own.walk.speed * long / 1000.).min(far(at, wish) + PAST);
        let turn = (wish[0] - at[0]).atan2(wish[1] - at[1]) + dice.bell() * TURN;
        let to = [at[0] + turn.sin() * way, at[1] + turn.cos() * way];
        let fine = |p: At| open(at, p) && out_of_turrets(v.f, v.own.red(), p);
        (self.goes, self.until) = (Order::Go(if fine(to) { to } else { wish }), now + long);
        self.goes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::{FOE, tests::{ashe, put}};
    use crate::manner::{Style, manner};
    use ovr_format::UnitKind;
    use ovr_scene::Timings;

    fn lane(me: f64, foe: f64) -> Fight {
        let foe = Laner::new(FOE, ("Lux", "Lux"), 1, 335., along(foe), &Timings::default());
        Fight::new(ashe(along(me)), Some(foe), Timings::default())
    }
    fn usual() -> Manner {
        manner(2, Style::Typical)
    }
    fn of(f: &Fight, me: bool) -> View<'_> {
        let (a, b) = (&f.me, f.foe.as_ref().unwrap());
        if me { View { f, own: a, other: b } } else { View { f, own: b, other: a } }
    }
    fn calm() -> Stance {
        Stance { ease: 0., side: 0., looked: 0., goes: Order::Stand, until: 0. }
    }
    #[test]
    fn keeps_the_measured_distance_on_either_side() {
        let f = lane(-400., 400.);
        for me in [true, false] {
            let v = of(&f, me);
            let away = far(calm().wish(&v, &usual()), v.other.walk.at) - v.other.reach(BODY);
            assert!((away - usual().away(0.5, 1.)).abs() < 60., "{away}");
        }
    }
    #[test]
    fn goes_back_only_half_the_way_after_an_attack() {
        let (f, mut s) = (lane(0., 800.), calm());
        let v = of(&f, false);
        let away = |s: &Stance| far(s.wish(&v, &usual()), v.other.walk.at);
        let before = away(&s);
        s.stays(&v, &usual());
        assert!(before > 1000. && away(&s) < before - 60. && away(&s) > 800.);
    }
    #[test]
    fn does_not_go_far_before_its_wave() {
        let mut f = lane(-2900., 900.);
        put(&mut f, UnitKind::Melee, true, along(-200.), 400.);
        let s = how_far(calm().wish(&of(&f, false), &usual()));
        assert!((s - (-200. + 490. - FORWARD)).abs() < 5., "{s}");
    }
    #[test]
    fn comes_into_reach_of_a_minion_that_is_nearly_ready() {
        let f = lane(-400., 1500.);
        let (mut dice, mut s) = (Dice::new(2), calm());
        let (m, v) = (along(0.), of(&f, false));
        let goes = (0..200).filter(|_| {
            (s.until, s.ease) = (0., 0.);
            matches!(s.walks(&v, &usual(), Some((m, 48.)), &mut dice, &|_, _| true), Order::Go(p) if far(p, m) < far(v.own.walk.at, m))
        });
        assert!(goes.count() > 150);
    }
    #[test]
    fn what_they_wish_drifts_and_stays_as_spread() {
        let (mut s, mut dice) = (calm(), Dice::new(3));
        let v: Vec<f64> = (0..20_000).map(|i| { s.drifts(f64::from(i) * 100., &mut dice); s.ease }).collect();
        let alike = |after: usize| v.windows(after + 1).map(|w| w[0] * w[after]).sum::<f64>() / v.len() as f64;
        assert!((alike(0) - 1.).abs() < 0.2 && (alike(20) - 0.53).abs() < 0.15 && alike(200).abs() < 0.2);
    }
}
