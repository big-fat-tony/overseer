//! Who sees for a team, and how far.
use crate::Replay;
use ovr_format::*;

/// Place, how far, over walls too.
pub type Eye = ([f64; 2], f64, bool);

pub const CHAMPION: f64 = 1350.;
const MINION: f64 = 1200.;
const TURRET: f64 = 1350.;
const WARD: f64 = 900.;
const FARSIGHT: f64 = 500.;

impl Replay {
    /// Everybody and everything that gives `team` sight at `t`. The ranges are the usual ones: they are not in the replay, nor is what a spell or an
    /// item reveals.
    pub fn eyes(&self, t: f64, team: Team) -> Vec<Eye> {
        let own = |player: u8| (player < 5) == (team == Team::Blue);
        let champions = self.champions(t).into_iter().filter(|c| own(c.player) && !c.dead).map(|c| (c.at, CHAMPION, false)).collect::<Vec<_>>();
        let units = self.units(t).filter(|u| u.unit.team == team).filter_map(|u| {
            use UnitKind::*;
            let (range, over) = match u.unit.kind {
                Melee | Caster | Siege | Super => (MINION, false),
                WardTrinket | WardStealth | WardControl => (WARD, false),
                WardFarsight => (FARSIGHT, true),
                _ => return None,
            };
            Some((u.at, range, over))
        });
        // (turrets stand on squares of wall and look over what is around their foot)
        let buildings = self.buildings(t as Ms).filter(|b| b.standing && b.building.team == team).map(|b| (b.building.at.map(f64::from), TURRET, false));
        champions.into_iter().chain(units).chain(buildings).collect()
    }
}
