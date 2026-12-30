//! A round of last hitting in the bottom lane: waves meet as in the game, one enemy harasses. A minion that the player kills is its gold; one that dies
//! otherwise is missed, and the round says why.
use crate::aim::Habit;
use crate::book::Shot;
use crate::fight::{Deed, FOE, Fight, LEAD, Laner, ME, Order, along, how_far};
use crate::game::{Aimed, CLOSE, Mode, Past, STEP, Walker, clear, turned};
use crate::harass::{Harasser, LEVELS, Spell, steps_up, stopped_at};
use crate::shot::Live;
use crate::spells::takes;
use crate::stats::{WAVE_MS, grown};
use crate::tally::{Seen, Why};
use crate::turret::Turret;
use crate::{At, BODY, Dice, ahead, far};
use ovr_format::Who;
use ovr_scene::Timings;
use ovr_scene::numbers::Numbers;
use std::rc::Rc;

/// A hit taken costs so much gold: as much as a missed caster minion.
pub const HIT_COST: f64 = 14.;
/// A round that gets harder has so many waves: enough to reach level 6. The difficulty rises with each of the first.
pub const WAVES: u32 = 10;
/// It is over so long after the last wave set out, whoever still stands.
const LAST_MS: u32 = 50_000;
/// So far along the lane the player gets: to behind the own turret, and into the reach of the other. And so far to its sides.
const LANE: [f64; 2] = [-3100., 2500.];
const ASIDE: f64 = 1300.;
/// After a shot that hit no other hits for so long.
const GRACE: f64 = 1000.;
const FOE_SPEED: f64 = 335.;
/// With each wave both champions get back so much health: about a potion and what comes by itself in half a minute. Assumed.
const HEALS: f64 = 90.;
/// An enemy that died is back after so long, in ms.
const AWAY: f64 = 15_000.;
/// The past is kept for so long.
const KEPT: f64 = 8000.;
/// An own attack on a minion so long ago was too early, a shot so long ago was the reason not to be there.
const EARLY_MS: u32 = 4000;
const DODGED_MS: f64 = 1200.;
/// Who is farther out of reach than this was not there.
const NEAR: f64 = 150.;

