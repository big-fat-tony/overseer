//! One picture: who stands where doing what, and what lies between them. Made anew for every frame from the time alone, so that a jump to a
//! moment shows exactly what playing up to it would show.
//!
//! Places are map units x, z (north) and the height y; see the top of the crate.

/// A clip that plays. Names instead of numbers, because who decides does not know the model.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Act {
    /// [`crate::name_hash`] of the clips to try, best first; the model's own first idle or rest pose if it has none of them.
    pub clips: Vec<u32>,
    /// Seconds since it began, with `speed` already in it.
    pub t: f32,
    /// Seconds the clip is to last, stretched or squeezed; None: its own length.
    pub last: Option<f32>,
    pub loops: bool,
    /// What the rest of the body does if the clip moves only a part of it (it throws while it stands or walks).
    pub under: Option<Box<Act>>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Actor {
    /// The same one in every frame: 0-9 the champions, else the unit's id.
    pub id: u32,
    /// Its model's file in the cache without the ending: "champion/jinx_4", "unit/sru_blue".
    pub model: String,
    /// x, y, z. None for y: on the ground.
    pub at: [f32; 2],
    pub height: Option<f32>,
    /// So much higher is the body than where it stands: somebody is thrown into the air. What lies on the ground under it stays there.
    pub lift: f32,
    /// Around the upright axis: 0 looks north (+z), a quarter turn looks east (+x).
    pub turn: f32,
    pub scale: f32,
    pub now: Act,
    /// What still fades out, the oldest first, and how much of what came after it has taken over (0-1).
    pub before: Vec<(Act, f32)>,
    /// 0-1; under 1 also for one that fades away.
    pub alpha: f32,
    /// Multiplied into its colours.
    pub tint: [f32; 3],
    /// Edge glow (the one followed, or under the pointer).
    pub outline: Option<[f32; 3]>,
    /// Parts shown or hidden whatever the clip says, by [`crate::name_hash`] of their names. A bone that is hidden takes along whatever hangs on it.
    pub parts: Vec<(u32, bool)>,
    /// Map units a second, for models that run differently when fast; None: not known, an ordinary speed is taken.
    pub speed: Option<f32>,
    /// Somebody of the team whose eyes these are sees it: it is light even where the ground is dark. The others are as light as the ground they stand on.
    pub seen: bool,
}
/// Plain shapes: stand-ins for effects, and what the coach draws.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Lies on the ground. `inner`: 0 a full disc, 1 only the edge. `angle`: half the opening of a cone looking along `turn`; PI: all around.
    Disc { at: [f32; 2], radius: f32, inner: f32, turn: f32, angle: f32 },
    /// Lies on the ground: a line `wide` units across, its outer side at `radius`, with a glow over `glow` units on its inner side that says which side is
    /// inside. `deep`: how strong the glow is at the line, of the line's own strength. `turn` and `angle` as for `Disc`.
    Ring { at: [f32; 2], radius: f32, wide: f32, glow: f32, deep: f32, turn: f32, angle: f32 },
    /// Lies on the ground, `from` to `to` away from its middle: a cone that is `body` wider on both sides, to hold whoever reaches into it.
    Fan { at: [f32; 2], from: f32, to: f32, turn: f32, angle: f32, body: f32 },
    /// Lies on the ground from a to b.
    Band { from: [f32; 2], to: [f32; 2], half: f32 },
    /// Lies on the ground: a piece of a way that bends, between its left and right side at one end and at the other.
    Piece { from: [[f32; 2]; 2], to: [[f32; 2]; 2] },
    /// A flying thing with a tail behind it.
    Bolt { at: [f32; 3], tail: [f32; 3], radius: f32 },
    /// From one place to another in the air (tower shots, tethers).
    Beam { from: [f32; 3], to: [f32; 3], radius: f32 },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub shape: Shape,
    /// With alpha.
    pub colour: [f32; 4],
    pub glows: bool,
    /// How much of it goes where the watching team does not see the ground: 1 for an area of the other team, less for a shot that is about to be at
    /// somebody, else 0.
    pub lit: f32,
}
/// The ground of a spell that is drawn plain.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    /// Whose spell: (player, slot).
    pub of: (u8, u8),
    /// All of the ground, discs and bands, however much of it is filled so far.
    pub whole: Vec<Shape>,
    /// Something flies along it.
    pub flies: bool,
    /// What of [`Stage::shapes`] stands for it.
    pub drawn: Vec<Shape>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    /// What it looks at: x, y, z.
    pub at: [f32; 3],
    /// Down from the horizon, and around (0: from the south to the north).
    pub pitch: f32,
    pub yaw: f32,
    pub distance: f32,
    /// Of the height of the picture.
    pub fov: f32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stage {
    pub seconds: f32,
    pub actors: Vec<Actor>,
    pub shapes: Vec<Drawn>,
    pub effects: Vec<crate::effects::Played>,
    /// Where the one is whom the picture follows. None: nobody is followed, or they are not there.
    pub about: Option<[f32; 2]>,
    /// The grounds of spells among the shapes, for who has something better to show there (`ovr_motion::Areas::Usual`).
    pub areas: Vec<Area>,
    /// Those of the shapes that are rings at whoever is hit, hurt, healed or shielded.
    pub rings: Vec<Shape>,
    /// State of the map: 0 the usual one, else the dragon's (bit of `Piece::layers`).
    pub layer: u8,
}
