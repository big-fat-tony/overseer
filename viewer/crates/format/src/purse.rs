//! The gold everybody has in hand. A section of its own: files made before there was one lack it.
use crate::Steps;
use serde::{Deserialize, Serialize};
use std::vec::Vec;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Purses {
    /// For each player the whole gold he can spend: at once where he is paid or pays, what trickles in at most once a second.
    pub of: Vec<Steps>,
}
