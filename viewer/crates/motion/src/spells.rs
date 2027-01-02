//! Stand-ins for spells: plain flat shapes where a spell hits, as large as the game's data says, when the replay says. While it is wound up its edge
//! is there and fills; when it goes off (or lands) the whole area flashes; what stays, stays faint. All of it lies on the ground, under the champions.
//!
//! What hits several times (channels, waves, ground that burns) flashes at each of its hits on a champion, when the replay says: the whole area if the
//! one it hit stands in it, else a ring around that one. In between it stays faint. Hits that nobody took are not in the replay, and not shown.
//!
//! What is worked out and not in the replay: a spell that flies without a projectile in the replay takes the way over the speed of its data; a line
//! without one goes from the caster through the aim as far as its range (or to the hit that ended it, if its kind ends there); a recall takes as long as its kind does, also if it was broken off.
use crate::borne::HANGS;
use crate::course::{bow, on_bow};
use crate::fog::{known_place, seen};
use crate::{far, Options};
use ovr_player::dodge::{seen_from, surely_lit, Straight};
use ovr_player::format::{Cast, Dealt, Leg, Ms, Projectile, Team, Who, AROUND_MS, FLOWN_MS, PLAYERS, SEGMENT_MS, SLOT_OTHER};
use ovr_player::Replay;
use ovr_scene::stage::{Area as Lies, Drawn, Shape, Stage};
use ovr_scene::{ranked, Area, Course, Kind, Spell, Stops, Timing};
use std::f32::consts::PI;

pub(crate) type At = [f64; 2];

/// Height of a chest.
pub const CHEST: f64 = 100.;
/// Milliseconds of a flash, and of the ring of what has no area.
pub(crate) const FLASH: f64 = 300.;
const RING: f64 = 500.;
/// Radius of the feet, and half the width of a drawn edge.
const FEET: f32 = 95.;
const EDGE: f32 = 5.;
/// Casts are looked for this far back: twice what the replay can be asked for at once.
pub(crate) const BACK: Ms = 3000;
/// So far ahead the next hit of a spell is looked for: until then its area stays.
const AHEAD: f64 = AROUND_MS as f64;
/// More missiles at once than this are a wall of them: the area of the spell shows it better.
const MANY: usize = 12;

/// Q W E R, D F, and anything else (an attack): the team's side of the colours, each a bit apart. `team`: whose colours, see [`Options::colours`].
pub fn colour(team: Team, slot: u8) -> [f32; 3] {
    let (blue, red): ([f32; 3], [f32; 3]) = match slot {
        0 => ([0.25, 0.6, 1.], [1., 0.33, 0.28]),
        1 => ([0.2, 0.9, 0.9], [1., 0.62, 0.2]),
        2 => ([0.55, 0.5, 1.], [1., 0.35, 0.7]),
        3 => ([0.75, 0.9, 1.], [1., 0.12, 0.12]),
        4 | 5 => ([0.7, 0.8, 0.9], [0.95, 0.75, 0.7]),
        _ => ([0.25, 0.5, 0.75], [0.75, 0.27, 0.23]),
    };
    match team {
        Team::Blue => blue,
        Team::Red => red,
        Team::Neutral => [0.9, 0.75, 0.4],
    }
}
pub(crate) fn side(h: u8) -> Team {
    if h < 5 {
        Team::Blue
    } else {
        Team::Red
    }
}
/// 1 at once, 0 after `long` milliseconds.
fn fades(since: f64, long: f64) -> f32 {
    (1. - since / long).clamp(0., 1.) as f32
}
fn flat(p: At) -> [f32; 2] {
    p.map(|x| x as f32)
}
/// From a on towards b, `long` units.
pub(crate) fn ahead(a: At, b: At, long: f64) -> At {
    let l = far(a, b).max(1e-3);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) / l * long)
}

/// An area on the ground.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ground {
    Round {
        at: At,
        radius: f32,
    },
    Lane {
        from: At,
        to: At,
        half: f32,
    },
    /// `turn` from north to the east, `angle` from its middle to its side; radians.
    Slice {
        at: At,
        radius: f32,
        turn: f32,
        angle: f32,
    },
    /// Along a way that is not straight: its middle, and how wide it is to each side there.
    Strip {
        way: Vec<(At, f32)>,
    },
}
impl Ground {
    /// All of it, as discs and bands.
    fn shapes(&self) -> Vec<Shape> {
        match *self {
            Ground::Round { at, radius } => vec![Shape::Disc { at: flat(at), radius, inner: 0., turn: 0., angle: PI }],
            Ground::Lane { from, to, half } => vec![Shape::Band { from: flat(from), to: flat(to), half }],
            Ground::Slice { at, radius, turn, angle } => vec![Shape::Disc { at: flat(at), radius, inner: 0., turn, angle }],
            Ground::Strip { ref way } => way.windows(2).map(|w| Shape::Band { from: flat(w[0].0), to: flat(w[1].0), half: (w[0].1 + w[1].1) / 2. }).collect(),
        }
    }
    /// The other way round.
    pub(crate) fn of(s: &Shape) -> Option<Ground> {
        match *s {
            Shape::Disc { at, radius, turn, angle, .. } if angle < PI => Some(Ground::Slice { at: at.map(f64::from), radius, turn, angle }),
            Shape::Disc { at, radius, .. } => Some(Ground::Round { at: at.map(f64::from), radius }),
            Shape::Band { from, to, half } => Some(Ground::Lane { from: from.map(f64::from), to: to.map(f64::from), half }),
            _ => None,
        }
    }
    /// Units from its edge to `p`; 0: it lies inside.
    pub(crate) fn outside(&self, p: At) -> f64 {
        match *self {
            Ground::Round { at, radius } => (far(at, p) - radius as f64).max(0.),
            Ground::Lane { from, to, half } => {
                let l = far(from, to).max(1e-3);
                let (e, d) = ([(to[0] - from[0]) / l, (to[1] - from[1]) / l], [p[0] - from[0], p[1] - from[1]]);
                let along = d[0] * e[0] + d[1] * e[1];
                let aside = (d[0] * e[1] - d[1] * e[0]).abs();
                (aside - half as f64).max(0.).hypot((-along).max(along - l).max(0.))
            }
            Ground::Slice { at, radius, turn, angle } => {
                let d = far(at, p);
                let off = ((p[0] - at[0]).atan2(p[1] - at[1]) - turn as f64 + 3. * std::f64::consts::PI).rem_euclid(2. * std::f64::consts::PI);
                let off = ((off - std::f64::consts::PI).abs() - angle as f64).max(0.);
                let aside = if off >= std::f64::consts::FRAC_PI_2 { d } else { d * off.sin() };
                aside.hypot((d - radius as f64).max(0.))
            }
            Ground::Strip { ref way } => {
                let one = |w: &[(At, f32)]| {
                    let (a, b) = (w[0].0, w[1].0);
                    let l = far(a, b).max(1e-3);
                    let along = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / l;
                    let aside = ((p[0] - a[0]) * (b[1] - a[1]) - (p[1] - a[1]) * (b[0] - a[0])).abs() / l;
                    let half = (w[0].1 + w[1].1) as f64 / 2.;
                    (aside - half).max(0.).hypot((along - l).max(-along).max(0.))
                };
                way.windows(2).map(one).fold(f64::MAX, f64::min)
            }
        }
    }
}
/// The two sides of a way, point by point.
fn sides(way: &[(At, f32)]) -> Vec<[At; 2]> {
    let one = |i: usize| {
        let (a, b, (p, half)) = (way[i.saturating_sub(1)].0, way[(i + 1).min(way.len() - 1)].0, way[i]);
        let l = far(a, b).max(1e-3);
        let n = [(b[1] - a[1]) / l * half as f64, -(b[0] - a[0]) / l * half as f64];
        [1., -1.].map(|k| [p[0] + k * n[0], p[1] + k * n[1]])
    };
    (0..way.len()).map(one).collect()
}
/// A round ground from this radius on fills more than a third of the picture of the usual camera: only its line is drawn, see [`Paint::fill`].
const FILLS: f32 = 720.;
/// How strong its ground is all the same if it stays, or once it hurt somebody.
const FAINT: f32 = 0.1;
/// What reaches this far only shows who is there (Quinn's and Rek'Sai's W): never more than a line.
const SEES: f32 = 1500.;
/// From this radius on the data means "anywhere on the map", not an area (Riven's E: 25000).
const ANYWHERE: f32 = 7000.;
/// By its whole size, not by how much of it is filled so far.
fn fills_the_view(g: &Ground) -> bool {
    match *g {
        Ground::Round { radius, .. } => radius >= FILLS,
        Ground::Lane { from, to, half } => half >= FILLS && far(from, to) >= FILLS as f64,
        Ground::Slice { radius, angle, .. } => radius * (angle / PI).min(1.).sqrt() >= FILLS,
        Ground::Strip { .. } => false,
    }
}
fn only_sees(g: &Ground) -> bool {
    matches!(*g, Ground::Round { radius, .. } if radius >= SEES)
}
pub(crate) fn anywhere(g: &Ground) -> bool {
    matches!(*g, Ground::Round { radius, .. } if radius >= ANYWHERE)
}
struct Paint<'a> {
    s: &'a mut Stage,
    colour: [f32; 3],
    /// Ultimates have a stronger edge.
    edge: f32,
    /// Its ground is drawn by somebody else (`Options::bare`).
    bare: bool,
    /// Whose spell: (player, slot); None: no spell's.
    of: Option<(u8, u8)>,
    /// Its ground shows only where the watching team sees it: see [`cut`].
    lit: f32,
    /// Its ground shows faintly even where it would fill the view: it lies there for a known time, or hurt somebody in it by now.
    faint: bool,
}
/// Does the ground of `by`'s spells stop at the edge of the light? For the other team only, and never with everybody's eyes.
pub(crate) fn cut(o: &Options, by: u8) -> bool {
    o.view.is_some_and(|v| v != side(by))
}
/// So long before it is at somebody a shot shows in any case, in milliseconds: how far a team sees is only nearly known, and they must not be hit by
/// what the picture does not have.
const NEARLY: f64 = 300.;
/// It is at somebody when its edge touches theirs: half as wide as the wide ones, and as a champion.
const TOUCH: f64 = 200.;
/// And before that it comes up over so many milliseconds: a jump would look like a second shot.
const COMES_UP: f64 = 150.;
/// How much a shot of the other team loses where `view` does not see the ground, at `at` and `fast` units a millisecond: 1 all of it, 0 nothing, as close
/// to a living champion of `view`. (What the dodge list shows loses nothing either: `Options::bare`.)
pub(crate) fn hidden(r: &Replay, view: Option<Team>, by: Team, at: At, fast: f64, t: f64) -> f32 {
    let Some(v) = view.filter(|v| *v != by) else { return 0. };
    let body = |h: u8| r.champion_body(h, t).filter(|b| b.fell(t as Ms).is_none()).and_then(|b| b.at(t));
    let near = (0..PLAYERS as u8).filter(|h| side(*h) == v).filter_map(body).map(|p| far(p, at)).fold(f64::MAX, f64::min);
    ((near - TOUCH - fast * NEARLY) / (fast * COMES_UP).max(1.)).clamp(0., 1.) as f32
}
impl Paint<'_> {
    /// A piece of the ground of a spell.
    fn put(&mut self, shape: Shape, alpha: f32) {
        self.add(shape, alpha, self.lit);
    }
    fn add(&mut self, shape: Shape, alpha: f32, lit: f32) {
        let [r, g, b] = self.colour;
        let one = Drawn { shape, colour: [r, g, b, alpha], glows: false, lit };
        // (a hit of the second part of a spell can bring up the first one again, on the same spot: Rek'Sai's W)
        if alpha > 0.004 && !self.s.shapes.contains(&one) {
            self.s.shapes.push(one);
        }
    }
    /// From somebody to somebody: no ground.
    fn line(&mut self, from: At, to: At, half: f32, alpha: f32) {
        self.add(Shape::Band { from: flat(from), to: flat(to), half }, alpha, 0.);
    }
    fn band(&mut self, from: At, to: At, half: f32, alpha: f32) {
        self.put(Shape::Band { from: flat(from), to: flat(to), half }, alpha);
    }
    /// Only its edge, `turn` and `angle` as in [`Shape::Disc`].
    fn arc(&mut self, at: At, radius: f32, turn: f32, angle: f32, alpha: f32) {
        let inner = (1. - 2. * self.edge / radius.max(1.)).max(0.5);
        self.put(Shape::Disc { at: flat(at), radius, inner, turn, angle }, alpha);
    }
    /// Whatever was added to the picture since there were `from` shapes in it stands for this ground.
    fn note(&mut self, g: &Ground, flies: bool, from: usize) {
        let (Some(of), drawn) = (self.of, self.s.shapes[from.min(self.s.shapes.len())..].iter().map(|d| d.shape.clone()).collect::<Vec<_>>()) else { return };
        if drawn.is_empty() {
            return;
        }
        let whole = g.shapes();
        match self.s.areas.iter_mut().find(|a| a.of == of && a.whole == whole) {
            Some(a) => {
                a.flies |= flies;
                a.drawn.extend(drawn);
            }
            None => self.s.areas.push(Lies { of, whole, flies, drawn }),
        }
    }
    fn edge(&mut self, g: &Ground, alpha: f32) {
        let from = self.s.shapes.len();
        self.draw_edge(g, alpha);
        self.note(g, false, from);
    }
    fn draw_edge(&mut self, g: &Ground, alpha: f32) {
        if self.bare {
            return;
        }
        let e = self.edge;
        match *g {
            Ground::Round { at, radius } => self.arc(at, radius, 0., PI, alpha),
            Ground::Lane { from, to, half } => {
                let l = far(from, to).max(1e-3);
                let n = [(to[1] - from[1]) / l * half as f64, -(to[0] - from[0]) / l * half as f64];
                let by = |p: At, k: f64| [p[0] + k * n[0], p[1] + k * n[1]];
                self.band(by(from, 1.), by(to, 1.), e, alpha);
                self.band(by(from, -1.), by(to, -1.), e, alpha);
                self.band(by(from, 1.), by(from, -1.), e, alpha);
                self.band(by(to, 1.), by(to, -1.), e, alpha);
            }
            Ground::Slice { at, radius, turn, angle } => {
                self.arc(at, radius, turn, angle, alpha);
                for a in [turn - angle, turn + angle] {
                    let (s, c) = (a as f64).sin_cos();
                    self.band(at, [at[0] + s * radius as f64, at[1] + c * radius as f64], e, alpha);
                }
            }
            Ground::Strip { ref way } => {
                let sides = sides(way);
                for s in 0..2 {
                    sides.windows(2).for_each(|w| self.band(w[0][s], w[1][s], e, alpha));
                }
                for end in [sides.first(), sides.last()].into_iter().flatten() {
                    self.band(end[0], end[1], e, alpha);
                }
            }
        }
    }
    /// The first `k` of it, 0-1, from where it begins. What would cover the whole view has only its line, and a faint ground if it stays or hurt somebody.
    fn fill(&mut self, g: &Ground, k: f32, alpha: f32) {
        let from = self.s.shapes.len();
        self.draw_fill(g, k, alpha);
        self.note(g, false, from);
    }
    fn draw_fill(&mut self, g: &Ground, k: f32, alpha: f32) {
        let large = fills_the_view(g);
        if k <= 0.01 || self.bare || large && (!self.faint || only_sees(g)) {
            return;
        }
        let alpha = if large { alpha.min(FAINT) } else { alpha };
        match *g {
            Ground::Round { at, radius } => self.put(Shape::Disc { at: flat(at), radius: radius * k, inner: 0., turn: 0., angle: PI }, alpha),
            Ground::Lane { from, to, half } => self.band(from, ahead(from, to, far(from, to) * k as f64), half, alpha),
            Ground::Slice { at, radius, turn, angle } => self.put(Shape::Disc { at: flat(at), radius: radius * k, inner: 0., turn, angle }, alpha),
            Ground::Strip { ref way } => {
                let last = (way.len() - 1) as f64 * k as f64;
                for (i, w) in sides(way).windows(2).enumerate().take(last.ceil() as usize) {
                    let part = (last - i as f64).min(1.);
                    let to = [0, 1].map(|s| flat(ahead(w[0][s], w[1][s], far(w[0][s], w[1][s]) * part)));
                    self.put(Shape::Piece { from: w[0].map(flat), to }, alpha);
                }
            }
        }
    }
    /// Wound up from `start` to `hits`, then a flash, then what stays until `ends`.
    fn whole(&mut self, g: &Ground, t: f64, start: f64, hits: f64, ends: f64) {
        if t < hits {
            self.edge(g, 0.55);
            self.fill(g, ((t - start) / (hits - start).max(1.)) as f32, 0.16);
            return;
        }
        let k = fades(t - hits, FLASH);
        if k > 0. {
            self.fill(g, 1., if fills_the_view(g) { FAINT } else { 0.42 } * k);
            self.edge(g, 0.8 * k);
        }
        if t < ends {
            self.stays(g, (1. - k) * fades(t - ends + FLASH, FLASH));
        }
    }
    fn stays(&mut self, g: &Ground, k: f32) {
        self.fill(g, 1., 0.1 * k);
        self.edge(g, 0.4 * k);
    }
    /// A ring at whoever is hit: only if those are wanted.
    fn hit(&mut self, at: At, alpha: f32) {
        self.ring(at, FEET, alpha);
    }
    fn ring(&mut self, at: At, radius: f32, alpha: f32) {
        let n = self.s.shapes.len();
        self.feet(at, radius, alpha);
        let new: Vec<Shape> = self.s.shapes[n..].iter().map(|d| d.shape.clone()).collect();
        self.s.rings.extend(new);
    }
    fn feet(&mut self, at: At, radius: f32, alpha: f32) {
        self.add(Shape::Disc { at: flat(at), radius, inner: 0.86, turn: 0., angle: PI }, alpha, 0.);
    }
    /// A ring that has filled up to `k`, clockwise from north.
    fn dial(&mut self, at: At, k: f32) {
        self.add(Shape::Disc { at: flat(at), radius: 1.45 * FEET, inner: 0.86, turn: 0., angle: PI }, 0.22, 0.);
        self.add(Shape::Disc { at: flat(at), radius: 1.45 * FEET, inner: 0.86, turn: PI * k, angle: PI * k }, 0.75, 0.);
    }
    /// What flies along a lane, at `k` of its way: the way it has come, and its own width under it.
    fn flying(&mut self, o: &Options, from: At, to: At, half: f32, k: f64, hides: &dyn Fn(At) -> f32) {
        let long = far(from, to);
        let (at, back) = (ahead(from, to, long * k), ahead(from, to, (long * k - 2. * half as f64).max(0.)));
        if !self.bare && half < FILLS {
            let before = self.s.shapes.len();
            self.band(from, back, half, 0.07);
            self.add(Shape::Band { from: flat(back), to: flat(at), half }, 0.42, hides(at));
            self.note(&Ground::Lane { from, to, half }, true, before);
        }
        self.bolt(o, from, to, k, (half * 0.4).clamp(14., 45.), hides);
    }
    fn bolt(&mut self, o: &Options, from: At, to: At, k: f64, radius: f32, hides: &dyn Fn(At) -> f32) {
        let long = far(from, to).max(1.);
        self.shot(o, &|k| ahead(from, to, long * k), long, k, radius, hides);
    }
    /// The same on any way: `on` says where it is at which share of it, `hides` how much it loses there without light ([`hidden`]).
    #[allow(clippy::too_many_arguments)]
    fn shot(&mut self, o: &Options, on: &dyn Fn(f64) -> At, long: f64, k: f64, radius: f32, hides: &dyn Fn(At) -> f32) {
        let at = |k: f64| {
            let p = flat(on(k));
            [p[0], (o.ground)(p[0], p[1]) + CHEST as f32, p[1]]
        };
        let shape = Shape::Bolt { at: at(k), tail: at((k - 6. * radius as f64 / long).max(0.)), radius };
        let [r, g, b] = self.colour;
        self.s.shapes.push(Drawn { shape, colour: [r, g, b, 0.9], glows: true, lit: hides(on(k)) });
    }
}

