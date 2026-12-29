//! Until when a spell waits: what the game says of it, and what of that the other team can know.
use crate::more::team_of;
use crate::Replay;
use ovr_format::{Ms, Team};

/// The game's message for a cast comes at most this long before or after it.
const WITH: Ms = 100;
/// A cast shows a moment after it begins.
const NOTICED: Ms = 300;
/// So much before its time a cast speaks against the number (ms), and one in so many casts may.
const EARLY: Ms = 500;
const ONE_IN: usize = 50;
pub(crate) const SLOTS: usize = 6;

/// By time: from when it holds, and when the spell is ready again.
type Line = Vec<(Ms, Ms)>;
/// One spell of one player, as one team knows it.
#[derive(Default)]
struct Side {
    line: Line,
    /// When it was used, and since when they know.
    casts: Vec<(Ms, Ms)>,
    /// The casts that came before their time: something shortens it that is not in the file.
    early: Vec<Ms>,
}
#[derive(Default)]
struct Waits {
    own: Side,
    /// As the other team knows it.
    seen: Side,
}
/// Of all ten, Q W E R D F.
#[derive(Default)]
pub(crate) struct All(Vec<[Waits; SLOTS]>);

fn last(line: &Line, t: Ms) -> Option<(Ms, Ms)> {
    line[..line.partition_point(|x| x.0 <= t)].last().copied()
}
fn at(line: &Line, t: Ms) -> Option<Ms> {
    last(line, t).map(|x| x.1)
}
/// What a cast says of itself only counts where the game sent no message with it: the message knows of resets and of what was given back. `casts`: their
/// times, in order. A message that comes after its cast takes over by itself.
fn told(all: &Line, casts: &[Ms]) -> Line {
    let mut out = Line::new();
    for (i, x) in all.iter().enumerate() {
        let own = casts.binary_search(&x.0).is_ok() && all.get(i + 1).is_none_or(|n| n.0 > x.0);
        if !own || i == 0 || all[i - 1].0 + WITH < x.0 {
            out.push(*x);
        }
    }
    out
}
/// What the other team can know of the waits: only what follows from a cast it saw (`noticed`). A message can come long after its cast, when the effect is over,
/// or change what runs. That there was a cast it did not see plays no part: not even that something is left out for it may show.
/// `seen`: when it sees what happens at this time, if at all.
fn known(all: &Line, noticed: &[Ms], seen: impl Fn(&Ms) -> Option<Ms>) -> Line {
    let mut out = Line::new();
    // (the cast this goes by, whether its wait is still to come, whether what runs is its wait, and until when something runs)
    let (mut cast, mut open, mut its, mut until) = (None, false, false, 0);
    for x in all {
        let last = noticed[..noticed.partition_point(|c| *c <= x.0 + WITH)].last().copied();
        if last != cast {
            (cast, open) = (last, true);
        }
        let with = last.is_some_and(|c| x.0 <= c + WITH);
        if with || x.0 >= until {
            its = with || open;
        }
        if its && x.1 > x.0 {
            open = false;
        }
        until = x.1;
        if let Some(from) = seen(&x.0).filter(|_| its) {
            out.push((from.max(out.last().map_or(0, |o| o.0)), x.1));
        }
    }
    out
}
/// The casts that came before their time. `casts`: (when, which spell): a second press under a name of its own is none.
fn early(line: &Line, casts: &[(Ms, &str)]) -> Vec<Ms> {
    let early = |w: &&[(Ms, &str)]| {
        let before = line[..line.partition_point(|x| x.0 + WITH < w[1].0)].last();
        w[0].1 == w[1].1 && before.is_some_and(|x| x.0 + WITH >= w[0].0 && x.1 > w[1].0 + EARLY)
    };
    casts.windows(2).filter(early).map(|w| w[1].0).collect()
}
/// Whether nobody can tell how long it still takes: used at `cast`, and nothing said how long, at least not yet.
fn silent(line: &Line, cast: Ms, t: Ms) -> bool {
    let line = &line[..line.partition_point(|x| x.0 <= t)];
    // (one of nothing that comes with the cast: the effect is on, and the wait begins after it)
    line.last().is_none_or(|x| x.1 <= t) && !line.iter().rev().take_while(|x| x.0 + WITH >= cast).any(|x| x.1 > x.0 || x.0 > cast + WITH)
}

