//! The coach's words for everybody the file is not about. A section of its own: files made before there was one lack it.
use crate::Coach;
use serde::{Deserialize, Serialize};
use std::{string::String, vec::Vec};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spoken {
    pub of: Vec<Notes>,
}
/// As `Coach` is for the file's own player: "you" is `player`, and all of it is from what their own team knew.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Notes {
    pub player: u8,
    /// Skill shots are not drawn: `Followed` has them.
    pub coach: Coach,
    /// Why there is nothing to do now at any time; empty if there is.
    pub why_not: String,
}
