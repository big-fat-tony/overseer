//! The outer turrets of the bottom lane: whom they shoot at, what a shot takes, and what they lose.
//!
//! Where a number says "games", it was read off 71 real games of patch 16.24; "pack" is League's own data as the pack has it; "wiki" is the League of
//! Legends Wiki, "Turret" (<https://wiki.leagueoflegends.com/en-us/Turret>) and "Minion", read in December 2026.
use crate::fight::Swing;
use crate::stats::{Arm, MELEE, through};
use crate::{At, BODY};
use ovr_format::{PLAYERS, UnitKind, Who};

/// Blue's and red's: numbers of the replay, below those of the minions.
pub const IDS: [Who; 2] = [0x4000_0001, 0x4000_0002];
/// Where they stand (games).
pub const AT: [At; 2] = [[10_504., 1029.], [13_866., 4505.]];
/// Pack.
pub const HP: f64 = 9000.;
/// Down to each of these a plating falls (pack).
const PLATES: [f64; 4] = [8100., 6750., 4950., 2700.];
/// Half as wide as it is for attacks (wiki, "gameplay radius").
pub const WIDE: f64 = 88.4;
/// Windup and period: 31 000 shots (games; the pack has 167 and 1200 for it, which no shot kept to). Range and the speed of what flies: wiki.
const ARM: Arm = Arm { windup: 267., period: 1336., missile: Some(1200.), range: 750., ad: 182. };
/// Its attack damage grows by so much with every full minute, for so many of them (wiki: 182 to 350; games: 218 in the fourth minute, 230 in the fifth, 338 in the 14th).
const GROWS: f64 = 12.;
const MINUTES: f64 = 14.;
/// The first waves meet at 0:52 (games), and here 5 s after a round began: so late is it then in a game.
const CLOCK: f64 = 47_000.;
/// It passes over so much of a champion's armour (wiki; games).
const PIERCES: f64 = 0.3;
/// Each shot at a champion takes so much more than the one before, up to that; it forgets after so long without one, not with another target (wiki; games: 1, 1.5, 2, 2.5).
const WARMS: f64 = 0.5;
const HOT: u32 = 3;
const COOLS: f64 = 5000.;
/// Armour, and what each plating that fell adds for so long. The wiki has 30 to 50 by how many champions are near: with one it is taken to be 30.
const ARMOUR: f64 = 60.;
const BULWARK: f64 = 30.;
const BULWARK_MS: u32 = 20_000;
/// With no minion of the other side near it loses only so much, from so long after the last one was there (wiki). How near is not said: its reach.
const ALONE: f64 = 0.2;
const ALONE_MS: f64 = 3000.;
/// Champions who fight by hand do so much to it (wiki).
const BY_HAND: f64 = 1.2;
/// It helps a champion who is hurt so near to it (wiki).
pub const HELPS: f64 = 1400.;

/// Of what a minion's blow takes, a turret gets so much, before armour (wiki; games: 4, 8 and 20 of health in the first minutes).
pub fn from_minion(kind: UnitKind) -> f64 {
    if kind == UnitKind::Siege { 0.84 } else { 0.6 }
}
/// The share of its full health that a shot takes from a minion (games: each within one in a thousand).
pub fn share(kind: UnitKind) -> f64 {
    match kind {
        UnitKind::Siege => 0.14,
        UnitKind::Caster => 0.68,
        _ => 0.45,
    }
}
/// Whom it takes first: lower comes first, the nearest among equals (wiki, "Target selection"). None: a champion.
fn rank(kind: Option<UnitKind>) -> u8 {
    match kind {
        Some(UnitKind::Siege | UnitKind::Super) => 0,
        Some(UnitKind::Melee) => 1,
        Some(_) => 2,
        None => 3,
    }
}
/// Its attack damage so long after the round began.
pub fn ad(now: f64) -> f64 {
    ARM.ad + GROWS * ((now + CLOCK) / 60_000.).floor().clamp(0., MINUTES)
}
/// From its middle to that of somebody so wide.
pub fn reach(wide: f64) -> f64 {
    ARM.range + WIDE + wide
}

