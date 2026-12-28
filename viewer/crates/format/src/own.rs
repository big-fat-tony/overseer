//! What the followed player has on their own bar, for them alone: every effect with a readable name, and their experience. A section of its own: files made
//! before there was one lack it. It holds what happened: `Replay::own` in ovr-player says what of it they knew.
use crate::{Ms, Steps, Who};
use serde::{Deserialize, Serialize};
use std::{string::String, vec::Vec};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Own {
    /// Whose bar, 0-9.
    pub player: u8,
    pub kinds: Vec<Kind>,
    /// By their beginning. Two of one kind by the same one never overlap, but for a shield that blocks and one that does not.
    pub on: Vec<OnBar>,
    /// All experience so far.
    pub xp: Steps,
    /// The experience at which each level begins, level 1 first: as many as this player can reach.
    pub levels: Vec<i32>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kind {
    /// To be shown as it is. Never one of the game's internal names.
    pub name: String,
    /// It helps the one who has it.
    pub good: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnBar {
    pub t: Ms,
    /// When it was gone, however that came. Nobody knew it before: to be used only to take it away.
    pub t1: Ms,
    /// Which of `kinds`.
    pub kind: u16,
    /// Whose it is. None: not known.
    pub by: Option<Who>,
    /// What the game said of it, by time, the first at `t`. Empty: not known, as in every game decoded before 84.
    pub said: Vec<Said>,
    /// Only for a shield: whether it held off damage as it came.
    pub blocks: Option<bool>,
}
/// From `t` on, until the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub t: Ms,
    /// When it would run out. None: never by itself.
    pub until: Option<Ms>,
    /// How many of it.
    pub count: u16,
}
