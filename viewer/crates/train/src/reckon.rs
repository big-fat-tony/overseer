//! What is about to happen to a minion, and whether an attack told now would take the last of it.
use crate::fight::{Fight, Laner, Minion};
use crate::turret::safe;
use crate::{At, ahead, far};

/// What the other side's minions will have left of that one at `at`, going on as they do.
pub fn left_at(f: &Fight, m: &Minion, at: f64) -> f64 {
    let blows = |x: &Minion| {
        let Some(lands) = x.swings.last().filter(|s| s.on == m.id && s.stopped.is_none()).and_then(|s| s.lands) else { return 0. };
        let first = if lands > f.t() { lands } else { lands + x.stats.arm.period };
        if first > at { 0. } else { (((at - first) / x.stats.arm.period).floor() + 1.) * (x.stats.arm.ad + x.stats.share * m.hp) }
    };
    m.hp - f.of(!m.red).map(blows).sum::<f64>()
}
/// So long until the attack of `l` on that minion lands, told now.
fn takes(f: &Fight, l: &Laner, m: &Minion) -> f64 {
    let (arm, away) = (&l.body.arm, far(m.at(f.t()), l.walk.at));
    let walks = (away - l.reach(m.stats.radius)).max(0.) / l.walk.speed * 1000.;
    walks + arm.windup + arm.missile.map_or(0., |v| away / v * 1000.)
}
/// Whether an attack that is told now takes the last of that minion. `wrong`: somebody thinks that it lands so much later than it does.
pub fn falls_to(f: &Fight, l: &Laner, m: &Minion, wrong: f64) -> bool {
    let left = left_at(f, m, f.t() + (takes(f, l, m) + wrong).max(0.));
    m.hp <= l.body.arm.ad || left > 0. && left <= l.body.arm.ad
}
/// It falls to others before an attack that is told now is there.
pub fn lost(f: &Fight, l: &Laner, m: &Minion) -> bool {
    left_at(f, m, f.t() + takes(f, l, m)) <= 0.
}
/// So many ms until one attack of `l` is enough for that minion, if that is soon.
pub fn soon(f: &Fight, l: &Laner, m: &Minion, within: f64) -> Option<f64> {
    const LOOKS: f64 = 250.;
    (0..=(within / LOOKS) as u32).map(|i| f64::from(i) * LOOKS).find(|ms| left_at(f, m, f.t() + ms) <= l.body.arm.ad)
}
/// No turret reaches `l` where it would attack somebody so wide there.
pub fn may(f: &Fight, l: &Laner, (p, wide): (At, f64)) -> bool {
    let reach = l.reach(wide);
    let from = if far(p, l.walk.at) <= reach { l.walk.at } else { ahead(p, l.walk.at, reach) };
    out_of_turrets(f, l.red(), from)
}
/// No turret of the other side reaches somebody there.
pub fn out_of_turrets(f: &Fight, red: bool, at: At) -> bool {
    f.turrets.iter().all(|t| t.red == red || safe(t, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::{FOE, Swing, along, tests::{ashe, put}};
    use ovr_format::UnitKind;
    use ovr_scene::Timings;

    fn lane(foe: f64) -> Fight {
        let foe = Laner::new(FOE, ("Lux", "Lux"), 1, 335., along(foe), &Timings::default());
        Fight::new(ashe(along(-3000.)), Some(foe), Timings::default())
    }
    #[test]
    fn reckons_with_what_its_minions_do() {
        let mut f = lane(500.);
        let mine = put(&mut f, UnitKind::Melee, false, along(0.), 90.);
        put(&mut f, UnitKind::Melee, true, along(100.), 400.);
        let (foe, period) = (f.foe.as_ref().unwrap(), f.minions[1].stats.arm.period);
        let ad = foe.body.arm.ad;
        assert!(ad < 90. && !falls_to(&f, foe, f.minion(mine).unwrap(), 0.) && soon(&f, foe, &f.minions[0], 2000.).is_none());
        let mut blow = Swing::new(mine, 0., &f.minions[1].stats.arm, 0.);
        blow.lands = Some(100.);
        f.minions[1].swings.push(blow);
        let (m, one) = (f.minion(mine).unwrap(), f.minions[1].stats.arm.ad + f.minions[1].stats.share * 90.);
        assert_eq!([50., 200., 200. + period].map(|t| ((90. - left_at(&f, m, t)) / one).round()), [0., 1., 2.]);
        f.minions[0].hp = ad + 5.;
        let foe = f.foe.as_ref().unwrap();
        assert!(falls_to(&f, foe, &f.minions[0], 0.), "the blow takes the rest");
        assert!(!falls_to(&f, foe, &f.minions[0], -1e4), "who thinks it lands at once waits");
        assert_eq!(soon(&f, foe, &f.minions[0], 2000.), Some(250.));
    }
    /// Between the two moments a blow of its side takes what is too much for it alone.
    #[test]
    fn reckons_with_a_flight_only_where_something_flies() {
        let mut f = lane(500.);
        let ad = f.foe.as_ref().unwrap().body.arm.ad;
        let mine = put(&mut f, UnitKind::Melee, false, along(0.), ad + 5.);
        put(&mut f, UnitKind::Melee, true, along(100.), 400.);
        let mut blow = Swing::new(mine, 0., &f.minions[1].stats.arm, 0.);
        blow.lands = Some(f.foe.as_ref().unwrap().body.arm.windup + 100.);
        f.minions[1].swings.push(blow);
        let falls = [Some(1000.), None].map(|missile| {
            f.foe.as_mut().unwrap().body.arm.missile = missile;
            falls_to(&f, f.foe.as_ref().unwrap(), &f.minions[0], 0.)
        });
        assert_eq!(falls, [true, false]);
    }
}