/// Damage of a spell to a champion, and where that one stood.
#[derive(Clone, Copy)]
struct Hit {
    t: f64,
    who: Who,
    at: At,
}
/// What came of a cast: its hits around the moment that is drawn, by time, and when the spell is used the next time.
struct Came {
    struck: Vec<Hit>,
    again: Option<Ms>,
}
/// The spells of the one who casts, and the piece of the replay that is asked.
pub(crate) struct Of<'a> {
    pub r: &'a Replay,
    /// None: its timings are not there; then a spell is a ring, a missile a bolt.
    pub known: Option<&'a Timing>,
    pub by: u8,
    /// With whose eyes, as in [`Options`].
    pub view: Option<Team>,
    pub lit: &'a dyn Fn(f64, At) -> bool,
}
impl<'a> Of<'a> {
    /// When and where a missile of his comes into sight, while it is seen at `t` or was as it ended: at him, or where it begins if it begins elsewhere
    /// and that is seen. None: nothing of it is to be drawn.
    pub fn comes_from(&self, m: &Projectile, t: f64) -> Option<(f64, At)> {
        if self.view.is_none_or(|v| v == side(self.by)) {
            return Some((m.t.into(), m.from.map(f64::from)));
        }
        let a = self.spell(&m.spell).map(|s| &s.area);
        let at = |t: f64| {
            let (from, to, k) = self.way(m, t);
            a.and_then(|a| a.bend.as_ref()).map_or_else(|| ahead(from, to, far(from, to) * k), |b| on_bow(from, to, b, k))
        };
        seen_from(self.r, m, &at, m.end.map_or(t, |e| t.min(e.into())), self.lit)
    }
    /// The same of a shot that the replay does not have. `end`: when it was stopped, if it was by then.
    pub(crate) fn flight_from(&self, x: &Flight, end: Option<f64>, t: f64) -> Option<(f64, At)> {
        if self.view.is_none_or(|v| v == side(self.by)) || self.sees(self.by.into(), x.go) {
            return Some((x.go, x.from));
        }
        let near = |p: At| p.map(|v| v.round() as i16);
        let m = Projectile { by: self.by, slot: 0, t: x.go as Ms, from: near(x.from), to: near(x.to), speed: 0, end: None, spell: String::new() };
        let flown = |t: f64| f64::from(x.area.flown(((t - x.go).max(0.) / 1000.) as f32).unwrap_or(0.)).min(far(x.from, x.to));
        seen_from(self.r, &m, &|t| ahead(x.from, x.to, flown(t)), end.map_or(t, |e| t.min(e)), self.lit)
    }
    /// The same of one whose champion they do not see: since when and from where it has been over ground they see without a break, and where it is, if
    /// that is seen at `t`. Asks nothing of the champion, neither where they are nor what they cast, and nothing of what is to come of it: not when it
    /// ends, not how far it goes, and not the speed in the replay if the data has one (that can be of all its way). So nothing of one that bends.
    pub fn glimpsed(&self, m: &Projectile, t: f64) -> Option<(f64, At, At)> {
        let (a, left) = (self.spell(&m.spell).map(|s| &s.area), f64::from(m.t));
        if t < left || a.is_some_and(|a| a.bend.is_some()) {
            return None;
        }
        let (from, to) = (m.from.map(f64::from), m.to.map(f64::from));
        let long = far(from, to);
        let flown = |s: f64| a.and_then(|a| a.flown(s as f32)).map_or(f64::from(m.speed) * s, f64::from).min(long);
        let seen = |t: f64| {
            let at = ahead(from, to, flown((t - left) / 1000.));
            surely_lit(m, at, Some(ahead(from, to, self.way(m, t).2 * long)), t, self.lit).then_some((t, at))
        };
        // (one that is over was seen as it ended or never: light that comes later does not tell of it)
        let over = m.end.map_or(left + long / f64::from(m.speed).max(1.) * 1000., f64::from);
        let now = seen(t.min(over)).filter(|x| surely_lit(m, x.1, None, t, self.lit))?;
        let mut since = now;
        // (at the same times whenever it is asked)
        while since.0 > left {
            let Some(x) = seen((((since.0 / GLANCE).ceil() - 1.) * GLANCE).max(left)) else { break };
            since = x;
        }
        Some((since.0, since.1, now.1))
    }
    /// The area of a cast whose champion they do not see, as long as they see all of its ground, or once it has met one of them: its radius, since when it lies there, and its landing as in
    /// [`landing`]. Only of the spells in [`PLAIN`], and nothing before it lies there. Tells nothing of where the champion is: it points nowhere.
    pub fn lain(&self, c: &Cast, t: f64) -> Option<(f32, f64, Landing)> {
        let name = c.spell.to_lowercase();
        PLAIN.iter().find(|p| **p == name)?;
        let (a, aim) = (&self.spell(&c.spell)?.area, c.aim?.map(f64::from));
        let (go, rank) = (self.goes(a, c), rank(self, c, t));
        if t < go || c.stopped {
            return None;
        }
        let radius = ranked(&a.radius, rank)?;
        let (from, most) = (self.place(go)?, a.range.iter().fold(0f32, |a, b| a.max(*b)) as f64);
        let at = if most > 0. && far(from, aim) > most { ahead(from, aim, most) } else { aim };
        // (one that leaves later is of the next cast at the same place)
        let its = |m: &Projectile| m.t >= c.t && f64::from(m.t) <= go + f64::from(LATER);
        let mine = |m: &&Projectile| m.by == self.by && its(m) && m.spell.to_lowercase().starts_with(&name) && far(m.to.map(f64::from), aim) < CLOSE_BY;
        // (those of a segment before are only there)
        let shots: Vec<_> = [go + 1000., go + 4000., t].iter().flat_map(|x| self.r.shots_since(c.t.into(), x.min(t))).filter(mine).collect();
        let there = match shots.iter().map(|m| m.end.map_or(f64::MAX, f64::from)).reduce(f64::max) {
            Some(end) => go.max(end),
            // (where the data has no speed the shot may be about to leave)
            None => go + a.takes(far(from, at) as f32).map_or(f64::from(IN_TIME), |s| s as f64 * 1000. + RECKONED),
        };
        let ring = (0..8).map(|i| (i as f64 * std::f64::consts::FRAC_PI_4).sin_cos()).map(|(s, c)| [s, c].map(|v| v * AROUND.max(radius.into())));
        let hits = there + a.delay.unwrap_or(0.) as f64 * 1000.;
        let lit = || (self.lit)(t, at) && ring.into_iter().all(|v| (self.lit)(t, [at[0] + v[0], at[1] + v[1]]));
        // (or as soon as it has met one of their own)
        let over = hits + f64::from(a.lasts.unwrap_or(0.)) * 1000.;
        if t < there || !lit() && !self.meets(c, (at, radius.into()), [go, hits, over], t) {
            return None;
        }
        Some((radius, there, Landing { at, way: [0., 1.], begins: c.t.into(), hits }))
    }
    /// Has the round ground of `c`, its middle and radius, met a champion of the team that looks by `t`? They stood in it as it hit or later, or its spell hurt
    /// them: then they know where it lies. Whoever happens to stand where it is about to hit is not warned. (Who has fallen knows nothing, nor who is in the
    /// death realm.) The times: when the cast went off, when it hits, when it is over.
    fn meets(&self, c: &Cast, (middle, radius): (At, f64), [go, hits, over]: [f64; 3], t: f64) -> bool {
        // (the replay may have the first damage a moment before the data has the ground there)
        let (from, to) = (hits, t.min(over));
        let last = to.max(hits.min(t));
        let root = |n: &str| self.spell(n).map(|s| s.root.as_str()).filter(|r| !r.is_empty());
        let realms = self.r.realms();
        let there = |h: u8, x: f64| {
            let fell = |d: &(Ms, Option<Ms>)| f64::from(d.0) <= x && d.1.is_none_or(|b| x < f64::from(b));
            let away = realms.iter().any(|e| e.0 == h && f64::from(e.2) <= x && x < f64::from(e.3));
            !away && self.r.champion_body(h, x).is_some_and(|b| !b.dead.iter().any(fell))
        };
        let own = |h: u8| self.view == Some(side(h));
        // (one of before the border of two segments may be only in the earlier one)
        let border = (last as Ms / SEGMENT_MS * SEGMENT_MS) as f64 - 1.;
        let mut hurt = [border.max(0.), last].into_iter().flat_map(|x| self.r.dealt(self.by, go, x)).filter(|d| d.to < PLAYERS as Who && own(d.to as u8));
        if hurt.any(|d| there(d.to as u8, d.t.into()) && d.spell.as_deref().and_then(root).is_some_and(|x| root(&c.spell) == Some(x))) {
            return true;
        }
        if t < hits {
            return false;
        }
        let steps = ((to - from).max(0.) / GLANCE) as u32;
        let mut times = (0..=steps).map(|i| from + f64::from(i) * GLANCE).chain([to]);
        times.any(|x| (0..PLAYERS as u8).filter(|h| own(*h)).any(|h| self.r.place_of(h.into(), x).is_some_and(|p| far(p, middle) <= radius) && there(h, x)))
    }
    /// When what `c` flings is there, a sphere, a minion or a monster: the replay has its way, and the game's data no time. None: `c` flings nothing, or
    /// the replay has no such way, or the team did not see that thing leave and arrive: then the moment would tell of it.
    fn flung(&self, c: &Cast) -> Option<f64> {
        let aim = c.aim.filter(|_| flings(c))?.map(f64::from);
        let to_aim = |l: &&Leg| l.dash && l.t + 50 >= c.t && l.t <= c.t + FLUNG && l.path.last().is_some_and(|p| far(p.map(f64::from), aim) < FLUNG_BY);
        let long = |l: &Leg| l.path.windows(2).map(|w| far(w[0].map(f64::from), w[1].map(f64::from))).sum::<f64>();
        let there = |l: &Leg| f64::from(l.t) + long(l) / f64::from(l.speed.max(1)) * 1000.;
        [c.t, c.t + FLUNG].iter().find_map(|t| {
            self.r.units(f64::from(*t)).find_map(|u| {
                let l = u.unit.legs.iter().find(to_aim)?;
                Some(there(l)).filter(|end| self.sees(u.unit.id, l.t.into()) && self.sees(u.unit.id, *end))
            })
        })
    }
    /// Whether the replay has the same throw a moment before `c`, or beside it, as for each one it hits.
    fn flung_already(&self, c: &Cast) -> bool {
        let same = |n: &&Cast| n.by == c.by && n.spell == c.spell && n.aim == c.aim && n.t + FLUNG >= c.t;
        self.r.casts(c.t.into(), BACK).find(same).is_some_and(|n| !std::ptr::eq(n, c))
    }
    /// Where a cast lands, for who saw it cast or sees its ground. (Where it lands hangs on where they stand as it goes off, so that has to be seen too.)
    pub fn landed(&self, o: &Options, c: &Cast, t: f64) -> Option<Landing> {
        let sees = |x: f64| crate::fog::seen(self.r, o, self.by.into(), x.min(t));
        let off = self.spell(&c.spell).map_or(c.t.into(), |s| self.goes(self.form(s, c), c));
        landing(self.r, o, c, t).filter(|x| sees(x.begins) && sees(off)).or_else(|| Some(self.lain(c, t)?.2))
    }
    /// [`way`] of a missile of his. What goes through all and hits along its way (Yunara's W, Ekko's Q) stays a while where it ends: the replay's speed is
    /// that of both together. In 71 games 87 of 110 first hits were within 0.1 s of where the data's speed has it, 8 of where the replay's has it.
    pub(crate) fn way(&self, m: &Projectile, t: f64) -> (At, At, f64) {
        let s = self.spell(&m.spell);
        let through = |s: &Spell| s.area.stops == Stops::Never || self.spell(&s.root).is_some_and(|r| r.area.stops == Stops::Never);
        let fast = s.filter(|s| through(s) && s.area.gains.is_none()).and_then(|s| s.area.speed).filter(|v| f32::from(m.speed) < 0.9 * v);
        let (from, to, k) = way(s.map(|s| &s.area), m, t);
        let there = |v: f32| (f64::from(v) * (t - f64::from(m.t)) / 1000. / far(from, to).max(1.)).clamp(0., 1.);
        (from, to, fast.map_or(k, there))
    }
    /// Whom a chain holds at `t` that the replay has as a missile flying on: whoever the hook hurt as it began, until one of the two falls. None: nobody,
    /// or no champion.
    pub fn holds_on(&self, m: &Projectile, t: f64) -> Option<Who> {
        let root = |n: &str| self.spell(n).map(|s| s.root.as_str()).filter(|r| !r.is_empty());
        let of = root(&m.spell)?;
        let stands = |h: u8| self.r.champion_body(h, t).is_none_or(|b| !b.dead.iter().any(|d| d.0 >= m.t && f64::from(d.0) <= t));
        let hook = |d: &&Dealt| d.to < PLAYERS as Who && d.spell.as_deref().and_then(root) == Some(of);
        self.r.dealt(self.by, f64::from(m.t) - f64::from(IN_TIME), f64::from(m.t) + f64::from(IN_TIME)).find(hook).map(|d| d.to).filter(|w| stands(self.by) && stands(*w as u8))
    }
    /// When a missile of which the replay has no end hit somebody who stops it, until `t`: the first damage of its spell on one it touches then. One hit
    /// ends one of them, the nearest, and only if the team saw whom it hit. (`stopped` ends the shot of a cast also at somebody unseen: the game takes it
    /// away there, but the replay does not say whether the player sees that. So this one, which is newer, is the strict one.)
    pub(crate) fn met(&self, m: &Projectile, t: f64) -> Option<f64> {
        let s = self.spell(&m.spell).filter(|s| m.end.is_none() && s.area.kind == Kind::Line)?;
        let known = |s: &Spell| Some(s.area.stops).filter(|x| *x != Stops::Unknown);
        let units = match known(s).or_else(|| known(self.spell(&s.root)?))? {
            Stops::AtFirst => true,
            Stops::AtChampion => false,
            Stops::Unknown | Stops::Never => return None,
        };
        let half = f64::from(*s.area.half.first()?);
        // (what hit something else than a champion has no name)
        let mine = |n: &str| n.eq_ignore_ascii_case(&m.spell) || !s.root.is_empty() && self.spell(n).is_some_and(|x| x.root == s.root);
        let off = |m: &Projectile, at: f64, p: At| {
            let (from, to, k) = self.way(m, at);
            far(ahead(from, to, far(from, to) * k), p)
        };
        let hit = self.r.dealt(self.by, m.t.into(), t).find(|d| {
            let at = f64::from(d.t);
            if !units && d.to >= PLAYERS as Who || !d.spell.as_deref().map_or(units, mine) || !self.sees(d.to, at) {
                return false;
            }
            let Some(p) = self.r.place_of(d.to, at) else { return false };
            let near = off(m, at, p);
            let other = |y: &Projectile| y.by == m.by && y.end.is_none() && y.spell == m.spell && (y.t, y.to) != (m.t, m.to);
            let nearer = self.r.shots_since(at - f64::from(FLOWN_MS), at).filter(|y| other(y)).any(|y| (off(y, at, p), y.t) < (near, m.t));
            near <= half + wide(d.to) + NEAR && !nearer
        });
        hit.map(|d| d.t.into())
    }
    /// The cast a missile of his came from, and on which key that is.
    pub fn cast_of(&self, m: &Projectile, t: f64) -> (Option<&'a Cast>, u8) {
        let spell = self.spell(&m.spell);
        let of = spell.filter(|s| !s.root.is_empty()).and_then(|s| self.casts(t).filter(|c| self.spell(&c.spell).is_some_and(|x| x.root == s.root)).last());
        (of, of.map(|c| c.slot).or(spell.and_then(|s| s.slot)).unwrap_or(m.slot))
    }
    /// How much a shot of his loses there where its ground is not seen: see [`hidden`].
    fn hides(&self, at: At, fast: f64, t: f64) -> f32 {
        hidden(self.r, self.view, side(self.by), at, fast, t)
    }
    pub fn spell(&self, name: &str) -> Option<&'a Spell> {
        self.known?.spell(name)
    }
    pub fn spells(&self) -> &'a [Spell] {
        self.known.map_or(&[], |k| &k.spells)
    }
    /// Whether somebody is in sight; and where he is known to be, also if he is not.
    pub fn sees(&self, who: Who, t: f64) -> bool {
        self.r.visible_to(self.view, who, t)
    }
    pub fn whom(&self, who: Who, t: f64) -> Option<At> {
        self.r.place_for(self.view, who, t)
    }
    pub fn place(&self, t: f64) -> Option<At> {
        self.r.place_of(self.by as u32, t)
    }
    fn casts(&self, t: f64) -> impl Iterator<Item = &'a Cast> + use<'a> {
        let (by, r) = (self.by, self.r);
        let old = (t >= BACK as f64).then(|| r.casts(t - BACK as f64, BACK));
        old.into_iter().flatten().chain(r.casts(t, BACK)).filter(move |c| c.by == by && c.slot < SLOT_OTHER)
    }
    /// The parts of its spells it casts by itself, for those whose own cast has no shape: (part, the slot of the spell).
    fn parts(&self, t: f64) -> impl Iterator<Item = (&'a Cast, u8)> + use<'a, '_> {
        let (by, r) = (self.by, self.r);
        let old = (t >= BACK as f64).then(|| r.cast_parts(t - BACK as f64, BACK));
        let all = old.into_iter().flatten().chain(r.cast_parts(t, BACK)).filter(move |c| c.by == by && !c.stopped);
        all.filter_map(move |c| {
            let s = self.spell(&c.spell).filter(|s| !s.root.is_empty() && !s.area.charged && has_shape(&s.area))?;
            let whole = self.casts(c.t as f64).filter(|w| self.spell(&w.spell).is_some_and(|x| x.root == s.root)).last();
            let shown = whole.and_then(|w| self.spell(&w.spell)).is_some_and(|w| !w.area.charged && has_shape(&w.area));
            // (one of several missiles that the replay does not have among its shots, though it has the others)
            let lost = || {
                let flies = s.area.kind == Kind::Line && s.area.flies && s.area.speed.is_some();
                let shots = whole.filter(|_| flies).map_or(vec![], |w| self.launched(w, &s.root));
                !shots.is_empty() && !shots.iter().any(|x| x.0.spell.eq_ignore_ascii_case(&s.name))
            };
            (!shown || s.area.course == Course::Comes || lost()).then(|| (c, s.slot.or(whole.map(|w| w.slot)).unwrap_or(c.slot)))
        })
    }
    /// The lane of a held spell that hits all of it as it is let go, and when that is: Sion's Q. He stands and looks where he aimed it. Not of one whose lane
    /// passes through everybody: that one turns with him and shoots only then (Xerath's Q, Varus' Q). None too where the replay does not say when.
    fn holds(&self, a: &Area, c: &Cast, rank: usize) -> Option<(Ground, f64)> {
        let let_go = c.until.filter(|u| *u > c.t)? as f64;
        let lane = a.charged && a.kind == Kind::Line && has_shape(a) && a.speed.is_none() && a.course == Course::Stays && a.stops != Stops::Never;
        ground(self, a, c, rank, c.t as f64, c.t as f64).filter(|_| lane).map(|g| (g, let_go))
    }
    /// What the spells that are held first let go, as Pyke's hook: a part with a name of its own.
    pub fn let_loose(&self, t: f64) -> impl Iterator<Item = &'a Cast> + use<'a, '_> {
        self.parts(t).map(|x| x.0).filter(|c| {
            let root = self.spell(&c.spell).map(|s| &s.root);
            self.casts(c.t as f64).filter_map(|w| self.spell(&w.spell)).filter(|w| Some(&w.root) == root).last().is_some_and(|w| w.area.charged)
        })
    }
    /// The leap of `c`: from where to where, and when. The first towards the aim: some step back before. `early`: so long before the cast it may begin.
    fn leap(&self, c: &Cast, go: f64, early: f64) -> Option<(At, At, f64, f64)> {
        let to_aim = |(t0, t1, thrown): &(Ms, Ms, bool)| {
            let (t0, t1) = (*t0 as f64, *t1 as f64);
            if *thrown || t0 + early < c.t as f64 || t0 > go + LEAPS {
                return None;
            }
            let (from, to) = (self.place(t0)?, self.place(t1)?);
            let aim = c.aim.map_or(to, |a| a.map(f64::from));
            let along = (0..2).map(|i| (to[i] - from[i]) * (aim[i] - from[i])).sum::<f64>();
            (along > 0.).then(|| self.leaps_on(from, to, t0, t1))
        };
        // (one over the border of two segments may be only in the later one)
        [go, go + LEAPS].iter().find_map(|t| self.r.champion_body(self.by, *t)?.c.dashes.iter().find_map(to_aim))
    }
    /// The casts of the last segment's length before `t`, and of what is looked ahead; by time.
    pub fn long_casts(&self, t: f64) -> Vec<&'a Cast> {
        let pieces = (0..=(SEGMENT_MS / BACK) as i32).rev().map(|k| t + AHEAD - (k * BACK as i32) as f64).filter(|t| *t >= 0.);
        pieces.flat_map(|t| self.r.casts(t, BACK)).filter(|c| c.by == self.by && c.slot < SLOT_OTHER).collect()
    }
    /// What the spells of `casts` did to champions around `t`, each hit with the cast it belongs to: the last one of that spell before it.
    fn struck(&self, casts: &[&'a Cast], t: f64) -> Vec<(&'a Cast, Hit)> {
        let (r, by) = (self.r, self.by);
        let end = (t + AHEAD).min(r.end() as f64 - 1.);
        let past = r.dealt(by, t - BACK as f64, t);
        // (what is not loaded yet is not there)
        // (and one who is out of sight now is not told by a ground that waits for him, though he comes into sight with the hit)
        let next = r.dealt(by, t, end).filter(|h| h.t as f64 > t && self.sees(h.to, t));
        let of = |n: &str| self.spell(n).map(|s| s.root.as_str()).filter(|r| !r.is_empty());
        past.chain(next)
            // (a hit out of sight tells nothing)
            .filter(|h| h.to < PLAYERS as Who && self.sees(h.to, h.t as f64))
            .filter_map(|h| {
                let root = of(h.spell.as_deref()?)?;
                let mine = || casts.iter().rev().filter(|c| c.t <= h.t && !c.stopped && of(&c.spell) == Some(root));
                // (what only goes on, or puts it out, has no ground of its own: then it was the one before)
                let lays = |c: &&&'a Cast| self.spell(&c.spell).is_some_and(|s| self.lays(&s.area, c));
                let c = mine()
                    .next()
                    .filter(lays)
                    .or_else(|| mine().find(|c| self.spell(&c.spell).is_some_and(|s| self.goes_on(&s.area, c))))
                    .or_else(|| mine().next())?;
                Some((*c, Hit { t: h.t as f64, who: h.to, at: r.place_of(h.to, h.t as f64)? }))
            })
            .collect()
    }
    /// Does the caster blink into the middle of his area as it lands? Then he carries it with him, from when he is there.
    fn blinks_to(&self, middle: At, lands: f64) -> Option<f64> {
        // (a jump is told at the first of his places after it, and they are a tenth of a second apart)
        let there = |j: f64| (-NEAR..=2. * NEAR).contains(&(j - lands)) && self.place(j).is_some_and(|p| far(p, middle) <= FEET as f64);
        // (one just after the border of two segments is only in the later one)
        [lands, lands + 2. * NEAR].iter().find_map(|t| {
            let began = (*t as Ms / SEGMENT_MS * SEGMENT_MS) as f64;
            self.r.champion_body(self.by, *t)?.c.jumps.iter().map(|j| began + *j as f64 * 100.).find(|j| there(*j))
        })
    }
    /// When a cast goes off.
    pub fn goes(&self, a: &Area, c: &Cast) -> f64 {
        c.t as f64 + if a.at_once { 0. } else { c.windup as f64 }
    }
    /// Whether he fell before a shot that the replay does not have should have left, as far as is known at `t`: then it never did. Of a fall that the others
    /// did not see they are told nothing.
    pub(crate) fn fell_before(&self, c: &Cast, root: &str, go: f64, t: f64) -> bool {
        let last = go.min(t);
        let fell = || self.r.champion_body(self.by, last).and_then(|b| b.fell(last as Ms)).is_some_and(|d| c.t <= d && f64::from(d) < go);
        let known = || self.view.is_none_or(|v| v == side(self.by)) || self.r.fell_seen(self.by, last as Ms);
        fell() && known() && self.launched(c, root).is_empty()
    }
    /// When he used the spell of `c` again while it still flew, from `go` until `ends`.
    fn sets_off(&self, c: &Cast, go: f64, ends: f64) -> Option<f64> {
        let root = self.spell(&c.spell).map(|s| s.root.as_str()).filter(|r| !r.is_empty())?;
        let again = |n: &&Cast| (go..ends).contains(&(n.t as f64)) && n.t > c.t && !n.stopped && self.spell(&n.spell).is_some_and(|s| s.root == root);
        self.casts(ends).filter(again).map(|n| n.t as f64).reduce(f64::min)
    }
    /// The missiles that leave when `c` goes off, with half their width.
    pub fn launched(&self, c: &Cast, root: &str) -> Vec<(&'a Projectile, f32)> {
        let go = c.t + c.windup as Ms;
        // (of a cast that is itself one of the missiles: no other one)
        let alone = self.spell(&c.spell).is_some_and(|s| s.area.flies && !s.root.is_empty() && !s.root.eq_ignore_ascii_case(&s.name));
        let flies = |p: &'a Projectile| {
            let s = self.spell(&p.spell).filter(|_| !alone || p.spell.eq_ignore_ascii_case(&c.spell))?;
            // (a missile that no ability owns, like Twisted Fate's cards: by its slot)
            let of = if s.root.is_empty() { p.slot == c.slot } else { s.root == root };
            let mine = p.by == self.by && c.t <= p.t + 20 && p.t <= go + IN_TIME && !root.is_empty() && of && s.area.flies;
            mine.then(|| (p, s.area.half.first().copied().unwrap_or(0.)))
        };
        let mut v: Vec<_> = self.r.shots(go as f64 + 45.).filter_map(|x| flies(x.shot)).collect();
        for x in self.r.shots(c.t as f64 + 45.).filter_map(|x| flies(x.shot)) {
            if !v.iter().any(|y| std::ptr::eq(x.0, y.0)) {
                v.push(x);
            }
        }
        if v.is_empty() {
            v.extend(self.later(c, root, go));
        }
        if v.len() > MANY {
            vec![]
        } else {
            v
        }
    }
    /// From where to where a shot of `c` will fly, as far as that is known before it leaves. The replay has where it really starts: for one who flashes or
    /// leaps until then that would tell of it. So long it starts where they stand now, turned to the same aim. None: as in the replay.
    fn not_yet(&self, c: &Cast, m: &Projectile, t: f64) -> Option<(At, At)> {
        let left = f64::from(m.t);
        // (what somebody else sends along leaves from where that one is, wherever the champion goes)
        if sent_along(m).is_some() {
            return None;
        }
        // (the replay has a new place only at its next step: whoever flashed just before stands there by then, where the shot starts)
        let begins = m.from.map(f64::from);
        let by_then = [left, left + f64::from(ovr_player::format::PLACE_MS)].into_iter().filter_map(|x| Some((x, self.place(x)?)));
        let (stands, there) = by_then.min_by(|a, b| far(a.1, begins).total_cmp(&far(b.1, begins)))?;
        let here = self.place(t)?;
        // (all the way: who flashes and leaps back at once ends up near; and from one moment to the next: a Flash late in a long windup is no further than
        // they could have walked by then)
        let far_off = |x: f64, p: At| far(here, p) > STEP + WALKS * (x - t);
        let sudden = |x: f64| self.place(x).is_some_and(|p| far_off(x, p) || self.place((x - GLANCE).max(t)).is_some_and(|q| far(p, q) > STEP));
        if t >= left || !(1..).map(|i| t + f64::from(i) * GLANCE).take_while(|x| *x < stands).chain([stands]).any(sudden) {
            return None;
        }
        let [from, to] = [m.from, m.to].map(|p| p.map(f64::from));
        let turn = |a: At, b: At| (b[0] - a[0]).atan2(b[1] - a[1]);
        let by = c.aim.map(|a| a.map(f64::from)).map_or(0., |a| turn(here, a) - turn(there, a));
        let turned = |v: At| [v[0] * by.cos() + v[1] * by.sin(), v[1] * by.cos() - v[0] * by.sin()];
        let begins = turned([0, 1].map(|i| from[i] - there[i]));
        let way = turned([0, 1].map(|i| to[i] - from[i]));
        let from = [0, 1].map(|i| here[i] + begins[i]);
        Some((from, [0, 1].map(|i| from[i] + way[i])))
    }
    /// Does another part of the spell throw a missile a while after its cast went off? For a circle without a windup, of which nothing else says when
    /// it lands.
    fn throws_later(&self, c: &Cast, root: &str) -> bool {
        let blank = |a: &Area| a.kind == Kind::Circle && a.speed.is_none() && a.flight.is_none() && a.delay.is_none();
        let flies = || self.spells().iter().any(|p| p.root == root && p.area.flies);
        c.windup == 0 && !root.is_empty() && self.spell(&c.spell).is_some_and(|s| blank(&s.area)) && flies()
    }
    /// For a line that flies: how long after its cast it leaves at the latest, in milliseconds, as the data says; the game may send it off sooner and
    /// from elsewhere (Smolder's R comes from behind him).
    fn waits_to_fly(&self, c: &Cast) -> Option<f64> {
        let a = &self.spell(&c.spell)?.area;
        a.delay.filter(|_| streaks(a)).map(|d| d as f64 * 1000. + IN_TIME as f64)
    }
    /// A flying line without a windup, of which another part is what flies (Locke's Q, Zoe's Q as she uses it again): when and from where is not known
    /// before it does.
    fn sends_later(&self, c: &Cast, root: &str) -> bool {
        let Some(a) = self.spell(&c.spell).map(|s| &s.area) else { return false };
        let flies = |p: &Spell| p.root == root && !p.name.eq_ignore_ascii_case(&c.spell) && p.area.flies && p.area.kind == Kind::Line;
        c.windup == 0 && !a.flies && a.delay.is_none() && streaks(a) && !root.is_empty() && self.spells().iter().any(flies)
    }
    /// That missile, and one that goes to where the spell was aimed. Not of one that throws out of sight.
    fn later(&self, c: &Cast, root: &str, go: Ms) -> Option<(&'a Projectile, f32)> {
        let waits = self.waits_to_fly(c);
        let line = self.sends_later(c, root);
        if waits.is_none() && !line && !self.throws_later(c, root) {
            return None;
        }
        let (aim, ends) = (c.aim?.map(f64::from), go as f64 + waits.unwrap_or(LATER as f64));
        let mine = |p: &'a Projectile| {
            let s = self.spell(&p.spell).filter(|s| s.root == root && s.area.flies)?;
            let there = || if line { s.area.kind == Kind::Line } else { far(p.to.map(f64::from), aim) < 30. };
            let mine = p.by == self.by && (waits.is_some() || there());
            mine.then(|| (p, s.area.half.first().copied().unwrap_or(0.)))
        };
        let first = self.r.shots_since(go as f64, ends).filter_map(mine).min_by_key(|x| x.0.t)?;
        // (after the next cast of the same it may be that one's)
        let again = self.casts(ends).any(|n| n.t > c.t && n.t <= first.0.t && self.spell(&n.spell).is_some_and(|x| x.root == root));
        // (one that flies in a line has its own rule for what is seen of it: another one made up beside it would be wrong for whoever sees it)
        (!again && (waits.is_some() || line || self.sees(self.by.into(), first.0.t as f64))).then_some(first)
    }
}

