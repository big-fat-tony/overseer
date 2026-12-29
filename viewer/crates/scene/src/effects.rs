//! How a shot, a spell or a hit looks: a few emitters that give off short-lived sprites, ribbons and small meshes. A file of a pack has all that one
//! character needs; `ovr-render` draws them, `ovr-motion` says which and where.
//!
//! Everything goes by the time since the effect began, and chance is a number made of the effect and the sprite's place in the row: so the same
//! moment always looks the same, whether it was played or jumped to.
//!
//! Lengths are map units, times seconds, angles degrees, sizes half of what they span. An effect has axes of its own: one that flies has y ahead and z
//! up, any other y up and z ahead.
use crate::{Stored, Texture};
use serde::{Deserialize, Serialize};

/// The list of the effects of a pack, with its version in the name; packs made before there were any have none.
pub const EFFECTS: &str = "effects-4";
/// The list of a pack from before, which is read where there is no new one.
pub const EARLIER: &str = "effects-3";
/// Every picture is a square of so many pixels.
pub const SIDE: u32 = 128;

/// Which files of effects a pack has: "jinx_4" for "effect/jinx_4.ova", by name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EffectList {
    pub patch: String,
    pub names: Vec<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Effects {
    pub patch: String,
    /// By their `Sheet::id`.
    pub pictures: Vec<u64>,
    /// The files these are in, see [`sheets`].
    pub sheets: Vec<u64>,
    pub meshes: Vec<Shell>,
    pub effects: Vec<Effect>,
    /// By `what` and `on`.
    pub uses: Vec<Use>,
}
impl Stored for EffectList {
    const VERSION: u32 = 4;
    fn earlier(version: u32, content: &[u8]) -> Option<Self> {
        (version == 3).then(|| postcard::from_bytes(content).ok())?
    }
}
impl Stored for Effects {
    const VERSION: u32 = 4;
    fn earlier(version: u32, content: &[u8]) -> Option<Self> {
        (version == 3).then(|| postcard::from_bytes(content).ok().map(three::Effects::now))?
    }
}
/// How version 3 was laid out, where that was different: meshes were all there and stood still, and nothing was nearer than it is.
mod three {
    use serde::de::{Deserialize, Deserializer, Error, Visitor};
    #[derive(serde::Deserialize)]
    pub struct Effects {
        patch: String,
        pictures: Vec<u64>,
        sheets: Vec<u64>,
        meshes: Vec<Shell>,
        effects: Vec<Effect>,
        uses: Vec<super::Use>,
    }
    #[derive(serde::Deserialize)]
    struct Effect {
        emitters: Vec<Emitter>,
        lasts: f32,
        fades: f32,
        faint: bool,
    }
    /// The one of today without its last field, `nearer`.
    struct Emitter(super::Emitter);
    impl<'a> Deserialize<'a> for Emitter {
        fn deserialize<D: Deserializer<'a>>(d: D) -> Result<Self, D::Error> {
            super::Emitter::deserialize(ButLast(d)).map(Emitter)
        }
    }
    /// Reads a struct as if its last field was not there; that one has to have a default.
    struct ButLast<D>(D);
    impl<'de, D: Deserializer<'de>> Deserializer<'de> for ButLast<D> {
        type Error = D::Error;
        fn deserialize_struct<V: Visitor<'de>>(self, _: &'static str, fields: &'static [&'static str], v: V) -> Result<V::Value, D::Error> {
            self.0.deserialize_tuple(fields.len() - 1, v)
        }
        fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, D::Error> {
            Err(D::Error::custom("only for a struct"))
        }
        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 char str string bytes byte_buf option unit unit_struct newtype_struct seq tuple tuple_struct map enum
            identifier ignored_any
        }
    }
    #[derive(serde::Deserialize)]
    struct Shell {
        at: Vec<[f32; 3]>,
        uv: Vec<[f32; 2]>,
        corners: Vec<u16>,
    }
    impl Effects {
        pub fn now(self) -> super::Effects {
            let meshes = self.meshes.into_iter().map(|m| super::Shell { at: m.at, uv: m.uv, corners: m.corners, ..Default::default() }).collect();
            let effect = |e: Effect| super::Effect { emitters: e.emitters.into_iter().map(|e| e.0).collect(), lasts: e.lasts, fades: e.fades, faint: e.faint };
            let effects = self.effects.into_iter().map(effect).collect();
            super::Effects { patch: self.patch, pictures: self.pictures, sheets: self.sheets, meshes, effects, uses: self.uses }
        }
    }
}
/// Pictures that the same files of effects need: each is in the pack only once.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sheets {
    pub patch: String,
    pub all: Vec<Sheet>,
}
impl Stored for Sheets {
    const VERSION: u32 = 1;
}
/// Name in the pack of the file of pictures with this number.
pub fn sheets(n: u64) -> String {
    format!("effect/pictures_{n:016x}")
}
/// A picture of `SIDE` pixels a side with all its levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    /// The same picture has the same one everywhere.
    pub id: u64,
    pub picture: Texture,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shell {
    pub at: Vec<[f32; 3]>,
    /// One for each place.
    pub uv: Vec<[f32; 2]>,
    /// Three for each triangle.
    pub corners: Vec<u16>,
    /// How much of it is there at each place, of 255: so its rim can fade. Empty: all of it everywhere.
    pub solid: Vec<u8>,
    /// If it moves by itself: seconds since it began, and where each place is then; straight there in between. Empty: it stays as in `at`.
    pub poses: Vec<(f32, Vec<[f32; 3]>)>,
    /// Seconds after which it moves anew from the front; 0: it stays in its last pose.
    pub again: f32,
}
impl Shell {
    /// Where each place is so many seconds after it began.
    pub fn posed(&self, age: f32) -> std::borrow::Cow<'_, [[f32; 3]]> {
        let age = if self.again > 0. { age.rem_euclid(self.again) } else { age };
        let next = self.poses.partition_point(|p| p.0 <= age);
        match (next.checked_sub(1).and_then(|i| self.poses.get(i)), self.poses.get(next)) {
            (Some(a), Some(b)) => {
                let k = (age - a.0) / (b.0 - a.0).max(1e-6);
                a.1.iter().zip(&b.1).map(|(a, b)| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)).collect()
            }
            (Some(p), None) | (None, Some(p)) => p.1.as_slice().into(),
            (None, None) => self.at.as_slice().into(),
        }
    }
    /// 0-1.
    pub fn solid_at(&self, place: usize) -> f32 {
        self.solid.get(place).map_or(1., |v| *v as f32 / 255.)
    }
}
/// When an effect is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum On {
    /// It is what flies.
    Flies,
    /// On whom it hits.
    Hits,
    /// On the caster, while it is cast; of an attack: with its swing.
    Casts,
    /// In the middle of its area as it hits.
    Lands,
    /// The same, from when the area can be seen until it hits, or as long as it stays.
    Marks,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Use {
    /// [`crate::name_hash`] of the spell.
    pub what: u32,
    pub on: On,
    pub effect: u32,
    /// Seconds in the clip of the cast. Of what is seen on whom it [hits](On::Hits): above 0 it is one burst for all it hurts, see [`Use::one`].
    pub start: f32,
    /// Counted from when the cast goes off, not from when it begins. Of what is seen on whom it [hits](On::Hits): only the first time after each cast,
    /// what comes later under its name (its leftovers, an item that burns) shows nothing.
    /// Not for a spell that first hits more than 1 s after its cast: that is taken for one of those, and its only hit would be lost.
    pub goes: bool,
    /// Where on the body, in the body's own axes (x to its right, y up, z ahead).
    pub at: [f32; 3],
}
impl Use {
    /// It bursts once, where the shot ended, and not on each one that is hurt.
    pub fn one(&self) -> bool {
        self.on == On::Hits && self.start > 0.
    }
    /// The same of a beam that goes through all it hurts: one, to the one farthest from who shot it.
    pub fn through(&self) -> bool {
        self.on == On::Hits && self.start > 1.
    }
}
impl Effects {
    pub fn of(&self, what: u32, on: On) -> &[Use] {
        let from = self.uses.partition_point(|u| (u.what, u.on) < (what, on));
        let n = self.uses[from..].partition_point(|u| (u.what, u.on) == (what, on));
        &self.uses[from..from + n]
    }
    /// Are all its pictures `there`? Files of a pack can be lost, or be of another one.
    pub fn whole(&self, there: impl Fn(u64) -> bool) -> bool {
        self.pictures.iter().all(|id| there(*id))
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    /// The ones beneath first.
    pub emitters: Vec<Emitter>,
    /// Seconds until nothing of it is left by itself; f32::MAX: it lasts until it is ended.
    pub lasts: f32,
    /// Seconds that something of it is still there after it was ended.
    pub fades: f32,
    /// Of what flies: so little is seen of it that the plain streak stays with it.
    pub faint: bool,
}

/// Numbers that change, and a chance for each of them. No numbers: what the asker takes for usual.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Value {
    /// Of what, 0-1; one: it never changes.
    pub times: Vec<f32>,
    /// As many for each time as the value has numbers.
    pub numbers: Vec<f32>,
    /// For each number, what it is multiplied with: (chance 0-1, factor). Empty: 1.
    pub chance: Vec<Vec<[f32; 2]>>,
}
fn between(rows: usize, at: impl Fn(usize) -> f32, x: f32) -> (usize, usize, f32) {
    let next = (0..rows).position(|i| at(i) > x).unwrap_or(rows);
    if next == 0 || next == rows {
        let i = next.min(rows - 1);
        return (i, i, 0.);
    }
    let (a, b) = (at(next - 1), at(next));
    (next - 1, next, (x - a) / (b - a).max(1e-6))
}
impl Value {
    pub fn still(numbers: &[f32]) -> Value {
        Value { times: vec![0.], numbers: numbers.to_vec(), chance: vec![] }
    }
    /// Its numbers at `x` of the way. `chance`: 0-1 for each of them.
    pub fn at<const N: usize>(&self, x: f32, usual: [f32; N], chance: impl Fn(usize) -> f32) -> [f32; N] {
        let rows = self.times.len().min(self.numbers.len() / N);
        if rows == 0 {
            return usual;
        }
        let (a, b, k) = between(rows, |i| self.times[i], x);
        std::array::from_fn(|i| {
            let v = self.numbers[a * N + i] + (self.numbers[b * N + i] - self.numbers[a * N + i]) * k;
            match self.chance.get(i).filter(|c| !c.is_empty()) {
                Some(c) => {
                    let (a, b, k) = between(c.len(), |i| c[i][0], chance(i));
                    v * (c[a][1] + (c[b][1] - c[a][1]) * k)
                }
                None => v,
            }
        })
    }
    /// The largest its first number can be.
    pub fn most(&self, wide: usize, usual: f32) -> f32 {
        let n = self.numbers.iter().step_by(wide.max(1)).copied().reduce(f32::max).unwrap_or(usual);
        n * self.chance.first().and_then(|c| c.iter().map(|c| c[1]).reduce(f32::max)).unwrap_or(1.)
    }
}

