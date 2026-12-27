//! Stand-ins for spells: plain flat shapes where a spell hits, as large as the game's data says, when the replay says. While it is wound up its edge
//! is there and fills; when it goes off (or lands) the whole area flashes; what stays, stays faint. All of it lies on the ground, under the champions.
//!
//! What is worked out and not in the replay: a spell that flies without a projectile in the replay takes the way over the speed of its data; a line
//! without one goes from the caster through the aim as far as its range (or to the hit that ended it, if its kind ends there); a recall that was broken off would have taken 8 seconds.
use crate::{far, Options};
use ovr_player::format::{Cast, Ms, Projectile, Team, Who, FLOWN_MS, SEGMENT_MS, SLOT_OTHER};
use ovr_player::Replay;
use ovr_scene::stage::{Drawn, Shape, Stage};
use ovr_scene::{ranked, Area, Kind, Spell, Stops, Timing};
use std::f32::consts::PI;

type At = [f64; 2];

/// Height of a chest.
pub const CHEST: f64 = 100.;
/// Milliseconds of a flash, and of the ring of what has no area.
const FLASH: f64 = 300.;
const RING: f64 = 500.;
/// Radius of the feet, and half the width of a drawn edge.
const FEET: f32 = 95.;
const EDGE: f32 = 5.;
/// Casts are looked for this far back: twice what the replay can be asked for at once.
const BACK: Ms = 3000;
/// More missiles at once than this are a wall of them: the area of the spell shows it better.
const MANY: usize = 12;

/// Q W E R, D F, and anything else (an attack): the team's side of the colours, each a bit apart.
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
fn side(h: u8) -> Team {
    if h < 5 { Team::Blue } else { Team::Red }
}
/// 1 at once, 0 after `long` milliseconds.
fn fades(since: f64, long: f64) -> f32 {
    (1. - since / long).clamp(0., 1.) as f32
}
fn flat(p: At) -> [f32; 2] {
    p.map(|x| x as f32)
}
/// From a on towards b, `long` units.
fn ahead(a: At, b: At, long: f64) -> At {
    let l = far(a, b).max(1e-3);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) / l * long)
}

