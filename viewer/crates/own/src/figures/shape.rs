//! Solids of few flat faces, each held by one bone.
use ovr_scene::*;
use std::f32::consts::TAU;

pub type V = [f32; 3];
pub type Colour = [u8; 3];

pub fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
pub fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
pub fn mul(a: V, k: f32) -> V {
    a.map(|x| x * k)
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V) -> V {
    mul(a, 1. / dot(a, a).sqrt().max(1e-6))
}
fn middle(p: &[V]) -> V {
    mul(p.iter().fold([0.; 3], |a, b| add(a, *b)), 1. / p.len() as f32)
}
/// Degrees around x (what hangs swings back, what stands leans ahead), y (to the right) and z (to the left); z first, then x, then y.
pub fn turn([x, y, z]: V) -> [f32; 4] {
    let half = |a: f32| (a.to_radians() / 2.).sin_cos();
    let ((sx, cx), (sy, cy), (sz, cz)) = (half(x), half(y), half(z));
    [cy * sx * cz + sy * cx * sz, sy * cx * cz - cy * sx * sz, cy * cx * sz - sy * sx * cz, cy * cx * cz + sy * sx * sz]
}
pub fn turned(q: [f32; 4], v: V) -> V {
    let u = [q[0], q[1], q[2]];
    let t = mul(cross(u, v), 2.);
    add(add(v, mul(t, q[3])), cross(u, t))
}
fn half(x: f32) -> [u8; 2] {
    let b = x.to_bits();
    let e = (b >> 23 & 0xff) as i32 - 112;
    if e <= 0 {
        [0; 2]
    } else {
        ((e as u32) << 10 | b >> 13 & 0x3ff).min(0x7bff).to_le_bytes()[..2].try_into().unwrap()
    }
}

/// Colours of one model: a picture of so many squares side by side.
const SQUARES: u32 = 32;
const SQUARE: u32 = 4;