/// What one sprite looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Form {
    /// Turned to the eye.
    #[default]
    Face,
    /// The same, but its height lies along the way it moves; so much longer for each unit a second, 0: as it is.
    Along(f32),
    /// Lies in the x and y of its axes.
    Flat,
    /// Goes out from its place along z: x wide, y long, beginning z away.
    Ray,
    /// All of an emitter make one ribbon behind it, in the order they came. Units after which the picture begins anew; 0: once along all of it.
    Trail(f32),
    /// From whoever sent it to where it is. The same units.
    Beam(f32),
    Mesh(u32),
    /// A mesh that is stretched along a beam.
    Chain(u32),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mix {
    #[default]
    Adds,
    Covers,
    /// Hides what is behind it; where the picture is clearer than half it is not there.
    Solid,
}
/// Several pictures in one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frames {
    pub across: u8,
    pub down: u8,
    pub first: u8,
    pub count: u8,
    /// One of them by chance, else the first.
    pub any: bool,
    /// How many a second go by.
    pub rate: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Second {
    /// Its colours are multiplied with the first ones.
    #[default]
    Multiplies,
    /// Where its alpha is under `Emitter::gone` nothing is left.
    Erodes,
}
/// Where sprites begin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Spread {
    #[default]
    Point,
    /// Somewhere in a box that reaches so far to each side.
    Box([f32; 3]),
    /// Somewhere around y: radius, height.
    Round(f32, f32),
    /// Place and speed are turned around these axes, one after the other.
    Turned(Vec<([f32; 3], Value)>),
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Emitter {
    pub form: Form,
    pub mix: Mix,
    /// Lies on the ground, under everybody.
    pub lies: bool,
    /// Its z looks to where it moves, its y up, and `turn` goes from there. (Only what has a side of its own: flat ones and meshes.)
    pub heads: bool,
    /// Its axes are those of the map, not those of what it belongs to.
    pub upright: bool,
    pub picture: u16,
    pub frames: Option<Frames>,
    /// The picture ends at its edge instead of beginning anew.
    pub clamp: bool,
    pub uv_scale: Value,
    pub uv_turn: Value,
    pub uv_from: Value,
    pub uv_goes: Value,
    pub second: Option<(u16, Second)>,
    pub second_scale: Value,
    pub second_turn: Value,
    pub second_clamp: bool,
    pub second_from: Value,
    pub second_goes: Value,
    /// Over the life of a sprite: 0 all of it is there, 1 nothing.
    pub gone: Value,
    /// How soft that edge is, 0-1.
    pub feather: f32,

    /// When it begins, and for how long it gives off sprites (f32::MAX: until it is ended).
    pub start: f32,
    pub lasts: f32,
    /// All `rate` of them at once.
    pub burst: bool,
    /// A second. (This and everything else that says how a sprite begins goes over `lasts`.)
    pub rate: Value,
    pub life: Value,
    /// Seconds a sprite may stay after the effect was ended.
    pub stays: f32,
    /// How much a sprite goes along with what the effect belongs to: 0 it stays behind, 1 it is fixed to it.
    pub bound: Value,

    pub place: Value,
    pub offset: Value,
    pub spread: Spread,
    pub speed: Value,
    /// Added to the speed each second; the same in the axes of the map.
    pub gains: Value,
    pub pull: [f32; 3],
    /// How fast the speed is lost: this share of it a second.
    pub drag: Value,
    /// Around its axes, radians a second.
    pub orbit: Value,
    /// Around x, y, z, and by how much more a second. For what faces the eye the first is its roll.
    pub turn: Value,
    pub spin: Value,

    pub size: Value,
    /// Over the life of a sprite.
    pub grows: Value,
    /// The first number of the size counts for all.
    pub even: bool,
    pub tint: Value,
    /// Over the life of a sprite.
    pub fades: Value,
    /// Shows in front of what stands up to so far before it, as a thing that is worn does before the body.
    #[serde(default)]
    pub nearer: f32,
}

