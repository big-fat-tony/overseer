//! "Work on this": the one thing to work on in this game, set by the player's games before it. Of the mistakes that came back in `MISSES` of the last `LAST`
//! games it takes the lowest step of the ladder (start.rs), and keeps it until it goes well: a new thing every game teaches nothing. This game then only says
//! how it went, up to the time shown. Rule and words are those of the in-game review.
use crate::Replay;
use ovr_format::*;

pub struct Goal {
    /// Its place on the ladder.
    pub step: usize,
    /// What to do, as an order.
    pub name: &'static str,
    /// What to look at or ask in the game.
    pub cue: &'static str,
    /// The notes that went wrong and right, by name; unsure ones do not count.
    bad: &'static [&'static str],
    good: &'static [&'static str],
    /// Reached with at most this many wrong ones; None: with more right than wrong.
    most: Option<usize>,
}

pub const GOALS: [Goal; 10] = [
    Goal { step: 0, name: "Make your ultimate count", cue: "Before you press R: does it hit two of them, or the one who matters?",
        bad: &["Ultimate with little effect", "Ultimate missed"], good: &["Ultimate used well", "Ultimate on a priority target", "Ultimate hit"], most: None },
    Goal { step: 0, name: "Take the free hits", cue: "They can't hit you back right now: hit them once, then step away.",
        bad: &["Free hit missed"], good: &["Free hit taken"], most: None },
    Goal { step: 0, name: "Bounce your Q onto them", cue: "Use Q on a minion when one of them stands right behind it.",
        bad: &["Q bounce missed"], good: &["Q bounce hit", "Q hit two champions"], most: None },
    Goal { step: 0, name: "Go home with your gold", cue: "You can buy your next item and the wave is gone: go home now.",
        bad: &["Stayed with the gold"], good: &["Went home with the gold"], most: None },
    Goal { step: 1, name: "Walk out of their skill shots", cue: "Watch the one whose spell is up, and step sideways as soon as it comes.",
        bad: &["Dodge: could walk out"], good: &["Dodge: dodged"], most: None },
    Goal { step: 1, name: "Don't get caught", cue: "Before each step forward: if they go in now, can you still walk away?",
        bad: &["Caught out"], good: &["Caught, got away"], most: Some(1) },
    Goal { step: 2, name: "Go in when you win the fight", cue: "They used their spells or are low, and you win it: go right away.",
        bad: &["Should have gone in"], good: &["Good moment, you went in"], most: None },
    Goal { step: 2, name: "Back off when you lose the fight", cue: "They are stronger right now: step back before they go in.",
        bad: &["Should have backed off"], good: &["They are stronger here"], most: None },
    Goal { step: 3, name: "Don't start fights a man down", cue: "Look at who is dead before you start one. Somebody is missing: wait.",
        bad: &["Fight a man down", "Fight near their jungler only"], good: &["Fight with only your jungler near"], most: Some(1) },
    Goal { step: 3, name: "Be there for the mid wave", cue: "After lane: see when the next mid wave meets, and be there first.",
        bad: &["Mid wave missed"], good: &[], most: Some(0) },
];

const LAST: usize = 5;
const MISSES: usize = 3;
/// It went well this many times in a row: on to the next one.
const DONE: usize = 2;
/// The last part of the game, in which it says how it went.
const END: Ms = 30_000;

/// [right, wrong]
pub type Count = [usize; 2];
/// Those of each goal in one game.
pub type Tally = [Count; GOALS.len()];

/// Does a note count for this goal? Some(true): it went right.
pub fn part(g: usize, name: &str, mark: Mark) -> Option<bool> {
    match mark {
        Mark::Good => GOALS[g].good.contains(&name).then_some(true),
        Mark::Bad => GOALS[g].bad.contains(&name).then_some(false),
        _ => None,
    }
}
fn count<'a>(g: usize, notes: impl Iterator<Item = &'a Moment>) -> Count {
    notes.filter_map(|m| part(g, &m.name, m.mark)).fold([0; 2], |[good, bad], right| if right { [good + 1, bad] } else { [good, bad + 1] })
}
/// Of a game of which only is known how many good and bad notes of each name there were.
pub fn tally<'a>(notes: impl Iterator<Item = (&'a str, Count)>) -> Tally {
    let mut out = [[0; 2]; GOALS.len()];
    for (name, n) in notes {
        for (g, sum) in out.iter_mut().enumerate() {
            for (i, mark) in [Mark::Good, Mark::Bad].into_iter().enumerate() {
                sum[i] += part(g, name, mark).map_or(0, |_| n[i]);
            }
        }
    }
    out
}

