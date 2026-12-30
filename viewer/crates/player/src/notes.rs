//! The coach's words while the replay plays: whose they are, what to do now, and the list of notes. They say "you" to one player and nobody else.
//! `follow`: who is followed, if anybody.
use crate::Replay;
use ovr_format::*;

/// ms after the last word
const QUIET: Ms = 2000;

/// Whose notes, how much of the file was there, how much of the map, and what is seen besides.
pub type Asked = (u8, Ms, usize, u32);
/// The notes on skill shots their team did not know of in time. That goes by walls, brush and wards: whoever has those works it out (`ovr_motion::late`).
#[derive(Default)]
pub(crate) struct Late {
    /// Somebody here works it out. Where nobody does, all of them count.
    asked: bool,
    of: Option<Asked>,
    /// By their place among the notes.
    all: Vec<usize>,
}

impl Replay {
    /// Whose notes are to be asked about now; None: the file is not all there, or it is known.
    pub fn asks_late(&mut self, follow: Option<u8>, map: usize) -> Option<Asked> {
        self.late.asked = true;
        let p = self.words_of(follow).filter(|_| self.loaded() >= self.end())?;
        Some((p, self.loaded(), map, self.sights())).filter(|a| self.late.of != Some(*a))
    }
    /// All the notes for one player.
    pub fn notes_for(&self, p: u8) -> &[Moment] {
        &self.notes(p).map_or(&self.coach, |n| &n.coach).moments
    }
    /// These of them do not hold.
    pub fn are_late(&mut self, of: Asked, all: Vec<usize>) {
        self.late = Late { asked: true, of: Some(of), all };
    }
    /// Is this a note on a skill shot that does not hold? Also as long as that is being worked out: a note never goes away again.
    pub(crate) fn is_late(&self, follow: Option<u8>, i: usize) -> bool {
        let Some(p) = self.words_of(follow) else { return false };
        match self.late.of {
            Some(of) if of.0 == p => self.late.all.contains(&i),
            _ => self.late.asked && self.made(p).is_some_and(|h| !h.dodge.is_empty()) && self.notes_for(p).get(i).is_some_and(crate::dodge::is_note),
        }
    }
    /// Another one whenever `is_late` may say something else.
    pub(crate) fn late_for(&self) -> Option<Asked> {
        self.late.of
    }
    fn notes(&self, player: u8) -> Option<&Notes> {
        self.spoken.of.iter().find(|n| n.player == player)
    }
    /// Whose words there are to show: those of the one that is followed; where the file has none (files made before 70 had only one player's), and
    /// while nobody is followed, those of the file's own player.
    pub fn spoken_to(&self, follow: Option<u8>) -> Option<u8> {
        self.words_of(follow).filter(|_| self.kept_from(follow).is_none())
    }
    /// The same, whoever may read them.
    pub(crate) fn words_of(&self, follow: Option<u8>) -> Option<u8> {
        follow.filter(|p| self.notes(*p).is_some()).or(self.meta()?.pov)
    }
    /// Those words.
    pub fn coach(&self, follow: Option<u8>) -> &Coach {
        if self.kept_from(follow).is_some() {
            return &self.silent;
        }
        follow.and_then(|p| self.notes(p)).map_or(&self.coach, |n| &n.coach)
    }
    /// Why there is never anything to do now for the one that is followed; empty: there is, or the file's own player has the word.
    pub fn no_words(&self, follow: Option<u8>) -> &str {
        follow.and_then(|p| self.notes(p)).map_or("", |n| &n.why_not)
    }
    /// There are words for everybody, but nobody is followed whose they could be.
    pub fn ask_whom(&self, follow: Option<u8>) -> bool {
        self.words_of(follow).is_none() && !self.spoken.of.is_empty()
    }
    /// The words are for another player than the one that is followed: then nothing of them stands on the ground, nor what to do now.
    pub fn not_for(&self, follow: Option<u8>) -> bool {
        follow.is_some() && self.spoken_to(follow).is_some_and(|p| Some(p) != follow)
    }
    /// What the coach says to do now.
    pub fn advice(&self, follow: Option<u8>, t: Ms) -> Option<&Advice> {
        self.plan(follow).iter().find(|a| a.t <= t && t < a.t1).filter(|_| !self.not_for(follow))
    }
    /// Nothing to say now, nor `QUIET` ago: the card with what to do folds away. (not at once, or it would jump between two words)
    pub fn silent(&self, follow: Option<u8>, t: Ms) -> bool {
        self.not_for(follow) || !self.plan(follow).iter().any(|a| a.t <= t && t < a.t1 + QUIET)
    }
    /// What the coach draws. Without the skill shots where the helpers have them.
    pub fn draws(&self, follow: Option<u8>, t: Ms) -> impl Iterator<Item = &Draw> {
        let (twice, on) = (self.helpers().is_some(), !self.not_for(follow));
        self.coach(follow)
            .draws
            .iter()
            .enumerate()
            .filter(move |(i, _)| self.for_them(follow, *i))
            .map(|x| x.1)
            .filter(move |d| on && d.t <= t && t < d.t1 && !(twice && crate::dodge::drawn_twice(d)))
    }
    /// The notes in the order in which they come up while the replay plays, so that the list only ever goes down.
    pub fn notes_in_order(&self, follow: Option<u8>) -> Vec<usize> {
        let all = &self.coach(follow).moments;
        let mut order: Vec<usize> = (0..all.len()).filter(|&i| self.hears(follow, i)).collect();
        order.sort_by_key(|&i| all[i].t1);
        order
    }
    /// The note the list stands at, of those `shown`: the last one whose story is over. Its words say how it went, so it does not come up before.
    /// `picked`: one the reader chose himself, which stays while its story runs.
    pub fn note_at(&self, follow: Option<u8>, t: Ms, picked: Option<usize>, shown: impl Fn(&Moment) -> bool) -> Option<usize> {
        let all = &self.coach(follow).moments;
        let running = |m: &Moment| m.t <= t && t < m.t1 && shown(m);
        picked.filter(|&i| all.get(i).is_some_and(running) && self.hears(follow, i)).or_else(|| {
            let over = all.iter().enumerate().filter(|(i, m)| m.t1 <= t && shown(m) && self.hears(follow, *i));
            over.max_by_key(|(_, m)| m.t1).map(|x| x.0)
        })
    }
    /// May the words of note `i` be read? They say how its story ends, so not before it is over, unless the reader opened it himself (`picked`, while
    /// it runs) or wants `all` of them.
    pub fn note_open(&self, follow: Option<u8>, t: Ms, i: usize, picked: Option<usize>, all: bool) -> bool {
        self.coach(follow).moments.get(i).is_some_and(|m| all || m.t1 <= t || picked == Some(i) && m.t <= t)
    }
}