/// So long after its cast goes off, in milliseconds, a missile may leave that another part of the spell throws (Seraphine's Q: 252 to 280).
const LATER: Ms = 400;
/// A line that flies.
fn streaks(a: &Area) -> bool {
    a.kind == Kind::Line && a.speed.is_some()
}
/// Spells whose ground the others see where it is lit, though they do not see who cast it: for these the recorded games say so, for others nobody knows.
/// (Pantheon's R is seen too, but he comes down short of the aim, on the line from where he was: that would tell it.
/// Nor Lux' E: once in 22 the game did not show it where we see the light, and nobody knows why.)
const PLAIN: [&str; 4] = ["swainw", "sorakaq", "missfortunescattershot", "lilliae"];
/// Whether a cast flings something that lay there or was picked up: Syndra's W, pressed again.
fn flings(c: &Cast) -> bool {
    c.spell.eq_ignore_ascii_case("syndrawcast")
}
/// So many milliseconds after its cast that way begins at the latest, and so close to the aim it ends: one thing and never two in 2590 of 2626 throws in
/// the games with her; what else was knocked about there ended 47 units off or more. The first damage comes 0.09 s after its end (the middle of 786
/// throws; 0.02 to 0.17 for nine of ten).
const FLUNG: Ms = 300;
const FLUNG_BY: f64 = 10.;
/// Where only the speed says when it is there, the game may show it so many milliseconds later (48 to 91 with 550 of Lux' E).
const RECKONED: f64 = 100.;
/// So far around its middle, in units, all of it has to be lit; further if it is larger.
const AROUND: f64 = 250.;
/// A shot that comes down so close to the aim, in units, is of the area there.
const CLOSE_BY: f64 = 200.;
/// Milliseconds from one look to the one before, along the way of a shot of somebody out of sight.
const GLANCE: f64 = 25.;
/// A missile that leaves this long after its cast goes off, in milliseconds, leaves with it.
const IN_TIME: Ms = 60;
/// Nobody walks further than so many units a millisecond, and a little more for where the replay has them: who does flashes or leaps.
const WALKS: f64 = 0.8;
const STEP: f64 = 50.;
/// So long after its cast goes off, in milliseconds, a leap belongs to it.
const LEAPS: f64 = 300.;
/// So long before its cast is told may a leap have begun that stops at whom it meets.
const UNDER_WAY: f64 = 450.;
/// The two are not from the same tick always.
pub(crate) const LATE: f64 = 30.;
/// Does the data say how large it is?
pub(crate) fn has_shape(a: &Area) -> bool {
    match a.kind {
        Kind::Circle | Kind::Around => !a.radius.is_empty(),
        Kind::Line => !a.half.is_empty(),
        Kind::Wall => !a.half.is_empty() && !a.radius.is_empty(),
        Kind::Cone => a.angle.is_some() && !a.range.is_empty(),
        Kind::Dash => !a.half.is_empty() || !a.radius.is_empty(),
        Kind::Unknown | Kind::OnSelf | Kind::Target => false,
    }
}
/// What a leap hits: along its way, and where it comes down, with when that begins to show and when it hits; and when the leap begins and ends.
type Leapt = (Option<Ground>, Option<(Ground, f64, f64)>, f64, f64);
fn leapt(f: &Of, a: &Area, c: &Cast, rank: usize) -> Option<Leapt> {
    if a.kind != Kind::Dash || !has_shape(a) {
        return None;
    }
    let leaps = |early| f.leap(c, f.goes(a, c), early);
    // (some casts are told only when he is on his way)
    let on_its_way = || (a.course == Course::Struck).then(|| leaps(UNDER_WAY)).flatten();
    let Some((from, to, t0, t1)) = (if a.charged { f.rush(c) } else { leaps(LATE).or_else(on_its_way) }) else {
        // (somebody stood in his way at once: no leap, only what it did)
        let go = f.goes(a, c);
        let radius = ranked(&a.half, rank).into_iter().chain(ranked(&a.radius, rank)).reduce(f32::max).filter(|_| !a.charged)?;
        return f.proven(c, None, |t| f.place(t), radius, (go, go)).map(|(g, hit)| (None, Some((g, hit, hit)), go, go));
    };
    // (what leaps reaches as far ahead and back as to its sides)
    let way = ranked(&a.half, rank).map(|half| Ground::Lane { from: ahead(from, to, -half as f64), to: ahead(from, to, far(from, to) + half as f64), half });
    let end = ranked(&a.radius, rank).and_then(|radius| match a.course {
        Course::Struck => f.proven(c, way.as_ref(), |t| f.place(t), radius, (t0, t1)).map(|(g, hit)| (g, hit, hit)),
        _ => Some((Ground::Round { at: to, radius }, t0, t1)),
    });
    Some((way, end, t0, t1))
}

