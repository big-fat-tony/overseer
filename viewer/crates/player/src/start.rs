//! Where to start: the one step of the ladder to look at first in one's own game. The rule and the words are those of the in-game review.
use crate::Replay;
use ovr_format::*;

/// What is new at each rank, and what to do about it, one line.
pub const STEPS: [(&str, &str); 6] = [
    ("Your champion", "Get your last hits, know how your champion trades, and go home when you have the gold."),
    ("Abilities in your lane", "Trade when your support can and theirs just used or missed theirs. Somebody unexpected shows up: leave."),
    ("The matchup and the map", "Know which of the two lanes wins the fight right now, and look at the map before you walk up."),
    ("Waves and both junglers", "Put the wave where their support can do least, and fight when your jungler is near and theirs is not."),
    ("Their jungler's path", "Where did they start, which camps are left, and when can they be bot?"),
    ("Mid and Teleport", "Is their mid still there, and who can teleport in? Look before you push."),
];
/// Fewer than this many bad notes are chance.
const FEW: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    /// Its place in STEPS.
    pub step: usize,
    /// No step went wrong often: this is only what is new at the rank.
    pub newest: bool,
    /// Notes of the whole game on it.
    pub good: usize,
    pub bad: usize,
    /// The first that went wrong, by its place among all notes.
    pub first: Option<usize>,
}

impl Replay {
    /// The lowest step that goes wrong at least as often as right, else the newest one of the user's rank. None: somebody else is followed, or the
    /// rank or the notes' ranks are not known.
    pub fn start_here(&self, follow: Option<u8>) -> Option<Start> {
        let me = self.spoken_to(follow).filter(|p| !self.not_for(follow) && self.meta().is_some_and(|m| m.pov == Some(*p)))?;
        let rank = usize::from(self.own_rank?).min(STEPS.len() - 1);
        let of = &self.ranks().of.iter().find(|r| r.player == me)?.moments;
        let all = &self.coach(follow).moments;
        let tally = |step: usize| {
            // ("Plan followed" and "Plan not followed": a rough rule, and so many that they drown the rest)
            let on = || all.iter().enumerate().filter(move |(i, m)| !self.is_late(follow, *i) && of.get(*i).is_some_and(|s| usize::from(*s) == step) && !m.name.starts_with("Plan "));
            let n = |mark: Mark| on().filter(|(_, m)| m.mark == mark).count();
            let (good, bad) = (n(Mark::Good), n(Mark::Bad));
            Start { step, newest: bad < FEW || bad < good, good, bad, first: on().filter(|(_, m)| m.mark == Mark::Bad).min_by_key(|(_, m)| m.t).map(|(i, _)| i) }
        };
        if all.is_empty() {
            return None;
        }
        Some((0..rank).map(tally).find(|s| !s.newest).unwrap_or_else(|| tally(rank)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Player 3's own game, with these notes: (step, name, mark).
    fn game(notes: &[(u8, &str, Mark)], rank: Option<u8>) -> Replay {
        let note = |(i, (_, name, mark)): (usize, &(u8, &str, Mark))| {
            let t = 1000 * i as Ms;
            Moment { t, t1: t, name: (*name).into(), detail: String::new(), ask: None, mark: *mark, tool: "review".into() }
        };
        let coach = Coach { moments: notes.iter().enumerate().map(note).collect(), ..Default::default() };
        let of = ForRank { player: 3, moments: notes.iter().map(|n| n.0).collect(), ..Default::default() };
        let mut r = Replay::default();
        r.push(&with_ranks(write(&Meta { pov: Some(3), ..Default::default() }, &Tables::default(), Some(&coach), None, &[]), &Ranks { of: vec![of] })).unwrap();
        r.for_my_rank(false, rank);
        r
    }
    fn step(notes: &[(u8, &str, Mark)], rank: u8) -> usize {
        game(notes, Some(rank)).start_here(None).unwrap().step
    }
    const CAUGHT: (u8, &str, Mark) = (1, "Caught out", Mark::Bad);
    const WELL: (u8, &str, Mark) = (1, "Good chance taken", Mark::Good);

    #[test]
    fn the_basics_come_first() {
        assert_eq!(step(&[CAUGHT; 3], 4), 1);
        assert_eq!(step(&[CAUGHT; 2], 4), 4, "two are chance");
        assert_eq!(step(&[[CAUGHT; 3], [(1, "Plan followed", Mark::Good); 3], [(1, "Plan followed", Mark::Good); 3]].concat(), 4), 1);
        assert_eq!(step(&[&[CAUGHT; 3][..], &[WELL; 4]].concat(), 4), 4, "more went right");
        assert_eq!(step(&[CAUGHT; 3], 0), 0, "not yet at this rank");
        assert_eq!([2, 3].map(|n| game(&vec![CAUGHT; n], Some(1)).start_here(None).unwrap().newest), [true, false], "the newest step can go wrong often too");
    }
    #[test]
    fn it_counts_the_whole_game_and_leads_to_the_first_that_went_wrong() {
        let s = game(&[(0, "Free hit missed", Mark::Bad), WELL, CAUGHT, CAUGHT, CAUGHT], Some(2)).start_here(Some(3));
        assert_eq!(s, Some(Start { step: 1, newest: false, good: 1, bad: 3, first: Some(2) }));
    }
    #[test]
    fn only_in_ones_own_game_and_with_a_rank() {
        assert_eq!(game(&[CAUGHT; 3], None).start_here(None), None);
        assert_eq!(game(&[CAUGHT; 3], Some(2)).start_here(Some(4)), None, "somebody else's");
        assert_eq!(game(&[], Some(2)).start_here(None), None, "nothing to go by");
    }
}
