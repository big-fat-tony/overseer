//! Where Miss Fortune's Q would bounce, and where it went. An offer is advice, so it uses only what her team knows at that moment: who is seen, where
//! they stand, their health, and how they are walking just then, carried on until the shot would arrive about half a second later. Nobody knows
//! whether they will turn, so it must hold if they walk on and if they stop, with some room to spare (`Care`). What a Q did is told as it was.
//! The rule's numbers come with the file (`format::BounceRule`).
use crate::more::{foes, team_of};
use crate::replay::on_legs;
use crate::{ChampionNow, Replay};
use ovr_format::*;

type P = [f64; 2];

/// A guess until her first Q tells: milliseconds until a shot leaves.
const WINDUP: Ms = 200;
/// So long a word stands, and the cone after the first hit.
const AFTER: Ms = 1500;
const CONE_AFTER: Ms = 1200;
/// Not while she stands this close to an enemy turret.
const TURRET: f64 = 900.;
/// Offers are worked out this often.
const TICK: u32 = 100;
/// A champion who gets this much further in a tick did not walk.
const LEAP: f64 = 100.;
/// What a Q on anyone but their marksman is worth beside one on him, one that surely crits (the first shot kills its target), one that kills.
const OTHER: f64 = 0.6;
const CRIT: f64 = 1.5;
const KILL: f64 = 2.;
/// What a champion's armour leaves of the damage, in lane.
const ARMOUR: f64 = 0.7;

/// How sure an offer must be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Care {
    /// It must hold for each of these: so much of their way champions walk on, 0 they stop, 1 they go on as they do.
    pub walks: &'static [f64],
    /// Minions stop as well, else they always walk on.
    pub all_stop: bool,
    /// And if the champion were so many units further off, and everybody else so much nearer.
    pub spare: f64,
    /// And it must have held for so many ticks before.
    pub stood: u32,
}
/// For few offers and right ones. (Room to spare does more for that than waiting until one has stood a while.)
pub const CARE: Care = Care { walks: &[0., 1.], all_stop: true, spare: 40., stood: 0 };

/// A Q on `target` would bounce to `champion`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer {
    pub target: Who,
    pub champion: u8,
    /// The first shot kills, so the second surely crits.
    pub crit: bool,
    /// Where she, the target and the champion stand now.
    pub from: P,
    pub at: P,
    pub to: P,
    pub worth: f64,
}
/// A Q under way, or just over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub from: P,
    /// The first target: the cone begins here.
    pub at: P,
    /// After the first hit: how far the second shot is, what it goes to, and whether it is there.
    pub to: Option<(P, Went, bool)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// It hit this champion.
    Hit(u8),
    /// A bounce to a champion was on offer, and it went to another or to nobody.
    Elsewhere,
    Missed,
}

impl Offer {
    fn is_straight(&self) -> bool {
        self.target == u32::from(self.champion)
    }
}
fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn way(a: P, b: P, k: f64) -> P {
    [a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])]
}
fn minion(k: UnitKind) -> bool {
    matches!(k, UnitKind::Melee | UnitKind::Caster | UnitKind::Siege | UnitKind::Super)
}
/// Who of them gets the second shot, when the first comes from `from` and hits at `at`.
pub fn next(rule: &BounceRule, from: P, at: P, all: impl Iterator<Item = (Who, P)>) -> Option<Who> {
    next_but(rule, from, at, all, None)
}
/// The same if `but` were so much further off, and all others so much nearer.
fn next_but(rule: &BounceRule, from: P, at: P, all: impl Iterator<Item = (Who, P)>, but: Option<(Who, f64)>) -> Option<Who> {
    let u = [at[0] - from[0], at[1] - from[1]];
    let zone = |(who, p): (Who, P)| {
        let v = [p[0] - at[0], p[1] - at[1]];
        let more = but.map_or(0., |(w, by)| if w == who { by } else { -by });
        let d = (v[0].hypot(v[1]) + more).max(0.);
        let body = f64::from(if (who as usize) < PLAYERS { rule.champion } else { rule.minion }) - more;
        let off = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs() - (body / d.max(body.abs()).max(1.)).asin();
        let z = rule.cones.iter().position(|c| off <= f64::from(c.0).to_radians() && d <= f64::from(c.1))?;
        Some((z, d, who))
    };
    all.filter_map(zone).min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))).map(|x| x.2)
}

