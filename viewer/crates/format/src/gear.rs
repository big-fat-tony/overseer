//! What items and runes do that can be seen on a champion: what is on them, how many of it, which items they used, and how much they have grown.
//! A section of its own: files made before there was one lack it. Like [`crate::Lasting`] it holds what happened, not what a team saw: whoever shows it asks for the sight
//! first, as `Replay::gear` and `Replay::used` in ovr-player do.
use crate::{Ms, Point, Steps, Who};
use serde::{Deserialize, Serialize};
use std::{string::String, vec::Vec};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Gear {
    /// The game's own names in small letters, each once. A name nobody knows is no error.
    pub names: Vec<String>,
    /// For each player what is on them, by its beginning.
    pub on: Vec<Vec<Worn>>,
    /// Items that were used, by time.
    pub uses: Vec<Used>,
    /// For each player how large they are, in thousandths of their usual size. Empty: not known.
    pub size: Vec<Steps>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worn {
    pub t: Ms,
    /// How long until it was gone, however that came.
    pub lasts: Ms,
    /// Which of `names`.
    pub name: u16,
    /// Whose it is. None: not known.
    pub by: Option<Who>,
    /// (milliseconds after `t`, how many from then on). Empty: one, all the time.
    pub counts: Vec<(Ms, u16)>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Used {
    pub t: Ms,
    pub by: u8,
    /// Which of `names`.
    pub name: u16,
    /// None: at themselves, or not known.
    pub target: Option<Who>,
    pub aim: Option<Point>,
}