/// What strikes at one place first and then along the leap that follows: that way, and when it begins and ends.
fn follows(f: &Of, a: &Area, c: &Cast, rank: usize) -> Option<(Ground, f64, f64)> {
    let half = ranked(&a.half, rank).filter(|_| a.kind == Kind::Circle && a.course == Course::Comes)?;
    let (from, to, t0, t1) = f.rush(c)?;
    Some((Ground::Lane { from, to: ahead(from, to, far(from, to) + half as f64), half }, t0, t1))
}
/// All that a cast covers at `t`: more than one ground for what goes off from several places, or hits on its way too.
pub(crate) fn grounds(f: &Of, a: &Area, c: &Cast, rank: usize, t: f64, go: f64) -> Vec<Ground> {
    if a.course == Course::Walked {
        return f.trail(a, c, t);
    }
    match a.course {
        // (one hit, and not all that he strikes in that time)
        Course::Struck | Course::Strikes => {
            // (what flies on from the one he strikes reaches the others while it still flashes)
            let late = if a.kind == Kind::Cone { NEAR } else { FLASH };
            return f.blows(a, c, rank, t).into_iter().filter(|b| (-NEAR..=late).contains(&(t - b.2))).map(|b| b.0).collect();
        }
        Course::Comes if a.kind == Kind::Around => return f.comes(a, c).and_then(|x| f.below(a, x, rank, t)).into_iter().collect(),
        Course::Sent => {
            let lane = |(from, to, _): (At, At, f64)| Some(Ground::Lane { from, to, half: ranked(&a.half, rank)? });
            return f.sent(a, c, t).into_iter().filter_map(lane).collect();
        }
        Course::Fell => return f.fell(a, c, t).and_then(|(at, _)| Some(Ground::Round { at, radius: ranked(&a.radius, rank)? })).into_iter().collect(),
        _ => {}
    }
    if a.kind == Kind::Around && a.pet.is_some() {
        // (they may be somewhere else soon)
        let t = t.min(go + a.delay.unwrap_or(0.) as f64 * 1000.);
        return f.middles(a, c, t).into_iter().filter_map(|(at, radius)| Some(Ground::Round { at, radius: ranked(radius, rank)? })).collect();
    }
    let g = ground(f, a, c, rank, t, go);
    let bows = |b| match (&g, f.place(t.min(go))) {
        (Some(Ground::Round { at, .. }), Some(from)) => Some(bow(from, *at, b, a.half.first().copied().unwrap_or(0.))),
        _ => None,
    };
    let bow = a.bend.as_ref().and_then(bows);
    let beside = |by: &f32| match g {
        Some(Ground::Lane { from, to, half }) => Some(Ground::Lane { from, to: aside(from, to, *by as f64), half }),
        _ => None,
    };
    let fan: Vec<Ground> = a.fan.iter().filter_map(beside).collect();
    g.into_iter().chain(bow).chain(fan).collect()
}
/// Where the area of `c` lies at `t`; None: no area, or nothing says where. `go`: the time it goes off.
fn ground(f: &Of, a: &Area, c: &Cast, rank: usize, t: f64, go: f64) -> Option<Ground> {
    if matches!(a.course, Course::Carried | Course::Faced) {
        let t = t.min(f.over(a, c, go));
        let (at, began) = (f.place(t)?, f.place(go)?);
        let to = match (a.course, f.looks(t)) {
            (Course::Faced, Some(l)) => [at[0] + l.sin(), at[1] + l.cos()],
            _ => std::array::from_fn(|i| at[i] + c.aim.map_or(0., |p| p[i] as f64 - began[i])),
        };
        let range = ranked(&a.range, rank)?;
        return match a.kind {
            Kind::Line => Some(Ground::Lane { from: at, to: ahead(at, to, range as f64), half: ranked(&a.half, rank)? }),
            Kind::Cone => Some(Ground::Slice { at, radius: range, turn: (to[0] - at[0]).atan2(to[1] - at[1]) as f32, angle: a.angle?.to_radians() }),
            _ => None,
        };
    }
    // (a caster walks on after it went off, its area does not)
    let from = f.place(t.min(go))?;
    let aim = c.aim.map(|p| p.map(f64::from)).or_else(|| f.whom(c.target.filter(|x| *x != c.by as u32)?, t.min(go)));
    let range = ranked(&a.range, rank);
    let half = a.half.first().copied();
    match a.kind {
        Kind::Circle => {
            let radius = ranked(&a.radius, rank)?;
            // (the numbers of all ranks: which one holds is known only for R)
            let most = a.range.iter().fold(0f32, |a, b| a.max(*b)) as f64;
            let near = |p: At| if most > 0. && far(from, p) > most { ahead(from, p, most) } else { p };
            let beyond = |p: At| ahead(from, p, far(from, p).min(most) + a.ahead as f64);
            let at = aim.map_or(from, |p| if a.ahead > 0. { beyond(p) } else { near(p) });
            let lands = go + a.delay.unwrap_or(0.) as f64 * 1000.;
            // (one that hits once stays where it was, wherever he goes: only what lasts can go with him)
            let carried = t > lands && a.lasts.is_some() && a.speed.is_none() && a.flight.is_none() && f.blinks_to(at, lands).is_some_and(|there| t >= there);
            let at = if carried { f.place(t)? } else { at };
            Some(Ground::Round { at, radius })
        }
        Kind::Around => {
            let me = f.place(if a.at_once { f.settled(go, t) } else { t })?;
            let at = f.looks(t).filter(|_| a.ahead > 0.).map_or(me, |l| [me[0] + l.sin() * a.ahead as f64, me[1] + l.cos() * a.ahead as f64]);
            Some(Ground::Round { at, radius: ranked(&a.radius, rank)? })
        }
        Kind::Line => {
            let to = aim?;
            let from = match range.filter(|_| a.course == Course::Both) {
                Some(r) => ahead(from, to, -r as f64),
                // (something of his casts it)
                None if a.pet.is_some() => f.stood(a, c)?,
                None => from,
            };
            let long = |r: f32| ahead(from, to, if a.course == Course::Both { 2. * r } else { r } as f64);
            // (one that begins behind him)
            let back = if a.ahead < 0. { ahead(from, to, a.ahead as f64) } else { from };
            Some(Ground::Lane { from: back, to: range.map_or(to, long), half: ranked(&a.half, rank)? })
        }
        Kind::Cone => {
            let to = aim?;
            // (some open at whom or where it is aimed, away from the caster)
            let at = a.radius.first().map_or(from, |by| ahead(from, to, far(from, to) + *by as f64));
            Some(Ground::Slice { at, radius: range?, turn: (to[0] - from[0]).atan2(to[1] - from[1]) as f32, angle: a.angle?.to_radians() })
        }
        Kind::Wall => {
            let (at, long) = (aim?, ranked(&a.radius, rank)? as f64);
            let l = far(from, at).max(1e-3);
            let n = [(at[1] - from[1]) / l * long, -(at[0] - from[0]) / l * long];
            Some(Ground::Lane { from: [at[0] - n[0], at[1] - n[1]], to: [at[0] + n[0], at[1] + n[1]], half: half? })
        }
        Kind::Unknown | Kind::OnSelf | Kind::Target | Kind::Dash => None,
    }
}

