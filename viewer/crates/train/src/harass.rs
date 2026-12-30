//! The enemy of a last-hitting round: stays behind its minions, takes a last hit itself, walks up to attack the player, and throws its skill shots.
//! The better ones wait until the player steps up for a minion. Every shot is one to get out of, as in the dodge trainer.
use crate::aim::{Habit, way};
use crate::book::Shot;
use crate::fight::{Fight, Laner, ME, Order, along, how_far};
use crate::game::{Aimed, thrown};
use crate::spells::{cooldown, icon, ranks};
use crate::turret::safe;
use crate::{At, BODY, Dice, ahead, far};
use ovr_format::{PLAYERS, UnitKind, Who};
use ovr_scene::Stops;

/// How difficult it is: harder from one to the next. Not the level of a champion, that comes with experience.
pub const LEVELS: u32 = 6;
/// What a difficulty is like. It changes neither what a spell does nor how long it takes to come back.
#[derive(Clone, Copy, Debug)]
pub struct Nerves {
    /// So many milliseconds a spell that is ready is forgotten, at most; and between two walks up to attack.
    pub forgets: f64,
    pub trade: f64,
    /// So often a shot waits until the player steps up.
    pub waits: f64,
    /// The dodge trainer's level that aims and leaves time like this. Not its hardest: the eyes are on the minions here.
    pub aims: u32,
}
pub fn nerves(level: u32) -> Nerves {
    let i = level.clamp(1, LEVELS) as usize - 1;
    Nerves {
        forgets: [8000., 6000., 4000., 2500., 1200., 0.][i],
        trade: [20_000., 17_000., 14_000., 11_500., 9500., 8000.][i],
        waits: [0., 0.25, 0.4, 0.55, 0.7, 0.8][i],
        aims: [1, 2, 3, 4, 6, 8][i],
    }
}
/// Between two different spells it takes so long at least. Assumed.
const BETWEEN: f64 = 1500.;
/// A shot that waits for the player waits no longer than this.
const PATIENCE: f64 = 4000.;
/// Walks up for an attack for no longer than this.
const WALKS_UP: f64 = 2600.;
/// The round begins without harassment.
const PEACE: f64 = 9000.;
/// Behind the foremost of its minions it is this far at least.
const BEHIND: f64 = 180.;
/// With so many minions fewer its side is pushed back.
const PUSHED: i32 = 3;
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
fn free(f: &Fight, shot: &Shot, from: At, to: At) -> bool {
    let long = far(from, to);
    shot.round() || shot.area.stops != Stops::AtFirst || (0..(long / 40.) as u32).all(|i| !stopped_at(f, shot, ahead(from, to, f64::from(i) * 40.)))
}