impl Replay {
    /// Too often it came before its time until now: the number is only about right. `foe`: as far as the other team knows.
    pub(crate) fn doubtful(&self, h: u8, slot: u8, t: Ms, foe: bool) -> bool {
        let Some(w) = self.side(h, slot, foe) else { return false };
        let known = || w.casts.iter().filter(|c| c.1 <= t);
        known().filter(|c| w.early.binary_search(&c.0).is_ok()).count() * ONE_IN > known().count()
    }
    /// Is there anything to say of this spell? Not after a use that nothing was said about, and to the other team not before it saw one.
    pub(crate) fn known_wait(&self, h: u8, slot: u8, t: Ms, foe: bool) -> bool {
        let Some(w) = self.side(h, slot, foe) else { return false };
        let last = w.casts.iter().rev().find(|c| c.1 <= t);
        !last.is_some_and(|c| silent(&w.line, c.0, t)) && (!foe || at(&w.line, t).is_some())
    }
    /// The wait that runs, from when to when, as `team` knows it.
    pub fn waiting(&self, team: Option<Team>, h: u8, slot: u8, t: Ms) -> Option<(Ms, Ms)> {
        let foe = team.is_some_and(|x| x != team_of(h));
        last(&self.side(h, slot, foe)?.line, t).filter(|x| x.1 > t)
    }
    fn side(&self, h: u8, slot: u8, foe: bool) -> Option<&Side> {
        self.waits(h, slot).map(|w| if foe { &w.seen } else { &w.own })
    }
    /// When the spell is ready again; None: it was not used yet.
    pub(crate) fn ready(&self, h: u8, slot: u8, t: Ms) -> Option<Ms> {
        at(&self.waits(h, slot)?.own.line, t)
    }
    /// The same after the last cast the other team saw.
    pub(crate) fn cast_seen(&self, h: u8, slot: u8, t: Ms) -> Option<Ms> {
        at(&self.waits(h, slot)?.seen.line, t)
    }
    fn waits(&self, h: u8, slot: u8) -> Option<&Waits> {
        self.waits.get_or_init(|| self.all_waits()).0.get(usize::from(h))?.get(usize::from(slot))
    }
    fn all_waits(&self) -> All {
        let Some(t) = self.tables() else { return All::default() };
        let mut casts: Vec<[Vec<(Ms, &str)>; SLOTS]> = t.players.iter().map(|_| Default::default()).collect();
        for c in self.parts.values().flat_map(|p| &p.s.casts).filter(|c| !c.stopped) {
            if let Some(v) = casts.get_mut(usize::from(c.by)).and_then(|p| p.get_mut(usize::from(c.slot))) {
                v.push((c.t, &c.spell));
            }
        }
        // (one that lasts is in more than one part)
        for v in casts.iter_mut().flatten() {
            v.sort_unstable();
            v.dedup();
        }
        let of = |(h, p): (usize, &ovr_format::PlayerTable)| {
            std::array::from_fn(|slot| {
                let all: Line = p.cooldowns.iter().filter(|c| usize::from(c.1) == slot).map(|c| (c.0, c.2)).collect();
                let used = &casts[h][slot];
                let seen = |t: &Ms| [*t, *t + NOTICED].into_iter().find(|t| self.in_sight(h as u8, *t));
                let noticed: Vec<_> = used.iter().filter(|c| seen(&c.0).is_some()).copied().collect();
                let times = |v: &[(Ms, &str)]| v.iter().map(|c| c.0).collect::<Vec<_>>();
                let (own, theirs) = (told(&all, &times(used)), told(&all, &times(&noticed)));
                Waits {
                    seen: Side { casts: noticed.iter().map(|c| (c.0, seen(&c.0).unwrap_or(c.0))).collect(), early: early(&theirs, &noticed), line: known(&theirs, &times(&noticed), seen) },
                    own: Side { casts: used.iter().map(|c| (c.0, c.0)).collect(), early: early(&own, used), line: own },
                }
            })
        };
        All(t.players.iter().enumerate().map(of).collect())
    }
    /// Whether the other team saw what a champion cast at `t`.
    pub(crate) fn noticed(&self, h: u8, t: Ms) -> bool {
        self.in_sight(h, t) || self.in_sight(h, t + NOTICED)
    }
}