/// A shot that is not among the replay's projectiles: as fast as the data says, from the caster through the aim to its range.
#[derive(Clone, Copy, Debug)]
pub struct Flight<'a> {
    pub go: f64,
    pub from: At,
    pub to: At,
    pub half: f32,
    pub area: &'a Area,
    /// When he set it off on its way, by using the spell again.
    pub set_off: Option<f64>,
}
/// Where one that goes from `from` through `to` leaves the map.
fn to_the_edge(from: At, to: At) -> At {
    let way = |i: usize| {
        let d = to[i] - from[i];
        // (one that begins outside has left it at once)
        (d != 0.).then(|| ((if d > 0. { ovr_player::MAP_MAX } else { ovr_player::MAP_MIN } - from[i]) / d).max(0.))
    };
    let k = [way(0), way(1)].into_iter().flatten().reduce(f64::min).unwrap_or(0.);
    [0, 1].map(|i| from[i] + k * (to[i] - from[i]))
}
/// Whether a cast flies across the map: an R of which the data says that it flies and hits, and no range. (Of others that only means that the range is
/// not known: Pyke's stab, Briar's E.)
pub(crate) fn far_flying(a: &Area, slot: u8) -> bool {
    slot == 3 && a.flies && a.kind == Kind::Line && a.speed.is_some() && a.range.is_empty() && !a.half.is_empty() && !a.charged
}
/// `to` turned around `from`, by radians to the right.
fn aside(from: At, to: At, by: f64) -> At {
    let ((s, c), d) = (by.sin_cos(), [to[0] - from[0], to[1] - from[1]]);
    [from[0] + d[0] * c + d[1] * s, from[1] + d[1] * c - d[0] * s]
}
/// So far off, in milliseconds, may a hit be from when the shot is there: places are known ten times a second.
pub(crate) const NEAR: f64 = 100.;
/// Half as wide as a champion, and as anything else.
pub(crate) fn wide(who: Who) -> f64 {
    if who < 10 {
        65.
    } else {
        48.
    }
}
impl Flight<'_> {
    /// When it has come `long` units far.
    pub fn when(&self, long: f64) -> f64 {
        self.go + self.area.takes(long.max(0.) as f32).unwrap_or(0.) as f64 * 1000.
    }
    pub fn ends(&self) -> f64 {
        self.when(far(self.from, self.to))
    }
    /// How far along its way somebody at `p` is touched by it, and passed; None: it goes by.
    pub fn meets(&self, p: At, body: f64) -> Option<(f64, f64)> {
        let l = far(self.from, self.to).max(1e-3);
        let (e, d) = ([(self.to[0] - self.from[0]) / l, (self.to[1] - self.from[1]) / l], [p[0] - self.from[0], p[1] - self.from[1]]);
        let (along, aside, reach) = (d[0] * e[0] + d[1] * e[1], (d[0] * e[1] - d[1] * e[0]).abs(), self.half as f64 + body);
        let long = (reach * reach - aside * aside).sqrt();
        // (NaN: too far aside)
        (long >= 0. && along + long >= 0. && along - long <= l).then_some((along - long, along))
    }
    /// How much too late (more than 0) or too early the shot is for a hit at `t`; 0: just there.
    pub fn off(&self, t: f64, p: At, body: f64) -> Option<f64> {
        let (a, b) = self.meets(p, body)?;
        Some((self.when(a) - t).max(0.) + (self.when(b) - t).min(0.))
    }
}
fn flight<'a>(f: &Of, a: &'a Area, c: &Cast, rank: usize) -> Option<Flight<'a>> {
    let speed = a.speed.filter(|_| a.kind == Kind::Line)?;
    let go = f.goes(a, c) + a.delay.unwrap_or(0.) as f64 * 1000.;
    let Ground::Lane { from, to, half } = ground(f, a, c, rank, go, go)? else { return None };
    // no range: it flies on, an R to the edge of the map
    let on = || ahead(from, to, a.gains.map_or(speed, |g| g.1.max(speed)) as f64 * FLOWN_MS as f64 / 1000.);
    let to = match (far_flying(a, c.slot), a.range.is_empty()) {
        // (Briar's goes 12000 and no further, which is what these seconds are at its speed)
        (true, _) if c.spell.eq_ignore_ascii_case("briarr") => [on(), to_the_edge(from, to)].into_iter().min_by(|a, b| far(from, *a).total_cmp(&far(from, *b)))?,
        (true, _) => to_the_edge(from, to),
        (_, true) => on(),
        _ => to,
    };
    let x = Flight { go, from, to, half, area: a, set_off: None };
    let bursts = !a.radius.is_empty() && matches!(a.stops, Stops::Unknown | Stops::Never);
    Some(Flight { set_off: if bursts { f.sets_off(c, go, x.ends()) } else { None }, ..x })
}
/// Shots that others send along with one of the champion's own, which the replay does not have: (what the replay has, the champion's own).
const ALONG: [(&str, &str); 1] = [("luluqmissiletwo", "luluqmissile")];
/// The name of the champion's own shot that this one is sent along with.
fn sent_along(m: &Projectile) -> Option<&'static str> {
    ALONG.iter().find(|a| m.spell.eq_ignore_ascii_case(a.0)).map(|a| a.1)
}
/// The champion's own shot next to `shots`, what the replay has of `c`, and its name. None: it is among them, or comes from the same place as one of them:
/// then the two are one. Before it leaves that goes by where the champion stands at `t`: a Flash until then would tell of itself.
pub(crate) fn own<'a>(f: &Of, a: &'a Area, c: &Cast, rank: usize, shots: &[(&Projectile, f32)], t: f64) -> Option<(Flight<'a>, &'static str)> {
    let own = sent_along(shots.first()?.0).filter(|n| shots.iter().all(|x| sent_along(x.0) == Some(n)))?;
    let x = flight(f, a, c, rank)?;
    let from = if t < x.go { f.place(t)? } else { x.from };
    shots.iter().all(|s| far(s.0.from.map(f64::from), from) > x.half as f64).then_some((x, own))
}
/// What a shot does to the one it stops at instead of hurting them: (its spell, what is on them from then on).
const MARKS: [(&str, &str); 1] = [("briarr", "briarrvictim")];
/// The hit that ended a shot, if it was before `t`: when, and how far along its way.
fn stopped(f: &Of, x: &Flight, of: &Spell, t: f64) -> Option<(f64, f64)> {
    if let Some((_, mark)) = MARKS.iter().find(|m| of.name.eq_ignore_ascii_case(m.0)) {
        // (only if the team saw whom it met, or that it is gone would tell of them)
        let began = |h: u8| f.r.lasted(None, h, t.max(0.) as Ms, FLOWN_MS).into_iter().find(|l| l.0.name == *mark && l.0.by == Some(f.by.into())).map(|l| (h, f64::from(l.0.since)));
        let met = (0..PLAYERS as u8).filter_map(began).find(|(h, at)| (x.go..=t).contains(at) && f.sees((*h).into(), *at));
        if let Some((_, at)) = met {
            return Some((at, x.area.flown(((at - x.go) / 1000.) as f32)? as f64));
        }
    }
    let units = match x.area.stops {
        Stops::AtFirst => true,
        Stops::AtChampion => false,
        Stops::Unknown | Stops::Never => {
            let at = x.set_off.filter(|e| *e <= t)?;
            return Some((at, x.area.flown(((at - x.go) / 1000.) as f32)? as f64));
        }
    };
    f.r.dealt(f.by, x.go, t).find_map(|h| {
        // (what hit something else than a champion has no name)
        let mine =
            h.spell.as_ref().map_or(units, |n| n.eq_ignore_ascii_case(&of.name) || (!of.root.is_empty() && f.spell(n).is_some_and(|s| s.root == of.root)));
        let (at, body) = (h.t as f64, wide(h.to));
        let way = x.area.flown(((at - x.go) / 1000.) as f32)? as f64;
        if mine && !f.sees(h.to, at) {
            // (that it is gone is seen where they see the ground, but not at whom; `Of::met` is stricter on purpose, see there. Elsewhere it flies on for them,
            // until they would see it and it is not there: as `fly_on` has it)
            let flown = |t: f64| x.area.flown(((t - x.go) / 1000.) as f32).map(f64::from);
            let lit = |t: &f64| f.view.is_none_or(|v| v == side(f.by)) || flown(*t).is_some_and(|w| (f.lit)(*t, ahead(x.from, x.to, w)));
            let looks = ((at / GLANCE) as usize + 1..).map(|i| i as f64 * GLANCE).take_while(|s| *s <= t);
            // (over ground they see it would have met somebody they see: a hit without a name on somebody else is of something else)
            if h.spell.is_none() && f.view.is_some_and(|v| v != side(f.by)) && lit(&at) {
                return None;
            }
            let gone = if lit(&at) { at } else { looks.into_iter().find(lit)? - 1. };
            return flown(gone).filter(|w| *w <= far(x.from, x.to)).map(|w| (gone, w));
        }
        let p = f.r.place_of(h.to, at).filter(|_| mine)?;
        let close = x.off(at, p, body).is_some_and(|o| o.abs() <= NEAR);
        let (touched, passed) = x.meets(p, body)?;
        close.then_some((at, way.clamp(touched.max(0.), passed.max(0.))))
    })
}
/// The ground of a shot until `t`: its way, and where it burst.
fn flown(f: &Of, x: &Flight, of: &Spell, rank: usize, t: f64) -> Vec<Ground> {
    // (its damage may be told a tick before the cast that set it off)
    let t = x.set_off.filter(|e| t + LATE >= *e).map_or(t, |e| e.max(t));
    let end = stopped(f, x, of, t).map(|e| ahead(x.from, x.to, e.1));
    let burst = end.map(|at| Ground::Round { at, radius: ranked(&x.area.radius, rank).unwrap_or(x.half.max(FEET)) });
    burst.into_iter().chain([Ground::Lane { from: x.from, to: end.unwrap_or(x.to), half: x.half }]).collect()
}
/// What the missile `x` of `c` hits where it ends, and when.
fn bursts(f: &Of, a: &Area, c: &Cast, x: &Projectile, rank: usize) -> Option<(Vec<Ground>, f64)> {
    let (at, radius) = (burst_at(x), ranked(f.bursts(a, x), rank)?);
    let end = x.end.map_or(f.goes(a, c), f64::from);
    if a.course == Course::Struck {
        f.proven(c, None, |_| Some(at), radius, (end, end)).map(|(g, hit)| (vec![g], hit))
    } else if a.course == Course::Both {
        // a cross: along its way and across it
        let (from, half) = (x.from.map(f64::from), ranked(&a.half, rank)?);
        let arms = |to: At| Ground::Lane { from: ahead(at, to, -radius as f64), to: ahead(at, to, radius as f64), half };
        let on = ahead(from, at, far(from, at) + 1.);
        Some((vec![arms(on), arms(aside(at, on, std::f64::consts::FRAC_PI_2))], end))
    } else {
        Some((vec![Ground::Round { at, radius }], end))
    }
}
/// When the area `g` of `c` hits, and whether something flies there that is not among the replay's projectiles.
fn lands(f: &Of, a: &Area, c: &Cast, g: &Ground, shots: &[(&Projectile, f32)], go: f64) -> (f64, bool) {
    if let Some(there) = f.flung(c) {
        return (there, false);
    }
    let (mut hits, mut flies) = (go, false);
    if let (Ground::Round { at, .. }, Kind::Circle, Some(from)) = (g, a.kind, f.place(go)) {
        // (when one arrives that sets out where they see nothing, like Orianna's ball, would tell from how far away)
        let known = |m: &Projectile| f.comes_from(m, m.t.into()).is_some();
        let lands = shots.iter().filter(|s| far(s.0.to.map(f64::from), *at) < 200. && known(s.0)).filter_map(|s| s.0.end).max();
        hits = match (lands, a.speed, a.flight) {
            (Some(e), ..) => go.max(e as f64),
            (_, Some(_), _) => go + a.takes(far(from, *at) as f32).unwrap_or(0.) as f64 * 1000.,
            (.., Some(s)) => go + s as f64 * 1000.,
            _ => go,
        };
        // (who leaps there himself throws nothing)
        flies = lands.is_none() && hits > go && a.course != Course::Comes;
    }
    (hits + a.delay.unwrap_or(0.) as f64 * 1000., flies)
}

/// When a spell that stays was used again before its end, if it was before `t`.
fn burst(f: &Of, c: &Cast, t: f64) -> Option<f64> {
    let s = f.spell(&c.spell).filter(|s| !s.root.is_empty())?;
    let ends = f.goes(&s.area, c) + s.area.lasts? as f64 * 1000.;
    let again = f.casts(t).filter(|n| n.t > c.t && (n.t as f64) < ends && !n.stopped && f.spell(&n.spell).is_some_and(|x| x.root == s.root));
    again.map(|n| n.t as f64).reduce(f64::min)
}
/// When what `c` lays down at `hits` is set off by a second press before `t`. Pressed while it still flies it bursts as it arrives, if a second press
/// can mean nothing else (Lux' E: 81 of 220 that hurt a champion).
fn set_off(f: &Of, c: &Cast, t: f64, hits: f64) -> Option<f64> {
    burst(f, c, t).filter(|b| *b > hits || toggles(f, c)).map(|b| b.max(hits))
}
/// Whether using the spell of `c` again only ends it.
fn toggles(f: &Of, c: &Cast) -> bool {
    f.spell(&c.spell).is_some_and(|s| f.spells().iter().any(|x| x.root == s.root && x.name.ends_with("toggle")))
}

