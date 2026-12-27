//! Answers for one moment. `None` = not known.
use ovr_format::*;

#[derive(Clone, Debug, PartialEq)]
pub struct ChampionNow<'a> {
    pub player: u8,
    pub at: [f64; 2],
    /// The decoder is not sure of the place (the second after a blink).
    pub unsure: bool,
    pub hp: Option<i32>,
    pub hp_max: Option<i32>,
    pub mana: Option<i32>,
    pub mana_max: Option<i32>,
    pub shield: Option<i32>,
    pub level: Option<i32>,
    pub dead: bool,
    /// Dead, but up again for a moment, walking and hitting (Sion).
    pub risen: bool,
    /// While dead: back at; None: not before the end.
    pub back: Option<Ms>,
    pub seen_by_enemy: bool,
    pub control: Vec<&'a str>,
    /// (how much of the channel is done as far as it went, 0-1; a teleport)
    pub recall: Option<(f64, bool)>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct UnitNow<'a> {
    pub unit: &'a Unit,
    pub at: [f64; 2],
    pub hp: Option<i32>,
    pub hp_max: Option<i32>,
    /// By blue, by red. Its own team always sees it.
    pub seen: [bool; 2],
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShotNow<'a> {
    pub shot: &'a Projectile,
    pub at: [f64; 2],
}
#[derive(Clone, Debug, PartialEq)]
pub struct BuildingNow<'a> {
    pub building: &'a Building,
    pub standing: bool,
    pub hp: Option<i32>,
    pub target: Option<Who>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Score {
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    /// Lane minions and monsters, as the game counts them.
    pub cs: u32,
    pub gold: Option<i32>,
    pub level: Option<i32>,
    /// Item in slots 0-5 and the trinket's (6).
    pub items: [Option<u32>; 7],
    /// Q W E R D F: ready at; None: no cooldown was seen running.
    pub ready_at: [Option<Ms>; 6],
}
