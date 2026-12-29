//! The enemy jungler's camps, estimated from what a recording shows: minimap sightings, minimap reads
//! without him (with the allies' icons), his CS on the Tab scoreboard, camps seen up or cleared.
//! Pure logic: `Tracker` takes timestamped observations (game seconds, map units) and gives camp
//! states with respawn timers, where he likely is and his likely next target, all as probabilities.
//! The priors (`priors::Priors`, per patch) come from decoded replays (tools/replay/streams/camps).

pub mod priors;
pub mod tracker;

pub use priors::Priors;
pub use tracker::{clock, region, CampEstimate, Estimate, Obs, Prob, Setup, Tracker};
