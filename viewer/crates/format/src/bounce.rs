//! What the viewer needs to say where Miss Fortune's Q would bounce. A section of its own: only games with her have it.
use crate::types::{Ms, Point, Who};
use serde::{Deserialize, Serialize};
use std::vec::Vec;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bounces {
    /// Every Miss Fortune, and the marksman across her lane.
    pub of: Vec<(u8, Option<u8>)>,
    pub rule: BounceRule,
    /// Every Q that went off, by time.
    pub shots: Vec<Ricochet>,
    /// (whose, from, to): the bounces to a champion she let go in lane, of those worth the most.
    pub missed: Vec<(u8, Ms, Ms)>,
    /// (who, from, to): nobody can aim at them.
    pub apart: Vec<(u8, Ms, Ms)>,
}
/// The second shot looks for somebody behind the first target, seen from her. A unit is inside a cone if the edge of its body is.
/// Of the first cone that has anybody, the nearest gets it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BounceRule {
    /// (degrees to each side, how long)
    pub cones: Vec<(u16, u16)>,
    /// Half as wide as a champion and as a minion.
    pub champion: u16,
    pub minion: u16,
    /// From middle to middle.
    pub reach: u16,
    pub mana: u16,
    /// Units a second, and milliseconds on top of the flight.
    pub speed: u16,
    pub late: Ms,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ricochet {
    pub by: u8,
    pub t: Ms,
    /// The shot leaves.
    pub fired: Ms,
    pub target: Option<Who>,
    /// The next one can be cast.
    pub ready: Ms,
    /// What it did to a minion.
    pub damage: Option<u16>,
    /// None: the first shot never arrived.
    pub then: Option<Second>,
}
/// The shot after the first hit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Second {
    pub hit: Ms,
    /// She stood here when the first one left, the target here when it was hit.
    pub from: Point,
    pub at: Point,
    pub to: Point,
    pub went: Went,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Went {
    /** To the ground */
    Nowhere,
    /** To a minion or the like */
    Other,
    Champion(u8),
}
