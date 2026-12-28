//! Which of the coach's notes say the opposite of the box "What to do now" at the moment they speak of: praise for what the box advised against,
//! blame for doing what it said, or advice the other way round. Used by `--example against`.
use crate::Replay;
use ovr_format::*;

/// What the box wants of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Box {
    /// hit them
    Go,
    /// do not go in: stay where they cannot start it
    Hold,
    /// away from them
    Out,
    /// go home
    Home,
    /// too late to leave: hit back
    Caught,
    /// something else than fighting: the wave, the way to the support
    Farm,
    /// nothing that a note could contradict
    Quiet,
}

/// (The coach's list has to be the same: a private test holds both against one file.)
pub const BOX: [(&str, Box); 39] = [
    ("Go in", Box::Go),
    ("Start the trade", Box::Go),
    ("Follow up", Box::Go),
    ("Fight back", Box::Caught),
    ("Good moment to trade", Box::Go),
    ("You have time to push or trade", Box::Go),
    ("You have time to push", Box::Farm),
    ("Stay behind your minions", Box::Hold),
    ("Get behind your minions", Box::Hold),
    ("Give them room for now", Box::Hold),
    ("Back off", Box::Out),
    ("Get out now", Box::Out),
    ("Flash out", Box::Out),
    ("Step back, their jungler is close", Box::Out),
    ("Step back, they are more than you", Box::Out),
    ("Go home", Box::Home),
    ("Good moment to go home", Box::Home),
    ("Play the wave", Box::Farm),
    ("Push the wave", Box::Farm),
    ("Wait for the engage", Box::Farm),
    ("Get closer to your support", Box::Farm),
    ("Good moment for the grubs", Box::Quiet),
    ("Good moment for the herald", Box::Quiet),
    ("Good moment for the dragon", Box::Quiet),
    ("Go back to lane", Box::Quiet),
    ("You are dead", Box::Quiet),
    ("Keep your distance", Box::Hold),
    ("Take the objective", Box::Quiet),
    ("Take a tower or an objective", Box::Quiet),
    ("Wait for your team", Box::Hold),
    ("Good moment for Baron", Box::Quiet),
    ("The dragon comes soon", Box::Quiet),
    ("The grubs come soon", Box::Quiet),
    ("The herald comes soon", Box::Quiet),
    ("Baron comes soon", Box::Quiet),
    ("Take your next camp", Box::Quiet),
    ("Take the wave in top lane", Box::Farm),
    ("Take the wave in mid lane", Box::Farm),
    ("Take the wave in bot lane", Box::Farm),
];
/// The box plays the wave because a fight would be lost: that is a word against going in too.
pub const LOSE: [&str; 2] = ["You'd likely lose", "They win a fight"];