/// An area on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ground {
    Round { at: At, radius: f32 },
    Lane { from: At, to: At, half: f32 },
    /// `turn` from north to the east, `angle` from its middle to its side; radians.
    Slice { at: At, radius: f32, turn: f32, angle: f32 },
}
impl Ground {
    /// Units from its edge to `p`; 0: it lies inside.
    fn outside(&self, p: At) -> f64 {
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
        }
    }
}
struct Paint<'a> {
    s: &'a mut Stage,
    colour: [f32; 3],
    /// Ultimates have a stronger edge.
    edge: f32,
}
impl Paint<'_> {
    fn put(&mut self, shape: Shape, alpha: f32) {
        let [r, g, b] = self.colour;
        if alpha > 0.004 {
            self.s.shapes.push(Drawn { shape, colour: [r, g, b, alpha], glows: false });
        }
    }
    fn band(&mut self, from: At, to: At, half: f32, alpha: f32) {
        self.put(Shape::Band { from: flat(from), to: flat(to), half }, alpha);
    }
    /// Only its edge, `turn` and `angle` as in [`Shape::Disc`].
    fn arc(&mut self, at: At, radius: f32, turn: f32, angle: f32, alpha: f32) {
        let inner = (1. - 2. * self.edge / radius.max(1.)).max(0.5);
        self.put(Shape::Disc { at: flat(at), radius, inner, turn, angle }, alpha);
    }
    fn edge(&mut self, g: Ground, alpha: f32) {
        let e = self.edge;
        match g {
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
        }
    }
    /// The first `k` of it, 0-1, from where it begins.
    fn fill(&mut self, g: Ground, k: f32, alpha: f32) {
        if k <= 0.01 {
            return;
        }
        match g {
            Ground::Round { at, radius } => self.put(Shape::Disc { at: flat(at), radius: radius * k, inner: 0., turn: 0., angle: PI }, alpha),
            Ground::Lane { from, to, half } => self.band(from, ahead(from, to, far(from, to) * k as f64), half, alpha),
            Ground::Slice { at, radius, turn, angle } => self.put(Shape::Disc { at: flat(at), radius: radius * k, inner: 0., turn, angle }, alpha),
        }
    }
    /// Wound up from `start` to `hits`, then a flash, then what stays until `ends`.
    fn whole(&mut self, g: Ground, t: f64, start: f64, hits: f64, ends: f64) {
        if t < hits {
            self.edge(g, 0.55);
            self.fill(g, ((t - start) / (hits - start).max(1.)) as f32, 0.16);
            return;
        }
        let k = fades(t - hits, FLASH);
        if k > 0. {
            self.fill(g, 1., 0.42 * k);
            self.edge(g, 0.8 * k);
        }
        if t < ends {
            let k = (1. - k) * fades(t - ends + FLASH, FLASH);
            self.fill(g, 1., 0.1 * k);
            self.edge(g, 0.4 * k);
        }
    }
    fn feet(&mut self, at: At, radius: f32, alpha: f32) {
        self.put(Shape::Disc { at: flat(at), radius, inner: 0.86, turn: 0., angle: PI }, alpha);
    }
    /// A ring that has filled up to `k`, clockwise from north.
    fn dial(&mut self, at: At, k: f32) {
        self.put(Shape::Disc { at: flat(at), radius: 1.45 * FEET, inner: 0.86, turn: 0., angle: PI }, 0.22);
        self.put(Shape::Disc { at: flat(at), radius: 1.45 * FEET, inner: 0.86, turn: PI * k, angle: PI * k }, 0.75);
    }
    /// What flies along a lane, at `k` of its way: the way it has come, its own width under it, and the edge of all of it.
    fn flying(&mut self, o: &Options, from: At, to: At, half: f32, k: f64) {
        let long = far(from, to);
        let (at, back) = (ahead(from, to, long * k), ahead(from, to, (long * k - 2. * half as f64).max(0.)));
        self.edge(Ground::Lane { from, to, half }, 0.45);
        self.band(from, back, half, 0.07);
        self.band(back, at, half, 0.42);
        self.bolt(o, from, to, k, (half * 0.4).clamp(14., 45.));
    }
    fn bolt(&mut self, o: &Options, from: At, to: At, k: f64, radius: f32) {
        let long = far(from, to).max(1.);
        let at = |k: f64| {
            let p = flat(ahead(from, to, long * k));
            [p[0], (o.ground)(p[0], p[1]) + CHEST as f32, p[1]]
        };
        let shape = Shape::Bolt { at: at(k), tail: at((k - 6. * radius as f64 / long).max(0.)), radius };
        let [r, g, b] = self.colour;
        self.s.shapes.push(Drawn { shape, colour: [r, g, b, 0.9], glows: true });
    }
}

/// The spells of the one who casts, and the piece of the replay that is asked.
struct Of<'a> {
    r: &'a Replay,
    /// None: its timings are not there; then a spell is a ring, a missile a bolt.
    known: Option<&'a Timing>,
    by: u8,
}
impl<'a> Of<'a> {
    fn spell(&self, name: &str) -> Option<&'a Spell> {
        self.known?.spell(name)
    }
    fn place(&self, t: f64) -> Option<At> {
        self.r.place_of(self.by as u32, t)
    }
    fn casts(&self, t: f64) -> impl Iterator<Item = &'a Cast> + use<'a> {
        let (by, r) = (self.by, self.r);
        let old = (t >= BACK as f64).then(|| r.casts(t - BACK as f64, BACK));
        old.into_iter().flatten().chain(r.casts(t, BACK)).filter(move |c| c.by == by && c.slot < SLOT_OTHER)
    }
    /// When a cast goes off.
    fn goes(&self, a: &Area, c: &Cast) -> f64 {
        c.t as f64 + if a.at_once { 0. } else { c.windup as f64 }
    }
    /// The missiles that leave when `c` goes off, with half their width.
    fn launched(&self, c: &Cast, root: &str) -> Vec<(&'a Projectile, f32)> {
        let go = c.t + c.windup as Ms;
        let flies = |p: &'a Projectile| {
            let s = self.spell(&p.spell)?;
            // (a missile that no ability owns, like Twisted Fate's cards: by its slot)
            let of = if s.root.is_empty() { p.slot == c.slot } else { s.root == root };
            let mine = p.by == self.by && c.t <= p.t + 20 && p.t <= go + 60 && !root.is_empty() && of && s.area.flies;
            mine.then(|| (p, s.area.half.first().copied().unwrap_or(0.)))
        };
        let mut v: Vec<_> = self.r.shots(go as f64 + 45.).filter_map(|x| flies(x.shot)).collect();
        for x in self.r.shots(c.t as f64 + 45.).filter_map(|x| flies(x.shot)) {
            if !v.iter().any(|y| std::ptr::eq(x.0, y.0)) {
                v.push(x);
            }
        }
        if v.len() > MANY { vec![] } else { v }
    }
}

