//! What the renderer draws. Two sources make it: `ovr-own`, our own shapes in code, and a pack of files on the user's computer. One file is one [`Model`], [`Terrain`] or [`Index`].
//!
//! Everything is in the game's own space: x to the east, y up, z to the north, map units, left-handed; the front of a triangle winds as in
//! the game's files. Angles in radians. Buffers go to the graphics card as they are, so they are little endian and packed as said here.
//!
//! A pack made from the game's files holds Riot's work: it stays on the computer it was made on and is never part of this repository or the app.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::borrow::Cow;

pub mod act;
pub mod alone;
pub mod bits;
pub mod chroma;
pub mod effects;
pub mod extras;
pub mod land;
pub mod numbers;
mod pose;
pub mod sight;
pub mod small;
pub mod stage;
mod timings;
pub use pose::*;
pub use timings::*;

/// The file of the timings, with their version in the name: a pack can hold those of an older viewer beside it, and neither has to wait for the other.
pub const TIMINGS: &str = "timings-9";
/// The version before is read too, where a pack has only that ([`Timings::read`]): the viewer is often newer than the pack for a while.
pub const TIMINGS_BEFORE: &str = "timings-8";
/// The same of one patch: the file for "16.22", or for "16.22.8469498".
pub fn timings_of(patch: &str) -> String {
    of_patch(TIMINGS, patch)
}
/// And of the version before.
pub fn timings_before_of(patch: &str) -> String {
    of_patch(TIMINGS_BEFORE, patch)
}
fn of_patch(timings: &str, patch: &str) -> String {
    // (no dot: servers of packs take only small letters, digits, - and _ in a name)
    format!("{timings}-{}", short(patch).replace('.', "-"))
}
/// "16.22" of "16.22.8469498".
pub fn short(patch: &str) -> &str {
    patch.match_indices('.').nth(1).map_or(patch, |(i, _)| &patch[..i])
}
/// Goes up with every change to a type here; the converter makes everything anew then. The table of the spells has its own.
pub const VERSION: u32 = 5;
/// What can be a file, and the version of its types.
pub trait Stored: Sized {
    const VERSION: u32 = VERSION;
    /// From what a file of another version has, if that can be read still: a new viewer often runs before the pack that belongs to it is there.
    fn earlier(_version: u32, _content: &[u8]) -> Option<Self> {
        None
    }
    /// What came to it later: it lies behind the content, where a viewer from before that does not look. So neither needs another version.
    fn behind(&self) -> Vec<u8> {
        vec![]
    }
    fn with_behind(self, _behind: &[u8]) -> Self {
        self
    }
}
impl Stored for Model {}
impl Stored for Terrain {}
impl Stored for Index {}
/// The patch, with which every file begins.
impl Stored for String {}
impl Stored for Timings {
    const VERSION: u32 = 9;
    fn behind(&self) -> Vec<u8> {
        let of = |f: fn(&Timing) -> &Vec<(u32, f32)>| self.characters.iter().map(f).collect::<Vec<_>>();
        let (pulls, heights) = (of(|c| &c.pulls), of(|c| &c.heights));
        let starts: Vec<_> = self.characters.iter().map(|c| &c.starts).collect();
        // (each after those that are older, so that a viewer that knows only those reads them as before)
        let wide: Vec<f32> = self.characters.iter().map(|c| c.wide).collect();
        let last = [pulls.iter().any(|p| !p.is_empty()), heights.iter().any(|p| !p.is_empty()), starts.iter().any(|p| !p.is_empty()), wide.iter().any(|w| *w > 0.), !self.throws.is_empty()].iter().rposition(|x| *x);
        let mut b = vec![];
        if last >= Some(0) {
            b.extend(postcard::to_allocvec(&pulls).expect("plain data"));
        }
        if last >= Some(1) {
            b.extend(postcard::to_allocvec(&heights).expect("plain data"));
        }
        if last >= Some(2) {
            b.extend(postcard::to_allocvec(&starts).expect("plain data"));
        }
        if last >= Some(3) {
            b.extend(postcard::to_allocvec(&wide).expect("plain data"));
        }
        if last >= Some(4) {
            b.extend(postcard::to_allocvec(&self.throws).expect("plain data"));
        }
        b
    }
    fn with_behind(mut self, behind: &[u8]) -> Self {
        let (pulls, rest): (Vec<Vec<(u32, f32)>>, _) = postcard::take_from_bytes(behind).unwrap_or_default();
        let (heights, rest): (Vec<Vec<(u32, f32)>>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let (starts, rest): (Vec<Vec<(u32, u32)>>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let (wide, rest): (Vec<f32>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        self.throws = postcard::from_bytes(rest).unwrap_or_default();
        self.characters.iter_mut().zip(pulls).for_each(|(c, p)| c.pulls = p);
        self.characters.iter_mut().zip(heights).for_each(|(c, p)| c.heights = p);
        self.characters.iter_mut().zip(starts).for_each(|(c, p)| c.starts = p);
        self.characters.iter_mut().zip(wide).for_each(|(c, w)| c.wide = w);
        self
    }
}
impl Stored for numbers::Numbers {
    const VERSION: u32 = 1;
}
/// The file of [`numbers::Numbers`] of one patch.
pub fn numbers_of(patch: &str) -> String {
    of_patch("numbers-1", patch)
}
const MAGIC: [u8; 4] = *b"OVA1";

/// The game's hash of a class, field, bone, submesh or clip name: FNV-1a of the lower case.
pub fn name_hash(name: &str) -> u32 {
    name_and(0x811c_9dc5, name)
}
/// The hash of a name with `more` behind it, from that of the name.
pub fn name_and(name: u32, more: &str) -> u32 {
    more.bytes().fold(name, |h, b| (h ^ b.to_ascii_lowercase() as u32).wrapping_mul(0x0100_0193))
}
#[test]
fn a_longer_name_is_hashed_from_the_shorter_one() {
    assert_eq!(name_and(name_hash("SpellQ"), "#Leap"), name_hash("spellq#leap"));
}

pub fn to_bytes<T: Serialize + Stored>(x: &T) -> Vec<u8> {
    let mut b = MAGIC.to_vec();
    b.extend(T::VERSION.to_le_bytes());
    b.extend(postcard::to_allocvec(x).expect("plain data"));
    b.extend(x.behind());
    b
}
pub fn from_bytes<T: DeserializeOwned + Stored>(b: &[u8]) -> Result<T, String> {
    let (version, content) = parts(b)?;
    if version == T::VERSION {
        let (x, behind) = postcard::take_from_bytes::<T>(content).map_err(|e| e.to_string())?;
        return Ok(x.with_behind(behind));
    }
    T::earlier(version, content).ok_or_else(|| other(version, T::VERSION))
}
/// The version of a file and its content.
fn parts(b: &[u8]) -> Result<(u32, &[u8]), String> {
    if b.len() < 8 || b[..4] != MAGIC {
        return Err("not a file of the viewer's cache".into());
    }
    Ok((u32::from_le_bytes(b[4..8].try_into().unwrap()), &b[8..]))
}
/// Where a file's content is, if it is one of this version.
fn check(b: &[u8], version: u32) -> Result<std::ops::RangeFrom<usize>, String> {
    let (v, _) = parts(b)?;
    if v != version {
        return Err(other(v, version));
    }
    Ok(8..)
}
fn other(v: u32, version: u32) -> String {
    format!("made by another version ({v}, this is {version}): convert the game's files again")
}

// ------------------------------------------------------------------------------------------------ pictures
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Pixels {
    /// Block compressed, as in the game's files.
    Bc1,
    Bc3,
    Bc5,
    Bc7,
    Rgba8,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub pixels: Pixels,
    /// Levels from the largest on, one after the other without gaps. Colours are sRGB.
    pub levels: u32,
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Blend {
    /// No pixel shows what is behind it, but those under `cutoff` are left out.
    Solid,
    /// rgb * a + behind * (1 - a). With a `cutoff` it is an edge made soft (leaves): writes depth, needs no sorting. Without: it lies on
    /// something, writes no depth, and is drawn in the order of the pieces.
    Alpha,
    /// Colour already multiplied by alpha.
    Premultiplied,
    Add,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    /// Number in `textures`; None: white.
    pub texture: Option<u32>,
    /// Glow, added unlit.
    pub glow: Option<u32>,
    pub blend: Blend,
    /// Alpha below this is not drawn; 0: everything is.
    pub cutoff: f32,
    pub tint: [f32; 4],
    pub two_sided: bool,
    /// Not lit: sun and sky do nothing (on the map their light is painted in). Shadows of units may still fall on it.
    pub unlit: bool,
    /// Clamp instead of repeat, across and down.
    pub clamp: [bool; 2],
    /// The picture moves by this much of itself a second (water).
    pub scroll: [f32; 2],
    /// How far it leans with the wind at most, map units (grass, leaves); 0: nothing.
    pub sway: f32,
}
impl Default for Material {
    fn default() -> Self {
        Material {
            texture: None,
            glow: None,
            blend: Blend::Solid,
            cutoff: 0.,
            tint: [1.; 4],
            two_sided: false,
            unlit: false,
            clamp: [false; 2],
            scroll: [0.; 2],
            sway: 0.,
        }
    }
}

// ------------------------------------------------------------------------------------------------ the map
/// One vertex of the map: 28 bytes.
/// position f32x3, normal snorm8x4 (w 0), colour unorm8x4, uv f32x2 (halves are too coarse: walls repeat their picture many times).
///
/// The map's colour, all of it with the numbers as they are in the picture files (gamma encoded, NOT made linear):
///   out.rgb = picture.rgb * tint.rgb * colour.rgb        out.a = picture.a * tint.a
/// Nothing else: the light of the Rift is painted into its pictures (the game's materials all say NO_BAKED_LIGHTING), so the sun and sky of
/// [`Light`] are for models only. The game's "tint * 2" is already in `tint`. Then what the material's `blend` says, and dimmer where the
/// viewer's team does not see.
/// colour.rgb: white, but for the brush, where it is the ground's tint. colour.a is no opacity: it says how much of `Material::sway` this
/// vertex takes (0 at the root of a blade, 1 at its tip).
pub const TERRAIN_STRIDE: usize = 28;
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Terrain {
    /// "16.24.8469498", and which look of the map ("base_srx").
    pub patch: String,
    pub look: String,
    #[serde(with = "serde_bytes")]
    pub vertices: Vec<u8>,
    /// u32 each
    #[serde(with = "serde_bytes")]
    pub indices: Vec<u8>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    /// Sorted so that neighbours can be drawn together; solid ones first.
    pub pieces: Vec<Piece>,
    pub light: Light,
    /// Height of the ground on a grid, to stand things on it.
    pub ground: Ground,
    /// Buildings that stand and fall, and things that only decorate (shop keepers): models drawn at a place.
    pub things: Vec<Thing>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub material: u32,
    /// Baked light, a number in `textures`. The Rift has none: always None, and there is no second uv for it.
    pub baked: Option<u32>,
    pub first: u32,
    pub count: u32,
    pub low: [f32; 3],
    pub high: [f32; 3],
    /// Which states of the map it belongs to: bit 0 the usual one, then the changes that dragons make: 1 infernal, 2 mountain, 3 ocean,
    /// 4 cloud, 5 hextech, 6 chemtech.
    pub layers: u8,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub sun: [f32; 3],
    /// To where it shines.
    pub direction: [f32; 3],
    pub sky: [f32; 3],
    pub horizon: [f32; 3],
    pub below: [f32; 3],
    /// Baked light is multiplied by this.
    pub baked_scale: f32,
    pub fog: [f32; 4],
    /// Heights between which the fog begins and is full.
    pub fog_from_to: [f32; 2],
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ground {
    pub low: [f32; 2],
    pub cell: f32,
    pub width: u32,
    pub height: u32,
    /// Row by row from the south, west to east.
    pub heights: Vec<f32>,
    /// What the square is whose south west corner that place is: 1 a wall that nobody sees through, 2 brush. As many as heights, or none.
    pub cells: Vec<u8>,
}
impl Ground {
    /// Height at a place, between its four neighbours.
    pub fn at(&self, x: f32, z: f32) -> f32 {
        if self.width < 2 || self.height < 2 || self.cell <= 0. {
            return 0.;
        }
        let u = ((x - self.low[0]) / self.cell).clamp(0., self.width as f32 - 1.001);
        let v = ((z - self.low[1]) / self.cell).clamp(0., self.height as f32 - 1.001);
        let (i, j) = (u as usize, v as usize);
        let h = |i: usize, j: usize| self.heights.get(j * self.width as usize + i).copied().unwrap_or(0.);
        let (a, b) = (u.fract(), v.fract());
        (h(i, j) * (1. - a) + h(i + 1, j) * a) * (1. - b) + (h(i, j + 1) * (1. - a) + h(i + 1, j + 1) * a) * b
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thing {
    /// File of its model in the cache, without the ending: "unit/sruap_turret_chaos1".
    pub model: String,
    /// The game's name of the object: "Turret_T1_C_05_A".
    pub name: String,
    pub at: [f32; 3],
    /// Turn around the upright axis.
    pub turn: f32,
    pub scale: f32,
}

// ------------------------------------------------------------------------------------------------ models
/// One vertex of a model: 28 bytes.
/// position f32x3, normal snorm8x4 (w 0), uv f16x2, bones u8x4 (numbers in `Skeleton::bones`), weights unorm8x4.
pub const MODEL_STRIDE: usize = 28;
/// Bones a model can have at most.
pub const MAX_BONES: usize = 256;
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub patch: String,
    /// "Jinx" and the skin's number
    pub name: String,
    pub skin: u32,
    #[serde(with = "serde_bytes")]
    pub vertices: Vec<u8>,
    /// u16 each
    #[serde(with = "serde_bytes")]
    pub indices: Vec<u8>,
    pub parts: Vec<Part>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    pub skeleton: Skeleton,
    pub clips: Vec<Clip>,
    pub animations: Vec<Animation>,
    /// The whole model is drawn this much larger.
    pub scale: f32,
    /// How much of its colours shows whatever the light (0-1); champions stand out from the map by it.
    pub self_light: f32,
    pub size: Size,
    #[serde(skip)]
    pub found: Found,
}
/// Where each clip of a model is, by its hash; put together when one is first asked for. Not part of what a model is, nor of its file.
#[derive(Clone, Debug, Default)]
pub struct Found(std::sync::OnceLock<Vec<(u32, u32)>>);
impl PartialEq for Found {
    fn eq(&self, _: &Found) -> bool {
        true
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Size {
    /// Radius of the body on the ground and the height of its head, in map units (`scale` is in both already).
    pub radius: f32,
    pub tall: f32,
    /// The game's own number for the health bar, 100 for most champions. Its lower edge is as many map units above the ground, and from there
    /// this times [`act::BAR_LIFT`] picture heights higher on the screen, however near the camera is.
    pub bar_height: f32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    pub material: u32,
    pub first: u32,
    pub count: u32,
    /// Hidden until a clip shows it.
    pub hidden: bool,
}

/// Which model belongs to what a replay names. Names are in lower case, models without the ending: "champion/jinx_0", "unit/sru_blue".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Index {
    pub patch: String,
    /// (the game's name of a unit, model), by name; "turret_3" is skin 3. Also the kinds of ovr-format that have no name with them:
    /// "melee_blue", "siege_red", "wardcontrol", "baron".
    pub units: Vec<(String, String)>,
    /// (Data Dragon's id of a champion, skin, model), by name and skin
    pub champions: Vec<(String, u32, String)>,
}
impl Index {
    pub fn unit(&self, name: &str) -> Option<&str> {
        let n = if name.bytes().any(|b| b.is_ascii_uppercase()) { Cow::Owned(name.to_lowercase()) } else { Cow::Borrowed(name) };
        self.units.binary_search_by(|u| u.0.as_str().cmp(&*n)).ok().map(|i| self.units[i].1.as_str())
    }
    /// The base skin if that one is not there.
    pub fn champion(&self, id: &str, skin: u32) -> Option<&str> {
        let n = id.to_lowercase();
        let of = |s: u32| self.champions.binary_search_by(|c| (c.0.as_str(), c.1).cmp(&(&n, s))).ok().map(|i| self.champions[i].2.as_str());
        of(skin).or_else(|| of(0))
    }
    /// Leaves out the skins whose model is `lost`: the champion's usual one stands in for them.
    pub fn without(&mut self, lost: impl Fn(&str) -> bool) {
        self.champions.retain(|c| c.1 == 0 || !lost(&c.2));
    }
}

/// A name in the animation graph of the game: "Run", "Attack1", "Spell2"; what plays when it is asked for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    /// [`name_hash`] of its name; the files have only this.
    pub id: u32,
    /// Where it is one of the names the converter knows.
    pub name: Option<String>,
    pub play: Play,
    pub loops: bool,
    /// Parts shown and hidden while it plays: (from, to in seconds, part, shown). `to` is f32::MAX if it stays so as long as the clip does.
    pub parts: Vec<(f32, f32, u32, bool)>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Play {
    /// `mask`: weight per bone 0-1, for clips that move only a part of the body; empty: all of it.
    One { animation: u32, mask: Vec<f32> },
    /// One after the other; the last one stays or loops.
    Sequence(Vec<u32>),
    /// One of these, with these weights.
    Choice(Vec<(u32, f32)>),
    /// By a value of the game, smallest first: (clip, number). `steps`: the last one whose number is not above the value (the first if all are);
    /// else the nearest, or the two around it mixed. `what` as the game calls it: "MoveSpeed" (units a second), "LogicDriverBool AhriR" (0 or 1:
    /// is that spell on), "Facing", "TurnAngle" (degrees), "EnemyDistance"; a hash where nobody knows the name. Whoever does not know the value
    /// takes 0, or for "EnemyDistance" (camps sleep when nobody is near) a large one.
    ByValue { what: String, steps: bool, clips: Vec<(u32, f32)> },
    /// All at once, on different parts of the body.
    Together(Vec<u32>),
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_timings_are_named_by_their_version() {
        assert_eq!(TIMINGS, format!("timings-{}", Timings::VERSION));
        assert_eq!(TIMINGS_BEFORE, format!("timings-{}", Timings::VERSION - 1));
    }
    #[test]
    fn a_lost_skin_is_the_usual_one() {
        let one = |skin, file: &str| ("jinx".to_string(), skin, file.to_string());
        let whole = Index { champions: vec![one(0, "a"), one(4, "b"), one(5, "c")], ..Default::default() };
        let mut i = whole.clone();
        i.without(|f| f == "b" || f == "a");
        assert_eq!([i.champion("Jinx", 0), i.champion("Jinx", 4), i.champion("Jinx", 5)], [Some("a"), Some("a"), Some("c")]);
        // the same pack read again, less the same: no other pack
        let mut again = whole;
        again.without(|f| f == "b");
        assert_eq!(again, i);
    }
    #[test]
    fn there_and_back() {
        let m = Model { name: "Test".into(), vertices: vec![1, 2, 3], scale: 1.5, ..Default::default() };
        let b = to_bytes(&m);
        assert_eq!(from_bytes::<Model>(&b).unwrap(), m);
        assert!(from_bytes::<Model>(&b[..6]).is_err() && from_bytes::<Model>(b"nonsense, really").is_err());
        let mut other = b.clone();
        other[4] ^= 1;
        assert!(from_bytes::<Model>(&other).unwrap_err().contains("version"));
    }
    #[test]
    fn names_as_the_game_hashes_them() {
        assert_eq!(name_hash("SkinCharacterDataProperties"), 0x9b67_e9f6);
        assert_eq!(name_hash("Run"), name_hash("RUN"));
    }
    #[test]
    fn models_by_name() {
        let two = |a: &str, b: &str| (a.to_string(), b.to_string());
        let i = Index {
            patch: String::new(),
            units: vec![two("a", "unit/a"), two("sru_blue", "unit/b")],
            champions: vec![("test".into(), 0, "champion/test_0".into())],
        };
        assert_eq!((i.unit("SRU_Blue"), i.unit("x"), i.champion("Test", 7), i.champion("Other", 0)), (Some("unit/b"), None, Some("champion/test_0"), None));
    }
    #[test]
    fn stands_on_the_ground() {
        let g = Ground { low: [0., 0.], cell: 10., width: 2, height: 2, heights: vec![0., 10., 20., 30.], cells: vec![] };
        assert!((g.at(5., 5.) - 15.).abs() < 0.01 && (g.at(0., 0.)).abs() < 0.01);
        assert!(g.at(-100., 1e6) <= 30. && Ground::default().at(1., 2.) == 0.);
    }
}
