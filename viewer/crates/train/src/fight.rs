//! Two waves of minions that fight in the bottom lane, and two champions beside them: who attacks whom, what it takes, and who dies.
//!
//! As in the game a minion stays with its target until that is dead or out of reach. It then takes the nearest minion, and a champion only if there is
//! none; but it turns on a champion who attacks one of its own side's beside it (the wiki's "Minion", "Behavior"). At each end stands a turret, see
//! [`crate::turret`]: the minions attack it when no minion is near.
use crate::game::{STEP, Walker};
use crate::stats::{self, APART_MS, Arm, Body, MinionStats, ON_CHAMPIONS, SIEGE_EVERY, STANDS, minion, through};
use crate::spells::Kind;
use crate::{strokes, xp};
use crate::turret::{self, Near, Turret};
use crate::{At, BODY, ahead, far};
use ovr_format::{PLAYERS, UnitKind, Who};
use ovr_scene::Timings;

/// The player, and the enemy: numbers of the replay.
pub const ME: Who = 0;
pub const FOE: Who = 5;
/// The first minion's number: a replay's units have such ones. (Those before are the turrets'.)
const FIRST: Who = 0x4000_0011;
/// The way of the minions down the bottom lane, from blue to red: the middle of where they walk in the first waves of real games.
const WAY: [At; 14] = [
    [7549., 1214.],
    [8521., 1216.],
    [9500., 1254.],
    [10463., 1320.],
    [11290., 1471.],
    [11954., 1789.],
    [12506., 2262.],
    [12934., 2780.],
    [13307., 3396.],
    [13592., 4148.],
    [13736., 5036.],
    [13741., 6020.],
    [13709., 7041.],
    [13678., 8099.],
];
/// Where on it a round is: units from its start. The place is [`crate::lane::Lane::Bot`]'s.
const MIDDLE: f64 = 5351.7;
/// The first wave comes from so far to both sides: out of the picture, and there soon. The turrets are at 2430.
const FROM: f64 = 1900.;
/// The others from behind the turrets, where nobody looks either; they set out so much sooner, in ms (at 350 units a second).
const BACK: f64 = 5000.;
pub const LEAD: u32 = 8855;
/// A minion that gets so far past the middle, behind the other side's fallen turret, is gone.
const OUT: f64 = 4000.;
/// So often a minion looks around.
const THINK: u32 = 100;
/// It turns to another target than one it cannot reach after so long, and stays angry at a champion for so long. The wiki says "every few seconds"; assumed.
const TIRED: f64 = 1000.;
const ANGRY: f64 = 3000.;
/// Champions that attack a champion are seen by minions this near, and attacked if they are this near themselves (wiki).
const CALL: f64 = 1000.;
const AGGRO: f64 = 500.;
/// The dead are kept for so long: the film still shows them.
const KEPT: u32 = 36_000;

/// The place so far along the lane, counted from the middle of the round; red is ahead.
pub fn along(s: f64) -> At {
    let mut left = (s + MIDDLE).max(0.);
    for w in WAY.windows(2) {
        let long = far(w[0], w[1]);
        if left <= long {
            return ahead(w[0], w[1], left);
        }
        left -= long;
    }
    WAY[WAY.len() - 1]
}
/// How far along the lane a place is.
pub fn how_far(p: At) -> f64 {
    let (mut best, mut before) = ((f64::MAX, 0.), 0.);
    for w in WAY.windows(2) {
        let long = far(w[0], w[1]);
        let k = (((p[0] - w[0][0]) * (w[1][0] - w[0][0]) + (p[1] - w[0][1]) * (w[1][1] - w[0][1])) / long).clamp(0., long);
        let off = far(ahead(w[0], w[1], k), p);
        if off < best.0 {
            best = (off, before + k);
        }
        before += long;
    }
    best.1 - MIDDLE
}

/// One attack, from its windup on. Milliseconds of the round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    pub on: Who,
    pub begins: f64,
    /// The shot leaves, or the blow lands.
    pub fires: f64,
    pub fired: bool,
    /// Broken off before.
    pub stopped: Option<f64>,
    /// It arrives, as far as is known now; None: it never does.
    pub lands: Option<f64>,
    pub landed: bool,
    /// Which of its attacks; see [`strokes`].
    pub which: u8,
}
impl Swing {
    pub(crate) fn new(on: Who, now: f64, arm: &Arm, away: f64) -> Swing {
        let fires = now + arm.windup;
        Swing { on, begins: now, fires, fired: false, stopped: None, lands: Some(fires + arm.missile.map_or(0., |v| away / v * 1000.)), landed: false, which: 0 }
    }
    pub fn winds(&self, now: f64) -> bool {
        !self.fired && self.stopped.is_none() && self.begins <= now
    }
    /// On its way: to be reckoned with.
    pub fn flies(&self) -> bool {
        self.fired && !self.landed && self.lands.is_some()
    }
}

/// From `t` on straight from one place to another, to stay there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub t: u32,
    pub from: At,
    pub to: At,
}
pub struct Minion {
    pub id: Who,
    pub kind: UnitKind,
    pub red: bool,
    pub stats: MinionStats,
    pub hp: f64,
    /// Its health at each change.
    pub hps: Vec<(u32, i32)>,
    pub born: u32,
    /// When it died, and by whom; nobody: it got through.
    pub gone: Option<(u32, Option<Who>)>,
    pub legs: Vec<Stretch>,
    pub swings: Vec<Swing>,
    target: Option<Who>,
    /// Since when it cannot reach it.
    far_since: Option<f64>,
    angry: Option<(Who, f64)>,
    ready: f64,
    /// It looks around again.
    wakes: u32,
}
impl Minion {
    pub fn at(&self, now: f64) -> At {
        let Some(l) = self.legs.last() else { return [0.; 2] };
        ahead(l.from, l.to, (self.stats.speed * (now - f64::from(l.t)).max(0.) / 1000.).min(far(l.from, l.to)))
    }
    fn walks(&self, now: f64) -> bool {
        self.legs.last().is_some_and(|l| far(self.at(now), l.to) > 0.5)
    }
    fn go(&mut self, now: u32, to: At) {
        let from = self.at(now.into());
        // (on the way it is already on)
        if self.legs.last().is_some_and(|l| far(l.to, to) < 1.) {
            return;
        }
        self.legs.push(Stretch { t: now, from, to });
    }
    fn stand(&mut self, now: u32) {
        if self.walks(now.into()) {
            self.go(now, self.at(now.into()));
        }
    }
    pub fn lives(&self) -> bool {
        self.gone.is_none()
    }
}

