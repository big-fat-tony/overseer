//! Experience: what a champion gets for whom, and what a level needs. All from the League of Legends Wiki, "Experience (champion)" and the page of each
//! minion (patch 16.24, <https://wiki.leagueoflegends.com/en-us/Experience_(champion)>).
//!
//! There is one champion on each side, so everybody gets the whole of it, as somebody alone in a lane does. (Two who share a lane get 65 % each.)
use ovr_format::UnitKind;

/// Whoever is so near to a minion, or a champion, that dies gets it; the one who kills from anywhere.
pub const NEAR: f64 = 1500.;
pub const NEAR_CHAMPION: f64 = 1600.;
/// No champion gets beyond it.
pub const TOP: u32 = 18;

pub fn of_minion(kind: UnitKind) -> f64 {
    match kind {
        UnitKind::Siege | UnitKind::Super => 75.,
        UnitKind::Caster => 31.,
        _ => 62.,
    }
}
/// For a champion of that level. The wiki has only the first and the last, 42 and 990: that it grows evenly is assumed.
pub fn of_champion(level: u32) -> f64 {
    42. + (990. - 42.) * f64::from(level.clamp(1, TOP) - 1) / f64::from(TOP - 1)
}
/// All that a level needs, from the first on: 280 for the second, and 100 more for each than for the one before.
pub fn needs(level: u32) -> f64 {
    let n = f64::from(level.max(1) - 1);
    280. * n + 100. * n * (n - 1.) / 2.
}
/// The level with so much.
pub fn level(xp: f64) -> u32 {
    (1..=TOP).rev().find(|l| xp >= needs(*l)).unwrap_or(1)
}

/// How far it is from its level to the next one, 0 to 1.
pub fn on_the_way(xp: f64) -> f64 {
    let l = level(xp);
    if l == TOP { 1. } else { (xp - needs(l)) / (needs(l + 1) - needs(l)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use UnitKind::*;

    #[test]
    fn levels_need_what_the_wiki_says() {
        assert_eq!([1, 2, 3, 4, 5, 6, 9, 11, 18].map(needs), [0., 280., 660., 1140., 1720., 2400., 5040., 7300., 18_360.]);
        assert_eq!([0., 140., 280., 470., 1e9].map(on_the_way), [0., 0.5, 0., 0.5, 1.]);
        assert_eq!([0., 279., 280., 2399., 2400., 1e9].map(level), [1, 1, 2, 5, 6, 18]);
    }
    #[test]
    fn the_second_level_comes_with_the_first_minion_of_the_second_wave() {
        let wave = 3. * (of_minion(Melee) + of_minion(Caster));
        assert_eq!((level(wave), level(wave + of_minion(Melee))), (1, 2));
    }
    #[test]
    fn a_champion_is_worth_more_the_higher_it_is() {
        assert_eq!((of_champion(1), of_champion(18)), (42., 990.));
        assert!((1..18).all(|l| of_champion(l) < of_champion(l + 1)));
    }
}
