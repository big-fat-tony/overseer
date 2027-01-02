//! Effects as triangles: where every sprite is at a moment, worked out from the time alone. See `ovr_scene::effects`.
use crate::eye::View;
use glam::{EulerRot, Mat3, Quat, Vec2, Vec3};
use ovr_scene::act::Matrix;
use ovr_scene::effects::*;
use ovr_scene::Ground;

/// About so many triangles in one picture; which effects are left out then says `room.rs`.
pub const MOST: usize = 40_000;
/// Points of a ribbon.
const POINTS: usize = 40;
/// Longest side of a triangle that lies on the ground.
const STEP: f32 = 110.;
/// So much nearer to the eye than they are: what lies on the ground, and what flies.
const NEARER: [u8; 2] = [60, 12];
/// The bit of `Corner::what` for what shows only where the ground is seen.
const LIT: u8 = 64;
/// The bit for a shot, which shows a little further.
const FLIES: u8 = 128;
/// The last number of `Corner::more` counts for so many of the one before.
const COARSE: f32 = 16.;
/// A colour of 1 in the files as a [`Corner`] carries it. It can be up to [`BRIGHT`] times as much: a dark picture times that is as light as it should be,
/// and only what comes out of both ends at 1. `mixed.wgsl` has the other way round.
const FULL: f32 = 8191.;
const BRIGHT: f32 = 8.;
/// What reaches deeper under the ground than this is cut off by it, as the lower half of a beam from the sky.
const DEEP: f32 = 200.;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Corner {
    pub at: [f32; 3],
    pub uv: [f32; 2],
    pub second: [f32; 2],
    pub colour: [u16; 4],
    /// Layers of the pictures; bits: 1 adds, 2 solid, 4 the second erodes, 8 there is no second, 16 the picture ends at its edge, 32 the second
    /// one does, [`LIT`], [`FLIES`]; of 127 how much of it goes without light, or [`SHARP`] for what is not [`LIT`], and [`DYED`].
    pub what: [u8; 4],
    /// Of 255: how much is gone, how soft its edge is; how much nearer to the eye it counts, in units and in steps of [`COARSE`].
    pub more: [u8; 4],
}
/// A layer on a body, as the graphics card reads it: the whole body with other pictures.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Skin {
    /// The first bone of the body, with the highest bit where it is seen: as the body itself has it.
    pub bone: u32,
    /// Places in both pictures: at the corner of the body's own picture, and how far they go along it and down.
    pub corner: [f32; 4],
    pub along: [f32; 4],
    pub down: [f32; 4],
    /// As in [`Corner`].
    pub colour: [u16; 4],
    pub what: [u8; 4],
    pub more: [u8; 4],
    /// Light at its edge, and the number the files give with it; 0: none.
    pub rim: [f32; 4],
    /// How far the layer is shifted on the map after it has grown, and how large it is: the body itself is 1.
    pub grown: [f32; 4],
}
/// Triangles that share their corners.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heap {
    pub corners: Vec<Corner>,
    pub order: Vec<u32>,
    /// Where in `order` the triangles of a part begin, and its [`Emitter::order`].
    parts: Vec<(i16, usize, u32)>,
    /// The number of the effect that is put in now.
    pub turn: usize,
}
impl Heap {
    /// What is put in from now on belongs to a part with this order.
    fn begin(&mut self, order: i16) {
        self.parts.push((order, self.turn, self.order.len() as u32));
    }
    /// The triangles of all effects, those of parts with less order first, else by their turn.
    pub fn sorted(&self) -> Vec<u32> {
        let ends = self.parts.iter().skip(1).map(|p| p.2).chain([self.order.len() as u32]);
        let mut parts: Vec<_> = self.parts.iter().zip(ends).map(|(p, end)| ((p.0, p.1), p.2 as usize..end as usize)).collect();
        parts.sort_by_key(|p| p.0);
        parts.into_iter().flat_map(|p| &self.order[p.1]).copied().collect()
    }
    /// `all`: a, b, c, d; the triangles a b c and c b d.
    fn quad(&mut self, all: [Corner; 4]) {
        let n = self.corners.len() as u32;
        self.corners.extend(all);
        self.order.extend([0, 1, 2, 2, 1, 3].map(|i| n + i));
    }
    pub fn triangles(&self) -> usize {
        self.order.len() / 3
    }
}
/// Of the three heaps of an effect: what lies, what flies, and this: what takes light away from the ground.
pub const TAKEN: usize = 2;
/// What does not change for the sprites of an emitter.
struct With<'a> {
    e: &'a Emitter,
    p: &'a Played,
    view: &'a View,
    ground: &'a Ground,
    what: [u8; 4],
    /// Its axes on the map.
    axes: Mat3,
}
struct Sprite {
    at: Vec3,
    /// How it moves, on the map.
    goes: Vec3,
    turn: Mat3,
    roll: f32,
    size: Vec3,
    colour: [f32; 4],
    /// 0-1 of its life; seconds.
    x: f32,
    age: f32,
    seed: u32,
}

/// Where a sprite is in its pictures, and its colour.
struct Paint {
    turn: Vec2,
    scale: Vec2,
    from: Vec2,
    /// Which part of the picture, and how many there are across and down.
    cell: Option<[Vec2; 2]>,
    turn2: Vec2,
    scale2: Vec2,
    from2: Vec2,
    colour: [u16; 4],
    what: [u8; 4],
    more: [u8; 4],
}
impl Paint {
    fn corner(&self, at: Vec3, uv: Vec2) -> Corner {
        self.corner_of_two(at, uv, uv)
    }
    /// The second picture may lie otherwise than the first.
    fn corner_of_two(&self, at: Vec3, uv: Vec2, uv2: Vec2) -> Corner {
        let middle = Vec2::splat(0.5);
        let mut a = self.turn.rotate(uv - middle) * self.scale + middle + self.from;
        if let Some([cell, all]) = self.cell {
            // (half a pixel inside, else its neighbour shows)
            let edge = all / SIDE as f32 * 0.5;
            a = (cell + a.clamp(edge, 1. - edge)) / all;
        }
        let b = self.turn2.rotate(uv2 - middle) * self.scale2 + middle + self.from2;
        Corner { at: at.into(), uv: a.into(), second: b.into(), colour: self.colour, what: self.what, more: self.more }
    }
}

/// How far something has gone that loses `drag` of its speed a second.
fn way(speed: Vec3, gains: Vec3, drag: Vec3, t: f32) -> Vec3 {
    let one = |v: f32, a: f32, d: f32| if d > 1e-3 { (v - a / d) * (1. - (-d * t).exp()) / d + a / d * t } else { v * t + a * t * t / 2. };
    Vec3::new(one(speed.x, gains.x, drag.x), one(speed.y, gains.y, drag.y), one(speed.z, gains.z, drag.z))
}
/// How far from the middle a sprite is that takes others along, so many seconds after the effect began.
fn ridden(r: &Ride, t: f32) -> Vec3 {
    let t = (t - r.since).max(0.);
    let orbit = Vec3::from(r.orbit) * t;
    Quat::from_euler(EulerRot::YXZ, orbit.y, orbit.x, orbit.z) * (Vec3::from(r.offset) + way(r.speed.into(), Vec3::ZERO, r.drag.into(), t))
}
fn pace(speed: Vec3, gains: Vec3, drag: Vec3, t: f32) -> Vec3 {
    let one = |v: f32, a: f32, d: f32| if d > 1e-3 { (v - a / d) * (-d * t).exp() + a / d } else { v + a * t };
    Vec3::new(one(speed.x, gains.x, drag.x), one(speed.y, gains.y, drag.y), one(speed.z, gains.z, drag.z))
}
/// Where in its picture a place of a flat sprite is; x, y: -1 to 1.
fn lying(x: f32, y: f32) -> Vec2 {
    Vec2::new(y + 1., 1. - x) / 2.
}
fn turned(degrees: [f32; 3]) -> Mat3 {
    let [x, y, z] = degrees.map(f32::to_radians);
    Mat3::from_quat(Quat::from_euler(EulerRot::YXZ, y, x, z))
}
/// Axes with z along a way and y as far up as that goes.
fn heading(z: Vec3) -> Mat3 {
    let x = Vec3::Y.cross(z).try_normalize().unwrap_or(Vec3::X);
    Mat3::from_cols(x, z.cross(x), z)
}
/// The axes of what turns towards the eye.
fn facing(how: Facing, v: &View) -> Mat3 {
    match how {
        Facing::All => Mat3::from_cols(v.right, v.up, v.ahead),
        Facing::Around => heading(Vec3::new(-v.right.z, 0., v.right.x)),
    }
}
/// Seconds it has been on its way.
fn moved(p: &Played) -> f32 {
    (p.age - p.over.unwrap_or(0.)).max(1e-3)
}
/// Where it heads now, as fast as it goes: straight on, or down its arc.
fn heads(p: &Played) -> Vec3 {
    let t = moved(p);
    (Vec3::from(p.at) - Vec3::from(p.from)) / t - Vec3::Y * (p.pull / 2. * t)
}
/// The axes of an effect on the map.
fn axes(p: &Played) -> Mat3 {
    let ahead = Vec3::new(p.ahead[0], 0., p.ahead[1]).try_normalize().unwrap_or(Vec3::Z);
    if p.flies {
        // as steep as it flies
        let way = heads(p).try_normalize().filter(|w| w.dot(ahead) > 0.2).unwrap_or(ahead);
        let side = way.cross(Vec3::Y).normalize_or(Vec3::NEG_X);
        Mat3::from_cols(side, way, side.cross(way))
    } else {
        Mat3::from_cols(Vec3::Y.cross(ahead), Vec3::Y, ahead)
    }
}

