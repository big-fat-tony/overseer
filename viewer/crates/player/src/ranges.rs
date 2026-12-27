//! How far attacks reach on the ground: champions, turrets, and the ring from where only one of two marksmen can hit the other.
//! Distances go from middle to middle, so that whoever stands with their middle inside a circle can be hit.
use crate::replay::held;
use crate::{ChampionNow, Replay};
use ovr_format::*;

/// A turret's range of 750 with its own body and a champion's.
pub const TURRET: f64 = 900.;
/// A circle is there while `me` is no further than this outside of it, and fades over the last part.
const NEAR: f64 = 600.;
const FADE: f64 = 200.;
/// Somebody comes in over so many units, so that a step on the edge doesn't make it blink.
const EDGE: f64 = 16.;
/// Milliseconds a free hit is told before it opens, and how long its end stands.
const BEFORE: Ms = 1000;
const AFTER: Ms = 1500;
/// Milliseconds a turret takes from one target to the next, with a little to spare.
const CHANGE: Ms = 700;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub who: Who,
    pub at: [f64; 2],
    pub radius: f64,
    /// 0-1: how much of it is there.
    pub shown: f64,
    /// 0-1: somebody it is about stands inside. For `me` an enemy they see, for all others `me`.
    pub inside: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurretCircle {
    pub circle: Circle,
    /// Whom it shoots at. A minion for a moment longer: between two targets a turret has none for about half a second.
    pub target: Option<Who>,
    /// It has had nobody for longer than that.
    pub idle: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Opens in so many milliseconds.
    Soon(Ms),
    Open,
    /// How it went.
    Over(Mark),
}
/// `me` and the other marksman.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duel {
    pub on: u8,
    /// Where the other one stands.
    pub at: [f64; 2],
    pub mine: f64,
    pub theirs: f64,
    pub shown: f64,
    pub hit: Option<Hit>,
}

fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn near(d: f64, radius: f64) -> f64 {
    ((radius + NEAR - d) / FADE).clamp(0., 1.)
}
fn within(d: f64, radius: f64) -> f64 {
    ((radius - d) / EDGE + 0.5).clamp(0., 1.)
}
fn mates(a: u8, b: u8) -> bool {
    (a < 5) == (b < 5)
}
/// Whether the team of `me` sees them.
fn seen(me: u8, c: &ChampionNow) -> bool {
    mates(me, c.player) || c.seen_by_enemy
}

