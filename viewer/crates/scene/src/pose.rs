//! Bones, animations, and what a moment of an animation looks like.
use serde::{Deserialize, Serialize};

/// Rotation (x y z w), place, size.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub turn: [f32; 4],
    pub at: [f32; 3],
    pub scale: [f32; 3],
}
impl Default for Place {
    fn default() -> Self {
        Place { turn: [0., 0., 0., 1.], at: [0.; 3], scale: [1.; 3] }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bone {
    pub name: String,
    /// Always before it in the list; None: a root.
    pub parent: Option<u16>,
    /// Against its parent, when nothing plays.
    pub rest: Place,
    /// From the model to the bone: three rows of a matrix [xx xy xz tx ...].
    pub inverse: [f32; 12],
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
}
/// Sampled evenly: every track has one value (it never changes) or `frames` of them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    pub frames: u32,
    /// Frames a second.
    pub rate: f32,
    /// Turns, moves and sizes on top of what the bones do already (a head that looks sideways), instead of in place of it.
    pub adds: bool,
    pub tracks: Vec<Track>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub bone: u16,
    /// Four snorm16 each.
    #[serde(with = "turns")]
    pub turn: Vec<[i16; 4]>,
    #[serde(with = "threes")]
    pub at: Vec<[f32; 3]>,
    #[serde(with = "threes")]
    pub scale: Vec<[f32; 3]>,
}
/// In the file 8 bytes each, instead of up to 12.
mod turns {
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &[[i16; 4]], s: S) -> Result<S::Ok, S::Error> {
        serde_bytes::serialize(&v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>(), s)
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<[i16; 4]>, D::Error> {
        let b: Vec<u8> = serde_bytes::deserialize(d)?;
        Ok(b.as_chunks::<8>().0.iter().map(|c| std::array::from_fn(|i| i16::from_le_bytes([c[i * 2], c[i * 2 + 1]]))).collect())
    }
}
/// In the file the lowest and highest of each number, then 16 bits each between them. One alone goes as it is.
mod threes {
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &[[f32; 3]], s: S) -> Result<S::Ok, S::Error> {
        let mut b = vec![];
        if v.len() < 2 {
            b.extend(v.iter().flatten().flat_map(|x| x.to_le_bytes()));
            return serde_bytes::serialize(&b, s);
        }
        let low: [f32; 3] = std::array::from_fn(|c| v.iter().map(|x| x[c]).fold(f32::MAX, f32::min));
        let high: [f32; 3] = std::array::from_fn(|c| v.iter().map(|x| x[c]).fold(f32::MIN, f32::max));
        b.extend(low.iter().chain(&high).flat_map(|x| x.to_le_bytes()));
        for x in v {
            for c in 0..3 {
                let k = if high[c] > low[c] { (x[c] - low[c]) / (high[c] - low[c]) } else { 0. };
                b.extend(((k * 65535.).round() as u16).to_le_bytes());
            }
        }
        serde_bytes::serialize(&b, s)
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<[f32; 3]>, D::Error> {
        let b: Vec<u8> = serde_bytes::deserialize(d)?;
        let three = |b: &[u8]| -> [f32; 3] { std::array::from_fn(|i| f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]])) };
        if b.len() < 24 {
            return Ok(b.as_chunks::<12>().0.iter().map(|c| three(c)).collect());
        }
        let (low, high) = (three(&b), three(&b[12..]));
        Ok(b[24..]
            .as_chunks::<6>()
            .0
            .iter()
            .map(|x| std::array::from_fn(|c| low[c] + (high[c] - low[c]) * u16::from_le_bytes([x[c * 2], x[c * 2 + 1]]) as f32 / 65535.))
            .collect())
    }
}

