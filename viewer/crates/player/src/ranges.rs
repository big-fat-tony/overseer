//! How far attacks reach on the ground: champions, turrets, and the ring from where only one of two marksmen can hit the other.
//! Distances go from middle to middle, so that whoever stands with their middle inside a circle can be hit. A wide body is hit from further away: the
//! circle of an enemy is right for `me`, the others for the enemy nearest to it.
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
/// The one across the lane: players go by role.
pub fn across(me: u8) -> u8 {
    (me + 5) % 10
}
/// Milliseconds a turret takes from one target to the next, with a little to spare.
const CHANGE: Ms = 700;
/// A body nobody said anything about.
const BODY: f64 = 65.;
/// Azir's soldiers. What they reach comes with the file (`format::Soldiers`).
const SOLDIER: &str = "AzirSoldier";

/// The section `Ranges`, unpacked.
pub(crate) struct Rows {
    from: Vec<Vec<(Ms, i32)>>,
    body: Vec<Vec<(Ms, i32)>>,
    marked: Vec<Marked>,
}
impl From<Ranges> for Rows {
    fn from(r: Ranges) -> Rows {
        let rows = |v: Vec<Steps>| v.iter().map(Steps::rows).collect();
        Rows { from: rows(r.from), body: rows(r.body), marked: r.marked }
    }
}
/// What holds at `t`; before the first number that one.
fn then(rows: &[(Ms, i32)], t: Ms) -> Option<f64> {
    held(rows, t).or(rows.first().map(|r| r.1)).map(f64::from)
}
/// Can hit and be hit.
fn up(c: &ChampionNow) -> bool {
    !c.dead || c.risen
}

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
/// Under a champion's feet: whether an attack can hit them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foot {
    pub who: u8,
    pub at: [f64; 2],
    /// 0-1: they stand in the reach of somebody of the other side.
    pub held: f64,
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
    Open,
    /// It was a moment ago, and how it went is not known yet.
    Just,
    /// How it went.
    Over(Mark),
}
/// `me` and the one across the lane.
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