/// Where the area of `c` lies at `t`; None: no area, or nothing says where. `go`: the time it goes off.
fn ground(f: &Of, a: &Area, c: &Cast, rank: usize, t: f64, go: f64) -> Option<Ground> {
    // (a caster walks on after it went off, its area does not)
    let from = f.place(t.min(go))?;
    let aim = c.aim.map(|p| p.map(f64::from)).or_else(|| f.r.place_of(c.target.filter(|x| *x != c.by as u32)?, t.min(go)));
    let range = ranked(&a.range, rank);
    let half = a.half.first().copied();
    match a.kind {
        Kind::Circle => {
            let radius = ranked(&a.radius, rank)?;
            // (the numbers of all ranks: which one holds is known only for R)
            let most = a.range.iter().fold(0f32, |a, b| a.max(*b)) as f64;
            let at = aim.map_or(from, |p| if most > 0. && far(from, p) > most { ahead(from, p, most) } else { p });
            Some(Ground::Round { at, radius })
        }
        Kind::Around => Some(Ground::Round { at: f.place(t)?, radius: ranked(&a.radius, rank)? }),
        Kind::Line => {
            let to = aim?;
            Some(Ground::Lane { from, to: range.map_or(to, |r| ahead(from, to, r as f64)), half: half? })
        }
        Kind::Cone => {
            let to = aim?;
            Some(Ground::Slice { at: from, radius: range?, turn: (to[0] - from[0]).atan2(to[1] - from[1]) as f32, angle: a.angle?.to_radians() })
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
}
/// So far off, in milliseconds, may a hit be from when the shot is there: places are known ten times a second.
const NEAR: f64 = 100.;
/// Half as wide as a champion, and as anything else.
fn wide(who: Who) -> f64 {
    if who < 10 { 65. } else { 48. }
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
    // no range: it flies on
    let to = if a.range.is_empty() { ahead(from, to, a.gains.map_or(speed, |g| g.1.max(speed)) as f64 * FLOWN_MS as f64 / 1000.) } else { to };
    Some(Flight { go, from, to, half, area: a })
}
/// The hit that ended a shot, if it was before `t`: when, and how far along its way.
fn stopped(f: &Of, x: &Flight, of: &Spell, t: f64) -> Option<(f64, f64)> {
    let units = match x.area.stops {
        Stops::AtFirst => true,
        Stops::AtChampion => false,
        Stops::Unknown | Stops::Never => return None,
    };
    f.r.dealt(f.by, x.go, t).find_map(|h| {
        // (what hit something else than a champion has no name)
        let mine = h.spell.as_ref().map_or(units, |n| n.eq_ignore_ascii_case(&of.name) || (!of.root.is_empty() && f.spell(n).is_some_and(|s| s.root == of.root)));
        let (at, body) = (h.t as f64, wide(h.to));
        let p = f.r.place_of(h.to, at).filter(|_| mine)?;
        let close = x.off(at, p, body).is_some_and(|o| o.abs() <= NEAR);
        let (touched, passed) = x.meets(p, body)?;
        let way = x.area.flown(((at - x.go) / 1000.) as f32)? as f64;
        close.then_some((at, way.clamp(touched.max(0.), passed.max(0.))))
    })
}
/// When the area `g` of `c` hits, and whether something flies there that is not among the replay's projectiles.
fn lands(f: &Of, a: &Area, g: &Ground, shots: &[(&Projectile, f32)], go: f64) -> (f64, bool) {
    let (mut hits, mut flies) = (go, false);
    if let (Ground::Round { at, .. }, Kind::Circle, Some(from)) = (g, a.kind, f.place(go)) {
        let lands = shots.iter().filter(|s| far(s.0.to.map(f64::from), *at) < 200.).filter_map(|s| s.0.end).max();
        hits = match (lands, a.speed, a.flight) {
            (Some(e), ..) => go.max(e as f64),
            (_, Some(_), _) => go + a.takes(far(from, *at) as f32).unwrap_or(0.) as f64 * 1000.,
            (.., Some(s)) => go + s as f64 * 1000.,
            _ => go,
        };
        flies = lands.is_none() && hits > go;
    }
    (hits + a.delay.unwrap_or(0.) as f64 * 1000., flies)
}

fn cast(f: &Of, c: &Cast, t: f64, rank: usize, o: &Options, p: &mut Paint) {
    let start = c.t as f64;
    if c.stopped && t >= c.until.map_or(start + c.windup as f64, f64::from) {
        return;
    }
    let spell = f.spell(&c.spell);
    let nothing = Area::default();
    let a = spell.map_or(&nothing, |s| &s.area);
    let go = f.goes(a, c);
    let target = c.target.filter(|x| *x != c.by as u32);
    // what stays ends when the spell is used again
    let again = f.casts(t).filter(|n| n.slot == c.slot && n.t > c.t && !n.stopped).map(|n| n.t).min();
    let until = |hits: f64| a.lasts.map_or(0., |l| hits + l as f64 * 1000.).min(again.map_or(f64::MAX, f64::from));

    if a.charged {
        // when the key is let go is not in the replay's casts: only that it began
        if let Some(at) = f.place(t) {
            p.feet(at, FEET, 0.6 * fades(t - start, RING));
        }
        return;
    }
    let shots = spell.map_or(vec![], |s| f.launched(c, &s.root));
    if a.kind == Kind::Line && shots.iter().any(|s| s.1 > 0.) {
        for (x, half) in shots.iter().filter(|s| s.1 > 0.) {
            let g = Ground::Lane { from: x.from.map(f64::from), to: x.to.map(f64::from), half: *half };
            let end = x.end.map_or(go, f64::from);
            if t < go {
                p.whole(g, t, start, go, 0.);
            } else if t < until(go) {
                p.whole(g, t, start, go, until(go));
            }
            // it bursts where it ends
            if let Some(radius) = ranked(&a.radius, rank).filter(|_| t >= end) {
                p.whole(Ground::Round { at: x.to.map(f64::from), radius }, t, start, end, 0.);
            }
        }
        return;
    }
    if let Some(x) = flight(f, a, c, rank).filter(|x| t >= x.go) {
        let (long, end) = (far(x.from, x.to), spell.and_then(|s| stopped(f, &x, s, t)));
        if let Some((at, way)) = end {
            // it bursts where it ended
            let radius = ranked(&a.radius, rank).unwrap_or(x.half.max(FEET));
            p.whole(Ground::Round { at: ahead(x.from, x.to, way), radius }, t, start, at, 0.);
        } else if t < x.ends() {
            p.flying(o, x.from, x.to, x.half, a.flown(((t - x.go) / 1000.) as f32).unwrap_or(0.) as f64 / long);
        }
        if t < until(x.go) {
            let to = end.map_or(x.to, |e| ahead(x.from, x.to, e.1));
            p.whole(Ground::Lane { from: x.from, to, half: x.half }, t, start, x.go, until(x.go));
        }
        return;
    }
    if let Some(g) = ground(f, a, c, rank, t, go) {
        let (hits, flies) = lands(f, a, &g, &shots, go);
        let there = hits - a.delay.unwrap_or(0.) as f64 * 1000.;
        if let (Ground::Round { at, .. }, Some(from), true) = (g, f.place(go), flies && (go..there).contains(&t)) {
            p.bolt(o, from, at, (t - go) / (there - go), 22.);
        }
        p.whole(g, t, start, hits, until(hits));
        return;
    }
    let (Some(me), Some(from)) = (f.place(t), f.place(go)) else { return };
    let them = target.and_then(|x| f.r.place_of(x, t)).filter(|_| a.kind != Kind::OnSelf);
    let Some(to) = them else {
        // no area: that something was cast, and which
        let k = if t < go { 0.6 } else { 0.6 * fades(t - go, RING) };
        p.feet(me, FEET * if t < go { 1. } else { 1.35 - 0.35 * fades(t - go, RING) }, k);
        return;
    };
    let flown = a.takes(far(from, to) as f32).filter(|_| shots.is_empty()).map(|s| s as f64 * 1000.);
    let hits = a.delay.unwrap_or(0.) as f64 * 1000. + shots.iter().filter_map(|s| s.0.end).max().map_or(go + flown.unwrap_or(0.), f64::from);
    if t < go {
        p.feet(to, FEET, 0.45);
    } else if t < hits {
        if flown.is_some() {
            p.bolt(o, from, to, (t - go) / (hits - go), 22.);
        }
    } else {
        let k = fades(t - hits, FLASH);
        p.feet(to, FEET, 0.75 * k);
        if let Some(radius) = ranked(&a.radius, rank) {
            p.whole(Ground::Round { at: to, radius }, t, start, hits, 0.);
        }
        if hits <= go {
            p.band(me, to, 10., 0.45 * k);
        }
    }
}

/// From where to where a missile flies, and how much of its way it has at `t`, 0-1.
fn way(a: Option<&Area>, m: &Projectile, t: f64) -> (At, At, f64) {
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
/// When the drawn shot of a cast ends at somebody it hits, if it does.
pub fn ended<'a>(r: &'a Replay, o: &Options<'a>, c: &Cast) -> Option<f64> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(c.by as usize)?.champion.to_lowercase()), by: c.by };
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
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(m.by as usize)?.champion.to_lowercase()), by: m.by };
    let (from, to, k) = way(f.spell(&m.spell).map(|s| &s.area), m, t);
    Some(ahead(from, to, far(from, to) * k))
}