type Matrix = [f32; 12];
pub(crate) fn times(a: &Matrix, b: &Matrix) -> Matrix {
    let mut o = [0.; 12];
    for r in 0..3 {
        for c in 0..4 {
            o[r * 4 + c] = (0..3).map(|k| a[r * 4 + k] * b[k * 4 + c]).sum::<f32>() + if c == 3 { a[r * 4 + 3] } else { 0. };
        }
    }
    o
}
impl Place {
    pub fn matrix(&self) -> Matrix {
        let [x, y, z, w] = self.turn;
        let [a, b, c] = self.scale;
        let [tx, ty, tz] = self.at;
        [
            (1. - 2. * (y * y + z * z)) * a,
            2. * (x * y - z * w) * b,
            2. * (x * z + y * w) * c,
            tx,
            2. * (x * y + z * w) * a,
            (1. - 2. * (x * x + z * z)) * b,
            2. * (y * z - x * w) * c,
            ty,
            2. * (x * z - y * w) * a,
            2. * (y * z + x * w) * b,
            (1. - 2. * (x * x + y * y)) * c,
            tz,
        ]
    }
    /// From `self` (0) to `o` (1), the short way around.
    pub fn towards(&self, o: &Place, k: f32) -> Place {
        let near = self.turn.iter().zip(&o.turn).map(|(a, b)| a * b).sum::<f32>() >= 0.;
        let mix = |a: f32, b: f32| a + (b - a) * k;
        let mut turn: [f32; 4] = std::array::from_fn(|i| mix(self.turn[i], if near { o.turn[i] } else { -o.turn[i] }));
        let l = turn.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
        turn.iter_mut().for_each(|x| *x /= l);
        Place { turn, at: std::array::from_fn(|i| mix(self.at[i], o.at[i])), scale: std::array::from_fn(|i| mix(self.scale[i], o.scale[i])) }
    }
}
/// Two rotations as one: `b` in the frame that `a` has turned.
fn after([ax, ay, az, aw]: [f32; 4], [bx, by, bz, bw]: [f32; 4]) -> [f32; 4] {
    [aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz]
}
/// Seconds at the end of a loop in which it finds back to its start.
const CLOSES: f32 = 0.2;
impl Animation {
    pub fn seconds(&self) -> f32 {
        if self.rate > 0. {
            self.frames.saturating_sub(1) as f32 / self.rate
        } else {
            0.
        }
    }
    /// Puts the moment `t` (seconds) into `pose`; bones without a track stay as they are. A loop comes back to its start, else the last frame stays.
    /// What a loop's last frame lacks to its first is made up over the end of it: many were not drawn to go round.
    pub fn pose(&self, t: f32, loops: bool, pose: &mut [Place]) {
        let last = self.frames.saturating_sub(1) as f32;
        let mut f = (t * self.rate).max(0.);
        f = if loops && last > 0. { f % last } else { f.min(last) };
        let (i, k) = (f as usize, f.fract());
        let of = |n: usize| (i.min(n - 1), (i + 1).min(n - 1));
        let quat = |q: [i16; 4]| q.map(|x| x as f32 / 32767.);
        // how much of it at this moment
        let long = (CLOSES * self.rate).min(last / 2.);
        let close = if loops && last > 0. { ((f - (last - long)) / long).clamp(0., 1.) } else { 0. };
        let close = close * close * (3. - 2. * close);
        for tr in &self.tracks {
            let Some(p) = pose.get_mut(tr.bone as usize) else { continue };
            if !tr.turn.is_empty() {
                let (a, b) = of(tr.turn.len());
                let from = Place { turn: quat(tr.turn[a]), ..*p };
                let mut now = from.towards(&Place { turn: quat(tr.turn[b]), ..*p }, k).turn;
                if close > 0. && tr.turn.len() > 1 {
                    let [x, y, z, w] = quat(tr.turn[tr.turn.len() - 1]);
                    let lacks = after([-x, -y, -z, w], quat(tr.turn[0]));
                    now = after(now, Place::default().towards(&Place { turn: lacks, ..Default::default() }, close).turn);
                }
                p.turn = if self.adds { after(p.turn, now) } else { now };
            }
            for (i, (list, to)) in [(&tr.at, &mut p.at), (&tr.scale, &mut p.scale)].into_iter().enumerate() {
                if !list.is_empty() {
                    let (a, b) = of(list.len());
                    let lacks = |c: usize| close * (list[0][c] - list[list.len() - 1][c]);
                    let now: [f32; 3] = std::array::from_fn(|c| list[a][c] + (list[b][c] - list[a][c]) * k + lacks(c));
                    *to = std::array::from_fn(|c| match (self.adds, i) {
                        (false, _) => now[c],
                        (_, 0) => to[c] + now[c],
                        _ => to[c] * now[c],
                    });
                }
            }
        }
    }
}
impl Skeleton {
    pub fn rest(&self) -> Vec<Place> {
        self.bones.iter().map(|b| b.rest).collect()
    }
    /// Where each bone is in the model.
    pub fn stand(&self, pose: &[Place]) -> Vec<Matrix> {
        let mut out: Vec<Matrix> = Vec::with_capacity(self.bones.len());
        for (b, p) in self.bones.iter().zip(pose) {
            let m = p.matrix();
            out.push(b.parent.map_or(m, |i| times(&out[i as usize], &m)));
        }
        out
    }
    /// What the vertices are multiplied by, three rows a bone, one after the other in `out`.
    pub fn skin(&self, pose: &[Place], out: &mut Vec<Matrix>) {
        out.extend(self.stand(pose).iter().zip(&self.bones).map(|(m, b)| times(m, &b.inverse)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bone(parent: Option<u16>, at: [f32; 3], inverse_at: [f32; 3]) -> Bone {
        let [x, y, z] = inverse_at;
        Bone { name: String::new(), parent, rest: Place { at, ..Default::default() }, inverse: [1., 0., 0., x, 0., 1., 0., y, 0., 0., 1., z] }
    }
    #[test]
    fn at_rest_nothing_moves() {
        let s = Skeleton { bones: vec![bone(None, [0., 5., 0.], [0., -5., 0.]), bone(Some(0), [1., 0., 0.], [-1., -5., 0.])] };
        let mut m = vec![];
        s.skin(&s.rest(), &mut m);
        assert!(m.iter().all(|m| m.iter().zip([1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.]).all(|(a, b)| (a - b).abs() < 1e-6)));
    }
    #[test]
    fn a_turned_parent_carries_its_child() {
        let s = Skeleton { bones: vec![bone(None, [0.; 3], [0.; 3]), bone(Some(0), [1., 0., 0.], [-1., 0., 0.])] };
        let h = std::f32::consts::FRAC_1_SQRT_2;
        // a quarter turn around the upright axis takes x to -z
        let a = Animation {
            frames: 1,
            rate: 30.,
            adds: false,
            tracks: vec![Track { bone: 0, turn: vec![[0, (h * 32767.) as i16, 0, (h * 32767.) as i16]], ..Default::default() }],
        };
        let mut p = s.rest();
        a.pose(0., true, &mut p);
        let m = s.stand(&p)[1];
        assert!(m[3].abs() < 1e-3 && (m[11] + 1.).abs() < 1e-3, "{m:?}");
    }
    #[test]
    fn on_top_of_what_is_there() {
        let h = (std::f32::consts::FRAC_1_SQRT_2 * 32767.) as i16;
        let a = Animation {
            frames: 1,
            rate: 30.,
            adds: true,
            tracks: vec![Track { bone: 0, turn: vec![[0, h, 0, h]], at: vec![[1., 0., 0.]], scale: vec![[2.; 3]] }],
        };
        let mut p = [Place { at: [5., 6., 7.], scale: [3.; 3], ..Default::default() }];
        a.pose(0., false, &mut p);
        a.pose(0., false, &mut p);
        assert_eq!((p[0].at, p[0].scale), ([7., 6., 7.], [12.; 3]));
        // twice a quarter is a half
        assert!((p[0].turn[1] - 1.).abs() < 1e-3 && p[0].turn[3].abs() < 1e-3, "{:?}", p[0].turn);
    }
    #[test]
    fn packed_and_back() {
        let at: Vec<[f32; 3]> = (0..50).map(|i| [i as f32 * 3.7 - 90., 5., (i as f32).sin()]).collect();
        let t = Track { bone: 3, turn: vec![[1, -2, 32767, -32767]; 2], at: at.clone(), scale: vec![[1.5, 2., 3.]] };
        let back: Track = postcard::from_bytes(&postcard::to_allocvec(&t).unwrap()).unwrap();
        assert_eq!((back.bone, &back.turn, &back.scale), (3, &t.turn, &t.scale));
        assert!(back.at.len() == 50 && back.at.iter().flatten().zip(at.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.002));
        assert_eq!(postcard::from_bytes::<Track>(&postcard::to_allocvec(&Track::default()).unwrap()).unwrap(), Track::default());
    }
    #[test]
    fn a_loop_finds_back_to_its_start() {
        let h = (std::f32::consts::FRAC_1_SQRT_2 * 32767.) as i16;
        let turn = vec![[0, 0, 0, 32767], [0, 0, 0, 32767], [0, h, 0, h], [0, h, 0, h]];
        let tracks = vec![Track { bone: 0, at: vec![[0.; 3], [10., 0., 0.], [20., 0., 0.], [30., 0., 0.]], turn, scale: vec![] }];
        let a = Animation { frames: 4, rate: 10., adds: false, tracks };
        let at = |t: f32, loops: bool| {
            let mut p = [Place::default()];
            a.pose(t, loops, &mut p);
            (p[0].at[0], p[0].turn[1])
        };
        assert!(at(0.2999, true).0 < 0.1 && at(0.2999, true).1.abs() < 0.01, "{:?}", at(0.2999, true));
        assert!((at(0.1, true).0 - 10.).abs() < 1e-3 && (at(0.2999, false).0 - 29.99).abs() < 0.01);
    }
    #[test]
    fn between_frames_and_around() {
        let a =
            Animation { frames: 3, rate: 10., adds: false, tracks: vec![Track { bone: 0, at: vec![[0.; 3], [10., 0., 0.], [0.; 3]], ..Default::default() }] };
        let x = |t: f32, loops: bool| {
            let mut p = [Place::default()];
            a.pose(t, loops, &mut p);
            p[0].at[0]
        };
        assert!((x(0.05, false) - 5.).abs() < 1e-4 && (x(0.25, true) - 5.).abs() < 1e-3 && x(9., false) == 0. && a.seconds() == 0.2);
    }
}
