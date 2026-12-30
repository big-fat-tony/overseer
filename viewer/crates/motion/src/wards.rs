//! What lies on the ground around a ward that nobody of the other team sees: thin broken rings.
use ovr_player::format::{Team, Unit, UnitKind};
use ovr_player::Replay;
use ovr_scene::stage::{Drawn, Shape, Stage};

/// Radius, seconds after the ward hid, strength: measured in the game's pictures.
const RINGS: [(f32, f64, f32); 3] = [(83., 0., 0.28), (97., 1., 0.23), (112., 2., 0.09)];
/// How wide the line is.
const WIDE: f32 = 2.;
const COLOUR: [f32; 3] = [0.8, 0.95, 0.5];
/// Pieces of a ring.
const PIECES: usize = 14;

/// Only these two are hidden from the other team.
pub fn hidden(k: UnitKind) -> bool {
    matches!(k, UnitKind::WardTrinket | UnitKind::WardStealth)
}
/// When a ward of a hidden kind hides, in ms after it was put down: so in nearly all of 7,910 wards of 71 games.
fn hides(k: UnitKind) -> f64 {
    if k == UnitKind::WardTrinket { 2000. } else { 1000. }
}
/// How far a ward has hidden at `t`, 0 to 1: it takes half a second. One of another kind, or a destroyed one, does not hide.
pub(crate) fn hid(u: &Unit, t: f64) -> f64 {
    if !hidden(u.kind) || u.gone.is_some_and(|g| f64::from(g) <= t) {
        return 0.;
    }
    ((t - f64::from(u.born) - hides(u.kind)) / 500.).clamp(0., 1.)
}
/// The round golden sign over a hidden ward: how high over the ground, how large; measured in the game's pictures (off by a pixel at most).
pub const SIGN: [f32; 2] = [152., 18.];
/// Whether that sign is over a ward: only the player who put it down has it, from the moment the ward hides.
pub fn signed(u: &Unit, me: Option<u8>, t: f64) -> bool {
    hidden(u.kind) && me.is_some() && u.owner == me && t - f64::from(u.born) >= hides(u.kind)
}
/// How solid the body of a unit is: a ward that got hidden shows what is behind it, as in the game's pictures.
pub(crate) fn solid(u: &Unit, t: f64) -> f64 {
    1. - 0.55 * hid(u, t)
}
/// The rings of one ward, `age` seconds after it hid.
fn around(at: [f32; 2], age: f64, out: &mut Vec<Drawn>) {
    for (n, (radius, from, strong)) in RINGS.into_iter().enumerate() {
        let alpha = ((age - from) / 0.4).clamp(0., 1.) as f32 * strong;
        if alpha <= 0. {
            continue;
        }
        let step = std::f32::consts::TAU / PIECES as f32;
        out.extend((0..PIECES).map(|i| {
            // (pieces of unlike length, and the gaps of one ring not beside those of the next)
            let long = 0.66 + 0.28 * ((i * 5 + n * 3) % 7) as f32 / 6.;
            let turn = (i as f32 + n as f32 * 0.37) * step;
            let shape = Shape::Disc { at, radius, inner: 1. - WIDE / radius, turn, angle: step * 0.5 * long };
            Drawn { shape, colour: [COLOUR[0], COLOUR[1], COLOUR[2], alpha], glows: true, lit: 0. }
        }));
    }
}
/// Around the wards of `team` that are in the picture; None: of both.
pub fn rings(r: &Replay, t: f64, team: Option<Team>, s: &mut Stage) {
    for u in r.units(t).filter(|u| hidden(u.unit.kind) && u.hp != Some(0) && team.is_none_or(|x| x == u.unit.team)) {
        if s.actors.iter().any(|a| a.id == u.unit.id) {
            around(u.at.map(|v| v as f32), (t - f64::from(u.unit.born) - hides(u.unit.kind)) / 1000., &mut s.shapes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ones_own_hidden_ward_has_the_sign() {
        let (hp, strikes, seen) = Default::default();
        let mut u = Unit { id: 9, kind: UnitKind::Other, team: Team::Blue, name: None, owner: Some(3), born: 1000, gone: None, killer: None, legs: vec![], hp, hp_max: Default::default(), strikes, starts: Default::default(), slots: vec![], windups: vec![], walked: 0, seen };
        let mut has = |kind, me, t| {
            u.kind = kind;
            signed(&u, me, t)
        };
        use UnitKind::*;
        assert_eq!([2900., 3000.].map(|t| has(WardTrinket, Some(3), t)), [false, true]);
        assert_eq!([1900., 2000.].map(|t| has(WardStealth, Some(3), t)), [false, true]);
        assert_eq!([(WardTrinket, Some(2)), (WardTrinket, None), (WardControl, Some(3))].map(|(kind, me)| has(kind, me, 9e3)), [false; 3], "a teammate's, nobody's, never hidden");
    }
    #[test]
    fn a_trinket_hides_two_seconds_after_it_was_put_down_and_a_stealth_ward_after_one() {
        let (hp, strikes, seen) = Default::default();
        let mut u = Unit { id: 9, kind: UnitKind::Other, team: Team::Blue, name: None, owner: Some(3), born: 1000, gone: Some(9000), killer: None, legs: vec![], hp, hp_max: Default::default(), strikes, starts: Default::default(), slots: vec![], windups: vec![], walked: 0, seen };
        let mut of = |kind| {
            u.kind = kind;
            [2000., 2250., 3000., 3250., 3500., 9000.].map(|t| hid(&u, t))
        };
        assert_eq!(of(UnitKind::WardTrinket), [0., 0., 0., 0.5, 1., 0.]);
        assert_eq!(of(UnitKind::WardStealth), [0., 0.5, 1., 1., 1., 0.]);
        assert_eq!(of(UnitKind::WardControl), [0.; 6]);
    }
    #[test]
    fn the_rings_come_one_after_the_other() {
        let radii = |age| {
            let mut out = vec![];
            around([0.; 2], age, &mut out);
            let mut v: Vec<_> = out.iter().map(|d| if let Shape::Disc { radius, .. } = d.shape { radius as i32 } else { 0 }).collect();
            v.dedup();
            v
        };
        assert_eq!([0., 0.9, 1.9, 60.].map(radii), [vec![], vec![83], vec![83, 97], vec![83, 97, 112]]);
    }
}
