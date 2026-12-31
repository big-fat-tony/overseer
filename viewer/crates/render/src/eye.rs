//! The camera: what it sees, where a place of the map is in the picture, and what lies under a pixel.
use glam::{Mat4, Vec3, Vec4, Vec4Swizzles};
use ovr_scene::{stage::Eye, Ground};

/// As the game has them.
pub const NEAR: f32 = 50.;
pub const FAR: f32 = 24_000.;
/// So far behind what is looked at there is still ground: the way from one corner of the map to the other. From high above the game's FAR would cut it off.
const BEHIND: f32 = 21_500.;

/// The game's camera above a place: 56 degrees down, 40 degrees high. `distance` as in the recordings of an ordinary game.
pub fn usual(at: [f32; 3]) -> Eye {
    Eye { at, pitch: 56f32.to_radians(), yaw: 0., distance: 2100., fov: 40f32.to_radians() }
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub matrix: Mat4,
    pub from: Vec3,
    pub ahead: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub size: [f32; 2],
    /// Four sides of what is seen, pointing inwards.
    sides: [Vec4; 4],
    /// Half the picture's width and height, one unit away.
    half: [f32; 2],
    /// Nothing farther away is seen.
    far: f32,
}
impl View {
    pub fn new(eye: &Eye, size: (u32, u32)) -> View {
        let (sp, cp) = eye.pitch.sin_cos();
        let (sy, cy) = eye.yaw.sin_cos();
        let (ahead, right, up) = (Vec3::new(sy * cp, -sp, cy * cp), Vec3::new(cy, 0., -sy), Vec3::new(sy * sp, cp, cy * sp));
        let from = Vec3::from(eye.at) - ahead * eye.distance;
        let size = [size.0.max(1) as f32, size.1.max(1) as f32];
        let high = (eye.fov / 2.).tan();
        let wide = high * size[0] / size[1];
        let far = FAR.max(eye.distance + BEHIND);
        let depth = far / (far - NEAR);
        let row = |v: Vec3, k: f32| (v * k).extend(-v.dot(from) * k);
        let (x, y, w) = (row(right, 1. / wide), row(up, 1. / high), row(ahead, 1.));
        let z = w * depth - Vec4::W * NEAR * depth;
        let matrix = Mat4::from_cols(x, y, z, w).transpose();
        let sides = [w + x, w - x, w + y, w - y].map(|p| p / p.xyz().length());
        View { matrix, from, ahead, right, up, size, sides, half: [wide, high], far }
    }
    /// Is any of a ball in the picture?
    pub fn sees(&self, at: Vec3, radius: f32) -> bool {
        self.sides.iter().all(|s| s.dot(at.extend(1.)) > -radius)
    }
    pub fn sees_box(&self, low: Vec3, high: Vec3) -> bool {
        self.sides.iter().all(|s| s.dot(Vec3::select(s.xyz().cmpgt(Vec3::ZERO), high, low).extend(1.)) > 0.)
    }
    /// The pixel of a place, from the upper left; it may lie outside of the picture. None: behind the camera.
    pub fn pixel(&self, at: Vec3) -> Option<[f32; 2]> {
        let c = self.matrix * at.extend(1.);
        (c.w > NEAR).then(|| [(c.x / c.w * 0.5 + 0.5) * self.size[0], (0.5 - c.y / c.w * 0.5) * self.size[1]])
    }
    /// Direction from the eye through a pixel, length 1.
    pub fn ray(&self, pixel: [f32; 2]) -> Vec3 {
        let x = (pixel[0] / self.size[0] * 2. - 1.) * self.half[0];
        let y = (1. - pixel[1] / self.size[1] * 2.) * self.half[1];
        (self.ahead + self.right * x + self.up * y).normalize()
    }
    /// Where the ray through a pixel meets the ground.
    pub fn ground(&self, pixel: [f32; 2], ground: &Ground) -> Option<[f32; 3]> {
        let ray = self.ray(pixel);
        if ray.y >= -1e-3 {
            return None;
        }
        let under = |t: f32| {
            let p = self.from + ray * t;
            p.y <= ground.at(p.x, p.z)
        };
        // the map is nowhere higher than this
        let (mut t, step) = (((self.from.y - 1500.) / -ray.y).max(0.), 40.);
        while !under(t) {
            t += step;
            if t > self.far {
                return None;
            }
        }
        let (mut a, mut b) = ((t - step).max(0.), t);
        for _ in 0..12 {
            let c = (a + b) / 2.;
            if under(c) {
                b = c
            } else {
                a = c
            }
        }
        Some((self.from + ray * b).into())
    }
}
/// Distance along the ray to an upright cylinder standing at `at`; None: it misses.
pub fn hit(from: Vec3, ray: Vec3, at: Vec3, radius: f32, height: f32) -> Option<f32> {
    // the nearest approach to the upright axis is good enough for a pointer
    let (o, d) = (from - at, ray);
    let flat = d.x * d.x + d.z * d.z;
    let t = if flat > 1e-6 { -(o.x * d.x + o.z * d.z) / flat } else { -o.y / d.y };
    // slanted rays may meet it above or below that place: take the nearest height of the cylinder too
    let near = |t: f32| {
        let p = o + d * t;
        (t > 0. && p.x * p.x + p.z * p.z <= radius * radius && (0. ..=height).contains(&p.y)).then_some(t)
    };
    let ends = [(height - o.y) / d.y, -o.y / d.y];
    [Some(t), Some(ends[0]), Some(ends[1])].into_iter().flatten().filter_map(near).min_by(f32::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn flat() -> Ground {
        Ground { low: [-1000.; 2], cell: 1000., width: 4, height: 4, heights: vec![50.; 16], cells: vec![] }
    }
    #[test]
    fn same_numbers_as_the_game() {
        // a frame of the game: the camera's matrix, 1280 x 720, and where it stood
        let game = [1.545456, 0., 0., 0., 0., 1.536_37, -0.830_75, -0.829_038, 0., 2.277_762, 0.560_348, 0.559_193];
        let v = View::new(&usual([300., 50., 600.]), (1280, 720));
        let ours = v.matrix.to_cols_array();
        assert!(game.iter().zip(ours).all(|(a, b)| (a - b).abs() < 2e-4), "{ours:?}");
        assert!((v.from.y - 50. - 1741.).abs() < 1.);
    }
    #[test]
    fn there_and_back() {
        let mut e = usual([500., 50., 700.]);
        e.yaw = 0.4;
        let v = View::new(&e, (1920, 1080));
        let p = v.pixel(e.at.into()).unwrap();
        assert!((p[0] - 960.).abs() < 0.1 && (p[1] - 540.).abs() < 0.1, "{p:?}");
        let q = v.pixel(Vec3::new(700., 50., 300.)).unwrap();
        let g = v.ground(q, &flat()).unwrap();
        assert!((g[0] - 700.).abs() < 0.5 && (g[1] - 50.).abs() < 0.1 && (g[2] - 300.).abs() < 0.5, "{g:?}");
        assert!(v.pixel(v.from - v.ahead * 100.).is_none());
    }
    #[test]
    fn east_is_right_and_north_is_up() {
        let v = View::new(&usual([0.; 3]), (1000, 1000));
        let (c, e, n) = (v.pixel(Vec3::ZERO).unwrap(), v.pixel(Vec3::X * 100.).unwrap(), v.pixel(Vec3::Z * 100.).unwrap());
        assert!(e[0] > c[0] + 1. && n[1] < c[1] - 1.);
    }
    #[test]
    fn all_of_the_map_is_there_from_high_above() {
        let e = Eye { distance: 24_000., ..usual([7400., 50., 1000.]) };
        let v = View::new(&e, (1500, 900));
        let c = v.matrix * Vec4::new(7400., 0., 14_800., 1.);
        assert!(c.z < c.w, "the north is not cut off");
        assert!(v.pixel(Vec3::new(7400., 0., 14_800.)).is_some_and(|p| p[1] > 0. && p[1] < 450.));
        let ground = Ground { low: [-1000.; 2], cell: 17_000., width: 2, height: 2, heights: vec![0.; 4], cells: vec![] };
        assert!(v.ground(v.pixel(Vec3::new(7400., 0., 14_800.)).unwrap(), &ground).is_some());
    }
    #[test]
    fn leaves_out_what_is_not_seen() {
        let v = View::new(&usual([0.; 3]), (1280, 720));
        assert!(v.sees(Vec3::ZERO, 1.) && !v.sees(Vec3::X * 5000., 100.) && v.sees(Vec3::X * 5000., 5000.));
        assert!(v.sees_box(Vec3::splat(-10.), Vec3::splat(10.)) && !v.sees_box(Vec3::new(4000., 0., 0.), Vec3::new(4100., 10., 10.)));
        assert!(v.sees_box(Vec3::splat(-9e3), Vec3::splat(9e3)));
    }
    #[test]
    fn pointer_meets_a_body() {
        let v = View::new(&usual([0.; 3]), (1000, 1000));
        let ray = |at| v.ray(v.pixel(at).unwrap());
        assert!(hit(v.from, ray(Vec3::Y * 60.), Vec3::ZERO, 60., 150.).is_some());
        assert!(hit(v.from, ray(Vec3::X * 90.), Vec3::ZERO, 60., 150.).is_none());
    }
    #[test]
    fn a_beam_that_goes_behind_the_camera_still_counts_as_nearer() {
        let line = include_str!("effects.wgsl").lines().find_map(|l| l.strip_prefix("const NEAR: f32 = ")).unwrap();
        assert_eq!(line.trim_end_matches(';').parse::<f32>().unwrap(), NEAR);
        // the same sum as there: one end lies before the camera, one far behind it, and between them the graphics card mixes
        for distance in [500., 1000., 2100.] {
            let v = View::new(&Eye { distance, ..usual([0.; 3]) }, (1280, 720));
            let half = 0.5 * v.from.y / -v.ahead.y;
            let clip = |far: f32| v.matrix * (v.from + v.ahead * far).extend(1.);
            let nearer = |far: f32| {
                let (c, away) = (clip(far), clip(far).w.max(half));
                let by = 176f32.min(0.8 * away);
                Vec4::new(c.x, c.y, c.z - NEAR * by / (away - by), c.w)
            };
            let (a, b) = (nearer(distance), nearer(-2000.));
            for far in [0.6, 0.8, 1.] {
                let at = a.lerp(b, (1. - far) * distance / (distance + 2000.));
                assert!(at.z > 0. && at.z / at.w < clip(far * distance).z / (far * distance) - 0.002, "{distance} {far}");
            }
        }
    }
}