/// How the coach says that something is still to come: what follows, up to the first time, is no news.
/// (Everybody sees when the dead come back.)
const TO_COME: [&str; 4] = ["Next, at ", "is dead until ", "for sure, back at ", "The first one back is "];
/// The times of the game a text names as past: "You died at 4:21".
pub fn times(text: &str) -> Vec<Ms> {
    let word = |w: &str| -> Option<Ms> {
        let (m, s) = w.trim_matches(|c: char| !c.is_ascii_digit()).split_once(':')?;
        let whole = s.get(..2).filter(|_| s.len() == 2 || s[2..].starts_with('.'))?;
        Some((m.parse::<Ms>().ok()? * 60 + whole.parse::<Ms>().ok()?) * 1000)
    };
    let (mut out, mut coming, mut at) = (vec![], false, 0);
    for w in text.split(' ') {
        coming |= TO_COME.iter().any(|x| text[at..].starts_with(x));
        if let Some(t) = word(w) {
            if !std::mem::take(&mut coming) {
                out.push(t);
            }
        }
        at += w.len() + 1;
    }
    out
}
/// The countdown to a monster everybody waits for: the line, what stands before the time under it, and its kind. Its time is worked out again below.
#[rustfmt::skip]
const COUNTDOWN: [(&str, &str, &str); 4] = [
    ("The dragon comes soon", "It comes at ", "dragon"),
    ("The grubs come soon", "They come at ", "grub"),
    ("The herald comes soon", "It comes at ", "herald"),
    ("Baron comes soon", "It comes at ", "baron"),
];
/// When the next `kind` comes, as both teams can count at `t`: its fixed first time, or its last kill until then and the time it is away. Kills are
/// announced to everybody. None: no more of them come.
fn due(events: &[Event], kind: &str, t: Ms) -> Option<Ms> {
    let killed = |e: &&Event| e.t <= t && matches!(&e.what, What::Epic { name, .. } if name.starts_with(kind));
    let (first, away) = match kind {
        "dragon" => (293_500, Some(293_500)),
        "grub" => (473_300, None),
        "herald" => (896_800, None),
        "baron" => (1_180_000, Some(340_000)),
        _ => return None,
    };
    let Some(last) = events.iter().filter(killed).map(|e| e.t).max() else { return Some(first) };
    // (from the fourth dragon of a team on it is the elder, who is away a minute longer)
    let of = |side| events.iter().filter(killed).filter(|e| matches!(&e.what, What::Epic { team, .. } if *team == Some(side))).count();
    let elder = kind == "dragon" && of(Team::Blue).max(of(Team::Red)) >= 4;
    Some(last + away? + if elder { 60_000 } else { 0 })
}
/// Is the time of the countdown in `text`, under the line `now` from `t` on, the one that follows from what is known at `t`? None: no countdown in it.
fn counts_down(events: &[Event], now: &str, text: &str, t: Ms) -> Option<bool> {
    COUNTDOWN.iter().any(|c| text.contains(c.1)).then(|| {
        let known = |c: &&(&str, &str, &str)| {
            let says = text.strip_prefix(c.1).map(times);
            due(events, c.2, t).is_some_and(|d| d > t && says == Some(vec![d / 1000 * 1000]))
        };
        COUNTDOWN.iter().find(|c| c.0 == now).filter(known).is_some()
    })
}
/// The coach's words that name a moment before the clock shows it, each with the time it comes up at. Also how many name one at all.
/// `events`: those of the game; a countdown must be what follows from them.
pub fn told_early(c: &Coach, spans: &[Span], events: &[Event]) -> (usize, Vec<(Ms, String)>) {
    let plan = c.plan.iter().flat_map(|a| {
        let words = [Some((&a.now, "")), Some((&a.why, a.now.as_str())), a.did.as_ref().map(|w| (w, "")), a.next.as_ref().map(|n| (&n.1, ""))];
        words.into_iter().flatten().map(|(w, under)| (a.t, w, under))
    });
    let notes = c.moments.iter().flat_map(|m| [Some(&m.name), Some(&m.detail), m.ask.as_ref()].into_iter().flatten().map(|w| (m.t1, w, "")));
    let spans = spans.iter().map(|s| (s.t1, &s.detail, ""));
    let all: Vec<_> = plan.chain(notes).chain(c.draws.iter().map(|d| (d.t, &d.text, ""))).chain(spans).filter(|x| !times(x.1).is_empty()).collect();
    let early = |(t, w, under): &&(Ms, &String, &str)| match counts_down(events, under, w, *t) {
        Some(right) => !right,
        None => times(w).iter().any(|x| x / 1000 > t / 1000),
    };
    (all.len(), all.iter().filter(early).map(|(t, w, _)| (*t, w.to_string())).collect())
}
/// Games written by older versions told some things too early.
pub(crate) fn set_right(mut c: Coach) -> Coach {
    c.plan = ovr_format::set_right(c.plan);
    for m in &mut c.moments {
        let last = times(&m.detail).into_iter().max().unwrap_or(0);
        if last / 1000 > m.t1 / 1000 {
            // (the text has whole seconds: it was over by the next)
            m.t1 = last + 1000;
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_of_the_other_team_are_kept_from_ones_eyes() {
        // the file is about 0 and has words for 5 too; none for 6
        let says = |w: &str| Coach { moments: vec![Moment { name: w.into(), ..note(1, 2, "ideas") }], ..Default::default() };
        let b = write(&Meta { end: 1000, pov: Some(0), players: vec![Player::default(); 10], ..Default::default() }, &Tables::default(), Some(&says("own")), None, &[]);
        let mut r = Replay::default();
        r.push(&with_spoken(b, &Spoken { of: vec![Notes { player: 5, coach: says("theirs"), ..Default::default() }] })).unwrap();
        let mut at = |eyes, follow| {
            r.look_with(eyes);
            (r.coach(follow).moments.first().map(|m| m.name.clone()), r.helped(follow), r.kept_from(follow), r.ask_whom(follow))
        };
        let (blue, red) = (Some(Team::Blue), Some(Team::Red));
        assert_eq!(at(None, Some(5)), (Some("theirs".into()), Some(5), None, false));
        assert_eq!(at(red, Some(5)), (Some("theirs".into()), Some(5), None, false));
        assert_eq!(at(blue, Some(5)), (None, None, blue, false));
        assert_eq!(at(blue, None), (Some("own".into()), Some(0), None, false));
        assert_eq!(at(red, None), (None, None, red, false));
        // (where there are none for whom one follows, those of the file's own player stand there)
        assert_eq!(at(red, Some(6)), (None, Some(6), red, false));
    }

    fn note(t: Ms, t1: Ms, tool: &str) -> Moment {
        Moment { t, t1, name: "n".into(), detail: String::new(), ask: None, mark: Mark::None, tool: tool.into() }
    }
    #[test]
    fn a_note_comes_up_once_its_story_is_over() {
        // the first one tells of a death at 322 s, after the second is over
        let coach = Coach { moments: vec![note(300_000, 322_000, "ideas"), note(305_000, 307_000, "dodge")], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 400_000, ..Default::default() }, &Tables::default(), Some(&coach), None, &[])).unwrap();
        let at = |t, picked| r.note_at(None, t, picked, |_| true);
        assert_eq!([at(301_000, None), at(306_999, None), at(307_000, None), at(321_999, None), at(322_000, None)], [None, None, Some(1), Some(1), Some(0)]);
        assert_eq!(
            [at(300_000, Some(0)), at(310_000, Some(0)), at(299_000, Some(0)), at(330_000, Some(1))],
            [Some(0), Some(0), None, Some(0)],
            "picked by a click"
        );
        // the list goes down only
        let order = r.notes_in_order(None);
        let row = |t| at(t, None).and_then(|i| order.iter().position(|x| *x == i));
        assert!((order == [1, 0]) && (300_000..330_000).step_by(500).map(row).is_sorted());
        assert_eq!(r.note_at(None, 330_000, None, |m| m.tool == "dodge"), Some(1));
        let open = |t, picked, all| [0, 1, 2].map(|i| r.note_open(None, t, i, picked, all));
        assert_eq!([306_999, 307_000, 322_000].map(|t| open(t, None, false)), [[false; 3], [false, true, false], [true, true, false]]);
        assert_eq!((open(299_999, Some(0), false), open(300_000, Some(0), false)), ([false; 3], [true, false, false]), "picked: from its start on");
        assert_eq!(open(0, None, true), [true, true, false], "all of them");
        assert_eq!(r.note_at(None, 310_000, Some(0), |m| m.tool == "dodge"), Some(1), "no longer in the list");
    }
    #[test]
    fn the_coach_speaks_to_whoever_is_followed() {
        let says = |now: &str| Coach {
            plan: vec![Advice { t: 10, t1: 20, now: now.into(), why: String::new(), next: None, mark: Mark::None, did: None }],
            draws: vec![Draw { t: 10, t1: 20, shape: Shape::Say, tone: Tone::Go, text: now.into() }],
            ..Default::default()
        };
        let with = |pov, spoken: Option<Spoken>| {
            let mut r = Replay::default();
            let b = write(&Meta { end: 1000, pov, ..Default::default() }, &Tables::default(), Some(&says("own")), None, &[]);
            r.push(&spoken.map_or(b.clone(), |s| with_spoken(b, &s))).unwrap();
            r
        };
        let now = |r: &Replay, f| r.advice(f, 15).map(|a| a.now.clone());
        let r = with(
            Some(3),
            Some(Spoken {
                of: vec![
                    Notes { player: 4, coach: says("theirs"), ..Default::default() },
                    Notes { player: 5, why_not: "a remake".into(), ..Default::default() },
                ],
            }),
        );
        assert_eq!([None, Some(3), Some(4), Some(5), Some(6)].map(|f| r.spoken_to(f)), [Some(3), Some(3), Some(4), Some(5), Some(3)]);
        assert_eq!((now(&r, None), now(&r, Some(3)), now(&r, Some(4))), (Some("own".into()), Some("own".into()), Some("theirs".into())));
        assert_eq!((now(&r, Some(5)), r.no_words(Some(5)), r.no_words(Some(4))), (None, "a remake", ""));
        assert_eq!(
            (now(&r, Some(6)), r.not_for(Some(6)), r.draws(Some(6), 15).count(), r.draws(Some(4), 15).count()),
            (None, true, 0, 1),
            "a word is never for somebody else"
        );
        let old = with(Some(3), None);
        assert_eq!(
            (old.spoken_to(Some(4)), old.not_for(Some(4)), old.not_for(None), now(&old, Some(4))),
            (Some(3), true, false, None),
            "a file with one player's words"
        );
        assert_eq!((with(None, None).spoken_to(Some(4)), with(None, None).not_for(Some(4))), (None, false), "not known whose");
        let all = with(None, Some(Spoken { of: vec![Notes { player: 4, coach: says("theirs"), ..Default::default() }] }));
        assert_eq!((all.ask_whom(None), all.ask_whom(Some(4)), now(&all, Some(4)), old.ask_whom(None)), (true, false, Some("theirs".into()), false));
    }
    #[test]
    fn times_that_have_passed() {
        assert_eq!(times("You were hit by it at 4:21, you died at 14:05.3."), [261_000, 845_000]);
        assert_eq!(times("You were back at 4:21; Next, at 4:29: the wave arrives. You died at 4:31."), [261_000, 271_000]);
        assert_eq!(times("Their jungler Diana is dead until 2:23. You died at 2:40."), [160_000]);
        assert!(times("Seen: down for sure, back at about 6:05. The first one back is top side krugs at about 4:11, so wait. It is 3:2, 1:300").is_empty());
    }
    #[test]
    fn a_countdown_is_what_both_teams_can_count() {
        let kill = |t, name: &str, team| Event { t, at: None, what: What::Epic { name: name.into(), team: Some(team), killer: None } };
        let early = |now: &str, why: &str, t, events: &[Event]| {
            let row = Advice { t, t1: t + 5000, now: now.into(), why: why.into(), next: None, mark: Mark::None, did: None };
            told_early(&Coach { plan: vec![row], ..Default::default() }, &[], events).1.len()
        };
        let grubs = |why, t| early("The grubs come soon", why, t, &[]);
        assert_eq!((grubs("They come at 7:53", 420_000), grubs("They come at 7:53, and no ward of yours is there", 420_000)), (0, 0), "the right time");
        assert_eq!((grubs("They come at 7:54", 420_000), grubs("They come at 7:52", 420_000)), (1, 1), "a second off");
        assert_eq!((grubs("They come at 7:53", 480_000), grubs("At 7:53", 420_000)), (1, 1), "it has come; a time with nothing before it");
        let dragon = |why, t, of: &[Event]| early("The dragon comes soon", why, t, of);
        let one = [kill(400_000, "dragon_fire", Team::Blue)];
        assert_eq!((dragon("It comes at 11:33", 650_000, &one), dragon("It comes at 11:33", 390_000, &one)), (0, 1), "a kill after the moment");
        let four = [1, 2, 3, 4].map(|i| kill(i * 400_000, "dragon_air", Team::Red));
        let split = [1, 2, 3, 4].map(|i| kill(i * 400_000, "dragon_air", if i < 4 { Team::Red } else { Team::Blue }));
        assert_eq!((dragon("It comes at 32:33", 1_900_000, &four), dragon("It comes at 32:33", 1_900_000, &split)), (0, 1), "the elder is away longer");
        assert_eq!(dragon("It comes at 31:33", 1_850_000, &split), 0);
        assert_eq!(early("Baron comes soon", "It comes at 29:00", 1_700_000, &[kill(1_400_000, "baron", Team::Red)]), 0);
        assert_eq!(early("The herald comes soon", "It comes at 14:56", 880_000, &[]), 0);
        assert_eq!((early("Group up", "It comes at 14:56", 880_000, &[]), early("Baron comes soon", "It comes at 14:56", 880_000, &[])), (1, 1), "another line");
        assert_eq!(early("It comes at 14:56", "", 880_000, &[]), 1);
        assert_eq!(dragon("It comes at 4:53 and you die at 5:10", 250_000, &[]), 1, "a second time beside it");
    }
    #[test]
    fn nothing_is_told_before_it_happened() {
        let note = |t1, detail: &str| Moment { t: 250_000, t1, name: "n".into(), detail: detail.into(), ask: None, mark: Mark::None, tool: "review".into() };
        let row = |t, t1, did: Option<&str>| Advice { t, t1, now: "Go in".into(), why: String::new(), next: None, mark: Mark::Bad, did: did.map(String::from) };
        let old = Coach {
            plan: vec![row(259_000, 270_000, Some("You were hit at 4:21.")), row(270_000, 400_000, None)],
            moments: vec![note(255_000, "You died at 4:16.")],
            draws: vec![],
        };
        let early = |c: &Coach| told_early(c, &[], &[]);
        assert_eq!((early(&old).0, early(&old).1.len()), (2, 2));
        let new = set_right(old);
        assert_eq!(early(&new), (2, vec![]));
        let told: Vec<_> = new.plan.iter().filter(|a| a.did.is_some()).map(|a| (a.t, a.t1)).collect();
        assert_eq!((told, new.moments[0].t1), (vec![(280_000, 288_000)], 257_000));
        assert_eq!(set_right(new.clone()), new, "once is enough");
    }
}