/// The casts of these rows, for the tests: a row without one says nothing to the other team.
#[cfg(test)]
pub(crate) fn presses(by: u8, rows: &[(Ms, u8, Ms)]) -> Vec<ovr_format::Cast> {
    let press = |r: &(Ms, u8, Ms)| ovr_format::Cast { by, slot: r.1, t: r.0, aim: None, target: None, stopped: false, spell: "x".into(), windup: 0, total: 0, until: None };
    rows.iter().map(press).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_format::*;

    /// Red's 5 presses Q at 10 s and is seen from 14 s on; `seen`: also at the press.
    fn game(cooldowns: Vec<(Ms, u8, Ms)>, seen: bool) -> Replay {
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        champions[5].seen = if seen { vec![(9000, 11_000), (14_000, SEGMENT_MS)] } else { vec![(14_000, SEGMENT_MS)] };
        let players = (0..10).map(|p| PlayerTable { cooldowns: if p == 5 { cooldowns.clone() } else { vec![] }, ..Default::default() }).collect();
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let f = write(&meta, &Tables { players, ..Default::default() }, None, None, &[Segment { champions, casts: presses(5, &[(10_000, 0, 0)]), ..Default::default() }]);
        let mut r = Replay::default();
        r.push(&f).unwrap();
        r
    }
    #[test]
    fn the_message_counts_before_what_the_cast_says() {
        // (the cast's own number stands at the time of the cast)
        for message in [9950, 10_000, 10_050] {
            let mut v = vec![(message, 0, 13_000), (10_000, 0, 20_000)];
            v.sort_by_key(|c| c.0);
            assert_eq!(game(v, true).ready(5, 0, 11_000), Some(13_000), "message at {message}");
        }
    }
    #[test]
    fn without_a_message_the_cast_counts() {
        assert_eq!(game(vec![(2000, 0, 4000), (10_000, 0, 20_000)], true).ready(5, 0, 11_000), Some(20_000));
    }
    #[test]
    fn a_later_message_does_not_tell_of_an_unseen_cast() {
        let v = vec![(10_000, 0, 30_000), (15_000, 0, 25_000)];
        assert_eq!(game(v.clone(), false).cast_seen(5, 0, 16_000), None);
        assert_eq!(game(v, true).cast_seen(5, 0, 16_000), Some(25_000));
    }
    #[test]
    fn an_unseen_second_press_changes_nothing() {
        // jumps out of sight at 10 s and back into it: the message for the way back is seen, the press itself was not
        let all = vec![(10_000, 18_330), (12_942, 18_333)];
        let seen = |t: &Ms| (*t == 10_000 || *t > 12_941).then_some(*t);
        let line = known(&told(&all, &[10_000]), &[10_000], seen);
        assert_eq!(at(&line, 20_000), Some(18_333));
        let press = |more: bool| {
            let mut casts = vec![10_000];
            casts.extend(more.then_some(12_940));
            casts.retain(|c| seen(c).is_some());
            known(&told(&all, &casts), &casts, seen)
        };
        assert_eq!(press(true), press(false));
    }
    #[test]
    fn a_new_wait_without_a_seen_cast_is_not_known() {
        let always = |t: &Ms| Some(*t);
        assert_eq!(known(&vec![(1000, 5000), (9000, 15_000), (10_000, 14_000)], &[1000], always), [(1000, 5000)]);
        assert_eq!(known(&vec![(9000, 15_000)], &[], always), []);
        assert_eq!(known(&vec![(1000, 1000), (9000, 15_000)], &[1000], always), [(1000, 1000), (9000, 15_000)], "it begins when the effect is over");
    }
    #[test]
    fn a_cast_before_its_time_speaks_against_the_number() {
        let line = vec![(1000, 9000), (7000, 15_000), (15_200, 23_200)];
        assert_eq!(early(&line, &[(1000, "q"), (7000, "q"), (15_200, "q")]), [7000]);
        assert!(early(&line, &[(1000, "q"), (7000, "q2"), (15_200, "q")]).is_empty(), "a second press");
    }
    #[test]
    fn how_long_the_whole_wait_is_tells_nothing_unseen() {
        // (something unseen at 13 s that ends at the same time)
        let r = game(vec![(10_000, 0, 20_000), (13_000, 0, 20_000)], true);
        assert_eq!([Team::Blue, Team::Red].map(|x| r.waiting(Some(x), 5, 0, 15_000)), [Some((10_000, 20_000)), Some((13_000, 20_000))]);
        assert_eq!(r.waiting(Some(Team::Blue), 5, 0, 20_000), None, "over");
        assert_eq!(r.above(0, 5, 15_000, false)[0].part, 0.5);
    }
    #[test]
    fn a_number_is_in_doubt_only_once_it_was_wrong() {
        let rows = [(2000, 0, 20_000), (10_000, 0, 28_000)];
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        champions[5].seen = vec![(0, SEGMENT_MS)];
        let players = vec![PlayerTable { cooldowns: rows.to_vec(), ..Default::default() }; 10];
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables { players, ..Default::default() }, None, None, &[Segment { champions, casts: presses(5, &rows), ..Default::default() }])).unwrap();
        assert_eq!([9900, 10_000].map(|t| r.doubtful(5, 0, t, true)), [false, true]);
    }
    #[test]
    fn after_a_use_without_a_word_nothing_is_known() {
        assert!(silent(&vec![(1000, 5000)], 9000, 9500), "the cast says nothing");
        assert!(silent(&vec![(9000, 9000)], 9000, 9500), "the effect is on");
        assert!(!silent(&vec![(9000, 9000), (12_000, 20_000)], 9000, 12_500), "now it waits");
        assert!(!silent(&vec![(9000, 15_000)], 9000, 16_000), "ready again");
        assert!(!silent(&vec![(9000, 15_000), (10_000, 10_000)], 9000, 11_000), "a reset");
    }
    #[test]
    fn what_is_given_back_out_of_sight_is_not_known() {
        assert_eq!(game(vec![(10_000, 0, 30_000), (12_000, 0, 20_000)], true).cast_seen(5, 0, 16_000), Some(30_000));
    }
}