/// Somebody it can shoot at.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub who: Who,
    /// None: a champion.
    pub kind: Option<UnitKind>,
    /// How far, from middle to middle, and how wide.
    pub far: f64,
    pub wide: f64,
}
pub struct Turret {
    pub id: Who,
    pub red: bool,
    pub at: At,
    pub hp: f64,
    /// Its health at each change.
    pub hps: Vec<(u32, i32)>,
    pub fell: Option<u32>,
    pub swings: Vec<Swing>,
    /// Whom it shoots at, since when.
    pub targets: Vec<(u32, Option<Who>)>,
    ready: f64,
    /// How warm it is, and until when.
    warm: (u32, f64),
    /// When a plating fell.
    plates: Vec<u32>,
    /// A minion of the other side was last near.
    beset: f64,
}
impl Turret {
    pub fn both() -> Vec<Turret> {
        (0..2).map(Turret::new).collect()
    }
    fn new(i: usize) -> Turret {
        Turret {
            id: IDS[i],
            red: i == 1,
            at: AT[i],
            hp: HP,
            hps: vec![(0, HP as i32)],
            fell: None,
            swings: vec![],
            targets: vec![],
            ready: 0.,
            warm: (0, 0.),
            plates: vec![],
            beset: f64::MIN,
        }
    }
    pub fn stands(&self) -> bool {
        self.fell.is_none()
    }
    /// Grows whenever there is something new to draw of it.
    pub fn news(&self) -> usize {
        let last = self.swings.last().map_or(0, |s| s.begins as usize + usize::from(s.fired) + usize::from(s.stopped.is_some()));
        last + self.hps.len() + self.targets.len()
    }
    pub fn windup(&self) -> u16 {
        ARM.windup as u16
    }
    pub fn target(&self) -> Option<Who> {
        self.targets.last().and_then(|t| t.1)
    }
    pub fn aim(&mut self, now: u32, on: Option<Who>) {
        if self.target() != on {
            self.targets.push((now, on));
        }
    }
    /// Stays with whom it has until they are dead or out of reach, then takes who comes first. `near`: everybody of the other side that lives.
    pub fn look(&mut self, now: u32, near: &[Near]) {
        let there = || near.iter().filter(|n| n.far <= reach(n.wide));
        if there().any(|n| n.kind.is_some()) {
            self.beset = now.into();
        }
        if !there().any(|n| Some(n.who) == self.target()) {
            let first = there().min_by(|a, b| rank(a.kind).cmp(&rank(b.kind)).then(a.far.total_cmp(&b.far)));
            self.aim(now, first.map(|n| n.who));
        }
    }
    /// A champion of its side was hurt by the champion `by`: it turns on that one, unless it has a champion already.
    pub fn help(&mut self, now: u32, by: Near) {
        if self.stands() && by.far <= reach(by.wide) && self.target().is_none_or(|t| t >= PLAYERS as Who) {
            self.aim(now, Some(by.who));
        }
    }
    /// A shot begins at its target, if it is ready. `far`: how far that is.
    pub fn shoot(&mut self, now: f64, far: f64) {
        let Some(on) = self.target().filter(|_| now >= self.ready) else { return };
        self.swings.push(Swing::new(on, now, &ARM, far));
        self.ready = now + ARM.period;
    }
    /// How fast what it shoots flies.
    pub fn flies(&self) -> Option<f64> {
        ARM.missile
    }
    /// What a shot takes that arrives at a champion now; the next takes more.
    pub fn burns(&mut self, now: f64, armour: f64) -> f64 {
        let warm = if now < self.warm.1 { self.warm.0 } else { 0 };
        self.warm = ((warm + 1).min(HOT), now + COOLS);
        ad(now) * (1. + WARMS * f64::from(warm)) * through(armour * (1. - PIERCES))
    }
    fn armour(&self, now: u32) -> f64 {
        ARMOUR + BULWARK * self.plates.iter().filter(|t| *t + BULWARK_MS > now).count() as f64
    }
    /// It is hit by so much, before armour. What it really lost comes back.
    pub fn hit(&mut self, now: u32, much: f64) -> f64 {
        let alone = if f64::from(now) > self.beset + ALONE_MS { ALONE } else { 1. };
        let took = much * alone * through(self.armour(now));
        let was = self.hp;
        self.hp = (was - took).max(0.);
        self.plates.extend(PLATES.iter().filter(|p| was > **p && self.hp <= **p).map(|_| now));
        self.hps.push((now, self.hp.ceil() as i32));
        if self.hp <= 0. {
            self.fell = Some(now);
            self.aim(now, None);
            if let Some(s) = self.swings.last_mut().filter(|s| s.winds(now.into())) {
                (s.stopped, s.lands) = (Some(now.into()), None);
            }
        }
        took
    }
}
/// Of a champion's attack damage a turret gets so much, before armour.
pub fn from_champion(range: f64) -> f64 {
    if range < MELEE { BY_HAND } else { 1. }
}
/// Whether a champion who stands there is out of the reach of `t`.
pub fn safe(t: &Turret, at: At) -> bool {
    !t.stands() || crate::far(t.at, at) > reach(BODY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use UnitKind::*;

    fn near(who: Who, kind: Option<UnitKind>, far: f64) -> Near {
        Near { who, kind, far, wide: 48. }
    }
    fn first(all: &[Near]) -> Option<Who> {
        let mut t = Turret::new(0);
        t.look(0, all);
        t.target()
    }
    #[test]
    fn minions_come_first_the_big_ones_before_all() {
        let all = [near(0, None, 100.), near(20, Some(Caster), 200.), near(21, Some(Melee), 700.), near(22, Some(Melee), 600.), near(23, Some(Siege), 800.)];
        assert_eq!([5, 4, 2, 1, 0].map(|n| first(&all[..n])), [Some(23), Some(22), Some(20), Some(0), None]);
        assert_eq!(first(&[near(20, Some(Melee), 890.)]), None, "out of reach");
    }
    #[test]
    fn stays_with_whom_it_has() {
        let mut t = Turret::new(0);
        t.look(0, &[near(20, Some(Caster), 300.)]);
        t.look(100, &[near(20, Some(Caster), 800.), near(21, Some(Siege), 100.)]);
        assert_eq!(t.target(), Some(20));
        t.look(200, &[near(20, Some(Caster), 900.), near(21, Some(Siege), 100.)]);
        assert_eq!((t.target(), t.targets.len()), (Some(21), 2));
    }
    #[test]
    fn turns_on_who_hurts_a_champion() {
        let mut t = Turret::new(0);
        let all = [near(20, Some(Melee), 300.), near(5, None, 700.)];
        t.look(0, &all);
        t.help(100, near(5, None, 950.));
        assert_eq!(t.target(), Some(20), "out of its reach");
        t.help(100, all[1]);
        t.look(200, &all);
        assert_eq!(t.target(), Some(5), "and stays there");
        t.look(300, &all[..1]);
        assert_eq!(t.target(), Some(20), "until they leave");
    }
    #[test]
    fn grows_with_the_minutes_as_in_real_games() {
        let game = |min: f64| ad(min * 60_000. - CLOCK);
        assert_eq!([0.9, 3.2, 4.1, 5.9, 13.5, 14.5, 30.].map(game), [182., 218., 230., 242., 338., 350., 350.]);
    }
    #[test]
    fn warms_up_on_champions_and_cools_down() {
        let mut t = Turret::new(0);
        let v = [0., 1336., 2672., 4008., 5344., 10_400.].map(|now| (t.burns(now, 0.) / ad(now) * 10.).round());
        assert_eq!(v, [10., 15., 20., 25., 25., 10.]);
        // (the first shot at somebody with 26 of armour, at level 1)
        assert!((Turret::new(0).burns(0., 26.) - 154.).abs() < 0.1);
    }
    #[test]
    fn a_shot_every_so_often() {
        let mut t = Turret::new(0);
        t.look(0, &[near(20, Some(Melee), 300.)]);
        (0..600).for_each(|i| t.shoot(f64::from(i) * 5., 300.));
        assert_eq!(t.swings.iter().map(|s| (s.begins, s.fires)).collect::<Vec<_>>(), [(0., 267.), (1340., 1607.), (2680., 2947.)]);
    }
    #[test]
    fn blows_take_what_they_take_in_real_games() {
        let took = |much: f64| {
            let mut t = Turret::new(0);
            t.look(0, &[near(20, Some(Melee), 300.)]);
            t.hit(100, much).round()
        };
        assert_eq!([took(11. * from_minion(Melee)), took(21. * from_minion(Caster)), took(37.5 * from_minion(Siege))], [4., 8., 20.]);
        assert_eq!([took(69. * from_champion(600.)), took(100. * from_champion(125.))], [43., 75.]);
    }
    #[test]
    fn alone_it_loses_little() {
        let mut t = Turret::new(0);
        assert_eq!(t.hit(0, 160.).round(), 20.);
        t.look(1000, &[near(20, Some(Melee), 300.)]);
        assert_eq!([t.hit(3900, 160.).round(), t.hit(4100, 160.).round()], [100., 20.]);
    }
    #[test]
    fn a_plating_that_falls_makes_it_harder_for_a_while() {
        let mut t = Turret::new(0);
        let mut hit = |now| {
            t.beset = f64::from(now);
            t.hit(now, 160.).round()
        };
        let v: Vec<f64> = (0..10).map(|_| hit(0)).collect();
        assert!(v[..9].iter().all(|x| *x == 100.) && v[9] < 100. && hit(BULWARK_MS) == 100., "{v:?}");
    }
    #[test]
    fn falls_and_shoots_no_more() {
        let mut t = Turret::new(0);
        let all = [near(20, Some(Melee), 300.)];
        t.look(0, &all);
        t.shoot(0., 300.);
        t.hit(100, 1e6);
        assert_eq!((t.fell, t.target(), t.hps.last(), t.swings[0].stopped), (Some(100), None, Some(&(100, 0)), Some(100.)));
        t.help(200, all[0]);
        assert_eq!(t.target(), None);
    }
}