/// None: a line this check does not know.
pub fn says(a: &Advice) -> Option<Box> {
    let is = BOX.iter().find(|x| x.0 == a.now)?.1;
    Some(if is == Box::Farm && LOSE.iter().any(|x| a.why.starts_with(x)) { Box::Hold } else { is })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wants {
    /// blamed for not going in
    GoIn,
    /// told that going in would have been fine, not blamed for it
    CouldGo,
    /// praised for going in
    Went,
    /// one shot from out of their reach, blamed for leaving it out; praised for it
    Shoot,
    Shot,
    /// go away from them, or do not begin it
    Leave,
    /// praised for going home, blamed for it
    Home,
    Stay,
}
impl Wants {
    fn against(self, b: Box) -> bool {
        match self {
            Wants::GoIn => !matches!(b, Box::Go | Box::Caught | Box::Quiet),
            Wants::CouldGo | Wants::Went => matches!(b, Box::Hold | Box::Out | Box::Home),
            Wants::Shoot | Wants::Shot => matches!(b, Box::Out | Box::Home),
            Wants::Leave => matches!(b, Box::Go | Box::Caught),
            Wants::Home => b == Box::Go,
            Wants::Stay => b == Box::Home,
        }
    }
}

/// When a note speaks of, in ms from its start (or its end, or the time its words name).
#[derive(Clone, Copy)]
enum When {
    All,
    /// All of it, but it is enough if the box said the same for a second: a chance to go in is open for longer than it is the word.
    Once,
    /// From where the words say that he went in, two seconds (they name the whole second before it); as Once if they do not.
    Went,
    At(Ms),
    Named,
    /// Where the words say that the fight began; all of it if they do not.
    Fight,
}

/// Notes that say what to do, by their name: what they want, and when.
const NOTES: [(&str, Wants, When); 44] = [
    ("Should have gone in", Wants::GoIn, When::All),
    ("Good moment, you went in", Wants::Went, When::All),
    ("Should have backed off", Wants::Leave, When::All),
    ("They are stronger here", Wants::Leave, When::All),
    ("They were stronger, but unseen", Wants::Leave, When::All),
    ("Good chance taken", Wants::Went, When::Went),
    ("Good chance missed", Wants::GoIn, When::Once),
    ("Good chance, one hit", Wants::GoIn, When::Once),
    ("Caught out", Wants::Leave, When::At(0)),
    ("Support away, missed (unsure)", Wants::GoIn, When::All),
    ("Key spell missed, you went", Wants::Went, When::At(3000)),
    ("Key spell missed, you were late", Wants::GoIn, When::At(3000)),
    ("Key spell missed, you waited", Wants::GoIn, When::At(3000)),
    ("Went when it was clear", Wants::Went, When::Named),
    ("Waited too long", Wants::GoIn, When::Named),
    ("Went in too early", Wants::Leave, When::At(2000)),
    ("Fight near their jungler only", Wants::Leave, When::At(300)),
    ("Fight a man down", Wants::Leave, When::At(300)),
    ("Fight with only your jungler near", Wants::Went, When::At(300)),
    ("Catch missed, you held back", Wants::Leave, When::At(1000)),
    ("Who was missing?", Wants::Leave, When::At(0)),
    ("Could you win this fight?", Wants::Leave, When::Fight),
    ("Where was their jungler?", Wants::Leave, When::At(0)),
    ("Level first, used", Wants::Went, When::At(0)),
    ("Level first, not used", Wants::CouldGo, When::At(0)),
    ("Traded with a level less", Wants::Leave, When::At(0)),
    ("Stepped back from their jungler", Wants::Leave, When::At(0)),
    ("Stayed up with their jungler close", Wants::Leave, When::At(0)),
    ("Did not stay outnumbered", Wants::Leave, When::At(0)),
    ("Stayed outnumbered", Wants::Leave, When::At(0)),
    ("Went home on a crash", Wants::Home, When::At(4000)),
    ("Could have gone home", Wants::Home, When::At(0)),
    ("Went home with them", Wants::Home, When::At(4000)),
    ("Went home low", Wants::Home, When::At(4000)),
    ("Went home with the gold", Wants::Home, When::At(0)),
    ("Stayed with the gold", Wants::Home, When::At(0)),
    ("Left before the crash", Wants::Stay, When::At(4000)),
    ("Left a frozen wave", Wants::Stay, When::At(4000)),
    ("Swapped recalls again", Wants::Stay, When::At(4000)),
    ("Free hit missed", Wants::Shoot, When::At(0)),
    ("Free hit taken", Wants::Shot, When::At(0)),
    ("Hit during their attack", Wants::Shot, When::At(0)),
    ("Q bounce missed", Wants::Shoot, When::At(0)),
    ("Q on a champion missed", Wants::Shoot, When::At(0)),
];
/// Notes that want nothing the box could be against: how a shot, a dodge or an ultimate went, what is known of a jungler, questions both ways, and the
/// box's own ones (`Plan followed` and the like repeat its words).
const REST: [&str; 69] = [
    "Plan followed",
    "Plan not followed",
    "Chance not taken",
    "Went in and died",
    "Traded and came out ahead",
    "Good chance, not won",
    "Support away, went in",
    // (these say what the box said themselves)
    "Right to wait",
    "Right to leave the hit",
    "Went in against the plan",
    "Went in as planned",
    "Went in and got caught",
    "They were stronger, too late to leave",
        "Caught, got away",
    "Key spell hit you",
    "Key spell hit nobody",
    "Key spell hit a teammate",
    "Went, then got held",
    "Went, then died",
    "Catch missed, you went on",
    "Fight with both junglers near",
    "Dodge: no way out",
    "Dodge: dodged",
    "Dodge: could walk out",
    "Dodge: too close to call",
    "Dodge: bad spot",
    "Could hit during their attack",
    "Free hit answered",
    "Q without a champion",
    "Q on a champion",
    "Q bounce hit",
    "Q hit two champions",
    "Q on the wrong target",
    "Q bounce hit another",
    "Ultimate used well",
    "Ultimate okay",
    "Ultimate with little effect",
    "Ultimate with nobody left",
    "Ultimate hit",
    "Ultimate missed",
    "Ultimate on a priority target",
    "Ult on nobody held",
    "Ult after a catch",
    "Arrow with two to follow",
    "Arrow with too few to follow",
    "Arrow to get away",
    "Ganking, no camps",
    "Camps assumed taken",
    "Camp down, seen",
    "All camps down",
    "All six camps down",
    "Where they started",
    "Where they likely start",
    "Same path as yours",
    "Mid came, you were back",
    "Mid came, you were up",
    "Mid came, you were back, then died",
    "Mid wave missed",
    "Teleport next to you",
    "Went home without a crash",
    "Went home into their push",
    "Left as they came back",
    "Made them pay to go home",
    "They went home for free",
    "Short freeze near your tower",
    "Short freeze, but you got hit",
    "Wave frozen near their tower",
    "Took a free objective",
    "Left a free objective",
];

/// Shorter than this beside the other word it is no contradiction, unless it is half of what the note speaks of.
const LONG: Ms = 2000;

pub struct Against<'a> {
    pub note: &'a Moment,
    /// The box's line that is against it for the longest.
    pub line: &'a Advice,
    pub is: Box,
    /// For how long, of how long.
    pub ms: (Ms, Ms),
}

