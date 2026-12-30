//! What a champion's abilities grow with, as far as somebody may know it: exactly for the own side, as the game shows it there, and nothing for the other.
use crate::replay::held;
use crate::Replay;
use ovr_format::{MoreStats, Ms, Section, Stats, Steps, Team};

type Row = Vec<(Ms, i32)>;
/// In the order of `Known`'s fields, for each player.
#[derive(Clone, Debug)]
pub(crate) struct Rows<const N: usize>([Vec<Row>; N]);
fn of(v: &[Steps]) -> Vec<Row> {
    v.iter().map(Steps::rows).collect()
}
impl From<&Stats> for Rows<8> {
    fn from(s: &Stats) -> Rows<8> {
        Rows([&s.ability_power, &s.attack_base, &s.attack_bonus, &s.armor, &s.magic_resist, &s.haste, &s.lethality, &s.crit_chance].map(|v| of(v)))
    }
}
impl From<&MoreStats> for Rows<3> {
    fn from(s: &MoreStats) -> Rows<3> {
        Rows([&s.crit_damage, &s.attack_speed, &s.attack_times].map(|v| of(v)))
    }
}
impl<const N: usize> Rows<N> {
    fn at(&self, h: u8, t: Ms) -> [Option<f64>; N] {
        std::array::from_fn(|i| self.0[i].get(usize::from(h)).and_then(|r| held(r, t)).map(|x| f64::from(x) / 1000.))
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
    /// 2: a critical strike does twice as much.
    pub crit_damage: Option<f64>,
    /// 0.5: half as fast again as by itself.
    pub attack_speed: Option<f64>,
}

impl Replay {
    /// Those of `h` with the eyes of `team`.
    pub fn stats_for(&self, team: Option<Team>, h: u8, t: Ms) -> Known {
        let there = self.stats.as_ref().zip(self.more_stats.as_ref()).filter(|_| team.is_none_or(|x| x == crate::more::team_of(h)));
        let Some((rows, more)) = there else { return Known::default() };
        let [ability_power, attack_base, attack_bonus, armor, magic_resist, haste, lethality, crit_chance] = rows.at(h, t);
        let [crit_damage, speed, times] = more.at(h, t);
        // (what multiplies all of it comes on top, as the game shows it)
        let attack_bonus = attack_base.zip(attack_bonus).zip(times).map(|((a, b), x)| (a + b) * x - a);
        Known { ability_power, attack_base, attack_bonus, armor, magic_resist, haste, lethality, crit_chance, crit_damage, attack_speed: speed.map(|x| x - 1.) }
    }
    /// Both parts: the first alone, as some files have it, would be wrong for whoever's attack damage is multiplied.
    pub fn has_stats(&self) -> bool {
        self.stats.is_some() && self.more_stats.is_some()
    }
    /// What `ovr stats GAME` prints, for a game that was made before its file had them.
    pub fn put_stats(&mut self, said: &str) -> Result<(), String> {
        let s: Stats = serde_json::from_str(said).map_err(|e| e.to_string())?;
        let more: MoreStats = serde_json::from_str(said).map_err(|e| e.to_string())?;
        if !self.has_stats() {
            self.take(Section::Stats(s));
            self.take(Section::MoreStats(more));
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
        r.take(Section::MoreStats(MoreStats::default()));
        r
    }
    #[test]
    fn the_own_side_exactly_and_nothing_of_the_other() {
        let of = |team, h| game().stats_for(team, h, 2000).ability_power;
        assert_eq!((of(Some(Team::Blue), 0), of(Some(Team::Blue), 9), of(Some(Team::Red), 9), of(None, 9)), (Some(45.5), None, Some(45.5), Some(45.5)));
    }
    #[test]
    fn what_multiplies_attack_damage_comes_on_top_and_half_the_stats_are_none() {
        let one = |x| vec![Steps::new([(0, x)])];
        let mut r = Replay::default();
        r.take(Section::Stats(Stats { attack_base: one(60_000), attack_bonus: one(40_000), ..Default::default() }));
        assert_eq!((r.has_stats(), r.stats_for(None, 0, 0)), (false, Known::default()));
        r.take(Section::MoreStats(MoreStats { attack_times: one(1500), attack_speed: one(1250), ..Default::default() }));
        let k = r.stats_for(None, 0, 0);
        assert_eq!((k.attack_base, k.attack_bonus, k.attack_speed), (Some(60.), Some(90.), Some(0.25)));
    }
    #[test]
    fn not_known_before_the_first_row_or_without_a_list() {
        let x = game().stats_for(None, 0, 999);
        assert_eq!((x.ability_power, x.haste), (None, None));
        assert_eq!(Replay::default().stats_for(None, 0, 0), Known::default());
    }
    #[test]
    fn stats_that_come_later_count_but_never_replace_the_files_own() {
        let mut said = serde_json::to_value(Stats { ability_power: vec![Steps::new([(0, 7000)])], ..Default::default() }).unwrap();
        let more = serde_json::to_value(MoreStats::default()).unwrap();
        said.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let said = said.to_string();
        let mut r = Replay::default();
        r.put_stats(&said).unwrap();
        assert_eq!(r.stats_for(None, 0, 0).ability_power, Some(7.));
        let mut r = game();
        r.put_stats(&said).unwrap();
        assert_eq!(r.stats_for(None, 0, 1000).ability_power, Some(45.5));
        assert!(r.put_stats("no").is_err());
    }
}