impl With<'_> {
    fn sprite(&self, k: u32, born: f32, ended: f32, seed: u32) -> Option<Sprite> {
        let (e, p) = (self.e, self.p);
        let seed = mixed(seed, k + 1);
        let life = e.life.at(((born - e.start) / e.lasts.max(1e-3)).min(1.), [1.], |_| chance(seed, 2))[0];
        let age = p.age - born;
        let over = p.age - ended;
        if age < 0. || (life > 0. && age >= life) || over > 0. && over >= e.stays {
            return None;
        }
        // what lives as long as the effect does goes through its colours in that time
        let x = if life > 0. { age / life } else { (age % 1.).clamp(0., 1.) };
        let y = ((born - e.start) / e.lasts.max(1e-3)).min(1.);
        let of = |v: &Value, n: u32, usual: [f32; 3]| Vec3::from(v.at(y, usual, |i| chance(seed, n + i as u32)));
        let [larger, farther] = e.grows_to(p.wide);
        let (mut from, mut speed) = (of(&e.offset, 10, [0.; 3]) * farther, of(&e.speed, 13, [0.; 3]));
        let by = |n: u32| chance(seed, n);
        match &e.spread {
            Spread::Point | Spread::Rides(_) => {}
            Spread::Box(half) => from += Vec3::from(*half) * (Vec3::new(by(20), by(21), by(22)) * 2. - 1.),
            Spread::Round(radius, high) => {
                let (s, c) = (by(20) * std::f32::consts::TAU).sin_cos();
                from += Vec3::new(s * radius, (by(21) - 0.5) * high, c * radius) * Vec3::new(by(22).sqrt(), 1., by(22).sqrt());
            }
            Spread::Turned(all) => {
                for (i, (axis, angle)) in all.iter().enumerate() {
                    let a = angle.at(y, [0.], |_| by(23 + i as u32))[0].to_radians();
                    let q = Quat::from_axis_angle(Vec3::from(*axis).normalize_or(Vec3::Y), a);
                    (from, speed) = (q * from, q * speed);
                }
            }
        }
        let (gains, drag) = (of(&e.gains, 30, [0.; 3]), of(&e.drag, 33, [0.; 3]));
        let (mut local, mut goes) = (from + way(speed, gains, drag, age), pace(speed, gains, drag, age));
        let orbit = of(&e.orbit, 36, [0.; 3]) * age;
        if orbit != Vec3::ZERO {
            let q = Quat::from_euler(EulerRot::YXZ, orbit.y, orbit.x, orbit.z);
            (local, goes) = (q * local, q * goes);
        }
        // (what slides goes on along its places while it lives)
        local += Vec3::from(e.place.at(y + e.slides * age, [0.; 3], |i| chance(seed, 39 + i as u32)));
        let bound = e.bound.at(y, [0.], |_| 0.5)[0].clamp(0., 1.);
        let rides = |t: f32| match &e.spread {
            Spread::Rides(r) => self.origin(t) + self.axes * ridden(r, t) * p.scale,
            _ => self.origin(t),
        };
        let base = rides(born).lerp(rides(p.age), bound);
        let axes = if e.carried.is_some() { self.axes * turned([0., e.round(p.age), 0.]) } else { self.axes };
        let pull = Vec3::from(e.pull);
        // (what has no speed of its own on a missile lies as the missile does)
        let moves = goes.length_squared() > 1e-6;
        let way_of = |goes: Vec3| (axes * goes).try_normalize().unwrap_or(if p.flies { axes.y_axis } else { axes.z_axis });
        let turn = of(&e.turn, 42, [0.; 3]) + of(&e.spin, 45, [0.; 3]) * age + Vec3::from(e.turned(x, life, age, |i| chance(seed, 63 + i as u32)));
        let mut size = of(&e.size, 48, [1.; 3]) * Vec3::from(e.grows.at(x, [1.; 3], |i| chance(seed, 51 + i as u32)));
        if e.even {
            size = Vec3::splat(size.x);
        }
        let (tint, fades) =
            (e.tint.at(y, [1.; 4], |i| chance(seed, 54 + i as u32)), e.fading(chance(seed, 62)).at(x, [1.; 4], |i| chance(seed, 58 + i as u32)));
        let mut colour: [f32; 4] = std::array::from_fn(|i| tint[i] * fades[i]);
        if e.takes() {
            (0..3).for_each(|i| colour[i] = -colour[i]);
        }
        colour = colour.map(|c| c.max(0.));
        if over > 0. {
            colour[3] *= 1. - over / e.stays.max(1e-3);
        }
        colour[3] = colour[3].min(BRIGHT) * p.strength;
        (colour[3] > 0.004 && size.x != 0.).then(|| Sprite {
            at: base + axes * local * p.scale + way(Vec3::ZERO, pull, drag, age),
            goes: axes * goes + pace(Vec3::ZERO, pull, drag, age),
            // (on a missile, what goes at a speed of its own, not just the 1 that says which way it looks, turns inside the missile's axes: the marks
            // behind the minions' shots of both teams lie along the way in the game, though those of one go along it and those of the other to its side)
            turn: if let Some(how) = e.facing {
                facing(how, self.view)
            } else if e.heads && p.flies && speed.length_squared() > 2. && moves {
                axes * heading(goes.normalize())
            } else if e.heads && (moves || !p.flies) {
                heading(way_of(goes))
            } else {
                axes
            } * turned(turn.into()),
            roll: turn.x.to_radians(),
            size: size * p.scale * larger,
            colour,
            x,
            age,
            seed,
        })
    }
    /// Where the effect was so many seconds after it began.
    fn origin(&self, t: f32) -> Vec3 {
        let moved = moved(self.p);
        let t = t.clamp(0., moved);
        Vec3::from(self.p.from).lerp(self.p.at.into(), t / moved) + Vec3::Y * (self.p.pull / 2. * t * (moved - t))
    }
    /// What all corners of a sprite share, worked out once.
    fn paint(&self, s: &Sprite) -> Paint {
        let e = self.e;
        let v = |v: &Value, n: u32, usual: f32| Vec2::from(v.at(0., [usual; 2], |i| chance(s.seed, n + i as u32)));
        let scale = |v: &Value, n: u32| Vec2::from(v.at(s.x, [1.; 2], |i| chance(s.seed, n + i as u32)));
        // (a speed that changes says how fast it was so far, by the share of the life)
        let goes = |v: &Value, n: u32| Vec2::from(v.at(s.x, [0.; 2], |i| chance(s.seed, n + i as u32))) * s.age;
        let turned = |v: &Value, n: u32| Vec2::from_angle(v.at(0., [0.], |_| chance(s.seed, n))[0].to_radians());
        let cell = e.frames.map(|f| {
            let count = f.count.max(1) as u32;
            let first = if f.any { (chance(s.seed, 66) * count as f32) as u32 } else { 0 };
            let gone = if f.rate < 0. { s.x * count as f32 } else { f.rate * s.age } as u32;
            let n = f.first as u32 + (first + gone) % count;
            let (across, down) = (f.across.max(1) as u32, f.down.max(1) as u32);
            [Vec2::new((n % across) as f32, (n / across % down) as f32), Vec2::new(across as f32, down as f32)]
        });
        Paint {
            turn: turned(&e.uv_turn, 72),
            scale: scale(&e.uv_scale, 73),
            from: v(&e.uv_from, 62, 0.) + goes(&e.uv_goes, 64),
            cell,
            turn2: turned(&e.second_turn, 77),
            scale2: scale(&e.second_scale, 75),
            from2: v(&e.second_from, 67, 0.) + goes(&e.second_goes, 69),
            colour: s.colour.map(|c| (c.clamp(0., BRIGHT) * FULL) as u16),
            what: self.what,
            more: [
                (e.gone.at(s.x, [0.], |_| chance(s.seed, 71))[0].clamp(0., 1.) * 255.) as u8,
                (e.feather.clamp(0., 1.) * 255.) as u8,
                NEARER[usize::from(!e.lies)],
                (e.nearer / COARSE).ceil().clamp(0., 255.) as u8,
            ],
        }
    }
    /// A corner a little under the ground counts as near as the ground that is seen there: else the ground would cut a glow off along a straight line.
    fn raised(&self, mut c: Corner) -> Corner {
        let at = Vec3::from(c.at);
        let below = (self.ground.at(at.x, at.z) - at.y).min(DEEP);
        if below > 0. {
            let steep = -(at - self.view.from).normalize_or_zero().y;
            c.more[3] = c.more[3].max((below / steep.max(0.2) / COARSE).ceil().min(255.) as u8);
        }
        c
    }
    fn quad(&self, s: &Sprite, middle: Vec3, right: Vec3, up: Vec3, out: &mut Heap) {
        let paint = self.paint(s);
        let c = |x: f32, y: f32| self.raised(paint.corner(middle + right * x + up * y, Vec2::new(x + 1., 1. - y) / 2.));
        out.quad([c(-1., 1.), c(1., 1.), c(-1., -1.), c(1., -1.)]);
    }
    /// One that lies in its axes: the right of its picture goes along y, the top along x.
    fn sheet(&self, s: &Sprite, right: Vec3, up: Vec3, out: &mut Heap) {
        let paint = self.paint(s);
        let c = |x: f32, y: f32| self.raised(paint.corner(s.at + right * x + up * y, lying(x, y)));
        out.quad([c(-1., 1.), c(1., 1.), c(-1., -1.), c(1., -1.)]);
    }
    /// The same, following the ground.
    fn cloth(&self, s: &Sprite, right: Vec3, up: Vec3, out: &mut Heap) {
        let n = ((right.length().max(up.length()) * 2. / STEP).ceil() as usize).clamp(1, 7);
        let paint = self.paint(s);
        let high = (s.at.y - self.p.up - self.ground.at(s.at.x, s.at.z)).clamp(3., 20.) + self.p.up;
        let c = |i: usize, j: usize| {
            let (x, y) = (i as f32 / n as f32 * 2. - 1., 1. - j as f32 / n as f32 * 2.);
            let mut at = s.at + right * x + up * y;
            at.y = self.ground.at(at.x, at.z) + high;
            paint.corner(at, lying(x, y))
        };
        let first = out.corners.len() as u32;
        let row = n as u32 + 1;
        out.corners.extend((0..=n).flat_map(|i| (0..=n).map(move |j| (i, j))).map(|(i, j)| c(i, j)));
        for i in 0..n as u32 {
            for j in 0..n as u32 {
                let a = first + i * row + j;
                out.order.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]);
            }
        }
    }
    /// A quad around a line, its broad side to the eye.
    fn around(&self, s: &Sprite, middle: Vec3, along: Vec3, wide: f32, out: &mut Heap) {
        let side = along.cross(self.view.from - middle).try_normalize().unwrap_or(self.view.right);
        self.quad(s, middle, -side * wide, along, out);
    }
    /// Pieces between points, each with its width and how far along the picture it is. The width of the picture of a trail goes along the way, that
    /// of a beam across it.
    /// Where the first picture of a beam begins anew after a while, the second lies once along all of it: it is there to soften both ends.
    fn ribbon(&self, points: &[(Sprite, f32)], out: &mut Heap) {
        let trail = matches!(self.e.form, Form::Trail(_));
        let once = !trail && matches!(self.e.second, Some((_, Second::Multiplies)));
        let uv = |side: f32, along: f32| if trail { Vec2::new(along, side) } else { Vec2::new(side, along) };
        let side = |i: usize| {
            let (a, b) = (points[i.saturating_sub(1)].0.at, points[(i + 1).min(points.len() - 1)].0.at);
            (b - a).cross(self.view.from - points[i].0.at).normalize_or_zero()
        };
        let row = |i: usize| {
            let (s, v) = &points[i];
            let w = side(i) * s.size.x;
            let paint = self.paint(s);
            let v2 = if once { i as f32 / (points.len() - 1) as f32 } else { *v };
            [(-w, 0.), (w, 1.)].map(|(w, side)| paint.corner_of_two(s.at + w, uv(side, *v), uv(side, v2)))
        };
        let first = out.corners.len() as u32;
        out.corners.extend((0..points.len()).flat_map(row));
        out.order.extend((1..points.len() as u32).flat_map(|i| [0, 1, 2, 2, 1, 3].map(|k| first + (i - 1) * 2 + k)));
    }
    fn draw(&self, s: Sprite, meshes: &[Shell], out: &mut Heap) {
        let v = self.view;
        match self.e.form {
            Form::Face => {
                let (sin, cos) = s.roll.sin_cos();
                let (right, up) = (v.right * cos + v.up * sin, v.up * cos - v.right * sin);
                self.quad(&s, s.at, right * s.size.x, up * s.size.y, out);
            }
            Form::Along(k) => {
                let way = s.goes.try_normalize().or_else(|| self.p.flies.then(|| axes(self.p).y_axis)).unwrap_or(s.turn.y_axis);
                let long = if k > 0. { s.size.y * (k * s.goes.length()).max(1.) } else { s.size.y };
                self.around(&s, s.at, way * long, s.size.x, out);
            }
            Form::Flat => {
                let (right, up) = (s.turn.x_axis * s.size.x, s.turn.y_axis * s.size.y);
                if self.e.lies && s.turn.z_axis.y.abs() > 0.8 {
                    self.cloth(&s, right, up, out);
                } else {
                    self.sheet(&s, right, up, out);
                }
            }
            Form::Ray => {
                let z = s.turn.z_axis;
                self.around(&s, s.at + z * (s.size.z + s.size.y / 2.), z * s.size.y / 2., s.size.x, out);
            }
            Form::Mesh(i) => {
                let Some(m) = meshes.get(i as usize) else { return };
                self.mesh(&s, m, |p| s.at + s.turn * (p * s.size), 1., out);
            }
            Form::Chain(i) => {
                let Some(m) = meshes.get(i as usize) else { return };
                let (a, b) = (Vec3::from(self.p.tied), s.at);
                let (low, high) = m.posed(s.age).iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min((*p).into()), h.max((*p).into())));
                let axis = (high - low).max_position();
                let way = (b - a).normalize_or(Vec3::Z);
                let side = way.cross(Vec3::Y).normalize_or(Vec3::X);
                let up = side.cross(way);
                let at = |p: Vec3| {
                    let k = (p[axis] - low[axis]) / (high[axis] - low[axis]).max(1e-3);
                    a.lerp(b, k) + (side * p[(axis + 1) % 3] + up * p[(axis + 2) % 3]) * s.size.x
                };
                // (`side` lies the other way than in the file)
                self.mesh(&s, m, at, -1., out);
            }
            Form::Beam(tile) => {
                let (a, b) = (Vec3::from(self.p.tied), s.at);
                let long = if tile > 1. { a.distance(b) / tile } else { 1. };
                let end = |at: Vec3, v: f32| (Sprite { at, ..Sprite { ..s } }, v);
                self.ribbon(&[end(b, 0.), end(a, long)], out);
            }
            Form::Trail(_) => {}
        }
    }
    /// `front`: 1, or -1 where `place` mirrors it. A size below nothing turns the other side to the eye, as in the game.
    fn mesh(&self, s: &Sprite, m: &Shell, place: impl Fn(Vec3) -> Vec3, front: f32, out: &mut Heap) {
        let paint = self.paint(s);
        let first = out.corners.len();
        out.corners.extend(m.posed(s.age).iter().zip(&m.uv).enumerate().map(|(i, (p, uv))| {
            let mut c = paint.corner(place((*p).into()), (*uv).into());
            c.colour[3] = (c.colour[3] as f32 * m.solid_at(i)) as u16;
            c
        }));
        if let Some((narrow, light)) = self.e.edge.filter(|_| self.e.second.is_none()) {
            self.shine(&mut out.corners[first..], &m.corners, narrow, packed(light));
        }
        let all = &out.corners[first..];
        let faces = m.corners.as_chunks::<3>().0;
        let order = |i: u16| first as u32 + i as u32;
        // (looked up once for the whole mesh: what has both sides and no wrong number goes in as it is)
        let right = (faces.as_flattened().iter().fold(0, |most, i| most.max(*i)) as usize) < all.len();
        let shows = |f: &[u16; 3]| {
            if !right && f.iter().any(|i| *i as usize >= all.len()) {
                return false;
            }
            let [a, b, c] = f.map(|i| Vec3::from(all[i as usize].at));
            !self.e.one_sided || (b - a).cross(c - a).dot(self.view.from - a) * front > 0.
        };
        if self.e.mix == Mix::Adds {
            if right && !self.e.one_sided {
                return out.order.extend(faces.as_flattened().iter().map(|i| order(*i)));
            }
            // (each is written, and the next one over it if it does not show: that costs less than a list that grows)
            let mut n = out.order.len();
            out.order.resize(n + faces.len() * 3, 0);
            for f in faces {
                out.order[n..n + 3].copy_from_slice(&f.map(order));
                n += 3 * usize::from(shows(f));
            }
            return out.order.truncate(n);
        }
        // nothing here is told how far away it is: the farthest first
        let far: Vec<f32> = all.iter().map(|c| Vec3::from(c.at).dot(self.view.ahead)).collect();
        let mut keys: Vec<u64> = Vec::with_capacity(faces.len());
        let shown = faces.iter().enumerate().filter(|(_, f)| shows(f));
        keys.extend(shown.map(|(n, f)| u64::from(nearness(f.iter().map(|i| far[*i as usize]).sum())) << 32 | n as u64));
        keys.sort_unstable();
        out.order.extend(keys.iter().flat_map(|k| faces[*k as u32 as usize].map(order)));
    }
    /// Light at the edge of a mesh: the more of it, the more its surface turns away from the eye. It goes along in the place of the second picture.
    fn shine(&self, all: &mut [Corner], faces: &[u16], narrow: f32, light: f32) {
        let mut up = vec![Vec3::ZERO; all.len()];
        for f in faces.as_chunks::<3>().0.iter().map(|f| f.map(usize::from)).filter(|f| f.iter().all(|i| *i < all.len())) {
            let [a, b, c] = f.map(|i| Vec3::from(all[i].at));
            f.iter().for_each(|i| up[*i] += (b - a).cross(c - a));
        }
        for (c, up) in all.iter_mut().zip(up) {
            let to_eye = (self.view.from - Vec3::from(c.at)).normalize_or_zero();
            let turned = (1. - up.normalize_or_zero().dot(to_eye).abs()).clamp(0., 1.);
            c.second = [turned.powf(narrow), light];
            c.what[2] |= EDGE;
        }
    }
}
/// Of the bits of a [`Corner`]: a second picture that takes pieces out, and that there is none. Both together: light at its edge, how much and which,
/// lies in the place of the second picture.
const EDGE: u8 = 4 | 8;
/// The highest bit of the last of the four: it changes its colour as its file says.
const DYED: u8 = 128;
/// The same: its first picture is drawn from the largest level alone.
const SHARP: u8 = 1;
/// A colour in one number that a corner can carry, 64 steps for each part of it; `effect_f` takes it apart.
fn packed(light: [f32; 3]) -> f32 {
    light.iter().fold(0., |n, c| n * 64. + (c.clamp(0., 1.) * 63.).round())
}
fn bits(e: &Emitter, second: Option<Second>) -> u8 {
    // (1 and 2 together: it covers and glows)
    let glows = e.glows && e.mix == Mix::Covers;
    let all = [
        (1, glows || e.mix == Mix::Adds),
        (2, glows || e.mix == Mix::Solid),
        (4, second == Some(Second::Erodes)),
        (8, second.is_none()),
        (16, e.clamp),
        (32, e.second_clamp),
    ];
    all.iter().filter(|b| b.1).map(|b| b.0).sum()
}
/// Layers of one kind on a body at once, at most.
const COATS: usize = 3;
/// The body itself: no other place, as large as it is.
const AS_IT_IS: [f32; 4] = [0., 0., 0., 1.];
/// A layer grows from the feet of who wears it, and then lies where the effect has it: so one that begins below the body looks out of it only as it grows.
fn grown(feet: Vec3, at: Vec3, size: f32) -> [f32; 4] {
    (at - feet * size).extend(size).to_array()
}
/// The layers of an effect that lie on the body of who wears it, each with the number of its [`Coat`]. `bone`: see [`Skin`]; `alpha`: how solid the
/// body is, and no layer is more so.
pub fn coats(
    p: &Played,
    file: &Effects,
    (bone, alpha): (u32, f32),
    layer: &mut dyn FnMut(u16) -> Option<u8>,
    (view, ground): (&View, &Ground),
    out: &mut Vec<(usize, Skin)>,
) {
    let ended = p.over.map_or(f32::MAX, |o| p.age - o);
    for (i, coat) in file.coats.iter().enumerate().filter(|c| c.1.effect == p.effect) {
        let e = &coat.emitter;
        let seed = mixed(p.seed, i as u32 + 1);
        let births = births(e, seed, p.age, ended);
        if births.is_empty() {
            continue;
        }
        let Some(own) = layer(e.picture) else { continue };
        let second = e.second.and_then(|(n, how)| Some((layer(n)?, how)));
        let w = With { e, p, view, ground, what: [own, second.map_or(0, |s| s.0), bits(e, second.map(|s| s.1)), 0], axes: axes(p) };
        for mut s in births.iter().rev().filter_map(|(k, b)| w.sprite(*k, *b, ended, seed)).take(COATS) {
            s.colour[3] *= alpha;
            let paint = w.paint(&s);
            let at = |x: f32, y: f32| {
                let c = paint.corner(Vec3::ZERO, Vec2::new(x, y));
                [c.uv[0], c.uv[1], c.second[0], c.second[1]]
            };
            let corner = at(0., 0.);
            let to = |b: [f32; 4]| std::array::from_fn(|i| b[i] - corner[i]);
            let rim = coat.rim.map_or([0.; 4], |(narrow, [r, g, b])| [r, g, b, narrow]);
            let (along, down) = (to(at(1., 0.)), to(at(0., 1.)));
            // (only one whose file gives it a place of its own: in stills all others looked right as large as the body)
            let own = e.place.numbers.iter().any(|v| *v != 0.);
            let grown = if own { grown(p.at.into(), s.at, s.size.x / p.scale) } else { AS_IT_IS };
            out.push((i, Skin { bone, corner, along, down, colour: paint.colour, what: paint.what, more: paint.more, rim, grown }));
        }
    }
}
/// Smaller the farther away: whole numbers are sorted much faster than the distances, and with a face's number behind them.
fn nearness(far: f32) -> u32 {
    let bits = far.to_bits();
    if bits >> 31 == 0 {
        !(bits | 1 << 31)
    } else {
        bits
    }
}
/// `layer`: where a picture of the file is; None: nowhere, then what needs it is left out.
pub fn add(p: &Played, file: &Effects, layer: &mut dyn FnMut(u16) -> Option<u8>, view: &View, ground: &Ground, out: &mut [Heap; 3]) {
    add_in(p, axes(p), file, layer, view, ground, out);
}
/// The same of what goes with a bone and turns with it. `bone`: from its axes to the map; how large it is does not count.
pub fn add_on(p: &Played, bone: &Matrix, file: &Effects, layer: &mut dyn FnMut(u16) -> Option<u8>, view: &View, ground: &Ground, out: &mut [Heap; 3]) {
    let [x, y, z, at] = [0, 1, 2, 3].map(|i| Vec3::new(bone[i], bone[i + 4], bone[i + 8]));
    let p = Played { from: at.into(), at: at.into(), ..p.clone() };
    let axes = Mat3::from_cols(x.normalize_or(Vec3::X), y.normalize_or(Vec3::Y), z.normalize_or(Vec3::Z));
    add_in(&p, axes, file, layer, view, ground, out);
}
fn add_in(p: &Played, own: Mat3, file: &Effects, layer: &mut dyn FnMut(u16) -> Option<u8>, view: &View, ground: &Ground, out: &mut [Heap; 3]) {
    let Some(effect) = file.effects.get(p.effect as usize) else { return };
    let ended = p.over.map_or(f32::MAX, |o| p.age - o);
    for (i, e) in effect.emitters.iter().enumerate() {
        let seed = mixed(p.seed, i as u32 + 1);
        let births = births(e, seed, p.age, ended);
        if births.is_empty() {
            continue;
        }
        let Some(first) = layer(e.picture) else { continue };
        let second = e.second.and_then(|(n, how)| Some((layer(n)?, how)));
        let bits = bits(e, second.map(|s| s.1));
        let turned = if e.upright { Mat3::IDENTITY } else { own };
        let w = With {
            e,
            p,
            view,
            ground,
            what: [
                first,
                second.map_or(0, |s| s.0),
                bits | if p.lit > 0. { LIT } else { 0 } | if p.flies { FLIES } else { 0 },
                if p.lit > 0. { (p.lit * 127.) as u8 } else { u8::from(e.sharp) * SHARP } | if e.dyed { DYED } else { 0 },
            ],
            axes: turned,
        };
        let to = &mut out[if e.takes() { TAKEN } else { usize::from(!e.lies) }];
        to.begin(e.order);
        let sprites = births.iter().filter_map(|(k, b)| w.sprite(*k, *b, ended, seed));
        if let Form::Trail(tile) = e.form {
            let all: Vec<Sprite> = sprites.collect();
            let skip = all.len().div_ceil(POINTS).max(1);
            let mut points: Vec<(Sprite, f32)> = vec![];
            let last = all.len().saturating_sub(1);
            for (_, s) in all.into_iter().enumerate().filter(|(n, _)| (last - n).is_multiple_of(skip)) {
                let gone = points.last().map_or(0., |(l, v)| v + l.at.distance(s.at));
                points.push((s, gone));
            }
            if points.len() < 2 {
                continue;
            }
            // the picture begins at its head
            let whole = points.last().map_or(1., |p| p.1).max(1e-3);
            points.iter_mut().for_each(|p| p.1 = (whole - p.1) / if tile > 1. { tile } else { whole });
            w.ribbon(&points, to);
        } else {
            sprites.for_each(|s| w.draw(s, &file.meshes, to));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn played(age: f32, over: Option<f32>) -> Played {
        Played {
            file: String::new(),
            effect: 0,
            seed: 7,
            age,
            over,
            from: [0., 100., 0.],
            at: [0., 100., 1000.],
            ahead: [0., 1.],
            pull: 0.,
            flies: true,
            tied: [0.; 3],
            strength: 1.,
            mine: false,
            scale: 1.,
            wide: 0.,
            lit: 0.,
            of: None,
            worn: None,
            bone: 0,
            up: 0.,
        }
    }
    fn drawn(e: Emitter, p: &Played) -> Vec<Corner> {
        drawn_with(vec![], e, p)
    }
    fn drawn_with(meshes: Vec<Shell>, e: Emitter, p: &Played) -> Vec<Corner> {
        let ground = Ground { low: [0.; 2], cell: 1000., width: 2, height: 2, heights: vec![0.; 4], cells: vec![] };
        let file = Effects { effects: vec![Effect { emitters: vec![e], lasts: 9., fades: 1., faint: false }], meshes, ..Default::default() };
        let mut out = <[Heap; 3]>::default();
        add(p, &file, &mut |_| Some(0), &View::new(&crate::eye::usual([0.; 3]), (100, 100)), &ground, &mut out);
        out.iter().flat_map(|h| h.order.iter().map(|i| h.corners[*i as usize])).collect()
    }
    fn dots() -> Emitter {
        Emitter { lasts: f32::MAX, rate: Value::still(&[10.]), life: Value::still(&[0.35]), size: Value::still(&[10.; 3]), ..Default::default() }
    }
    #[test]
    fn what_has_more_order_lies_over_what_has_less_of_any_effect() {
        let mut h = Heap::default();
        for (order, turn, n) in [(100, 0, 0), (-90, 1, 1), (0, 4, 2), (-90, 3, 3), (0, 2, 4)] {
            h.turn = turn;
            h.begin(order);
            h.order.extend([n; 3]);
        }
        assert_eq!(h.sorted().iter().step_by(3).copied().collect::<Vec<_>>(), [1, 3, 4, 2, 0]);
    }
    #[test]
    fn who_is_drawn_goes_by_distance_and_what_lies_over_what_by_order() {
        let at = |x: f32, mine| Played { at: [x, 0., 0.], from: [x, 0., 0.], mine, ..played(1., None) };
        // (effect: how far, whether ones own, the order of its parts)
        let all = [(900., false, [5, 9]), (100., false, [9, 0]), (400., false, [0, 9]), (300., true, [5, 0])];
        let stage: Vec<_> = all.iter().enumerate().map(|(i, a)| Played { seed: i as u32, ..at(a.0, a.1) }).collect();
        let drawn = |each: usize| {
            let (mut room, mut h) = (crate::room::Room::default(), Heap::default());
            for turn in room.turns(&stage, [0.; 2]) {
                if room.takes(turn, &stage[turn], h.triangles()) {
                    h.turn = turn;
                    for order in all[turn].2 {
                        h.begin(order);
                        h.order.extend(std::iter::repeat_n(turn as u32 * 10 + order as u32, each * 3));
                    }
                }
            }
            let mut out = h.sorted();
            out.dedup();
            out
        };
        assert_eq!(drawn(1), [10, 20, 30, 5, 35, 9, 19, 29], "all of them: by order, then as they are in the stage");
        // (ones own, the nearest and the next fill it: the farthest is missing, the others lie as before)
        assert_eq!(drawn(MOST / 6 + 1), [10, 20, 30, 35, 19, 29]);
    }
    #[test]
    fn what_turns_towards_the_eye_has_its_axes_whoever_it_is_on() {
        let v = View::new(&ovr_scene::stage::Eye { yaw: 1., ..crate::eye::usual([0.; 3]) }, (100, 100));
        let near = |a: Vec3, b: Vec3| assert!(a.distance(b) < 1e-4, "{a} {b}");
        let (all, around) = (facing(Facing::All, &v), facing(Facing::Around, &v));
        near(all.z_axis, v.ahead);
        near(all.x_axis, v.right);
        near(around.x_axis, v.right);
        near(around.y_axis, Vec3::Y);
        near(around.z_axis, Vec3::new(v.ahead.x, 0., v.ahead.z).normalize());
    }
    #[test]
    fn a_picture_grows_over_the_life_of_what_shows_it() {
        // (one that lives 1 s; the smaller the number, the less of the picture goes over it)
        let e = Emitter {
            form: Form::Flat,
            burst: true,
            lasts: 1.,
            life: Value::still(&[1.]),
            uv_scale: Value { times: vec![0., 0.5], numbers: vec![2., 0.1, 2., 1.], chance: vec![] },
            ..dots()
        };
        let high = |age: f32| {
            let v: Vec<f32> = drawn(e.clone(), &played(age, None)).iter().map(|c| c.uv[1]).collect();
            v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min)
        };
        assert!((high(0.25) - 0.55).abs() < 1e-3 && (high(0.6) - 1.).abs() < 1e-3, "{} {}", high(0.25), high(0.6));
    }
    #[test]
    fn what_is_carried_stands_and_goes_round_with_it() {
        // (one that stays 10 before the middle; the second time a quarter further round, half of it by standing so and half in 1 s)
        let e = Emitter { offset: Value::still(&[0., 0., 10.]), bound: Value::still(&[1.]), life: Value::still(&[-1.]), burst: true, ..dots() };
        let p = Played { flies: false, from: [0.; 3], at: [0.; 3], ..played(1., None) };
        let middle = |e: Emitter| {
            let v = drawn(e, &p);
            v.iter().fold(Vec3::ZERO, |a, c| a + Vec3::from(c.at)) / v.len() as f32
        };
        let (own, round) =
            (middle(Emitter { rate: Value::still(&[1.]), ..e.clone() }), middle(Emitter { rate: Value::still(&[1.]), carried: Some((45., 45., 0.)), ..e }));
        assert!(own.distance(Vec3::new(0., 0., 10.)) < 0.1 && round.distance(Vec3::new(10., 0., 0.)) < 0.1, "{own} {round}");
    }
    #[test]
    fn what_slides_goes_on_to_its_last_place_while_it_lives() {
        // (from 50 ahead to 130 behind in the first tenth of its 2 s)
        let place = Value { times: vec![0., 0.1], numbers: vec![0., 0., 50., 0., 0., -130.], chance: vec![] };
        let e = Emitter { place, bound: Value::still(&[1.]), life: Value::still(&[2.]), rate: Value::still(&[1.]), burst: true, ..dots() };
        let far = |slides: f32, age: f32| {
            let v = drawn(Emitter { slides, ..e.clone() }, &Played { flies: false, from: [0.; 3], at: [0.; 3], ..played(age, None) });
            (v.iter().map(|c| c.at[2]).sum::<f32>() / v.len() as f32).round()
        };
        assert_eq!([far(0.5, 0.), far(0.5, 0.1), far(0.5, 0.2), far(0.5, 1.5), far(0., 1.5)], [50., -40., -130., -130., 50.]);
    }
    #[test]
    fn a_ring_is_as_large_as_whom_it_is_on() {
        let e = Emitter { form: Form::Flat, burst: true, size: Value::still(&[2.; 3]), grown: Some((Some(0.1), None)), ..dots() };
        let across = |wide| {
            let all = drawn(e.clone(), &Played { wide, ..played(0.1, None) });
            (0..3).map(|k| all.iter().map(|c| c.at[k]).fold(f32::MIN, f32::max) - all.iter().map(|c| c.at[k]).fold(f32::MAX, f32::min)).fold(0., f32::max)
        };
        assert!((across(250.) / across(0.) - 25.).abs() < 0.01 && (across(125.) / across(0.) - 12.5).abs() < 0.01);
    }
    #[test]
    fn a_mesh_shines_where_it_turns_away_from_the_eye() {
        // (one side lies on the ground, the other stands beside it along the way the eye looks)
        let m = Shell {
            at: vec![[0., 0., 0.], [0., 0., 9.], [9., 0., 0.], [0., 0., 0.], [0., 9., 0.], [0., 0., 9.]],
            uv: vec![[0.; 2]; 6],
            corners: (0..6).collect(),
            ..Default::default()
        };
        let e = Emitter { form: Form::Mesh(0), burst: true, edge: Some((1., [1., 0., 1.])), ..dots() };
        let all = drawn_with(vec![m.clone()], e.clone(), &played(0.1, None));
        assert!(all.iter().all(|c| c.what[2] & EDGE == EDGE && c.second[1] == packed([1., 0., 1.])));
        assert!(all[0].second[0] < 0.5 && all[3].second[0] > 0.9, "{} {}", all[0].second[0], all[3].second[0]);
        // with a second picture there is no room for it
        let two = drawn_with(vec![m], Emitter { second: Some((1, Second::Multiplies)), ..e }, &played(0.1, None));
        assert!(two.iter().all(|c| c.what[2] & EDGE == 0));
    }
    #[test]
    fn a_sharp_picture_says_so_where_no_light_falls_on_it() {
        let what = |sharp, lit| drawn_with(vec![], Emitter { sharp, dyed: true, burst: true, rate: Value::still(&[1.]), ..dots() }, &Played { lit, ..played(0.1, None) })[0].what[3];
        assert_eq!([what(false, 0.), what(true, 0.), what(true, 1.)], [DYED, DYED | SHARP, DYED | 127]);
    }
    #[test]
    fn light_with_less_than_no_colour_is_taken_from_the_ground() {
        let one = |fades: &[f32]| {
            let e = Emitter { fades: Value::still(fades), burst: true, lies: true, ..dots() };
            let file = Effects { effects: vec![Effect { emitters: vec![e], lasts: 9., fades: 0., faint: false }], ..Default::default() };
            let ground = Ground { low: [0.; 2], cell: 1000., width: 2, height: 2, heights: vec![0.; 4], cells: vec![] };
            let mut out = <[Heap; 3]>::default();
            add(&played(0.1, None), &file, &mut |_| Some(0), &View::new(&crate::eye::usual([0.; 3]), (100, 100)), &ground, &mut out);
            out.map(|h| h.corners.first().map(|c| c.colour))
        };
        assert_eq!(one(&[0., 1., 0., 1.]), [Some([0, 8191, 0, 8191]), None, None]);
        // (as light as the record says, for a dark picture)
        assert_eq!(one(&[0., 2., 9., 1.]), [Some([0, 16382, 65528, 8191]), None, None]);
        assert_eq!(one(&[0., -1., 0., 1.]), [None, None, Some([0, 8191, 0, 8191])]);
    }
    #[test]
    fn what_another_sprite_takes_along_circles_with_it() {
        let r = Ride { offset: [0., 0., 10.], speed: [0., 0., 10.], drag: [0.; 3], orbit: [0., std::f32::consts::PI, 0.], since: 1. };
        assert_eq!([0.5, 1., 2., 3.].map(|t| ridden(&r, t).round().to_array()), [[0., 0., 10.], [0., 0., 10.], [0., 0., -20.], [0., 0., 30.]]);
        // the middle of one sprite in the air, 500 along its way
        let e = Emitter { spread: Spread::Rides(Ride { offset: [0., 50., 0.], ..Default::default() }), bound: Value::still(&[1.]), burst: true, ..dots() };
        let middle = |e| {
            let v = drawn(e, &played(0.2, None));
            (v.iter().map(|c| c.at[2]).sum::<f32>() / v.len() as f32).round()
        };
        assert_eq!(middle(e.clone()) - middle(Emitter { spread: Spread::Point, ..e }), 50.);
    }
    #[test]
    fn what_goes_with_a_bone_is_where_the_bone_is_and_turns_with_it() {
        // (it stands 50 high, twice as large, and its z looks along the x of the map)
        let bone = [0., 0., 2., 7., 0., 2., 0., 50., -2., 0., 0., 9.];
        let e = Emitter { offset: Value::still(&[0., 0., 10.]), burst: true, ..dots() };
        let file = Effects { effects: vec![Effect { emitters: vec![e], lasts: 9., fades: 0., faint: false }], ..Default::default() };
        let ground = Ground { low: [0.; 2], cell: 1000., width: 2, height: 2, heights: vec![0.; 4], cells: vec![] };
        let mut out = <[Heap; 3]>::default();
        let p = Played { flies: false, ..played(0.1, None) };
        add_on(&p, &bone, &file, &mut |_| Some(0), &View::new(&crate::eye::usual([0.; 3]), (100, 100)), &ground, &mut out);
        let all: Vec<Vec3> = out.iter().flat_map(|h| h.corners.iter().map(|c| c.at.into())).collect();
        assert_eq!((all.iter().sum::<Vec3>() / all.len() as f32).round().to_array(), [17., 50., 9.]);
    }
    /// How many corners are drawn of a mesh with one side, whose only face looks up.
    fn sides(e: Emitter, p: &Played, bone: Option<[f32; 3]>) -> usize {
        let (x, z) = ([9., 0., 0.], [0., 0., 90.]);
        let flat = Shell { at: vec![[0.; 3], z, x], uv: vec![[0.; 2]; 3], corners: vec![0, 1, 2], ..Default::default() };
        let e = Emitter { form: if e.form == Form::Chain(0) { e.form } else { Form::Mesh(0) }, burst: true, rate: Value::still(&[1.]), one_sided: true, ..e };
        let Some([x, y, z]) = bone else { return drawn_with(vec![flat], e, p).len() };
        let file = Effects { effects: vec![Effect { emitters: vec![e], lasts: 9., fades: 1., faint: false }], meshes: vec![flat], ..Default::default() };
        let ground = Ground { low: [0.; 2], cell: 1000., width: 2, height: 2, heights: vec![0.; 4], cells: vec![] };
        let (view, mut out) = (View::new(&crate::eye::usual([0.; 3]), (100, 100)), <[Heap; 3]>::default());
        add_on(p, &[x, 0., 0., 0., 0., y, 0., 0., 0., 0., z, 0.], &file, &mut |_| Some(0), &view, &ground, &mut out);
        out.iter().map(|h| h.order.len()).sum()
    }
    #[test]
    fn of_a_mesh_with_one_side_only_what_looks_to_the_eye_is_drawn() {
        let still = Played { flies: false, ..played(0.1, None) };
        let turned = |turn: [f32; 3]| sides(Emitter { turn: Value::still(&turn), ..dots() }, &still, None);
        assert_eq!([[0.; 3], [0., 90., 0.], [180., 0., 0.], [0., 0., 180.]].map(turned), [3, 3, 0, 0]);
        // without a word about it both are there
        let m = Shell { at: vec![[0.; 3], [0., 0., 9.], [9., 0., 0.]], uv: vec![[0.; 2]; 3], corners: vec![0, 1, 2, 0, 2, 1], ..Default::default() };
        let both =
            |one_sided| drawn_with(vec![m.clone()], Emitter { form: Form::Mesh(0), burst: true, rate: Value::still(&[1.]), one_sided, ..dots() }, &still).len();
        assert_eq!([false, true].map(both), [6, 3]);
    }
    #[test]
    fn a_mirrored_size_or_bone_turns_the_other_side_of_a_mesh_to_the_eye() {
        let still = Played { flies: false, ..played(0.1, None) };
        let size = |size: [f32; 3]| sides(Emitter { size: Value::still(&size), ..dots() }, &still, None);
        assert_eq!([[1.; 3], [-1., 1., 1.], [1., 1., -1.], [-1., 1., -1.]].map(size), [3, 0, 0, 3]);
        assert_eq!([[1.; 3], [-1., 1., 1.], [-1., 1., -1.]].map(|b| sides(dots(), &still, Some(b))), [3, 0, 3]);
    }
    #[test]
    fn the_triangles_of_a_mesh_are_those_that_one_looks_up_one_by_one() {
        // a ball with both sides of some faces, its middle away from ours; what the last face names is not there
        let (round, high) = (12u16, 7u16);
        let at = |i: u16| {
            let (a, b) = ((i % round) as f32 * 0.55, (i / round) as f32 * 0.5);
            [a.cos() * b.sin() * 40. + 15., b.cos() * 30., a.sin() * b.sin() * 50. - 9.]
        };
        let near = |i: u16| [[i, i + 1, i + round], [i + 1, i + round + 1, i + round], [i + round, i + 1, i]];
        let faces: Vec<[u16; 3]> = (0..round * (high - 1) - 1).flat_map(near).chain([[0, 1, round * high], [2, 3, 20]]).collect();
        let whole = faces.iter().filter(|f| f.iter().all(|i| *i < round * high)).copied().collect::<Vec<_>>();
        let (view, ground) = (View::new(&crate::eye::usual([0.; 3]), (100, 100)), Ground { low: [0.; 2], cell: 1000., width: 2, height: 2, heights: vec![0.; 4], cells: vec![] });
        let p = played(0.1, None);
        for (faces, one_sided, mix, front) in [&faces, &whole]
            .into_iter()
            .flat_map(|f| [false, true].map(|s| (f, s)))
            .flat_map(|(f, s)| [Mix::Adds, Mix::Covers].map(|m| (f, s, m)))
            .flat_map(|(f, s, m)| [1., -1.].map(|k| (f, s, m, k)))
        {
            let m = Shell { at: (0..round * high).map(at).collect(), uv: vec![[0.; 2]; (round * high) as usize], corners: faces.concat(), ..Default::default() };
            let e = Emitter { one_sided, mix, ..dots() };
            let w = With { e: &e, p: &p, view: &view, ground: &ground, what: [0; 4], axes: Mat3::IDENTITY };
            let s = Sprite { at: Vec3::ZERO, goes: Vec3::ZERO, turn: Mat3::IDENTITY, roll: 0., size: Vec3::ONE, colour: [1.; 4], x: 0., age: 0., seed: 1 };
            // (something is there before it)
            let mut out = Heap { corners: vec![w.paint(&s).corner(Vec3::ZERO, Vec2::ZERO); 5], order: vec![4, 2, 0], ..Default::default() };
            w.mesh(&s, &m, |p| p, front, &mut out);
            let all = &out.corners[5..];
            let place = |i: u16| Vec3::from(all[i as usize].at);
            let shows = |f: &[u16; 3]| {
                let [a, b, c] = f.map(place);
                !one_sided || (b - a).cross(c - a).dot(view.from - a) * front > 0.
            };
            let mut old: Vec<&[u16; 3]> = faces.iter().filter(|f| f.iter().all(|i| (*i as usize) < all.len()) && shows(f)).collect();
            assert!(!old.is_empty() && (old.len() < whole.len()) == one_sided);
            if mix != Mix::Adds {
                old.sort_by_key(|f| nearness(f.iter().map(|i| place(*i).dot(view.ahead)).sum()));
            }
            let old: Vec<u32> = [4, 2, 0].into_iter().chain(old.into_iter().flatten().map(|i| 5 + *i as u32)).collect();
            assert!(out.order == old, "one side {one_sided}, {mix:?}, {front}");
        }
    }
    #[test]
    fn our_own_axes_never_mirror_a_mesh() {
        let v = View::new(&crate::eye::usual([0.; 3]), (100, 100));
        let (flies, stands) = (played(0.1, None), Played { flies: false, ..played(0.1, None) });
        let all = [facing(Facing::All, &v), facing(Facing::Around, &v), heading(Vec3::new(3., 4., 1.).normalize()), axes(&flies), axes(&stands)];
        assert!(all.iter().all(|m| (m.determinant() - 1.).abs() < 0.01), "{all:?}");
        // (between two places it is turned by hand)
        let far = Played { tied: [0., 100., -900.], ..stands };
        assert_eq!(sides(Emitter { form: Form::Chain(0), ..dots() }, &far, None), 3);
    }
    #[test]
    fn a_mesh_fades_to_its_clear_corners() {
        let of = |solid: &[u8]| {
            let m = Shell {
                at: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]],
                uv: vec![[0.; 2]; 3],
                corners: vec![0, 1, 2],
                solid: solid.to_vec(),
                ..Default::default()
            };
            let e = Emitter { form: Form::Mesh(0), burst: true, rate: Value::still(&[1.]), tint: Value::still(&[1., 1., 1., 0.5]), ..dots() };
            drawn_with(vec![m], e, &played(0.1, None)).iter().map(|c| c.colour[3]).collect::<Vec<_>>()
        };
        let whole = of(&[]);
        assert!(whole.len() == 3 && whole[0] > 0 && whole.iter().all(|a| *a == whole[0]), "{whole:?}");
        assert_eq!(of(&[255, 0, 128]), [whole[0], 0, (whole[0] as f32 * 128. / 255.) as u16]);
    }
    #[test]
    fn a_picture_that_moves_across_stays_in_its_own() {
        let at = |t| {
            let m = Shell { at: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]], uv: vec![[0.; 2], [1., 0.], [0., 1.]], corners: vec![0, 1, 2], ..Default::default() };
            let e = Emitter { form: Form::Mesh(0), burst: true, rate: Value::still(&[1.]), life: Value::still(&[9.]), picture: 1, ..dots() };
            // a quarter of it is seen, and it goes by 0.4 of it a second
            let e = Emitter { uv_scale: Value::still(&[1., 0.25]), uv_goes: Value::still(&[0., 0.4]), ..e };
            drawn_with(vec![m], e, &played(t, None)).iter().map(|c| (c.uv[1], c.what[0])).collect::<Vec<_>>()
        };
        let (first, later) = (at(0.5), at(4.5));
        assert!(first.len() == 3 && first.iter().chain(&later).all(|c| c.1 == first[0].1), "never another picture: {first:?} {later:?}");
        assert!(first.iter().zip(&later).all(|(a, b)| (b.0 - a.0 - 1.6).abs() < 0.01), "it repeats in itself: {first:?} {later:?}");
    }
    #[test]
    fn a_layer_on_a_body_is_there_as_long_as_the_effect_and_no_more_solid_than_the_body() {
        let e = Emitter { form: Form::Face, burst: true, rate: Value::still(&[1.]), life: Value::still(&[-1.]), ..Default::default() };
        let coat = Coat { effect: 0, emitter: Emitter { uv_goes: Value::still(&[0.5, 0.]), ..e }, rim: None, parts: vec![], always: false };
        let file = Effects { effects: vec![Effect::default()], coats: vec![coat], ..Default::default() };
        let on = |age, over, alpha| {
            let mut out = vec![];
            let (view, ground) = (View::new(&crate::eye::usual([0.; 3]), (100, 100)), Ground::default());
            coats(&played(age, over), &file, (7, alpha), &mut |n| Some(n as u8), (&view, &ground), &mut out);
            out
        };
        let one = on(1., None, 1.);
        assert_eq!((one.len(), one[0].1.bone, one[0].1.colour[3]), (1, 7, 8191));
        assert_eq!((one[0].1.corner[0], one[0].1.along[0], one[0].1.down[1]), (0.5, 1., 1.), "its picture has gone on by half");
        assert_eq!(on(1., None, 0.3)[0].1.colour[3], 2457);
        assert!(on(9., Some(1.), 1.).is_empty());
    }
    #[test]
    fn what_is_not_bound_stays_behind() {
        let v = drawn(dots(), &played(1., None));
        // born at 0.7 (or just before), 0.8, 0.9 and 1.0 of the way
        assert_eq!(v.len(), 4 * 6);
        let middle = |c: &[Corner]| c.iter().map(|c| c.at[2]).sum::<f32>() / 6.;
        let at: Vec<f32> = v.chunks(6).map(middle).collect();
        assert!((at[0] - 700.).abs() < 1. && (at[3] - 1000.).abs() < 1., "{at:?}");
        let v = drawn(Emitter { bound: Value::still(&[1.]), ..dots() }, &played(1., None));
        assert!(v.chunks(6).all(|c| (middle(c) - 1000.).abs() < 1.));
    }
    #[test]
    fn ends_with_what_it_belongs_to() {
        let p = played(1.2, Some(0.2));
        assert!(drawn(dots(), &p).is_empty());
        let v = drawn(Emitter { stays: 9., ..dots() }, &p);
        assert!(v.len() == 2 * 6 && v[0].colour[3] < 8191);
    }
    #[test]
    fn the_farthest_comes_first() {
        let mut far = [3., -2., 0., 900.5, -0.5, 900.];
        far.sort_by_key(|f| nearness(*f));
        assert_eq!(far, [900.5, 900., 3., 0., -0.5, -2.]);
    }
    #[test]
    fn what_reaches_under_the_ground_is_not_cut_off() {
        let e = Emitter { form: Form::Face, size: Value::still(&[400.; 3]), ..dots() };
        let c = drawn(e, &played(0.05, None));
        assert!(c.iter().any(|c| c.at[1] < -10.) && c.iter().any(|c| c.at[1] > 10.));
        let from = View::new(&crate::eye::usual([0.; 3]), (100, 100)).from;
        for c in c {
            let (at, near) = (Vec3::from(c.at), c.more[2] as f32 + c.more[3] as f32 * COARSE);
            // (as near as the ground, or in front of it; nothing above it is moved)
            assert!((at + (from - at).normalize() * near).y >= 0.);
            assert!(at.y < 0. || c.more[3] == 0);
        }
    }
    #[test]
    fn what_is_worn_shows_in_front_of_the_body() {
        let near = |nearer, y| {
            let e = Emitter { form: Form::Face, size: Value::still(&[y; 3]), nearer, ..dots() };
            drawn(e, &played(0.05, None)).iter().map(|c| c.more[2] as f32 + c.more[3] as f32 * COARSE).fold(f32::MAX, f32::min)
        };
        assert_eq!((near(0., 1.), near(600., 1.), near(1e6, 1.)), (12., 620., 4092.));
        // (nor does the ground take it back)
        assert!(near(600., 400.) >= 600.);
    }
    #[test]
    fn the_lower_half_of_a_beam_stays_under_the_ground() {
        let e = Emitter { form: Form::Face, size: Value::still(&[2000.; 3]), ..dots() };
        let from = View::new(&crate::eye::usual([0.; 3]), (100, 100)).from;
        let deep: Vec<_> = drawn(e, &played(0.05, None)).into_iter().filter(|c| c.at[1] < -2. * DEEP).collect();
        assert!(!deep.is_empty());
        for c in deep {
            let (at, near) = (Vec3::from(c.at), c.more[2] as f32 + c.more[3] as f32 * COARSE);
            assert!((at + (from - at).normalize() * near).y < 0.);
        }
    }
    #[test]
    fn a_ribbon_lies_along_the_way() {
        let v = drawn(Emitter { form: Form::Trail(0.), ..dots() }, &played(1., None));
        assert_eq!(v.len(), 3 * 6);
        assert!(v.iter().all(|c| (690. ..1001.).contains(&c.at[2])) && v[0].uv[0] == 1. && v.last().unwrap().uv[0] == 0.);
    }
    #[test]
    fn a_beam_repeats_its_first_picture_and_not_the_one_that_softens_its_ends() {
        let far = |how| {
            let v = drawn(Emitter { form: Form::Beam(100.), bound: Value::still(&[1.]), second: Some((0, how)), ..dots() }, &played(1., None));
            v.iter().fold([0f32; 2], |m, c| [m[0].max(c.uv[1]), m[1].max(c.second[1])])
        };
        let [first, second] = far(Second::Multiplies);
        assert!(first > 9. && second == 1.);
        let [first, second] = far(Second::Erodes);
        assert_eq!(first, second);
    }
    #[test]
    fn a_comet_flies_with_its_head_ahead() {
        // its head is at the top of the picture, and it is turned by a quarter: that lies along z, where this one flies
        let one = Emitter { form: Form::Flat, bound: Value::still(&[1.]), size: Value::still(&[60., 25., 1.]), turn: Value::still(&[0., 0., 90.]), ..dots() };
        for heads in [false, true] {
            let v = drawn(Emitter { heads, ..one.clone() }, &played(1., None));
            let of = |top: bool| v.iter().filter(|c| (c.uv[1] < 0.5) == top).map(|c| c.at[2]).collect::<Vec<_>>();
            assert!(of(true).iter().all(|z| (z - 1060.).abs() < 1.) && of(false).iter().all(|z| (z - 940.).abs() < 1.));
        }
    }
    #[test]
    fn marks_behind_a_shot_lie_along_its_way_whether_they_go_along_it_or_aside() {
        // this one flies along z; its marks are long in x if they go to the side, and in y if they go along the way
        let long = |speed: [f32; 3], size: [f32; 3]| {
            let turn = Value::still(&[0., 90., 90.]);
            let (speed, size, bound) = (Value::still(&speed), Value::still(&size), Value::still(&[1.]));
            let one = Emitter { form: Form::Flat, heads: true, bound, speed, size, turn, ..dots() };
            let v = drawn(one, &played(1., None));
            let wide = |i: usize| v.iter().map(|c| c.at[i]).fold(f32::MIN, f32::max) - v.iter().map(|c| c.at[i]).fold(f32::MAX, f32::min);
            wide(2) / wide(0).max(wide(1))
        };
        let (aside, along) = ([50., 5., 1.], [5., 50., 1.]);
        for (speed, size) in [([30., 0., 0.], aside), ([-30., 0., 0.], aside), ([5., 60., 0.], along), ([5., -60., 0.], along)] {
            assert!(long(speed, size) > 5., "{speed:?}: {}", long(speed, size));
        }
        assert!(long([1., 0., 0.], [50., 5., 1.]) < 1., "that is no speed: it only looks to the side");
    }
    #[test]
    fn drag_and_the_same_again() {
        let far = way(Vec3::X * 100., Vec3::ZERO, Vec3::splat(2.), 50.).x;
        assert!((far - 50.).abs() < 1e-3 && way(Vec3::X, Vec3::X * 2., Vec3::ZERO, 3.).x == 12.);
        assert!((0..500).map(|n| chance(3, n)).all(|c| (0. ..1.).contains(&c)));
        assert_eq!(drawn(dots(), &played(0.63, None)), drawn(dots(), &played(0.63, None)));
    }
    #[test]
    fn the_second_picture_has_a_turn_of_its_own() {
        // where the first goes across, the second goes up
        let v = drawn(Emitter { second_turn: Value::still(&[90.]), ..dots() }, &played(1., None));
        assert!(v.iter().all(|c| (c.second[0] - (1. - c.uv[1])).abs() < 1e-5 && (c.second[1] - c.uv[0]).abs() < 1e-5));
    }
    #[test]
    fn a_rate_that_changes() {
        let e = Emitter { lasts: 2., rate: Value { times: vec![0., 1.], numbers: vec![10., 0.], chance: vec![] }, life: Value::still(&[9.]), ..dots() };
        let n = births(&e, 1, 5., f32::MAX).len();
        assert!((8..16).contains(&n), "{n}");
        assert!(births(&e, 1, 1., f32::MAX).len() < n);
    }
    #[test]
    fn a_thrown_one_follows_its_arc() {
        // half a second up and down again: highest in the middle, and it heads up, level, down
        let p = |age: f32, high: f32| Played { pull: 4000., from: [0., 100., 0.], at: [0., 100. + high, 1000. * age], ..played(age, None) };
        let (up, down) = (p(0.125, 93.75), p(0.5, 0.));
        assert!(heads(&up).y > 0. && heads(&p(0.25, 125.)).y.abs() < 1. && heads(&down).y < 0.);
        assert!((axes(&down).y_axis.y - heads(&down).normalize().y).abs() < 1e-3);
    }
    #[test]
    fn only_a_layer_with_a_place_of_its_own_is_larger_than_the_body() {
        let ground = Ground { low: [0.; 2], cell: 1000., width: 2, height: 2, heights: vec![0.; 4], cells: vec![] };
        let of = |place: f32| {
            let e = Emitter { size: Value::still(&[1.05; 3]), place: Value::still(&[0., place, 0.]), life: Value::still(&[-1.]), burst: true, ..dots() };
            let file = Effects { coats: vec![Coat { emitter: e, ..Default::default() }], ..Default::default() };
            let mut out = vec![];
            let p = Played { flies: false, ..played(1., None) };
            coats(&p, &file, (0, 1.), &mut |_| Some(0), (&View::new(&crate::eye::usual([0.; 3]), (100, 100)), &ground), &mut out);
            out[0].1.grown
        };
        assert_eq!(of(0.), AS_IT_IS);
        assert!((of(-10.)[3] - 1.05).abs() < 1e-3);
    }
    #[test]
    fn a_layer_grows_from_the_feet_and_lies_where_the_effect_has_it() {
        let feet = Vec3::new(100., 5., 200.);
        let g = grown(feet, feet - Vec3::Y * 10., 1.05);
        let of = |p: Vec3| p * g[3] + Vec3::new(g[0], g[1], g[2]);
        assert!((of(feet).y - (feet.y - 10.)).abs() < 1e-3);
        assert!((of(feet + Vec3::Y * 200.).y - (feet.y + 200.)).abs() < 1e-3);
        assert_eq!(grown(feet, feet, 1.), [0., 0., 0., 1.]);
    }
}
