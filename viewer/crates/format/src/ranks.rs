//! From which rank on the coach's words help: one new thing a rank, so that nobody has to watch everything at once. A section of its own: files made
//! before there was one lack it, and show everything.
use crate::Advice;
use serde::{Deserialize, Serialize};
use std::{string::String, vec::Vec};

/// The ranks from the lowest up, as one reads them. In the file they are numbers from 0.
pub const RANKS: [&str; 6] = ["Iron\u{2013}Silver", "Gold", "Platinum", "Emerald\u{2013}Diamond", "Master", "Grandmaster and up"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ranks {
    pub of: Vec<ForRank>,
}
/// Of the words for one player, those in `Coach` or in `Spoken`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ForRank {
    pub player: u8,
    /// What they play, as in "advice for top".
    pub role: String,
    /// The rank of the first advice there is for this role.
    pub first: u8,
    /// For each rank below the one that hears the whole plan, from the lowest up, its own: where a line is for a higher rank, the next one stands.
    pub plans: Vec<Vec<Advice>>,
    /// Per moment and per drawing the lowest rank it is for.
    pub moments: Vec<u8>,
    pub draws: Vec<u8>,
}
impl ForRank {
    /// None: the whole plan.
    pub fn plan(&self, rank: u8) -> Option<&[Advice]> {
        self.plans.get(usize::from(rank)).map(Vec::as_slice)
    }
}
