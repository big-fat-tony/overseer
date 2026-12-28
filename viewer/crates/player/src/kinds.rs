//! Going through the coach's notes of one kind, one after the other.
use crate::goal::part;
use ovr_format::{Mark, Ms};

/// "Back" goes this far before the moment that just began, or it would stay at it while the replay plays.
const JUST: f64 = 1500.;

/// Tools with so many small notes that the main list leaves them out.
pub fn noisy(tool: &str) -> bool {
    matches!(tool, "qbounce" | "lasthits")
}
/// Which notes the list shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    /// Empty: all but the noisy ones.
    pub tool: String,
    /// The note's name; empty: all of them.
    pub kind: String,
    /// Those of a goal instead, whatever the tool.
    pub goal: Option<usize>,
}
impl Chosen {
    pub fn shows(&self, tool: &str, name: &str, mark: Mark) -> bool {
        let of = match self.goal {
            Some(g) => part(g, name, mark).is_some(),
            None if self.tool.is_empty() => !noisy(tool),
            None => tool == self.tool,
        };
        of && (self.kind.is_empty() || name == self.kind)
    }
}
/// Every name once with how many there are, the most first; as many: the one that comes first.
pub fn kinds<'a>(names: impl Iterator<Item = &'a str>) -> Vec<(&'a str, usize)> {
    let mut out: Vec<(&str, usize)> = vec![];
    for name in names {
        match out.iter_mut().find(|k| k.0 == name) {
            Some(k) => k.1 += 1,
            None => out.push((name, 1)),
        }
    }
    out.sort_by_key(|k| std::cmp::Reverse(k.1));
    out
}
/// How many of them have begun: 3 is "3 of 28".
pub fn place(starts: &[Ms], t: f64) -> usize {
    starts.iter().filter(|s| f64::from(**s) <= t + 1.).count()
}
/// Where the next one begins, or the one before.
pub fn step(starts: &[Ms], t: f64, on: bool) -> Option<Ms> {
    let all = starts.iter().copied();
    if on {
        all.filter(|s| f64::from(*s) > t + 1.).min()
    } else {
        all.filter(|s| f64::from(*s) < t - JUST).max()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_within_its_tool() {
        let c = |tool: &str, kind: &str| Chosen { tool: tool.into(), kind: kind.into(), goal: None };
        let at = |c: Chosen| [("dodge", "hit"), ("dodge", "missed"), ("trade", "hit"), ("qbounce", "hit")].map(|(t, n)| c.shows(t, n, Mark::Good));
        assert_eq!(at(c("", "")), [true, true, true, false]);
        assert_eq!(at(c("dodge", "")), [true, true, false, false]);
        assert_eq!(at(c("dodge", "hit")), [true, false, false, false]);
        assert_eq!(at(c("", "hit")), [true, false, true, false]);
        assert_eq!(at(c("qbounce", "")), [false, false, false, true]);
    }
    #[test]
    fn those_of_a_goal_come_from_every_tool() {
        let c = Chosen { goal: Some(5), ..Default::default() };
        let at = [("review", "Caught out", Mark::Bad), ("qbounce", "Caught, got away", Mark::Good), ("review", "Caught out", Mark::Unsure), ("review", "Plan followed", Mark::Good)];
        assert_eq!(at.map(|(t, n, m)| c.shows(t, n, m)), [true, true, false, false]);
    }
    #[test]
    fn the_most_come_first() {
        assert_eq!(kinds(["b", "a", "c", "a", "c"].into_iter()), [("a", 2), ("c", 2), ("b", 1)]);
        assert!(kinds([].into_iter()).is_empty());
    }
    #[test]
    fn from_one_to_the_next() {
        let all = [10_000, 20_000, 20_000, 30_000];
        assert_eq!([0., 10_000., 20_000., 30_000.].map(|t| step(&all, t, true)), [Some(10_000), Some(20_000), Some(30_000), None]);
        assert_eq!([0., 9999., 10_000., 20_000., 99_000.].map(|t| place(&all, t)), [0, 1, 1, 3, 4]);
        // a second into the third it goes to the first, later to its own beginning
        assert_eq!([10_000., 21_000., 21_501.].map(|t| step(&all, t, false)), [None, Some(10_000), Some(20_000)]);
        assert_eq!((step(&[], 5., true), place(&[], 5.)), (None, 0));
    }
}
