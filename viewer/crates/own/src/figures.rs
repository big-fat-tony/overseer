//! Champions, minions, monsters, towers and wards.
use ovr_scene::{Model, Timing};
pub enum Building { Turret, Inhibitor, Nexus }
pub fn champion(_: &str, _: bool) -> String { String::new() }
pub fn unit(_: &str, _: Option<bool>) -> Option<String> { None }
pub fn building(_: Building, _: bool) -> String { String::new() }
pub fn model(_: &str) -> Option<Model> { None }
pub fn timing(_: &str) -> Timing { Timing::default() }