#[derive(Default)]
pub struct Checked<'a> {
    pub against: Vec<Against<'a>>,
    /// Notes whose words want something, and those of them that had a line in the box at their moment.
    pub notes: usize,
    pub beside: usize,
    /// Names of notes and lines of the box that are not in the lists above.
    pub unknown: Vec<&'a str>,
}

fn span(m: &Moment, when: When) -> (Ms, Ms) {
    match when {
        When::All | When::Once => (m.t, m.t1.max(m.t + 1)),
        When::Went => {
            let went = m.detail.split_once("You went in at ").and_then(|x| crate::times(x.1.split(' ').next()?).first().copied());
            went.map_or((m.t, m.t1.max(m.t + 1)), |t| (t, t + 3000))
        }
        When::At(x) => (m.t + x, m.t + x + 1000),
        When::Fight => {
            let began = m.detail.split_once("When it began at ").and_then(|x| crate::times(x.1.split(' ').next()?).first().copied());
            began.map_or((m.t, m.t1.max(m.t + 1)), |t| (t, t + 1000))
        }
        When::Named => {
            let t = crate::times(&m.detail).first().copied().unwrap_or(m.t);
            (t, t + 1000)
        }
    }
}
/// What a note wants; None: nothing. The answers to a question go both ways, and a hit that is told of without praise wants none.
fn wants(m: &Moment, by_name: Wants) -> Option<Wants> {
    let has = |w: &str| m.detail.contains(w);
    match (m.name.as_str(), by_name) {
        ("Could you win this fight?", _) if has("the numbers were with you") => Some(Wants::CouldGo),
        ("Could you win this fight?", _) => (has("They were more") || has("You were low")).then_some(Wants::Leave),
        ("Where was their jungler?", _) => has("stay back").then_some(Wants::Leave),
        ("Catch missed, you held back", _) => has("is safe").then_some(Wants::Leave),
        // (one that says to follow a teammate wants what "Follow up" does)
        ("Fight near their jungler only", _) => (!has("follow, but")).then_some(Wants::Leave),
        (_, Wants::Shot) => (m.mark == Mark::Good).then_some(Wants::Shot),
        _ => Some(by_name),
    }
}

/// Of these lines of the box and these notes.
pub fn check<'a>(plan: &'a [Advice], moments: impl IntoIterator<Item = &'a Moment>) -> Checked<'a> {
    let mut out = Checked::default();
    out.unknown.extend(plan.iter().filter(|a| says(a).is_none()).map(|a| a.now.as_str()));
    for m in moments {
        let Some((_, want, when)) = NOTES.iter().find(|n| n.0 == m.name) else {
            if !REST.contains(&m.name.as_str()) {
                out.unknown.push(&m.name);
            }
            continue;
        };
        let (Some(want), (t, t1)) = (wants(m, *want), span(m, *when)) else { continue };
        out.notes += 1;
        let beside = |a: &&Advice| a.t < t1 && t < a.t1;
        let over = |a: &Advice| a.t1.min(t1) - a.t.max(t);
        let lines: Vec<(&Advice, Box)> = plan.iter().filter(beside).filter_map(|a| Some((a, says(a)?))).collect();
        out.beside += usize::from(!lines.is_empty());
        let same: Ms = lines.iter().filter(|x| x.1 == Box::Go).map(|x| over(x.0)).sum();
        if matches!(when, When::Once | When::Went) && same >= 1000 {
            continue;
        }
        // (who was caught later on could still leave before: only what stood there as it began counts)
        let bad: Vec<_> = lines.into_iter().filter(|x| want.against(x.1) && (x.1 != Box::Caught || x.0.t < t + 500)).collect();
        let ms: Ms = bad.iter().map(|x| over(x.0)).sum();
        if let Some((line, is)) = bad.iter().max_by_key(|x| over(x.0)).filter(|_| ms >= LONG || 2 * ms >= t1 - t) {
            out.against.push(Against { note: m, line, is: *is, ms: (ms, t1 - t) });
        }
    }
    out
}