/// Missiles in the air: half their width is on the ground under them, the way they have come behind them, and the rest of it as an edge before them.
fn missiles(f: &Of, t: f64, o: &Options, s: &mut Stage) {
    let all: Vec<_> = f.r.shots(t).filter(|x| x.shot.by == f.by).collect();
    for x in &all {
        let m = x.shot;
        let spell = f.spell(&m.spell);
        let half = spell.and_then(|s| s.area.half.first().copied());
        // (the shots of attacks are drawn from the attacks; some missiles are only a sound)
        if spell.is_some_and(|s| !s.area.flies) || (half.is_none() && m.spell.to_lowercase().contains("attack")) {
            continue;
        }
        let of = spell.filter(|s| !s.root.is_empty()).and_then(|s| f.casts(t).filter(|c| f.spell(&c.spell).is_some_and(|x| x.root == s.root)).last());
        let slot = of.map(|c| c.slot).or(spell.and_then(|s| s.slot)).unwrap_or(m.slot);
        let mut p = Paint { s, colour: colour(side(f.by), slot), edge: EDGE };
        let (from, to, k) = way(spell.map(|s| &s.area), m, t);
        // thrown onto its area: it flies over what lies between
        let thrown = of.is_some_and(|c| {
            f.spell(&c.spell).is_some_and(|s| s.area.kind == Kind::Circle) && c.aim.is_some_and(|a| far(a.map(f64::from), to) < 200.)
        });
        let many = all.iter().filter(|y| y.shot.t.abs_diff(m.t) < 30 && y.shot.spell == m.spell).count() > MANY;
        let aimed = spell.is_some_and(|s| matches!(s.area.kind, Kind::Line | Kind::Circle));
        match half.filter(|h| *h > 2. && aimed && !thrown && !many) {
            Some(half) => p.flying(o, from, to, half, k),
            None => p.bolt(o, from, to, k, if many || spell.is_none() { 12. } else { 20. }),
        }
    }
}