#[derive(Default)]
pub struct Shape {
    vertices: Vec<u8>,
    indices: Vec<u16>,
    colours: Vec<Colour>,
    bone: u8,
    frame: Option<([f32; 4], V)>,
}
impl Shape {
    /// What follows belongs to this bone. Places are those of the model at rest.
    pub fn on(&mut self, bone: usize) -> &mut Self {
        self.bone = bone as u8;
        self
    }
    /// What `make` adds is turned (see [`turn`]) and then moved to `at`.
    pub fn placed(&mut self, at: V, angles: V, make: impl FnOnce(&mut Self)) {
        let before = self.frame.replace((turn(angles), at));
        make(self);
        self.frame = before;
    }
    /// A flat face that looks away from `inside`.
    fn face(&mut self, inside: V, points: &[V], colour: Colour) {
        let mut p: Vec<V> = points.to_vec();
        p.dedup_by(|a, b| dot(sub(*a, *b), sub(*a, *b)) < 1e-4);
        if p.len() > 2 && dot(sub(p[0], p[p.len() - 1]), sub(p[0], p[p.len() - 1])) < 1e-4 {
            p.pop();
        }
        if p.len() < 3 {
            return;
        }
        let m = middle(&p);
        let mut n = (0..p.len()).fold([0.; 3], |n, i| add(n, cross(sub(p[i], m), sub(p[(i + 1) % p.len()], m))));
        if dot(n, sub(m, inside)) < 0. {
            p.reverse();
            n = mul(n, -1.);
        }
        n = unit(n);
        if let Some((q, at)) = self.frame {
            p.iter_mut().for_each(|x| *x = add(turned(q, *x), at));
            n = turned(q, n);
        }
        let c = self.colours.iter().position(|c| *c == colour).unwrap_or_else(|| {
            self.colours.push(colour);
            self.colours.len() - 1
        });
        let first = (self.vertices.len() / MODEL_STRIDE) as u16;
        for x in &p {
            x.iter().for_each(|v| self.vertices.extend(v.to_le_bytes()));
            self.vertices.extend(n.map(|v| (v * 127.).round() as i8 as u8));
            self.vertices.push(0);
            self.vertices.extend(half((c as f32 + 0.5) / SQUARES as f32));
            self.vertices.extend(half(0.5));
            self.vertices.extend([self.bone, 0, 0, 0, 255, 0, 0, 0]);
        }
        for i in 1..p.len() as u16 - 1 {
            self.indices.extend([first, first + i, first + i + 1]);
        }
    }
    fn hull(&mut self, rings: &[Vec<V>], colour: Colour) {
        let mid: Vec<V> = rings.iter().map(|r| middle(r)).collect();
        for (i, w) in rings.windows(2).enumerate() {
            let inside = mul(add(mid[i], mid[i + 1]), 0.5);
            let n = w[0].len();
            for k in 0..n {
                let l = (k + 1) % n;
                self.face(inside, &[w[0][k], w[0][l], w[1][l], w[1][k]], colour);
            }
        }
        let n = rings.len();
        self.face(mid[1], &rings[0], colour);
        self.face(mid[n - 2], &rings[n - 1], colour);
    }
    /// Rings lying one over the other: (height, half width, half depth, ahead).
    pub fn stack(&mut self, at: V, sides: usize, rings: &[(f32, f32, f32, f32)], colour: Colour) {
        let r: Vec<Vec<V>> = rings
            .iter()
            .map(|&(y, w, d, z)| {
                let one = |k: usize| {
                    let (s, c) = ((k as f32 + 0.5) / sides as f32 * TAU).sin_cos();
                    add(at, [s * w, y, z + c * d])
                };
                (0..sides).map(one).collect()
            })
            .collect();
        self.hull(&r, colour);
    }
    /// Along a way of places with a radius each.
    pub fn tube(&mut self, sides: usize, way: &[(V, f32)], colour: Colour) {
        let along = unit(sub(way[way.len() - 1].0, way[0].0));
        let side = unit(cross(along, if along[1].abs() > 0.8 { [0., 0., 1.] } else { [0., 1., 0.] }));
        let r: Vec<Vec<V>> = (0..way.len())
            .map(|i| {
                let d = unit(sub(way[(i + 1).min(way.len() - 1)].0, way[i.saturating_sub(1)].0));
                let b = unit(cross(d, side));
                let a = cross(b, d);
                let one = |k: usize| {
                    let (s, c) = ((k as f32 + 0.5) / sides as f32 * TAU).sin_cos();
                    add(way[i].0, add(mul(a, s * way[i].1), mul(b, c * way[i].1)))
                };
                (0..sides).map(one).collect()
            })
            .collect();
        self.hull(&r, colour);
    }
    /// An egg; `rough` 0-1 makes a rock of it, another one for every `seed`.
    pub fn ball(&mut self, at: V, size: V, sides: usize, rough: f32, seed: u32, colour: Colour) {
        let rows = (sides / 2).max(3);
        let r: Vec<Vec<V>> = (0..=rows)
            .map(|j| {
                let (s, c) = ((j as f32 * 0.88 + 0.06 * rows as f32) / rows as f32 * TAU / 2.).sin_cos();
                let one = |k: usize| {
                    let (a, b) = ((k as f32 + 0.5 * (j % 2) as f32) / sides as f32 * TAU).sin_cos();
                    let h = (seed.wrapping_mul(31) ^ (j * 17 + k * 101) as u32).wrapping_mul(0x9e37_79b1) >> 16;
                    let l = 1. + rough * (h as f32 / 65535. - 0.5);
                    add(at, [a * s * size[0] * l, -c * size[1] * l, b * s * size[2] * l])
                };
                (0..sides).map(one).collect()
            })
            .collect();
        self.hull(&r, colour);
    }
    /// A box; its top is `top` times as large as its foot.
    pub fn block(&mut self, at: V, half: V, top: f32, colour: Colour) {
        let ring = |y: f32, k: f32| [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(a, b)| add(at, [a * half[0] * k, y, b * half[2] * k])).to_vec();
        self.hull(&[ring(-half[1], 1.), ring(half[1], top)], colour);
    }
    /// A gem with a point above and below.
    pub fn gem(&mut self, at: V, wide: f32, up: f32, down: f32, sides: usize, colour: Colour) {
        self.stack(at, sides, &[(-down, 0.5, 0.5, 0.), (0., wide, wide, 0.), (up, 0.5, 0.5, 0.)], colour);
    }
    /// A plate with this outline, as thick as `thick` is long.
    pub fn plate(&mut self, outline: &[V], thick: V, colour: Colour) {
        let by = |k: f32| outline.iter().map(|p| add(*p, mul(thick, k))).collect::<Vec<_>>();
        self.hull(&[by(-0.5), by(0.5)], colour);
    }
    /// (vertices, indices, the picture of the colours)
    pub fn done(self) -> (Vec<u8>, Vec<u8>, u32, Texture) {
        debug_assert!(self.colours.len() <= SQUARES as usize && self.vertices.len() / MODEL_STRIDE < 65536);
        let wide = SQUARES * SQUARE;
        let data = (0..wide * SQUARE).flat_map(|i| {
            let [r, g, b] = self.colours.get((i % wide / SQUARE) as usize).copied().unwrap_or([255, 0, 255]);
            [r, g, b, 255]
        });
        let texture = Texture { width: wide, height: SQUARE, pixels: Pixels::Rgba8, levels: 1, data: data.collect() };
        (self.vertices, self.indices.iter().flat_map(|i| i.to_le_bytes()).collect(), self.indices.len() as u32, texture)
    }
}
