//! Where the player clicked to walk there (a click that attacks shows nothing): the game's own marker, for who has the file of it, else a ring that closes.
use crate::effects::{seed, SHARED};
use ovr_scene::effects::{Effects, On, Played};
use ovr_scene::name_hash;
use ovr_scene::stage::{Drawn, Shape, Stage};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    /// Milliseconds of the game.
    pub t: f64,
    pub at: [f64; 2],
}
/// By this name a pack has the marker.
pub const WALK: &str = "click#walk";
/// After so many milliseconds nothing of a click is seen any more.
pub const LONG: f64 = 1000.;
/// The same of the ring.
const RING: f64 = 350.;

/// Adds what is seen of these clicks at `t`. Each runs out by itself, however many there are. `file`: of what belongs to no champion.
pub fn clicks(file: Option<&Effects>, all: &[Click], t: f64, ground: &dyn Fn(f32, f32) -> f32, s: &mut Stage) {
    // (a picture can be of a little before the click)
    for (c, age) in all.iter().map(|c| (c, (t - c.t).max(0.))).filter(|x| x.1 < LONG) {
        let what = name_hash(WALK);
        let Some((e, uses)) = file.map(|e| (e, e.of(what, On::Lands))).filter(|x| !x.1.is_empty()) else {
            s.shapes.extend((age < RING).then(|| ring(c, age)));
            continue;
        };
        let [x, z] = c.at.map(|v| v as f32);
        let (at, age) = ([x, ground(x, z), z], (age / 1000.) as f32);
        s.effects.extend(uses.iter().filter(|u| age < e.effects[u.effect as usize].lasts).map(|u| Played {
            file: SHARED.into(),
            effect: u.effect,
            seed: seed(0, c.t, what),
            age,
            over: None,
            from: at,
            at,
            // (it lies the same way wherever the click was)
            ahead: [0., 1.],
            pull: 0.,
            flies: false,
            tied: at,
            strength: 1.,
            mine: true,
            scale: 1.,
            wide: 0.,
            lit: 0.,
            of: None,
            worn: None,
            bone: 0,
            up: 0.,
        }));
    }
}
fn ring(c: &Click, age: f64) -> Drawn {
    let radius = (60. * (1. - age / RING) + 10.) as f32;
    let shape = Shape::Disc { at: c.at.map(|v| v as f32), radius, inner: (1. - 8. / radius).max(0.4), turn: 0., angle: std::f32::consts::PI };
    Drawn { shape, colour: [0.24, 0.86, 0.59, 0.9], glows: false, lit: 0. }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_scene::effects::{Effect, Use};

    fn at(file: Option<&Effects>, t: f64) -> Stage {
        let one = |t| Click { t, at: [100., 200.] };
        let mut s = Stage::default();
        clicks(file, &[one(1000.), one(1200.)], t, &|_, _| 50., &mut s);
        s
    }
    fn file(name: &str) -> Effects {
        let uses = vec![Use { what: name_hash(name), on: On::Lands, effect: 0, start: 0., goes: false, at: [0.; 3] }];
        Effects { uses, effects: vec![Effect { lasts: 0.4, ..Default::default() }], ..Default::default() }
    }
    #[test]
    fn each_click_runs_out_by_itself() {
        let f = file(WALK);
        let ages = |t: f64| at(Some(&f), t).effects.iter().map(|p| (p.age * 1000.).round()).collect::<Vec<_>>();
        assert_eq!(ages(1100.), [100., 0.], "what is to come within the picture begins");
        assert_eq!((ages(1300.), ages(1500.), ages(1700.)), (vec![300., 100.], vec![300.], vec![]));
        let s = at(Some(&f), 1300.);
        assert!(s.shapes.is_empty() && s.effects[0].at == [100., 50., 200.] && s.effects[0].seed != s.effects[1].seed);
    }
    #[test]
    fn without_its_look_a_ring_closes() {
        for f in [None, Some(&file("other"))] {
            let radius = |t: f64| if let Shape::Disc { radius, .. } = at(f, t).shapes[0].shape { radius } else { 0. };
            assert!(radius(1200.) > radius(1300.));
            assert!(at(f, 1600.).shapes.is_empty() && at(f, 1300.).effects.is_empty());
        }
    }
}
