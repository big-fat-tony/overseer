//! What can be told of any player at a moment, each word with the time from which it is known. A section of its own: files made before there was one
//! lack it.
use crate::{Mark, Ms};
use serde::{Deserialize, Serialize};
use std::{string::String, vec::Vec};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Told {
    /// Free hits of all ten. (`Helpers::free` is the review of one lane afterwards, and is not for the moment.)
    pub free: Vec<Offers>,
    /// Ashe's and Miss Fortune's ultimates, by time.
    pub ultimates: Vec<Ultimate>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Offers {
    pub player: u8,
    /// Why there are none for this player at any time, as "junglers have nobody across a lane"; empty if there are.
    pub why_not: String,
    /// Those across the lane.
    pub foes: Vec<u8>,
    /// By time.
    pub open: Vec<Offer>,
    /// By time.
    pub went: Vec<Outcome>,
}
/// A free hit is there. `t1`: when it was gone, which nobody knows before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub t: Ms,
    pub t1: Ms,
    pub on: u8,
}
/// How one went. `t`: from then on that is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub t: Ms,
    pub on: u8,
    /** Good: taken, Unsure: taken and answered, Bad: let go */
    pub mark: Mark,
}
/// What an ultimate did. `t`: from then on that is known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ultimate {
    pub t: Ms,
    pub by: u8,
    pub mark: Mark,
    pub words: String,
}
