//! How fast each character walks and strikes, and which clip belongs to which spell: a small table from the game's property files, written by
//! the converter as `timings.ova`. What decides which clip plays needs it, and it does not have to load a model for that.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timings {
    pub patch: String,
    /// By name.
    pub characters: Vec<Timing>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timing {
    /// Lower case: "jinx", "sru_blue".
    pub name: String,
    /// Units a second without any help.
    pub speed: f32,
    /// Attacks a second at the start.
    pub attack_speed: f32,
    /// Bonus attack speed counts as a share of this.
    pub attack_ratio: f32,
    /// The usual attacks, the first one first, then those that crit, each in the order of the champion's file: the replay names them by it.
    pub attacks: Vec<Strike>,
    pub crits: Vec<Strike>,
    pub spells: Vec<Spell>,
    /// ([`crate::name_hash`] of a clip, its length in seconds); by hash. From the base skin.
    pub clips: Vec<(u32, f32)>,
    /// (clip, units a second at which its feet stand still on the ground), for the clips that walk; by hash.
    pub paces: Vec<(u32, f32)>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Strike {
    /// Lower case: "jinxbasicattack2"
    pub spell: String,
    /// "Attack2"; empty: not said.
    pub clip: String,
    /// Seconds until the shot leaves or the blow lands, and for all of it, at `attacks a second = 1 / total`.
    pub cast: f32,
    pub total: f32,
    /// Units a second of what it shoots; None: nothing flies.
    pub missile: Option<f32>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spell {
    /// Lower case: "jinxw"
    pub name: String,
    /// "Spell2"; empty: not said, then no times either.
    pub clip: String,
    /// Seconds until it goes off, and for all of it but a channel, as the clip has it.
    pub cast: Option<f32>,
    pub total: Option<f32>,
    /// For what plays while it is channelled, and at its end.
    pub during: Option<String>,
    pub after: Option<String>,
    /// The spell it is a part of ("luxlightbinding" for "luxlightbindingmis"), itself for a whole one; empty: of none.
    pub root: String,
    /// 0-3: that one is on Q W E R when the game begins.
    pub slot: Option<u8>,
    pub area: Area,
}
/// How a spell reaches what it hits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    /// The game's data does not say.
    #[default]
    Unknown,
    /// On the caster.
    OnSelf,
    /// On somebody; `radius`: around whom it hits.
    Target,
    /// From the caster on towards the aim.
    Line,
    /// Around the aim.
    Circle,
    /// Around the caster.
    Around,
    Cone,
    /// Across the way to the aim, at the aim. `radius`: half its length, `half`: half its thickness.
    Wall,
    /// The caster leaps.
    Dash,
}
/// Where a spell hits, in map units and seconds. For numbers that differ by rank one for each, else one; empty or None: the game's data does not say.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub kind: Kind,
    pub range: Vec<f32>,
    pub radius: Vec<f32>,
    /// Half the width of a line, or of what flies.
    pub half: Vec<f32>,
    /// Of a cone: degrees from its middle to its side.
    pub angle: Option<f32>,
    /// Of what flies: units a second, or the seconds it takes however far.
    pub speed: Option<f32>,
    pub flight: Option<f32>,
    /// From the moment it goes off (or lands) until it hits, and how long the area then stays.
    pub delay: Option<f32>,
    pub lasts: Option<f32>,
    /// Goes off when the player lets go of the key, not after its windup.
    pub charged: bool,
    /// Something that flies and can be seen; false: also one that only makes a sound.
    pub flies: bool,
}
/// The number of a rank, 1 and up.
pub fn ranked(v: &[f32], rank: usize) -> Option<f32> {
    v.get(rank.max(1) - 1).or(v.last()).copied()
}
impl Timings {
    pub fn of(&self, name: &str) -> Option<&Timing> {
        self.characters.binary_search_by(|c| c.name.as_str().cmp(name)).ok().map(|i| &self.characters[i])
    }
}
impl Timing {
    pub fn clip(&self, id: u32) -> Option<f32> {
        self.clips.binary_search_by_key(&id, |c| c.0).ok().map(|i| self.clips[i].1)
    }
    pub fn pace(&self, id: u32) -> Option<f32> {
        self.paces.binary_search_by_key(&id, |c| c.0).ok().map(|i| self.paces[i].1)
    }
    pub fn spell(&self, name: &str) -> Option<&Spell> {
        self.spells.iter().find(|s| s.name.eq_ignore_ascii_case(name))
    }
}

#[test]
fn numbers_by_rank() {
    assert_eq!((ranked(&[], 1), ranked(&[5.], 3), ranked(&[5., 6.], 2), ranked(&[5., 6.], 4)), (None, Some(5.), Some(6.), Some(6.)));
}