/// What a champion was told to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Stand,
    Go(At),
    /// Walk into reach and attack, again and again.
    Attack(Who),
    /// Walk there, and attack whoever comes into reach.
    Sweep(At),
}
pub struct Laner {
    pub id: Who,
    pub champion: &'static str,
    pub name: &'static str,
    pub level: u32,
    pub xp: f64,
    pub body: Body,
    pub walk: Walker,
    pub hp: f64,
    pub hps: Vec<(u32, i32)>,
    pub order: Order,
    pub swings: Vec<Swing>,
    /// How many attacks it has begun so far.
    begun: usize,
    ready: f64,
    /// Casts, and does nothing else until then.
    pub busy: f64,
    /// Dead: since when, and until when.
    pub dead: Option<(f64, f64)>,
    /// Since when it has which level, and every death so far.
    pub levels: Vec<(u32, u32)>,
    /// And its full health then.
    pub fulls: Vec<(u32, i32)>,
    pub deaths: Vec<(f64, f64)>,
}
impl Laner {
    pub fn new(id: Who, (champion, name): (&'static str, &'static str), level: u32, speed: f64, at: At, t: &Timings) -> Laner {
        let body = stats::champion(champion, level, t);
        Laner {
            id,
            champion,
            name,
            level,
            xp: xp::needs(level),
            body,
            walk: Walker { at, to: at, speed },
            hp: body.hp,
            hps: vec![(0, body.hp as i32)],
            order: Order::Stand,
            swings: vec![],
            begun: 0,
            ready: 0.,
            busy: 0.,
            dead: None,
            levels: vec![(0, level)],
            fulls: vec![(0, body.hp as i32)],
            deaths: vec![],
        }
    }
    pub fn red(&self) -> bool {
        self.id >= PLAYERS as Who / 2
    }
    /// Stronger, and with that much more health.
    fn grow(&mut self, level: u32, now: u32, t: &Timings) {
        if level == self.level {
            return;
        }
        let was = self.body.hp;
        (self.level, self.body) = (level, stats::champion(self.champion, level, t));
        self.levels.push((now, level));
        self.fulls.push((now, self.body.hp as i32));
        self.heal(self.body.hp - was, now);
    }
    pub fn heal(&mut self, by: f64, now: u32) {
        self.hp = (self.hp + by).min(self.body.hp);
        self.hps.push((now, self.hp.ceil() as i32));
    }
    /// Dead until then.
    pub fn dies(&mut self, now: f64, until: f64) {
        self.dead = Some((now, until));
        self.deaths.push((now, until));
    }
    pub fn winds(&self, now: f64) -> bool {
        self.swings.last().is_some_and(|s| s.winds(now))
    }
    pub fn lives(&self) -> bool {
        self.dead.is_none()
    }
    /// Milliseconds until it can attack again.
    pub fn rests(&self, now: f64) -> f64 {
        (self.ready - now).max(0.)
    }
    /// From middle to middle, to attack somebody so wide.
    pub fn reach(&self, radius: f64) -> f64 {
        self.body.arm.range + BODY + radius
    }
    /// Another order: a windup for anybody else is broken off, and may begin anew at once.
    pub fn tell(&mut self, o: Order, now: f64) {
        if let Some(s) = self.swings.last_mut().filter(|s| s.winds(now)) {
            if o == Order::Attack(s.on) || matches!(o, Order::Sweep(_)) {
                self.order = o;
                return;
            }
            (s.stopped, s.lands) = (Some(now), None);
            self.ready = now;
        }
        self.order = o;
        self.walk.to = match o {
            Order::Go(p) | Order::Sweep(p) => p,
            _ => self.walk.at,
        };
    }
}

/// Something shot at somebody: it follows them.
struct Missile {
    by: Who,
    on: Who,
    at: At,
    speed: f64,
    /// Which of the shooter's attacks.
    began: f64,
}
/// What happened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// A champion's attack leaves.
    Fired { by: Who, on: Who },
    /// It did so much.
    Hit { by: Who, on: Who, took: f64 },
    /// A minion died, or (by nobody) got through.
    Fell { who: Who, by: Option<Who> },
    /// A champion.
    Died { who: Who },
}

/// Damage of one hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Took {
    pub t: u32,
    pub by: Who,
    pub on: Who,
    pub much: f64,
    pub kind: Kind,
}