fn missed(g: usize, [good, bad]: Count) -> bool {
    GOALS[g].most.map_or(bad > 0 && bad >= good, |m| bad > m)
}
/// Did this game ask for it at all?
fn came_up(g: usize, [good, bad]: Count) -> bool {
    GOALS[g].most.is_some() || good + bad > 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Set {
    /// Its place in GOALS.
    pub goal: usize,
    /// Missed in this many of the last `of` games.
    pub missed: usize,
    pub of: usize,
}
/// The goal for the game after these (oldest first), for a rank; None: all steps.
pub fn set(past: &[Tally], rank: Option<u8>) -> Option<Set> {
    let of = |n: usize, g: usize| past[n.saturating_sub(LAST)..n].iter().filter(|p| missed(g, p[g])).count();
    let on = |g: usize| rank.is_none_or(|r| GOALS[g].step <= usize::from(r));
    let mut now: Option<usize> = None;
    for n in 1..=past.len() {
        now = now.filter(|&g| {
            let v: Vec<bool> = past[..n].iter().rev().filter(|p| came_up(g, p[g])).take(DONE).map(|p| missed(g, p[g])).collect();
            // (it did not come up for games: it is not what goes wrong now)
            of(n, g) > 0 && (v.len() < DONE || v.contains(&true))
        });
        now = now.or_else(|| (0..GOALS.len()).filter(|&g| on(g) && of(n, g) >= MISSES).min_by_key(|&g| (GOALS[g].step, LAST - of(n, g))));
    }
    now.map(|goal| Set { goal, missed: of(past.len(), goal), of: past.len().min(LAST) })
}

fn times(n: usize) -> String {
    if n == 1 { "once".into() } else { format!("{n} times") }
}
/// "2 right, 1 wrong"
fn counted(g: usize, [good, bad]: Count) -> String {
    match GOALS[g].most {
        Some(_) if bad == 0 => "never went wrong".into(),
        Some(_) => format!("went wrong {}", times(bad)),
        None => format!("{good} right, {bad} wrong"),
    }
}
/// How this game went so far.
fn so_far(g: usize, n: Count) -> (Mark, String) {
    if n == [0; 2] {
        return (Mark::None, "Not in this game so far".into());
    }
    (if missed(g, n) { Mark::Bad } else { Mark::Good }, format!("So far: {}", counted(g, n)))
}
/// How the whole game went.
fn verdict(g: usize, n: Count) -> (Mark, String) {
    if !came_up(g, n) {
        return (Mark::None, "It didn't come up this game".into());
    }
    let count = counted(g, n);
    if missed(g, n) { (Mark::Bad, format!("This game: {count}. Keep working on it.")) } else { (Mark::Good, format!("This game: {count}. You did it.")) }
}
/// The same where there is room for a few words only. `end`: the game is over.
fn brief(g: usize, n: Count, end: bool) -> String {
    match end {
        true if !came_up(g, n) => "did not come up".into(),
        false if n == [0; 2] => "not so far".into(),
        _ => counted(g, n),
    }
}
impl Set {
    /// Where a click goes, of the notes in the list (name, mark, begin): to the first that went wrong, else to the first. None: this game has none.
    pub fn first<'a>(&self, notes: impl Iterator<Item = (&'a str, Mark, Ms)>) -> Option<Ms> {
        notes.filter_map(|(name, mark, t)| part(self.goal, name, mark).map(|right| (right, t))).min().map(|n| n.1)
    }
    /// When it is reached, and why it is the goal.
    pub fn target(&self) -> String {
        let when = match GOALS[self.goal].most {
            None => "right more often than wrong",
            Some(0) => "not once this game",
            Some(_) => "at most once this game",
        };
        format!("Goal: {when}. It went wrong in {} of your last {} games.", self.missed, self.of)
    }
}

