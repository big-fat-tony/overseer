//! Only the coach's words that help at one's rank: the file says of each from which rank on. While no rank is set, all of them.
use crate::Replay;
use ovr_format::*;

/// The number in the file of a rank as the League client names it: "GOLD". None: unranked, or not one of them.
pub fn rank_of(tier: &str) -> Option<u8> {
    const TIERS: [&[&str]; 6] = [&["iron", "bronze", "silver"], &["gold"], &["platinum"], &["emerald", "diamond"], &["master"], &["grandmaster", "challenger"]];
    TIERS.iter().position(|t| t.contains(&tier.to_lowercase().as_str())).map(|i| i as u8)
}

/// See [`Replay::heard`].
pub type Heard = (Option<u8>, Option<u8>, Option<&'static str>, Option<crate::notes::Asked>);

impl Replay {
    /// None: everything.
    pub fn only_for(&mut self, rank: Option<u8>) {
        self.rank = rank;
    }
    /// The switch, and the rank that is known. While it is not, all of them stand, and `all_because` says so.
    pub fn for_my_rank(&mut self, on: bool, rank: Option<u8>) {
        self.only_for(rank.filter(|_| on));
        self.own_rank = rank;
        self.rank_unknown = on && rank.is_none();
    }
    /// Only the words for one's rank were asked for, and still all of them stand: why.
    pub fn all_because(&self, follow: Option<u8>) -> Option<&'static str> {
        let to = self.spoken_to(follow).filter(|_| self.rank.is_some() || self.rank_unknown)?;
        if self.ranks.of.iter().any(|r| r.player == to) {
            return self.rank_unknown.then_some("Your rank is not known, so all advice is shown. You can choose it under Overlays.");
        }
        // (which rank a word is for comes last in the file)
        self.finish().is_ok().then_some("This game does not say which rank its advice is for, so all of it is shown.")
    }
    /// All the notes of this game are for higher ranks: the list is empty, and this says why.
    pub fn no_notes(&self, follow: Option<u8>) -> Option<&'static str> {
        let n = self.coach(follow).moments.len();
        let there: Vec<usize> = (0..n).filter(|i| !self.is_late(follow, *i)).collect();
        let none = self.ranked(follow).is_some() && !there.is_empty() && !there.iter().any(|i| self.hears(follow, *i));
        none.then_some("No notes for your rank in this game.")
    }
    /// Which words are for which rank, as the file says it
    pub fn ranks(&self) -> &Ranks {
        &self.ranks
    }
    /// Does the file say which rank a word is for?
    pub fn has_ranks(&self) -> bool {
        !self.ranks.of.is_empty()
    }
    /// The rank that is set and what the file says of these words; None: all of them stand.
    fn ranked(&self, follow: Option<u8>) -> Option<(u8, &ForRank)> {
        let to = self.spoken_to(follow)?;
        Some((self.rank?, self.ranks.of.iter().find(|r| r.player == to)?))
    }
    /// The words differ only with this: whose they are, the rank they are for, why it is all of them, and what is known of which notes hold.
    pub fn heard(&self, follow: Option<u8>) -> Heard {
        (self.spoken_to(follow), self.ranked(follow).map(|r| r.0), self.all_because(follow), self.late_for())
    }
    pub(crate) fn plan(&self, follow: Option<u8>) -> &[Advice] {
        self.ranked(follow).and_then(|(rank, r)| r.plan(rank)).unwrap_or(&self.coach(follow).plan)
    }
    /// Is this moment of the list for the rank that is set? One on a skill shot nobody knew of in time is for nobody.
    pub fn hears(&self, follow: Option<u8>, moment: usize) -> bool {
        !self.is_late(follow, moment) && self.ranked(follow).is_none_or(|(rank, r)| r.moments.get(moment).is_none_or(|m| *m <= rank))
    }
    pub(crate) fn for_them(&self, follow: Option<u8>, draw: usize) -> bool {
        self.ranked(follow).is_none_or(|(rank, r)| r.draws.get(draw).is_none_or(|m| *m <= rank))
    }
    /// Where the box "What to do now" has nothing for this role at the rank that is set: when its first line comes. There may still be notes.
    pub fn still_to_come(&self, follow: Option<u8>) -> Option<String> {
        let (rank, r) = self.ranked(follow)?;
        let first = RANKS.get(usize::from(r.first)).filter(|_| rank < r.first)?;
        Some(format!("\u{201c}What to do now\u{201d} for {} starts at {first}.", r.role))
    }
}

