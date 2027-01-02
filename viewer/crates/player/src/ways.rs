//! How long a way home takes, and how far somebody is on it.
use crate::Replay;
use ovr_format::*;

/// The fast way home takes so long, and the usual one.
const FAST: Ms = 4000;
const USUAL: Ms = 8000;

impl Replay {
    /// How long the way home of `h` that begins at `from` takes if nothing breaks it off. That is known from the beginning on. None: the replay does not say
    /// which one it is, as none made before number 8 does.
    pub fn way_home(&self, h: u8, from: Ms) -> Option<Ms> {
        let fast = self.fast_ways.of.get(usize::from(h))?;
        Some(if fast.binary_search(&from).is_ok() { FAST } else { USUAL })
    }
    /// How far a recall or teleport of `h` is, 0 to 1. In a replay from before they say how long it takes, one that is broken off would have taken 8 seconds.
    pub fn recalled(&self, h: u8, &(from, to, done, teleport): &(Ms, Ms, bool, bool), t: f64) -> f64 {
        let long = (to - from).max(1);
        let old = || if done { long } else { long.max(USUAL) };
        let whole = (!teleport).then_some(h).and_then(|h| self.way_home(h, from)).unwrap_or_else(old);
        ((t - f64::from(from)) / f64::from(whole)).clamp(0., 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_home_goes_by_its_kind_and_not_by_its_end() {
        let mut r = Replay::default();
        let far = |r: &Replay, h, to, done| r.recalled(h, &(1000, to, done, false), 3000.);
        assert_eq!([far(&r, 0, 5000, true), far(&r, 0, 4900, false)], [0.5, 0.25], "one from before");
        r.take(Section::FastWays(FastWays { of: vec![vec![1000], vec![]] }));
        for (h, whole, is) in [(0, 5000, 0.5), (1, 9000, 0.25)] {
            assert_eq!([(whole, true), (3500, false), (4900, false), (3001, true)].map(|(to, done)| far(&r, h, to, done)), [is; 4], "{h}: whole, broken off, or the file ends");
        }
        assert_eq!(r.recalled(0, &(1000, 5000, false, true), 3000.), 0.25, "a teleport has no such kind");
        assert_eq!((r.way_home(0, 1000), r.way_home(0, 1001), r.way_home(7, 1000)), (Some(4000), Some(8000), None));
    }
}
