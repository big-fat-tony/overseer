//! What a laner does next, drawn from what real ones do in such a situation ([`crate::manner`]): last hits, attacks on healthy minions to pass the time,
//! attacks on the other champion, spells. They see and decide with a delay, and misjudge a little when a minion falls.
//! Drawn and not ruled, for real players do not act on fixed conditions: in the games no moment made them attack every time.
use crate::book::Shot;
use crate::fight::{Fight, Laner, Minion, Order};
use crate::harass::free;
use crate::manner::{FARMS, Manner, PUSHES, THROWN, health, holds, wave};
use crate::reckon::{falls_to, lost, may, soon};
use crate::stance::{Stance, View};
use crate::{At, BODY, Dice, far};
use ovr_format::Who;

/// So often they decide, in ms.
const THINKS: f64 = 25.;
/// What the other one does is seen so much later. About what people need for a choice; assumed.
const SEES: [f64; 2] = [220., 450.];
/// A last hit is seen coming so long before, and they walk so far for it.
const SOON: f64 = 3000.;
/// They are in reach so long before it (games: well in reach a second before).
const READY: f64 = 1200.;
const FETCHES: f64 = 350.;
/// They misjudge when an attack lands by so much, in ms, as a usual deviation. Assumed.
const WRONG: f64 = 40.;
/// They walk up for an attack no longer than this.
const WALKS_UP: f64 = 1500.;
/// An attack that is answered or begun on somebody farther outside the reach comes too late.
const TOO_FAR: f64 = 400.;
/// A minion farther away than this does not count for how the waves are.
const FIGHT: f64 = 1200.;
/// A healthy one is attacked only if the next attack is there again before a last hit: after so many times as long as one takes.
const PASSES: f64 = 1.1;
/// They trust what they see more than what the minions will still do to it: with more health than so many of their attacks take they wait
/// (games: it has 73 to 83 when they attack, about 1.3 times what an attack takes).
const TRUSTS: f64 = 1.4;
/// With little health they begin so much less often, and on somebody with little health so much more: about 7 attacks a minute, not 1.7 (games).
const HURT: f64 = 0.75;
const WEAK: f64 = 1.5;