/// Leaps and blinks, recall, coming back, and health that jumps.
fn body(f: &Of, t: f64, p: &mut Paint) {
    let Some(b) = f.r.champion_body(f.by, t) else { return };
    let slot = |at: Ms| f.casts(t).filter(|c| c.t <= at + 100 && at <= c.t + c.windup as Ms + 700).last().map_or(9, |c| c.slot);
    let team = side(f.by);
    for d in b.c.dashes.iter().filter(|d| !d.2 && d.0 as f64 <= t && t < d.1 as f64 + FLASH) {
        if let (Some(from), Some(to)) = (f.place(d.0 as f64), f.place(t.min(d.1 as f64))) {
            p.colour = colour(team, slot(d.0));
            p.band(from, to, 40., 0.3 * fades(t - d.1 as f64, FLASH));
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
            // (home or to a far away place there is no way between)
            if far(from, to) < 1500. {
                p.band(from, to, 25., 0.35 * k);
                p.feet(from, FEET, 0.5 * k);
            }
            p.feet(to, FEET * (1.35 - 0.35 * k), 0.7 * k);
        }
    }
    let Some(me) = f.place(t) else { return };
    p.colour = colour(team, 3);
    for c in b.c.recall.iter().filter(|c| c.0 as f64 <= t && t < c.1 as f64) {
        p.dial(me, ovr_player::recalled(c, t) as f32);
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
            Paint { s, colour, edge: EDGE }.feet(c.at, FEET * size, 0.65 * k);
        }
    }
}

