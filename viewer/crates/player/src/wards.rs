//! How long a ward stands.
use crate::Replay;
use ovr_format::*;

/// How many seconds a ward stands that nobody kills, by the champions' level as it was put down. None: until somebody does. The replay does not say it: a
/// stealth ward's time is in the game's files (its `primaryAbilityResource`), a trinket's is what the wards that ran out stood for, in 72 games.
fn stands(kind: UnitKind, level: f64) -> Option<f64> {
    match kind {
        UnitKind::WardStealth => Some(150.),
        UnitKind::WardTrinket => Some(90. + 30. * (level - 1.) / 17.),
        _ => None,
    }
}
impl Replay {
    /// How much of its time a ward has left, 1 to 0. None: it has no such time, or the levels are not known. Never from when it really goes: that would tell
    /// that somebody will find it.
    pub fn ward_left(&self, u: &Unit, t: f64) -> Option<f64> {
        let (since, all) = self.ward_time(u, t)?;
        Some((1. - since / all).clamp(0., 1.))
    }
    /// How many seconds a ward still has, by the same reckoning.
    pub fn ward_ends(&self, u: &Unit, t: f64) -> Option<f64> {
        self.ward_time(u, t).map(|(since, all)| all - since)
    }
    /// How long it has stood, and how long it will, in seconds.
    fn ward_time(&self, u: &Unit, t: f64) -> Option<(f64, f64)> {
        let levels: Vec<_> = (0..PLAYERS).filter_map(|h| self.level(h, u.born)).collect();
        let level = levels.iter().sum::<i32>() as f64 / levels.len() as f64;
        let all = stands(u.kind, level).filter(|s| s.is_finite())?;
        Some(((t - f64::from(u.born)) / 1000., all))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trinket_stands_longer_with_the_levels_and_a_control_ward_for_good() {
        use UnitKind::*;
        assert_eq!([1., 18.].map(|l| stands(WardTrinket, l)), [Some(90.), Some(120.)]);
        assert_eq!([WardStealth, WardControl, WardFarsight].map(|k| stands(k, 9.)), [Some(150.), None, None]);
    }
}