impl Replay {
    /// For whoever has words in the file.
    pub fn against(&self, follow: Option<u8>) -> Checked<'_> {
        let c = self.coach(follow);
        // (at the rank that is set: its own lines, and the notes that are for it)
        check(self.plan(follow), c.moments.iter().enumerate().filter(move |(i, _)| self.hears(follow, *i)).map(|x| x.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(t: Ms, t1: Ms, now: &str, why: &str) -> Advice {
        Advice { t, t1, now: now.into(), why: why.into(), next: None, mark: Mark::None, did: None }
    }
    fn note(t: Ms, t1: Ms, name: &str, detail: &str) -> Moment {
        Moment { t, t1, name: name.into(), detail: detail.into(), ask: None, mark: Mark::None, tool: String::new() }
    }
    fn found(plan: Vec<Advice>, moments: Vec<Moment>) -> Vec<(String, Box, (Ms, Ms))> {
        let c = Coach { plan, moments, draws: vec![] };
        let v = check(&c.plan, &c.moments);
        assert_eq!(v.unknown, [""; 0]);
        v.against.iter().map(|a| (a.note.name.clone(), a.is, a.ms)).collect()
    }
    #[test]
    fn praise_and_blame_against_the_box() {
        let plan = || vec![line(0, 10_000, "Stay behind your minions", "Thresh's Q is up"), line(10_000, 20_000, "Go in", ""), line(20_000, 30_000, "Play the wave", "You'd likely lose, they have more")];
        let went = |t, t1| note(t, t1, "Good moment, you went in", "");
        assert_eq!(found(plan(), vec![went(2000, 8000), went(11_000, 15_000), went(21_000, 24_000)]), [
            ("Good moment, you went in".into(), Box::Hold, (6000, 6000)),
            ("Good moment, you went in".into(), Box::Hold, (3000, 3000))
        ]);
        // he went in as told, and the word changed later
        assert!(found(plan(), vec![note(11_000, 19_000, "Good chance taken", "You went in at 0:18: you dealt 3 damage.")]).is_empty());
        assert_eq!(found(plan(), vec![note(1000, 19_000, "Good chance taken", "You went in at 0:05: you dealt 3 damage.")]).len(), 1);
        // a second of the other word at the edge of a long stretch is none
        assert_eq!(found(plan(), vec![went(8500, 15_000), note(9000, 14_000, "They are stronger here", "")]), [("They are stronger here".into(), Box::Go, (4000, 5000))]);
    }
    #[test]
    fn blame_for_farming_as_told_but_no_blame_no_contradiction() {
        let plan = || vec![line(0, 10_000, "Play the wave", "They are out of reach")];
        assert_eq!(found(plan(), vec![note(0, 4000, "Should have gone in", "")]).len(), 1);
        assert!(found(plan(), vec![note(0, 4000, "Good moment, you went in", ""), note(0, 4000, "Level first, not used", "")]).is_empty());
    }
    #[test]
    fn the_answer_decides_what_a_question_wants() {
        let plan = |now: &str| vec![line(0, 10_000, now, "")];
        let q = |then: &str| vec![note(0, 9000, "Could you win this fight?", then)];
        assert!(found(plan("Go in"), q("You were more: the numbers were with you.")).is_empty());
        assert_eq!(found(plan("Go in"), q("They were more: wait for your team.")).len(), 1);
        assert_eq!(found(plan("Back off"), q("You were more: the numbers were with you.")).len(), 1);
    }
    #[test]
    fn what_it_does_not_know_it_says() {
        let c = Coach { plan: vec![line(0, 1000, "Dance", "")], moments: vec![note(0, 1000, "Danced", "")], draws: vec![] };
        assert_eq!(check(&c.plan, &c.moments).unknown, ["Dance", "Danced"]);
    }

    /// One line of the box for each thing it can want, in the order of `Box`.
    const LINES: [(&str, Box); 7] = [
        ("Go in", Box::Go),
        ("Keep your distance", Box::Hold),
        ("Back off", Box::Out),
        ("Go home", Box::Home),
        ("Fight back", Box::Caught),
        ("Play the wave", Box::Farm),
        ("You are dead", Box::Quiet),
    ];
    /// The lines that a note of this name, about ten seconds, is against when they stand all the time.
    fn against(name: &str, mark: Mark) -> Vec<Box> {
        let of = |now: &str| found(vec![line(0, 10_000, now, "")], vec![Moment { mark, ..note(0, 9000, name, "") }]);
        LINES.iter().filter(|l| !of(l.0).is_empty()).map(|l| l.1).collect()
    }
    #[test]
    fn blame_for_not_going_in() {
        assert_eq!(against("Should have gone in", Mark::Bad), [Box::Hold, Box::Out, Box::Home, Box::Farm]);
    }
    #[test]
    fn praise_for_going_in() {
        assert_eq!(against("Good moment, you went in", Mark::Good), [Box::Hold, Box::Out, Box::Home]);
    }
    #[test]
    fn a_chance_named_without_blame() {
        assert_eq!(against("Level first, not used", Mark::Unsure), [Box::Hold, Box::Out, Box::Home]);
    }
    #[test]
    fn a_shot_left_out_or_taken() {
        assert_eq!(against("Free hit missed", Mark::Bad), [Box::Out, Box::Home]);
        assert_eq!(against("Free hit taken", Mark::Good), [Box::Out, Box::Home]);
        assert!(against("Free hit taken", Mark::Unsure).is_empty(), "told without praise");
    }
    #[test]
    fn a_word_to_leave() {
        assert_eq!(against("Should have backed off", Mark::Bad), [Box::Go, Box::Caught]);
    }
    #[test]
    fn a_word_about_going_home() {
        assert_eq!(against("Went home low", Mark::Good), [Box::Go]);
        assert_eq!(against("Left a frozen wave", Mark::Bad), [Box::Home]);
    }
    #[test]
    fn who_was_caught_later_could_still_leave_before() {
        let caught = |t| found(vec![line(t, 10_000, "Fight back", "")], vec![note(1000, 6000, "Should have backed off", "")]).len();
        assert_eq!([caught(1000), caught(1400), caught(1500)], [1, 1, 0]);
    }
    #[test]
    fn a_short_overlap_is_none_unless_it_is_half() {
        let over = |ms: Ms, long: Ms| found(vec![line(0, 1000 + ms, "Back off", "")], vec![note(1000, 1000 + long, "Good moment, you went in", "")]).len();
        assert_eq!([over(1900, 6000), over(2000, 6000), over(900, 2000), over(1000, 2000)], [0, 1, 0, 1]);
    }
    #[test]
    fn a_note_speaks_of_its_own_moment() {
        // (name, words, the second it speaks of)
        for (name, words, at) in [
            ("Caught out", "", 0),
            ("Went in too early", "", 2000),
            ("Waited too long", "Watch Leona's E. The last one was used at 0:07: go then.", 7000),
            ("Good chance taken", "You went in at 0:05: you dealt 3 damage.", 5000),
            ("Could you win this fight?", "When it began at 0:06 you were 1 against 2. They were more: wait for your team.", 6000),
        ] {
            let wrong = if matches!(name, "Waited too long" | "Good chance taken") { "Back off" } else { "Go in" };
            let hit = |t| !found(vec![line(t, t + 2000, wrong, "")], vec![note(0, 20_000, name, words)]).is_empty();
            assert!(hit(at), "{name}: at its moment");
            assert!(!hit(at + 4000), "{name}: long after it");
        }
    }
    #[test]
    fn what_the_words_of_a_note_change() {
        let go = |name: &str, words: &str| found(vec![line(0, 20_000, "Go in", "")], vec![note(0, 9000, name, words)]).len();
        assert_eq!([go("Could you win this fight?", "You were low: go home."), go("Could you win this fight?", "")], [1, 0]);
        assert_eq!([go("Where was their jungler?", "Theirs was closer: stay back."), go("Where was their jungler?", "")], [1, 0]);
        assert_eq!([go("Catch missed, you held back", "Holding back is safe."), go("Catch missed, you held back", "")], [1, 0]);
        assert_eq!([go("Fight near their jungler only", ""), go("Fight near their jungler only", "You can follow, but be ready.")], [1, 0]);
    }
    #[test]
    fn every_name_stands_in_one_list() {
        let mut all: Vec<&str> = NOTES.iter().map(|n| n.0).chain(REST).collect();
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), n);
    }
}