/// Somebody the shot could go to, and what is known of where they will be.
struct Body<'a> {
    who: Who,
    at: P,
    goes: Goes<'a>,
}
enum Goes<'a> {
    /// Units a millisecond.
    On(P),
    /// The orders so far.
    Legs(&'a [Leg]),
}
impl Body<'_> {
    fn is_champion(&self) -> bool {
        (self.who as usize) < PLAYERS
    }
    /// `ms` after `t`, if they go on for `share` of the way.
    fn then(&self, t: f64, ms: f64, share: f64) -> P {
        let on = match self.goes {
            Goes::On(v) => [self.at[0] + v[0] * ms, self.at[1] + v[1] * ms],
            Goes::Legs(l) => on_legs(l, t + ms),
        };
        way(self.at, on, share)
    }
}

impl Replay {
    fn shots_of(&self, by: u8) -> impl DoubleEndedIterator<Item = &Ricochet> {
        self.bounces().into_iter().flat_map(|b| &b.shots).filter(move |s| s.by == by)
    }
    fn apart(&self, h: u8, t: Ms) -> bool {
        self.bounces().is_some_and(|b| b.apart.iter().any(|a| a.0 == h && a.1 <= t && t < a.2))
    }
    /// The lane minions and champions against `by` that her team sees.
    fn bodies<'a>(&'a self, by: u8, all: &[ChampionNow], t: f64) -> Vec<Body<'a>> {
        let (team, side) = (team_of(foes(by).start), usize::from(by >= 5));
        let before = self.champions(t - f64::from(TICK));
        let there = |c: &&ChampionNow| foes(by).contains(&c.player) && !c.dead && c.seen_by_enemy && !self.apart(c.player, t as Ms);
        let champions = all.iter().filter(there).map(|c| {
            // (out of the fog: how they walk is not known yet)
            let was = before.iter().find(|b| b.player == c.player && !b.dead && b.seen_by_enemy).map_or(c.at, |b| b.at);
            let v = if far(was, c.at) < LEAP { [0, 1].map(|i| (c.at[i] - was[i]) / f64::from(TICK)) } else { [0.; 2] };
            Body { who: c.player.into(), at: c.at, goes: Goes::On(v) }
        });
        let units = self.units(t).filter(|u| minion(u.unit.kind) && u.unit.team == team && u.seen[side]).map(|u| {
            let known = u.unit.legs.partition_point(|l| f64::from(l.t) <= t).max(1);
            Body { who: u.unit.id, at: u.at, goes: Goes::Legs(&u.unit.legs[..known.min(u.unit.legs.len())]) }
        });
        champions.chain(units).collect()
    }
    /// Milliseconds from the press of `by` until the first shot is `reach` away.
    pub fn until_hit(&self, by: u8, reach: f64, t: f64) -> Option<f64> {
        let rule = &self.bounces()?.rule;
        let windup = self.shots_of(by).rev().find(|s| f64::from(s.t) < t).map_or(WINDUP, |s| s.fired - s.t);
        Some(f64::from(windup) + reach / f64::from(rule.speed.max(1)) * 1000. + f64::from(rule.late))
    }
    /// The best bounce to a champion that `by` could press at `t`. None also while a Q straight on a champion is worth more.
    pub fn bounce(&self, by: u8, t: f64) -> Option<Offer> {
        self.bounce_with(by, t, &CARE)
    }
    pub fn bounce_with(&self, by: u8, t: f64, care: &Care) -> Option<Offer> {
        let rule = &self.bounces()?.rule;
        let (ms, tick) = (t.max(0.) as Ms, t.max(0.) as u32 / TICK);
        let she = self.champions(t).into_iter().find(|c| c.player == by && !c.dead)?;
        let ready = self.shots_of(by).rev().find(|s| s.t <= ms).is_none_or(|s| s.ready <= ms);
        if !ready || she.mana.is_some_and(|m| m < rule.mana.into()) {
            return None;
        }
        // (at whole ticks: between them a champion's place is drawn on the way to the next one, which nobody knows yet)
        let now = self.offers(by, tick, care);
        if now.iter().all(|o| o.is_straight()) {
            return None;
        }
        let before: Vec<Vec<Offer>> = (1..=care.stood).map(|i| tick.checked_sub(i).map_or(vec![], |k| self.offers(by, k, care))).collect();
        let stood = |o: &Offer| before.iter().all(|v| v.iter().any(|x| (x.target, x.champion) == (o.target, o.champion)));
        // (of equal ones a bounce, and the oldest minion, so that it does not jump to and fro)
        let best = now
            .into_iter()
            .filter(|o| o.is_straight() || stood(o))
            .max_by(|a, b| a.worth.total_cmp(&b.worth).then(b.is_straight().cmp(&a.is_straight())).then(b.target.cmp(&a.target)))?;
        // (either may be gone since the tick)
        let all = self.champions(t);
        let to = all.iter().find(|c| c.player == best.champion && !c.dead && c.seen_by_enemy)?.at;
        let at = self.units(t).find(|u| u.unit.id == best.target && u.seen[usize::from(by >= 5)])?.at;
        (!best.is_straight()).then_some(Offer { from: she.at, at, to, ..best })
    }
    /// Every Q on a champion she could press then if it were ready, straight or by a bounce.
    fn offers(&self, by: u8, tick: u32, care: &Care) -> Vec<Offer> {
        self.offers_at(by, f64::from(tick * TICK), care).unwrap_or_default()
    }
    fn offers_at(&self, by: u8, t: f64, care: &Care) -> Option<Vec<Offer>> {
        let b = self.bounces()?;
        let foe = b.of.iter().find(|o| o.0 == by)?.1;
        let (reach, ms) = (f64::from(b.rule.reach), t as Ms);
        let champions = self.champions(t);
        let she = champions.iter().find(|c| c.player == by && !c.dead)?;
        let shoots = |k: BuildingKind| !matches!(k, BuildingKind::Fountain | BuildingKind::Crystal);
        let turret = |b: &crate::BuildingNow| {
            b.standing && shoots(b.building.kind) && b.building.team != team_of(by) && far(b.building.at.map(f64::from), she.at) < TURRET
        };
        if self.rank(by, 0, ms) == Some(0) || she.control.iter().any(|c| holds(c)) || self.buildings(ms).any(|b| turret(&b)) {
            return None;
        }
        // (the least of the last three: one may have been a crit)
        let damage = self.shots_of(by).rev().filter(|s| s.then.as_ref().is_some_and(|x| x.hit <= ms)).filter_map(|s| s.damage).take(3).min().map(f64::from);
        let worth = |h: u8, crit: bool| {
            let hp = champions.iter().find(|c| c.player == h).and_then(|c| c.hp).filter(|x| *x > 0);
            let more = if crit { CRIT } else { 1. };
            if hp.zip(damage).is_some_and(|(hp, d)| f64::from(hp) <= d * ARMOUR * more) {
                return KILL;
            }
            more * if Some(h) == foe { 1. } else { OTHER }
        };
        let all = self.bodies(by, &champions, t);
        let near = |b: &&Body| far(b.at, she.at) <= reach;
        let straight = all.iter().filter(|b| b.is_champion()).filter(near).map(|b| {
            let champion = b.who as u8;
            Offer { target: b.who, champion, crit: false, from: she.at, at: b.at, to: b.at, worth: worth(champion, false) }
        });
        let bounce = |x: &Body| {
            let after = self.until_hit(by, far(x.at, she.at), t)?;
            let goes = |b: &Body, share: f64| (b.who, b.then(t, after, if b.is_champion() || care.all_stop { share } else { 1. }));
            let gets = |share: f64, but: Option<(Who, f64)>| {
                next_but(&b.rule, she.at, goes(x, share).1, all.iter().filter(|b| b.who != x.who).map(|b| goes(b, share)), but)
            };
            let to = gets(*care.walks.first()?, None).filter(|w| (*w as usize) < PLAYERS)?;
            if !care.walks.iter().all(|s| gets(*s, Some((to, care.spare))) == Some(to)) {
                return None;
            }
            let crit = self.health(x.who, t).zip(damage).is_some_and(|(hp, d)| f64::from(hp) <= d);
            let champion = to as u8;
            Some(Offer { target: x.who, champion, crit, from: she.at, at: x.at, to: all.iter().find(|b| b.who == to)?.at, worth: worth(champion, crit) })
        };
        Some(straight.chain(all.iter().filter(|b| !b.is_champion()).filter(near).filter_map(bounce)).collect())
    }
    /// The Q of `by` from its cast until a moment after its first hit.
    pub fn bounced(&self, by: u8, t: f64) -> Option<Shot> {
        let speed = f64::from(self.bounces()?.rule.speed);
        let (s, x) = self.shots_of(by).rev().filter(|s| f64::from(s.t) <= t).find_map(|s| Some((s, s.then.as_ref()?)))?;
        if t >= f64::from(x.hit + CONE_AFTER) {
            return None;
        }
        let (from, at, to) = (x.from.map(f64::from), x.at.map(f64::from), x.to.map(f64::from));
        let ms = t - f64::from(x.hit);
        if ms >= 0. {
            let share = (ms * speed / 1000. / far(at, to).max(1.)).min(1.);
            return Some(Shot { from, at, to: Some((way(at, to, share), x.went, share == 1.)) });
        }
        // (she may still turn away: until the shot leaves it is where she stands)
        let from = if t < f64::from(s.fired) { self.whereabouts(by.into(), t).unwrap_or(from) } else { from };
        // (it flies at them, but where they are is known only as long as her team sees them; and where it hits is not known before)
        let at = s.target.map_or(Some(at), |w| self.place_for(Some(team_of(by)), w, t))?;
        Some(Shot { from, at, to: None })
    }
    /// How the last one went, for a moment after it.
    pub fn bounce_word(&self, by: u8, t: f64) -> Option<Word> {
        let b = self.bounces()?;
        let speed = f64::from(b.rule.speed.max(1));
        let after = |from: f64| from <= t && t < from + f64::from(AFTER);
        let shot = self.shots_of(by).rev().filter(|s| f64::from(s.t) <= t).find_map(|s| {
            let x = s.then.as_ref()?;
            let (at, to) = (x.at.map(f64::from), x.to.map(f64::from));
            after(f64::from(x.hit) + far(at, to) / speed * 1000.).then_some((s, x.went))
        });
        if let Some((s, went)) = shot {
            // (what was on offer as she pressed)
            let offer = || self.bounce(by, f64::from(s.t) - 1.).is_some_and(|o| Some(o.target) == s.target);
            return match went {
                Went::Champion(h) => Some(Word::Hit(h)),
                _ => offer().then_some(Word::Elsewhere),
            };
        }
        // (only one that was drawn: a word about nothing would puzzle)
        let drawn = |m: &(u8, Ms, Ms)| (m.1 / TICK..=m.2 / TICK).any(|k| self.bounce(by, f64::from(k * TICK)).is_some());
        b.missed.iter().any(|m| m.0 == by && after(f64::from(m.2)) && drawn(m)).then_some(Word::Missed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: Who = 0x4000_0200;
    /// Not the real numbers: those come with a file.
    fn rule() -> BounceRule {
        BounceRule { cones: vec![(12, 450), (28, 450), (85, 140)], champion: 60, minion: 45, reach: 620, mana: 35, speed: 1500, late: 50 }
    }
    fn to(v: &[(Who, P)]) -> Option<Who> {
        next(&rule(), [0., 0.], [500., 0.], v.iter().copied())
    }
    #[test]
    fn who_gets_the_second_shot() {
        // the nearest in the narrow cone, a champion or not; a nearer one further off the line does not count
        assert_eq!(to(&[(1, [900., 0.]), (Q, [700., 0.])]), Some(Q));
        assert_eq!(to(&[(1, [900., 0.]), (Q, [600., 150.])]), Some(1));
        // the body counts
        assert_eq!(to(&[(1, [900., 0.]), (Q, [594., 34.])]), Some(Q));
        assert_eq!((to(&[(1, [1010., 0.])]), to(&[(1, [400., 0.])])), (None, None));
    }

    /// 0 shoots along x: a minion at 500, their marksman 5 at 900 walking away along y from 10 s on; seen until 20 s. One Q at 5 s.
    fn game(change: impl Fn(&mut Bounces, &mut Segment)) -> Replay {
        let steps = (SEGMENT_MS / PLACE_MS) as i16;
        let still =
            |x: i16| Champion { places: Places::new(&vec![[x, 0]; steps as usize + 1]), mana: Steps::new([(0, 100), (22_000, 30)]), ..Default::default() };
        let mut champions = vec![Champion::default(); 10];
        champions[0] = still(0);
        let walk: Vec<Point> = (0..=steps).map(|i| [900, (i - 100).max(0) * 30]).collect();
        champions[5] = Champion { places: Places::new(&walk), seen: vec![(0, 20_000)], ..Default::default() };
        let creep = Unit {
            id: Q,
            kind: UnitKind::Melee,
            team: Team::Red,
            name: None,
            owner: None,
            born: 0,
            gone: None,
            killer: None,
            legs: vec![Leg { t: 0, speed: 0, path: vec![[500, 0]], dash: false }],
            hp: Steps::new([(0, 400), (14_000, 60)]),
            hp_max: Steps::new([(0, 400)]),
            strikes: Marks::default(),
            starts: Marks::default(),
            slots: vec![],
            windups: vec![],
            walked: 0,
            seen: [vec![(0, 30_000)], vec![]],
        };
        let mut s = Segment { champions, units: vec![creep], ..Default::default() };
        let then = Second { hit: 5600, from: [0, 0], at: [500, 0], to: [900, 0], went: Went::Champion(5) };
        let shot = Ricochet { by: 0, t: 5000, fired: 5200, target: Some(Q), ready: 9000, damage: Some(80), then: Some(then) };
        let mut b = Bounces { of: vec![(0, Some(5))], rule: rule(), shots: vec![shot], missed: vec![(0, 9500, 10_000)], apart: vec![] };
        change(&mut b, &mut s);
        let file =
            write(&Meta { end: 30_000, ..Default::default() }, &Tables { players: vec![PlayerTable::default(); 10], ..Default::default() }, None, None, &[s]);
        let mut r = Replay::default();
        r.push(&with_bounces(file, &b)).unwrap();
        r
    }
    fn on(r: &Replay, t: f64) -> Option<(Who, u8, bool)> {
        r.bounce(0, t).map(|o| (o.target, o.champion, o.crit))
    }

    #[test]
    fn an_offer() {
        let r = game(|_, _| ());
        assert_eq!(on(&r, 4000.), Some((Q, 5, false)));
        let o = r.bounce(0, 4000.).unwrap();
        assert_eq!((o.from, o.at, o.to), ([0., 0.], [500., 0.], [900., 0.]));
        assert!(r.bounce(1, 4000.).is_none(), "only for her");
        // on cooldown
        assert_eq!([5100., 8999., 9000.].map(|t| on(&r, t).is_some()), [false, false, true]);
        // he sets off at 10 s, which nobody can know before; a tick later he is seen walking out of the cone
        assert_eq!([9900., 10_000., 10_100., 14_000.].map(|t| on(&r, t).is_some()), [true, true, false, false]);
    }
    /// Whatever comes after a moment, the offer at that moment is the same.
    #[test]
    fn an_offer_knows_nothing_of_later() {
        let stands = game(|_, s| s.champions[5].places = Places::new(&vec![[900, 0]; 301]));
        for t in [4000., 9900.] {
            let ms = t as Ms;
            let i = (ms / PLACE_MS) as usize;
            let r = game(|b, s| {
                // he blinks away, vanishes and is hurt; the minion turns, is hurt and dies; the coach has nothing to say
                s.champions[5].places = Places::new(&(0..=300).map(|k| if k <= i { [900, 0] } else { [900, 2000] }).collect::<Vec<Point>>());
                s.champions[5].seen = vec![(0, ms + 1)];
                s.champions[5].hp = Steps::new([(ms + 1, 1)]);
                s.units[0].legs.push(Leg { t: ms + 1, speed: 400, path: vec![[500, 0], [500, 3000]], dash: false });
                s.units[0].hp = Steps::new([(0, 400), (ms + 1, 1)]);
                s.units[0].gone = Some(ms + 50);
                b.missed.clear();
                b.shots.retain(|x| x.t <= ms);
            });
            assert!(on(&r, t).is_some());
            assert_eq!(r.bounce(0, t), stands.bounce(0, t));
        }
    }
    #[test]
    fn it_must_hold_if_they_walk_on_and_if_they_stop() {
        // he runs into the cone: nothing while he would only be in it if he goes on, nor while he is only just in it
        let r = game(|_, s| s.champions[5].places = Places::new(&(0..=300).map(|i| [800, (900 - i * 30).max(0)]).collect::<Vec<Point>>()));
        let first = (0..300).find(|i| on(&r, f64::from(*i) * 100.).is_some()).unwrap();
        let y = f64::from(900 - first * 30);
        let edge = |more: f64| {
            let p = [300., y + more];
            p[1].atan2(p[0]) - (60. / far(p, [0., 0.])).asin() <= 28f64.to_radians()
        };
        assert!(edge(0.) && edge(30.) && !edge(90.), "{y}");
        // two champions, one hardly nearer: it is not sure who gets it
        let two = |x: i16| {
            game(move |_, s| {
                s.champions[5].places = Places::new(&vec![[900, 0]; 301]);
                s.champions[6] = Champion { places: Places::new(&vec![[x, 0]; 301]), seen: vec![(0, 30_000)], ..Default::default() };
            })
        };
        assert_eq!((on(&two(880), 4000.), on(&two(780), 4000.)), (None, Some((Q, 6, false))));
    }
    #[test]
    fn what_forbids_it() {
        let stands = |s: &mut Segment| s.champions[5].places = Places::new(&vec![[900, 0]; 301]);
        let r = game(|_, s| stands(s));
        // the first shot kills the minion then
        assert_eq!((on(&r, 13_000.), on(&r, 14_500.)), (Some((Q, 5, false)), Some((Q, 5, true))));
        let r = game(|_, s| {
            stands(s);
            s.champions[5].seen = vec![(1000, 1400), (3000, 3500)];
        });
        assert_eq!([900., 1200., 1400., 3000.].map(|t| on(&r, t).is_some()), [false, true, false, true], "only while he is seen");
        let r = game(|_, s| {
            stands(s);
            s.units[0].gone = Some(12_000);
        });
        assert_eq!([11_900., 12_000.].map(|t| on(&r, t).is_some()), [true, false], "nobody knows that it dies until it does");
        let r = game(|_, s| stands(s));
        assert_eq!(on(&r, 20_100.), None, "nobody sees him");
        let r = game(|_, s| {
            stands(s);
            s.champions[5].seen = vec![(0, 30_000)];
            s.champions[0].control = vec![(12_000, 13_000, "stun".into()), (15_000, 16_000, "slow".into())];
        });
        assert_eq!([12_500., 15_500., 21_000., 23_000.].map(|t| on(&r, t).is_some()), [false, true, true, false], "stunned, slowed, free, no mana");
        let r = game(|b, s| {
            stands(s);
            b.apart = vec![(5, 0, 12_000)];
        });
        assert_eq!([4000., 12_500.].map(|t| on(&r, t).is_some()), [false, true]);
        // straight in reach he is worth as much as by the bounce; if the bounce goes to another, more
        let r = game(|b, s| {
            s.champions[6] = Champion { places: Places::new(&vec![[0, 600]; 301]), seen: vec![(0, 30_000)], ..Default::default() };
            stands(s);
            b.of = vec![(0, Some(6))];
        });
        assert_eq!(on(&r, 4000.), None);
        // a file without them
        let r = Replay::default();
        assert!(r.bounce(0, 0.).is_none() && r.bounced(0, 0.).is_none() && r.bounce_word(0, 0.).is_none());
    }
    #[test]
    fn a_shot_and_its_word() {
        let r = game(|_, _| ());
        assert!(r.bounced(0, 4999.).is_none() && r.bounced(0, 6800.).is_none());
        assert_eq!(r.bounced(0, 5300.).unwrap(), Shot { from: [0., 0.], at: [500., 0.], to: None });
        assert_eq!(r.bounced(0, 5700.).unwrap().to, Some(([650., 0.], Went::Champion(5), false)));
        assert_eq!(r.bounced(0, 6000.).unwrap().to, Some(([900., 0.], Went::Champion(5), true)));
        // at a champion who walks off north into the fog: there it stays where they were seen last
        let gone = |until: Ms| {
            game(|b, s| {
                b.shots[0].target = Some(5);
                let walk: Vec<Point> = (0..=(SEGMENT_MS / PLACE_MS) as i16).map(|i| [500, i * 10]).collect();
                s.champions[5] = Champion { places: Places::new(&walk), seen: vec![(0, until)], ..Default::default() };
            })
        };
        let at = |until: Ms, t: f64| gone(until).bounced(0, t).unwrap().at;
        assert_eq!(at(20_000, 5500.), [500., 550.]);
        assert!(at(5300, 5500.)[1] <= 530. && at(5300, 5400.) == at(5300, 5550.), "{:?}", at(5300, 5500.));
        // told when it is there, not before
        assert_eq!([5800., 5900., 7300., 7400.].map(|t| r.bounce_word(0, t)), [None, Some(Word::Hit(5)), Some(Word::Hit(5)), None]);
        assert_eq!([9999., 10_000., 11_500.].map(|t| r.bounce_word(0, t)), [None, Some(Word::Missed), None]);
        let r = game(|b, _| b.missed = vec![(0, 24_000, 25_000)]);
        assert_eq!(r.bounce_word(0, 25_100.), None, "nothing was drawn");
        let r = game(|b, _| b.shots[0].then.as_mut().unwrap().went = Went::Nowhere);
        assert_eq!(r.bounce_word(0, 5900.), Some(Word::Elsewhere));
        let r = game(|b, _| {
            b.shots[0].then.as_mut().unwrap().went = Went::Other;
            b.shots[0].target = Some(Q + 1);
        });
        assert_eq!(r.bounce_word(0, 5900.), None, "nothing was on offer there");
    }
}
