//! What there is to know about a bottom lane, ten times a second: the same for a recorded game and for a round of the last hit game.
use ovr_train::fight::how_far;

pub type At = [f64; 2];
pub fn far(a: At, b: At) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
/// Between two looks, in ms.
pub const LOOK: u32 = 100;

/// Where somebody is at one look, and how they are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stand {
    pub at: At,
    pub hp: f64,
    pub full: f64,
    pub level: i32,
    /// In the lane and alive, not on the way home.
    pub here: bool,
}
impl Stand {
    pub fn share(&self) -> f64 {
        if self.full > 0. { self.hp / self.full } else { 1. }
    }
}
/// Whom an attack or a spell is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// By its place in [`Trace::laners`].
    Laner(usize),
    /// By its place in [`Trace::minions`].
    Minion(usize),
    Other,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attack {
    pub t: u32,
    pub on: On,
    pub stopped: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cast {
    pub t: u32,
    pub slot: u8,
    /// Where it was aimed.
    pub aim: Option<At>,
    /// It could be cast since then; None: not known.
    pub ready: Option<u32>,
}
/// Somebody of the lane hurt another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    pub t: u32,
    pub by: usize,
    pub to: usize,
    pub much: f64,
}
pub struct Laner {
    pub champion: String,
    pub red: bool,
    /// Else the support.
    pub marksman: bool,
    /// Of their attacks, from edge to edge.
    pub range: f64,
    pub stands: Vec<Stand>,
    pub attacks: Vec<Attack>,
    pub casts: Vec<Cast>,
}
pub struct Minion {
    pub red: bool,
    pub siege: bool,
    /// The look at which it is first there, and where it is from then on until it is gone.
    pub first: usize,
    pub places: Vec<At>,
    pub hps: Vec<f64>,
    pub full: f64,
    /// When it died, and the laner who did it.
    pub died: Option<(u32, Option<usize>)>,
}
impl Minion {
    pub fn at(&self, look: usize) -> Option<At> {
        self.places.get(look.checked_sub(self.first)?).copied()
    }
    pub fn hp(&self, look: usize) -> Option<f64> {
        self.hps.get(look.checked_sub(self.first)?).copied()
    }
}
#[derive(Default)]
pub struct Trace {
    /// The first look is then.
    pub from: u32,
    pub laners: Vec<Laner>,
    pub minions: Vec<Minion>,
    pub blows: Vec<Blow>,
    /// Somebody who does not belong here is near, by look.
    pub guests: Vec<bool>,
}
impl Trace {
    pub fn looks(&self) -> usize {
        self.guests.len()
    }
    pub fn time(&self, look: usize) -> u32 {
        self.from + look as u32 * LOOK
    }
    /// None: before the first or after the last.
    pub fn look(&self, t: u32) -> Option<usize> {
        let i = (t.checked_sub(self.from)? / LOOK) as usize;
        (i < self.looks()).then_some(i)
    }
    /// The two who play against each other, the one looked at first. Every marksman once.
    pub fn pairs(&self) -> Vec<(usize, usize)> {
        let of = |red: bool| self.laners.iter().position(|l| l.red == red && l.marksman);
        match (of(false), of(true)) {
            (Some(a), Some(b)) => vec![(a, b), (b, a)],
            _ => vec![],
        }
    }
    /// The two meet in the lane, and nobody else is there but their supports.
    pub fn meet(&self, (a, b): (usize, usize), look: usize) -> bool {
        let (x, y) = (&self.laners[a].stands[look], &self.laners[b].stands[look]);
        x.here && y.here && !self.guests[look] && far(x.at, y.at) < 2000.
    }
    /// Neither support is near.
    pub fn alone(&self, (a, b): (usize, usize), look: usize) -> bool {
        let me = self.laners[a].stands[look].at;
        let you = self.laners[b].stands[look].at;
        self.laners.iter().filter(|l| !l.marksman).all(|l| !l.stands[look].here || far(l.stands[look].at, me).min(far(l.stands[look].at, you)) > 1700.)
    }
    /// Minions of one side that live, with their places.
    pub fn there(&self, red: bool, look: usize) -> impl Iterator<Item = (usize, At)> + '_ {
        self.minions.iter().enumerate().filter(move |(_, m)| m.red == red).filter_map(move |(i, m)| Some((i, m.at(look)?)))
    }
    /// How far towards the other side's turret a place is, for somebody of that side.
    pub fn ahead(red: bool, at: At) -> f64 {
        if red { -how_far(at) } else { how_far(at) }
    }
}

/// Lanes made up for the tests of what counts them: two marksmen, and who and what is put beside them.
#[cfg(test)]
pub mod tests {
    use super::*;
    use ovr_train::fight::along;

    /// Two marksmen with a reach of 500 for so many looks: blue at `a`, red at `b`, units along the lane by look.
    pub fn lane(looks: usize, a: impl Fn(usize) -> f64, b: impl Fn(usize) -> f64) -> Trace {
        let laner = |red, s: &dyn Fn(usize) -> f64| Laner {
            champion: "Ashe".into(),
            red,
            marksman: true,
            range: 500.,
            stands: (0..looks).map(|i| Stand { at: along(s(i)), hp: 100., full: 100., level: 1, here: true }).collect(),
            attacks: vec![],
            casts: vec![],
        };
        Trace { from: 10_000, laners: vec![laner(false, &a), laner(true, &b)], minions: vec![], blows: vec![], guests: vec![false; looks] }
    }
    /// One that stands there from the first look on and dies, if at all, then and by that one.
    pub fn minion(t: &mut Trace, red: bool, s: f64, hp: f64, died: Option<(u32, Option<usize>)>) -> usize {
        let looks = died.map_or(t.looks(), |d| ((d.0 - t.from) / LOOK) as usize);
        t.minions.push(Minion { red, siege: false, first: 0, places: vec![along(s); looks], hps: vec![hp; looks], full: 100., died });
        t.minions.len() - 1
    }
    pub fn middle(n: &crate::numbers::Numbers, name: &str) -> f64 {
        n.get(name).unwrap_or_else(|| panic!("no {name}")).told().unwrap_or_else(|| panic!("nothing for {name}"))[1]
    }

    #[test]
    fn a_moment_has_its_look() {
        let t = lane(20, |_| 0., |_| 700.);
        assert_eq!([9_999, 10_000, 10_199, 12_000].map(|x| t.look(x)), [None, Some(0), Some(1), None]);
        assert_eq!(t.time(3), 10_300);
    }
    #[test]
    fn they_meet_when_both_are_there_and_nobody_else() {
        let mut t = lane(3, |_| 0., |_| 700.);
        t.guests[1] = true;
        t.laners[1].stands[2].here = false;
        assert_eq!([0, 1, 2].map(|i| t.meet((0, 1), i)), [true, false, false]);
        assert!(!lane(1, |_| -1200., |_| 1200.).meet((0, 1), 0), "too far apart");
    }
    #[test]
    fn a_support_beside_them_is_no_guest_but_they_are_not_alone() {
        let mut t = lane(1, |_| 0., |_| 700.);
        assert!(t.alone((0, 1), 0));
        let at = along(-300.);
        let stands = vec![Stand { at, here: true, ..Default::default() }];
        t.laners.push(Laner { champion: "Leona".into(), red: false, marksman: false, range: 125., stands, attacks: vec![], casts: vec![] });
        assert!(t.meet((0, 1), 0) && !t.alone((0, 1), 0));
        assert_eq!(t.pairs(), [(0, 1), (1, 0)]);
    }
}