/// Why a minion was missed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// Hit, but not dead: the own minions or the turret took the rest.
    Early,
    /// The attack was on its way.
    Late,
    /// There was a shot to get out of.
    Dodging,
    /// The last attack went elsewhere.
    Busy,
    Far,
    /// In reach, and nothing done.
    Left,
}
use Cause::*;
pub const CAUSES: [Cause; 6] = [Early, Late, Dodging, Busy, Far, Left];
impl Cause {
    /// While it goes on.
    pub fn words(self) -> &'static str {
        match self {
            Early => "Too early",
            Late => "Too late",
            Dodging => "Missed while dodging",
            Busy => "Your attack was not ready",
            Far => "Out of reach",
            Left => "Missed",
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    LastHit {
        gold: f64,
    },
    Missed(Cause),
    /// A shot hit the player.
    Hit {
        by: String,
        why: Why,
    },
    /// An attack of the enemy did.
    Struck,
    Dodged {
        close: bool,
    },
    /// The next one sets out; from 1.
    Wave(u32),
    FoeDied,
    Over,
}

/// So many coins are heard for these: one for each last hit of the player, none for a minion that was missed.
pub fn coins(events: &[Event]) -> usize {
    events.iter().filter(|e| matches!(e, Event::LastHit { .. })).count()
}

/// What came of a round.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Count {
    pub last_hits: u32,
    pub gold: f64,
    /// For each of [`CAUSES`]: how many, and their gold.
    missed: [(u32, f64); 6],
    /// Hits taken while stepping up for a minion, and the others.
    pub stepping: u32,
    pub others: u32,
    pub shots_dodged: u32,
}
impl Count {
    pub fn missed(&self) -> u32 {
        self.missed.iter().map(|m| m.0).sum()
    }
    pub fn of(&self, c: Cause) -> u32 {
        self.missed[c as usize].0
    }
    pub fn possible(&self) -> u32 {
        self.last_hits + self.missed()
    }
    pub fn hits(&self) -> u32 {
        self.stepping + self.others
    }
    /// The gold, less what the hits cost.
    pub fn score(&self) -> f64 {
        self.gold - f64::from(self.hits()) * HIT_COST
    }
    /// One sentence on what cost the most.
    pub fn worst(&self) -> String {
        let hits = [(self.stepping, true), (self.others, false)];
        let worst = CAUSES.iter().map(|c| (self.missed[*c as usize].1, Ok(*c))).chain(hits.iter().map(|h| (f64::from(h.0) * HIT_COST, Err(*h))));
        let Some((gold, what)) = worst.filter(|w| w.0 > 0.).reduce(|a, b| if b.0 > a.0 { b } else { a }) else {
            return if self.last_hits > 0 { "You missed nothing, and nothing hit you.".into() } else { String::new() };
        };
        let many = |n: u32, one: &str, more: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {more}") };
        let minions = |c: Cause| many(self.of(c), "minion", "minions");
        match what {
            Ok(Early) => format!("What cost you most: you hit {} too early, worth {gold:.0} gold. Wait until one attack kills.", minions(Early)),
            Ok(Late) => format!("What cost you most: {} died just before your attack landed, worth {gold:.0} gold. Start a little sooner.", minions(Late)),
            Ok(Dodging) => format!("What cost you most: you missed {} while dodging, worth {gold:.0} gold.", minions(Dodging)),
            Ok(Busy) => format!("What cost you most: {} died while your next attack was not ready, worth {gold:.0} gold. Save it for them.", minions(Busy)),
            Ok(Far) => format!("What cost you most: {} died out of your reach, worth {gold:.0} gold. Stay closer to the wave.", minions(Far)),
            Ok(Left) => format!("What cost you most: {} died in your reach without an attack, worth {gold:.0} gold.", minions(Left)),
            Err((n, stepping)) => {
                let times = if n == 1 { "once".into() } else { format!("{n} times") };
                // (beside it stands how many hits there were in all)
                let when = match (stepping, self.hits() - n) {
                    (true, _) => " while you stepped up for a minion".into(),
                    (false, 0) => String::new(),
                    (false, more) => format!(" apart from the {more} while you stepped up for a minion"),
                };
                format!("What cost you most: you were hit {times}{when}, as bad as {gold:.0} gold missed.")
            }
        }
    }
}

/// A shot that is still to come or on its way.
pub struct Under {
    pub live: Live,
    /// It would have hit somebody who did nothing.
    pub threat: bool,
    /// What the spell's rank was.
    rank: u32,
    seen: Seen,
    gap: f64,
}
pub struct Settings<'a> {
    pub mode: Mode,
    /// Data Dragon's id and name.
    pub me: (&'static str, &'static str),
    /// Units a second.
    pub speed: f64,
    /// Those of the one who harasses; none: nobody does.
    pub shots: Vec<Shot>,
    pub timings: &'a Timings,
    pub seed: u64,
}
pub struct Farm {
    pub fight: Fight,
    pub under: Vec<Under>,
    pub past: Vec<Past>,
    pub count: Count,
    /// Gold from last hits: when, for whom, how much.
    pub paid: Vec<(u32, Who, f64)>,
    /// The pack's, for what the enemy's spells take; they may come later.
    pub numbers: Option<Rc<Numbers>>,
    harasser: Harasser,
    habit: Habit,
    open: Box<dyn Fn(At, At) -> bool>,
    mode: Mode,
    /// So many waves are on their way, and so many have come.
    sent: u32,
    waves: u32,
    safe: f64,
    /// When a shot last hit.
    shot_at: f64,
    left_over: f64,
    dice: Dice,
    over: bool,
}
impl Farm {
    pub fn new(s: Settings, open: Box<dyn Fn(At, At) -> bool>) -> Farm {
        let at = clear(along(-650.), &*open);
        let me = Laner::new(ME, s.me, 1, s.speed, at, s.timings);
        let foe = s.shots.first().map(|x| Laner::new(FOE, (x.champion, x.name), 1, FOE_SPEED, along(1100.), s.timings));
        let mut fight = Fight::new(me, foe, s.timings.clone());
        fight.turrets = Turret::both(s.timings);
        Farm {
            fight,
            under: vec![],
            past: vec![],
            count: Count::default(),
            paid: vec![],
            numbers: None,
            harasser: Harasser::new(s.shots),
            habit: Habit::default(),
            open,
            mode: s.mode,
            sent: 0,
            waves: 0,
            safe: 0.,
            shot_at: f64::MIN,
            left_over: 0.,
            dice: Dice::new(s.seed),
            over: false,
        }
    }
    pub fn now(&self) -> f64 {
        self.fight.t()
    }
    /// The moment to show; see [`crate::game::Game::shown`].
    pub fn shown(&self) -> f64 {
        self.now() + if self.over { 0. } else { self.left_over }
    }
    pub fn me_shown(&self) -> At {
        self.fight.me.walk.after(self.shown() - self.now())
    }
    pub fn over(&self) -> bool {
        self.over
    }
    pub fn practice(&self) -> bool {
        self.mode != Mode::Survive
    }
    /// So many waves have come.
    pub fn wave(&self) -> u32 {
        self.waves
    }
    /// 1 to [`LEVELS`]: how well and how often the enemy plays. (Champions have levels of their own.)
    pub fn difficulty(&self) -> u32 {
        match self.mode {
            Mode::Practice(l) => l.clamp(1, LEVELS),
            Mode::Survive => self.waves.clamp(1, LEVELS),
        }
    }
    /// The enemy's spells that can come, learned or not.
    pub fn spells(&self) -> Vec<Spell> {
        self.fight.foe.as_ref().map_or(vec![], |f| self.harasser.spells(f.champion, f.level, self.now()))
    }
    pub fn shots(&self) -> &[Shot] {
        &self.harasser.shots
    }

