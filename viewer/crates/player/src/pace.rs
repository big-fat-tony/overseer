//! When somebody can attack again: the arm goes up, the shot leaves, then they wait. As the replay watcher has it (coach/autospace, `Pace`).
use crate::{ChampionNow, Replay};
use ovr_format::*;

/// From one attack to the next takes so many times as long as the arm needs, where nothing says how many.
const USUAL: f64 = 4.5;
/// What two attacks in a row can be apart, in the same measure: less is a second one for free, more is a break.
const APART: std::ops::Range<f64> = 2. ..12.;
/// An arm that goes up faster than this says nothing, ms.
const ARM: Ms = 50;
/// Nobody waits longer than this for the next one, ms.
const LONGEST: Ms = 4000;

/// Where somebody is between two attacks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    /// The shot has left (or the blow has landed): they wait. Else the arm goes up.
    pub waits: bool,
    /// 0-1: how much of that is over.
    pub share: f64,
}

/// For each player how much longer than its arm each attack took until the next one, smallest first.
#[derive(Default)]
pub(crate) struct Paces([Vec<f64>; PLAYERS]);
impl Paces {
    /// The attacks that begin in this piece of the game. It has those of a few seconds after it too, so none is alone at the border.
    pub(crate) fn add(&mut self, s: &Segment) {
        for (v, c) in self.0.iter_mut().zip(&s.champions) {
            let done: Vec<(Ms, Ms)> = c.attacks.iter().filter_map(|a| Some((a.t, leaves(a)?))).collect();
            let own = done.windows(2).filter(|w| w[0].0 / SEGMENT_MS == s.t0 / SEGMENT_MS && w[0].1 > w[0].0 + ARM);
            v.extend(own.map(|w| f64::from(w[1].0 - w[0].0) / f64::from(w[0].1 - w[0].0)).filter(|r| APART.contains(r)));
            v.sort_by(f64::total_cmp);
        }
    }
    /// The quick ones did not wait; the very quickest had help.
    fn of(&self, h: u8) -> f64 {
        self.0.get(usize::from(h)).and_then(|v| v.get(v.len() / 10)).copied().unwrap_or(USUAL)
    }
}
/// When the shot leaves or the blow lands; None: it never did.
fn leaves(a: &Attack) -> Option<Ms> {
    if a.stopped.is_some() { None } else { a.fired.or(a.hit) }
}

impl Replay {
    /// Where `c` is between two attacks, as the team of `me` can tell: None if they do not see them, or saw nothing of that attack. A reset begins the next
    /// one sooner; nobody knows that before.
    pub fn swing(&self, me: u8, c: &ChampionNow, t: Ms) -> Option<Swing> {
        let ours = (me < 5) == (c.player < 5);
        if (c.dead && !c.risen) || !(ours || c.seen_by_enemy) {
            return None;
        }
        let row = self.part(t)?.s.champions.get(usize::from(c.player))?;
        let begun = &row.attacks[..row.attacks.partition_point(|a| a.t <= t)];
        let a = begun.last().filter(|a| a.stopped.is_none_or(|s| t < s) && t - a.t < LONGEST)?;
        // (one that will be broken off looks like the one before it)
        let left = leaves(a).or_else(|| begun.iter().rev().find_map(|b| Some(a.t + (leaves(b)? - b.t))))?.max(a.t + 1);
        if !ours && !row.seen.iter().any(|s| s.0 <= left && a.t < s.1) {
            return None;
        }
        let part = |from: f64, to: f64| ((f64::from(t) - from) / (to - from)).clamp(0., 1.);
        let (from, gone) = (f64::from(a.t), f64::from(left));
        let again = from + (gone - from) * self.paces.of(c.player);
        match t {
            _ if t < left => Some(Swing { waits: false, share: part(from, gone) }),
            _ if f64::from(t) < again && a.stopped.is_none() => Some(Swing { waits: true, share: part(gone, again) }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALWAYS: (Ms, Ms) = (0, SEGMENT_MS);
    /// 0 and 5 attack at the times given: the shot leaves 200 ms later, but the last one is broken off at `stopped`. 5 is seen by the others for the time of `seen`.
    fn game(times: &[Ms], seen: (Ms, Ms), stopped: Option<Ms>) -> Replay {
        let attack = |&t: &Ms| {
            let stopped = stopped.filter(|_| times.last() == Some(&t));
            Attack { t, target: None, fired: stopped.is_none().then_some(t + 200), hit: None, stopped, slot: None, spell: None }
        };
        let c = || Champion {
            places: Places::new(&vec![[0, 0]; (SEGMENT_MS / PLACE_MS) as usize + 1]),
            attacks: times.iter().map(attack).collect(),
            seen: vec![seen],
            ..Default::default()
        };
        let mut champions = vec![Champion::default(); 10];
        (champions[0], champions[5]) = (c(), c());
        let mut r = Replay::default();
        r.push(&write(&Meta { end: SEGMENT_MS, ..Default::default() }, &Tables::default(), None, None, &[Segment { champions, ..Default::default() }])).unwrap();
        r
    }
    fn at(r: &Replay, h: u8, t: Ms) -> Option<(bool, f64)> {
        let all = r.champions(t.into());
        r.swing(0, all.iter().find(|c| c.player == h)?, t).map(|s| (s.waits, (s.share * 100.).round() / 100.))
    }
    #[test]
    fn it_fills_until_the_shot_leaves_and_again_until_the_next() {
        // (one a second: five times as long as the arm needs)
        let r = game(&[1000, 2000, 3000], ALWAYS, None);
        assert_eq!([900, 1100, 1200, 1600].map(|t| at(&r, 0, t)), [None, Some((false, 0.5)), Some((true, 0.)), Some((true, 0.5))]);
        assert_eq!([2100, 4000].map(|t| at(&r, 0, t)), [Some((false, 0.5)), None]);
    }
    #[test]
    fn a_reset_is_not_known_before() {
        // (one of many: a single one does not say how long they wait)
        let often = |from: Ms| (0..11).map(move |i| from + 600 * i);
        let r = |second: Ms| game(&std::iter::once(1000).chain(often(second)).collect::<Vec<_>>(), ALWAYS, None);
        let (r, reset) = (r(1600), r(1500));
        assert_eq!((at(&r, 0, 1400), at(&reset, 0, 1400)), (Some((true, 0.5)), Some((true, 0.5))));
        assert_eq!(at(&reset, 0, 1600), Some((false, 0.5)));
    }
    #[test]
    fn only_an_attack_their_team_saw() {
        let r = game(&[1000, 2000, 3000], (1300, SEGMENT_MS), None);
        assert_eq!([1100, 1500, 2100].map(|t| at(&r, 5, t)), [None, None, Some((false, 0.5))]);
        assert!(at(&r, 0, 1500).is_some(), "one's own side");
        // gone from sight in the middle of it
        let r = game(&[1000, 2000, 3000], (0, 1300), None);
        assert_eq!([1100, 1500].map(|t| at(&r, 5, t).is_some()), [true, false]);
    }
    #[test]
    fn nothing_is_left_of_one_that_was_broken_off() {
        let r = game(&[1000, 3000], ALWAYS, Some(3100));
        assert_eq!([3050, 3150].map(|t| at(&r, 0, t)), [Some((false, 0.25)), None]);
    }
}