impl Replay {
    /// How far an attack of `h` reaches a champion at that moment. None: not worked out for this game.
    pub fn reach(&self, h: u8, t: Ms) -> Option<f64> {
        let rows = self.helpers()?.reach.get(h as usize)?.rows();
        held(&rows, t).or(rows.first().map(|r| r.1)).map(f64::from).filter(|r| *r > 0.)
    }
    /// Every attack of a champion, by its player.
    pub fn attacks(&self) -> impl Iterator<Item = (u8, &Attack)> {
        self.parts.values().flat_map(|p| p.s.champions.iter().enumerate().flat_map(|(h, c)| c.attacks.iter().map(move |a| (h as u8, a))))
    }
    /// `all`: `champions(t)`. The circle of `me`; None while dead.
    pub fn own_circle(&self, all: &[ChampionNow], me: u8, t: Ms) -> Option<Circle> {
        let c = all.iter().find(|c| c.player == me && !c.dead)?;
        let radius = self.reach(me, t)?;
        let inside = all.iter().filter(|e| !mates(me, e.player) && !e.dead && e.seen_by_enemy).map(|e| within(apart(e.at, c.at), radius)).fold(0., f64::max);
        Some(Circle { who: me as Who, at: c.at, radius, shown: 1., inside })
    }
    /// The others near `me`: those on their side, or the enemies their team sees.
    pub fn circles(&self, all: &[ChampionNow], me: u8, t: Ms, allies: bool) -> Vec<Circle> {
        let Some(m) = all.iter().find(|c| c.player == me && !c.dead) else { return vec![] };
        let others = all.iter().filter(|c| c.player != me && !c.dead && mates(me, c.player) == allies && seen(me, c));
        let circle = |c: &ChampionNow| {
            let (radius, d) = (self.reach(c.player, t)?, apart(c.at, m.at));
            Some(Circle { who: c.player as Who, at: c.at, radius, shown: near(d, radius), inside: if allies { 0. } else { within(d, radius) } })
        };
        others.filter_map(circle).filter(|c| c.shown > 0.).collect()
    }
    /// The enemy turrets near `me`, and whom each shoots at. Needs nothing worked out beforehand.
    pub fn turret_circles(&self, all: &[ChampionNow], me: u8, t: Ms) -> Vec<TurretCircle> {
        let Some(m) = all.iter().find(|c| c.player == me && !c.dead) else { return vec![] };
        let shoots = |k: BuildingKind| !matches!(k, BuildingKind::Fountain | BuildingKind::Crystal);
        self.buildings(t)
            .filter(|b| b.standing && shoots(b.building.kind) && (b.building.team == Team::Red) == (me < 5))
            .map(|b| {
                let at = b.building.at.map(f64::from);
                let d = apart(at, m.at);
                let rows = &b.building.target[..b.building.target.partition_point(|x| x.0 <= t)];
                let before = match rows {
                    [.., (_, Some(w)), (since, None)] if t < since + CHANGE => Some(*w),
                    _ => None,
                };
                let target = b.target.or(before.filter(|w| *w as usize >= PLAYERS));
                let circle = Circle { who: b.building.id, at, radius: TURRET, shown: near(d, TURRET), inside: within(d, TURRET) };
                TurretCircle { circle, target, idle: b.target.or(before).is_none() }
            })
            .filter(|x| x.circle.shown > 0.)
            .collect()
    }
    /// `me` and the marksman the free hits are on. None if they are far apart, dead or not seen, or the game's hits are another player's.
    pub fn duel(&self, all: &[ChampionNow], me: u8, t: Ms) -> Option<Duel> {
        let h = self.helpers().filter(|h| h.me == Some(me))?;
        let last = h.free.partition_point(|f| f.t <= t).saturating_sub(1);
        let on = h.free.get(last)?.on;
        let who = |p: u8| all.iter().find(|c| c.player == p && !c.dead && seen(me, c));
        let (m, o) = (who(me)?, who(on)?);
        let (mine, theirs) = (self.reach(me, t)?, self.reach(on, t)?);
        let shown = near(apart(m.at, o.at), mine.max(theirs));
        (shown > 0.).then(|| Duel { on, at: o.at, mine, theirs, shown, hit: hit(&h.free, t) })
    }
}
/// What to say about the free hits at `t`: the open one, else how the last one went, for a moment, else the next, else the last one a little longer.
fn hit(v: &[Free], t: Ms) -> Option<Hit> {
    let open = v.iter().any(|f| f.t <= t && t < f.t1).then_some(Hit::Open);
    let over = |long: Ms| v.iter().rev().find(|f| f.t1 <= t && t < f.t1 + long).map(|f| Hit::Over(f.mark));
    let soon = || v.iter().find(|f| t < f.t && f.t <= t + BEFORE).map(|f| Hit::Soon(f.t - t));
    open.or_else(|| over(AFTER / 2)).or_else(soon).or_else(|| over(AFTER))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0 (blue) stands at 0, 5 and 6 (red) walk to the right from 500 and 2500, 1 stands with 0; a red turret at 1000, one that fell, a blue one.
    fn game(helpers: bool) -> Replay {
        let steps = (SEGMENT_MS / PLACE_MS) as i16;
        let walk = |from: i16, by: i16| Champion { places: Places::new(&(0..=steps).map(|i| [from + i * by, 0]).collect::<Vec<_>>()), ..Default::default() };
        let mut champions = vec![Champion::default(); 10];
        champions[0] = walk(0, 0);
        champions[1] = walk(100, 0);
        champions[5] = Champion { seen: vec![(0, 20_000)], ..walk(500, 4) };
        champions[6] = Champion { seen: vec![(0, 20_000)], ..walk(2500, 0) };
        let mut players = vec![PlayerTable::default(); 10];
        players[0].dead = vec![(25_000, Some(29_000))];
        let turret = |id, team, x, standing| Building {
            id,
            team,
            kind: BuildingKind::Outer,
            lane: Lane::Bot,
            at: [x, 0],
            hp: Steps::default(),
            hp_max: None,
            standing,
            target: vec![(3000, Some(0)), (4000, None), (6000, Some(99)), (7000, None)],
            strikes: Marks::default(),
            starts: Marks::default(),
            windups: vec![],
        };
        let buildings = vec![turret(50, Team::Red, 1000, vec![]), turret(51, Team::Red, 0, vec![(0, false)]), turret(52, Team::Blue, 0, vec![])];
        let s = Segment { t0: 0, champions, ..Default::default() };
        let file = write(&Meta { end: 30_000, ..Default::default() }, &Tables { players, buildings, ..Default::default() }, None, None, &[s]);
        let mut reach = vec![Steps::default(); 10];
        reach[0] = Steps::new([(0, 700)]);
        reach[1] = Steps::new([(0, 600)]);
        reach[5] = Steps::new([(0, 550), (10_000, 1000)]);
        reach[6] = Steps::new([(0, 650)]);
        let free = vec![Free { t: 2000, t1: 2400, on: 5, mark: Mark::Good }, Free { t: 3300, t1: 3500, on: 5, mark: Mark::Bad }];
        let mut r = Replay::default();
        r.push(&if helpers { with_helpers(file, &Helpers { me: Some(0), reach, free, ..Default::default() }) } else { file }).unwrap();
        r
    }

    #[test]
    fn own() {
        let r = game(true);
        let at = |t: Ms| r.own_circle(&r.champions(t as f64), 0, t);
        let c = at(1000).unwrap();
        assert_eq!((c.at, c.radius, c.inside), ([0., 0.], 700., 1.));
        // half way over the edge, then out; dead: nothing
        assert_eq!((at(5000).unwrap().inside, at(6000).unwrap().inside), (0.5, 0.));
        assert!(at(26_000).is_none() && at(29_000).is_some());
    }
    #[test]
    fn others_near_and_seen() {
        let r = game(true);
        let at = |t: Ms, allies: bool| r.circles(&r.champions(t as f64), 0, t, allies).iter().map(|c| (c.who, c.radius, c.inside)).collect::<Vec<_>>();
        assert_eq!(at(1000, false), [(5, 550., 1.)]);
        assert_eq!(at(1000, true), [(1, 600., 0.)]);
        // the reach of that moment
        assert_eq!(at(10_000, false), [(5, 1000., 1.)]);
        assert!(at(20_000, false).is_empty(), "nobody sees them any more");
        assert!(at(26_000, true).is_empty());
    }
    #[test]
    fn turrets_without_anything_worked_out() {
        let r = game(false);
        let all = r.champions(3500.);
        assert!(r.own_circle(&all, 0, 3500).is_none() && r.circles(&all, 0, 3500, false).is_empty() && r.duel(&all, 0, 3500).is_none());
        let v = r.turret_circles(&all, 0, 3500);
        assert_eq!(v.iter().map(|x| (x.circle.who, x.circle.inside, x.target)).collect::<Vec<_>>(), [(50, 0., Some(0))]);
        let at = |t: Ms| r.turret_circles(&all, 0, t).first().map(|x| (x.target, x.idle)).unwrap();
        assert_eq!([2999, 3999, 4000, 4700].map(at), [(None, true), (Some(0), false), (None, false), (None, true)]);
        assert_eq!([6000, 7699, 7700].map(at), [(Some(99), false), (Some(99), false), (None, true)], "a minion stays between two targets");
        // for red the blue one, and they stand in it
        let v = r.turret_circles(&all, 5, 3500);
        assert_eq!(v.iter().map(|x| (x.circle.who, x.circle.inside)).collect::<Vec<_>>(), [(52, 1.)]);
    }
    #[test]
    fn free_hits() {
        let r = game(true);
        let at = |t: Ms| r.duel(&r.champions(t as f64), 0, t).and_then(|d| d.hit);
        let want =
            [None, Some(Hit::Soon(500)), Some(Hit::Open), Some(Hit::Over(Mark::Good)), Some(Hit::Soon(100)), Some(Hit::Open), Some(Hit::Over(Mark::Bad)), None];
        assert_eq!([999, 1500, 2399, 3149, 3200, 3300, 4999, 5000].map(at), want);
        let d = r.duel(&r.champions(2000.), 0, 2000).unwrap();
        assert_eq!((d.on, d.mine, d.theirs), (5, 700., 550.));
        assert!(r.duel(&r.champions(2000.), 1, 2000).is_none(), "another player's");
        assert!(r.duel(&r.champions(21_000.), 0, 21_000).is_none(), "not seen");
    }
}