pub(crate) fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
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
    /// How far an attack of `h` reaches `on` (None: somebody of ordinary width) at that moment. None: not known, or they cannot attack.
    pub fn reach(&self, h: u8, on: Option<u8>, t: Ms) -> Option<f64> {
        let Some(r) = &self.ranges else {
            // (files made before there were `Ranges`)
            return then(&self.helpers()?.reach.get(h as usize)?.rows(), t).filter(|r| *r > 0.);
        };
        let body = on.and_then(|o| then(r.body.get(o as usize)?, t)).unwrap_or(BODY);
        then(r.from.get(h as usize)?, t).filter(|r| *r > 0.).map(|r| r + body)
    }
    /// The same while `on` can be hit from further away than usual. None: they can not.
    pub fn long_reach(&self, h: u8, on: u8, t: Ms) -> Option<f64> {
        let r = self.ranges.as_ref()?;
        let m = r.marked.iter().take_while(|m| m.t <= t).find(|m| t < m.t1 && m.by == h && m.on == on)?;
        self.reach(h, Some(on), t).map(|_| f64::from(m.from) + r.body.get(on as usize).and_then(|b| then(b, t)).unwrap_or(BODY))
    }
    /// Every attack of a champion, by its player. Each once, though a segment also has those from shortly before and after it.
    pub fn attacks(&self) -> impl Iterator<Item = (u8, &Attack)> {
        self.parts.values().flat_map(|p| {
            let own = move |a: &&Attack| a.t / SEGMENT_MS == p.s.t0 / SEGMENT_MS;
            p.s.champions.iter().enumerate().flat_map(move |(h, c)| c.attacks.iter().filter(own).map(move |a| (h as u8, a)))
        })
    }
    /// The enemies of `h` that his team sees.
    fn foes<'a>(all: &'a [ChampionNow<'a>], h: u8) -> impl Iterator<Item = &'a ChampionNow<'a>> {
        all.iter().filter(move |e| !mates(h, e.player) && up(e) && e.seen_by_enemy)
    }
    /// How far `c` reaches the enemy nearest to their circle.
    fn next_reach(&self, all: &[ChampionNow], c: &ChampionNow, t: Ms) -> Option<f64> {
        let left = |r: f64, e: &ChampionNow| apart(e.at, c.at) - r;
        let v = Self::foes(all, c.player).filter_map(|e| self.reach(c.player, Some(e.player), t).map(|r| (left(r, e), r)));
        v.filter(|x| x.0 < NEAR).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1).or_else(|| self.reach(c.player, None, t))
    }
    /// `all`: `champions(t)`. The circle of `me`; None while dead.
    pub fn own_circle(&self, all: &[ChampionNow], me: u8, t: Ms) -> Option<Circle> {
        let c = all.iter().find(|c| c.player == me && up(c))?;
        let radius = self.next_reach(all, c, t)?;
        let inside = Self::foes(all, me).filter_map(|e| Some(within(apart(e.at, c.at), self.reach(me, Some(e.player), t)?))).fold(0., f64::max);
        Some(Circle { who: me as Who, at: c.at, radius, shown: 1., inside })
    }
    /// The feet of `me`, or with `foes` those of the enemies near enough to have a circle. Goes by what the team of `me` sees.
    pub fn feet(&self, all: &[ChampionNow], me: u8, t: Ms, foes: bool) -> Vec<Foot> {
        let Some(m) = all.iter().find(|c| c.player == me && up(c)) else { return vec![] };
        let there = |c: &&ChampionNow| up(c) && seen(me, c);
        let reach = |o: &ChampionNow, c: &ChampionNow| self.long_reach(o.player, c.player, t).or_else(|| self.reach(o.player, Some(c.player), t));
        let held = |c: &ChampionNow| {
            let others = all.iter().filter(there).filter(|o| !mates(o.player, c.player));
            others.filter_map(|o| Some(within(apart(o.at, c.at), reach(o, c)?))).fold(0., f64::max)
        };
        let near = |c: &&ChampionNow| reach(c, m).is_some_and(|r| near(apart(c.at, m.at), r) > 0.);
        let whose = |c: &&ChampionNow| if foes { !mates(me, c.player) && near(c) } else { c.player == me };
        all.iter().filter(there).filter(whose).map(|c| Foot { who: c.player, at: c.at, held: held(c) }).collect()
    }
    /// The circles of `me` beside that one: the longer reach to those marked for it, and Azir's soldiers.
    pub fn more_circles(&self, all: &[ChampionNow], me: u8, t: Ms) -> Vec<Circle> {
        let Some(c) = all.iter().find(|c| c.player == me && up(c)) else { return vec![] };
        // (she knows whom she marked; the replay's sight of somebody ends when a trap begins to show them)
        let long = all.iter().filter(|e| !mates(me, e.player) && up(e)).filter_map(|e| {
            let radius = self.long_reach(me, e.player, t)?;
            let inside = if e.seen_by_enemy { within(apart(e.at, c.at), radius) } else { 0. };
            Some(Circle { who: me as Who, at: c.at, radius, shown: 1., inside })
        });
        let foes: Vec<[f64; 2]> = Self::foes(all, me).map(|e| e.at).collect();
        long.chain(self.soldiers(c, t, &foes)).collect()
    }
    /// The soldiers of `c` that stab when he attacks. None if the file does not say how far they reach.
    fn soldiers(&self, c: &ChampionNow, t: Ms, foes: &[[f64; 2]]) -> Vec<Circle> {
        let Some((stab, command)) = self.soldiers.map(|s| (f64::from(s.stab), f64::from(s.command))) else { return vec![] };
        let his = self.units(t as f64).filter(|u| u.unit.owner == Some(c.player) && u.unit.name.as_deref() == Some(SOLDIER) && apart(u.at, c.at) <= command);
        let inside = |at: [f64; 2]| foes.iter().map(|f| within(apart(*f, at), stab)).fold(0., f64::max);
        his.map(|u| Circle { who: u.unit.id, at: u.at, radius: stab, shown: 1., inside: inside(u.at) }).collect()
    }
    /// The others near `me`: those on their side, or the enemies their team sees.
    pub fn circles(&self, all: &[ChampionNow], me: u8, t: Ms, allies: bool) -> Vec<Circle> {
        let Some(m) = all.iter().find(|c| c.player == me && up(c)) else { return vec![] };
        let others = all.iter().filter(|c| c.player != me && up(c) && mates(me, c.player) == allies && seen(me, c));
        let mut out = vec![];
        for c in others {
            let radius = if allies { self.next_reach(all, c, t) } else { self.long_reach(c.player, me, t).or_else(|| self.reach(c.player, Some(me), t)) };
            out.extend(radius.map(|radius| Circle { who: c.player as Who, at: c.at, radius, shown: 1., inside: 0. }));
            out.extend(self.soldiers(c, t, &[]).into_iter().filter(|s| allies || self.sees(me, s.who, t)));
        }
        for c in &mut out {
            let d = apart(c.at, m.at);
            (c.shown, c.inside) = (near(d, c.radius), if allies { 0. } else { within(d, c.radius) });
        }
        out.retain(|c| c.shown > 0.);
        out
    }
    /// Whether the team of `me` sees this unit.
    fn sees(&self, me: u8, id: Who, t: Ms) -> bool {
        self.units(t as f64).any(|u| u.unit.id == id && u.seen[usize::from(me >= 5)])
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
    /// `me` and the one the free hits are on. None if they are far apart, dead or not seen, or there are no hits for this player.
    pub fn duel(&self, all: &[ChampionNow], me: u8, t: Ms) -> Option<Duel> {
        let (on, hit) = self.offered(all, me, t)?;
        let who = |p: u8| all.iter().find(|c| c.player == p && !c.dead && seen(me, c));
        let (m, o) = (who(me)?, who(on)?);
        let (mine, theirs) = (self.reach(me, Some(on), t)?, self.reach(on, Some(me), t)?);
        let shown = near(apart(m.at, o.at), mine.max(theirs));
        (shown > 0.).then_some(Duel { on, at: o.at, mine, theirs, shown, hit })
    }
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
    fn feet_fill_in_the_reach_of_one_they_see() {
        let r = game(true);
        let at = |t: Ms, foes: bool| r.feet(&r.champions(t as f64), 0, t, foes).iter().map(|f| (f.who, f.held)).collect::<Vec<_>>();
        // 5 stands 540 from him and reaches 550; he and 1 reach further
        assert_eq!((at(1000, false), at(1000, true)), (vec![(0, 1.)], vec![(5, 1.)]));
        // at 5 s they are too far off to hit him
        assert_eq!(at(5000, false), [(0, 0.)]);
        // nobody sees them any more: nothing under them, and his say nothing
        assert_eq!((at(20_000, false), at(20_000, true)), (vec![(0, 0.)], vec![]));
        assert!(at(26_000, false).is_empty());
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
    /// The same game with `Ranges`: 0 is Azir with one soldier near him and one too far off, 5 is wide, and marked for him from 1 s to 2.
    fn wide() -> Replay {
        with(Some(Soldiers { stab: 400, command: 800 }))
    }
    fn with(soldiers: Option<Soldiers>) -> Replay {
        let steps = (SEGMENT_MS / PLACE_MS) as i16;
        let walk = |from: i16| Champion { places: Places::new(&(0..=steps).map(|_| [from, 0]).collect::<Vec<_>>()), seen: vec![(0, 20_000)], ..Default::default() };
        let mut champions = vec![Champion::default(); 10];
        (champions[0], champions[5], champions[6]) = (walk(0), walk(720), walk(660));
        champions[5].seen = vec![(0, 1800), (2000, 20_000)];
        champions[5].forms = vec![(6500, 9000, "sionpassivezombie".into())];
        let mut players = vec![PlayerTable::default(); 10];
        players[5].dead = vec![(5000, Some(15_000))];
        let soldier = |id, x| Unit {
            id,
            kind: UnitKind::Other,
            team: Team::Neutral,
            name: Some(SOLDIER.into()),
            owner: Some(0),
            born: 0,
            gone: Some(4000),
            killer: None,
            legs: vec![Leg { t: 0, speed: 0, path: vec![[x, 0]], dash: false }],
            hp: Steps::default(),
            hp_max: Steps::default(),
            strikes: Marks::default(),
            starts: Marks::default(),
            slots: vec![],
            windups: vec![],
            walked: 0,
            seen: [vec![], vec![(0, 3000)]],
        };
        let s = Segment { t0: 0, champions, units: vec![soldier(90, 400), soldier(91, 900)], ..Default::default() };
        let file = write(&Meta { end: 30_000, ..Default::default() }, &Tables { players, ..Default::default() }, None, None, &[s]);
        let mut from = vec![Steps::new([(0, 600)]); 10];
        from[6] = Steps::new([(0, 200), (3000, 0)]);
        let mut body = vec![Steps::new([(0, 65)]); 10];
        body[5] = Steps::new([(0, 65), (500, 130)]);
        let r = Ranges { from, body, marked: vec![Marked { t: 1000, t1: 2000, by: 0, on: 5, from: 1400 }] };
        let mut p = Replay::default();
        let file = with_ranges(file, &r);
        p.push(&soldiers.map_or(file.clone(), |s| with_soldiers(file, &s))).unwrap();
        p
    }
    #[test]
    fn a_wide_body_is_hit_from_further_away() {
        let r = wide();
        assert_eq!([400, 600].map(|t| r.reach(0, Some(5), t)), [Some(665.), Some(730.)]);
        assert_eq!((r.reach(0, Some(6), 600), r.reach(0, None, 600), r.reach(6, Some(0), 3000)), (Some(665.), Some(665.), None));
        // 5 at 720 is 10 inside his, 6 at 660 is 5 inside hers: the circle is for 5
        let c = r.own_circle(&r.champions(600.), 0, 600).unwrap();
        assert_eq!((c.radius, c.inside), (730., 1.));
        assert_eq!(r.own_circle(&r.champions(400.), 0, 400).unwrap().radius, 665.);
    }
    #[test]
    fn marks_and_soldiers() {
        let r = wide();
        let at = |t: Ms| r.more_circles(&r.champions(t as f64), 0, t).iter().map(|c| (c.who, c.radius, c.inside)).collect::<Vec<_>>();
        assert_eq!(at(600), [(90, 400., 1.)], "the other stands too far from him");
        assert_eq!(at(1500), [(0, 1530., 1.), (90, 400., 1.)]);
        assert_eq!(at(1900)[0], (0, 1530., 0.), "the mark is known, the place is not");
        assert_eq!((r.long_reach(0, 5, 2000), r.long_reach(0, 6, 1500), at(4000).len()), (None, None, 0));
        // what 5 sees of him, and no more than it sees
        let of = |t: Ms| r.circles(&r.champions(t as f64), 5, t, false).iter().map(|c| c.who).collect::<Vec<_>>();
        assert_eq!((of(600), of(3500)), (vec![0, 90], vec![0]));
    }
    #[test]
    fn no_soldiers_circles_without_their_reach() {
        let r = with(None);
        let all = r.champions(600.);
        assert!(r.own_circle(&all, 0, 600).is_some() && r.more_circles(&all, 0, 600).is_empty());
        assert_eq!(r.circles(&all, 5, 600, false).iter().map(|c| c.who).collect::<Vec<_>>(), [0]);
        assert_eq!(r.more_circles(&r.champions(1500.), 0, 1500).len(), 1, "the mark is there all the same");
    }
    #[test]
    fn a_file_that_lacks_a_width() {
        let r = Ranges { from: vec![Steps::new([(0, 600)])], body: vec![], marked: vec![Marked { t: 0, t1: 9000, by: 0, on: 5, from: 1400 }] };
        let mut p = Replay::default();
        p.push(&with_ranges(write(&Meta::default(), &Tables::default(), None, None, &[]), &r)).unwrap();
        assert_eq!(p.long_reach(0, 5, 100), Some(1400. + BODY));
    }
    #[test]
    fn up_again_after_death() {
        let r = wide();
        let at = |t: Ms| r.own_circle(&r.champions(t as f64), 5, t).is_some();
        assert_eq!([4999, 5000, 6499, 6500, 8999, 9000, 15_000].map(at), [true, false, false, true, true, false, true]);
        let c = r.champions(7000.).into_iter().find(|c| c.player == 5).unwrap();
        assert!(c.dead && c.risen);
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
}