/// An effect under way: one of a file, where, and since when.
#[derive(Clone, Debug, PartialEq)]
pub struct Played {
    /// "jinx_4"
    pub file: String,
    pub effect: u32,
    /// Another one for each, the same as long as it is there.
    pub seed: u32,
    /// Seconds since it began, and since it was ended; None: it goes on.
    pub age: f32,
    pub over: Option<f32>,
    /// Where it began and where it is now, or was when it was ended: it went straight there, always as fast.
    pub from: [f32; 3],
    pub at: [f32; 3],
    /// To where it looks, on the map.
    pub ahead: [f32; 2],
    pub flies: bool,
    /// Where the one is who sent it.
    pub tied: [f32; 3],
    /// 0-1: fainter where there is much to read.
    pub strength: f32,
    pub scale: f32,
    /// How much of it goes where the watching team does not see the ground, as for `stage::Drawn`.
    pub lit: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_part_moves_straight_from_pose_to_pose() {
        let high = |again: f32, age: f32| Shell { at: vec![[9.; 3]], poses: vec![(0., vec![[0.; 3]]), (1., vec![[0., 10., 0.]])], again, ..Default::default() }.posed(age)[0][1];
        assert_eq!([high(0., 0.), high(0., 0.25), high(0., 5.), high(1., 1.5)], [0., 2.5, 10., 5.]);
        assert_eq!(Shell { at: vec![[9.; 3]], ..Default::default() }.posed(1.)[0], [9.; 3]);
    }
    #[test]
    fn the_list_is_named_by_its_version() {
        assert_eq!(EFFECTS, format!("effects-{}", EffectList::VERSION));
    }
    /// An invented effect as the viewer that had version 3 wrote it: with everything set that such a file can have.
    #[rustfmt::skip]
    const THREE: &[u8] = &[
        79, 86, 65, 49, 3, 0, 0, 0, 3, 49, 46, 50, 1, 7, 1, 9, 1, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 63, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 64, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 63, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 63, 3, 0, 1, 2,
        1, 1, 0, 0, 0, 0, 0, 0, 1, 2, 1, 0, 2, 0, 0, 0, 128, 64, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 63, 0, 0, 0, 0, 1, 0, 1, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64, 64, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 64, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 191, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
        0, 0, 0, 0, 1, 0, 0, 240, 65, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 128, 62, 0, 0, 0, 64, 64, 0, 0, 0, 63, 1, 1, 5, 1, 0, 0,
        0, 128, 62, 1, 0, 0, 128, 63, 0, 0, 0, 64, 0, 0, 64, 64,
    ];
    #[test]
    fn a_file_of_the_version_before_is_read() {
        let e: Effects = crate::from_bytes(THREE).unwrap();
        let v = |x: f32| Value::still(&[x]);
        let mesh = Shell { at: vec![[0.; 3], [1., 0., 0.], [0., 2., 0.]], uv: vec![[0., 0.], [1., 0.], [0., 1.]], corners: vec![0, 1, 2], ..Default::default() };
        let frames = Some(Frames { across: 2, down: 1, first: 0, count: 2, any: false, rate: 4. });
        let sprite = Emitter { frames, uv_from: v(0.5), second: Some((0, Second::Erodes)), lasts: 3., rate: v(2.), size: v(30.), pull: [0., -1., 0.], fades: v(0.25), ..Default::default() };
        let wanted = Effects {
            patch: "1.2".into(),
            pictures: vec![7],
            sheets: vec![9],
            meshes: vec![mesh],
            effects: vec![Effect { emitters: vec![sprite], lasts: 3., fades: 0.5, faint: true }],
            uses: vec![Use { what: 5, on: On::Hits, effect: 0, start: 0.25, goes: true, at: [1., 2., 3.] }],
        };
        assert_eq!(e, wanted);
        // its parts stand still and are all there, and what is written now is read as before
        assert_eq!((e.meshes[0].posed(7.)[1], e.meshes[0].solid_at(1)), ([1., 0., 0.], 1.));
        assert_eq!(crate::from_bytes::<Effects>(&crate::to_bytes(&e)).unwrap(), e);
    }
    #[test]
    fn a_list_of_the_version_before_is_read_and_no_older_one() {
        let list = |version: u8| {
            let mut b = crate::to_bytes(&EffectList { patch: "1.2".into(), names: vec!["a_0".into()] });
            b[4] = version;
            crate::from_bytes::<EffectList>(&b).map(|l| l.names)
        };
        assert_eq!(list(3), Ok(vec!["a_0".to_string()]));
        assert!(list(2).is_err() && list(5).is_err());
        assert_eq!(EARLIER, "effects-3");
    }
    #[test]
    fn a_mesh_is_solid_where_nothing_else_is_said() {
        let of = |solid: &[u8]| [0, 1].map(|i| Shell { solid: solid.to_vec(), ..Default::default() }.solid_at(i));
        assert_eq!((of(&[]), of(&[0, 255])), ([1., 1.], [0., 1.]));
    }
    #[test]
    fn values_change_and_vary() {
        let v = Value { times: vec![0., 1.], numbers: vec![10., 0., 20., 100.], chance: vec![vec![[0., 0.5], [1., 1.5]], vec![]] };
        assert_eq!(v.at(0.5, [0.; 2], |_| 0.5), [15., 50.]);
        assert_eq!(v.at(9., [0.; 2], |_| 0.), [10., 100.]);
        assert_eq!((v.most(2, 1.), Value::default().most(1, 3.)), (30., 3.));
        assert_eq!(Value::default().at(0.3, [7.], |_| 0.), [7.]);
        assert_eq!(Value::still(&[2., 3.]).at(0.3, [0.; 2], |_| 0.), [2., 3.]);
    }
    #[test]
    fn uses_are_found() {
        let one = |what, on, effect| Use { what, on, effect, start: 0., at: [0.; 3], goes: false };
        let e = Effects { uses: vec![one(1, On::Flies, 0), one(1, On::Casts, 1), one(1, On::Casts, 2), one(5, On::Hits, 3)], ..Default::default() };
        let n = |what, on| e.of(what, on).iter().map(|u| u.effect).collect::<Vec<_>>();
        assert_eq!((n(1, On::Casts), n(1, On::Hits), n(5, On::Hits), n(9, On::Flies)), (vec![1, 2], vec![], vec![3], vec![]));
    }
    #[test]
    fn a_picture_that_is_missing_is_told() {
        let e = Effects { pictures: vec![3, 8], ..Default::default() };
        assert_eq!((e.whole(|id| id != 5), e.whole(|id| id != 8), Effects::default().whole(|_| false)), (true, false, true));
    }
}