/// Yasuo's Q pressed while his E runs is a spin and no thrust. By name, as a pack without its size (`spin` in cook's scripts.txt) has to leave out
/// the lane and the shot all the same.
const SPUN: [&str; 3] = ["yasuoq1wrapper", "yasuoq2wrapper", "yasuoq3wrapper"];
/// When the dash ends in which `c` was pressed, if that makes it a spin.
fn spins(f: &Of, c: &Cast) -> Option<f64> {
    SPUN.iter().any(|n| c.spell.eq_ignore_ascii_case(n)).then_some(())?;
    in_dash(f.r, c)
}
/// When the dash ends that runs as `c` is pressed.
pub(crate) fn in_dash(r: &Replay, c: &Cast) -> Option<f64> {
    let on = |d: &&(Ms, Ms, bool)| !d.2 && d.0 <= c.t && c.t < d.1;
    // (one over the border of two segments may be only in the later one)
    [c.t as f64, c.t as f64 + LEAPS].iter().find_map(|t| r.champion_body(c.by, *t)?.c.dashes.iter().find(on).map(|d| d.1 as f64))
}
pub(crate) fn spun(f: &Of, c: &Cast) -> bool {
    spins(f, c).is_some()
}

fn cast(f: &Of, c: &Cast, came: &Came, t: f64, rank: usize, o: &Options, p: &mut Paint) {
    if let Some(ends) = spins(f, c) {
        // it goes with him, and hits as he comes to a stand
        let radius = f.spell(&format!("{}#spin", c.spell)).and_then(|s| ranked(&s.area.radius, rank));
        if let (Some(radius), Some(at)) = (radius, f.place(t).filter(|_| f.sees(f.by.into(), t))) {
            p.whole(&Ground::Round { at, radius }, t, c.t as f64, ends, 0.);
        }
        return;
    }
    let start = c.t as f64;
    if c.stopped && t >= c.until.map_or(start + c.windup as f64, f64::from) {
        return;
    }
    let spell = f.spell(&c.spell);
    let nothing = Area::default();
    let a = spell.map_or(&nothing, |s| f.form(s, c));
    // what is held goes off when it is let go
    let let_go = if a.charged { f.let_go(a, c, t) } else { None };
    let (go, held) = (let_go.unwrap_or(f.goes(a, c)), a.charged && let_go.is_none());
    // (what he throws counts from when it lies there)
    let lay = f.thrown(a, c, t).map(|x| x.0.u.born as f64).or_else(|| f.fell(a, c, t).map(|x| x.1));
    let (start, go) = lay.map_or((start, go), |b| (b, b));
    let target = c.target.filter(|x| *x != c.by as u32);
    // what stays ends when the spell is used again
    let until = |hits: f64| {
        let ends = if matches!(a.course, Course::Carried | Course::Faced) { f.over(a, c, go) } else { a.lasts.map_or(0., |l| hits + l as f64 * 1000.) };
        ends.min(came.again.map_or(f64::MAX, f64::from))
    };

    let mut shots = spell.map_or(vec![], |s| f.launched(c, &s.root));
    // (that one leaves later and from elsewhere is not known before it does)
    let all = shots.len();
    shots.retain(|x| a.kind != Kind::Line || x.0.t <= c.t + c.windup as Ms + IN_TIME || x.0.t as f64 <= t);
    let flies = a.kind == Kind::Line && shots.iter().any(|s| s.1 > 0.);
    if shots.len() < all && t >= go + a.delay.map_or(0., |d| d as f64 * 1000.) {
        if let Some(at) = f.place(t) {
            p.feet(at, FEET, 0.6 * fades(t - start, RING));
        }
        return;
    }
    let flight = flight(f, a, c, rank);
    if let Some(s) = spell.filter(|_| flight.is_some() || a.flies && came.struck.is_empty()) {
        if f.fell_before(c, &s.root, flight.map_or(go, |x| x.go), t) {
            return;
        }
    }
    // the hits in its area; the others are shown on whom they hit, and so are those in an area that is only a line
    let stands = !held && !flies && flight.is_none();
    // (somebody in the bow is hit while it flies by, and not when it lands)
    let within = |h: &Hit| {
        // (it flashes with the blow: who is hurt later has a ring as well)
        if a.course == Course::Struck && !f.blows(a, c, rank, h.t).iter().any(|b| (b.2 - h.t).abs() <= NEAR) {
            return false;
        }
        let mut of = grounds(f, a, c, rank, h.t, go);
        of.extend(follows(f, a, c, rank).filter(|x| (x.1 - LATE..=x.2 + NEAR).contains(&h.t)).map(|x| x.0));
        of.retain(|g| !anywhere(g));
        of.iter().take(if a.bend.is_some() { 1 } else { of.len() }).any(|g| g.outside(h.at) <= wide(h.who))
    };
    let (inside, outside): (Vec<Hit>, Vec<Hit>) = came.struck.iter().partition(|h| stands && within(h));
    let only_a_line = |h: &Hit| grounds(f, a, c, rank, h.t, go).iter().any(fills_the_view);
    let marked: Vec<Hit> = if !p.bare && inside.iter().any(only_a_line) { came.struck.clone() } else { outside.clone() };
    for (i, h) in marked.iter().enumerate().filter(|h| h.1.t <= t) {
        let last = !marked[i + 1..].iter().any(|x| x.who == h.who && x.t <= t);
        if let Some(at) = f.r.place_of(h.who, t).filter(|_| last && f.sees(h.who, t)) {
            p.hit(at, 0.75 * fades(t - h.t, FLASH));
        }
    }
    p.faint = a.lasts.is_some() || inside.iter().any(|h| h.t <= t);
    // the damage itself, where it says when
    let real = |v: &[Hit], hits: f64| v.iter().map(|h| h.t).filter(|x| (x - hits).abs() <= NEAR).min_by(|a, b| (a - hits).abs().total_cmp(&(b - hits).abs()));

    let leaps = leapt(f, a, c, rank);
    if let Some((lane, let_go)) = f.holds(a, c, rank).filter(|_| held) {
        if t < let_go {
            // (it fills as if it were held to the end: when it is let go is not known before)
            p.edge(&lane, 0.55);
            p.fill(&lane, ((t - start) / (c.total as f64).max(1.)).min(1.) as f32, 0.16);
        } else {
            p.whole(&lane, t, start, let_go, 0.);
        }
        return;
    }
    if held && leaps.as_ref().is_none_or(|l| t < l.2) {
        // when the key is let go is not in the replay's casts: only that it began
        if let Some(at) = f.place(t) {
            p.feet(at, FEET, 0.6 * fades(t - start, RING));
        }
        return;
    }
    if let Some((way, end, t0, t1)) = leaps {
        if let Some(way) = way.filter(|_| t >= t0) {
            // (what he leaves behind stays)
            p.whole(&way, t, t0, t1, a.lasts.map_or(0., |l| t1 + l as f64 * 1000.));
        }
        if let Some((end, from, hits)) = end.filter(|x| t >= x.1) {
            p.whole(&end, t, from, hits, 0.);
        }
        return;
    }
    if a.course == Course::Walked && f.lays(a, c) {
        let last = inside.iter().map(|h| h.t).rfind(|x| *x <= t);
        f.trail(a, c, t).iter().for_each(|g| p.whole(g, t, start, last.unwrap_or(-FLASH), f64::MAX));
        return;
    }
    let follows = follows(f, a, c, rank);
    if let Some((way, t0, t1)) = follows.as_ref().filter(|x| t >= x.1) {
        // (it flashes with each of its hits)
        let mut hurt = came.struck.iter().map(|h| h.t).filter(|h| (t0 - LATE..=t1 + NEAR).contains(h));
        let hits = hurt.clone().rfind(|h| *h <= t).or_else(|| hurt.next()).unwrap_or(*t1);
        p.whole(way, t, *t0, hits, 0.);
        return;
    }
    if let Some((x, g)) = f.comes(a, c).and_then(|x| Some((x, f.below(a, x, rank, t.min(x.2 + HANGS))?))) {
        // (how long he hangs in the air is not always the same: it is over as somebody is hurt)
        let hits = came.struck.iter().map(|h| h.t).find(|h| a.delay.is_some() && (h - x.2).abs() <= HANGS).unwrap_or(x.2);
        let g = if t > hits { f.below(a, x, rank, hits).unwrap_or(g) } else { g };
        p.whole(&g, t, x.0, hits, 0.);
        return;
    }
    if a.course == Course::Sent {
        let half = ranked(&a.half, rank).unwrap_or(0.);
        f.sent(a, c, t).into_iter().for_each(|(from, to, there)| p.whole(&Ground::Lane { from, to, half }, t, start, there, 0.));
        return;
    }
    if flies {
        for (x, half) in shots.iter().filter(|s| s.1 > 0.) {
            let Some((_, from)) = f.comes_from(x, t) else { continue };
            let (from, to) = f.not_yet(c, x, t).filter(|_| from == x.from.map(f64::from)).unwrap_or((from, x.to.map(f64::from)));
            let g = Ground::Lane { from, to, half: *half };
            if t < go {
                p.whole(&g, t, start, go, 0.);
            } else if t < until(go) {
                p.whole(&g, t, start, go, until(go));
            }
            // it bursts where it ends
            if let Some((burst, hits)) = bursts(f, a, c, x, rank).filter(|b| t >= b.1) {
                burst.iter().for_each(|g| p.whole(g, t, start, hits, 0.));
            }
        }
        if let Some((x, _)) = own(f, a, c, rank, &shots, t) {
            if t < go {
                grounds(f, a, c, rank, t, go).iter().for_each(|g| p.whole(g, t, start, go, 0.));
            } else {
                flies_on(f, a, spell, &x, (start, until(x.go)), rank, t, o, p);
            }
        }
        return;
    }
    if let Some(x) = flight.filter(|x| t >= x.go) {
        flies_on(f, a, spell, &x, (start, until(x.go)), rank, t, o, p);
        return;
    }
    let struck = matches!(a.course, Course::Struck | Course::Strikes);
    if struck {
        f.blows(a, c, rank, t).iter().for_each(|(g, up, hit)| p.whole(g, t, *up, *hit, 0.));
    }
    let mut all = if struck { vec![] } else { grounds(f, a, c, rank, t, go) };
    all.retain(|g| !anywhere(g));
    if let Some(g) = all.first() {
        let (hits, flies) = lands(f, a, c, g, &shots, go);
        let hits = real(&inside, hits).unwrap_or(hits);
        // (one that came sooner: then that was it)
        let hits = inside.first().map_or(hits, |h| h.t.min(hits));
        let there = hits - a.delay.unwrap_or(0.) as f64 * 1000.;
        if let (Ground::Round { at, .. }, Some(from), true) = (g, f.place(go), flies && (go..there).contains(&t)) {
            p.bolt(o, from, *at, (t - go) / (there - go), 22., &|p| f.hides(p, far(from, *at) / (there - go), t));
        }
        if let Some(bow) = all.get(1).filter(|_| a.bend.is_some()) {
            p.whole(bow, t, start, go, there);
        }
        let all = if a.bend.is_some() { &all[..1] } else { &all[..] };
        // used again while it lies there: that sets it off
        if let Some(b) = set_off(f, c, t, hits) {
            all.iter().for_each(|g| p.whole(g, t, start, b, 0.));
            return;
        }
        let last = inside.iter().map(|h| h.t).rfind(|x| *x <= t);
        let next = inside.iter().map(|h| h.t).find(|x| *x > t).filter(|_| t >= hits);
        if last.is_none() && next.is_some_and(|x| x - hits <= AHEAD - FLASH) {
            // it is there, and its first damage comes later
            all.iter().for_each(|g| p.stays(g, 1.));
            return;
        }
        let ends = until(hits).max(next.map_or(0., |x| x + FLASH));
        all.iter().for_each(|g| p.whole(g, t, start, last.map_or(hits, |x| x.max(hits)), ends));
        return;
    }
    let (Some(me), Some(from)) = (f.place(t), f.place(go)) else { return };
    // (around whom it hits: that can be himself)
    let them = target.or(c.target.filter(|_| a.kind == Kind::Target && !a.radius.is_empty()));
    let them = them.filter(|x| f.sees(*x, t)).and_then(|x| f.r.place_of(x, t)).filter(|_| a.kind != Kind::OnSelf);
    let Some(to) = them else {
        // no area: that something was cast, and which
        let k = if t < go { 0.6 } else { 0.6 * fades(t - go, RING) };
        p.feet(me, FEET * if t < go { 1. } else { 1.35 - 0.35 * fades(t - go, RING) }, k);
        return;
    };
    let flown = a.takes(far(from, to) as f32).filter(|_| shots.is_empty()).map(|s| s as f64 * 1000.);
    let hits = a.delay.unwrap_or(0.) as f64 * 1000. + shots.iter().filter_map(|s| s.0.end).max().map_or(go + flown.unwrap_or(0.), f64::from);
    let on_target: Vec<Hit> = outside.iter().filter(|h| Some(h.who) == target).copied().collect();
    let told = real(&on_target, hits);
    let hits = told.unwrap_or(hits);
    // (that it took hold of them is seen at once, also where its first damage comes later: Malzahar's R)
    if flown.is_none() && shots.is_empty() && t >= go {
        p.line(me, to, 10., 0.45 * fades(t - go, FLASH));
        if t < hits {
            p.feet(to, FEET, 0.45 * fades(t - go, RING));
        }
    }
    if t < go {
        p.feet(to, FEET, 0.45);
    } else if t < hits {
        if flown.is_some() {
            p.bolt(o, from, to, (t - go) / (hits - go), 22., &|p| f.hides(p, far(from, to) / (hits - go), t));
        }
    } else {
        let k = fades(t - hits, FLASH);
        if told.is_none() {
            p.hit(to, 0.75 * k);
        }
        if let Some(radius) = ranked(&a.radius, rank) {
            p.whole(&Ground::Round { at: to, radius }, t, start, hits, 0.);
        }
    }
}

