//! How the numbers over the heads move: up, held back by a steady pull, then gone. The values are the game's own (its floating text), in pixels and
//! seconds; that a picture is 1080 of them high, and that a number gets smaller at its end and not at its start, is by eye. Only the time decides
//! where one is: paused, or after a jump, it stands as it would while playing.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// How large its letters are.
    size: f64,
    /// Where it begins.
    from: [f64; 2],
    /// How fast it goes at first, aside and up, and how much of that it loses each second.
    speed: [f64; 2],
    pull: [f64; 2],
    /// It stands so long, goes for so long, and goes on while it fades.
    waits: f64,
    goes: f64,
    fades: f64,
    /// In the last seconds it shrinks to that part.
    shrinks: (f64, f64),
}
pub const GOLD: Way = Way { size: 20., from: [0., 40.], speed: [0., 300.], pull: [0., 550.], waits: 0., goes: 0.7, fades: 0.25, shrinks: (0., 1.) };
/// What the followed one does to others.
pub const HIT: Way = Way { size: 27., from: [0., 0.], speed: [57.5, 165.], pull: [0., 500.], waits: 0., goes: 0.4, fades: 0.45, shrinks: (0.15, 0.5) };
/// What others do to them, and with everybody's numbers all of them.
pub const TAKEN: Way = Way { size: 19., ..HIT };
pub const CRIT: Way =
    Way { size: 27. * 1.75, from: [25., 10.], speed: [97.5, 200.], pull: [-40., 625.], waits: 0.5, goes: 0.4, fades: 0.45, shrinks: (0.1, 0.35) };
pub const CRIT_TAKEN: Way = Way { size: 19. * 1.75, ..CRIT };

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub aside: f64,
    pub up: f64,
    /// So much further up it will go.
    pub rise: f64,
    pub size: f64,
    /// How strong it is, 0 to 1.
    pub alpha: f64,
}
impl Way {
    /// Milliseconds from its first moment to its last.
    pub const fn long(&self) -> u32 {
        ((self.waits + self.goes + self.fades) * 1000.) as u32
    }
    /// `age`: milliseconds. None: not yet, or no more.
    pub fn at(&self, age: f64) -> Option<Place> {
        let (t, all) = (age / 1000., self.waits + self.goes + self.fades);
        if !(0. ..all).contains(&t) {
            return None;
        }
        let gone = |t: f64, i: usize| self.from[i] + self.speed[i] * t - self.pull[i] * t * t / 2.;
        let (moves, left) = ((t - self.waits).max(0.), all - t);
        let top = (self.speed[1] / self.pull[1]).min(self.goes + self.fades);
        let shrunk = if left < self.shrinks.0 { 1. - left / self.shrinks.0 } else { 0. };
        Some(Place {
            aside: gone(moves, 0),
            up: gone(moves, 1),
            rise: if moves < top { (gone(top, 1) - gone(moves, 1)).max(0.) } else { 0. },
            size: self.size * (1. - shrunk * (1. - self.shrinks.1)),
            alpha: (left / self.fades).min(1.),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gold_jumps_up_and_is_gone_within_a_second() {
        let up = |t| GOLD.at(t).unwrap().up;
        assert_eq!(GOLD.long(), 950);
        assert_eq!((GOLD.at(-1.), GOLD.at(950.)), (None, None));
        assert!(up(0.) == 40. && up(200.) > 85. && up(550.) > 121., "{} {}", up(200.), up(550.));
        assert!(up(900.) < up(550.), "it comes down again a little");
    }
    #[test]
    fn it_says_how_far_it_still_goes_up() {
        for w in [GOLD, HIT, TAKEN, CRIT, CRIT_TAKEN] {
            let all: Vec<Place> = (0..w.long()).step_by(10).filter_map(|t| w.at(t.into())).collect();
            let top = all.iter().map(|p| p.up).fold(f64::MIN, f64::max);
            let first = all[0];
            assert!((first.up + first.rise - top).abs() < 0.5, "{first:?} {top}");
            assert!(all.iter().all(|p| p.rise >= 0. && (0. ..=1.).contains(&p.alpha) && p.size > 0.));
        }
    }
    #[test]
    fn a_critical_hit_stands_a_moment_and_shrinks_at_its_end() {
        let (a, b) = (CRIT.at(0.).unwrap(), CRIT.at(490.).unwrap());
        assert_eq!((a.up, a.aside, a.size), (b.up, b.aside, b.size));
        let end = CRIT.at(f64::from(CRIT.long()) - 1.).unwrap();
        assert!(end.size < a.size * 0.4 && end.alpha < 0.01 && end.aside > a.aside, "{end:?}");
    }
}