/// The user's rank: the one chosen by hand, else the one the page says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Own {
    page: Option<u8>,
    hand: Option<u8>,
}
impl Own {
    /// `kept`: `hand` in words, as it was kept.
    pub fn kept(kept: &str) -> Own {
        Own { page: None, hand: kept.parse().ok().filter(|r| usize::from(*r) < RANKS.len()) }
    }
    /// None: it says nothing, and what it said before still holds.
    pub fn page_says(&mut self, rank: Option<u8>) {
        self.page = rank.or(self.page);
    }
    /// None: by the page again.
    pub fn choose(&mut self, rank: Option<u8>) {
        self.hand = rank;
    }
    pub fn rank(&self) -> Option<u8> {
        self.hand.or(self.page)
    }
    pub fn hand(&self) -> Option<u8> {
        self.hand
    }
    /// The choice to go by the page, with what it says.
    pub fn from_page(&self) -> String {
        format!("From Overseer: {}", self.page.and_then(|r| RANKS.get(usize::from(r))).unwrap_or(&"not known"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rank_chosen_by_hand_wins() {
        let mut r = Own::kept("");
        assert_eq!((r.rank(), r.from_page().as_str()), (None, "From Overseer: not known"));
        r.page_says(Some(1));
        assert_eq!((r.rank(), r.from_page().as_str()), (Some(1), "From Overseer: Gold"));
        r.choose(Some(3));
        r.page_says(Some(2));
        r.page_says(None);
        assert_eq!((r.rank(), r.hand()), (Some(3), Some(3)));
        // the same after a reload
        let mut again = Own::kept("3");
        again.page_says(Some(2));
        assert_eq!(again, r);
        r.choose(None);
        assert_eq!((r.rank(), r.hand()), (Some(2), None));
        assert_eq!(Own::kept("9").rank(), None);
    }

    #[test]
    fn only_what_is_for_the_rank() {
        let say = |now: &str| Advice { t: 10, t1: 20, now: now.into(), why: String::new(), next: None, mark: Mark::None, did: None };
        let note = |t1| Moment { t: 0, t1, name: "n".into(), detail: String::new(), ask: None, mark: Mark::None, tool: "review".into() };
        let draw = Draw { t: 10, t1: 20, shape: Shape::Say, tone: Tone::Go, text: "x".into() };
        let c = Coach { plan: vec![say("Step back")], moments: vec![note(5), note(6)], draws: vec![draw] };
        let ranks = Ranks {
            of: vec![ForRank { player: 3, role: "top".into(), first: 1, plans: vec![vec![], vec![say("Trade")]], moments: vec![0, 2], draws: vec![2] }],
        };
        let mut r = Replay::default();
        r.push(&with_ranks(write(&Meta { end: 1000, pov: Some(3), ..Default::default() }, &Tables::default(), Some(&c), None, &[]), &ranks)).unwrap();
        assert!(r.has_ranks());
        let mut at = |rank| {
            r.only_for(rank);
            let notes = r.note_at(None, 9, None, |_| true);
            (r.advice(None, 15).map(|a| a.now.clone()), notes, r.notes_in_order(None).len(), r.draws(None, 15).count(), r.still_to_come(None))
        };
        assert_eq!(at(None), (Some("Step back".into()), Some(1), 2, 1, None));
        assert_eq!(at(Some(0)), (None, Some(0), 1, 0, Some("\u{201c}What to do now\u{201d} for top starts at Gold.".into())));
        assert_eq!(at(Some(1)), (Some("Trade".into()), Some(0), 1, 0, None), "the next line in its place");
        assert_eq!(at(Some(2)), at(Some(5)));
        assert_eq!(at(Some(2)), (Some("Step back".into()), Some(1), 2, 1, None));
    }
    #[test]
    fn an_unknown_rank_and_an_older_file_hide_nothing_and_say_so() {
        let note = |t1| Moment { t: 0, t1, name: "n".into(), detail: String::new(), ask: None, mark: Mark::None, tool: "review".into() };
        let say = Advice { t: 0, t1: 9, now: "Trade".into(), why: String::new(), next: None, mark: Mark::None, did: None };
        let c = Coach { plan: vec![say], moments: vec![note(5), note(6)], draws: vec![] };
        let old = write(&Meta { pov: Some(3), ..Default::default() }, &Tables::default(), Some(&c), None, &[]);
        let ranks = Ranks { of: vec![ForRank { player: 3, role: "top".into(), first: 1, plans: vec![vec![]], moments: vec![1, 1], draws: vec![] }] };
        let new = with_ranks(old.clone(), &ranks);
        let at = |file: &[u8], on, rank| {
            let mut r = Replay::default();
            r.push(file).unwrap();
            r.for_my_rank(on, rank);
            (r.notes_in_order(None).len(), r.advice(None, 1).is_some(), r.all_because(None).map(|w| w.split(',').next().unwrap()))
        };
        for file in [&old, &new] {
            assert_eq!([at(file, false, None), at(file, false, Some(0))], [(2, true, None); 2], "off: as if there were no switch");
        }
        assert_eq!(at(&new, true, None), (2, true, Some("Your rank is not known")));
        assert_eq!(at(&new, true, Some(0)), (0, false, None));
        let none = [(false, Some(0)), (true, None), (true, Some(0)), (true, Some(1))].map(|(on, rank)| {
            let mut r = Replay::default();
            r.push(&new).unwrap();
            r.for_my_rank(on, rank);
            r.no_notes(None).is_some()
        });
        assert_eq!(none, [false, false, true, false], "an empty list says why");
        assert_eq!([at(&old, true, None), at(&old, true, Some(0))], [(2, true, Some("This game does not say which rank its advice is for")); 2]);
    }
    #[test]
    fn as_the_client_names_them() {
        assert_eq!(["IRON", "Silver", "GOLD", "EMERALD", "DIAMOND", "MASTER", "CHALLENGER"].map(rank_of), [0, 0, 1, 3, 3, 4, 5].map(Some));
        assert_eq!(["", "NONE", "UNRANKED"].map(rank_of), [None; 3]);
    }
    /// What somebody of this rank has of one invented moment: the line in the box, how many of the notes and of the drawings. The file has one of each for
    /// every rank, the note and drawing number i from rank i on; whoever is below Emerald has a plan of their own.
    fn told(rank: u8) -> (Option<String>, usize, usize) {
        let say = |now: String| Advice { t: 0, t1: 9000, now, why: String::new(), next: None, mark: Mark::None, did: None };
        let note = |t1| Moment { t: 0, t1, name: "n".into(), detail: String::new(), ask: None, mark: Mark::None, tool: "review".into() };
        let draw = || Draw { t: 0, t1: 9000, shape: Shape::Say, tone: Tone::Go, text: "x".into() };
        let coach = Coach { plan: vec![say("whole".into())], moments: (1..=6).map(note).collect(), draws: (0..6).map(|_| draw()).collect() };
        let of = ForRank {
            player: 3,
            role: "top".into(),
            first: 0,
            plans: (0..3).map(|i| vec![say(format!("plan {i}"))]).collect(),
            moments: (0..6).collect(),
            draws: (0..6).collect(),
        };
        let meta = Meta { end: 10_000, pov: Some(3), ..Default::default() };
        let mut r = Replay::default();
        r.push(&with_ranks(write(&meta, &Tables::default(), Some(&coach), None, &[]), &Ranks { of: vec![of] })).unwrap();
        r.for_my_rank(true, Some(rank));
        (r.advice(None, 5000).map(|a| a.now.clone()), r.notes_in_order(None).len(), r.draws(None, 5000).count())
    }
    fn is(plan: &str, n: usize) -> (Option<String>, usize, usize) {
        (Some(plan.into()), n, n)
    }
    #[test]
    fn iron_to_silver_hear_the_basics() {
        assert_eq!(told(0), is("plan 0", 1));
    }
    #[test]
    fn gold_hears_one_thing_more() {
        assert_eq!(told(1), is("plan 1", 2));
    }
    #[test]
    fn platinum_hears_two_things_more() {
        assert_eq!(told(2), is("plan 2", 3));
    }
    #[test]
    fn emerald_and_diamond_have_the_whole_plan() {
        assert_eq!(told(3), is("whole", 4));
    }
    #[test]
    fn master_has_all_but_the_last() {
        assert_eq!(told(4), is("whole", 5));
    }
    #[test]
    fn grandmaster_and_up_have_everything() {
        assert_eq!(told(5), is("whole", 6));
    }
}
