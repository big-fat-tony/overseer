//! Bones and how they move.
use super::shape::{add, sub, turn, V};
use ovr_scene::*;

const RATE: f32 = 24.;

/// What a bone does on top of its rest: degrees (see [`turn`]), a way, a size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bit {
    pub turn: V,
    pub at: V,
    pub size: V,
}
impl Default for Bit {
    fn default() -> Self {
        Bit { turn: [0.; 3], at: [0.; 3], size: [1.; 3] }
    }
}
/// One moment, a [`Bit`] for every bone.
pub struct Frame(pub Vec<Bit>);
/// (0-1 of the clip, degrees on top for some bones); between two of them it goes smoothly.
pub type Key<'a> = (f32, &'a [(usize, V)]);
impl Frame {
    pub fn turn(&mut self, bone: usize, by: V) {
        self.0[bone].turn = add(self.0[bone].turn, by);
    }
    pub fn shift(&mut self, bone: usize, by: V) {
        self.0[bone].at = add(self.0[bone].at, by);
    }
    pub fn keys(&mut self, t: f32, keys: &[Key]) {
        let i = keys.partition_point(|k| k.0 <= t);
        let mut put = |k: &Key, w: f32| k.1.iter().for_each(|(b, v)| self.turn(*b, v.map(|x| x * w)));
        match (i.checked_sub(1).map(|i| &keys[i]), keys.get(i)) {
            (Some(a), Some(b)) => {
                let w = smooth((t - a.0) / (b.0 - a.0));
                put(a, 1. - w);
                put(b, w);
            }
            (Some(a), None) | (None, Some(a)) => put(a, 1.),
            _ => {}
        }
    }
}
pub fn smooth(k: f32) -> f32 {
    let k = k.clamp(0., 1.);
    k * k * (3. - 2. * k)
}
pub fn wave(t: f32) -> f32 {
    (t * std::f32::consts::TAU).sin()
}
/// A straight leg `long` units long that steps `reach` ahead: (thigh, knee, how much lower the hip is) at 0-1 of its cycle. In the first half the
/// foot stands on the ground and goes back evenly.
pub fn step(phase: f32, long: f32, reach: f32) -> (f32, f32, f32) {
    let p = phase.rem_euclid(1.);
    let most = (reach / long).asin();
    if p < 0.5 {
        let a = (reach * (1. - 4. * p) / long).asin();
        return (-a.to_degrees(), 0., long * (1. - a.cos()));
    }
    let k = (p - 0.5) * 2.;
    ((most - 2. * most * smooth(k)).to_degrees(), 80. * (k * std::f32::consts::PI).sin(), 0.)
}
/// How fast it goes with such steps, once round in `seconds`.
pub fn pace(reach: f32, seconds: f32) -> f32 {
    4. * reach / seconds
}

pub struct Move {
    pub name: &'static str,
    pub seconds: f32,
    loops: bool,
    pub pace: Option<f32>,
    frames: Vec<Frame>,
}
pub struct Rig {
    /// (name, parent, place in the model)
    pub bones: Vec<(&'static str, Option<u16>, V)>,
    pub moves: Vec<Move>,
}
impl Rig {
    pub fn new(bones: Vec<(&'static str, Option<u16>, V)>) -> Rig {
        Rig { bones, moves: vec![] }
    }
    /// `make` gets how far the clip is (0-1; a loop is at 1 where it was at 0).
    pub fn add(&mut self, name: &'static str, seconds: f32, loops: bool, mut make: impl FnMut(f32, &mut Frame)) -> &mut Move {
        let n = (seconds * RATE).round().max(1.) as usize;
        let frames = (0..=n).map(|i| {
            let mut f = Frame(vec![Bit::default(); self.bones.len()]);
            make(i as f32 / n as f32, &mut f);
            f
        });
        let frames = frames.collect();
        self.moves.push(Move { name, seconds: n as f32 / RATE, loops, pace: None, frames });
        self.moves.last_mut().unwrap()
    }
    pub fn skeleton(&self) -> Skeleton {
        let bone = |(name, parent, at): &(&str, Option<u16>, V)| Bone {
            name: name.to_string(),
            parent: *parent,
            rest: Place { at: sub(*at, parent.map_or([0.; 3], |p| self.bones[p as usize].2)), ..Default::default() },
            inverse: [1., 0., 0., -at[0], 0., 1., 0., -at[1], 0., 0., 1., -at[2]],
        };
        Skeleton { bones: self.bones.iter().map(bone).collect() }
    }
    pub fn clips(&self) -> (Vec<Clip>, Vec<Animation>) {
        let rest: Vec<V> = self.skeleton().bones.iter().map(|b| b.rest.at).collect();
        let clip = |(i, m): (usize, &Move)| Clip {
            id: name_hash(m.name),
            name: Some(m.name.into()),
            play: Play::One { animation: i as u32, mask: vec![] },
            loops: m.loops,
            parts: vec![],
        };
        let animation = |m: &Move| {
            let track = |b: usize| {
                let of = |f: fn(&Bit) -> V| m.frames.iter().map(|x| f(&x.0[b])).collect::<Vec<_>>();
                let (turns, at, size) = (of(|b| b.turn), of(|b| b.at), of(|b| b.size));
                let turns: Vec<[i16; 4]> = turns.iter().map(|t| turn(*t).map(|x| (x * 32767.).round() as i16)).collect();
                Track { bone: b as u16, turn: short(turns), at: short(at.iter().map(|x| add(*x, rest[b])).collect()), scale: short(size) }
            };
            Animation { frames: m.frames.len() as u32, rate: RATE, adds: false, tracks: (0..self.bones.len()).map(track).collect(), ..Default::default() }
        };
        (self.moves.iter().enumerate().map(clip).collect(), self.moves.iter().map(animation).collect())
    }
}
/// What never changes is said once.
fn short<T: PartialEq + Copy>(v: Vec<T>) -> Vec<T> {
    if v.iter().all(|x| *x == v[0]) {
        vec![v[0]]
    } else {
        v
    }
}

/// Everything about one kind of figure but its name.
pub struct Figure {
    pub rig: Rig,
    pub shape: super::shape::Shape,
    pub scale: f32,
    /// Before the scale: radius, height, health bar.
    pub size: [f32; 3],
}
impl Figure {
    pub fn model(self, name: &str) -> Model {
        let (vertices, indices, count, texture) = self.shape.done();
        let (clips, animations) = self.rig.clips();
        let [radius, tall, bar] = self.size.map(|x| x * self.scale);
        Model {
            name: name.into(),
            vertices,
            indices,
            parts: vec![Part { name: "Body".into(), material: 0, first: 0, count, hidden: false }],
            materials: vec![Material { texture: Some(0), clamp: [true; 2], ..Default::default() }],
            textures: vec![texture],
            skeleton: self.rig.skeleton(),
            clips,
            animations,
            scale: self.scale,
            self_light: 0.5,
            size: Size { radius, tall, bar_height: bar },
            ..Default::default()
        }
    }
}
