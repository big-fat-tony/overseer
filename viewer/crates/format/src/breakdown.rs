//! What the two times of a `Fight` are made of, blow by blow, for the player `Fights` is for. Worked out beforehand, like the fight itself: here are
//! results and words, nothing to calculate with. A section of its own: files made before there was one lack it.
use crate::{Hurt, Ms};
use serde::{Deserialize, Serialize};
use std::{string::String, vec::Vec};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Breakdown {
    /// Every sentence once; `Word` is its number here.
    pub words: Vec<String>,
    /// By time, one for each `Fight` with somebody to fight, with its `t`.
    pub moments: Vec<Parts>,
}
pub type Word = u16;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parts {
    pub t: Ms,
    /// The own side, the others.
    pub sides: [Side; 2],
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Side {
    /// Only with what always hits: tenths of a second until the first of the others is dead, and who. None: nobody in time.
    pub sure: Option<(u16, u8)>,
    /// What the others' Exhaust takes of its damage.
    pub cut: u16,
    pub people: Vec<Part>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub player: u8,
    pub hp: u16,
    pub hp_max: u16,
    pub shield: u16,
    /// What the others have to get through: with the shield and all that helps.
    pub whole: u16,
    pub armor: i16,
    pub resist: i16,
    /// How much of `whole` is gone when the first on this side is dead.
    pub lost: u16,
    /// Tenths of a second until they are as good as dead; None: not in this fight.
    pub dies: Option<u16>,
    /// Until they hit somebody; None: never.
    pub joins: Option<u16>,
    /// What helps them.
    pub guards: Vec<Word>,
    pub notes: Vec<Word>,
    pub blows: Vec<Blow>,
    /// Damage on top on average, how many percent that is, and of what.
    pub more: Option<(u16, u8, Word)>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Blow {
    /// "Q", "W", "E", "R", "autos", or by name: a passive, a rune, a summoner spell.
    pub what: String,
    pub kind: Hurt,
    /// Until the first of the others is dead: hundredths of how often it hits, and its damage after armor.
    pub times: u16,
    pub damage: u16,
    /// Of one, before armor.
    pub raw: u16,
    /// It cannot miss and needs nothing.
    pub sure: bool,
    /// None: ready.
    pub back: Option<Ms>,
    /// What to say in place of "2 x 150".
    pub says: Option<Word>,
    /// How `raw` comes about, and what else there is to know.
    pub how: Word,
    pub notes: Vec<Word>,
}
/// What the fights of `Breakdown` were calculated with, for "what if this misses?": bytes with a version of their own at the start, which only the
/// private program that wrote them reads. Everybody else passes them on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Inputs {
    pub bytes: Vec<u8>,
}
impl Breakdown {
    /// Of the fight that began at `t`.
    pub fn at(&self, t: Ms) -> Option<&Parts> {
        self.moments.binary_search_by_key(&t, |m| m.t).ok().map(|i| &self.moments[i])
    }
    pub fn word(&self, w: Word) -> &str {
        self.words.get(usize::from(w)).map_or("", |s| s)
    }
}
