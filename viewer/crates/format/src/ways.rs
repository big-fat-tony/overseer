//! Which ways home are the fast ones, as the recording says when somebody sets out. A section of its own: files made before there was one lack it.
//! It holds what happened, not what a team saw: whoever shows it asks for the sight first.
use crate::Ms;
use serde::{Deserialize, Serialize};
use std::vec::Vec;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FastWays {
    /// For each player when they set out on a fast one: the beginnings of some of the champion's `recall`. Nobody in it at all: not known.
    pub of: Vec<Vec<Ms>>,
}
