//! What belongs to no champion and is not in every game: its looks lie in a file of their own, by the summoner spell or the rune, and are fetched only for a
//! game in which somebody has it. Everything else that belongs to nobody is in one file, [`SHARED`].
use crate::name_hash;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The file of what belongs to no champion, but for what [`ALONE`] has.
pub const SHARED: &str = "shared";
/// Behind the name of a minion's attack: its look in the colour of the other side. The game keeps the shape of a team's shots and changes only the colour,
/// for who plays against the blue team or in the red one.
pub const OTHER: &str = "/other";
/// The file, and the game's names, in small letters, of what flies, is cast or lasts there. One of them in a game, and the file is needed.
pub const ALONE: [(&str, &[&str]); 17] = [
    ("spell_smite", &["summonersmite"]),
    // ("teleport" is where one ends, and no name of the game's)
    ("spell_teleport", &["teleport", "summonerteleport", "s12_summonerteleportupgrade"]),
    ("spell_ignite", &["summonerdot"]),
    ("spell_heal", &["summonerheal"]),
    ("spell_barrier", &["summonerbarrier"]),
    ("spell_cleanse", &["summonerboost"]),
    ("spell_exhaust", &["summonerexhaustdebuff"]),
    ("rune_conqueror", &["conquerorenrage"]),
    ("rune_aery", &["perks_aery_tar", "perks_aery_ally", "perks_aery_return", "perks_aery_hide"]),
    ("rune_comet", &["perks_arcanecomet_mis", "perks_arcanecomet_mis_arc"]),
    ("rune_lethaltempo", &["perks_lethaltempo_mis1", "perks_lethaltempo_mis2", "perks_lethaltempo_perfectmis1", "perks_lethaltempo_perfectmis2"]),
    ("rune_fleet", &["fleetfootwork_healmis"]),
    ("rune_firststrike", &["firststrike_mis1", "firststrike_mis2"]),
    ("rune_glacial", &["perks_glacialaugment_mis"]),
    ("rune_darkharvest", &["ksdarkharvestpickupmis"]),
    ("rune_presstheattack", &["presstheattackstack", "presstheattackstack#2", "presstheattackselfbuff"]),
    ("item_stasis", &["zhonyasringshield"]),
];
/// The file in which the look of this lies, by the hash of its name, if it belongs to no champion.
pub fn home(what: u32) -> &'static str {
    static HOMES: LazyLock<HashMap<u32, &'static str>> = LazyLock::new(|| ALONE.iter().flat_map(|(f, all)| all.iter().map(|n| (name_hash(n), *f))).collect());
    HOMES.get(&what).copied().unwrap_or(SHARED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Every name has one file; and the hash is all that is looked at, whatever the letters.
    #[test]
    fn each_name_has_one_home() {
        let all: Vec<&str> = ALONE.iter().flat_map(|a| a.1).copied().collect();
        assert_eq!(all.iter().map(|n| name_hash(n)).collect::<HashSet<_>>().len(), all.len());
        assert_eq!([home(name_hash("Perks_Aery_Tar")), home(name_hash("summonerflash"))], ["rune_aery", SHARED]);
    }
}