/// A spell as the mind knows it: which, and since when it can be cast; None: it cannot.
pub type Ready<'a> = (&'a Shot, Option<f64>);
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Goes(Order),
    /// Casts that one of its spells.
    Casts(usize),
}
/// Attacks on the other one, one after another.
#[derive(Clone, Copy)]
struct Run {
    /// Gives up then.
    until: f64,
    /// How many attacks were fired before the next, and how many it has been.
    fired: usize,
    so_far: usize,
}
/// A spell that is ready.
#[derive(Clone, Copy)]
struct Held {
    since: f64,
    until: f64,
    /// It is thrown from there, as a share of its range.
    from: f64,
}
pub struct Mind {
    stance: Stance,
    thinks: f64,
    /// The minions that came near death, whether it goes for them, and how it misjudges them.
    goes_for: Vec<(Who, Option<f64>)>,
    run: Option<Run>,
    /// The last hit on it that was seen, and when it answers one.
    felt: u32,
    answers: Option<f64>,
    /// When it next attacks a healthy minion, and which one it does.
    pushes: f64,
    push: Option<(Who, f64)>,
    held: Vec<Held>,
}
impl Mind {
    pub fn new(spells: usize, dice: &mut Dice) -> Mind {
        Mind { stance: Stance::new(dice), thinks: 0., goes_for: vec![], run: None, felt: 0, answers: None, pushes: 0., push: None, held: vec![Held { since: f64::MIN, until: 0., from: 0. }; spells] }
    }
    /// Begins nothing that it was about to do.
    pub fn forgets(&mut self) {
        (self.run, self.answers, self.push) = (None, None, None);
    }
    /// A spell is tried again so much later.
    pub fn waits(&mut self, spell: usize, until: f64) {
        self.held[spell].until = until;
    }
    /// What `v.own` does now; None: goes on.
    pub fn acts(&mut self, v: &View, m: &Manner, spells: &[Ready], dice: &mut Dice, open: &dyn Fn(At, At) -> bool) -> Option<Act> {
        let now = v.f.t();
        if now < self.thinks || v.own.winds(now) {
            return None;
        }
        self.thinks = now + THINKS;
        if let Some(i) = self.casts(v, m, spells, dice) {
            return Some(Act::Casts(i));
        }
        let begins = self.begins(v, m, dice);
        let order = match self.goes_on(v, m, begins, dice) {
            Some(true) => Order::Attack(v.other.id),
            // (between two attacks it stays near)
            Some(false) => self.stance.walks(v, m, Some((v.other.walk.at, BODY)), dice, open),
            None => self.farms(v, m, dice, open),
        };
        Some(Act::Goes(order))
    }
    fn casts(&mut self, v: &View, m: &Manner, spells: &[Ready], dice: &mut Dice) -> Option<usize> {
        let (now, at, to) = (v.f.t(), v.own.walk.at, v.other.walk.at);
        for (i, (shot, since)) in spells.iter().enumerate() {
            let Some(since) = *since else { continue };
            if self.held[i].since != since {
                let again = crate::spells::cooldown(shot, 1);
                self.held[i] = Held { since, until: since + dice.wait(holds(shot.champion, shot.slot, again, m)), from: dice.between(THROWN[0], THROWN[1]) };
            }
            if now >= self.held[i].until && v.other.lives() && far(at, to) < shot.range() * self.held[i].from && free(v.f, shot, at, to) {
                return Some(i);
            }
        }
        None
    }
    /// Whether it begins to attack the other one now.
    fn begins(&mut self, v: &View, m: &Manner, dice: &mut Dice) -> bool {
        let (now, outside) = (v.f.t(), v.outside());
        let hit = v.f.hits.iter().rev().find(|h| h.on == v.own.id && h.by == v.other.id && h.t > self.felt).map(|h| h.t);
        if let Some(t) = hit {
            // (the blows of one exchange are one reason)
            let new = t > self.felt + 2000;
            self.felt = t;
            if new && self.run.is_none() && dice.roll() < m.answers {
                self.answers = Some(now + dice.between(SEES[0], SEES[1]));
            }
        }
        if self.run.is_some() || !v.other.lives() || outside > TOO_FAR || !may(v.f, v.own, (v.other.walk.at, BODY)) {
            return false;
        }
        if self.answers.is_some_and(|t| now >= t) {
            self.answers = None;
            return true;
        }
        let farms = v.other.swings.last().is_some_and(|s| s.on != v.own.id && s.begins + 600. > now);
        let hurt = health(v.own.hp / v.own.body.hp) == 0;
        let weak = health(v.other.hp / v.other.body.hp) == 0;
        let rate = m.begins(outside) * if farms { FARMS } else { 1. } * if hurt { HURT } else { 1. } * if weak { WEAK } else { 1. };
        dice.roll() < rate * THINKS / 60_000.
    }
    /// Some(true): attacks the other one; Some(false): will again when it can.
    fn goes_on(&mut self, v: &View, m: &Manner, begins: bool, dice: &mut Dice) -> Option<bool> {
        let (now, fired) = (v.f.t(), v.own.swings.iter().filter(|s| s.fired && s.on == v.other.id).count());
        if begins {
            self.run = Some(Run { until: now + v.own.rests(now) + WALKS_UP, fired, so_far: 0 });
        }
        let mut r = self.run?;
        if fired > r.fired {
            let more = m.goes_on[usize::from(r.so_far > 0)];
            r = Run { until: now + v.own.rests(now) + WALKS_UP, fired, so_far: r.so_far + 1 };
            if dice.roll() >= more {
                self.run = None;
                self.stance.stays(v, m);
                return None;
            }
        }
        if now > r.until || !v.other.lives() || !may(v.f, v.own, (v.other.walk.at, BODY)) {
            self.run = None;
            return None;
        }
        self.run = Some(r);
        Some(v.own.rests(now) < THINKS)
    }
    /// Whether it goes for that one, and how wrong it is about it: thrown once for each.
    fn fetches(&mut self, who: Who, farms: f64, dice: &mut Dice) -> Option<f64> {
        if let Some(g) = self.goes_for.iter().find(|g| g.0 == who) {
            return g.1;
        }
        let goes = (dice.roll() < farms).then(|| dice.bell() * WRONG);
        if self.goes_for.len() > 40 {
            self.goes_for.remove(0);
        }
        self.goes_for.push((who, goes));
        goes
    }
    fn farms(&mut self, v: &View, m: &Manner, dice: &mut Dice, open: &dyn Fn(At, At) -> bool) -> Order {
        let (f, own, now) = (v.f, v.own, v.f.t());
        let outside = |x: &Minion| far(x.at(now), own.walk.at) - own.reach(x.stats.radius);
        let near: Vec<&Minion> = f.of(!own.red()).filter(|x| outside(x) < FETCHES && may(f, own, (x.at(now), x.stats.radius))).collect();
        let mut next: Option<(f64, &Minion)> = None;
        for x in &near {
            let Some(ms) = soon(f, own, x, SOON) else { continue };
            let Some(wrong) = self.fetches(x.id, m.farms, dice) else { continue };
            if own.rests(now) < THINKS && x.hp < TRUSTS * own.body.arm.ad && falls_to(f, own, x, wrong) {
                return Order::Attack(x.id);
            }
            // (one that falls before the attack is there keeps nobody from the others)
            if !lost(f, own, x) && next.is_none_or(|n| ms < n.0) {
                next = Some((ms, x));
            }
        }
        if let Some(who) = self.pushing(v, &near, next.map(|n| n.0), dice) {
            return Order::Attack(who);
        }
        let ready = next.filter(|(ms, x)| *ms < READY + outside(x).max(0.) / own.walk.speed * 1000.);
        self.stance.walks(v, m, ready.map(|(_, x)| (x.at(now), x.stats.radius)), dice, open)
    }
    /// A healthy minion to attack, to pass the time and move the wave.
    fn pushing(&mut self, v: &View, near: &[&Minion], last_hit: Option<f64>, dice: &mut Dice) -> Option<Who> {
        let (own, now) = (v.own, v.f.t());
        if let Some((who, until)) = self.push {
            let done = own.swings.last().is_some_and(|s| s.on == who && s.fired && s.fires > until - WALKS_UP);
            if !done && now < until && near.iter().any(|x| x.id == who) {
                return Some(who);
            }
            self.push = None;
            self.pushes = now + dice.wait(60_000. / PUSHES[wave(more(v.f, own))]) - own.body.arm.period;
        }
        if now < self.pushes || own.rests(now) > 0. || last_hit.is_some_and(|ms| ms < PASSES * own.body.arm.period) {
            return None;
        }
        let healthy = near.iter().filter(|x| x.hp > 0.5 * x.stats.hp && far(x.at(now), own.walk.at) < own.reach(x.stats.radius) + 60.);
        let who = healthy.min_by(|a, b| a.hp.total_cmp(&b.hp))?.id;
        self.push = Some((who, now + WALKS_UP));
        Some(who)
    }
}
/// So many minions more has the side of `l`.
fn more(f: &Fight, l: &Laner) -> i32 {
    let n = |red| f.of(red).filter(|m| far(m.at(f.t()), l.walk.at) < FIGHT).count() as i32;
    n(l.red()) - n(!l.red())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::{Deed, FOE, ME, Took, along, tests::{ashe, put}};
    use crate::manner::{LEVELS, Style, manner};
    use crate::spells::Kind;
    use ovr_format::UnitKind;
    use ovr_scene::Timings;

    fn lane(me: f64, foe: f64) -> Fight {
        let foe = Laner::new(FOE, ("Lux", "Lux"), 1, 335., along(foe), &Timings::default());
        Fight::new(ashe(along(me)), Some(foe), Timings::default())
    }
    fn view(f: &Fight) -> View<'_> {
        View { f, own: f.foe.as_ref().unwrap(), other: &f.me }
    }
    /// How often of 400 throws it is so.
    fn often(is: impl Fn(&mut Mind, &mut Dice) -> bool) -> f64 {
        let n = (0..400).filter(|i| { let mut d = Dice::new(*i); let mut m = Mind::new(0, &mut d); m.pushes = 1e9; is(&mut m, &mut d) }).count();
        n as f64 / 400.
    }
    #[test]
    fn goes_for_about_as_many_last_hits_as_its_rank() {
        for level in [1, LEVELS] {
            let m = manner(level, Style::Typical);
            let share = often(|mind, dice| mind.fetches(7, m.farms, dice).is_some() && mind.fetches(7, 0., dice).is_some());
            assert!((share - m.farms).abs() < 0.07, "{share}: decided once for each");
        }
    }
    #[test]
    fn takes_a_last_hit_only_when_its_attack_is_enough() {
        let m = Manner { farms: 1., ..manner(2, Style::Typical) };
        let takes = |hp: f64| {
            let mut f = lane(-3000., 500.);
            let x = put(&mut f, UnitKind::Caster, false, along(0.), hp);
            often(|mind, dice| mind.acts(&view(&f), &m, &[], dice, &|_, _| true) == Some(Act::Goes(Order::Attack(x))))
        };
        assert_eq!([takes(50.), takes(200.)], [1., 0.]);
    }
    #[test]
    fn passes_the_time_with_healthy_minions_but_not_before_a_last_hit() {
        let mut f = lane(-3000., 500.);
        let x = put(&mut f, UnitKind::Caster, false, along(0.), 280.);
        let (v, mut dice) = (view(&f), Dice::new(1));
        let mut mind = Mind::new(0, &mut dice);
        let near: Vec<&Minion> = f.minions.iter().collect();
        assert_eq!(mind.pushing(&v, &near, Some(300.), &mut dice), None);
        assert_eq!(mind.pushing(&v, &near, None, &mut dice), Some(x));
        assert_eq!(mind.pushing(&v, &near, Some(300.), &mut dice), Some(x), "goes through with it");
    }
    #[test]
    fn begins_as_often_as_the_measured_ones() {
        let rate = |away: f64, style| {
            let (f, m) = (lane(-300., away), manner(2, style));
            let (mut dice, mut mind, v) = (Dice::new(4), Mind::new(0, &mut Dice::new(1)), view(&f));
            (0..240_000).filter(|_| mind.begins(&v, &m, &mut dice)).count() as f64 / (240_000. * THINKS / 60_000.)
        };
        let (near, aggressive, away) = (rate(400., Style::Typical), rate(400., Style::Aggressive), rate(1500., Style::Typical));
        assert!((near - 6.5).abs() < 1. && aggressive > near && away == 0., "{near} {aggressive} {away}");
    }
    #[test]
    fn answers_some_attacks_but_not_at_once() {
        let mut f = lane(-300., 500.);
        f.now = 5000;
        f.hits.push(Took { t: 4990, by: ME, on: FOE, much: 50., kind: Kind::Physical });
        let m = Manner { answers: 1., ..manner(2, Style::Typical) };
        let (mut dice, mut mind) = (Dice::new(4), Mind::new(0, &mut Dice::new(1)));
        assert!(!mind.begins(&view(&f), &m, &mut dice), "first it has to see it");
        f.now = 5000 + SEES[1] as u32;
        assert!(mind.begins(&view(&f), &m, &mut dice));
        assert!((0..40).all(|_| !mind.begins(&view(&f), &m, &mut dice)), "once");
    }
    #[test]
    fn a_run_goes_on_as_often_as_drawn_and_ends() {
        let m = Manner { goes_on: [1., 0.], ..manner(2, Style::Typical) };
        let mut f = lane(-100., 300.);
        let (mut dice, mut mind, mut v) = (Dice::new(4), Mind::new(0, &mut Dice::new(1)), vec![]);
        let mut begins = true;
        for _ in 0..1000 {
            let now = f.t();
            let on = (!view(&f).own.winds(now)).then(|| mind.goes_on(&view(&f), &m, std::mem::take(&mut begins), &mut dice));
            if let Some(on) = on {
                f.foe.as_mut().unwrap().tell(if on == Some(true) { Order::Attack(ME) } else { Order::Stand }, now);
            }
            f.step(&|_, _| true, &mut v);
        }
        assert_eq!(v.iter().filter(|d| matches!(d, Deed::Fired { by: FOE, .. })).count(), 2);
        assert!(mind.run.is_none());
    }
    #[test]
    fn holds_a_spell_for_a_while_and_casts_it_once_in_range() {
        let ball = crate::shot::tests::named("ball");
        let m = manner(2, Style::Typical);
        let mut dice = Dice::new(2);
        let mut mind = Mind::new(1, &mut dice);
        let mut f = lane(-300., 300.);
        assert_eq!(mind.casts(&view(&f), &m, &[(&ball, None)], &mut dice), None, "not ready");
        mind.casts(&view(&f), &m, &[(&ball, Some(0.))], &mut dice);
        let until = mind.held[0].until;
        assert!(until > 0.);
        f.now = until as u32 + 5;
        assert_eq!(mind.casts(&view(&f), &m, &[(&ball, Some(0.))], &mut dice), Some(0));
        f.me.walk.at = along(-3000.);
        assert_eq!(mind.casts(&view(&f), &m, &[(&ball, Some(0.))], &mut dice), None, "too far");
    }
}