/// From where to where a missile flies, and how much of its way it has at `t`, 0-1.
pub(crate) fn way(a: Option<&Area>, m: &Projectile, t: f64) -> (At, At, f64) {
    let (from, to) = (m.from.map(f64::from), m.to.map(f64::from));
    let long = far(from, to).max(1.);
    let took = m.end.map(|e| (e as f64 - m.t as f64) / 1000.);
    // (one that arrives has the speed that takes it there; of others the replay has the speed they start with)
    let whole = took.filter(|s| (m.speed as f64 * s / long - 1.).abs() < 0.02);
    let s = (t - m.t as f64) / 1000.;
    let gains = a.filter(|a| a.gains.is_some());
    let flown = |s: f64| gains.and_then(|a| a.flown(s as f32)).map_or(m.speed as f64 * s, f64::from);
    let k = match whole.filter(|w| *w > 0.) {
        Some(w) if gains.is_some() => flown(s) / flown(w).max(1.),
        Some(w) => s / w,
        None => flown(s) / long,
    };
    (from, to, k.clamp(0., 1.))
}
/// Where a missile ends: on its way, if it is gone sooner than it can be there.
pub(crate) fn burst_at(m: &Projectile) -> At {
    let (from, to, k) = m.end.map_or_else(|| way(None, m, f64::MAX), |e| way(None, m, e as f64));
    ahead(from, to, far(from, to) * k)
}
/// A shot that the replay does not have, from when it leaves on. `ends`: since when it is announced, and until when its lane stays.
#[allow(clippy::too_many_arguments)]
fn flies_on(f: &Of, a: &Area, spell: Option<&Spell>, x: &Flight, (start, ends): (f64, f64), rank: usize, t: f64, o: &Options, p: &mut Paint) {
    let (long, end) = (far(x.from, x.to), spell.and_then(|s| stopped(f, x, s, t)));
    // (one that left out of sight only from where it came over ground they see)
    let Some((_, seen)) = f.flight_from(x, end.map(|e| e.0), t) else { return };
    if let Some((at, way)) = end {
        // it bursts where it ended
        let radius = ranked(&a.radius, rank).unwrap_or(x.half.max(FEET));
        p.whole(&Ground::Round { at: ahead(x.from, x.to, way), radius }, t, start, at, 0.);
    } else if t < x.ends() {
        let (fast, listed) = (long / (x.ends() - x.go).max(1.), p.bare);
        let (gone, flown) = (far(x.from, seen), a.flown(((t - x.go) / 1000.) as f32).unwrap_or(0.) as f64);
        p.edge(&Ground::Lane { from: seen, to: x.to, half: x.half }, 0.45);
        p.flying(o, seen, x.to, x.half, (flown - gone) / (long - gone).max(1.), &|at| if listed { 0. } else { f.hides(at, fast, t) });
    }
    if t < ends {
        let to = end.map_or(x.to, |e| ahead(x.from, x.to, e.1));
        p.whole(&Ground::Lane { from: seen, to, half: x.half }, t, start, x.go, ends);
    }
}
/// When the drawn shot of a cast ends at somebody it hits, if it does.
pub fn ended<'a>(r: &'a Replay, o: &Options<'a>, c: &Cast) -> Option<f64> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(c.by as usize)?.champion.to_lowercase()), by: c.by, view: o.view, lit: o.lit };
    let Shown::Flies(x) = shown(r, o, c)? else { return None };
    // (what is asked for has to be in one piece of the file)
    let mut t = x.go;
    while t < x.ends() + NEAR {
        t += 1000.;
        if let Some(e) = stopped(&f, &x, f.spell(&c.spell)?, t) {
            return Some(e.0);
        }
    }
    None
}
/// Where a missile is drawn at `t`, to check it with hits.
pub fn missile_at(r: &Replay, o: &Options, m: &Projectile, t: f64) -> Option<At> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(m.by as usize)?.champion.to_lowercase()), by: m.by, view: o.view, lit: o.lit };
    let a = f.spell(&m.spell).map(|s| &s.area);
    let (from, to, k) = f.way(m, t);
    Some(a.and_then(|a| a.bend.as_ref()).map_or_else(|| ahead(from, to, far(from, to) * k), |b| on_bow(from, to, b, k)))
}

/// Whether it is no shot but what then ties two together: its record goes from body to body, and the replay lets it fly on past whom it holds.
pub(crate) fn chain(m: &Projectile) -> bool {
    m.spell.eq_ignore_ascii_case(CHAIN)
}
pub(crate) const CHAIN: &str = "threshqpullmissile";
/// A missile that flies straight on and hits what is in its way; None for all others. The spell it belongs to has to be a line too: others
/// leave a smoke, a blade or a splash behind that only looks like one.
pub fn straight(r: &Replay, timings: &ovr_scene::Timings, m: &Projectile) -> Option<Straight> {
    let (half, area) = line_of(r, timings, m)?;
    // (where nobody knows when it ended, it may be gone already)
    m.end?;
    // (not the replay's speed: of one that arrives that is what took it there, which nobody knows before)
    let speed = area.speed.filter(|v| *v > 0.)?.into();
    Some(Straight { half: half as f64, speed, gains: area.gains.map(|g| (g.0 as f64, g.1 as f64)) })
}
/// The areas of a champion they do not see, where they see the ground.
fn lies(f: &Of, t: f64, o: &Options, s: &mut Stage) {
    for c in f.long_casts(t) {
        let Some((radius, there, x)) = f.lain(c, t) else { continue };
        let edge = if c.slot == 3 { 1.6 * EDGE } else { EDGE };
        let mut p = Paint { s, colour: colour(o.colours.shown(side(f.by)), c.slot), edge, bare: o.bare.contains(&(f.by, c.slot)), of: Some((f.by, c.slot)), lit: cut(o, f.by).into(), faint: true };
        let g = Ground::Round { at: x.at, radius };
        let lasts = f.spell(&c.spell).and_then(|s| s.area.lasts).map(|l| l as f64 * 1000.);
        p.whole(&g, t, there, x.hits, lasts.map_or(0., |l| x.hits + l));
    }
}
/// Half the width of such a missile, and what else is known of it.
pub(crate) fn line_of<'a>(r: &Replay, timings: &'a ovr_scene::Timings, m: &Projectile) -> Option<(f32, &'a Area)> {
    let of = timings.of(&r.meta()?.players.get(m.by as usize)?.champion.to_lowercase())?;
    let line = |s: &Spell| s.area.kind == Kind::Line;
    let s = of.spell(&m.spell).filter(|s| s.area.flies && line(s) && of.spell(&s.root).is_some_and(line))?;
    Some((s.area.half.first().copied().filter(|h| *h > 2.)?, &s.area))
}

/// Whether it runs around a wall: the replay has only where it set out, so it would stand there, or go straight on.
pub(crate) fn around_a_wall(spell: &str) -> bool {
    spell.to_lowercase().contains("wallfollow")
}
/// Missiles in the air: half their width is on the ground under them, the way they have come behind them, and the rest of it as an edge before them.
/// `known`: is their champion in the picture? If not, only what is over ground they see, and nothing before it.
fn missiles(f: &Of, t: f64, o: &Options, known: bool, s: &mut Stage) {
    let all: Vec<_> = f.r.shots(t).filter(|x| x.shot.by == f.by && !around_a_wall(&x.shot.spell)).collect();
    let glimpses: Vec<_> = all.iter().map(|x| if known { None } else { f.glimpsed(x.shot, t) }).collect();
    for (i, x) in all.iter().enumerate() {
        let m = x.shot;
        let spell = f.spell(&m.spell);
        let half = spell.and_then(|s| s.area.half.first().copied());
        // (the shots of attacks are drawn from the attacks; some missiles are only a sound)
        if spell.is_some_and(|s| !s.area.flies) || (half.is_none() && m.spell.to_lowercase().contains("attack")) || known && f.met(m, t).is_some() {
            continue;
        }
        if chain(m) {
            // (a plain line where its own look is not there, as long as both are in sight; see `effects`)
            let held = f.holds_on(m, t).filter(|w| known && seen(f.r, o, *w, t));
            if let Some((from, to)) = held.and_then(|w| Some((f.place(t)?, f.r.place_of(w, t)?))) {
                let mut p = Paint { s, colour: colour(o.colours.shown(side(f.by)), m.slot), edge: EDGE, bare: o.bare.contains(&(f.by, m.slot)), of: Some((f.by, m.slot)), lit: cut(o, f.by).into(), faint: false };
                p.line(from, to, 12., 0.5);
            }
            continue;
        }
        // (of one out of sight the piece that is seen is all of its way)
        let glimpse = glimpses[i];
        let Some(seen) = (if known { f.comes_from(m, t).map(|x| x.1) } else { glimpse.map(|x| x.1) }) else { continue };
        let (of, slot) = if known { f.cast_of(m, t) } else { (None, spell.and_then(|s| s.slot).unwrap_or(m.slot)) };
        let mut p = Paint { s, colour: colour(o.colours.shown(side(f.by)), slot), edge: EDGE, bare: o.bare.contains(&(f.by, slot)), of: Some((f.by, slot)), lit: cut(o, f.by).into(), faint: false };
        let (from, to, k) = glimpse.map_or_else(|| f.way(m, t), |x| (x.1, x.2, 1.));
        let listed = p.bare;
        let hides = |at: At| if listed { 0. } else { f.hides(at, m.speed as f64 / 1000., t) };
        // thrown onto its area: it flies over what lies between
        let thrown =
            of.is_some_and(|c| f.spell(&c.spell).is_some_and(|s| s.area.kind == Kind::Circle) && c.aim.is_some_and(|a| far(a.map(f64::from), to) < 200.));
        // (of somebody out of sight only those that are seen count: else it would tell how many are still to come out of the dark)
        let many = all.iter().zip(&glimpses).filter(|(y, g)| y.shot.t.abs_diff(m.t) < 30 && y.shot.spell == m.spell && (known || g.is_some())).count() > MANY;
        let aimed = spell.is_some_and(|s| s.area.kind == Kind::Line || known && s.area.kind == Kind::Circle);
        if let Some(b) = spell.and_then(|s| s.area.bend.as_ref()) {
            p.shot(o, &|k| on_bow(from, to, b, k), far(from, to).max(1.), k, 25., &hides);
            continue;
        }
        let (long, gone) = (far(from, to), far(from, seen));
        let on = if known { ((long * k - gone) / (long - gone).max(1.)).clamp(0., 1.) } else { 1. };
        let thin = if many || spell.is_none() { 12. } else { 20. };
        match half.filter(|h| *h > 2. && aimed && !thrown && !many) {
            Some(half) => {
                if known {
                    p.edge(&Ground::Lane { from: seen, to, half }, 0.45);
                }
                p.flying(o, seen, to, half, on, &hides)
            }
            None => p.bolt(o, from, to, k, thin, &hides),
        }
    }
}

/// Leaps and blinks, recall, coming back, and health that jumps.
fn body(f: &Of, t: f64, o: &Options, p: &mut Paint) {
    let Some(b) = f.r.champion_body(f.by, t) else { return };
    let slot = |at: Ms| f.casts(t).filter(|c| c.t <= at + 100 && at <= c.t + c.windup as Ms + 700).last().map_or(9, |c| c.slot);
    let team = o.colours.shown(side(f.by));
    for d in b.c.dashes.iter().filter(|d| !d.2 && d.0 as f64 <= t && t < d.1 as f64 + FLASH) {
        // (from where the others saw it: not from out of the dark)
        let there = |x: &Ms| crate::fog::seen(f.r, o, f.by.into(), *x as f64);
        let Some(begins) = (d.0..d.1.min(t as Ms + 1)).step_by(50).find(there) else { continue };
        if let (Some(from), Some(to)) = (f.place(begins as f64), f.place(t.min(d.1 as f64))) {
            p.colour = colour(team, slot(d.0));
            p.line(from, to, 40., 0.3 * fades(t - d.1 as f64, FLASH));
        }
    }
    let began = (t.min(f.r.end() as f64 - 1.).max(0.)) as Ms / SEGMENT_MS * SEGMENT_MS;
    // (one just before the border of two segments is only in the earlier one)
    let earlier = began.checked_sub(SEGMENT_MS).filter(|_| t - (began as f64) < RING).and_then(|e| Some((e, f.r.champion_body(f.by, e as f64)?)));
    let earlier = earlier.iter().flat_map(|(e, b)| b.c.jumps.iter().map(move |j| e + *j as Ms * 100));
    for j in earlier.chain(b.c.jumps.iter().map(|j| began + *j as Ms * 100)).filter(|j| (0. ..RING).contains(&(t - *j as f64))) {
        if let (Some(from), Some(to)) = (f.place(j as f64 - 1.), f.place(j as f64)) {
            let k = fades(t - j as f64, RING);
            p.colour = colour(team, slot(j));
            // (home or to a far away place there is no way between, and who only saw them come out is not told from where)
            if far(from, to) < 1500. && crate::fog::seen(f.r, o, f.by.into(), j as f64 - 1.) {
                p.line(from, to, 25., 0.35 * k);
                p.feet(from, FEET, 0.5 * k);
            }
            // (and one that ended in the dark is nobody's business once they are in sight again)
            if crate::fog::seen(f.r, o, f.by.into(), j as f64) {
                p.feet(to, FEET * (1.35 - 0.35 * k), 0.7 * k);
            }
        }
    }
    let Some(me) = f.place(t) else { return };
    p.colour = colour(team, 3);
    for c in b.c.recall.iter().filter(|c| c.0 as f64 <= t && t < c.1 as f64) {
        p.dial(me, f.r.recalled(f.by, c, t) as f32);
    }
    let back = b.dead.iter().filter_map(|d| d.1).map(|b| t - b as f64).filter(|s| (0. ..1000.).contains(s));
    for since in back {
        let k = fades(since, 1000.);
        p.feet(me, FEET * (2.2 - 1.2 * k), 0.8 * k);
    }
}

/// Health and shields that jump by at least this share of the whole health glow: heals green, shields white, hits red.
const JUMP: f64 = 0.035;
/// So long, in steps of [`LOOK`] milliseconds, a jump is looked for.
const LOOK: f64 = 80.;
fn glows(r: &Replay, t: f64, shown: &dyn Fn(u8) -> bool, s: &mut Stage) {
    let at: Vec<_> = (0..5).map(|i| t - i as f64 * LOOK).take_while(|t| *t >= 0.).map(|t| r.champions(t)).collect();
    let Some(now) = at.first() else { return };
    for c in now.iter().filter(|c| !c.dead && shown(c.player)) {
        let row: Vec<_> = at.iter().filter_map(|v| v.iter().find(|x| x.player == c.player && !x.dead)).collect();
        let Some(max) = c.hp_max.filter(|m| *m > 0) else { continue };
        let jump = |f: &dyn Fn(usize) -> Option<i32>, sign: f64| {
            (0..row.len().saturating_sub(1)).find(|i| f(*i).zip(f(i + 1)).is_some_and(|(a, b)| b >= 0 && sign * (a - b) as f64 >= JUMP * max as f64))
        };
        let hp = |i: usize| row[i].hp.filter(|h| *h > 0);
        let shield = |i: usize| row[i].shield;
        let kinds = [(jump(&hp, 1.), [0.35, 1., 0.45], 1.1), (jump(&shield, 1.), [1., 1., 0.9], 1.25), (jump(&hp, -1.), [1., 0.1, 0.05], 0.95)];
        for (i, colour, size) in kinds.into_iter().filter_map(|k| Some((k.0?, k.1, k.2))) {
            let k = 1. - i as f32 / 4.;
            Paint { s, colour, edge: EDGE, bare: false, of: None, lit: 0., faint: false }.ring(c.at, FEET * size, 0.65 * k);
        }
    }
}

/// The rank of the spell. A file without ranks: R by the level, as nearly everybody takes it at 6, 11 and 16, the others the first.
pub(crate) fn rank(f: &Of, c: &Cast, t: f64) -> usize {
    if let Some(n) = f.r.rank(f.by, c.slot, c.t).filter(|n| *n > 0 && c.slot < 4) {
        return n as usize;
    }
    let level = f.r.champions(t).iter().find(|x| x.player == f.by).and_then(|x| x.level).unwrap_or(1);
    if c.slot == 3 {
        1 + (level >= 11) as usize + (level >= 16) as usize
    } else {
        1
    }
}

