//! What an automatic camera should show of each player's game: a view that fits any screen is worked out from it (`ovr_player::aim`). A section of its
//! own: files made before there was one lack it.
use crate::{Ms, Point, Steps};
use serde::{Deserialize, Serialize};
use std::vec::Vec;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Aims {
    pub of: Vec<Aim>,
}
/// Where to look while the player is dead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Away {
    /// Stay.
    #[default]
    Body,
    /// With this teammate, as if that one were followed.
    With(u8),
    Place(Point),
}
/// Whom to show, and how far toward them at most, in map units.
pub type Show = Vec<(u8, Option<u16>)>;
/// From what the player's own team saw at that moment. Everything holds until the next change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Aim {
    pub player: u8,
    /// From the champion to the middle of the view, for a picture 16 wide and 9 high from the game's own distance.
    pub x: Steps,
    pub y: Steps,
    /// 1: no wish, it stays as it was.
    pub as_was: Steps,
    /// Enemies the view moves for, the first ones count most.
    pub show: Vec<(Ms, Show)>,
    /// 1: begins no move, and stops one that is under way.
    pub hold: Steps,
    /// It rests until the wanted view is so far off.
    pub rest: Steps,
    /// Only while the player is dead; back alive, the camera is with them.
    pub away: Vec<(Ms, Away)>,
}
