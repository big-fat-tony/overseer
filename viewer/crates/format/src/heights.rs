//! How high each move takes a champion, as the recording says when it begins. A section of its own: files made before there was one lack it.
//! It holds what happened, not what a team saw: whoever shows it asks for the sight first.
use crate::Ms;
use serde::{Deserialize, Serialize};
use std::vec::Vec;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Heights {
    /// For each player their moves that leave the ground and those that follow one of these (which may have no pull), by their beginning. Nobody in it at all: the labels did not say.
    pub of: Vec<Vec<Height>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Height {
    /// When the move begins: that of one of the champion's `dashes`.
    pub t: Ms,
    /// So many milliseconds it takes if nothing cuts it short, as was decided when it began.
    pub whole: Ms,
    /// How strongly they are pulled down again, in hundredths.
    pub pull: u32,
}
