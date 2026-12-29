//! Shots that hit the player in a real game, once more: everybody does what they did, the seconds before it too, and from the moment the shot could be
//! seen the player walks. Who does nothing goes on as they did then, and is hit again.
use crate::game::{Walker, STEP};
use crate::{ahead, far, At, BODY};
use ovr_player::format::{holds, Dodge, Ms, Point, Projectile, Way};
use ovr_player::{dodge, dodge::Lit, Replay, StepIn};

/// So long before the shot can be seen it begins, in milliseconds.
pub const BEFORE: f64 = 3000.;
/// So long it goes on after the shot.
pub const AFTER: f64 = 900.;
/// Less time than this is nobody's fault.
const TOO_SHORT: Ms = 200;
/// So long after the hit of then nobody waits for the rest of a slow one any more.
const LONGEST: f64 = 3000.;
/// Units a second, when the replay does not say how fast they are.
const USUAL: f64 = 340.;

/// A piece of the ground a shot takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    pub from: At,
    pub to: At,
    pub half: f64,
    /// Else it hits all at once at the end.
    pub flies: Option<Flight>,
}
/// How something flies: the picture and the hit go by it alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub leaves: f64,
    /// Units a second, as it leaves.
    pub speed: f64,
    /// What it gains each second, and the speed it ends up with.
    pub gains: Option<(f64, f64)>,
}
impl Flight {
    /// Milliseconds and units in which it changes its speed.
    fn turns(&self) -> Option<(f64, f64, f64, f64)> {
        let (a, top) = self.gains.filter(|g| g.0 != 0. && g.1 > 0.)?;
        let until = ((top - self.speed) / a).max(0.);
        Some((until * 1000., self.speed * until + a / 2. * until * until, a, top))
    }
    /// Units until `t`; below 0: it has not left.
    fn flown(&self, t: f64) -> f64 {
        let s = (t - self.leaves) / 1000.;
        match self.turns() {
            Some((until, there, _, top)) if s * 1000. > until => there + top * (s - until / 1000.),
            Some((_, _, a, _)) if s > 0. => self.speed * s + a / 2. * s * s,
            _ => self.speed * s,
        }
    }
    /// When it has flown so far.
    fn when(&self, long: f64) -> f64 {
        let s = match self.turns() {
            Some((until, there, _, top)) if long >= there => until / 1000. + (long - there) / top,
            Some((_, _, a, _)) => ((self.speed * self.speed + 2. * a * long).max(0.).sqrt() - self.speed) / a,
            None => long / self.speed,
        };
        self.leaves + s * 1000.
    }
}
/// The speed something leaves with, what it gains each second, and the speed it ends up with; None: it flies evenly.
pub type Gains<'a> = &'a dyn Fn(&Projectile) -> Option<(f64, f64, f64)>;
impl Lane {
    /// Where what flies is; None: not in the air.
    pub fn front(&self, t: f64) -> Option<At> {
        let flown = self.flies?.flown(t);
        (0. ..=far(self.from, self.to)).contains(&flown).then(|| ahead(self.from, self.to, flown))
    }
    /// Units between its edge and somebody at `p`, as it hits at `t`, below 0: it does.
    fn gap(&self, t: f64, p: At) -> Option<f64> {
        Some(far(self.front(t)?, p) - self.half - BODY)
    }
    fn gap_at_end(&self, p: At) -> f64 {
        let l = far(self.from, self.to);
        let k = if l < 1. { 0. } else { ((p[0] - self.from[0]) * (self.to[0] - self.from[0]) + (p[1] - self.from[1]) * (self.to[1] - self.from[1])) / l };
        far(ahead(self.from, self.to, k.clamp(0., l)), p) - self.half - BODY
    }
    fn ends(&self, t1: f64) -> f64 {
        self.flies.map_or(t1, |f| f.when(far(self.from, self.to)))
    }
}
/// One shot that hit them.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    /// First to be seen, and when it hit.
    pub seen: f64,
    pub hit: f64,
    /// Whose it was, and on which key.
    pub by: Option<(u8, u8)>,
    pub lanes: Vec<Lane>,
    /// How fast they were, units a second.
    pub speed: f64,
    /// The same while something slowed them, and until when it did.
    pub slowed: Option<(f64, f64)>,
    /// Until then something held them, and they cannot walk; before `seen`: nothing did.
    pub held: f64,
}
impl Moment {
    fn speed_at(&self, t: f64) -> f64 {
        if t < self.held {
            return 0.;
        }
        self.slowed.filter(|s| t < s.1).map_or(self.speed, |s| s.0)
    }
    /// When all of it is over.
    fn ends(&self) -> f64 {
        self.lanes.iter().map(|l| l.ends(self.hit)).fold(self.hit, f64::max).min(self.hit + LONGEST)
    }
    /// The least it is off by between two moments, below 0: it hits.
    fn gap(&self, was: f64, now: f64, p: At) -> Option<f64> {
        let one = |l: &Lane| if l.flies.is_some() { l.gap(now, p) } else { (was < self.hit && self.hit <= now).then(|| l.gap_at_end(p)) };
        self.lanes.iter().filter_map(one).min_by(f64::total_cmp)
    }
    /// When it hits somebody who walks like that.
    fn hits(&self, walk: impl Fn(f64) -> At) -> Option<f64> {
        let step = f64::from(STEP);
        let n = ((self.ends() - self.seen) / step).ceil().max(0.) as usize;
        (1..=n + 1).map(|i| self.seen + i as f64 * step).find(|t| self.gap(t - step, *t, walk(*t)).is_some_and(|g| g < 0.))
    }
    fn of(r: &Replay, me: u8, d: &Dodge, gains: Gains, lit: &Lit) -> Option<Moment> {
        if d.way != Way::Walk || d.t1 < d.t + TOO_SHORT || d.shapes.is_empty() {
            return None;
        }
        let stood = r.whereabouts(me.into(), d.t1.into())?;
        let flight = |(p, speed): (&Projectile, f64)| {
            // (whole numbers, as a replay has them)
            let even = Flight { leaves: p.t.into(), speed: speed.round().max(1.), gains: None };
            gains(p).map_or(even, |(speed, a, top)| Flight { speed, gains: Some((a, top)), ..even })
        };
        let lane = |s: &(Point, Point, u16)| Lane { from: s.0.map(f64::from), to: s.1.map(f64::from), half: s.2.into(), flies: dodge::flight(r, d, *s, stood).map(flight) };
        let held = until(r, me, d.t.into(), d.t1.into(), holds);
        if held + f64::from(TOO_SHORT) > d.t1.into() {
            return None;
        }
        let (speed, slowed) = speed(r, me, d.t.into(), d.t1.into());
        let (by, lanes) = (dodge::whose(r, d), d.shapes.iter().map(lane).collect::<Vec<_>>());
        if by.is_some_and(|b| !in_sight(r, me, b.0, &lanes, (d.t.into(), d.t1.into()), lit)) {
            return None;
        }
        let m = Moment { seen: d.t.into(), hit: d.t1.into(), by, lanes, speed, slowed, held };
        // (what does not hit them on the way they took has not been understood)
        m.hits(|t| r.whereabouts(me.into(), t).unwrap_or(stood)).is_some().then_some(m)
    }
}
/// Whether the team of `me` sees `who`, or the ground under what flies, at any time from `t` until `t1`: else nothing of it is in the picture, and nobody could
/// dodge it.
fn in_sight(r: &Replay, me: u8, who: u8, lanes: &[Lane], (t, t1): (f64, f64), lit: &Lit) -> bool {
    let team = Some(ovr_player::more::team_of(me));
    // (and as in the picture: surely, wherever near there it really is)
    let sure = |x: f64, l: &Lane, p: At| {
        let (long, on) = (far(l.from, l.to), far(l.from, p));
        (-2..=2).all(|i| lit(x, ahead(l.from, l.to, (on + f64::from(i) * dodge::UNSURE / 2.).clamp(0., long))))
    };
    let there = |x: f64| r.visible_to(team, who.into(), x) || lanes.iter().filter_map(|l| Some((l, l.front(x)?))).any(|(l, p)| sure(x, l, p));
    (0..).map(|i| t + 25. * f64::from(i)).take_while(|x| *x < t1).any(there)
}
fn has(r: &Replay, me: u8, t: f64, what: fn(&str) -> bool) -> bool {
    r.champions(t.max(0.)).iter().any(|c| c.player == me && c.control.iter().any(|x| what(x)))
}
/// Until when crowd control of this kind that was on them at `t` lasted, no later than `t1`; `t`: there was none.
fn until(r: &Replay, me: u8, t: f64, t1: f64, what: fn(&str) -> bool) -> f64 {
    (0..).map(|i| t + 25. * f64::from(i)).find(|x| *x >= t1 || !has(r, me, *x, what)).unwrap_or(t1).min(t1)
}
/// How fast they walked when it came, and how fast while something slowed them then, with its end (at `t1` the shot itself may slow them). Only what was
/// three steps in a row as long counts: one in which they stopped or turned is shorter than they were fast.
fn speed(r: &Replay, me: u8, t: f64, t1: f64) -> (f64, Option<(f64, f64)>) {
    const LOOK: f64 = 100.;
    let at = |i: i32| r.whereabouts(me.into(), (t - f64::from(i) * LOOK).max(0.));
    let is_slow: fn(&str) -> bool = |x| x == "slow";
    let slow = |t: f64| has(r, me, t, is_slow);
    // (each step: units a second, and slowed at both of its ends)
    let steps: Vec<(f64, [bool; 2])> = (0..60).map(|i| (at(i).zip(at(i + 1)).map_or(0., |(a, b)| far(a, b) * 1000. / LOOK), [i, i + 1].map(|i| slow(t - f64::from(i) * LOOK)))).collect();
    // (the last ones before it: what they did a second earlier they may have done faster)
    let of = |slowed: bool| {
        let even = |v: &&[(f64, [bool; 2])]| v.iter().all(|x| x.1 == [slowed; 2] && (100. ..600.).contains(&x.0) && (x.0 - v[0].0).abs() < 25.);
        let mut v: Vec<f64> = steps.windows(3).filter(even).take(5).map(|v| v.iter().map(|x| x.0).sum::<f64>() / 3.).collect();
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied()
    };
    let free = of(false).unwrap_or(USUAL);
    let end = Some(until(r, me, t, t1, is_slow)).filter(|u| *u > t);
    (free, end.map(|u| (of(true).unwrap_or(free * 0.7).min(free), if u >= t1 { f64::MAX } else { u })))
}
/// Every shot of the game that hit them though they could have seen it and walked out of it, by time.
/// `lit`: with the eyes of their team.
pub fn moments(r: &Replay, me: u8, gains: Gains, lit: &Lit) -> Vec<Moment> {
    r.made(me).map_or(vec![], |h| h.dodge.iter().filter_map(|d| Moment::of(r, me, d, gains, lit)).collect())
}

