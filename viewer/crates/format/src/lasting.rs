//! Effects that last on a champion, like Ignite, Exhaust or a shield. A section of its own: files made before there was one lack it.
//! It holds what happened, not what a team saw: whoever shows it asks for the sight first, as `Replay::lasting` in ovr-player does.
use crate::{Ms, Who};
use serde::{Deserialize, Serialize};
use std::{string::String, vec::Vec};

/// Somebody sweeps for wards, and puts out those near them.
pub const SWEEPER: &str = "trinketsweeperlvl3";
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lasting {
    /// The game's own names in small letters, each once. A name nobody knows is no error.
    pub names: Vec<String>,
    /// For each player what is on them, by its beginning.
    pub on: Vec<Vec<Effect>>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effect {
    pub t: Ms,
    /// When it was gone, however that came: run out, broken or cleansed.
    pub t1: Ms,
    /// Which of `names`.
    pub name: u16,
    /// Whose it is. None: not known.
    pub by: Option<Who>,
}