impl Replay {
    /// The player's games before the one that is loaded, oldest first.
    pub fn set_before(&mut self, games: Vec<Tally>) {
        self.before = games;
    }
    /// None: somebody else than the file's own player is followed, or nothing comes back.
    pub fn goal(&self, follow: Option<u8>) -> Option<Set> {
        self.spoken_to(follow).filter(|p| !self.not_for(follow) && self.meta().is_some_and(|m| m.pov == Some(*p)))?;
        set(&self.before, self.rank)
    }
    /// How it goes, of the notes that are over at `t`; in the last seconds, how it went.
    /// The last: the same in a few words.
    pub fn goes(&self, follow: Option<u8>, s: &Set, t: Ms) -> (Mark, String, String) {
        let end = self.meta().is_some_and(|m| t + END >= m.end);
        let of = |t: Ms| count(s.goal, self.coach(follow).moments.iter().enumerate().filter(|(i, m)| (end || m.t1 <= t) && !self.is_late(follow, *i)).map(|x| x.1));
        let n = of(t);
        // (there is nothing to wait for, and no click)
        if !end && of(Ms::MAX) == [0; 2] {
            return (Mark::None, "Not in this game".into(), "not in this game".into());
        }
        let (mark, words) = if end { verdict(s.goal, n) } else { so_far(s.goal, n) };
        (mark, words, brief(s.goal, n, end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ULT: usize = 0;
    const CAUGHT: usize = 5;

    fn past(v: &[(usize, Count)]) -> Tally {
        let mut t = [[0; 2]; GOALS.len()];
        v.iter().for_each(|(g, n)| t[*g] = *n);
        t
    }
    fn goal(past: &[Tally], rank: Option<u8>) -> Option<usize> {
        set(past, rank).map(|s| s.goal)
    }

    #[test]
    fn a_mistake_that_comes_back_becomes_the_goal() {
        let bad = past(&[(CAUGHT, [0, 3])]);
        assert_eq!(goal(&[bad; 2], None), None);
        assert_eq!(set(&[bad; 3], None), Some(Set { goal: CAUGHT, missed: 3, of: 3 }));
        assert_eq!(goal(&[past(&[(CAUGHT, [0, 1])]); 5], None), None, "once a game is allowed");
        let both = past(&[(CAUGHT, [0, 5]), (ULT, [1, 2])]);
        assert_eq!(goal(&[both; 3], None), Some(ULT), "the basics first, however often the other");
        assert_eq!(goal(&[bad; 3], Some(0)), None, "not yet at this rank");
        assert_eq!(goal(&[], None), None);
    }
    #[test]
    fn it_stays_until_it_goes_well_twice() {
        let (bad, well) = (past(&[(CAUGHT, [0, 3])]), past(&[]));
        assert_eq!(goal(&[bad, bad, bad, well], None), Some(CAUGHT));
        assert_eq!(goal(&[bad, bad, bad, well, bad], None), Some(CAUGHT));
        // (three of the last five were wrong, so it would come right back: two good games and it leaves the window)
        assert_eq!(goal(&[bad, bad, bad, well, well, well], None), None);
    }
    #[test]
    fn it_stays_while_it_does_not_come_up_and_is_forgotten_after_five_games() {
        let (bad, none) = (past(&[(ULT, [0, 1])]), past(&[]));
        assert_eq!(goal(&[bad, bad, bad, none, none, none, none], None), Some(ULT));
        assert_eq!(goal(&[bad, bad, bad, none, none, none, none, none], None), None);
    }
    #[test]
    fn names_are_counted_for_their_goal() {
        let notes = [("Caught out", [7, 2]), ("Caught, got away", [1, 9]), ("Ultimate missed", [0, 1]), ("Ultimate with little effect", [0, 1]), ("Plan followed", [5, 5])];
        assert_eq!(tally(notes.into_iter()), past(&[(CAUGHT, [1, 2]), (ULT, [0, 2])]), "a name counts with its own mark only");
    }

    /// The form in which the app hands over the games before; its own test holds against the same file.
    #[test]
    fn the_app_hands_over_what_is_read_here() {
        let games: Vec<Vec<(String, usize, usize)>> = serde_json::from_str(include_str!("../contract/before.json")).unwrap();
        let read: Vec<Tally> = games.iter().map(|g| tally(g.iter().map(|(n, good, bad)| (n.as_str(), [*good, *bad])))).collect();
        assert_eq!(read, [past(&[(CAUGHT, [1, 2])]), past(&[])]);
    }

    /// Player 3's own game of ten minutes, after three in which they were caught.
    fn game(rank: Option<u8>) -> Replay {
        let note = |t: Ms, t1: Ms, name: &str, mark| Moment { t, t1, name: name.into(), detail: String::new(), ask: None, mark, tool: String::new() };
        let moments = vec![
            note(10_000, 20_000, "Caught out", Mark::Bad),
            note(30_000, 30_000, "Caught, got away", Mark::Good),
            note(40_000, 40_000, "Caught out", Mark::Unsure),
            note(590_000, 599_000, "Caught out", Mark::Bad),
        ];
        let mut r = Replay::default();
        r.push(&write(&Meta { pov: Some(3), end: 600_000, ..Default::default() }, &Tables::default(), Some(&Coach { moments, ..Default::default() }), None, &[])).unwrap();
        r.for_my_rank(rank.is_some(), rank);
        r.set_before(vec![past(&[(CAUGHT, [0, 3])]); 3]);
        r
    }
    #[test]
    fn it_tells_only_what_is_over() {
        let r = game(None);
        let s = r.goal(None).unwrap();
        let at = |t| r.goes(None, &s, t);
        assert_eq!(at(19_999), (Mark::None, "Not in this game so far".into(), "not so far".into()), "it runs, and how it ends is not told");
        assert_eq!(at(50_000), (Mark::Good, "So far: went wrong once".into(), "went wrong once".into()));
        assert_eq!(at(570_000), (Mark::Bad, "This game: went wrong 2 times. Keep working on it.".into(), "went wrong 2 times".into()));
        assert_eq!(s.target(), "Goal: at most once this game. It went wrong in 3 of your last 3 games.");
    }
    #[test]
    fn a_game_without_such_a_moment_says_so_from_the_start() {
        let r = game(None);
        let s = Set { goal: ULT, ..r.goal(None).unwrap() };
        assert_eq!(r.goes(None, &s, 0), (Mark::None, "Not in this game".into(), "not in this game".into()));
        assert_eq!(r.goes(None, &s, 599_000).2, "did not come up");
    }
    #[test]
    fn it_is_for_the_own_player_and_their_rank() {
        let r = game(None);
        assert!(r.goal(Some(3)).is_some() && r.goal(Some(4)).is_none());
        assert!(game(Some(0)).goal(None).is_none() && game(Some(1)).goal(None).is_some());
        assert!(Replay::default().goal(None).is_none());
    }
    #[test]
    fn the_end_says_how_it_went() {
        assert_eq!(verdict(ULT, [3, 2]), (Mark::Good, "This game: 3 right, 2 wrong. You did it.".into()));
        assert_eq!([verdict(ULT, [2, 2]).0, verdict(ULT, [0, 0]).0], [Mark::Bad, Mark::None]);
        assert_eq!(verdict(CAUGHT, [0, 0]), (Mark::Good, "This game: never went wrong. You did it.".into()));
        assert_eq!(so_far(ULT, [0, 1]), (Mark::Bad, "So far: 0 right, 1 wrong".into()));
        assert_eq!(so_far(CAUGHT, [1, 0]), (Mark::Good, "So far: never went wrong".into()));
    }
    #[test]
    fn a_few_words_say_how_it_goes() {
        assert_eq!([(ULT, [0, 1], false), (ULT, [2, 1], true), (CAUGHT, [1, 0], false)].map(|(g, n, end)| brief(g, n, end)), ["0 right, 1 wrong", "2 right, 1 wrong", "never went wrong"]);
        assert_eq!([(ULT, false), (ULT, true), (CAUGHT, false), (CAUGHT, true)].map(|(g, end)| brief(g, [0; 2], end)), ["not so far", "did not come up", "not so far", "never went wrong"]);
    }
    #[test]
    fn a_click_goes_to_the_first_that_went_wrong_or_nowhere() {
        let s = Set { goal: CAUGHT, missed: 3, of: 3 };
        let notes = [("Ultimate missed", Mark::Bad, 5), ("Caught, got away", Mark::Good, 10), ("Caught out", Mark::Unsure, 15), ("Caught out", Mark::Bad, 30), ("Caught out", Mark::Bad, 20)];
        let first = |n: usize| s.first(notes[..n].iter().copied());
        assert_eq!([first(5), first(3), first(1), first(0)], [Some(20), Some(10), None, None]);
    }
}
