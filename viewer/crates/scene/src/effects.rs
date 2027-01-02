//! How a shot, a spell or a hit looks: a few emitters that give off short-lived sprites, ribbons and small meshes. A file of a pack has all that one
//! character needs; `ovr-render` draws them, `ovr-motion` says which and where.
//!
//! Everything goes by the time since the effect began, and chance is a number made of the effect and the sprite's place in the row: so the same
//! moment always looks the same, whether it was played or jumped to.
//!
//! Lengths are map units, times seconds, angles degrees, sizes half of what they span. An effect has axes of its own: one that flies has y ahead and z
//! up, any other y up and z ahead.
use crate::{Pixels, Stored, Texture};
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
    /// Layers on the body itself. They lie behind everything else in the file.
    #[serde(skip)]
    pub coats: Vec<Coat>,
    /// For each of `uses` [`crate::name_hash`] of the bone it sits on, 0: the game says none. Empty: none says one. They lie behind all of it.
    #[serde(skip)]
    pub bones: Vec<u32>,
    /// Which of `effects` run as fast as the clip that shows them, in order. They lie behind everything else, so a viewer from before runs them as drawn.
    #[serde(skip)]
    pub paced: Vec<u32>,
    /// How those of its emitters that are [`Emitter::dyed`] change their colour. It lies behind everything else, so a viewer from before shows the old one.
    #[serde(skip)]
    pub dye: Dye,
}
/// Other colours for some, all numbers of the file: three rows of what each part of the new colour takes from red, green and blue where there is more
/// green than red, then three where there is more red. Behind the first row of each by how much it is more solid, behind the second of all from which
/// difference on.
pub type Dye = [[f32; 4]; 6];
/// A layer of an effect that lies on the body of who wears it, wherever that body bends: a fire all over it, say.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Coat {
    /// Which effect it belongs to.
    pub effect: u32,
    /// How it looks and how long; its form says nothing, and its place and size only count where it has a place of its own: it then grows from the feet.
    pub emitter: Emitter,
    /// Light at the edge of the body, as seen from here: a number of the files whose meaning is not known, its colour.
    pub rim: Option<(f32, [f32; 3])>,
    /// By [`crate::name_hash`] of their names: the parts of the body it lies on. None: on all that show.
    pub parts: Vec<u32>,
    /// It is there as well where a clip hides those parts: it stands for them then. It lies behind all the rest of the file, so a viewer from before shows
    /// it only on what shows.
    #[serde(skip)]
    pub always: bool,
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
    fn behind(&self) -> Vec<u8> {
        let all = || self.effects.iter().enumerate().flat_map(|(n, e)| e.emitters.iter().enumerate().map(move |(k, m)| (n as u32, k as u32, m)));
        let picks: Vec<_> = all().filter(|p| !p.2.picks.is_empty()).map(|p| (p.0, p.1, &p.2.picks)).collect();
        let edges: Vec<(u32, u32, Edge)> = all().filter_map(|p| Some((p.0, p.1, p.2.edge?))).collect();
        let turns: Vec<_> = all().filter(|p| !p.2.turns.numbers.is_empty()).map(|p| (p.0, p.1, &p.2.turns)).collect();
        let carried: Vec<(u32, u32, Carried)> = all().filter_map(|p| Some((p.0, p.1, p.2.carried?))).collect();
        let grown: Vec<(u32, u32, Grown)> = all().filter_map(|p| Some((p.0, p.1, p.2.grown?))).collect();
        let dyed: Vec<(u32, u32)> = all().filter(|p| p.2.dyed).map(|p| (p.0, p.1)).collect();
        let orders: Vec<(u32, u32, i16)> = all().filter(|p| p.2.order != 0).map(|p| (p.0, p.1, p.2.order)).collect();
        let facing: Vec<(u32, u32, Facing)> = all().filter_map(|p| Some((p.0, p.1, p.2.facing?))).collect();
        let glows: Vec<(u32, u32)> = all().filter(|p| p.2.glows).map(|p| (p.0, p.1)).collect();
        let one_sided: Vec<(u32, u32)> = all().filter(|p| p.2.one_sided).map(|p| (p.0, p.1)).collect();
        let sharp: Vec<(u32, u32)> = all().filter(|p| p.2.sharp).map(|p| (p.0, p.1)).collect();
        let slides: Vec<(u32, u32, f32)> = all().filter(|p| p.2.slides != 0.).map(|p| (p.0, p.1, p.2.slides)).collect();
        let always: Vec<u32> = (0..).zip(&self.coats).filter(|c| c.1.always).map(|c| c.0).collect();
        let some = [
            !self.coats.is_empty(),
            !picks.is_empty(),
            !self.bones.is_empty(),
            !edges.is_empty(),
            !turns.is_empty(),
            !carried.is_empty(),
            !self.paced.is_empty(),
            !grown.is_empty(),
            !dyed.is_empty(),
            !orders.is_empty(),
            !facing.is_empty(),
            !glows.is_empty(),
            !one_sided.is_empty(),
            !sharp.is_empty(),
            !slides.is_empty(),
            !always.is_empty(),
        ];
        // (each of them behind the ones before, so that a viewer that knows only those reads them as before)
        let from = |n: usize| some[n..].contains(&true);
        let mut b = vec![];
        if from(0) {
            b.extend(postcard::to_allocvec(&self.coats).expect("plain data"));
        }
        if from(1) {
            b.extend(postcard::to_allocvec(&picks).expect("plain data"));
        }
        if from(2) {
            b.extend(postcard::to_allocvec(&self.bones).expect("plain data"));
        }
        if from(3) {
            b.extend(postcard::to_allocvec(&edges).expect("plain data"));
        }
        if from(4) {
            b.extend(postcard::to_allocvec(&turns).expect("plain data"));
        }
        if from(5) {
            b.extend(postcard::to_allocvec(&carried).expect("plain data"));
        }
        if from(6) {
            b.extend(postcard::to_allocvec(&self.paced).expect("plain data"));
        }
        if from(7) {
            b.extend(postcard::to_allocvec(&grown).expect("plain data"));
        }
        if from(8) {
            b.extend(postcard::to_allocvec(&(dyed, self.dye)).expect("plain data"));
        }
        if from(9) {
            b.extend(postcard::to_allocvec(&orders).expect("plain data"));
        }
        if from(10) {
            b.extend(postcard::to_allocvec(&facing).expect("plain data"));
        }
        if from(11) {
            b.extend(postcard::to_allocvec(&glows).expect("plain data"));
        }
        if from(12) {
            b.extend(postcard::to_allocvec(&one_sided).expect("plain data"));
        }
        if from(13) {
            b.extend(postcard::to_allocvec(&sharp).expect("plain data"));
        }
        if from(14) {
            b.extend(postcard::to_allocvec(&slides).expect("plain data"));
        }
        if from(15) {
            b.extend(postcard::to_allocvec(&always).expect("plain data"));
        }
        b
    }
    fn with_behind(mut self, behind: &[u8]) -> Self {
        let (coats, rest) = postcard::take_from_bytes(behind).unwrap_or_default();
        self.coats = coats;
        let (picks, rest): (Vec<(u32, u32, Vec<Value>)>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let (bones, rest) = postcard::take_from_bytes(rest).unwrap_or_default();
        self.bones = bones;
        let (edges, rest): (Vec<(u32, u32, Edge)>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let (turns, rest): (Vec<(u32, u32, Value)>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let (carried, rest): (Vec<(u32, u32, Carried)>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let (paced, rest) = postcard::take_from_bytes(rest).unwrap_or_default();
        self.paced = paced;
        let (grown, rest): (Vec<(u32, u32, Grown)>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let ((dyed, dye), rest): ((Vec<(u32, u32)>, Dye), _) = postcard::take_from_bytes(rest).unwrap_or_default();
        self.dye = dye;
        let (orders, rest): (Vec<(u32, u32, i16)>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let (facing, rest): (Vec<(u32, u32, Facing)>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let (glows, rest): (Vec<(u32, u32)>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let (one_sided, rest): (Vec<(u32, u32)>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let (sharp, rest): (Vec<(u32, u32)>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let (slides, rest): (Vec<(u32, u32, f32)>, _) = postcard::take_from_bytes(rest).unwrap_or_default();
        let always: Vec<u32> = postcard::from_bytes(rest).unwrap_or_default();
        for i in always {
            if let Some(c) = self.coats.get_mut(i as usize) {
                c.always = true;
            }
        }
        for (effect, emitter, slides) in slides {
            if let Some(m) = self.emitter(effect, emitter) {
                m.slides = slides;
            }
        }
        for (effect, emitter) in sharp {
            if let Some(m) = self.emitter(effect, emitter) {
                m.sharp = true;
            }
        }
        for (effect, emitter) in one_sided {
            if let Some(m) = self.emitter(effect, emitter) {
                m.one_sided = true;
            }
        }
        for (effect, emitter) in glows {
            if let Some(m) = self.emitter(effect, emitter) {
                m.glows = true;
            }
        }
        for (effect, emitter, facing) in facing {
            if let Some(m) = self.emitter(effect, emitter) {
                m.facing = Some(facing);
            }
        }
        for (effect, emitter, order) in orders {
            if let Some(m) = self.emitter(effect, emitter) {
                m.order = order;
            }
        }
        for (effect, emitter) in dyed {
            if let Some(m) = self.emitter(effect, emitter) {
                m.dyed = true;
            }
        }
        for (effect, emitter, picks) in picks {
            if let Some(m) = self.emitter(effect, emitter) {
                m.picks = picks;
            }
        }
        for (effect, emitter, edge) in edges {
            if let Some(m) = self.emitter(effect, emitter) {
                m.edge = Some(edge);
            }
        }
        for (effect, emitter, turns) in turns {
            if let Some(m) = self.emitter(effect, emitter) {
                m.turns = turns;
            }
        }
        for (effect, emitter, carried) in carried {
            if let Some(m) = self.emitter(effect, emitter) {
                m.carried = Some(carried);
            }
        }
        for (effect, emitter, grown) in grown {
            if let Some(m) = self.emitter(effect, emitter) {
                m.grown = Some(grown);
            }
        }
        self
    }
}
impl Effects {
    fn emitter(&mut self, effect: u32, emitter: u32) -> Option<&mut Emitter> {
        self.effects.get_mut(effect as usize)?.emitters.get_mut(emitter as usize)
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
            super::Effects { patch: self.patch, pictures: self.pictures, sheets: self.sheets, meshes, effects, uses: self.uses, ..Default::default() }
        }
    }
}
/// Pictures that the same files of effects need: each is in the pack only once.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sheets {
    pub patch: String,
    pub all: Vec<Sheet>,
    /// Those that are only a shape, only while they are written: they lie behind the others in the file, and whoever reads it has them among `all`.
    #[serde(skip)]
    pub shapes: Vec<Shape>,
}
impl Stored for Sheets {
    // (1: every picture says how solid it is. A viewer from then would take the lean ones for others, so it is not to read them at all.)
    const VERSION: u32 = 2;
    fn earlier(version: u32, content: &[u8]) -> Option<Self> {
        (version == 1).then(|| postcard::from_bytes(content).ok())?
    }
    // (a viewer that does not know them lacks those pictures, and leaves out the effects that need them)
    fn behind(&self) -> Vec<u8> {
        if self.shapes.is_empty() {
            vec![]
        } else {
            postcard::to_allocvec(&self.shapes).expect("plain data")
        }
    }
    fn with_behind(mut self, behind: &[u8]) -> Self {
        let shapes: Vec<Shape> = postcard::from_bytes(behind).unwrap_or_default();
        self.all.extend(shapes.into_iter().map(Shape::whole));
        self
    }
}
impl Sheets {
    /// To be written: those that are only a shape take half the room.
    pub fn of(patch: &str, all: Vec<Sheet>) -> Sheets {
        let (mut shapes, mut others) = (vec![], vec![]);
        for s in all {
            match s.colours() {
                Some(colours) => shapes.push(Shape::of(s, colours)),
                None => others.push(s),
            }
        }
        Sheets { patch: patch.into(), all: others, shapes }
    }
}
/// Half a block that says its colours, and how many blocks one after the other have it.
type Same = (u32, [u8; 8]);
/// A picture in `Bc3` whose blocks say the same of their colour nearly everywhere: it is white, and only more or less solid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub id: u64,
    pub colours: Vec<Same>,
    /// Its `data` has only the first half of each block, which says how solid it is.
    pub picture: Texture,
}
impl Shape {
    fn of(s: Sheet, colours: Vec<Same>) -> Shape {
        let data = s.picture.data.as_chunks::<16>().0.iter().flat_map(|b| &b[..8]).copied().collect();
        Shape { id: s.id, colours, picture: Texture { data, ..s.picture } }
    }
    /// To the last byte as it was.
    fn whole(self) -> Sheet {
        let colours = self.colours.iter().flat_map(|c| std::iter::repeat_n(c.1, c.0 as usize));
        let data = self.picture.data.as_chunks::<8>().0.iter().zip(colours).flat_map(|(solid, colour)| [*solid, colour]).flatten().collect();
        Sheet { id: self.id, picture: Texture { data, ..self.picture } }
    }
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
    /// In blocks: `Bc3`, or `Bc1` with four colours in each block if all of it is solid.
    pub picture: Texture,
}
impl Sheet {
    /// What its blocks say of their colour, if that changes only a few times from the first to the last.
    pub fn colours(&self) -> Option<Vec<Same>> {
        const FEW: usize = 4;
        let (blocks, rest) = self.picture.data.as_chunks::<16>();
        let mut all: Vec<Same> = vec![];
        for b in blocks.iter().filter(|_| self.picture.pixels == Pixels::Bc3) {
            let colour = std::array::from_fn(|i| b[8 + i]);
            match all.last_mut() {
                Some(l) if l.1 == colour => l.0 += 1,
                _ => all.push((1, colour)),
            }
            if all.len() > FEW {
                return None;
            }
        }
        // (a tiny one would not gain by it)
        (rest.is_empty() && !all.is_empty() && blocks.len() > 4 * all.len()).then_some(all)
    }
    /// As it is drawn, where all are of one kind: the lean ones get back the half of each block that says how solid it is.
    pub fn whole(self) -> Texture {
        let t = self.picture;
        if t.pixels != Pixels::Bc1 {
            return t;
        }
        let data = t.data.as_chunks::<8>().0.iter().flat_map(|b| [[255, 255, 0, 0, 0, 0, 0, 0], *b]).flatten().collect();
        Texture { pixels: Pixels::Bc3, data, ..t }
    }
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
    /// Square units of all its triangles, on both sides of a thing that is closed, `size` times as large. `up`: only as much ground as is under them, and
    /// which way that is for it.
    fn surface(&self, age: f32, size: [f32; 3], up: Option<[f32; 3]>) -> f32 {
        let at = self.posed(age);
        let one = |c: &[u16]| {
            let [a, b, c] = [0, 1, 2].map(|i| at.get(c[i] as usize).copied().unwrap_or_default());
            let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|i| (b[i] - a[i]) * size[i]), std::array::from_fn(|i| (c[i] - a[i]) * size[i]));
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            up.map_or_else(|| n.iter().map(|x| x * x).sum::<f32>().sqrt(), |up| (0..3).map(|i| n[i] * up[i]).sum::<f32>().abs()) / 2.
        };
        self.corners.as_chunks::<3>().0.iter().map(|c| one(c)).sum()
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
    /// Counted from when the cast goes off, not from when it begins (also of what [marks](On::Marks) its ground). Of what is seen on whom it [hits](On::Hits): only the first time after each cast,
    /// what comes later under its name (its leftovers, an item that burns) shows nothing.
    /// Not for a spell that first hits more than 1 s after its cast: that is taken for one of those, and its only hit would be lost.
    /// Of what is seen where it [lands](On::Lands) the other way round: from the press on, for its parts wait for the blow themselves.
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
    /// The bone a use of these sits on, for [`crate::Timing::height`]; 0: the game does not say.
    pub fn bone(&self, u: &Use) -> u32 {
        self.uses.iter().zip(&self.bones).find(|x| x.0 == u).map_or(0, |x| *x.1)
    }
    pub fn of(&self, what: u32, on: On) -> &[Use] {
        let from = self.uses.partition_point(|u| (u.what, u.on) < (what, on));
        let n = self.uses[from..].partition_point(|u| (u.what, u.on) == (what, on));
        &self.uses[from..from + n]
    }
    /// Finds out for each emitter how much of its pictures is more than nothing. `picture`: small, red green blue alpha, all of the same size.
    pub fn measure(&mut self, picture: impl Fn(u64) -> Option<Vec<[u8; 4]>>) {
        let all: Vec<Option<Vec<[u8; 4]>>> = self.pictures.iter().map(|id| picture(*id)).collect();
        for e in self.effects.iter_mut().flat_map(|e| &mut e.emitters) {
            let (adds, glows) = (e.mix == Mix::Adds, e.glows);
            let value = |p: &[u8; 4]| {
                let (solid, light) = (f32::from(p[3]) / 255., f32::from(p[0].max(p[1]).max(p[2])) / 255.);
                match (adds, glows) {
                    (true, _) => solid * light,
                    (_, true) => solid.max(light),
                    _ => solid,
                }
            };
            let of = |n: u16| all.get(n as usize)?.as_ref();
            let Some(own) = of(e.picture) else { continue };
            // (how the second one lies over it changes: about as much of it everywhere)
            let second = match e.second {
                Some((n, Second::Multiplies)) => of(n).map_or(0., |p| p.iter().map(value).sum::<f32>() / p.len().max(1) as f32),
                _ => 1.,
            };
            if let Some(p) = e.second.filter(|s| s.1 == Second::Erodes).and_then(|s| of(s.0)) {
                e.keeps = STRONG.map(|k| p.iter().filter(|p| f32::from(p[3]) / 255. >= k).count() as f32 / p.len().max(1) as f32);
            }
            e.shows = STRONG.map(|k| own.iter().filter(|p| value(p) * second >= k).count() as f32 / own.len().max(1) as f32);
        }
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
    /// Where the sprite that spawned it is by then.
    Rides(Ride),
}
/// How a sprite moves that takes others along: it begins at `offset` from the middle, `since` seconds after the effect, with `speed`, loses `drag` of
/// it a second, and circles by `orbit` radians a second.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ride {
    pub offset: [f32; 3],
    pub speed: [f32; 3],
    pub drag: [f32; 3],
    pub orbit: [f32; 3],
    pub since: f32,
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
    /// Which share of its picture is at least so strong as each of [`STRONG`], as [`Effects::measure`] found it; 0: nobody looked. In no file.
    #[serde(skip)]
    pub shows: [f32; 6],
    /// The same of the alpha of a second picture that takes pieces out of it.
    #[serde(skip)]
    pub keeps: [f32; 6],
    /// Each sprite takes one of these by chance, all four numbers of it, instead of `fades`; none: `fades` it is. They lie behind the rest of the file, so
    /// a viewer from before shows `fades`. (Not for a [`Coat`].)
    #[serde(skip)]
    pub picks: Vec<Value>,
    /// Light at the edge of a mesh, as seen from here: how narrow, a number of the files, and its colour. Only without a second picture. They lie behind
    /// all the rest of the file, so a viewer from before shows the mesh without it.
    #[serde(skip)]
    pub edge: Option<Edge>,
    /// How fast it turned so far besides `spin`, on the mean of its life until then: degrees a second. For one whose life never ends the first counts.
    /// They lie behind the edges, so a viewer from before shows it without.
    #[serde(skip)]
    pub turns: Value,
    /// It belongs to something that stands turned or goes round, which takes it along. They lie behind the turns, so a viewer from before shows it standing.
    #[serde(skip)]
    pub carried: Option<Carried>,
    /// It is larger on somebody large. It lies behind the effects that are paced, so a viewer from before shows it as large as it is made.
    #[serde(skip)]
    pub grown: Option<Grown>,
    /// Its colour changes as [`Effects::dye`] says.
    #[serde(skip)]
    pub dyed: bool,
    /// Of what covers: all of its colour is added, and its picture only says how much of what is behind is left. It lies behind what turns towards the eye,
    /// so for a viewer from before it covers like the others, and where its picture is thin hardly anything is seen of it.
    #[serde(skip)]
    pub glows: bool,
    /// Of a mesh: what looks away from the eye is not drawn. It lies behind what glows, so for a viewer from before its light counts twice where one side
    /// lies over the other.
    #[serde(skip)]
    pub one_sided: bool,
    /// Its picture is always drawn from its largest level, as the game draws one whose file has no others: hard edges where it is small. It lies behind what
    /// has one side; for a viewer from before its edges are soft.
    #[serde(skip)]
    pub sharp: bool,
    /// How much further along its `place` a sprite is for each second it lives; 0: it stays at the one it began at. It lies behind what is sharp, so for a
    /// viewer from before it stays there.
    #[serde(skip)]
    pub slides: f32,
    /// What has more is drawn over what has less, whichever effects they belong to; the same: as they come. It lies behind what changes its colour, so for a
    /// viewer from before each effect lies whole over the one before it.
    #[serde(skip)]
    pub order: i16,
    /// A mesh that turns towards the eye. It lies behind the orders, so for a viewer from before it stands as whom it is on.
    #[serde(skip)]
    pub facing: Option<Facing>,
}
/// How a mesh takes over the axes of the eye, z into the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Facing {
    /// It stays upright.
    Around,
    All,
}
/// Times as large for each unit that the one on whom it is seen is wide; and its `offset` so many times as far.
pub type Grown = (Option<f32>, Option<f32>);
/// See [`Emitter::edge`].
pub type Edge = (f32, [f32; 3]);
/// Around the y of the effect: by how many degrees it stands turned, how many more a second, and from when on after the effect began.
pub type Carried = (f32, f32, f32);
impl Emitter {
    /// How many times as large and as far it is on somebody so wide. As it is made where nobody knows that, or where it doesn't depend on it.
    pub fn grows_to(&self, wide: f32) -> [f32; 2] {
        let (size, far) = self.grown.filter(|_| wide > 0.).unwrap_or_default();
        [size, far].map(|by| by.map_or(1., |by| by * wide))
    }
    /// What a sprite is multiplied with over its life. `by`: 0-1, its own chance.
    pub fn fading(&self, by: f32) -> &Value {
        self.picks.get(((by * self.picks.len() as f32) as usize).min(self.picks.len().saturating_sub(1))).unwrap_or(&self.fades)
    }
    /// How far it turned over its life, besides what `spin` does: degrees around x, y, z. `x`: the share of its life that is over; `by`: as [`Value::at`].
    pub fn turned(&self, x: f32, life: f32, age: f32, by: impl Fn(usize) -> f32) -> [f32; 3] {
        self.turns.at(if life > 0. { x } else { 0. }, [0.; 3], by).map(|v| v * age)
    }
    /// How far round it was taken by what carries it, in degrees, so many seconds after the effect began.
    pub fn round(&self, t: f32) -> f32 {
        self.carried.map_or(0., |(turn, spin, since)| turn + spin * (t - since).max(0.))
    }
    /// Light with less than no colour: it takes that share away from what is behind it. (A viewer that does not know that shows nothing of it.)
    pub fn takes(&self) -> bool {
        self.mix == Mix::Adds && self.fades.numbers.as_chunks::<4>().0.iter().any(|c| c[..3].iter().any(|x| *x < 0.))
    }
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
    /// Where it began and where it is now, or was when it was ended: it went straight there, always as fast, but for its `pull`.
    pub from: [f32; 3],
    pub at: [f32; 3],
    /// Units a second it is pulled down by each second: it went from the one to the other in an arc. 0: straight.
    pub pull: f32,
    /// To where it looks, on the map.
    pub ahead: [f32; 2],
    pub flies: bool,
    /// Where the one is who sent it.
    pub tied: [f32; 3],
    /// 0-1: fainter where there is much to read.
    pub strength: f32,
    /// It is of whom the picture follows, or at them: it is never left out to have less to draw.
    pub mine: bool,
    pub scale: f32,
    /// How wide the one is on whom it is seen, see [`crate::Timing::wide`]: parts that are [as large as that](Emitter::grown) need it. 0: not known.
    pub wide: f32,
    /// How much of it goes where the watching team does not see the ground, as for `stage::Drawn`.
    pub lit: f32,
    /// Whose spell it shows the ground of, or is what flies along it: (player, slot). None: a flash on somebody, or nothing of a spell.
    pub of: Option<(u8, u8)>,
    /// On whose body its layers lie, by the id of the actor: they are only drawn where that one is.
    pub worn: Option<u32>,
    /// [`crate::name_hash`] of the bone of that one it goes with and turns with; 0: none, it is where `at` says.
    pub bone: u32,
    /// So high over the ground is what it hangs on, where that is in the air: what lies flat of it lies that high, too.
    pub up: f32,
}

/// 0-1, always the same for the same numbers.
pub fn chance(seed: u32, n: u32) -> f32 {
    let mut x = seed ^ n.wrapping_mul(0x9e37_79b9);
    x = (x ^ (x >> 16)).wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
    ((x ^ (x >> 16)) >> 8) as f32 / (1u32 << 24) as f32
}
/// The seed of one part of what has this seed.
pub fn mixed(seed: u32, n: u32) -> u32 {
    let x = (seed ^ n.wrapping_mul(0x9e37_79b9)).wrapping_mul(0x85eb_ca6b);
    x ^ (x >> 15)
}
/// Number, birth: the sprites of an emitter that may still be there `t` seconds after the effect began. `ended`: when it was ended.
pub fn births(e: &Emitter, seed: u32, t: f32, ended: f32) -> Vec<(u32, f32)> {
    let usual = |x: f32| e.rate.at(x, [1.], |_| chance(seed, 1))[0];
    let until = (e.start + e.lasts.min(1e9)).min(ended);
    if t < e.start || e.start > ended {
        return vec![];
    }
    if e.burst {
        return (0..(usual(0.).round() as u32).clamp(1, 200)).map(|k| (k, e.start)).collect();
    }
    let longest = e.life.most(1, 1.);
    // one that lives as long as the effect does is there once
    if longest <= 0. {
        return vec![(0, e.start)];
    }
    let to = t.min(until);
    if e.rate.times.len() < 2 || e.lasts > 1e6 {
        let every = 1. / usual(0.).max(1e-3);
        let first = ((t - longest - e.start) / every).ceil().max(0.) as u32;
        return (first..).map(|k| (k, e.start + k as f32 * every)).take_while(|b| b.1 <= to).take(200).collect();
    }
    let (mut v, mut b, mut k) = (vec![], e.start, 0);
    // (so few that it's a pause, unless there are never more: those are rare, and come all the same)
    let most = e.rate.times.iter().map(|x| usual(*x)).fold(0., f32::max);
    let pause = if most < 0.5 { (most / 10.).max(1e-3) } else { 0.5 };
    while b <= to && k < 1000 {
        let rate = usual((b - e.start) / e.lasts.max(1e-3));
        if rate < pause {
            b += 0.05;
            continue;
        }
        if b + longest >= t {
            v.push((k, b));
        }
        b += 1. / rate;
        k += 1;
    }
    v
}
/// How strong a place of a picture is: its alpha, and of one that is added its light.
pub const STRONG: [f32; 6] = [0.12, 0.2, 0.35, 0.5, 0.7, 0.9];
/// Fainter than this on the screen nobody notices it.
const FAINT: f32 = 0.12;
impl Emitter {
    /// The share of a sprite that can be noticed if all of it is only so strong, and `gone` of it is taken out.
    fn noticed(&self, strong: f32, gone: f32) -> f32 {
        let above = |v: &[f32; 6], least: f32| {
            let next = STRONG.partition_point(|k| *k < least);
            let (a, from) = next.checked_sub(1).map_or((1., 0.), |i| (v[i], STRONG[i]));
            let (b, to) = v.get(next).map_or((0., 1.), |b| (*b, STRONG[next]));
            a + (b - a) * ((least - from) / (to - from).max(1e-6)).clamp(0., 1.)
        };
        let least = FAINT / strong.max(1e-6);
        // (what a picture has at its faintest is no more than what there is at the first step)
        let own = if least >= 1. { 0. } else { above(&self.shows, least.max(STRONG[0])) };
        own * if matches!(self.second, Some((_, Second::Erodes))) && gone > 0. { above(&self.keeps, gone) } else { 1. }
    }
}
impl Effect {
    /// How far around its place something of it can clearly be seen at this moment, about; 0: nothing. `seed`, `age`, `over` and `flies` as in [`Played`].
    /// Without chance, and of its pictures only how much there is on them ([`Effects::measure`], else nothing): enough to say whether it shows the ground
    /// of a spell.
    pub fn seen(&self, meshes: &[Shell], seed: u32, age: f32, over: Option<f32>, flies: bool) -> f32 {
        let ended = over.map_or(f32::MAX, |o| age - o);
        let long = |v: [f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
        // (how large what can be noticed of a sprite is, as the half of a circle, and how far from the middle it can be)
        let one = |e: &Emitter, born: f32| -> Option<(f32, f32)> {
            let y = ((born - e.start) / e.lasts.max(1e-3)).min(1.);
            let (old, life) = (age - born, e.life.at(y, [1.], |_| 0.5)[0]);
            if old < 0. || life > 0. && old >= life || age > ended && age - ended >= e.stays {
                return None;
            }
            let x = if life > 0. { old / life } else { old % 1. };
            let three = |v: &Value, usual: f32| v.at(y, [usual; 3], |_| 0.5);
            let (size, grows) = (three(&e.size, 1.), e.grows.at(x, [1.; 3], |_| 0.5));
            let size: [f32; 3] = std::array::from_fn(|i| if e.even { size[0] * grows[0] } else { size[i] * grows[i] }.abs());
            let (tint, fades) = (e.tint.at(y, [1.; 4], |_| 0.5), e.fades.at(x, [1.; 4], |_| 0.5));
            let c: [f32; 4] = std::array::from_fn(|i| (tint[i] * fades[i]).clamp(0., 1.));
            // (black that is added is nothing)
            let light = if e.mix == Mix::Adds { c[0].max(c[1]).max(c[2]) } else { 1. };
            let left = if age > ended { 1. - (age - ended) / e.stays.max(1e-3) } else { 1. };
            let there = c[3] * light * left;
            // (which way up is for it: what stands on its edge shows no ground, but a shot is seen from the side as well)
            let (turn, spin) = (three(&e.turn, 0.), three(&e.spin, 0.));
            let turned = e.turned(x, life, old, |_| 0.5);
            let [x_turn, _, z_turn] = std::array::from_fn(|i| (turn[i] + spin[i] * old + turned[i]).to_radians());
            let up = [z_turn.sin() * x_turn.cos(), z_turn.cos() * x_turn.cos(), -x_turn.sin()];
            // (as a circle that is as large)
            let circle = |area: f32| (area / std::f32::consts::PI).sqrt();
            let wide = match e.form {
                Form::Ray => circle(2. * size[0] * size[1] * if flies { 1. } else { (1. - up[2] * up[2]).max(0.).sqrt() }),
                Form::Mesh(i) => meshes.get(i as usize).map_or(0., |m| circle(m.surface(old, size, (!flies).then_some(up)) / 2.)),
                Form::Face | Form::Along(_) => circle(4. * size[0] * size[1]),
                Form::Flat => circle(4. * size[0] * size[1] * if flies { 1. } else { up[2].abs() }),
                Form::Trail(_) | Form::Beam(_) | Form::Chain(_) => size[0],
            } * e.noticed(there, e.gone.at(x, [0.], |_| 0.5)[0]).sqrt();
            let spread = match e.spread {
                Spread::Point | Spread::Turned(_) => 0.,
                Spread::Box(half) => long(half),
                Spread::Round(radius, _) => radius,
                Spread::Rides(ref r) => long(r.offset) + long(r.speed) * old,
            };
            Some((wide, spread + long(three(&e.offset, 0.)) + long(three(&e.speed, 0.)) * old))
        };
        let of = |(i, e): (usize, &Emitter)| {
            let all = births(e, mixed(seed, i as u32 + 1), age, ended).into_iter().filter_map(|b| one(e, b.1));
            // many small ones cover ground together, but no more of it than they are strewn over
            let (sum, most, far) = all.fold((0., 0f32, 0f32), |(sum, most, far), (r, d)| (sum + r * r, most.max(r), far.max(d)));
            f32::sqrt(sum).min(most + far)
        };
        self.emitters.iter().enumerate().map(of).fold(0., f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{from_bytes, to_bytes};
    fn coated() -> Effects {
        let coat = Coat { effect: 3, emitter: Emitter { rate: Value::still(&[7.]), ..Default::default() }, rim: Some((0.1, [1., 0.5, 0.])), parts: vec![5], always: false };
        Effects { patch: "16.24".into(), pictures: vec![9], coats: vec![coat], ..Default::default() }
    }
    #[test]
    fn layers_on_the_body_come_with_their_file() {
        assert_eq!(from_bytes::<Effects>(&to_bytes(&coated())).unwrap(), coated());
    }
    #[test]
    fn a_viewer_from_before_reads_a_file_with_layers_on_the_body_and_misses_only_those() {
        // (so it read: the content, and no word of what lies behind it)
        let before: Effects = postcard::from_bytes(&to_bytes(&coated())[8..]).unwrap();
        assert_eq!(before, Effects { coats: vec![], ..coated() });
    }
    #[test]
    fn what_is_rare_all_along_comes_once_and_a_pause_stays_one() {
        let born = |rate: [f32; 2]| {
            let rate = Value { times: vec![0., 1.], numbers: rate.to_vec(), chance: vec![] };
            births(&Emitter { rate, lasts: 2., life: Value::still(&[9.]), ..Default::default() }, 1, 2., 9.)
        };
        assert_eq!(born([0.1, 0.3]), [(0, 0.)]);
        assert!(born([0., 0.]).is_empty());
        assert!(born([0., 2.])[0].1 > 0.4, "often later, so it waits");
    }
    /// A picture of many blocks, each solid in another way: these colours one after the other, the last of them for all the rest.
    fn picture(id: u64, colours: &[u8]) -> Sheet {
        let block = |n: u8| [[255, n, 1, 2, 3, 4, 5, 6], [colours[(n as usize).min(colours.len() - 1)]; 8]].concat();
        Sheet { id, picture: Texture { width: 32, height: 16, pixels: Pixels::Bc3, levels: 1, data: (0..32).flat_map(block).collect() } }
    }
    const MANY: &[u8] = &[1, 2, 3, 4, 5, 6];
    #[test]
    fn a_shape_takes_half_the_room() {
        assert_eq!(picture(1, &[9, 7, 9]).colours(), Some(vec![(1, [9; 8]), (1, [7; 8]), (30, [9; 8])]));
        assert_eq!(picture(1, MANY).colours(), None);
        let size = |c| to_bytes(&Sheets::of("", vec![picture(1, c)])).len();
        assert!(size(&[9]) + 240 < size(MANY));
    }
    #[test]
    fn a_shape_comes_back_to_the_last_byte_and_so_do_the_others() {
        let read: Sheets = from_bytes(&to_bytes(&Sheets::of("16.24", vec![picture(1, &[9, 7, 9]), picture(2, MANY)]))).unwrap();
        assert_eq!(read, Sheets { patch: "16.24".into(), all: vec![picture(2, MANY), picture(1, &[9, 7, 9])], shapes: vec![] });
    }
    #[test]
    fn a_file_from_before_has_its_shapes_among_the_others() {
        let before = Sheets { all: vec![picture(1, &[9]), picture(2, MANY)], ..Default::default() };
        assert_eq!(from_bytes::<Sheets>(&to_bytes(&before)).unwrap(), before);
    }
    #[test]
    fn a_viewer_from_before_lacks_a_shape_and_leaves_out_what_needs_it() {
        // (so it read: the content, and no word of what lies behind it)
        let b = to_bytes(&Sheets::of("", vec![picture(1, &[9]), picture(2, MANY)]));
        let (read, _) = postcard::take_from_bytes::<Sheets>(&b[8..]).unwrap();
        let there = |id| read.all.iter().any(|s| s.id == id);
        let needs = |id| Effects { pictures: vec![id], ..Default::default() }.whole(there);
        assert_eq!([needs(1), needs(2)], [false, true]);
    }
    #[test]
    fn colours_by_chance_lie_behind_the_layers() {
        let picks = vec![Value::still(&[1., 0., 0., 1.]), Value::still(&[0., 0., 1., 1.])];
        let with = |picks: Vec<Value>, coats: Vec<Coat>| Effects {
            effects: vec![Effect { emitters: vec![Emitter::default(), Emitter { picks, ..Default::default() }], ..Default::default() }],
            coats,
            ..coated()
        };
        for coats in [vec![], coated().coats] {
            let all = with(picks.clone(), coats.clone());
            let b = crate::to_bytes(&all);
            assert_eq!(crate::from_bytes::<Effects>(&b).unwrap(), all);
            // a viewer from before takes the layers and leaves the rest
            let (_, behind) = postcard::take_from_bytes::<Effects>(&b[8..]).unwrap();
            assert_eq!(postcard::from_bytes::<Vec<Coat>>(behind).unwrap(), coats);
        }
        // each number takes one whole colour, never a part of each
        let e = &with(picks.clone(), vec![]).effects[0].emitters[1];
        assert_eq!([0., 0.49, 0.5, 1.].map(|by| e.fading(by).numbers[0]), [1., 1., 0., 0.]);
        assert_eq!(*Emitter::default().fading(0.7), Value::default());
    }
    #[test]
    fn where_a_hit_sits_lies_behind_the_colours_by_chance() {
        // (the same effect on both feet)
        let foot = |x| Use { what: 5, on: On::Marks, effect: 2, start: 0., at: [x, 0., 0.], goes: false };
        let uses = vec![foot(1.), foot(-1.)];
        for coats in [vec![], coated().coats] {
            let all = Effects { bones: vec![77, 78], uses: uses.clone(), coats: coats.clone(), ..coated() };
            let b = crate::to_bytes(&all);
            let read = crate::from_bytes::<Effects>(&b).unwrap();
            assert_eq!([foot(-1.), foot(1.), foot(0.)].map(|u| read.bone(&u)), [78, 77, 0]);
            assert_eq!(read, all);
            // a viewer from before finds no colours and reads no further
            let (_, behind) = postcard::take_from_bytes::<Effects>(&b[8..]).unwrap();
            let (layers, rest) = postcard::take_from_bytes::<Vec<Coat>>(behind).unwrap();
            assert_eq!((layers, postcard::from_bytes::<Vec<(u32, u32, Vec<Value>)>>(rest).unwrap()), (coats, vec![]));
        }
    }
    #[test]
    fn the_light_at_an_edge_lies_behind_all_the_rest() {
        let shining = Emitter { edge: Some((0.4, [0., 0.8, 1.])), ..Default::default() };
        for bones in [vec![], vec![7]] {
            let all = Effects { effects: vec![Effect { emitters: vec![Emitter::default(), shining.clone()], ..Default::default() }], bones, ..coated() };
            let b = crate::to_bytes(&all);
            assert_eq!(crate::from_bytes::<Effects>(&b).unwrap(), all);
            // a viewer from before reads the bones and no further
            let (_, behind) = postcard::take_from_bytes::<Effects>(&b[8..]).unwrap();
            let (_, rest) = postcard::take_from_bytes::<Vec<Coat>>(behind).unwrap();
            let (_, rest) = postcard::take_from_bytes::<Vec<(u32, u32, Vec<Value>)>>(rest).unwrap();
            assert_eq!(postcard::from_bytes::<Vec<u32>>(rest).unwrap(), all.bones);
        }
    }
    #[test]
    fn how_something_turns_over_its_life_lies_behind_the_edges() {
        let turning = Emitter { turns: Value { times: vec![0., 0.5], numbers: vec![0., 90., 0., 0., 180., 0.], chance: vec![] }, ..Default::default() };
        for edge in [None, Some((0.4, [0., 0.8, 1.]))] {
            let all = Effects { effects: vec![Effect { emitters: vec![Emitter { edge, ..Default::default() }, turning.clone()], ..Default::default() }], ..coated() };
            let b = crate::to_bytes(&all);
            assert_eq!(crate::from_bytes::<Effects>(&b).unwrap(), all);
            // a viewer from before reads the edges and no further
            let (_, behind) = postcard::take_from_bytes::<Effects>(&b[8..]).unwrap();
            let (_, rest) = postcard::take_from_bytes::<Vec<Coat>>(behind).unwrap();
            let (_, rest) = postcard::take_from_bytes::<Vec<(u32, u32, Vec<Value>)>>(rest).unwrap();
            let (_, rest) = postcard::take_from_bytes::<Vec<u32>>(rest).unwrap();
            assert_eq!(postcard::from_bytes::<Vec<(u32, u32, Edge)>>(rest).unwrap(), edge.map(|e| (0, 0, e)).into_iter().collect::<Vec<_>>());
        }
    }
    #[test]
    fn what_is_taken_round_lies_behind_the_turns() {
        let turns = Value::still(&[0., 90., 0.]);
        for turns in [Value::default(), turns] {
            let (first, second) = (Emitter { turns: turns.clone(), ..Default::default() }, Emitter { carried: Some((45., -40., 0.5)), ..Default::default() });
            let all = Effects { effects: vec![Effect { emitters: vec![first, second], ..Default::default() }], ..coated() };
            let b = crate::to_bytes(&all);
            assert_eq!(crate::from_bytes::<Effects>(&b).unwrap(), all);
            // a viewer from before reads the turns and no further
            let (_, behind) = postcard::take_from_bytes::<Effects>(&b[8..]).unwrap();
            let (_, rest) = postcard::take_from_bytes::<Vec<Coat>>(behind).unwrap();
            let (_, rest) = postcard::take_from_bytes::<Vec<(u32, u32, Vec<Value>)>>(rest).unwrap();
            let (_, rest) = postcard::take_from_bytes::<Vec<u32>>(rest).unwrap();
            let (_, rest) = postcard::take_from_bytes::<Vec<(u32, u32, Edge)>>(rest).unwrap();
            let known = if turns.numbers.is_empty() { vec![] } else { vec![(0, 0, turns)] };
            assert_eq!(postcard::from_bytes::<Vec<(u32, u32, Value)>>(rest).unwrap(), known);
        }
    }
    #[test]
    fn what_is_as_large_as_whom_it_is_on_lies_last_and_is_as_made_if_nobody_knows() {
        let e = Emitter { grown: Some((Some(0.1), None)), ..Default::default() };
        for paced in [vec![], vec![0]] {
            let all = Effects { effects: vec![Effect { emitters: vec![Emitter::default(), e.clone()], ..Default::default() }], paced, ..coated() };
            assert_eq!(crate::from_bytes::<Effects>(&crate::to_bytes(&all)).unwrap(), all);
        }
        assert_eq!([e.grows_to(250.), e.grows_to(0.), Emitter::default().grows_to(250.)], [[25., 1.], [1.; 2], [1.; 2]]);
    }
    #[test]
    fn what_changes_its_colour_lies_behind_all_else() {
        for (paced, grown) in [(vec![], None), (vec![0, 7], None), (vec![0], Some((Some(0.1), None)))] {
            let emitters = vec![Emitter { grown, ..Default::default() }, Emitter { dyed: true, ..Default::default() }];
            let all = Effects { effects: vec![Effect { emitters, ..Default::default() }], dye: [[0.5; 4]; 6], paced, ..coated() };
            assert_eq!(crate::from_bytes::<Effects>(&crate::to_bytes(&all)).unwrap(), all);
            // a viewer from before reads what grows with whom it is on and no further
            let mut without = all.clone();
            without.effects[0].emitters[1].dyed = false;
            let (long, short) = (all.behind(), without.behind());
            assert!(long.len() > short.len() && long.starts_with(&short));
        }
    }
    #[test]
    fn what_lies_over_what_is_told_last_of_all() {
        for dyed in [false, true] {
            let emitters = vec![Emitter { dyed, ..Default::default() }, Emitter { order: -90, ..Default::default() }];
            let all = Effects { effects: vec![Effect { emitters, ..Default::default() }], ..coated() };
            assert_eq!(crate::from_bytes::<Effects>(&crate::to_bytes(&all)).unwrap(), all);
            let mut without = all.clone();
            without.effects[0].emitters[1].order = 0;
            let (long, short) = (all.behind(), without.behind());
            assert!(long.len() > short.len() && long.starts_with(&short));
        }
    }
    #[test]
    fn what_covers_and_glows_is_told_last() {
        for facing in [None, Some(Facing::All)] {
            let emitters = vec![Emitter { facing, ..Default::default() }, Emitter { glows: true, ..Default::default() }];
            let all = Effects { effects: vec![Effect { emitters, ..Default::default() }], ..coated() };
            assert_eq!(crate::from_bytes::<Effects>(&crate::to_bytes(&all)).unwrap(), all);
            let mut without = all.clone();
            without.effects[0].emitters[1].glows = false;
            let (long, short) = (all.behind(), without.behind());
            assert!(long.len() > short.len() && long.starts_with(&short));
        }
    }
    #[test]
    fn a_mesh_with_one_side_is_told_behind_what_glows() {
        for glows in [false, true] {
            let emitters = vec![Emitter { glows, ..Default::default() }, Emitter { one_sided: true, ..Default::default() }];
            let all = Effects { effects: vec![Effect { emitters, ..Default::default() }], ..coated() };
            assert_eq!(crate::from_bytes::<Effects>(&crate::to_bytes(&all)).unwrap(), all);
            let mut without = all.clone();
            without.effects[0].emitters[1].one_sided = false;
            let (long, short) = (all.behind(), without.behind());
            assert!(long.len() > short.len() && long.starts_with(&short));
        }
    }
    #[test]
    fn a_sharp_picture_is_told_behind_what_has_one_side() {
        for one_sided in [false, true] {
            let emitters = vec![Emitter { one_sided, ..Default::default() }, Emitter { sharp: true, ..Default::default() }];
            let all = Effects { effects: vec![Effect { emitters, ..Default::default() }], ..coated() };
            assert_eq!(crate::from_bytes::<Effects>(&crate::to_bytes(&all)).unwrap(), all);
            let mut without = all.clone();
            without.effects[0].emitters[1].sharp = false;
            let (long, short) = (all.behind(), without.behind());
            assert!(long.len() > short.len() && long.starts_with(&short));
        }
    }
    #[test]
    fn a_layer_on_what_is_hidden_is_told_last() {
        for slides in [0., 0.05] {
            let mut all = Effects { effects: vec![Effect { emitters: vec![Emitter { slides, ..Default::default() }], ..Default::default() }], ..coated() };
            let short = all.behind();
            all.coats[0].always = true;
            assert_eq!(crate::from_bytes::<Effects>(&crate::to_bytes(&all)).unwrap(), all);
            let long = all.behind();
            assert!(long.len() > short.len() && long.starts_with(&short));
        }
    }
    #[test]
    fn what_slides_is_told_behind_what_is_sharp() {
        for sharp in [false, true] {
            let emitters = vec![Emitter { sharp, ..Default::default() }, Emitter { slides: 0.05, ..Default::default() }];
            let all = Effects { effects: vec![Effect { emitters, ..Default::default() }], ..coated() };
            assert_eq!(crate::from_bytes::<Effects>(&crate::to_bytes(&all)).unwrap(), all);
            let mut without = all.clone();
            without.effects[0].emitters[1].slides = 0.;
            let (long, short) = (all.behind(), without.behind());
            assert!(long.len() > short.len() && long.starts_with(&short));
        }
    }
    #[test]
    fn what_turns_towards_the_eye_is_told_behind_the_orders() {
        for order in [0, 7] {
            let emitters = vec![Emitter { order, ..Default::default() }, Emitter { facing: Some(Facing::All), ..Default::default() }];
            let all = Effects { effects: vec![Effect { emitters, ..Default::default() }], ..coated() };
            assert_eq!(crate::from_bytes::<Effects>(&crate::to_bytes(&all)).unwrap(), all);
            let mut without = all.clone();
            without.effects[0].emitters[1].facing = None;
            let (long, short) = (all.behind(), without.behind());
            assert!(long.len() > short.len() && long.starts_with(&short));
        }
    }
    #[test]
    fn what_runs_as_fast_as_its_clip_lies_behind_all_else() {
        for carried in [None, Some((45., -40., 0.5))] {
            let all = Effects { effects: vec![Effect { emitters: vec![Emitter { carried, ..Default::default() }], ..Default::default() }], paced: vec![0, 7], ..coated() };
            assert_eq!(crate::from_bytes::<Effects>(&crate::to_bytes(&all)).unwrap(), all);
            // a viewer from before reads what is taken round and no further
            let without = Effects { paced: vec![], ..all.clone() };
            let (long, short) = (all.behind(), without.behind());
            assert!(long.len() > short.len() && long.starts_with(&short));
        }
    }
    #[test]
    fn it_is_taken_round_from_when_its_carrier_is_there() {
        let e = Emitter { carried: Some((45., -40., 0.5)), ..Default::default() };
        assert_eq!([e.round(0.), e.round(0.5), e.round(1.5), Emitter::default().round(9.)], [45., 45., 5., 0.]);
    }
    #[test]
    fn it_turns_as_far_as_its_speed_so_far_took_it() {
        let e = Emitter { turns: Value { times: vec![0., 0.5, 1.], numbers: vec![0., 90., 0., 0., 180., 0., 0., 90., 0.], chance: vec![] }, ..Default::default() };
        let of = |x: f32, life: f32| e.turned(x, life, 2. * x, |_| 0.5)[1];
        assert_eq!([of(0., 2.), of(0.5, 2.), of(1., 2.)], [0., 180., 180.], "fast at first, then it stands");
        assert_eq!(of(0.5, -1.), 90., "always as fast if it never ends");
        assert_eq!(Emitter::default().turned(0.5, 1., 1., |_| 0.5), [0.; 3]);
    }
    #[test]
    fn a_file_without_layers_on_the_body_is_the_same_as_before() {
        let plain = Effects { coats: vec![], ..coated() };
        assert_eq!(to_bytes(&plain)[8..], postcard::to_allocvec(&plain).unwrap());
        assert_eq!(from_bytes::<Effects>(&to_bytes(&plain)).unwrap(), plain);
    }
    #[test]
    fn a_part_moves_straight_from_pose_to_pose() {
        let high = |again: f32, age: f32| {
            Shell { at: vec![[9.; 3]], poses: vec![(0., vec![[0.; 3]]), (1., vec![[0., 10., 0.]])], again, ..Default::default() }.posed(age)[0][1]
        };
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
        let mesh =
            Shell { at: vec![[0.; 3], [1., 0., 0.], [0., 2., 0.]], uv: vec![[0., 0.], [1., 0.], [0., 1.]], corners: vec![0, 1, 2], ..Default::default() };
        let frames = Some(Frames { across: 2, down: 1, first: 0, count: 2, any: false, rate: 4. });
        let sprite = Emitter {
            frames,
            uv_from: v(0.5),
            second: Some((0, Second::Erodes)),
            lasts: 3.,
            rate: v(2.),
            size: v(30.),
            pull: [0., -1., 0.],
            fades: v(0.25),
            ..Default::default()
        };
        let wanted = Effects {
            patch: "1.2".into(),
            pictures: vec![7],
            sheets: vec![9],
            meshes: vec![mesh],
            effects: vec![Effect { emitters: vec![sprite], lasts: 3., fades: 0.5, faint: true }],
            uses: vec![Use { what: 5, on: On::Hits, effect: 0, start: 0.25, goes: true, at: [1., 2., 3.] }],
            coats: vec![],
            bones: vec![],
            paced: vec![],
            dye: Dye::default(),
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
    fn only_what_can_be_noticed_of_a_look_counts() {
        // half of the first picture is black, of the second one half is there everywhere, and half only faintly
        let half = |a: [u8; 4], b: [u8; 4]| Some([vec![a; 8], vec![b; 8]].concat());
        let picture = |id: u64| if id == 1 { half([255; 4], [0, 0, 0, 255]) } else { half([255; 4], [255, 255, 255, 40]) };
        let still = |v: &[f32]| Value::still(v);
        let sprite = |mix, alpha: f32| Emitter {
            mix,
            burst: true,
            lasts: 1.,
            life: still(&[1.]),
            size: still(&[100.; 3]),
            tint: still(&[1., 1., 1., alpha]),
            ..Default::default()
        };
        let of = |e: Emitter, measure: bool, age: f32| {
            let mut all = Effects { pictures: vec![1, 2], effects: vec![Effect { emitters: vec![e], ..Default::default() }], ..Default::default() };
            if measure {
                all.measure(picture);
            }
            // (as a share of all of the sprite)
            let r = all.effects[0].seen(&[], 1, age, None, false);
            r * r * std::f32::consts::PI / 40_000.
        };
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{a} {b}");
        near(of(sprite(Mix::Adds, 1.), true, 0.5), 0.5);
        near(of(sprite(Mix::Covers, 1.), true, 0.5), 1.);
        near(of(sprite(Mix::Adds, 0.05), true, 0.5), 0.);
        // (what glows is as bright where its picture is thin)
        near(of(Emitter { picture: 1, glows: true, ..sprite(Mix::Covers, 1.) }, true, 0.5), 1.);
        // one that lies there, and one on its edge
        let flat = |x: f32| Emitter { form: Form::Flat, turn: still(&[x, 0., 0.]), ..sprite(Mix::Covers, 1.) };
        near(of(flat(90.), true, 0.5), 1.);
        near(of(flat(0.), true, 0.5), 0.);
        near(of(sprite(Mix::Adds, 1.), true, 1.5), 0.);
        near(of(sprite(Mix::Adds, 1.), false, 0.5), 0.);
        near(of(Emitter { second: Some((1, Second::Erodes)), gone: still(&[0.5]), ..sprite(Mix::Covers, 1.) }, true, 0.5), 0.5);
    }
    #[test]
    fn a_picture_that_is_missing_is_told() {
        let e = Effects { pictures: vec![3, 8], ..Default::default() };
        assert_eq!((e.whole(|id| id != 5), e.whole(|id| id != 8), Effects::default().whole(|_| false)), (true, false, true));
    }
}