/// The rank of R by the level: nearly everybody takes it at 6, 11 and 16. The others' ranks are not in the replay's file: the first.
fn rank(slot: u8, level: i32) -> usize {
    if slot == 3 { 1 + (level >= 11) as usize + (level >= 16) as usize } else { 1 }
}

/// Units from the area that is drawn for `c` at `t` to `p`, 0 inside; None: no area is drawn for it, or its missiles show it. To check it with hits.
pub fn outside(r: &Replay, o: &Options, c: &Cast, t: f64, p: At) -> Option<f64> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(c.by as usize)?.champion.to_lowercase()), by: c.by };
    let s = f.spell(&c.spell)?;
    if s.area.charged || (s.area.kind == Kind::Line && f.launched(c, &s.root).iter().any(|x| x.1 > 0.)) {
        return None;
    }
    let level = r.champions(t).iter().find(|x| x.player == c.by).and_then(|x| x.level).unwrap_or(1);
    Some(ground(&f, &s.area, c, rank(c.slot, level), t, f.goes(&s.area, c))?.outside(p))
}

/// What is drawn for a cast, to check it with hits.
pub enum Shown<'a> {
    /// Its area flashes then.
    At(f64),
    Flies(Flight<'a>),
}
/// None: nothing with a moment of its own, or its missiles in the replay show it.
pub fn shown<'a>(r: &'a Replay, o: &Options<'a>, c: &Cast) -> Option<Shown<'a>> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(c.by as usize)?.champion.to_lowercase()), by: c.by };
    let s = f.spell(&c.spell)?;
    let (a, go, shots) = (&s.area, f.goes(&s.area, c), f.launched(c, &s.root));
    if a.charged || c.stopped || (a.kind == Kind::Line && shots.iter().any(|x| x.1 > 0.)) {
        return None;
    }
    let level = r.champions(go).iter().find(|x| x.player == c.by).and_then(|x| x.level).unwrap_or(1);
    let rank = rank(c.slot, level);
    if let Some(x) = flight(&f, a, c, rank) {
        return Some(Shown::Flies(x));
    }
    Some(Shown::At(lands(&f, a, &ground(&f, a, c, rank, go, go)?, &shots, go).0))
}

/// `shown`: is this champion in the picture?
pub fn spells(r: &Replay, t: f64, o: &Options, shown: &dyn Fn(u8) -> bool, s: &mut Stage) {
    let Some(meta) = r.meta() else { return };
    let now = r.champions(t);
    for (h, who) in meta.players.iter().enumerate().take(10) {
        let f = Of { r, known: o.timings.of(&who.champion.to_lowercase()), by: h as u8 };
        if o.view.is_some_and(|v| v != side(f.by)) && !shown(f.by) {
            continue;
        }
        let level = now.iter().find(|c| c.player == f.by).and_then(|c| c.level).unwrap_or(1);
        for c in f.casts(t) {
            let edge = if c.slot == 3 { 1.6 * EDGE } else { EDGE };
            cast(&f, c, t, rank(c.slot, level), o, &mut Paint { s, colour: colour(side(f.by), c.slot), edge });
        }
        if shown(f.by) {
            body(&f, t, &mut Paint { s, colour: [1.; 3], edge: EDGE });
        }
        missiles(&f, t, o, s);
    }
    glows(r, t, shown, s);
}
