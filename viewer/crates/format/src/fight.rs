//! Who wins the fight if it began now: worked out beforehand for every moment a fight is near, for one player. A section of its own: files made
//! before there was one lack it.
use crate::{Ms, Span};
use serde::{Deserialize, Serialize};
use std::{string::String, vec::Vec};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fights {
    /// Whose: "you" in what is said. All of it is what their team knew at that moment.
    pub me: Option<u8>,
    /// Why there is nothing for this player; empty if there is.
    pub why_not: String,
    /// By time; none where nobody is near enough to fight.
    pub list: Vec<Fight>,
}
pub const APART: &str = "Nobody in your reach";
/// The same for everybody `Fights` is not for, each from what their own team knew. A section of its own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rest {
    /// Who has any.
    pub of: Vec<u8>,
    /// Whose, by time.
    pub cards: Vec<(u8, Fight)>,
    /// Whose: "go in" and "back off" as in `Helpers::spans`, by time; none for junglers.
    pub strips: Vec<(u8, Span)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Says {
    Winning,
    Ahead,
    Even,
    Behind,
    Losing,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fight {
    pub t: Ms,
    pub t1: Ms,
    pub says: Says,
    /// How many times faster the own side is, over the last moments, as a hundredth of its natural logarithm. `says` goes by it.
    pub lead: i16,
    /// Tenths of a second until the first of them is dead, of us; 300 and more: not in time.
    pub kill: u16,
    pub die: u16,
    /// Who that is, if it comes to it.
    pub falls: [Option<u8>; 2],
    /// What decides it most; empty: nothing by itself. `APART`: `me` would have to walk far to hit any of them, so there is no fight yet.
    pub why: String,
    /// When the ability in `why` is back.
    pub back: Option<Ms>,
    /// It is in reach of a turret, which is not counted: the own one?
    pub turret: Option<bool>,
    /// The own side, the others.
    pub sides: [Vec<Fighter>; 2],
    /// Counted, though out of sight for a moment.
    pub unseen: Vec<u8>,
    /// Last seen near, but too long ago to count.
    pub gone: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fighter {
    pub player: u8,
    /// With shields.
    pub hp: u16,
    pub hp_max: u16,
    /// What they do until the first of the others is dead, after armor.
    pub damage: u16,
    pub does: Does,
    /// Abilities that hurt and are learned, then summoner spells.
    pub ready: Vec<(Tool, Up)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Does {
    Fights,
    /** Hits nobody in time */
    Late,
    /** Nearly dead, gets away */
    Leaves,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tool {
    Q,
    W,
    E,
    R,
    Ignite,
    Heal,
    Barrier,
    Exhaust,
    Cleanse,
    /** Not in the numbers */
    Flash,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Up {
    Ready,
    Back(Ms),
    NoMana,
}
