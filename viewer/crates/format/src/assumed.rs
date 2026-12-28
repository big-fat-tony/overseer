//! How many of the other team to count on in the bottom lane: what the coach works out from what the marksman's team has seen. A section of its
//! own: files made before there was one lack it.
use crate::Ms;
use serde::{Deserialize, Serialize};
use std::vec::Vec;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assumed {
    /// For each marksman (player, 0-9) his stretches by time; between them there is nothing to say.
    pub of: Vec<(u8, Vec<Assume>)>,
}
/// From `t` until `t1`: `us` against `them`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assume {
    pub t: Ms,
    pub t1: Ms,
    pub us: u8,
    pub them: u8,
    /// Who comes on top of their two in the lane, the likeliest first.
    pub more: Vec<Extra>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extra {
    pub player: u8,
    /// In sight and near.
    pub here: bool,
    /// When his team last saw them. None: not yet in this game.
    pub seen: Option<Ms>,
}

