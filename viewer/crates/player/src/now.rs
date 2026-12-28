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
    /// None: the replay was read without who helped.
    pub assists: Option<u32>,
    /// Lane minions and monsters, as the game counts them.
    pub cs: u32,
    /// Earned in all.
    pub gold: Option<i32>,
    /// In hand, to spend; None: the file does not say.
    pub purse: Option<i32>,
    pub level: Option<i32>,
    /// Item in slots 0-5 and the trinket's (6).
    pub items: [Option<u32>; 7],
    /// Q W E R D F: ready at; None: no cooldown was seen running.
    pub ready_at: [Option<Ms>; 6],
}
impl Score {
    /// "3/1/4", with a question mark for assists that are not known.
    pub fn kda(&self) -> String {
        format!("{}/{}/{}", self.kills, self.deaths, self.assists.map_or("?".into(), |a| a.to_string()))
    }
}
