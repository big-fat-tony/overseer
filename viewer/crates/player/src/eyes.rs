//! Who sees for a team, and how far.
use crate::{Replay, UnitNow};
use ovr_format::*;

/// Place, how far, over walls too.
pub type Eye = ([f64; 2], f64, bool);

pub const CHAMPION: f64 = 1350.;
const MINION: f64 = 1200.;
const TURRET: f64 = 1350.;
const WARD: f64 = 900.;
const FARSIGHT: f64 = 500.;
/// So long after a control ward, or the other one, was put down it blinds, and so long the light stays away once the control ward is gone. Counted in 71
/// games by when the enemies in such a ward's light went out of the game's sight: from 1.03 s on, most by 1.35, the last at 1.47. The ground must not get dark
/// before the ward does: it would tell of a control ward nobody has seen. So the latest. The light came back after about as long, counted from few moments.
const BLINDS: Ms = 1500;
/// So near a sweeper puts them out, walls or not, once the same one has been there and swept all of the last `BLINDS`, and until it ends or goes away.
/// Counted in the same way: of the enemies near a ward that was swept from so near for 1.4 s or longer the game hid nine in ten, after 1.2 s eight, after 1 s
/// one in four, and before that hardly any; the light came back almost at once.
const SWEPT: f64 = 600.;