    fn inside(to: At) -> At {
        let s = how_far(to);
        let on = along(s.clamp(LANE[0], LANE[1]));
        // (past an end there is hardly any room to the sides)
        let wide = if (LANE[0]..=LANE[1]).contains(&s) { ASIDE } else { 200. };
        if far(on, to) > wide { ahead(on, to, wide) } else { to }
    }
    /// A right click on the ground.
    pub fn go(&mut self, to: At) {
        self.tell(Order::Go(Farm::inside(to)));
    }
    /// A right click on somebody.
    pub fn attack(&mut self, who: Who) {
        self.tell(Order::Attack(who));
    }
    /// Attack-move with the cursor there, or `on` somebody: whom it is on, however far; else of all in reach the one nearest to the cursor; with nobody
    /// in reach it goes there and attacks on the way. So the game does it with "Attack move on cursor", which looks around the cursor "within or near
    /// attack range" (<https://wiki.leagueoflegends.com/en-us/Basic_attack#Attack-move>). How near is not said there: in reach is taken for it.
    pub fn strike(&mut self, cursor: At, on: Option<Who>) {
        match on.or_else(|| self.fight.in_reach(cursor)) {
            Some(who) => self.attack(who),
            None => self.sweep(cursor),
        }
    }
    /// Walks there and attacks whoever comes into reach.
    pub fn sweep(&mut self, to: At) {
        self.tell(Order::Sweep(Farm::inside(to)));
    }
    pub fn stop(&mut self) {
        self.tell(Order::Stand);
    }
    fn tell(&mut self, o: Order) {
        let (now, was) = (self.now(), self.fight.me.walk);
        if !self.fight.me.lives() {
            return;
        }
        self.fight.me.tell(o, now);
        self.ordered(&was);
    }
    /// The player goes another way: what does that change for the shots on their way?
    fn ordered(&mut self, was: &Walker) {
        let (now, me) = (self.now(), self.fight.me.walk);
        let changed = turned(was, &me);
        for u in &mut self.under {
            let out = u.live.hits(now, |t| me.after(t - now)).is_none();
            u.seen.order(now, changed, out);
        }
    }

