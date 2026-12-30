//! What the damage of an ability grows with, for everybody and all of the game. A section of its own: files made before there was one lack it.
use crate::Steps;
use serde::{Deserialize, Serialize};
use std::vec::Vec;

/// For each player, in thousandths. Before the first row, and where a list is empty, it is not known.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub ability_power: Vec<Steps>,
    /// Attack damage by level, and what came on top.
    pub attack_base: Vec<Steps>,
    pub attack_bonus: Vec<Steps>,
    pub armor: Vec<Steps>,
    pub magic_resist: Vec<Steps>,
    pub haste: Vec<Steps>,
    pub lethality: Vec<Steps>,
    /// 1000: always.
    pub crit_chance: Vec<Steps>,
}
