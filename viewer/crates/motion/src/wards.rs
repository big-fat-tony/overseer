//! What lies on the ground around a ward that nobody of the other team sees: thin broken rings.
use ovr_player::format::{Team, Unit, UnitKind};
use ovr_player::Replay;
use ovr_scene::stage::{Drawn, Shape, Stage};

/// Radius, seconds after it was put down, strength: measured in the game's pictures.
const RINGS: [(f32, f64, f32); 3] = [(110., 2., 0.42), (125., 3.5, 0.36), (140., 6., 0.14)];
/// How wide the line is.
const WIDE: f32 = 2.;
const COLOUR: [f32; 3] = [0.8, 0.95, 0.5];
/// Pieces of a ring.
const PIECES: usize = 14;

/// Only these two are hidden from the other team.
pub fn hidden(k: UnitKind) -> bool {
    matches!(k, UnitKind::WardTrinket | UnitKind::WardStealth)
}
/// How solid the body of a unit is: a ward that got hidden shows what is behind it, as in the game's pictures.
pub(crate) fn solid(u: &Unit, t: f64) -> f64 {
    if !hidden(u.kind) || u.gone.is_some_and(|g| f64::from(g) <= t) {
        return 1.;
    }
    // (a second after it was put down)
    1. - 0.55 * ((t - f64::from(u.born) - 1000.) / 200.).clamp(0., 1.)
}
/// The rings of one ward, `age` seconds after it was put down.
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
            around(u.at.map(|v| v as f32), (t - f64::from(u.unit.born)) / 1000., &mut s.shapes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rings_come_one_after_the_other() {
        let radii = |age| {
            let mut out = vec![];
            around([0.; 2], age, &mut out);
            let mut v: Vec<_> = out.iter().map(|d| if let Shape::Disc { radius, .. } = d.shape { radius as i32 } else { 0 }).collect();
            v.dedup();
            v
        };
        assert_eq!([1., 3., 5., 60.].map(radii), [vec![], vec![110], vec![110, 125], vec![110, 125, 140]]);
    }
}