pub struct Fight {
    /// Always whole steps.
    pub now: u32,
    pub minions: Vec<Minion>,
    pub me: Laner,
    pub foe: Option<Laner>,
    pub turrets: Vec<Turret>,
    missiles: Vec<Missile>,
    /// Minions still to come: when, which, for red, how often grown, and from how far.
    coming: Vec<(u32, UnitKind, bool, u32, f64)>,
    timings: Timings,
    next_id: Who,
    /// What champions did or took.
    pub hits: Vec<Took>,
}
type Open<'a> = &'a dyn Fn(At, At) -> bool;
impl Fight {
    pub fn new(me: Laner, foe: Option<Laner>, timings: Timings) -> Fight {
        Fight { now: 0, minions: vec![], me, foe, turrets: vec![], missiles: vec![], coming: vec![], timings, next_id: FIRST, hits: vec![] }
    }
    pub fn t(&self) -> f64 {
        self.now.into()
    }
    /// Somebody died there, killed by `by`: the champion of the other side gets the experience if they did it, or were near.
    fn teaches(&mut self, red: bool, at: At, by: Who, (much, near): (f64, f64)) {
        let now = self.now;
        let Some(l) = (if red { Some(&mut self.me) } else { self.foe.as_mut() }) else { return };
        if by == l.id || l.lives() && far(l.walk.at, at) <= near {
            l.xp += much;
            l.grow(xp::level(l.xp), now, &self.timings);
        }
    }
    /// The next wave of both sides sets out, the first from nearer: the third, sixth and so on (`wave` counts from 0) with a siege minion. `grown`: see [`stats::grown`].
    pub fn send(&mut self, wave: u32, grown: u32) {
        use UnitKind::*;
        let mut v = vec![Melee; 3];
        if (wave + 1).is_multiple_of(SIEGE_EVERY) {
            v.push(Siege);
        }
        v.extend([Caster; 3]);
        for (i, kind) in v.iter().enumerate() {
            for red in [false, true] {
                self.coming.push((self.now + i as u32 * APART_MS, *kind, red, grown, if wave == 0 { FROM } else { BACK }));
            }
        }
    }
    pub fn minion(&self, id: Who) -> Option<&Minion> {
        self.minions.binary_search_by_key(&id, |m| m.id).ok().map(|i| &self.minions[i])
    }
    pub fn laner(&self, id: Who) -> Option<&Laner> {
        if id == ME { Some(&self.me) } else { self.foe.as_ref().filter(|f| f.id == id) }
    }
    pub fn laner_mut(&mut self, id: Who) -> Option<&mut Laner> {
        if id == ME { Some(&mut self.me) } else { self.foe.as_mut().filter(|f| f.id == id) }
    }
    pub fn turret(&self, red: bool) -> Option<&Turret> {
        self.turrets.iter().find(|t| t.red == red && t.stands())
    }
    /// Those that live, of one side.
    pub fn of(&self, red: bool) -> impl Iterator<Item = &Minion> {
        self.minions.iter().filter(move |m| m.red == red && m.lives())
    }
    /// Whom the player can attack from where they are, the one nearest to `at`.
    pub fn in_reach(&self, at: At) -> Option<Who> {
        self.in_reach_of(&self.me, at)
    }
    fn in_reach_of(&self, l: &Laner, at: At) -> Option<Who> {
        let foe = self.foe.iter().filter(|f| l.id == ME && f.lives()).map(|f| f.id);
        let all = self.of(l.id == ME).map(|m| m.id).chain(foe).chain(self.turret(l.id == ME).map(|t| t.id));
        let there = all.filter_map(|w| Some((w, self.whereabouts(w)?))).filter(|(_, (p, wide))| far(*p, l.walk.at) <= l.reach(*wide));
        let away = |x: &(Who, (At, f64))| far(x.1.0, at) - x.1.1;
        there.min_by(|a, b| away(a).total_cmp(&away(b))).map(|x| x.0)
    }
    /// Where somebody alive is, and how wide.
    pub fn whereabouts(&self, id: Who) -> Option<(At, f64)> {
        if id < PLAYERS as Who {
            return self.laner(id).filter(|l| l.lives()).map(|l| (l.walk.at, BODY));
        }
        if let Some(t) = self.turrets.iter().find(|t| t.id == id) {
            return t.stands().then_some((t.at, turret::WIDE));
        }
        self.minion(id).filter(|m| m.lives()).map(|m| (m.at(self.t()), m.stats.radius))
    }
    /// Nobody comes any more, and none of red is left.
    pub fn done(&self) -> bool {
        self.coming.is_empty() && self.of(true).next().is_none()
    }
    /// A champion loses health.
    pub fn hurt(&mut self, who: Who, (by, kind): (Who, Kind), took: f64, deeds: &mut Vec<Deed>) {
        let now = self.now;
        self.hits.push(Took { t: now, by, on: who, much: took, kind });
        if by < PLAYERS as Who {
            self.helped(by, who);
        }
        let Some(l) = self.laner_mut(who).filter(|l| l.lives()) else { return };
        l.hp -= took;
        l.hps.push((now, l.hp.max(0.).ceil() as i32));
        if l.hp <= 0. {
            l.dead = Some((now.into(), f64::MAX));
            l.order = Order::Stand;
            l.walk.to = l.walk.at;
            if let Some(s) = l.swings.last_mut().filter(|s| s.winds(now.into())) {
                (s.stopped, s.lands) = (Some(now.into()), None);
            }
            let (at, level) = (l.walk.at, l.level);
            self.teaches(who == FOE, at, by, (xp::of_champion(level), xp::NEAR_CHAMPION));
            deeds.push(Deed::Died { who });
        }
    }

    /// A champion hurt another: does a turret see it?
    fn helped(&mut self, by: Who, who: Who) {
        let (Some((from, wide)), Some((at, _)), now) = (self.whereabouts(by), self.whereabouts(who), self.now) else { return };
        if let Some(t) = self.turrets.iter_mut().find(|t| t.red == (who == FOE) && far(t.at, at) <= turret::HELPS) {
            t.help(now, Near { who: by, kind: None, far: far(t.at, from), wide });
        }
    }

