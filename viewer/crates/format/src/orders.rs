//! Where the followed player sent their champion, for one thing only: to find out where their own camera stood (`ovr_mouse::view`). The others' are never in
//! a file: nobody in the game sees where somebody else wants to go. A section of its own: files made before there was one lack it.
use crate::{Ms, Point};
use serde::{Deserialize, Serialize};
use std::vec::Vec;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Orders {
    /// Whose, 0-9.
    pub player: u8,
    /// By time: (since the one before, where to). Also where the champion ran after a target.
    pub to: Vec<(Ms, Point)>,
}