impl Replay {
    /// Everybody and everything that gives `team` sight at `t`. The ranges are the usual ones: they are not in the replay, nor is what a spell or an
    /// item reveals. `sees`: does who stands at the first place, looking so far, see the second? Stealth wards that an enemy control ward sees give no light, nor those
    /// that somebody sweeps for.
    pub fn eyes(&self, t: f64, team: Team, sees: impl Fn(&Eye, [f64; 2]) -> bool) -> Vec<Eye> {
        let own = |player: u8| (player < 5) == (team == Team::Blue);
        let champions = self.champions(t).into_iter().filter(|c| own(c.player) && !c.dead).map(|c| (c.at, CHAMPION, false)).collect::<Vec<_>>();
        let old = |u: &UnitNow| t - f64::from(u.unit.born) >= f64::from(BLINDS);
        // (what stood that long ago: it blinds by now, and still does if it is gone since)
        let before = t - f64::from(BLINDS);
        let control = |u: &UnitNow| before >= 0. && u.unit.kind == UnitKind::WardControl && u.unit.team != team;
        let controls: Vec<Eye> = self.units(before).filter(control).map(|u| (u.at, WARD, false)).collect();
        let swept = self.swept(t, team);
        let near = |u: &UnitNow| swept.iter().any(|way| way.iter().all(|p| (p[0] - u.at[0]).hypot(p[1] - u.at[1]) <= SWEPT));
        let blind = |u: &UnitNow| matches!(u.unit.kind, UnitKind::WardTrinket | UnitKind::WardStealth) && old(u) && (near(u) || controls.iter().any(|c| sees(c, u.at)));
        let units = self.units(t).filter(|u| u.unit.team == team && !blind(u)).filter_map(|u| {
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
    /// The ways of those others who swept for `team`'s wards all of the last `BLINDS`, and still do. In files older than data number 6 nobody does.
    fn swept(&self, t: f64, team: Team) -> Vec<[[f64; 2]; 6]> {
        let Some(name) = self.lasting_names().iter().position(|n| n == SWEEPER) else { return vec![] };
        let foe = |h: u8| (h < 5) != (team == Team::Blue);
        let mut out = vec![];
        for (h, on) in (0u8..).zip(&self.lasting.on).filter(|x| foe(x.0)) {
            if on.iter().any(|e| usize::from(e.name) == name && f64::from(e.t + BLINDS) <= t && t < f64::from(e.t1)) {
                let way = [0., 0.2, 0.4, 0.6, 0.8, 1.].map(|k| self.place_of(h.into(), t - k * f64::from(BLINDS)));
                if way.iter().all(Option::is_some) {
                    out.push(way.map(Option::unwrap));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Is a ward of blue's at (1000, 1000), put down at `born`, an eye at 9 s? Red's `other` was put down at 5 s, `far` to the east.
    fn sees(kind: UnitKind, born: Ms, other: UnitKind, far: i16, gone: Option<Ms>, wall: bool) -> bool {
        sees_with(kind, born, other, 5000, far, gone, wall)
    }
    fn sees_with(kind: UnitKind, born: Ms, other: UnitKind, put: Ms, far: i16, gone: Option<Ms>, wall: bool) -> bool {
        let unit = |id, kind, team, born, x, gone| Unit { id, kind, team, name: None, gone, legs: vec![Leg { t: born, speed: 0, path: vec![[x, 1000]], dash: false }], ..crate::twins::monster(born, &[]) };
        let units = vec![unit(0x4000_0001, kind, Team::Blue, born, 1000, None), unit(0x4000_0002, other, Team::Red, put, 1000 + far, gone)];
        let mut r = Replay::default();
        let meta = Meta { end: 30_000, ..Default::default() };
        r.push(&write(&meta, &Tables::default(), None, None, &[Segment { units, ..Default::default() }])).unwrap();
        let near = |e: &Eye, at: [f64; 2]| !wall && (e.0[0] - at[0]).hypot(e.0[1] - at[1]) <= e.1;
        !r.eyes(9000., Team::Blue, near).is_empty()
    }
    #[test]
    fn a_control_ward_blinds_the_stealth_wards_it_sees() {
        use UnitKind::*;
        assert!(![WardTrinket, WardStealth].iter().any(|k| sees(*k, 0, WardControl, 800, None, false)));
        assert!([WardControl, WardFarsight].iter().all(|k| sees(*k, 0, WardControl, 800, None, false)), "those it does not blind");
        assert!(sees(WardStealth, 0, WardControl, 950, None, false), "too far away");
        assert!(sees(WardStealth, 0, WardControl, 800, None, true), "a wall between them");
        assert!(sees(WardStealth, 0, WardControl, 800, Some(7400), false), "it is gone");
        assert!(!sees(WardStealth, 0, WardControl, 800, Some(7600), false), "only just gone");
        assert!(sees(WardStealth, 0, WardStealth, 800, None, false), "no control ward");
    }
    /// Is blue's stealth ward at (1000, 1000) an eye at 9 s? Player `h` stands `far` to the east of it and swept in this time.
    fn sees_past(h: usize, far: i16, swept: (Ms, Ms)) -> bool {
        sees_beside(h, [[1000 + far, 1000]; 301], swept)
    }
    fn sees_beside(h: usize, way: [[i16; 2]; 301], swept: (Ms, Ms)) -> bool {
        let ward = Unit { kind: UnitKind::WardStealth, team: Team::Blue, legs: vec![Leg { t: 0, speed: 0, path: vec![[1000, 1000]], dash: false }], ..crate::twins::monster(0, &[]) };
        let mut champions = vec![Champion::default(); PLAYERS];
        champions[h].places = Places::new(&way);
        let mut on = vec![vec![]; PLAYERS];
        on[h] = vec![Effect { t: swept.0, t1: swept.1, name: 0, by: None }];
        let mut r = Replay::default();
        let f = write(&Meta { end: 30_000, players: vec![Player::default(); PLAYERS], ..Default::default() }, &Tables::default(), None, None, &[Segment { champions, units: vec![ward], ..Default::default() }]);
        r.push(&with_lasting(f, &Lasting { names: vec![SWEEPER.into()], on })).unwrap();
        r.eyes(9000., Team::Blue, |_, _| false).iter().any(|e| e.1 == WARD)
    }
    #[test]
    fn a_sweeper_puts_out_the_wards_near_it() {
        assert!(!sees_past(7, 500, (5000, 13_000)));
        assert!(!sees_past(7, 500, (3000, 9100)), "it is about to end");
        assert!(sees_past(7, 500, (3000, 8900)), "it is over");
        assert!(sees_past(7, 500, (7600, 16_000)), "it has only just begun");
        assert!(sees_past(7, 700, (5000, 13_000)), "too far away");
        assert!(sees_past(2, 500, (5000, 13_000)), "one of their own");
        // (there all the time but for 8 s to 8.5 s)
        let away = std::array::from_fn(|i| [if (80..85).contains(&i) { 2000 } else { 1500 }, 1000]);
        assert!(sees_beside(7, away, (5000, 13_000)), "it came back only just now");
    }
    #[test]
    fn a_ward_gives_light_until_both_have_stood_for_a_while() {
        let one = |born, put| sees_with(UnitKind::WardStealth, born, UnitKind::WardControl, put, 100, None, false);
        assert_eq!([one(7600, 5000), one(7400, 5000), one(0, 7600), one(0, 7400)], [true, false, true, false]);
    }
}
