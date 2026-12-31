//! Which files with the looks of runes and summoner spells a game needs, see [`ovr_scene::alone`].
use ovr_player::Replay;
use ovr_scene::alone::{home, ALONE};
use ovr_scene::name_hash;
use std::collections::HashSet;

/// Which of these files the game needs, as far as it is here. Each part of it is read once.
#[derive(Default)]
pub struct Needed {
    files: HashSet<&'static str>,
    read: HashSet<u32>,
    /// How many names of what lasts, and of items and runes, were read.
    lasting: (usize, usize),
}
impl Needed {
    /// Those of a whole game.
    pub fn of(r: &Replay) -> Vec<&'static str> {
        let mut n = Needed::default();
        n.tend(r);
        n.files().collect()
    }
    /// Always in the same order.
    pub fn files(&self) -> impl Iterator<Item = &'static str> + '_ {
        ALONE.iter().map(|a| a.0).filter(|f| self.files.contains(f))
    }
    pub fn tend(&mut self, r: &Replay) {
        let mut put = |n: &str| {
            self.files.insert(home(name_hash(n)));
        };
        for (_, names) in r.spells().filter(|(i, _)| self.read.insert(*i)) {
            names.for_each(&mut put);
        }
        let (lasting, gear) = (r.lasting_names(), r.gear_names());
        if (lasting.len(), gear.len()) != self.lasting {
            self.lasting = (lasting.len(), gear.len());
            lasting.iter().chain(gear).for_each(|n| put(n));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_player::format::*;

    /// What comes with a later part of the game is needed from then on, and what lasts on somebody too.
    #[test]
    fn a_game_needs_what_somebody_has() {
        let one = |i: u32, spell: &str| {
            let cast =
                Cast { by: 0, slot: 4, t: i * SEGMENT_MS + 10, aim: None, target: None, stopped: false, spell: spell.into(), windup: 0, total: 0, until: None };
            Section::Segment(Segment { t0: i * SEGMENT_MS, champions: vec![Champion::default(); 10], casts: vec![cast], ..Default::default() })
        };
        let (mut r, mut n) = (Replay::default(), Needed::default());
        r.take(one(0, "SummonerHeal"));
        n.tend(&r);
        assert_eq!(n.files().collect::<Vec<_>>(), ["spell_heal"]);
        r.take(one(1, "SummonerSmite"));
        r.take(Section::Lasting(Lasting { names: vec!["conquerorenrage".into()], on: vec![] }));
        n.tend(&r);
        assert_eq!(n.files().collect::<Vec<_>>(), ["spell_smite", "spell_heal", "rune_conqueror"]);
        r.take(Section::Gear(Gear { names: vec!["zhonyasringshield".into()], ..Default::default() }));
        n.tend(&r);
        assert!(n.files().any(|f| f == "item_stasis"));
    }
}