/// How one of them went this time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Came {
    Out {
        /// By so many units.
        by: f64,
    },
    /// `first`: milliseconds from when it could be seen until the first order; None: there was none.
    Hit { first: Option<f64> },
}
impl Came {
    pub fn words(&self, m: &Moment) -> String {
        let had = m.hit - m.seen;
        match self {
            Came::Out { by } if *by < 35. => "Out of it, just.".into(),
            Came::Out { .. } => "Out of it.".into(),
            Came::Hit { first: None } => format!("Hit again. You had {had:.0} ms and did not move."),
            Came::Hit { first: Some(f) } if *f > had * 0.5 => format!("Hit again. You moved after {f:.0} of {had:.0} ms."),
            Came::Hit { .. } => "Hit again. You moved in time, but not far enough out of its way.".into(),
        }
    }
}

/// One of them after the other.
pub struct Drill {
    pub me: u8,
    pub list: Vec<Moment>,
    pub i: usize,
    now: f64,
    left_over: f64,
    pub film: StepIn,
    /// None: they still go the way they went then.
    walk: Option<Walker>,
    first: Option<f64>,
    gap: f64,
    /// Of this one.
    pub came: Option<Came>,
    until: f64,
    /// Of all so far, in the order of `list`.
    pub all: Vec<Came>,
}
impl Drill {
    /// None: there is none.
    pub fn new(r: &Replay, me: u8, list: Vec<Moment>) -> Option<Drill> {
        let film = film(r, me, list.first()?);
        let mut d = Drill { me, list, i: 0, now: 0., left_over: 0., film, walk: None, first: None, gap: f64::MAX, came: None, until: 0., all: vec![] };
        d.begin();
        Some(d)
    }
    fn begin(&mut self) {
        self.now = ((self.this().seen - BEFORE).max(0.) / f64::from(STEP)).floor() * f64::from(STEP);
        (self.left_over, self.walk, self.first, self.gap, self.came) = (0., None, None, f64::MAX, None);
    }
    pub fn this(&self) -> &Moment {
        &self.list[self.i]
    }
    /// Milliseconds of the game.
    pub fn now(&self) -> f64 {
        self.now
    }
    /// The same a little after the last whole step: to show.
    pub fn shown(&self) -> f64 {
        self.now + self.left_over
    }
    /// Where the player is at that moment.
    pub fn at(&self) -> At {
        match &self.walk {
            Some(w) => w.after(self.left_over),
            None => self.film.replay.whereabouts(self.me.into(), self.shown()).unwrap_or(self.this().lanes[0].to),
        }
    }
    /// The shot can be seen, and the player walks.
    pub fn yours(&self) -> bool {
        self.now >= self.this().seen
    }
    /// They go another way than they did.
    pub fn walks(&self) -> bool {
        self.walk.is_some()
    }
    /// All of them are done.
    pub fn over(&self) -> bool {
        self.all.len() == self.list.len() && self.now >= self.until
    }
    /// So many hit.
    pub fn hit(&self) -> usize {
        self.all.iter().filter(|w| matches!(w, Came::Hit { .. })).count()
    }
    /// Those that hit again.
    pub fn missed(&self) -> Vec<Moment> {
        self.list.iter().zip(&self.all).filter(|(_, w)| matches!(w, Came::Hit { .. })).map(|(m, _)| m.clone()).collect()
    }
    /// A right click; before the shot can be seen the past goes on as it was. True: the player goes there.
    pub fn go(&mut self, to: At) -> bool {
        if !self.yours() || self.over() {
            return false;
        }
        let at = self.at();
        if self.walk.is_none() {
            self.film.take_over(self.now as Ms);
        }
        self.first = self.first.or(Some(self.now - self.this().seen));
        self.walk = Some(Walker { at, to, speed: self.this().speed_at(self.now) });
        true
    }
    pub fn stop(&mut self) {
        let at = self.at();
        self.go(at);
    }
    /// So many milliseconds later. What this one came to, if that is known now. `r`: the game.
    pub fn go_on(&mut self, r: &Replay, ms: f64, open: &dyn Fn(At, At) -> bool) -> Option<Came> {
        let mut news = None;
        self.left_over += ms.max(0.);
        while self.left_over >= f64::from(STEP) && !self.over() {
            self.left_over -= f64::from(STEP);
            news = self.step(open).or(news);
            if self.came.is_some() && self.now >= self.until && self.i + 1 < self.list.len() {
                self.i += 1;
                self.film = film(r, self.me, &self.list[self.i]);
                self.begin();
            }
        }
        if let Some(w) = self.walk {
            self.film.walk(self.now, w.at, |ms| w.after(ms));
        }
        news
    }
    fn step(&mut self, open: &dyn Fn(At, At) -> bool) -> Option<Came> {
        let was = self.now;
        self.now += f64::from(STEP);
        let speed = self.this().speed_at(was);
        if let Some(w) = &mut self.walk {
            w.speed = speed;
            w.step(f64::from(STEP), open);
            self.film.walk(self.now, w.at, |ms| w.after(ms));
        }
        if self.came.is_some() || !self.yours() {
            return None;
        }
        let at = self.walk.map_or_else(|| self.film.replay.whereabouts(self.me.into(), self.now).unwrap_or(self.this().lanes[0].to), |w| w.at);
        let gap = self.this().gap(was, self.now, at).unwrap_or(f64::MAX);
        self.gap = self.gap.min(gap);
        let came = if gap < 0. {
            Came::Hit { first: self.first }
        } else if self.now >= self.this().ends() || self.gone_by(at) {
            Came::Out { by: self.gap }
        } else {
            return None;
        };
        self.came = Some(came);
        self.until = self.now + AFTER;
        self.all.push(came);
        Some(came)
    }
    /// Everything that flies is past them.
    fn gone_by(&self, p: At) -> bool {
        self.this().lanes.iter().all(|l| {
            let long = far(l.from, l.to).max(1.);
            let along = |q: At| ((q[0] - l.from[0]) * (l.to[0] - l.from[0]) + (q[1] - l.from[1]) * (l.to[1] - l.from[1])) / long;
            l.front(self.now).is_some_and(|f| along(f) > along(p) + l.half + BODY)
        })
    }
}
fn film(r: &Replay, me: u8, m: &Moment) -> StepIn {
    // (whatever flies along one of its ways)
    let same = |p: Point, q: At| far(p.map(f64::from), q) < 4.;
    let shots = |p: &Projectile| {
        let of = |l: &Lane| l.flies.filter(|f| f.leaves == f64::from(p.t) && same(p.from, l.from) && same(p.to, l.to));
        // (one that gets slower is on its way for longer than its first speed says)
        m.lanes.iter().find_map(|l| of(l).map(|f| (f.speed as u16, l.ends(m.hit).ceil() as Ms)))
    };
    StepIn::new(r, me, m.seen as Ms, (m.ends() + AFTER) as Ms, shots)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    /// Nobody sees any ground.
    const DARK: &Lit = &|_, _| false;
    use ovr_player::format::*;

    /// They walk east along y = 0, 34 units a step; every shot comes from the north and hits them on the way.
    pub fn game() -> Replay {
        game_seen(vec![(0, 2 * SEGMENT_MS)])
    }
    /// `seen`: when their team sees those of the other one.
    fn game_seen(seen: Vec<(Ms, Ms)>) -> Replay {
        let x = |t: Ms| (t / PLACE_MS * 34) as i16;
        let mut r = Replay::default();
        r.take(Section::Meta(Meta { end: 2 * SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() }));
        r.take(Section::Tables(Tables::default()));
        let bolt = |t: Ms, t1: Ms| Projectile { by: 7, slot: 0, t, from: [x(t1), 1000], to: [x(t1), -500], speed: 1200, end: Some(t1), spell: "bolt".into() };
        let shots = [bolt(10_000, 10_700), bolt(20_000, 20_700)];
        for k in 0..2 {
            let champion = |i| {
                let places: Vec<Point> = (0..=SEGMENT_MS / PLACE_MS).map(|s| if i == 2 { [x(k * SEGMENT_MS + s * PLACE_MS), 0] } else { [0, 1000] }).collect();
                Champion { places: Places::new(&places), seen: seen.clone(), ..Default::default() }
            };
            r.take(Section::Segment(Segment { t0: k * SEGMENT_MS, champions: (0..10).map(champion).collect(), projectiles: if k == 0 { shots.to_vec() } else { vec![] }, ..Default::default() }));
        }
        let hit = |t: Ms, t1: Ms, way, shape| Dodge { t, t1, by: Some(7), slot: Some(0), way, from: [x(t), 0], to: None, shapes: vec![shape], detail: String::new() };
        let line = |t1: Ms| ([x(t1), 1000], [x(t1), -500], 60);
        let circle = |t1: Ms| ([x(t1), 0], [x(t1), 0], 200);
        let dodge = vec![
            hit(9800, 10_700, Way::Walk, line(10_700)),
            hit(15_000, 15_900, Way::Walk, circle(15_900)),
            hit(17_000, 17_900, Way::Dodged, circle(17_900)),
            hit(18_000, 18_900, Way::No, circle(18_900)),
            hit(18_000, 18_100, Way::Walk, circle(18_100)),
            // (it is elsewhere)
            hit(19_000, 19_900, Way::Walk, ([0, 3000], [0, 3000], 100)),
            hit(19_800, 20_700, Way::Walk, line(20_700)),
        ];
        r.take(Section::Helpers(Helpers { me: Some(2), dodge, ..Default::default() }));
        r
    }
    pub fn drill(r: &Replay) -> Drill {
        Drill::new(r, 2, moments(r, 2, &|_| None, DARK)).unwrap()
    }
    fn play(d: &mut Drill, r: &Replay, mut order: impl FnMut(&mut Drill)) {
        for _ in 0..4000 {
            order(d);
            d.go_on(r, 16.7, &|_, _| true);
        }
        assert!(d.over());
    }

    #[test]
    fn those_that_a_walk_would_have_been_out_of() {
        let r = game();
        let v = moments(&r, 2, &|_| None, DARK);
        assert_eq!(v.iter().map(|m| m.seen).collect::<Vec<_>>(), [9800., 15_000., 19_800.]);
        assert!(v[0].lanes[0].flies.is_some() && v[1].lanes[0].flies.is_none());
        assert!(v.iter().all(|m| (m.speed - 340.).abs() < 1. && m.by == Some((7, 0))));
        assert!(moments(&r, 3, &|_| None, DARK).is_empty() && Drill::new(&r, 3, vec![]).is_none());
    }
    #[test]
    fn a_shot_that_nobody_could_see_is_none_of_them() {
        let list = |seen| moments(&game_seen(seen), 2, &|_| None, DARK).iter().map(|m| m.seen).collect::<Vec<_>>();
        // (who shoots comes into sight on its way, only after it, and never)
        assert_eq!(list(vec![(10_400, 10_500), (15_900, 19_000)]), [9800.]);
        assert!(list(vec![]).is_empty());
        // (but what flies over ground they see is seen, whoever shot it)
        let near = |y: f64| moments(&game_seen(vec![]), 2, &|_| None, &move |_, p| p[1] < y).iter().map(|m| m.seen).collect::<Vec<_>>();
        assert_eq!((near(500.), near(-100.)), (vec![9800., 19_800.], vec![]));
        // (the last look at it is at about y = 156: less than 100 from the edge of the light nobody is sure of it)
        assert_eq!((near(270.), near(240.)), (vec![9800., 19_800.], vec![]));
    }
    #[test]
    fn as_fast_as_they_were_just_before() {
        // 250 a second for ten seconds, then 400, and at 13 s they stand
        let x = |t: Ms| (t.min(10_000) / 4 + t.clamp(10_000, 13_000).saturating_sub(10_000) * 2 / 5) as i16;
        let places: Vec<Point> = (0..=SEGMENT_MS / PLACE_MS).map(|s| [x(s * PLACE_MS), 0]).collect();
        let mut r = Replay::default();
        r.take(Section::Meta(Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() }));
        r.take(Section::Segment(Segment { champions: vec![Champion { places: Places::new(&places), ..Default::default() }; 10], ..Default::default() }));
        assert_eq!([9000., 11_500., 15_000., 29_000.].map(|t| speed(&r, 0, t, t + 500.).0.round()), [250., 400., 400., USUAL]);
    }
    #[test]
    fn who_stops_and_turns_is_not_slower() {
        // 350 a second, but every third step is cut short
        let mut x = 0;
        let mut step = |s: Ms| {
            x += if s < 100 { 35 } else { [35, 35, 12][s as usize % 3] };
            [x, 0]
        };
        let places: Vec<Point> = (0..=SEGMENT_MS / PLACE_MS).map(&mut step).collect();
        let mut r = Replay::default();
        r.take(Section::Meta(Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() }));
        r.take(Section::Segment(Segment { champions: vec![Champion { places: Places::new(&places), ..Default::default() }; 10], ..Default::default() }));
        assert_eq!(speed(&r, 0, 15_000., 15_500.), (350., None));
    }
    #[test]
    fn a_slow_ends_when_it_did() {
        // 340 a second, and 200 from 12 to 14 s
        let mut x = 0;
        let mut step = |s: Ms| {
            let p = [x, 0];
            x += if (120..140).contains(&s) { 20 } else { 34 };
            p
        };
        let places: Vec<Point> = (0..=SEGMENT_MS / PLACE_MS).map(&mut step).collect();
        let mut r = Replay::default();
        r.take(Section::Meta(Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() }));
        let c = Champion { places: Places::new(&places), control: vec![(12_000, 14_000, "slow".into())], ..Default::default() };
        r.take(Section::Segment(Segment { champions: vec![c; 10], ..Default::default() }));
        let near = |a: (f64, Option<(f64, f64)>), b: (f64, Option<(f64, f64)>)| assert_eq!((a.0.round(), a.1.map(|x| (x.0.round(), x.1))), b);
        near(speed(&r, 0, 13_800., 14_600.), (340., Some((200., 14_000.))));
        near(speed(&r, 0, 13_000., 13_900.), (340., Some((200., f64::MAX))));
        near(speed(&r, 0, 11_500., 12_500.), (340., None));
        let m = super::Moment { seen: 13_800., hit: 14_600., by: None, lanes: vec![], speed: 340., slowed: Some((200., 14_000.)), held: 13_850. };
        assert_eq!([13_800., 13_900., 14_000.].map(|t| m.speed_at(t)), [0., 200., 340.]);
    }
    #[test]
    fn a_stun_holds_until_it_is_over() {
        let stunned = |to: Ms| {
            let mut r = Replay::default();
            r.take(Section::Meta(Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() }));
            let c = Champion { places: Places::new(&vec![[0, 0]; (SEGMENT_MS / PLACE_MS + 1) as usize]), control: vec![(9000, to, "stun".into())], ..Default::default() };
            r.take(Section::Segment(Segment { champions: vec![c; 10], ..Default::default() }));
            let d = Dodge { t: 10_000, t1: 11_000, by: None, slot: None, way: Way::Walk, from: [0, 0], to: None, shapes: vec![([0, 0], [0, 0], 100)], detail: String::new() };
            super::Moment::of(&r, 0, &d, &|_| None, DARK).map(|m| m.held)
        };
        assert_eq!([9500, 10_400, 10_900].map(stunned), [Some(10_000.), Some(10_400.), None]);
    }
    #[test]
    fn nobody_waits_for_a_very_slow_one() {
        let creeps = super::Lane { from: [0., 0.], to: [2000., 0.], half: 50., flies: Some(Flight { leaves: 0., speed: 80., gains: None }) };
        let m = super::Moment { seen: 0., hit: 1000., by: None, lanes: vec![creeps], speed: 340., slowed: None, held: 0. };
        assert_eq!(m.ends(), 1000. + LONGEST);
    }
    #[test]
    fn the_shot_is_drawn_where_it_hits() {
        let r = game();
        let mut d = drill(&r);
        let mut n = 0;
        play(&mut d, &r, |d| {
            if let Some(p) = d.this().lanes[0].front(d.now()) {
                n += 1;
                let drawn = d.film.replay.shots(d.now()).map(|s| far(s.at, p)).fold(f64::MAX, f64::min);
                assert!(drawn < 2., "{drawn} apart at {}", d.now());
            }
        });
        assert!(n > 50, "{n}");
    }
    #[test]
    fn it_gets_faster_on_its_way() {
        let f = |gains| Flight { leaves: 1000., speed: 1000., gains };
        let (even, up, down) = (f(None), f(Some((1000., 2000.))), f(Some((-1000., 500.))));
        assert_eq!([even, up, down].map(|f| f.flown(3000.)), [2000., 3500., 1125.]);
        for x in [even, up, down] {
            assert!([100., 900., 3000.].iter().all(|l| (x.flown(x.when(*l)) - l).abs() < 0.01), "{x:?}");
            assert!(x.flown(900.) < 0.);
        }
        let r = game();
        let gains = |p: &Projectile| (p.by == 7).then_some((1000., 800., 2000.));
        assert_eq!(moments(&r, 2, &gains, DARK)[0].lanes[0].flies.unwrap().gains, Some((800., 2000.)));
    }
    #[test]
    fn who_does_nothing_is_hit_as_they_were() {
        let r = game();
        let mut d = drill(&r);
        play(&mut d, &r, |_| {});
        assert_eq!(d.all, [Came::Hit { first: None }; 3]);
        assert_eq!((d.hit(), d.missed().len()), (3, 3));
    }
    #[test]
    fn a_step_out_of_it_is_enough() {
        let r = game();
        let mut d = drill(&r);
        // back to where they came from, after 250 ms
        play(&mut d, &r, |d| {
            if d.now() >= d.this().seen + 250. && d.first.is_none() {
                let at = d.at();
                assert!(d.go([at[0] - 900., at[1]]));
            }
        });
        assert!(d.all.iter().all(|w| matches!(w, Came::Out { .. })), "{:?}", d.all);
        assert!(d.missed().is_empty());
    }
    #[test]
    fn a_step_too_late_is_not() {
        let r = game();
        let mut d = drill(&r);
        play(&mut d, &r, |d| {
            if d.now() >= d.this().seen + 850. && d.first.is_none() {
                let at = d.at();
                d.go([at[0] - 900., at[1]]);
            }
        });
        assert!(d.all.iter().all(|w| matches!(w, Came::Hit { first: Some(f) } if *f >= 850.)), "{:?}", d.all);
        assert!(d.all[0].words(&d.list[0]).contains("of 900 ms"));
    }
    #[test]
    fn the_past_goes_on_until_the_shot_is_there() {
        let r = game();
        let mut d = drill(&r);
        assert_eq!(d.now(), 9800. - BEFORE);
        d.go_on(&r, 1000., &|_, _| true);
        assert!(!d.go([0., 0.]) && !d.yours());
        assert_eq!(d.at(), r.whereabouts(2, d.shown()).unwrap());
    }
    #[test]
    fn the_replay_shows_them_where_they_are() {
        let r = game();
        let mut d = drill(&r);
        for i in 0..260 {
            if i == 190 {
                d.go([d.at()[0], -900.]);
            }
            d.go_on(&r, 16.7, &|_, _| true);
            let p = d.film.replay.whereabouts(2, d.shown()).unwrap();
            assert!(far(p, d.at()) < 3., "{p:?} {:?} at {}", d.at(), d.now());
        }
        assert!(d.at()[1] < -200.);
    }
}