    pub fn step(&mut self, open: Open, deeds: &mut Vec<Deed>) {
        self.now += STEP;
        self.come();
        self.fly(deeds);
        self.laner_acts(ME, open, deeds);
        self.laner_acts(FOE, open, deeds);
        self.minions_act(open, deeds);
        self.turrets_act();
        if self.now.is_multiple_of(1000) {
            let now = self.now;
            self.minions.retain(|m| m.gone.is_none_or(|g| g.0 + KEPT > now));
            self.hits.retain(|h| h.t + KEPT > now);
            for l in std::iter::once(&mut self.me).chain(&mut self.foe) {
                l.swings.retain(|s| s.begins + f64::from(KEPT) > now.into());
            }
            self.turrets.iter_mut().for_each(|t| t.swings.retain(|s| s.begins + f64::from(KEPT) > now.into()));
        }
    }
    fn come(&mut self) {
        let now = self.now;
        while let Some(i) = self.coming.iter().position(|c| c.0 <= now) {
            let (due, kind, red, grown, from) = self.coming.remove(i);
            let stats = minion(kind, grown, &self.timings);
            let at = along(if red { from } else { -from });
            let id = self.next_id;
            self.next_id += 1;
            let legs = vec![Stretch { t: due, from: at, to: at }];
            let hps = vec![(due, stats.hp as i32)];
            self.minions.push(Minion {
                id,
                kind,
                red,
                stats,
                hp: stats.hp,
                hps,
                born: due,
                gone: None,
                legs,
                swings: vec![],
                target: None,
                far_since: None,
                angry: None,
                ready: 0.,
                wakes: now,
            });
        }
    }
    fn swings_of(&mut self, id: Who) -> Option<&mut Vec<Swing>> {
        if id < PLAYERS as Who {
            return self.laner_mut(id).map(|l| &mut l.swings);
        }
        if let Some(i) = self.turrets.iter().position(|t| t.id == id) {
            return Some(&mut self.turrets[i].swings);
        }
        self.minions.binary_search_by_key(&id, |m| m.id).ok().map(|i| &mut self.minions[i].swings)
    }
    fn fly(&mut self, deeds: &mut Vec<Deed>) {
        let (now, mut i) = (self.t(), 0);
        while i < self.missiles.len() {
            let there = self.whereabouts(self.missiles[i].on);
            let m = &mut self.missiles[i];
            let lands = there.map(|(p, _)| {
                m.at = ahead(m.at, p, (m.speed * f64::from(STEP) / 1000.).min(far(m.at, p)));
                now + far(m.at, p) / m.speed * 1000.
            });
            let (by, on, began, arrived) = (m.by, m.on, m.began, lands.is_some_and(|l| l <= now + 0.01));
            if let Some(s) = self.swings_of(by).and_then(|v| v.iter_mut().rev().find(|s| s.begins == began)) {
                (s.lands, s.landed) = (lands, arrived);
            }
            if lands.is_some() && !arrived {
                i += 1;
                continue;
            }
            self.missiles.remove(i);
            if arrived {
                self.lands(by, on, deeds);
            }
        }
    }
    /// An attack does its damage.
    fn lands(&mut self, by: Who, on: Who, deeds: &mut Vec<Deed>) {
        let to_champion = on < PLAYERS as Who;
        let armour = self.laner(on).map_or(0., |l| l.body.armour);
        if let Some(i) = self.turrets.iter().position(|t| t.id == by) {
            return self.turret_lands(i, on, armour, deeds);
        }
        if let Some(i) = self.turrets.iter().position(|t| t.id == on) {
            return self.on_turret(by, i, deeds);
        }
        let (ad, share) = match (self.laner(by), self.minion(by)) {
            (Some(l), _) => (l.body.arm.ad, 0.),
            (_, Some(m)) => (m.stats.arm.ad * if to_champion { ON_CHAMPIONS } else { 1. }, m.stats.share),
            _ => return,
        };
        if to_champion {
            let took = ad * through(armour);
            deeds.push(Deed::Hit { by, on, took });
            self.hurt(on, (by, Kind::Physical), took, deeds);
            if by < PLAYERS as Who {
                self.call(by, on);
            }
            return;
        }
        let Ok(i) = self.minions.binary_search_by_key(&on, |m| m.id) else { return };
        if !self.minions[i].lives() {
            return;
        }
        self.minion_loses(i, by, ad + share * self.minions[i].hp, deeds);
    }
    /// What a turret's shot does. One of a turret that fell meanwhile does nothing (wiki, "Turret").
    fn turret_lands(&mut self, i: usize, on: Who, armour: f64, deeds: &mut Vec<Deed>) {
        let (now, by) = (self.t(), self.turrets[i].id);
        if !self.turrets[i].stands() {
            return;
        }
        if on < PLAYERS as Who {
            let took = self.turrets[i].burns(now, armour);
            deeds.push(Deed::Hit { by, on, took });
            self.hurt(on, (by, Kind::Physical), took, deeds);
        } else if let Ok(m) = self.minions.binary_search_by_key(&on, |m| m.id) {
            let x = &self.minions[m];
            if x.lives() {
                self.minion_loses(m, by, x.stats.hp * turret::share(x.kind), deeds);
            }
        }
    }
    fn on_turret(&mut self, by: Who, i: usize, deeds: &mut Vec<Deed>) {
        let much = match (self.laner(by), self.minion(by)) {
            (Some(l), _) => l.body.arm.ad * turret::from_champion(l.body.arm.range),
            (_, Some(m)) => m.stats.arm.ad * turret::from_minion(m.kind),
            _ => return,
        };
        let (now, t) = (self.now, &mut self.turrets[i]);
        if !t.stands() {
            return;
        }
        let (on, took) = (t.id, t.hit(now, much));
        if by < PLAYERS as Who {
            self.hits.push(Took { t: now, by, on, much: took, kind: Kind::Physical });
            deeds.push(Deed::Hit { by, on, took });
        }
    }
    fn minion_loses(&mut self, i: usize, by: Who, took: f64, deeds: &mut Vec<Deed>) {
        let now = self.now;
        let m = &mut self.minions[i];
        let (on, red, kind, at) = (m.id, m.red, m.kind, m.at(now.into()));
        m.hp -= took;
        m.hps.push((now, m.hp.max(0.).ceil() as i32));
        let fell = m.hp <= 0.;
        if fell {
            m.stand(now);
            m.gone = Some((now, Some(by)));
            if let Some(s) = m.swings.last_mut().filter(|s| s.winds(now.into())) {
                (s.stopped, s.lands) = (Some(now.into()), None);
            }
        }
        if by < PLAYERS as Who {
            self.hits.push(Took { t: now, by, on, much: took, kind: Kind::Physical });
            deeds.push(Deed::Hit { by, on, took });
        }
        if fell {
            self.teaches(red, at, by, (xp::of_minion(kind), xp::NEAR));
            deeds.push(Deed::Fell { who: on, by: Some(by) });
        }
    }
    /// The minions beside a champion who was attacked by another turn on that one.
    fn call(&mut self, by: Who, on: Who) {
        let (Some((from, _)), Some((to, _)), now) = (self.whereabouts(by), self.whereabouts(on), self.t()) else { return };
        for m in self.minions.iter_mut().filter(|m| m.lives() && m.red == (on == FOE)) {
            let at = m.at(now);
            if far(at, to) < CALL && far(at, from) < AGGRO + m.stats.radius + BODY {
                m.angry = Some((by, now + ANGRY));
            }
        }
    }
    fn laner_acts(&mut self, id: Who, open: Open, deeds: &mut Vec<Deed>) {
        let now = self.t();
        let Some(l) = self.laner(id).filter(|l| l.lives() && now >= l.busy) else { return };
        if let Some(s) = l.swings.last().copied().filter(|s| s.winds(now)) {
            // (who is gone, or out of sight, is not attacked)
            let gone = self.whereabouts(s.on).is_none();
            let (at, missile) = (l.walk.at, l.body.arm.missile);
            let l = self.laner_mut(id).expect("just seen");
            let last = l.swings.last_mut().expect("just seen");
            if gone {
                (last.stopped, last.lands) = (Some(now), None);
                l.ready = now;
            } else if now >= s.fires {
                last.fired = true;
                last.landed = missile.is_none();
                deeds.push(Deed::Fired { by: id, on: s.on });
                self.off(id, s, at, missile, deeds);
            }
            return;
        }
        let (at, order) = (l.walk.at, l.order);
        let on = match order {
            Order::Attack(w) => Some(w),
            Order::Sweep(_) => self.in_reach_of(l, at),
            _ => None,
        };
        let there = on.and_then(|w| Some((w, self.whereabouts(w)?)));
        let l = self.laner_mut(id).expect("just seen");
        match (there, order) {
            (Some((w, (p, wide))), _) => {
                let away = far(at, p);
                if away <= l.reach(wide) {
                    l.walk.to = at;
                    if now >= l.ready {
                        let which = strokes::of_champion(l.champion, id, l.begun, now as u32);
                        l.swings.push(Swing { which, ..Swing::new(w, now, &l.body.arm, away) });
                        l.begun += 1;
                        l.ready = now + l.body.arm.period;
                    }
                    return;
                }
                l.walk.to = p;
            }
            (None, Order::Attack(_)) => (l.order, l.walk.to) = (Order::Stand, at),
            (None, Order::Sweep(p)) => l.walk.to = p,
            _ => {}
        }
        l.walk.step(STEP.into(), open);
    }
    /// A shot leaves, or a blow lands.
    fn off(&mut self, by: Who, s: Swing, at: At, missile: Option<f64>, deeds: &mut Vec<Deed>) {
        match missile {
            Some(speed) => self.missiles.push(Missile { by, on: s.on, at, speed, began: s.begins }),
            None => self.lands(by, s.on, deeds),
        }
    }
    fn turrets_act(&mut self) {
        let (now, ms) = (self.t(), self.now);
        for i in 0..self.turrets.len() {
            let t = &self.turrets[i];
            if let Some(s) = t.winding(now) {
                let (id, at, missile) = (t.id, t.at, t.flies());
                if self.whereabouts(s.on).is_none() {
                    self.turrets[i].lost(now);
                } else if now >= s.fires {
                    self.turrets[i].swings.last_mut().expect("just seen").fired = true;
                    self.off(id, s, at, missile, &mut vec![]);
                }
                continue;
            }
            if !t.stands() {
                continue;
            }
            let (red, at) = (t.red, t.at);
            let champion = if red { Some(&self.me) } else { self.foe.as_ref() };
            let champion = champion.filter(|l| l.lives()).map(|l| Near { who: l.id, kind: None, far: far(at, l.walk.at), wide: BODY });
            let minions = self.of(!red).map(|m| Near { who: m.id, kind: Some(m.kind), far: far(at, m.at(now)), wide: m.stats.radius });
            let near: Vec<Near> = minions.chain(champion).collect();
            let t = &mut self.turrets[i];
            t.look(ms, &near);
            if let Some(n) = near.iter().find(|n| Some(n.who) == t.target()) {
                t.shoot(now, n.far);
            }
        }
    }
    fn minions_act(&mut self, open: Open, deeds: &mut Vec<Deed>) {
        let now = self.t();
        for i in 0..self.minions.len() {
            let m = &self.minions[i];
            if !m.lives() {
                continue;
            }
            if let Some(s) = m.swings.last().copied().filter(|s| s.winds(now)) {
                if now < s.fires {
                    continue;
                }
                let (id, at, missile, there) = (m.id, m.at(now), m.stats.arm.missile, self.whereabouts(s.on).is_some());
                let last = self.minions[i].swings.last_mut().expect("just seen");
                if there {
                    last.fired = true;
                    last.landed = missile.is_none();
                    self.off(id, s, at, missile, deeds);
                } else {
                    (last.stopped, last.lands) = (Some(now), None);
                }
                continue;
            }
            if self.now >= m.wakes || m.ready > 0. && now >= m.ready && now < m.ready + f64::from(STEP) {
                self.think(i, open, deeds);
            }
        }
    }
    fn think(&mut self, i: usize, open: Open, deeds: &mut Vec<Deed>) {
        let (now, ms) = (self.t(), self.now);
        let m = &self.minions[i];
        let (at, s) = (m.at(now), how_far(m.at(now)));
        if if m.red { s < -OUT } else { s > OUT } {
            let who = m.id;
            self.minions[i].gone = Some((ms, None));
            deeds.push(Deed::Fell { who, by: None });
            return;
        }
        let away = |w: Who| self.whereabouts(w).map(|(p, wide)| (p, far(at, p), m.stats.arm.range + m.stats.radius + wide));
        let angry = m.angry.filter(|a| now < a.1 && away(a.0).is_some_and(|x| x.1 <= AGGRO.max(x.2))).map(|a| a.0);
        // (once it is angry no longer it looks for another one)
        let kept = m.target.filter(|w| *w >= PLAYERS as Who || m.angry.is_none()).filter(|w| away(*w).is_some_and(|x| x.1 <= m.stats.sight));
        let tired = m.far_since.is_some_and(|t| now - t > TIRED);
        let target = angry.or(kept.filter(|_| !tired)).or_else(|| self.nearest(m, at));
        let there = target.and_then(|w| Some((w, away(w)?)));
        let goal = match there {
            Some((w, (_, d, reach))) if d <= reach => {
                let m = &mut self.minions[i];
                m.stand(ms);
                (m.target, m.far_since) = (Some(w), None);
                m.wakes = ms + THINK;
                if now >= m.ready {
                    let arm = m.stats.arm;
                    let which = strokes::of_minion(m.kind, m.id, ms);
                    m.swings.push(Swing { which, ..Swing::new(w, now, &arm, d) });
                    m.ready = now + arm.period;
                }
                self.minions[i].angry = angry.and(self.minions[i].angry);
                return;
            }
            Some((_, (p, ..))) => p,
            None => along(s + if m.red { -300. } else { 300. }),
        };
        let to = self.around(m, at, goal, open);
        let m = &mut self.minions[i];
        let new = target != m.target || tired;
        m.far_since = if new { target.map(|_| now) } else { m.far_since.or(target.map(|_| now)) };
        m.angry = angry.and(m.angry);
        m.target = target;
        m.wakes = ms + THINK;
        match to {
            Some(p) => m.go(ms, p),
            None => m.stand(ms),
        }
    }
    fn nearest(&self, m: &Minion, at: At) -> Option<Who> {
        let now = self.t();
        let near = self.of(!m.red).map(|x| (x.id, far(at, x.at(now)))).filter(|x| x.1 <= m.stats.sight).min_by(|a, b| a.1.total_cmp(&b.1));
        let champion = if m.red { Some(&self.me) } else { self.foe.as_ref() };
        let champion = champion.filter(|l| l.lives()).map(|l| (l.id, far(at, l.walk.at))).filter(|x| x.1 <= AGGRO);
        // (where a turret comes in this order is not said; under one the waves are seen to go for it, not for the champion beside it)
        let turret = self.turret(!m.red).filter(|t| far(at, t.at) <= m.stats.sight).map(|t| (t.id, 0.));
        near.or(turret).or(champion).map(|x| x.0)
    }
    /// Towards `goal`, around whoever stands in the way; None: there is no way now.
    fn around(&self, m: &Minion, at: At, goal: At, open: Open) -> Option<At> {
        let now = self.t();
        // (a little farther than it gets until it looks again)
        let long = (m.stats.speed * f64::from(THINK) / 1000. * 1.5).min(far(at, goal));
        let others: Vec<At> =
            self.minions.iter().filter(|x| x.lives() && x.id != m.id).map(|x| x.at(now)).filter(|p| far(*p, at) < 2. * STANDS + long).collect();
        let turn = (goal[0] - at[0]).atan2(goal[1] - at[1]);
        // (each has a side it prefers)
        let side = if m.id % 2 == 0 { 1. } else { -1. };
        [0f64, 25., -25., 50., -50., 75., -75., 100., -100.].into_iter().find_map(|a| {
            let (s, c) = (turn + (side * a).to_radians()).sin_cos();
            let p = [at[0] + s * long, at[1] + c * long];
            let free = others.iter().all(|o| far(*o, p) >= 2. * STANDS || far(*o, p) >= far(*o, at));
            (free && open(at, p)).then_some(p)
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use UnitKind::*;

    fn free(_: At, _: At) -> bool {
        true
    }
    pub fn ashe(at: At) -> Laner {
        Laner::new(ME, ("Ashe", "Ashe"), 1, 350., at, &Timings::default())
    }
    /// The player far away, and nobody else.
    pub fn alone() -> Fight {
        Fight::new(ashe([0., 0.]), None, Timings::default())
    }
    /// One minion there, that does nothing by itself.
    pub fn put(f: &mut Fight, kind: UnitKind, red: bool, at: At, hp: f64) -> Who {
        let id = f.next_id;
        f.next_id += 1;
        let stats = minion(kind, 0, &Timings::default());
        let legs = vec![Stretch { t: f.now, from: at, to: at }];
        f.minions.push(Minion {
            id,
            kind,
            red,
            stats,
            hp,
            hps: vec![(f.now, hp as i32)],
            born: f.now,
            gone: None,
            legs,
            swings: vec![],
            target: None,
            far_since: None,
            angry: None,
            ready: 0.,
            wakes: u32::MAX,
        });
        id
    }
    pub fn wake(f: &mut Fight) {
        f.minions.iter_mut().for_each(|m| m.wakes = 0);
    }
    fn run(f: &mut Fight, ms: u32) -> Vec<Deed> {
        let mut v = vec![];
        (0..ms / STEP).for_each(|_| f.step(&free, &mut v));
        v
    }

    #[test]
    fn the_lane_goes_through_the_middle_of_the_round() {
        assert!(far(along(0.), crate::lane::Lane::Bot.middle()) < 150., "{:?}", along(0.));
        for s in [-4900., -1900., -700., 0., 333., 1900., 4900.] {
            assert!((how_far(along(s)) - s).abs() < 0.01, "{s}");
        }
    }
    #[test]
    fn a_wave_is_as_in_the_game() {
        let mut f = alone();
        f.send(1, 0);
        assert_eq!(f.coming.len(), 12);
        let mut f = alone();
        f.send(2, 0);
        run(&mut f, 5000);
        let v: Vec<_> = f.minions.iter().filter(|m| m.red).map(|m| (m.kind, m.born)).collect();
        assert_eq!(v.iter().map(|x| x.0).collect::<Vec<_>>(), [Melee, Melee, Melee, Siege, Caster, Caster, Caster]);
        assert!(v.windows(2).all(|w| w[1].1 - w[0].1 == APART_MS));
    }
    #[test]
    fn waves_meet_in_the_middle_and_kill_each_other() {
        let mut f = alone();
        f.send(0, 0);
        run(&mut f, 9000);
        assert!(f.minions.iter().any(|m| m.hp < m.stats.hp));
        let front = |red| f.of(red).filter(|m| m.kind == Melee).map(|m| how_far(m.at(f.t()))).sum::<f64>() / 3.;
        assert!(front(true).abs() < 300. && front(false).abs() < 300. && front(true) > front(false), "{} {}", front(false), front(true));
        let v = run(&mut f, 25_000);
        assert!(v.iter().filter(|d| matches!(d, Deed::Fell { by: Some(_), .. })).count() >= 8, "{v:?}");
    }
    #[test]
    fn minions_do_not_stand_in_each_other() {
        let mut f = alone();
        f.send(2, 0);
        for _ in 0..20 {
            run(&mut f, 1000);
            let v: Vec<At> = f.minions.iter().filter(|m| m.lives() && !m.walks(f.t())).map(|m| m.at(f.t())).collect();
            for (i, a) in v.iter().enumerate() {
                assert!(v[i + 1..].iter().all(|b| far(*a, *b) > STANDS), "{v:?}");
            }
        }
    }
    #[test]
    fn a_blow_takes_a_share_of_what_is_left() {
        let mut f = alone();
        let a = put(&mut f, Melee, false, [1000., 1000.], 465.);
        let b = put(&mut f, Caster, true, [1100., 1000.], 200.);
        f.minions[0].wakes = 0;
        run(&mut f, 400);
        assert_eq!((f.minion(b).unwrap().hp, f.minion(a).unwrap().hp), (200. - 11. - 4., 465.));
        run(&mut f, 800);
        assert!((f.minion(b).unwrap().hp - (185. - 11. - 3.7)).abs() < 1e-9, "one blow each 800 ms");
    }
    #[test]
    fn an_attack_flies_and_kills() {
        let mut f = Fight::new(ashe([1000., 1000.]), None, Timings::default());
        let m = put(&mut f, Caster, true, [1500., 1000.], 60.);
        f.me.tell(Order::Attack(m), 0.);
        let v = run(&mut f, 500);
        assert_eq!(v, [Deed::Fired { by: ME, on: m }]);
        // (windup 300, 500 units at 2000 a second)
        let v = run(&mut f, 60);
        assert_eq!(v, [Deed::Hit { by: ME, on: m, took: 69. }, Deed::Fell { who: m, by: Some(ME) }]);
        assert!(f.me.swings[0].landed && (f.me.swings[0].lands.unwrap() - 555.).abs() <= 6.);
        run(&mut f, 3000);
        assert_eq!((f.me.swings.len(), f.me.order), (1, Order::Stand));
    }
    /// As the pack has it for some who reach far.
    #[test]
    fn without_a_shot_it_hurts_at_the_end_of_the_windup() {
        let mut f = Fight::new(ashe([1000., 1000.]), None, Timings::default());
        f.me.body.arm.missile = None;
        let m = put(&mut f, Caster, true, [1500., 1000.], 200.);
        f.me.tell(Order::Attack(m), 0.);
        run(&mut f, 200);
        // (it walks away meanwhile, out of reach)
        f.minions[0].legs.push(Stretch { t: 200, from: [1500., 1000.], to: [3000., 1000.] });
        f.minions[0].stats.speed = 5000.;
        assert_eq!(run(&mut f, 100), []);
        assert_eq!(run(&mut f, 5), [Deed::Fired { by: ME, on: m }, Deed::Hit { by: ME, on: m, took: 69. }]);
        let s = f.me.swings[0];
        assert!(s.landed && !s.flies() && s.lands == Some(s.fires) && f.missiles.is_empty() && f.minion(m).unwrap().hps.len() == 2, "{s:?}");
        f.me.tell(Order::Stand, f.t());
        assert_eq!(run(&mut f, 1000), [], "once");
    }
    #[test]
    fn walking_breaks_a_windup_off_and_costs_nothing_else() {
        let mut f = Fight::new(ashe([1000., 1000.]), None, Timings::default());
        let m = put(&mut f, Caster, true, [1500., 1000.], 60.);
        f.me.tell(Order::Attack(m), 0.);
        run(&mut f, 200);
        f.me.tell(Order::Go([900., 1000.]), f.t());
        assert_eq!(run(&mut f, 1000), []);
        assert!(f.me.swings[0].stopped == Some(200.) && f.me.walk.at == [900., 1000.] && f.me.rests(f.t()) == 0.);
    }
    #[test]
    fn after_the_shot_left_one_can_walk_but_not_attack() {
        let mut f = Fight::new(ashe([1000., 1000.]), None, Timings::default());
        let m = put(&mut f, Melee, true, [1500., 1000.], 465.);
        f.me.tell(Order::Attack(m), 0.);
        run(&mut f, 400);
        f.me.tell(Order::Go([900., 1000.]), f.t());
        run(&mut f, 200);
        f.me.tell(Order::Attack(m), f.t());
        assert_eq!(f.minion(m).unwrap().hp, 396.);
        run(&mut f, 700);
        assert_eq!(f.me.swings.len(), 1, "not before the next is ready");
        run(&mut f, 300);
        assert_eq!(f.me.swings.len(), 2);
    }
    #[test]
    fn walks_into_reach_first() {
        let mut f = Fight::new(ashe([1000., 1000.]), None, Timings::default());
        let m = put(&mut f, Melee, true, [2000., 1000.], 465.);
        f.me.tell(Order::Attack(m), 0.);
        run(&mut f, 1500);
        // (600 of range, and both half as wide as they are)
        assert!((f.me.walk.at[0] - (2000. - 600. - 65. - 48.)).abs() < 3., "{:?}", f.me.walk.at);
        assert_eq!(f.me.swings.len(), 1);
    }
    #[test]
    fn a_sweep_takes_the_nearest_on_the_way() {
        let mut f = Fight::new(ashe([1000., 1000.]), None, Timings::default());
        put(&mut f, Melee, true, [2400., 1000.], 465.);
        let near = put(&mut f, Melee, true, [2000., 1000.], 465.);
        put(&mut f, Melee, false, [1100., 1000.], 465.);
        f.me.tell(Order::Sweep([3000., 1000.]), 0.);
        run(&mut f, 1500);
        assert_eq!(f.me.swings.iter().map(|s| s.on).collect::<Vec<_>>(), [near]);
    }
    #[test]
    fn the_nearest_to_the_cursor_that_is_in_reach() {
        let foe = Laner { id: FOE, ..ashe([1500., 1400.]) };
        let mut f = Fight::new(ashe([1000., 1000.]), Some(foe), Timings::default());
        let beside = put(&mut f, Melee, true, [1150., 1000.], 465.);
        let low = put(&mut f, Caster, true, [1500., 1000.], 20.);
        put(&mut f, Caster, true, [1900., 1000.], 284.);
        put(&mut f, Melee, false, [1520., 1000.], 465.);
        assert_eq!([[1100., 900.], [1480., 990.], [1950., 1000.], [1500., 1390.]].map(|at| f.in_reach(at)), [Some(beside), Some(low), Some(low), Some(FOE)]);
        f.me.walk.at = [0., 0.];
        assert_eq!(f.in_reach([1500., 1000.]), None);
    }
    #[test]
    fn who_attacks_a_champion_has_the_minions_on_them() {
        let foe = Laner { id: FOE, ..ashe([12_500., 2000.]) };
        let mut f = Fight::new(ashe([12_000., 2000.]), Some(foe), Timings::default());
        let red = put(&mut f, Caster, true, [12_400., 2100.], 284.);
        let blue = put(&mut f, Melee, false, [12_300., 2200.], 465.);
        wake(&mut f);
        run(&mut f, 300);
        assert_eq!(f.minion(red).unwrap().target, Some(blue));
        f.me.tell(Order::Attack(FOE), f.t());
        run(&mut f, 1200);
        assert_eq!(f.minion(red).unwrap().target, Some(ME));
        assert!(f.foe.as_ref().unwrap().hp < f.foe.as_ref().unwrap().body.hp);
        f.me.tell(Order::Stand, f.t());
        run(&mut f, 4500);
        assert_eq!(f.minion(red).unwrap().target, Some(blue), "and after a while no longer");
    }
    #[test]
    fn a_missile_whose_target_is_gone_does_nothing() {
        let mut f = Fight::new(ashe([1000., 1000.]), None, Timings::default());
        let m = put(&mut f, Caster, true, [1500., 1000.], 60.);
        f.me.tell(Order::Attack(m), 0.);
        run(&mut f, 400);
        f.minions[0].gone = Some((400, None));
        assert_eq!(run(&mut f, 400), []);
        assert!(f.me.swings[0].lands.is_none() && !f.me.swings[0].flies());
    }
    #[test]
    fn who_gets_through_is_gone() {
        let mut f = alone();
        let m = put(&mut f, Melee, true, along(-OUT + 50.), 465.);
        wake(&mut f);
        assert_eq!(run(&mut f, 1000), [Deed::Fell { who: m, by: None }]);
    }
    #[test]
    fn experience_for_who_is_near_or_kills() {
        let gets = |away: f64, by: Who| {
            let mut f = Fight::new(ashe([1000., 1000.]), Some(Laner { id: FOE, ..ashe([1000., 1000.]) }), Timings::default());
            put(&mut f, Caster, true, [1000. + away, 1000.], 60.);
            f.minion_loses(0, by, 100., &mut vec![]);
            assert_eq!(f.foe.unwrap().xp, 0., "not for its own");
            f.me.xp
        };
        assert_eq!([gets(1400., 1), gets(1600., 1), gets(1600., ME)], [31., 0., 31.]);
    }
    #[test]
    fn a_new_level_makes_stronger_at_once() {
        let mut f = Fight::new(ashe([1000., 1000.]), Some(Laner { id: FOE, ..ashe([1200., 1000.]) }), Timings::default());
        let was = f.me.body;
        f.me.hp = 300.;
        f.me.xp = 279.;
        f.hurt(FOE, (ME, Kind::Physical), 9000., &mut vec![]);
        assert_eq!((f.me.level, f.me.xp, f.me.levels.len()), (2, 279. + 42., 2));
        assert!(f.me.body.arm.ad > was.arm.ad && (f.me.hp - 300. - (f.me.body.hp - was.hp)).abs() < 1e-9);
        assert_eq!(f.me.fulls, [(0, was.hp as i32), (0, f.me.body.hp as i32)]);
    }
    /// The turrets, and the player beside blue's.
    fn towers() -> Fight {
        let mut f = Fight::new(ashe([10_300., 1100.]), None, Timings::default());
        f.turrets = Turret::both(&f.timings);
        f
    }
    fn beside(x: f64) -> At {
        [turret::AT[0][0] + x, turret::AT[0][1] + 300.]
    }
    #[test]
    fn turrets_stand_beside_the_lane() {
        let s = turret::AT.map(how_far);
        assert!((s[0] + 2430.).abs() < 60. && (s[1] - 2430.).abs() < 60., "{s:?}");
        assert!(turret::AT.iter().zip(s).all(|(t, s)| (100. ..400.).contains(&far(*t, along(s)))));
        assert!(BACK - 2430. > 2000. && ((BACK - FROM) / 350. * 1000. - f64::from(LEAD)).abs() < 5.);
    }
    #[test]
    fn a_turret_kills_a_caster_in_two_shots_and_a_melee_minion_in_three() {
        for (kind, shots) in [(Caster, 2), (Melee, 3), (Siege, 8)] {
            let mut f = towers();
            let full = minion(kind, 0, &Timings::default()).hp;
            let m = put(&mut f, kind, true, beside(500.), full);
            let v = run(&mut f, 12_000);
            assert_eq!(v, [Deed::Fell { who: m, by: Some(turret::IDS[0]) }]);
            assert_eq!(f.turrets[0].swings.iter().filter(|s| s.landed).count(), shots);
        }
    }
    #[test]
    fn the_player_gets_the_last_hit_under_the_turret() {
        // (two shots leave a tenth of a melee minion: one attack)
        let mut f = towers();
        let m = put(&mut f, Melee, true, beside(300.), 465.);
        while f.minion(m).unwrap().hp > f.me.body.arm.ad {
            run(&mut f, 5);
        }
        f.me.tell(Order::Attack(m), f.t());
        assert!(run(&mut f, 1000).contains(&Deed::Fell { who: m, by: Some(ME) }));
    }
    #[test]
    fn minions_attack_a_turret_when_nobody_is_near() {
        let mut f = towers();
        f.me.walk.at = beside(150.);
        put(&mut f, Caster, true, beside(400.), 284.);
        let blue = put(&mut f, Melee, false, beside(200.), 465.);
        wake(&mut f);
        run(&mut f, 200);
        assert_eq!(f.minions[0].target, Some(blue));
        f.minions[1].gone = Some((200, None));
        run(&mut f, 3000);
        assert_eq!(f.minions[0].target, Some(turret::IDS[0]));
        assert!(f.turrets[0].hp < f.turrets[0].full && f.me.hp == f.me.body.hp);
    }
    #[test]
    fn whoever_attacks_a_champion_under_the_turret_is_shot_at() {
        for missile in [Some(2000.), None] {
            let mut foe = Laner { id: FOE, ..ashe(beside(600.)) };
            foe.body.arm.missile = missile;
            let mut f = towers();
            f.foe = Some(foe);
            f.minions.clear();
            put(&mut f, Siege, true, beside(500.), 835.);
            run(&mut f, 100);
            assert_eq!(f.turrets[0].target(), Some(f.minions[0].id));
            f.foe.as_mut().unwrap().tell(Order::Attack(ME), 100.);
            let v = run(&mut f, 3000);
            assert_eq!(f.turrets[0].target(), Some(FOE));
            assert!(v.iter().any(|d| matches!(d, Deed::Hit { by, on: FOE, .. } if *by == turret::IDS[0])));
        }
    }
    #[test]
    fn a_fallen_turret_lets_them_through() {
        let mut f = towers();
        put(&mut f, Melee, true, beside(300.), 465.);
        wake(&mut f);
        f.turrets[0].hit(0, 1e6);
        run(&mut f, 2000);
        assert!(f.whereabouts(turret::IDS[0]).is_none() && how_far(f.minions[0].at(f.t())) < -2430.);
    }
    #[test]
    fn a_champion_can_die() {
        let mut f = alone();
        let mut v = vec![];
        f.hurt(ME, (FOE, Kind::Magic), 5000., &mut v);
        assert_eq!((v, f.me.lives(), f.me.hps.last()), (vec![Deed::Died { who: ME }], false, Some(&(0, 0))));
        assert!(f.whereabouts(ME).is_none());
    }
}
