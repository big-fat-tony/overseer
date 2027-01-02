//! The plain ground of a spell is there for whoever has no look of it. While the game's own look shows that ground, it gives way: for each area at each
//! moment by itself, so that nothing dangerous is ever without either. What is taken away says nothing that the look beside it does not say already.
use crate::far;
use crate::spells::Ground;
use ovr_scene::effects::{Effects, Played};
use ovr_scene::stage::{Area, Shape, Stage};
use std::f64::consts::PI;

/// A look belongs to an area if it is at most so far beside it: a beam begins at the hand, not in the middle of who casts.
const BESIDE: f64 = 100.;
/// So much of an area a look has to cover for the first to begin to fade, and to be gone.
const COVERS: [f64; 2] = [0.12, 0.25];
/// The same of something that flies, in half widths of its way.
const FILLS: [f64; 2] = [0.2, 0.4];
/// Around the one who cast it the plain ground only says how far it reaches: what hurts is what goes round them or flies from them, as Ahri's W. There it is
/// enough to see that, so many units large.
const ROUND: [f64; 2] = [20., 45.];
/// So far off the middle of an area is still in it.
const MIDDLE: f64 = 60.;

/// Something of the game's look of a spell: whose, where, how far around it something can be seen, whether it flies, and how much of it is lost in the dark.
struct Look {
    of: (u8, u8),
    at: [f64; 2],
    reach: f64,
    flies: bool,
    lit: f32,
}
fn between([from, to]: [f64; 2], x: f64) -> f32 {
    ((x - from) / (to - from)).clamp(0., 1.) as f32
}
/// Square units.
fn size(s: &Shape) -> f64 {
    match *s {
        Shape::Disc { radius, angle, .. } => f64::from(radius).powi(2) * f64::from(angle),
        Shape::Band { from, to, half } => 2. * f64::from(half) * f64::from((to[0] - from[0]).hypot(to[1] - from[1])),
        _ => f64::MAX,
    }
}
/// How much of the area is left, 0-1, for a piece of it that loses `lit` in the dark. `around`: it is the ground around who cast it.
fn left(a: &Area, around: bool, looks: &[Look], lit: f32) -> f32 {
    let beside = |l: &&Look| a.whole.iter().filter_map(Ground::of).any(|g| g.outside(l.at) <= BESIDE);
    // (one that is lost in the dark sooner than the plain ground stands for nothing)
    let there = looks.iter().filter(|l| l.of == a.of && l.lit <= lit + 0.01).filter(beside);
    if a.flies {
        let half = a.whole.iter().map(|s| if let Shape::Band { half, .. } = *s { f64::from(half) } else { f64::MAX }).fold(1., f64::max);
        return 1. - between(FILLS, there.filter(|l| l.flies).map(|l| l.reach).fold(0., f64::max) / half);
    }
    if around {
        return 1. - between(ROUND, there.map(|l| l.reach).fold(0., f64::max));
    }
    let all: f64 = a.whole.iter().map(size).sum();
    1. - between(COVERS, there.map(|l| PI * l.reach.powi(2)).sum::<f64>() / all.max(1.))
}
/// Takes away the plain areas that the looks in the picture show.
pub fn instead<'a>(file: &dyn Fn(&str) -> Option<&'a Effects>, s: &mut Stage) {
    if s.areas.is_empty() {
        return;
    }
    let look = |p: &Played| {
        let of = p.of.filter(|of| s.areas.iter().any(|a| a.of == *of))?;
        let e = file(&p.file)?;
        let x = e.effects.get(p.effect as usize).filter(|x| !x.faint)?;
        let reach = f64::from(x.seen(&e.meshes, p.seed, p.age, p.over, p.flies) * p.scale * p.strength.min(1.));
        (reach > 0.).then(|| Look { of, at: [p.at[0], p.at[2]].map(f64::from), reach, flies: p.flies && p.over.is_none(), lit: p.lit })
    };
    let looks: Vec<Look> = s.effects.iter().filter_map(look).collect();
    if looks.is_empty() {
        return;
    }
    let around = |a: &Area| {
        let middle = s.actors.iter().find(|b| b.id == u32::from(a.of.0)).map(|b| b.at.map(f64::from));
        middle.is_some_and(|m| matches!(a.whole[..], [Shape::Disc { at, angle, .. }] if angle >= std::f32::consts::PI && far(at.map(f64::from), m) <= MIDDLE))
    };
    let areas: Vec<(bool, &Area)> = s.areas.iter().map(|a| (around(a), a)).collect();
    s.shapes.retain_mut(|d| {
        // (a piece can belong to two areas on the same spot: it stays for the one that needs it more)
        let k = areas.iter().filter(|a| a.1.drawn.contains(&d.shape)).map(|a| left(a.1, a.0, &looks, d.lit)).reduce(f32::max);
        d.colour[3] *= k.filter(|_| !d.glows).unwrap_or(1.);
        d.colour[3] > 0.004
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_scene::effects::{Effect, Emitter, Value};
    use ovr_scene::stage::Drawn;

    /// Looks of a sprite `wide` to each side that fades out over 1 s: 0 one that is seen well, 1 one that is easily missed.
    fn looks(wide: f32) -> Effects {
        let fades = Value { times: vec![0., 1.], numbers: vec![1., 1., 1., 1., 1., 1., 1., 0.], chance: vec![] };
        let e = Emitter {
            lasts: 1.,
            burst: true,
            life: Value::still(&[1.]),
            size: Value::still(&[wide; 3]),
            shows: [1., 0.9, 0.7, 0.5, 0.3, 0.1],
            fades,
            ..Default::default()
        };
        let one = |faint| Effect { emitters: vec![e.clone()], lasts: 1., fades: 0., faint };
        Effects { effects: vec![one(false), one(true)], ..Default::default() }
    }
    fn played() -> Played {
        let at = [0., 0., 0.];
        Played {
            file: "x".into(),
            effect: 0,
            seed: 1,
            age: 0.2,
            over: None,
            from: at,
            at,
            ahead: [0., 1.],
            pull: 0.,
            flies: false,
            tied: at,
            strength: 1.,
            mine: false,
            scale: 1.,
            wide: 0.,
            lit: 0.,
            of: Some((0, 0)),
            worn: None,
            bone: 0,
            up: 0.,
        }
    }
    fn round(radius: f32) -> Shape {
        Shape::Disc { at: [0.; 2], radius, inner: 0., turn: 0., angle: std::f32::consts::PI }
    }
    /// A round area of the first spell of champion 0, 300 units, and what else is in the picture.
    fn picture(look: Option<Played>) -> Stage {
        let drawn = Drawn { shape: round(300.), colour: [1., 1., 1., 0.4], glows: false, lit: 0. };
        let area = Area { of: (0, 0), whole: vec![round(300.)], flies: false, drawn: vec![round(300.)] };
        Stage { shapes: vec![drawn], areas: vec![area], effects: look.into_iter().collect(), ..Default::default() }
    }
    fn after(mut s: Stage, e: Option<&Effects>) -> f32 {
        instead(&|_| e, &mut s);
        s.shapes.first().map_or(0., |d| d.colour[3])
    }
    #[test]
    fn a_plain_area_goes_only_while_its_look_shows_it() {
        let (large, small) = (looks(250.), looks(60.));
        let at = |p: Played| after(picture(Some(p)), Some(&large));
        assert_eq!(at(played()), 0., "the look is there");
        assert_eq!(after(picture(None), Some(&large)), 0.4, "no look");
        assert_eq!(after(picture(Some(played())), None), 0.4, "its file did not come");
        assert_eq!(after(picture(Some(played())), Some(&small)), 0.4, "a small thing in a large area");
        assert_eq!(at(Played { effect: 1, ..played() }), 0.4, "one that is easily missed");
        assert_eq!(at(Played { age: 1.1, ..played() }), 0.4, "one that is over");
        assert!((0.01..0.39).contains(&at(Played { age: 0.85, ..played() })), "it comes back as the look fades");
        assert_eq!(at(Played { of: Some((0, 1)), ..played() }), 0.4, "another spell");
        assert_eq!(at(Played { of: Some((5, 0)), ..played() }), 0.4, "somebody else's");
        assert_eq!(at(Played { of: None, ..played() }), 0.4, "a flash on somebody");
        assert_eq!(at(Played { at: [900., 0., 0.], ..played() }), 0.4, "the same spell elsewhere");
        assert_eq!(at(Played { lit: 1., ..played() }), 0.4, "a look that ends at the light, and an area that does not");
    }
    #[test]
    fn what_goes_round_its_caster_stands_for_the_ground_around_them() {
        let small = looks(60.);
        let around = |p: Played| {
            let mut s = picture(Some(p));
            s.actors.push(ovr_scene::stage::Actor { id: 0, ..Default::default() });
            after(s, Some(&small))
        };
        assert_eq!((around(played()), around(Played { at: [200., 0., 0.], flies: true, ..played() })), (0., 0.), "on them, or flying from them");
        assert_eq!((around(Played { age: 1.1, ..played() }), around(Played { at: [900., 0., 0.], ..played() })), (0.4, 0.4), "over, or elsewhere");
    }
    #[test]
    fn a_way_goes_while_the_shot_flies_along_it() {
        let whole = Shape::Band { from: [0.; 2], to: [0., 1000.], half: 60. };
        let edge = Shape::Band { from: [60., 0.], to: [60., 1000.], half: 5. };
        let ring = round(65.);
        let of = |p: Played| {
            let area = Area { of: (0, 0), whole: vec![whole.clone()], flies: true, drawn: vec![edge.clone()] };
            let shapes = [&edge, &ring].map(|s| Drawn { shape: s.clone(), colour: [1., 1., 1., 0.4], glows: false, lit: 0. }).into();
            let mut s = Stage { shapes, areas: vec![area], effects: vec![p], ..Default::default() };
            instead(&|_| Some(&*Box::leak(Box::new(looks(50.)))), &mut s);
            s.shapes.len()
        };
        let shot = Played { at: [0., 0., 500.], flies: true, ..played() };
        assert_eq!(of(shot.clone()), 1, "the edge is gone, the ring that belongs to no area is not");
        assert_eq!(of(Played { flies: false, ..shot.clone() }), 2, "a flash is no shot");
        assert_eq!(of(Played { over: Some(0.1), ..shot }), 2, "it has arrived");
    }
    #[test]
    fn what_two_areas_share_stays_for_the_one_without_a_look() {
        let mut s = picture(Some(played()));
        let other = Area { of: (0, 1), ..s.areas[0].clone() };
        s.areas.push(other);
        assert_eq!(after(s, Some(&looks(250.))), 0.4);
    }
}
