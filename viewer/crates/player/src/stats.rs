//! What a champion's abilities grow with, as far as somebody may know it: exactly for the own side, as the game shows it there, and nothing for the other.
use crate::replay::held;
use crate::Replay;
use ovr_format::{Ms, Section, Stats, Steps, Team};

type Row = Vec<(Ms, i32)>;
/// In the order of `Known`'s fields, for each player.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rows([Vec<Row>; 8]);
impl From<&Stats> for Rows {
    fn from(s: &Stats) -> Rows {
        let of = |v: &Vec<Steps>| v.iter().map(Steps::rows).collect();
        Rows([&s.ability_power, &s.attack_base, &s.attack_bonus, &s.armor, &s.magic_resist, &s.haste, &s.lethality, &s.crit_chance].map(of))
    }
}
/// None: not known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Known {
    pub ability_power: Option<f64>,
    pub attack_base: Option<f64>,
    pub attack_bonus: Option<f64>,
    pub armor: Option<f64>,
    pub magic_resist: Option<f64>,
    pub haste: Option<f64>,
    pub lethality: Option<f64>,
    /// 1: always.
    pub crit_chance: Option<f64>,
}

impl Replay {
    /// Those of `h` with the eyes of `team`.
    pub fn stats_for(&self, team: Option<Team>, h: u8, t: Ms) -> Known {
        let Some(rows) = self.stats.as_ref().filter(|_| team.is_none_or(|x| x == crate::more::team_of(h))) else { return Known::default() };
        let of = |i: usize| rows.0[i].get(usize::from(h)).and_then(|r| held(r, t)).map(|x| f64::from(x) / 1000.);
        let [ability_power, attack_base, attack_bonus, armor, magic_resist, haste, lethality, crit_chance] = std::array::from_fn(of);
        Known { ability_power, attack_base, attack_bonus, armor, magic_resist, haste, lethality, crit_chance }
    }
    pub fn has_stats(&self) -> bool {
        self.stats.is_some()
    }
    /// What `ovr stats GAME` prints, for a game that was made before its file had them.
    pub fn put_stats(&mut self, said: &str) -> Result<(), String> {
        let s: Stats = serde_json::from_str(said).map_err(|e| e.to_string())?;
        if !self.has_stats() {
            self.take(Section::Stats(s));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Replay {
        let mut r = Replay::default();
        r.take(Section::Stats(Stats { ability_power: vec![Steps::new([(1000, 45_500)]); 10], ..Default::default() }));
        r
    }
    #[test]
    fn the_own_side_exactly_and_nothing_of_the_other() {
        let of = |team, h| game().stats_for(team, h, 2000).ability_power;
        assert_eq!((of(Some(Team::Blue), 0), of(Some(Team::Blue), 9), of(Some(Team::Red), 9), of(None, 9)), (Some(45.5), None, Some(45.5), Some(45.5)));
    }
    #[test]
    fn not_known_before_the_first_row_or_without_a_list() {
        let x = game().stats_for(None, 0, 999);
        assert_eq!((x.ability_power, x.haste), (None, None));
        assert_eq!(Replay::default().stats_for(None, 0, 0), Known::default());
    }
    #[test]
    fn stats_that_come_later_count_but_never_replace_the_files_own() {
        let said = serde_json::to_string(&Stats { ability_power: vec![Steps::new([(0, 7000)])], ..Default::default() }).unwrap();
        let mut r = Replay::default();
        r.put_stats(&said).unwrap();
        assert_eq!(r.stats_for(None, 0, 0).ability_power, Some(7.));
        let mut r = game();
        r.put_stats(&said).unwrap();
        assert_eq!(r.stats_for(None, 0, 1000).ability_power, Some(45.5));
        assert!(r.put_stats("no").is_err());
    }
}
