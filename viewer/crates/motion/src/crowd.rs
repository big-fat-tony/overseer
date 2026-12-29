//! Many areas on one spot (Talon's twelve blades on their way back) would add up to a white ground on which nobody is seen: together they cover no
//! more of it than `MOST`. Lines, rings and what flies stay as they are.
use ovr_scene::stage::{Drawn, Shape};

/// So much of the ground may all areas on one spot cover together. (One that flashes covers 0.42 of it, two of them 0.66.)
const MOST: f32 = 0.55;
/// A band up to so wide to each side is a line.
const LINE: f32 = 20.;
type At = [f32; 2];

fn long(a: At, b: At) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
fn between(a: At, b: At, k: f32) -> At {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
}
fn is_area(d: &Drawn) -> bool {
    match d.shape {
        Shape::Disc { inner, .. } => inner == 0. && !d.glows,
        Shape::Band { half, .. } => half > LINE && !d.glows,
        Shape::Piece { .. } => !d.glows,
        _ => false,
    }
}
/// Places in it where others may lie as well.
fn spots(s: &Shape) -> Vec<At> {
    match *s {
        Shape::Disc { at, radius, turn, angle, .. } => {
            let on = |r: f32, k: f32| [at[0] + (turn + k * angle).sin() * r * radius, at[1] + (turn + k * angle).cos() * r * radius];
            // (just in front of the point of a cone, not on it)
            [(0.05, 0.), (0.5, -0.75), (0.5, -0.25), (0.5, 0.25), (0.5, 0.75), (0.9, -0.5), (0.9, 0.), (0.9, 0.5)].map(|(r, k)| on(r, k)).into()
        }
        Shape::Band { from, to, .. } => [0.02, 0.25, 0.5, 0.75, 0.98].map(|k| between(from, to, k)).into(),
        Shape::Piece { from, to } => vec![between(between(from[0], to[0], 0.5), between(from[1], to[1], 0.5), 0.5)],
        _ => vec![],
    }
}
fn covers(s: &Shape, p: At) -> bool {
    match *s {
        Shape::Disc { at, radius, turn, angle, .. } => {
            let off = (p[0] - at[0]).atan2(p[1] - at[1]) - turn;
            long(at, p) <= radius && (off.sin().atan2(off.cos()).abs() <= angle || angle >= std::f32::consts::PI - 1e-3)
        }
        Shape::Band { from, to, half } => {
            let l = long(from, to).max(1e-3);
            let (e, d) = ([(to[0] - from[0]) / l, (to[1] - from[1]) / l], [p[0] - from[0], p[1] - from[1]]);
            (0. ..=l).contains(&(d[0] * e[0] + d[1] * e[1])) && (d[0] * e[1] - d[1] * e[0]).abs() <= half
        }
        Shape::Piece { from, to } => {
            // (on the same side of all four edges)
            let round = [from[0], from[1], to[1], to[0]];
            let side = |i: usize| {
                let (a, b) = (round[i], round[(i + 1) % 4]);
                (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
            };
            (0..4).all(|i| side(i) >= 0.) || (0..4).all(|i| side(i) <= 0.)
        }
        _ => false,
    }
}
/// Makes areas fainter where too many lie on each other, each by as much as its worst spot needs.
pub(crate) fn thin(shapes: &mut [Drawn]) {
    let areas: Vec<usize> = (0..shapes.len()).filter(|i| is_area(&shapes[*i])).collect();
    // (how much an area lets through, as a logarithm: those of all on one spot add up)
    let dark = |d: &Drawn| (1. - d.colour[3].clamp(0., 0.99)).ln();
    let most = (1. - MOST).ln();
    let less = |i: &usize| {
        let on = |p: At| areas.iter().map(|j| &shapes[*j]).filter(|d| covers(&d.shape, p)).map(dark).sum::<f32>();
        let worst = spots(&shapes[*i].shape).into_iter().map(on).fold(0., f32::min);
        // (one alone is as it is meant)
        (worst < most && worst < dark(&shapes[*i]) - 1e-3).then(|| (*i, 1. - (dark(&shapes[*i]) * most / worst).exp()))
    };
    let less: Vec<_> = areas.iter().filter_map(less).collect();
    less.into_iter().for_each(|(i, alpha)| shapes[i].colour[3] = alpha);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blade(turn: f32) -> Drawn {
        let to = [turn.sin() * 500., turn.cos() * 500.];
        Drawn { shape: Shape::Band { from: [0.; 2], to, half: 60. }, colour: [1., 1., 1., 0.42], glows: false, lit: 0. }
    }
    fn on(all: &[Drawn], p: At) -> f32 {
        1. - all.iter().filter(|d| covers(&d.shape, p)).map(|d| 1. - d.colour[3]).product::<f32>()
    }
    #[test]
    fn twelve_blades_on_one_spot_do_not_hide_it() {
        let mut all: Vec<_> = (0..12).map(|i| blade(i as f32 * std::f32::consts::PI / 6.)).collect();
        let mid = [0., 10.];
        assert!(on(&all, mid) > 0.9);
        thin(&mut all);
        assert!((0.3..MOST + 0.01).contains(&on(&all, mid)), "{}", on(&all, mid));
    }
    #[test]
    fn one_alone_or_two_apart_stay_as_they_are() {
        let was = vec![blade(0.), Drawn { shape: Shape::Disc { at: [5000.; 2], radius: 300., inner: 0., turn: 0., angle: std::f32::consts::PI }, ..blade(0.) }];
        let mut now = was.clone();
        thin(&mut now);
        assert_eq!(now, was);
    }
    #[test]
    fn lines_do_not_count() {
        let line = Drawn { shape: Shape::Band { from: [0.; 2], to: [0., 500.], half: 5. }, ..blade(0.) };
        let was = vec![line; 12];
        let mut now = was.clone();
        thin(&mut now);
        assert_eq!(now, was);
    }
}