/// Attacking somebody so wide who is there keeps it out of the reach of the player's turret.
fn may(f: &Fight, foe: &Laner, (p, wide): (At, f64)) -> bool {
    let reach = foe.reach(wide);
    let from = if far(p, foe.walk.at) <= reach { foe.walk.at } else { ahead(p, foe.walk.at, reach) };
    f.turrets.iter().all(|t| t.red || safe(t, from))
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
    next_shot: f64,
    /// This one waits for the player to step up, until then.
    waits: Option<f64>,
    next_trade: f64,
    /// Walks up to attack until then, and how many attacks it had made before.
    trades: Option<(f64, usize)>,
    /// Where it goes meanwhile, and when it takes another place.
    spot: At,
    turns: f64,
    side: f64,
}
impl Harasser {
    pub fn new(shots: Vec<Shot>) -> Harasser {
        Harasser { ready: vec![(0., 0.); shots.len()], shots, next_shot: PEACE, waits: None, next_trade: PEACE + 3000., trades: None, spot: along(1500.), turns: 0., side: 0. }
    }
    /// Each of its spells that can be thrown here, as it is at that level.
    pub fn spells(&self, champion: &str, level: u32, now: f64) -> Vec<Spell> {
        let ranks = ranks(champion, &self.shots, level);
        let one = |((s, rank), (at, long)): ((&Shot, u32), &(f64, f64))| {
            let left = (at - now).max(0.);
            Spell { slot: s.slot, icon: icon(s), rank, left, part: if left > 0. { left / long } else { 0. } }
        };
        self.shots.iter().zip(ranks).zip(&self.ready).map(one).collect()
    }
    /// Nothing for some time.
    pub fn rests(&mut self, until: f64) {
        self.next_shot = self.next_shot.max(until);
        self.next_trade = self.next_trade.max(until + 2000.);
        self.trades = None;
    }
    /// What it does in this step. A shot that it throws comes back, with its rank; its walk is told to `f`.
    pub(crate) fn acts(&mut self, f: &mut Fight, difficulty: u32, habit: &Habit, dice: &mut Dice, open: &dyn Fn(At, At) -> bool) -> Option<(Aimed, u32)> {
        let now = f.t();
        let foe = f.foe.as_ref().filter(|l| l.lives() && now >= l.busy)?;
        if foe.winds(now) {
            return None;
        }
        let n = nerves(difficulty);
        if let Some((x, i, rank)) = self.throws(f, foe, n, habit, dice, open) {
            let long = cooldown(&self.shots[i], rank);
            // (it runs from the end of the cast on, as in the game)
            self.ready[i] = (now + self.shots[i].cast + long, long);
            let first = self.ready.iter().zip(ranks(foe.champion, &self.shots, foe.level)).filter(|r| r.1 > 0).map(|r| r.0.0).fold(f64::MAX, f64::min);
            self.next_shot = first.max(now + BETWEEN) + n.forgets * dice.roll();
            (self.waits, self.trades) = (None, None);
            // (not both at once)
            self.next_trade = self.next_trade.max(now + 1500.);
            return Some((x, rank));
        }
        let order = self.walks(f, foe, n, dice, open);
        let foe = f.foe.as_mut().expect("just seen");
        if foe.order != order {
            foe.tell(order, now);
        }
        None
    }
    fn throws(&mut self, f: &Fight, foe: &Laner, n: Nerves, habit: &Habit, dice: &mut Dice, open: &dyn Fn(At, At) -> bool) -> Option<(Aimed, usize, u32)> {
        let now = f.t();
        if now < self.next_shot || !f.me.lives() {
            return None;
        }
        let ranks = ranks(foe.champion, &self.shots, foe.level);
        let ready: Vec<usize> = (0..self.shots.len()).filter(|i| ranks[*i] > 0 && now >= self.ready[*i].0).collect();
        if ready.is_empty() {
            return None;
        }
        let until = *self.waits.get_or_insert_with(|| if dice.roll() < n.waits { now + PATIENCE } else { now });
        if now < until && !steps_up(f) {
            return None;
        }
        let i = ready[dice.pick(ready.len())];
        let shot = &self.shots[i];
        let (from, me) = (foe.walk.at, f.me.walk);
        if far(from, me.at) > shot.range() * 0.95 || !free(f, shot, from, me.at) {
            return None;
        }
        let how = way(n.aims, habit, dice);
        thrown(shot, now, from, &me, (n.aims, how), habit, dice, open).map(|a| (a, i, ranks[i]))
    }
    fn walks(&mut self, f: &Fight, foe: &Laner, n: Nerves, dice: &mut Dice, open: &dyn Fn(At, At) -> bool) -> Order {
        let (now, at, me) = (f.t(), foe.walk.at, f.me.walk.at);
        let away = far(at, me);
        if let Some((until, had)) = self.trades {
            if now < until && foe.swings.iter().filter(|s| s.fired).count() <= had && f.me.lives() && may(f, foe, (me, BODY)) {
                return Order::Attack(ME);
            }
            self.trades = None;
            self.next_trade = now + n.trade * dice.between(0.75, 1.25);
            // (back at once)
            self.turns = 0.;
        }
        if now >= self.next_trade && f.me.lives() && may(f, foe, (me, BODY)) && away < foe.reach(BODY) + 0.6 * WALKS_UP * foe.walk.speed / 1000. {
            self.trades = Some((now + WALKS_UP, foe.swings.iter().filter(|s| s.fired).count()));
            return Order::Attack(ME);
        }
        // (its own last hits, where it stands; more than that only where its side has fewer, so that the waves stay about where they are)
        let more = f.of(false).count() as i32 - f.of(true).count() as i32;
        let most = if more >= PUSHED { f64::MAX } else { foe.body.arm.ad };
        let near = |m: &&crate::fight::Minion| more >= 1 && m.hp <= most && far(m.at(now), at) <= foe.reach(m.stats.radius) + 60. && may(f, foe, (m.at(now), m.stats.radius));
        let mine = if foe.rests(now) == 0. { f.of(false).filter(near).min_by(|a, b| a.hp.total_cmp(&b.hp)) } else { None };
        if let Some(m) = mine {
            return Order::Attack(m.id);
        }
        if now >= self.turns {
            self.turns = now + dice.between(900., 2000.);
            self.side = dice.between(-260., 260.);
            let least = self.shots.iter().map(Shot::range).fold(f64::MAX, f64::min).min(1200.);
            let off = (least * 0.72).clamp(620., 860.);
            let front = f.of(true).filter(|m| m.kind != UnitKind::Caster).map(|m| how_far(m.at(now))).fold(f64::MAX, f64::min);
            let front = if front == f64::MAX { 700. } else { front + BEHIND };
            let s = (how_far(me) + off).max(front).min(2900.);
            // (up the lane until the player's turret does not reach it)
            let clear = |s: &f64| f.turrets.iter().all(|t| t.red || safe(t, along(*s)) && safe(t, along(*s - 60.)));
            let s = (0..).map(|i| s + 40. * f64::from(i)).find(clear).unwrap_or(s);
            let (p, q) = (along(s), along(s + 10.));
            let beside = [p[0] + (q[1] - p[1]) / 10. * self.side, p[1] - (q[0] - p[0]) / 10. * self.side];
            self.spot = if open(beside, beside) && f.turrets.iter().all(|t| t.red || safe(t, beside)) { beside } else { p };
        }
        if far(at, self.spot) < 5. { Order::Stand } else { Order::Go(self.spot) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::{
        FOE,
        tests::{alone, ashe, put},
    };
    use crate::shot::tests::named;
    use ovr_scene::{Area, Timings};

    #[test]
    fn every_difficulty_is_harder() {
        assert!((1..LEVELS).all(|l| {
            let (a, b) = (nerves(l), nerves(l + 1));
            b.forgets < a.forgets && b.trade < a.trade && b.waits > a.waits && b.aims > a.aims
        }));
    }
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
    #[test]
    fn stays_out_of_the_reach_of_the_players_turret() {
        let foe = Laner::new(FOE, ("Lux", "Lux"), 1, 335., along(-900.), &Timings::default());
        let mut f = Fight::new(ashe(along(-2700.)), Some(foe), Timings::default());
        f.turrets = crate::turret::Turret::both(&Timings::default());
        put(&mut f, UnitKind::Siege, true, along(-1700.), 1e9);
        let (mut h, mut dice, mut v) = (Harasser::new(vec![named("ball")]), Dice::new(3), vec![]);
        for _ in 0..12_000 {
            h.acts(&mut f, LEVELS, &Habit::default(), &mut dice, &|_, _| true);
            f.step(&|_, _| true, &mut v);
            assert!(safe(&f.turrets[0], f.foe.as_ref().unwrap().walk.at));
        }
        assert!(how_far(f.foe.as_ref().unwrap().walk.at) < -1000., "but comes as near as it can");
    }
    /// So many shots and attacks at a player who stands beside the lane for a minute.
    fn harassed(difficulty: u32) -> (usize, usize) {
        let foe = Laner::new(FOE, ("Lux", "Lux"), 1, 335., along(900.), &Timings::default());
        let mut f = Fight::new(ashe(along(-500.)), Some(foe), Timings::default());
        let (mut h, mut dice, mut n, mut v) = (Harasser::new(vec![named("ball")]), Dice::new(3), 0, vec![]);
        for _ in 0..12_000 {
            if h.acts(&mut f, difficulty, &Habit::default(), &mut dice, &|_, _| true).is_some() {
                n += 1;
                let now = f.t();
                f.foe.as_mut().unwrap().busy = now + 250.;
            }
            f.step(&|_, _| true, &mut v);
            f.me.hp = 600.;
        }
        (n, f.hits.iter().filter(|x| x.by == FOE).count())
    }
    #[test]
    fn no_spell_comes_before_its_cooldown_or_its_level() {
        let shots = vec![named("ball"), Shot { slot: 3, ..named("flash") }];
        let foe = Laner::new(FOE, ("Lux", "Lux"), 1, 335., along(500.), &Timings::default());
        let mut f = Fight::new(ashe(along(-300.)), Some(foe), Timings::default());
        let (mut h, mut dice, mut v, mut cast) = (Harasser::new(shots), Dice::new(3), vec![], vec![]);
        for i in 0..24_000 {
            if i == 12_000 {
                f.foe.as_mut().unwrap().level = 6;
            }
            if let Some((x, _)) = h.acts(&mut f, LEVELS, &Habit::default(), &mut dice, &|_, _| true) {
                cast.push((f.t(), x.live.shot.slot));
                let s = h.spells("Lux", 6, f.t()).into_iter().find(|s| s.slot == x.live.shot.slot).unwrap();
                assert!(s.rank == 1 && s.part >= 1. && s.left > 10_000.);
            }
            f.step(&|_, _| true, &mut v);
            f.me.hp = 600.;
        }
        let of = |slot: u8| cast.iter().filter(|c| c.1 == slot).map(|c| c.0).collect::<Vec<f64>>();
        assert!(of(0).len() >= 5 && !of(3).is_empty(), "{cast:?}");
        assert!([0, 3].iter().all(|s| of(*s).windows(2).all(|w| w[1] - w[0] >= 10_000.)) && of(3)[0] >= 60_000.);
        assert_eq!(h.spells("Lux", 1, f.t()).iter().map(|s| s.rank).collect::<Vec<_>>(), [1, 0]);
    }
    #[test]
    fn harasses_more_when_it_is_more_difficult() {
        let (a, b) = (harassed(1), harassed(LEVELS));
        // (its cooldown is the same)
        assert!(a.0 >= 2 && b.0 >= a.0, "{a:?} {b:?}");
        assert!(a.1 >= 1 && b.1 > a.1, "{a:?} {b:?}");
    }
}
