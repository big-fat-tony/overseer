//! Plain shapes as triangles: the flat ones follow the ground, the flying ones turn to the eye.
use crate::eye::View;
use glam::Vec3;
use ovr_scene::stage::{Drawn, Shape};
use ovr_scene::Ground;

/// Above the ground.
const LIFT: f32 = 4.;
/// Longest side of a triangle on the ground.
const STEP: f32 = 70.;
/// The same along a thin ring.
const FINE: f32 = 25.;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Corner {
    pub at: [f32; 3],
    /// 1 at the edge, 0 in the middle.
    pub edge: [f32; 2],
    pub colour: [f32; 4],
    /// Inner radius; 1: in the air, 2: a line with a glow inside; 1: only adds light, and 2 more for each hundredth it loses where the ground is not seen; how strong that glow is.
    pub kind: [f32; 4],
}
/// In so many steps a shape loses by the light, as in shader.wgsl.
const LOSES: f32 = 100.;
/// The third number of `Corner::kind`.
fn adds(d: &Drawn) -> f32 {
    f32::from(d.glows) + 2. * (d.lit * LOSES).round()
}
pub fn on_ground(s: &Shape) -> bool {
    matches!(s, Shape::Disc { .. } | Shape::Ring { .. } | Shape::Fan { .. } | Shape::Band { .. } | Shape::Piece { .. })
}
/// Under everything the map has, in the bed of the river too.
const DEEP: f32 = -300.;
/// So far beyond the edge of the map, west to east and to the south, where a camera over the edge still looks down. Not to the north: there it looks out.
const BEYOND: f32 = 1200.;
/// And so far inside it, for an eye so high that it sees the edge from outside: then the sky is around the map.
const INSIDE: f32 = 1500.;
/// Up to this height the first, from this height the second.
const HIGH: [f32; 2] = [4000., 7000.];
/// As dark as earth in the shade.
const EARTH: [f32; 4] = [0.06, 0.07, 0.12, 1.];
/// The ground of the map has holes under what stands on it, and the feet of some turrets do not cover them all: there the sky shone through. Now this is
/// under it. `high`: where the eye is.
pub fn floor(g: &Ground, high: f32, out: &mut Vec<Corner>) {
    let near = ((HIGH[1] - high) / (HIGH[1] - HIGH[0])).clamp(0., 1.);
    let beyond = (BEYOND + INSIDE) * near - INSIDE;
    let [a, b] = [0, 1].map(|i| (g.low[i] - beyond, g.low[i] + [g.width, g.height][i] as f32 * g.cell + [beyond, beyond.min(0.)][i]));
    if g.width > 1 && g.height > 1 && a.0 < a.1 && b.0 < b.1 {
        grid(1, 1, |x, z| Corner { at: [a.0 + (a.1 - a.0) * x, DEEP, b.0 + (b.1 - b.0) * z], edge: [0.; 2], colour: EARTH, kind: [0.; 4] }, out);
    }
}
/// A grid of (n + 1) x (m + 1) corners to triangles.
fn grid(n: usize, m: usize, corner: impl Fn(f32, f32) -> Corner, out: &mut Vec<Corner>) {
    let c = |i: usize, j: usize| corner(i as f32 / n as f32, j as f32 / m as f32);
    for i in 0..n {
        for j in 0..m {
            let (a, b, d, e) = (c(i, j), c(i + 1, j), c(i, j + 1), c(i + 1, j + 1));
            out.extend([a, b, d, d, b, e]);
        }
    }
}
pub fn add(d: &Drawn, ground: &Ground, view: &View, out: &mut Vec<Corner>) {
    let glows = adds(d);
    let lie = |x: f32, z: f32| [x, ground.at(x, z) + LIFT, z];
    let steps = |l: f32| ((l / STEP).ceil() as usize).clamp(1, 64);
    match d.shape {
        Shape::Disc { at, radius, inner, turn, angle } => {
            let whole = angle >= std::f32::consts::PI - 1e-3;
            let inner = inner.clamp(0., 0.999);
            let from = (inner - 0.02).max(0.);
            let mut round = ((angle * 2. * 24. / std::f32::consts::PI).ceil() as usize).max(steps(angle * 2. * radius)).max(3);
            if inner > 0.9 {
                // a line: its corners would show from near
                round = round.max(((angle * 2. * radius / FINE).ceil() as usize).min(256));
            }
            let corner = |r: f32, a: f32| {
                let (r, side) = (from + (1. - from) * r, a * 2. - 1.);
                let (s, c) = (turn + side * angle).sin_cos();
                Corner {
                    at: lie(at[0] + s * r * radius, at[1] + c * r * radius),
                    edge: [r, if whole { 0. } else { side }],
                    colour: d.colour,
                    kind: [inner, 0., glows, 0.],
                }
            };
            grid(steps(radius * (1. - from)), round, corner, out);
        }
        Shape::Ring { at, radius, wide, glow, deep, turn, angle } => {
            let from = (1. - (wide + glow) / radius).max(0.);
            let inner = (1. - wide / radius).clamp(from, 0.999);
            let round = ((angle * 2. * radius / FINE).ceil() as usize).clamp(3, 256);
            let corner = |k: f32, a: f32| {
                let r = from + (1. - from) * k;
                let (s, c) = (turn + (a * 2. - 1.) * angle).sin_cos();
                // (1 where the line begins)
                let glow = (r - from) / (inner - from).max(1e-4);
                Corner { at: lie(at[0] + s * r * radius, at[1] + c * r * radius), edge: [r, glow], colour: d.colour, kind: [inner, 2., glows, deep] }
            };
            grid(steps(radius * (1. - from)), round, corner, out);
        }
        Shape::Fan { at, from, to, turn, angle, body } => {
            let corner = |k: f32, a: f32| {
                let (r, side) = (from + (to - from) * k, a * 2. - 1.);
                let wide = (angle + (body / r.max(body)).asin()).min(std::f32::consts::PI);
                let (s, c) = (turn + side * wide).sin_cos();
                Corner { at: lie(at[0] + s * r, at[1] + c * r), edge: [r / to, side], colour: d.colour, kind: [from / to, 0., glows, 0.] }
            };
            // (its sides are bent: more corners than the ground needs)
            grid((((to - from) / FINE).ceil() as usize).clamp(1, 64), 32, corner, out);
        }
        Shape::Band { from, to, half } => {
            let (x, z) = (to[0] - from[0], to[1] - from[1]);
            let l = x.hypot(z).max(1e-3);
            let (nx, nz) = (z / l * half, -x / l * half);
            let corner = |k: f32, w: f32| {
                let w = w * 2. - 1.;
                Corner { at: lie(from[0] + x * k + nx * w, from[1] + z * k + nz * w), edge: [w, k * 2. - 1.], colour: d.colour, kind: [0., 0., glows, 0.] }
            };
            grid(steps(l), steps(half * 2.) + 1, corner, out);
        }
        Shape::Piece { from, to } => {
            let mix = |a: [f32; 2], b: [f32; 2], k: f32| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
            let long = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
            // (no soft edge: the next piece goes on there)
            let corner = |k: f32, w: f32| {
                let p = mix(mix(from[0], to[0], k), mix(from[1], to[1], k), w);
                Corner { at: lie(p[0], p[1]), edge: [0.; 2], colour: d.colour, kind: [0., 0., glows, 0.] }
            };
            grid(steps(long(from[0], to[0]).max(long(from[1], to[1]))), steps(long(from[0], from[1])) + 1, corner, out);
        }
        Shape::Bolt { at, tail, radius } => {
            fly(at.into(), at.into(), radius, radius, d, view, out);
            fly(tail.into(), at.into(), radius * 0.15, radius * 0.75, d, view, out);
        }
        Shape::Beam { from, to, radius } => fly(from.into(), to.into(), radius, radius, d, view, out),
    }
}
/// A soft line from a to b that always shows its broad side; a ball if both are the same.
fn fly(a: Vec3, b: Vec3, ra: f32, rb: f32, d: &Drawn, view: &View, out: &mut Vec<Corner>) {
    let along = (b - a).try_normalize().unwrap_or(view.up);
    let side = along.cross(view.from - b).try_normalize().unwrap_or(view.right);
    let corner = |p: Vec3, s: f32, e: f32| Corner { at: p.into(), edge: [s, e], colour: d.colour, kind: [0., 1., adds(d), 0.] };
    // rounded ends, then the line between them
    let rows = [(a - along * ra, ra, -1.), (a, ra, 0.), (b, rb, 0.), (b + along * rb, rb, 1.)];
    for w in rows.windows(2) {
        let ((p, rp, ep), (q, rq, eq)) = (w[0], w[1]);
        let (a, b, c, e) = (corner(p - side * rp, -1., ep), corner(p + side * rp, 1., ep), corner(q - side * rq, -1., eq), corner(q + side * rq, 1., eq));
        out.extend([a, b, c, c, b, e]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn made(shape: Shape) -> Vec<Corner> {
        let g = Ground { low: [0.; 2], cell: 100., width: 3, height: 3, heights: vec![0., 0., 0., 50., 50., 50., 100., 100., 100.], cells: vec![] };
        let mut out = vec![];
        add(&Drawn { shape, colour: [1.; 4], glows: false, lit: 0. }, &g, &View::new(&crate::eye::usual([100., 0., 100.]), (100, 100)), &mut out);
        out
    }
    #[test]
    fn the_floor_is_under_the_map_and_a_little_beyond_its_near_edges() {
        let floor = |width: u32, high: f32| {
            let mut v = vec![];
            super::floor(&Ground { low: [0.; 2], cell: 100., width, height: width, heights: vec![-250.; (width * width) as usize], cells: vec![] }, high, &mut v);
            assert!(v.iter().all(|c| c.at[1] < -250.));
            [0, 2].map(|i| (v.iter().map(|c| c.at[i]).fold(f32::MAX, f32::min), v.iter().map(|c| c.at[i]).fold(f32::MIN, f32::max)))
        };
        assert_eq!(floor(100, 1800.), [(-1200., 11_200.), (-1200., 10_000.)]);
        assert_eq!(floor(100, 16_000.), [(1500., 8500.); 2], "nothing dark around the map as a whole");
        assert_eq!(floor(0, 1800.)[0].0, f32::MAX, "no ground, no floor");
    }
    #[test]
    fn a_disc_lies_on_the_slope() {
        let v = made(Shape::Disc { at: [100., 100.], radius: 80., inner: 0., turn: 0., angle: std::f32::consts::PI });
        assert!(v.len().is_multiple_of(3) && v.iter().all(|c| (c.at[1] - LIFT - c.at[2] / 2.).abs() < 0.01));
        assert!(v.iter().all(|c| ((c.at[0] - 100.).hypot(c.at[2] - 100.) / 80. - c.edge[0]).abs() < 0.01));
    }
    #[test]
    fn a_ring_glows_only_inside_its_line() {
        let v = made(Shape::Ring { at: [100., 100.], radius: 80., wide: 8., glow: 16., deep: 0.5, turn: 0., angle: std::f32::consts::PI });
        let far = |c: &Corner| (c.at[0] - 100.).hypot(c.at[2] - 100.);
        assert!(v.iter().all(|c| (55.9..80.1).contains(&far(c)) && (c.edge[0] * 80. - far(c)).abs() < 0.01));
        // the glow has grown to all of it where the line begins
        assert!(v.iter().all(|c| ((far(c) - 56.) / 16. - c.edge[1]).abs() < 0.01 && c.kind[..2] == [0.9, 2.]));
    }
    #[test]
    fn a_cone_looks_where_it_is_turned() {
        let v = made(Shape::Disc { at: [100., 100.], radius: 80., inner: 0., turn: std::f32::consts::FRAC_PI_2, angle: 0.3 });
        assert!(v.iter().all(|c| c.at[0] > 99.9));
    }
    #[test]
    fn a_fan_holds_a_body_on_its_edge() {
        let v = made(Shape::Fan { at: [100., 100.], from: 60., to: 90., turn: 0., angle: 0.3, body: 20. });
        // as far beside the side of the cone, all along it
        let aside = |c: &Corner| {
            let (x, z) = (c.at[0] - 100., c.at[2] - 100.);
            x * 0.3f32.cos() - z * 0.3f32.sin()
        };
        assert!(v.iter().filter(|c| c.edge[1] == 1.).all(|c| (aside(c) - 20.).abs() < 0.01));
        assert!(v.iter().all(|c| (59.9..90.1).contains(&(c.at[0] - 100.).hypot(c.at[2] - 100.))));
    }
    #[test]
    fn a_band_is_as_wide_as_said() {
        let v = made(Shape::Piece { from: [[20., 20.], [80., 20.]], to: [[0., 180.], [100., 180.]] });
        let far = |k: usize| v.iter().map(|c| c.at[k]).fold(f32::MIN, f32::max);
        assert!((far(0), far(2)) == (100., 180.) && v.iter().all(|c| c.edge == [0.; 2]));
        let v = made(Shape::Band { from: [50., 20.], to: [50., 180.], half: 30. });
        let (a, b) = v.iter().fold((9e9f32, -9e9f32), |(a, b), c| (a.min(c.at[0]), b.max(c.at[0])));
        assert!((a - 20.).abs() < 0.01 && (b - 80.).abs() < 0.01);
    }
    #[test]
    fn every_shader_can_be_read() {
        // (one that can't is only noticed in the browser, where the whole picture stays black)
        let (world, mixed) = (include_str!("shader.wgsl"), include_str!("mixed.wgsl"));
        for text in [world.to_string(), [mixed, include_str!("effects.wgsl")].concat(), [world, mixed, include_str!("coat.wgsl")].concat()] {
            wgpu::naga::front::wgsl::parse_str(&text).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&text)));
        }
    }
    #[test]
    fn no_pixel_asks_for_an_exact_mixed_number() {
        // what goes from the corners to the pixels is mixed, and comes out a little off on many graphics cards: rings had holes there
        for (name, text) in [("shader", include_str!("shader.wgsl")), ("effects", include_str!("effects.wgsl")), ("coat", include_str!("coat.wgsl"))] {
            let code = || text.lines().map(|l| l.split("//").next().unwrap());
            assert!(code().any(|l| l.contains("@fragment")), "{name}");
            let exact = |l: &&str| {
                l.split_whitespace().collect::<Vec<_>>().windows(2).any(|w| w[0].trim_start_matches('(').starts_with("i.") && matches!(w[1], "==" | "!="))
            };
            assert_eq!(code().find(exact), None, "{name}");
        }
        let kind = include_str!("shader.wgsl").lines().find(|l| l.trim_end().ends_with(" kind: vec4f,")).unwrap();
        assert!(kind.contains("@interpolate(flat"), "{kind}");
    }
}