    pub fn go_on(&mut self, ms: f64) -> Vec<Event> {
        let mut events = vec![];
        self.left_over += ms.max(0.);
        while self.left_over >= f64::from(STEP) && !self.over {
            self.left_over -= f64::from(STEP);
            self.step(&mut events);
        }
        events
    }
    fn step(&mut self, events: &mut Vec<Event>) {
        let was = self.now();
        self.sets_out(events);
        self.harassed();
        let mut deeds = vec![];
        self.fight.step(&*self.open, &mut deeds);
        let now = self.now();
        self.shots_fly(was, now, &mut deeds, events);
        for d in deeds {
            self.came(d, events);
        }
        self.foe_returns(now);
        if self.mode == Mode::Survive && self.waves == WAVES {
            let last = (WAVES - 1) * WAVE_MS;
            self.over |= self.fight.done() || self.fight.now >= last + LAST_MS;
        }
        if self.over {
            events.push(Event::Over);
        }
    }
    fn sets_out(&mut self, events: &mut Vec<Event>) {
        let ends = |n: u32| self.mode == Mode::Survive && n == WAVES;
        // (they walk for a while before they are where the first one began)
        if !ends(self.sent) && (self.sent == 0 || self.fight.now + LEAD >= self.sent * WAVE_MS) {
            self.fight.send(self.sent, grown(self.sent));
            self.sent += 1;
        }
        if self.fight.now < self.waves * WAVE_MS || self.mode == Mode::Survive && self.waves == WAVES {
            return;
        }
        self.waves += 1;
        let now = self.fight.now;
        std::iter::once(&mut self.fight.me).chain(&mut self.fight.foe).filter(|l| l.lives()).for_each(|l| l.heal(HEALS, now));
        events.push(Event::Wave(self.waves));
    }
    fn harassed(&mut self) {
        let (now, difficulty) = (self.now(), self.difficulty());
        let Some((a, rank)) = self.harasser.acts(&mut self.fight, difficulty, &self.habit, &mut self.dice, &*self.open) else { return };
        let Aimed { live, latest, on, threat } = a;
        if let Some(f) = &mut self.fight.foe {
            f.tell(Order::Stand, now);
            f.busy = live.goes.max(now + 250.);
        }
        let seen = Seen { began: now, latest, stood: self.fight.me.walk.at, out: !on, was_out: !on, first: None };
        self.under.push(Under { live, threat, rank, seen, gap: f64::MAX });
    }
    fn shots_fly(&mut self, was: f64, now: f64, deeds: &mut Vec<Deed>, events: &mut Vec<Event>) {
        let mut i = 0;
        while i < self.under.len() {
            let me = self.fight.me.walk.at;
            let u = &mut self.under[i];
            let gap = u.live.gap_between(was, now, me);
            u.gap = u.gap.min(gap.unwrap_or(f64::MAX));
            if gap.is_some_and(|g| g < 0.) && now >= self.safe && self.fight.me.lives() {
                let u = self.under.remove(i);
                (self.safe, self.shot_at) = (now + GRACE, now);
                self.struck();
                let me = &self.fight.me.body;
                let by = self.fight.foe.as_ref().map_or((me, 1), |f| (&f.body, f.level));
                let (took, kind) = takes(&u.live.shot, u.rank, by, me, self.numbers.as_deref());
                self.fight.hurt(ME, (FOE, kind), took, deeds);
                events.push(Event::Hit { by: u.live.shot.title(), why: u.seen.why(u.threat) });
                self.past.push(Past { live: u.live, foe: 0, hit: Some(now) });
                continue;
            }
            let at = u.live.at(now);
            if at.is_some_and(|p| stopped_at(&self.fight, &u.live.shot, p)) {
                let u = self.under.remove(i);
                self.past.push(Past { live: u.live, foe: 0, hit: Some(now) });
                continue;
            }
            // (one that has gone by does not come back)
            let gone_by = at.is_some_and(|p| far(u.live.from, p) - u.live.beside(me).1 > u.live.shot.size() + BODY);
            if now < u.live.ends && !gone_by {
                i += 1;
                continue;
            }
            let u = self.under.remove(i);
            if u.threat && u.gap >= 0. {
                let aside = u.live.beside(me).0 - u.live.beside(u.seen.stood).0;
                self.habit.left += u32::from(aside < -30.);
                self.habit.right += u32::from(aside > 30.);
                self.count.shots_dodged += 1;
                events.push(Event::Dodged { close: u.gap < CLOSE });
            }
            self.past.push(Past { live: u.live, foe: 0, hit: None });
        }
        self.past.retain(|p| p.live.ends + KEPT > now);
    }
    /// The enemy hit the player.
    fn struck(&mut self) {
        let n = if steps_up(&self.fight) { &mut self.count.stepping } else { &mut self.count.others };
        *n += 1;
    }
    fn came(&mut self, d: Deed, events: &mut Vec<Event>) {
        let now = self.fight.now;
        match d {
            Deed::Hit { by: FOE, on: ME, .. } => {
                self.struck();
                events.push(Event::Struck);
            }
            Deed::Fell { who, by } => {
                let Some(m) = self.fight.minion(who).filter(|m| m.red) else { return };
                let gold = m.stats.gold;
                if by == Some(ME) {
                    self.count.last_hits += 1;
                    self.count.gold += gold;
                    self.paid.push((now, who, gold));
                    events.push(Event::LastHit { gold });
                } else {
                    let why = self.cause(who);
                    let n = &mut self.count.missed[why as usize];
                    *n = (n.0 + 1, n.1 + gold);
                    events.push(Event::Missed(why));
                }
            }
            Deed::Died { who: ME } if self.mode == Mode::Survive => {
                self.fight.me.deaths.push((now.into(), f64::MAX));
                self.over = true;
            }
            Deed::Died { who: ME } => {
                let me = &mut self.fight.me;
                me.dead = None;
                me.heal(f64::MAX, now);
            }
            Deed::Died { who } => {
                let back = f64::from(now) + AWAY;
                if let Some(f) = self.fight.foe.as_mut().filter(|f| f.id == who) {
                    f.dies(now.into(), back);
                }
                self.harasser.rests(back + 4000.);
                events.push(Event::FoeDied);
            }
            _ => {}
        }
    }
    fn foe_returns(&mut self, now: f64) {
        if let Some(f) = self.fight.foe.as_mut().filter(|f| f.dead.is_some_and(|d| now >= d.1)) {
            f.dead = None;
            let at = along(2900.);
            (f.walk.at, f.walk.to) = (at, at);
            f.heal(f64::MAX, now as u32);
        }
    }
    /// Why somebody else got it.
    fn cause(&self, who: Who) -> Cause {
        let (f, now, ms) = (&self.fight, self.now(), self.fight.now);
        let me = &f.me;
        if me.swings.iter().rev().take(3).any(|s| s.on == who && !s.landed && s.stopped.is_none_or(|t| t >= now) && s.begins + 2500. > now) {
            return Late;
        }
        if f.hits.iter().rev().any(|h| h.by == ME && h.on == who && h.t + EARLY_MS >= ms) {
            return Early;
        }
        let shot = self.under.iter().any(|u| u.threat)
            || self.shot_at + DODGED_MS > now
            || self.past.iter().any(|p| p.live.ends + DODGED_MS > now && p.live.begins > now - 4000. && far(p.live.to, me.walk.at) < 2000.);
        if shot {
            return Dodging;
        }
        let Some(m) = f.minion(who) else { return Left };
        if far(m.at(now), me.walk.at) > me.reach(m.stats.radius) + NEAR {
            return Far;
        }
        if me.rests(now) > 0. { Busy } else { Left }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::fight::tests::put;
    use crate::shot::tests::named;
    use ovr_format::UnitKind::*;

    pub fn round(mode: Mode, shots: &[&str], seed: u64) -> Farm {
        let t = Timings::default();
        let s = Settings { mode, me: ("Ashe", "Ashe"), speed: 350., shots: shots.iter().map(|x| named(x)).collect(), timings: &t, seed };
        Farm::new(s, Box::new(|_, _| true))
    }
    impl Farm {
        pub fn kill_the_enemy(&mut self) -> Vec<Event> {
            let (mut deeds, mut v) = (vec![], vec![]);
            self.fight.hurt(FOE, (ME, crate::spells::Kind::Physical), 9000., &mut deeds);
            deeds.into_iter().for_each(|d| self.came(d, &mut v));
            v
        }
    }
    /// Without waves and shots, the player at [`at`]'s middle.
    fn quiet() -> Farm {
        let mut g = round(Mode::Practice(1), &[], 1);
        (g.sent, g.waves) = (1000, 1000);
        g.fight.turrets.clear();
        g.fight.me.walk = Walker { at: at(0.), to: at(0.), speed: 350. };
        g
    }
    fn at(x: f64) -> At {
        [12_400. + x, 2000.]
    }
    /// A blue melee minion's blow ends it after so many ms.
    fn dies(g: &mut Farm, who: Who, after: f64) -> Vec<Event> {
        let mut v = g.go_on(after);
        let mut deeds = vec![];
        let i = g.fight.minions.iter().position(|m| m.id == who).unwrap();
        let now = g.fight.now;
        g.fight.minions[i].gone = Some((now, Some(1)));
        deeds.push(Deed::Fell { who, by: Some(1) });
        deeds.into_iter().for_each(|d| g.came(d, &mut v));
        v
    }
    /// Plays as somebody who waits until one attack kills, helps where the own side has fewer, and gets out of shots so many ms after they begin.
    pub fn plays(g: &mut Farm, seconds: u32, sees: f64) -> Vec<Event> {
        let mut v = vec![];
        for _ in 0..seconds * 20 {
            let now = g.now();
            let me = g.fight.me.walk;
            let shot = g.under.iter().find(|u| u.threat && now >= u.live.begins + sees).map(|u| u.live.clone());
            let ad = g.fight.me.body.arm.ad;
            let fewer = g.fight.of(true).count() >= g.fight.of(false).count() + 2;
            let near = |m: &&crate::fight::Minion| far(m.at(now), me.at) < g.fight.me.reach(48.) + 250.;
            let ready = g.fight.of(true).filter(near).filter(|m| m.hp <= ad || fewer && m.hp > ad * 2.2).min_by(|a, b| a.hp.total_cmp(&b.hp)).map(|m| m.id);
            if let Some(l) = shot {
                let (s, c) = l.turn().sin_cos();
                let k = if l.beside(me.at).0 >= 0. { 300. } else { -300. };
                g.go([me.at[0] + c * k, me.at[1] - s * k]);
            } else if g.fight.me.winds(now) {
            } else if let Some(m) = ready {
                g.attack(m);
            } else {
                // behind the own melee minions
                let front = g.fight.of(true).map(|m| how_far(m.at(now))).fold(700., f64::min);
                g.go(along(front - 560.));
            }
            v.extend(g.go_on(50.));
            if g.over() {
                break;
            }
        }
        v
    }

    #[test]
    fn a_last_hit_is_its_gold() {
        let mut g = quiet();
        let m = put(&mut g.fight, Caster, true, at(500.), 60.);
        g.attack(m);
        let v = g.go_on(700.);
        assert_eq!(v, [Event::LastHit { gold: 14. }]);
        assert_eq!((g.count.last_hits, g.count.gold, g.count.possible(), g.paid.len()), (1, 14., 1, 1));
        assert_eq!(g.count.worst(), "You missed nothing, and nothing hit you.");
    }
    #[test]
    fn says_why_a_minion_was_missed() {
        let missed = |c| vec![Event::Missed(c)];
        // hit, but not dead
        let mut g = quiet();
        let m = put(&mut g.fight, Melee, true, at(500.), 200.);
        g.attack(m);
        g.go_on(600.);
        g.stop();
        assert_eq!(dies(&mut g, m, 1000.), missed(Early));
        // in the windup, and in the air
        for ms in [200., 400.] {
            let mut g = quiet();
            let m = put(&mut g.fight, Melee, true, at(500.), 60.);
            g.attack(m);
            assert_eq!(dies(&mut g, m, ms), missed(Late));
        }
        // the attack went to another one
        let mut g = quiet();
        let other = put(&mut g.fight, Melee, true, at(500.), 400.);
        let m = put(&mut g.fight, Melee, true, at(-500.), 60.);
        g.attack(other);
        g.go_on(400.);
        g.stop();
        assert_eq!(dies(&mut g, m, 300.), missed(Busy));
        // too far away, and near without doing anything
        for (x, why) in [(1100., Far), (600., Left)] {
            let mut g = quiet();
            let m = put(&mut g.fight, Melee, true, at(x), 60.);
            assert_eq!(dies(&mut g, m, 500.), missed(why));
        }
        // a shot was on its way
        let mut g = quiet();
        let m = put(&mut g.fight, Melee, true, at(600.), 60.);
        let live = Live::new(named("ball"), g.now(), at(900.), at(0.));
        let seen = Seen { began: 0., latest: Some(500.), stood: at(0.), out: false, was_out: false, first: None };
        g.under.push(Under { live, threat: true, rank: 1, seen, gap: f64::MAX });
        assert_eq!(dies(&mut g, m, 300.), missed(Dodging));
    }
    #[test]
    fn a_shot_hits_who_stays_and_costs_as_much_as_a_caster() {
        let mut g = quiet();
        let live = Live::new(named("ball"), g.now(), at(600.), at(0.));
        let seen = Seen { began: 0., latest: Some(500.), stood: at(0.), out: false, was_out: false, first: None };
        g.under.push(Under { live, threat: true, rank: 1, seen, gap: f64::MAX });
        let hp = g.fight.me.hp;
        let v = g.go_on(1200.);
        assert!(matches!(&v[..], [Event::Hit { why: Why::Stayed { .. }, .. }]), "{v:?}");
        assert!(g.fight.me.hp < hp && g.count.others == 1 && g.count.score() == -HIT_COST);
        assert_eq!(g.count.worst(), "What cost you most: you were hit once, as bad as 14 gold missed.");
    }
    #[test]
    fn a_minion_takes_the_shots_that_stop_at_the_first() {
        let mut g = quiet();
        put(&mut g.fight, Melee, false, at(300.), 400.);
        let hook = named("hook");
        let hook = Shot { area: ovr_scene::Area { stops: ovr_scene::Stops::AtFirst, ..hook.area.clone() }, ..hook };
        let live = Live::new(hook, g.now(), at(800.), at(0.));
        let seen = Seen { began: 0., latest: Some(500.), stood: at(0.), out: false, was_out: false, first: None };
        g.under.push(Under { live, threat: true, rank: 1, seen, gap: f64::MAX });
        assert_eq!(g.go_on(1500.), []);
        assert!(g.under.is_empty() && g.past.len() == 1 && g.count.shots_dodged == 0);
    }
    #[test]
    fn what_cost_most_is_what_is_said() {
        let mut c = Count { last_hits: 10, gold: 170., stepping: 2, ..Default::default() };
        c.missed[Early as usize] = (1, 20.);
        assert_eq!(c.worst(), "What cost you most: you were hit 2 times while you stepped up for a minion, as bad as 28 gold missed.");
        let both = Count { stepping: 3, others: 12, ..Default::default() };
        assert_eq!(both.worst(), "What cost you most: you were hit 12 times apart from the 3 while you stepped up for a minion, as bad as 168 gold missed.");
        c.missed[Dodging as usize] = (3, 48.);
        assert_eq!(c.worst(), "What cost you most: you missed 3 minions while dodging, worth 48 gold.");
        assert_eq!((c.possible(), c.missed(), c.score()), (14, 4, 142.));
        assert_eq!(Count::default().worst(), "");
    }
    #[test]
    fn a_round_ends_and_everything_is_counted() {
        let mut g = round(Mode::Survive, &[], 4);
        // (all but the last three waves are over)
        (g.sent, g.waves, g.fight.now) = (WAVES - 3, WAVES - 3, (WAVES - 3) * WAVE_MS - LEAD);
        let v = plays(&mut g, 150, 220.);
        let n = |f: fn(&Event) -> bool| v.iter().filter(|e| f(e)).count() as u32;
        assert!(g.over() && v.last() == Some(&Event::Over));
        assert_eq!(n(|e| matches!(e, Event::Wave(_))), 3);
        assert_eq!((n(|e| matches!(e, Event::LastHit { .. })), n(|e| matches!(e, Event::Missed(_)))), (g.count.last_hits, g.count.missed()));
        // (two waves of six and one of seven)
        assert!((17..=19).contains(&g.count.possible()) && g.count.last_hits * 2 >= g.count.possible(), "{:?}", g.count);
        assert_eq!(g.count.hits(), 0, "nobody harasses");
    }
    #[test]
    fn both_begin_at_level_one_and_gain_levels() {
        let mut g = round(Mode::Survive, &["ball"], 4);
        let levels = |g: &Farm| [g.fight.me.level, g.fight.foe.as_ref().unwrap().level];
        assert_eq!(levels(&g), [1, 1]);
        plays(&mut g, 60, 220.);
        assert!(levels(&g).iter().all(|l| (2..=3).contains(l)), "{:?}", levels(&g));
    }
    #[test]
    fn a_coin_is_heard_for_each_last_hit_and_for_no_miss() {
        assert_eq!(coins(&[Event::Missed(Late), Event::LastHit { gold: 20. }, Event::Struck, Event::FoeDied, Event::LastHit { gold: 14. }]), 2);
        assert_eq!(coins(&CAUSES.map(Event::Missed)), 0);
        let mut g = round(Mode::Practice(1), &[], 4);
        let v = plays(&mut g, 90, 220.);
        assert!(g.count.last_hits > 0 && g.count.missed() > 0, "{:?}", g.count);
        assert_eq!(coins(&v) as u32, g.count.last_hits);
    }
    #[test]
    fn an_attack_move_takes_who_is_nearest_to_the_cursor() {
        let mut g = round(Mode::Practice(1), &[], 4);
        // until somebody can be hit
        while g.fight.in_reach(g.fight.me.walk.at).is_none() {
            g.sweep(g.fight.minions.iter().find(|m| m.red).map_or(along(0.), |m| m.at(g.now())));
            g.go_on(40.);
        }
        let far_off = g.fight.minions.iter().rfind(|m| m.red && m.lives()).unwrap().id;
        g.strike(along(0.), Some(far_off));
        assert_eq!(g.fight.me.order, Order::Attack(far_off), "the one the cursor is on, however far");
        let red: Vec<At> = g.fight.minions.iter().filter(|m| m.red && m.lives()).map(|m| m.at(g.now())).collect();
        for at in red {
            g.strike(at, None);
            assert_eq!(g.fight.me.order, Order::Attack(g.fight.in_reach(at).unwrap()));
        }
        // the same key again and again while the arm goes up: one attack
        let at = g.fight.me.walk.at;
        let swings = g.fight.me.swings.len();
        for _ in 0..6 {
            g.strike(at, None);
            g.go_on(16.);
        }
        assert!(g.fight.me.swings.len() <= swings + 1, "{:?}", g.fight.me.swings);
        g.fight.me.walk.at = along(-3000.);
        g.strike(along(0.), None);
        assert_eq!(g.fight.me.order, Order::Sweep(along(0.)), "nobody in reach");
    }
    #[test]
    fn the_player_can_go_behind_the_own_turret_but_not_around_the_other() {
        let s = |s: f64| how_far(Farm::inside(along(s)));
        assert_eq!([-5000., -2900., 0., 2400., 4000.].map(|x| (s(x) / 10.).round() * 10.), [-3300., -2900., 0., 2400., 2700.]);
        let g = round(Mode::Practice(1), &[], 1);
        let own = g.fight.turrets[0].at;
        assert!(how_far(Farm::inside([own[0] - 500., own[1]])) < how_far(own) - 400.);
        let p = Farm::inside([9000., 9000.]);
        assert!(far(p, along(how_far(p))) < ASIDE + 1., "nor into the jungle");
    }
    #[test]
    fn waves_come_every_half_minute_from_behind_the_turrets() {
        let mut g = round(Mode::Practice(1), &[], 1);
        let mut from = vec![];
        for ms in [100., 21_100., 30_000., 10_800.] {
            g.go_on(ms);
            from.push(g.fight.minions.last().filter(|m| m.born + 200 > g.fight.now).map(|m| how_far(m.legs[0].from).round()));
        }
        assert_eq!(from, [Some(1900.), Some(5000.), Some(5000.), None]);
        assert_eq!(g.waves, 3);
    }
    #[test]
    fn who_steps_aside_gets_out_of_most_shots() {
        let mut g = round(Mode::Practice(LEVELS), &["ball", "slow"], 4);
        let v = plays(&mut g, 60, 220.);
        let shots = v.iter().filter(|e| matches!(e, Event::Hit { .. })).count() as u32;
        assert!(g.count.shots_dodged >= 6 && shots * 4 <= g.count.shots_dodged, "{shots} {:?}", g.count);
    }
    #[test]
    fn a_dead_enemy_comes_back() {
        let mut g = round(Mode::Practice(1), &["ball"], 1);
        g.go_on(1000.);
        assert_eq!(g.kill_the_enemy(), [Event::FoeDied]);
        g.go_on(AWAY - 100.);
        assert!(!g.fight.foe.as_ref().unwrap().lives());
        g.go_on(200.);
        let f = g.fight.foe.as_ref().unwrap();
        assert!(f.lives() && f.hp == f.body.hp);
    }
    #[test]
    fn dying_ends_a_round_but_no_practice() {
        for (mode, over) in [(Mode::Survive, true), (Mode::Practice(2), false)] {
            let mut g = round(mode, &["ball"], 1);
            g.came(Deed::Died { who: ME }, &mut vec![]);
            assert_eq!(g.over(), over);
        }
    }
}