/// Units from what is drawn for `c` at `t` to `p`, 0 inside: its area, or the nearest of its missiles' lanes, and where they burst. None: no area is
/// drawn for it. To check it with hits.
pub fn outside(r: &Replay, o: &Options, c: &Cast, t: f64, p: At) -> Option<f64> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(c.by as usize)?.champion.to_lowercase()), by: c.by, view: o.view, lit: o.lit };
    let s = f.spell(&c.spell)?;
    let same = |n: &str| !s.root.is_empty() && f.spell(n).is_some_and(|x| x.root == s.root);
    // what it is made of: its parts, and the area it left earlier and sets off now
    let parts = f.parts(t).filter(|x| x.0.t >= c.t && same(&x.0.spell)).filter_map(|x| one(&f, &Cast { slot: x.1, ..x.0.clone() }, t, p));
    let set_off = f.casts(c.t as f64).filter(|b| b.t < c.t && same(&b.spell) && burst(&f, b, c.t as f64) == Some(c.t as f64)).filter_map(|b| one(&f, b, t, p));
    // (as in `struck`: what only goes on belongs to the one before)
    let before = || {
        let old = f.long_casts(t).into_iter().rev().filter(|b| b.t < c.t && !b.stopped && same(&b.spell));
        old.filter_map(|b| one(&f, b, t, p).filter(|_| f.spell(&b.spell).is_some_and(|s| f.goes_on(&s.area, b)))).next()
    };
    // (and what still flew, that he sets off now)
    let now = |b: &Cast| f.spell(&b.spell).and_then(|s| flight(&f, &s.area, b, rank(&f, b, t))).is_some_and(|x| x.set_off == Some(c.t as f64));
    let flew = f.parts(t).map(|x| x.0).chain(f.casts(t)).filter(|b| b.t < c.t && same(&b.spell) && now(b)).filter_map(|b| one(&f, b, t, p));
    let fallen = f.fallen(t, |x| same(&x.name)).into_iter().map(|x| Ground::Round { at: x.0, radius: x.1 }.outside(p));
    one(&f, c, t, p).into_iter().chain(parts).chain(set_off).chain(flew).chain(fallen).reduce(f64::min).or_else(before)
}
fn one(f: &Of, c: &Cast, t: f64, p: At) -> Option<f64> {
    let s = f.spell(&c.spell)?;
    let a = f.form(s, c);
    if a.charged && !matches!(a.kind, Kind::Dash | Kind::Around) {
        return None;
    }
    let rank = rank(f, c, t);
    if let (Kind::Target, Some(radius)) = (a.kind, ranked(&a.radius, rank)) {
        return Some(Ground::Round { at: f.whom(c.target.unwrap_or(c.by as u32), t)?, radius }.outside(p));
    }
    if let Some((way, end, ..)) = leapt(f, a, c, rank) {
        return way.into_iter().chain(end.map(|e| e.0)).map(|g| g.outside(p)).reduce(f64::min);
    }
    let shots = f.launched(c, &s.root);
    if a.kind == Kind::Line && shots.iter().any(|x| x.1 > 0.) {
        let one = |(x, half): &(&Projectile, f32)| {
            let (from, to) = (x.from.map(f64::from), x.to.map(f64::from));
            let lane = Ground::Lane { from, to, half: *half }.outside(p);
            bursts(f, a, c, x, rank).map_or(lane, |b| b.0.iter().map(|g| g.outside(p)).fold(lane, f64::min))
        };
        let own = own(f, a, c, rank, &shots, t).into_iter().flat_map(|x| flown(f, &x.0, s, rank, t)).map(|g| g.outside(p));
        return shots.iter().filter(|x| x.1 > 0.).map(one).chain(own).reduce(f64::min);
    }
    if let Some(x) = flight(f, a, c, rank) {
        return flown(f, &x, s, rank, t).iter().map(|g| g.outside(p)).reduce(f64::min);
    }
    let go = f.thrown(a, c, t).map_or(f.goes(a, c), |x| x.0.u.born as f64);
    let next = follows(f, a, c, rank).filter(|x| t + LATE >= x.1).map(|x| x.0);
    grounds(f, a, c, rank, t, go).iter().chain(&next).map(|g| g.outside(p)).reduce(f64::min)
}

/// What is drawn for a cast, to check it with hits.
pub enum Shown<'a> {
    /// Its area flashes then.
    At(f64),
    Flies(Flight<'a>),
}
/// None: nothing with a moment of its own, or its missiles in the replay show it.
pub fn shown<'a>(r: &'a Replay, o: &Options<'a>, c: &Cast) -> Option<Shown<'a>> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(c.by as usize)?.champion.to_lowercase()), by: c.by, view: o.view, lit: o.lit };
    let s = f.spell(&c.spell)?;
    let a = f.form(s, c);
    let (go, shots) = (f.goes(a, c), f.launched(c, &s.root));
    if a.charged || c.stopped || matches!(a.course, Course::Struck | Course::Strikes | Course::Fell | Course::Sent) || f.waits(a) {
        return None;
    }
    if a.course == Course::Comes && a.kind == Kind::Around {
        return f.comes(a, c).map(|x| Shown::At(x.2));
    }
    let rank = rank(&f, c, go);
    if a.kind == Kind::Line && shots.iter().any(|x| x.1 > 0.) {
        return own(&f, a, c, rank, &shots, f64::MAX).map(|x| Shown::Flies(x.0));
    }
    if let Some(x) = flight(&f, a, c, rank) {
        // (asked of those that have left)
        if f.fell_before(c, &s.root, x.go, x.go) {
            return None;
        }
        return Some(Shown::Flies(x));
    }
    Some(Shown::At(lands(&f, a, c, grounds(&f, a, c, rank, go, go).first()?, &shots, go).0))
}
/// What a cast throws onto its area, if the replay has no shot of it and the data says that it flies: from where to where, when it leaves, and when it
/// is there. The same as [`cast`] lets its streak fly.
pub(crate) fn thrown(r: &Replay, o: &Options, c: &Cast) -> Option<(At, At, f64, f64)> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(c.by as usize)?.champion.to_lowercase()), by: c.by, view: o.view, lit: o.lit };
    let s = f.spell(&c.spell)?;
    let a = f.form(s, c);
    let falls = matches!(a.course, Course::Struck | Course::Strikes | Course::Fell | Course::Sent);
    if !a.flies && a.flight.is_none() || a.charged || c.stopped || falls || f.waits(a) || !f.launched(c, &s.root).is_empty() {
        return None;
    }
    let go = f.goes(a, c);
    let ground = grounds(&f, a, c, rank(&f, c, go), go, go).into_iter().next()?;
    let (hits, flies) = lands(&f, a, c, &ground, &[], go);
    let Ground::Round { at, .. } = ground else { return None };
    if f.fell_before(c, &s.root, go, go) {
        return None;
    }
    flies.then_some((f.place(go)?, at, go, hits - a.delay.unwrap_or(0.) as f64 * 1000.))
}
/// Was it broken off, as far as is known at `t`?
pub fn broken(c: &Cast, t: f64) -> bool {
    c.stopped && c.until.is_none_or(|u| u as f64 <= t)
}

/// Where a cast lands: the middle of its round area, or where one that reaches out begins; from when it can be seen, and when it hits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    pub at: [f64; 2],
    /// Where it points to; for a round one away from who cast it.
    pub way: [f64; 2],
    pub begins: f64,
    pub hits: f64,
}
/// As far as it is known at `t`: one that is set off by using it again has no landing before that.
pub fn landing(r: &Replay, o: &Options, c: &Cast, t: f64) -> Option<Landing> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(c.by as usize)?.champion.to_lowercase()), by: c.by, view: o.view, lit: o.lit };
    let s = f.spell(&c.spell)?;
    let a = f.form(s, c);
    // (nor anything at a wrong moment, or twice)
    if broken(c, t) || f.waits(a) || flings(c) && (f.flung(c).is_none() || f.flung_already(c)) {
        return None;
    }
    // (whether it is thrown at all is not known before it is)
    if t < c.t as f64 + LATER as f64 && f.throws_later(c, &s.root) && f.launched(c, &s.root).iter().all(|x| x.0.t as f64 > t) {
        return None;
    }
    let rank = rank(&f, c, t);
    // (whoever saw it only as it left knows where it left, not where it was begun)
    let from = f.place(if f.sees(c.by.into(), c.t.into()) { c.t.into() } else { f.goes(a, c).min(t) })?;
    let lies = |g: &Ground, begins: f64, hits: f64| {
        let (at, to) = match *g {
            Ground::Round { at, .. } => (at, ahead(from, at, far(from, at) + 1.)),
            Ground::Lane { from, to, .. } => (from, to),
            Ground::Slice { at, turn, .. } => (at, [at[0] + (turn as f64).sin(), at[1] + (turn as f64).cos()]),
            Ground::Strip { .. } => return None,
        };
        Some(Landing { at, way: [to[0] - at[0], to[1] - at[1]], begins, hits })
    };
    if let Some((_, end, ..)) = leapt(&f, a, c, rank) {
        return end.and_then(|(g, begins, hits)| lies(&g, begins, hits));
    }
    if matches!(a.course, Course::Struck | Course::Strikes) {
        return f.blows(a, c, rank, t).iter().find_map(|(g, begins, hits)| lies(g, *begins, *hits));
    }
    if a.course == Course::Comes && a.kind == Kind::Around {
        let x = f.comes(a, c)?;
        return lies(&f.below(a, x, rank, t.min(x.2))?, x.0, x.2);
    }
    // (a cross bursts where its missile ends; what is aimed first and leapt after lands where it is aimed)
    let crosses = a.course == Course::Both && !a.radius.is_empty();
    if !(matches!(a.course, Course::Stays | Course::Comes) || crosses) {
        return None;
    }
    let go = if a.charged { f.let_go(a, c, t).or(c.until.map(f64::from).filter(|u| *u <= t))? } else { f.goes(a, c) };
    let shots = f.launched(c, &s.root);
    if a.kind == Kind::Line && shots.iter().any(|x| x.1 > 0.) {
        let ends = shots.iter().filter(|x| f.comes_from(x.0, t).is_some()).find_map(|x| bursts(&f, a, c, x.0, rank).map(|b| (burst_at(x.0), b.1)));
        return ends.and_then(|(at, hits)| lies(&Ground::Round { at, radius: 0. }, hits, hits));
    }
    if let Some(x) = flight(&f, a, c, rank) {
        if f.fell_before(c, &s.root, x.go, t) {
            return None;
        }
        let (hits, way) = stopped(&f, &x, s, t).filter(|_| !a.radius.is_empty())?;
        return lies(&Ground::Round { at: ahead(x.from, x.to, way), radius: 0. }, hits, hits);
    }
    if a.flies && f.fell_before(c, &s.root, go, t) {
        return None;
    }
    let (hits, _) = lands(&f, a, c, grounds(&f, a, c, rank, go, go).first()?, &shots, go);
    // (it goes with him until it hits)
    let all = grounds(&f, a, c, rank, t.min(hits), go);
    if a.lasts.is_none() || !toggles(&f, c) {
        return lies(all.first()?, c.t.into(), hits);
    }
    let ends = go + a.lasts.unwrap_or(0.) as f64 * 1000.;
    lies(all.first()?, hits, set_off(&f, c, t, hits).unwrap_or(ends))
}
/// When a cast at somebody reaches them.
pub fn reaches(r: &Replay, o: &Options, c: &Cast, who: Who) -> Option<f64> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(c.by as usize)?.champion.to_lowercase()), by: c.by, view: o.view, lit: o.lit };
    let Some(s) = f.spell(&c.spell) else { return Some(c.t as f64 + c.windup as f64) };
    let a = f.form(s, c);
    let go = f.goes(a, c);
    let wait = a.delay.unwrap_or(0.) as f64 * 1000.;
    if let Some(end) = f.launched(c, &s.root).iter().filter_map(|x| x.0.end).max() {
        return Some(end as f64 + wait);
    }
    let long = far(f.place(go)?, known_place(r, o, who, go)?);
    Some(go + wait + a.takes(long as f32).map_or(0., |s| s as f64 * 1000.))
}

/// `shown`: is this champion in the picture?
pub fn spells(r: &Replay, t: f64, o: &Options, shown: &dyn Fn(u8) -> bool, s: &mut Stage) {
    let Some(meta) = r.meta() else { return };
    for (h, who) in meta.players.iter().enumerate().take(10) {
        let f = Of { r, known: o.timings.of(&who.champion.to_lowercase()), by: h as u8, view: o.view, lit: o.lit };
        if o.view.is_some_and(|v| v != side(f.by)) && !shown(f.by) {
            missiles(&f, t, o, false, s);
            lies(&f, t, o, s);
            continue;
        }
        let mut casts = f.long_casts(t);
        let trails: Vec<_> = f.trails(t).into_iter().filter(|c| casts.iter().all(|x| (x.t, x.slot) != (c.t, c.slot))).collect();
        casts.splice(0..0, trails);
        let struck = f.struck(&casts, t);
        for (i, c) in casts.iter().enumerate().filter(|c| c.1.t as f64 <= t) {
            let mine: Vec<Hit> = struck.iter().filter(|h| std::ptr::eq(h.0, *c)).map(|h| h.1).collect();
            // (one of long ago only while it still hits, or lies there)
            let lies = |a: &Area| {
                matches!(a.course, Course::Walked | Course::Fell)
                    || a.lasts.is_some_and(|l| t < f.goes(a, c) + (l + 1.) as f64 * 1000.)
                    || a.charged && a.kind != Kind::Line
            };
            if mine.is_empty() && t >= c.t as f64 + 2. * BACK as f64 && !f.spell(&c.spell).is_some_and(|s| lies(&s.area)) {
                continue;
            }
            let again = casts[i + 1..].iter().find(|n| n.slot == c.slot && n.t > c.t && n.t as f64 <= t && !n.stopped).map(|n| n.t);
            let edge = if c.slot == 3 { 1.6 * EDGE } else { EDGE };
            cast(
                &f,
                c,
                &Came { struck: mine, again },
                t,
                rank(&f, c, t),
                o,
                &mut Paint { s, colour: colour(o.colours.shown(side(f.by)), c.slot), edge, bare: o.bare.contains(&(f.by, c.slot)), of: Some((f.by, c.slot)), lit: cut(o, f.by).into(), faint: false },
            );
        }
        for (c, slot) in f.parts(t) {
            let whole = Cast { slot, ..c.clone() };
            let edge = if slot == 3 { 1.6 * EDGE } else { EDGE };
            // (its hits are shown with the whole cast)
            let came = Came { struck: vec![], again: None };
            cast(
                &f,
                c,
                &came,
                t,
                rank(&f, &whole, t),
                o,
                &mut Paint { s, colour: colour(o.colours.shown(side(f.by)), slot), edge, bare: o.bare.contains(&(f.by, slot)), of: Some((f.by, slot)), lit: cut(o, f.by).into(), faint: false },
            );
        }
        if shown(f.by) {
            body(&f, t, o, &mut Paint { s, colour: [1.; 3], edge: EDGE, bare: false, of: None, lit: 0., faint: false });
        }
        for (at, radius, began, hits, slot) in f.fallen(t, |_| true).into_iter().filter(|x| x.2 <= t) {
            let edge = if slot == 3 { 1.6 * EDGE } else { EDGE };
            let mut p = Paint { s, colour: colour(o.colours.shown(side(f.by)), slot), edge, bare: o.bare.contains(&(f.by, slot)), of: Some((f.by, slot)), lit: cut(o, f.by).into(), faint: false };
            p.whole(&Ground::Round { at, radius }, t, began, hits, 0.);
        }
        missiles(&f, t, o, true, s);
    }
    glows(r, t, shown, s);
}
