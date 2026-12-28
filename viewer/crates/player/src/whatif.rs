//! "What if this misses?": what was clicked in a fight of `format::Breakdown`, the question for it and the answer. Nothing is worked out here: whoever
//! shows the page has the question answered by a program beside it, and the answer takes the place of the numbers in the file until the next moment.
use crate::Replay;
use ovr_format::*;
use serde::Deserialize;

/// Players as in the file, from 0; in words from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// The blow at this place in `Part::blows`: it misses, or is ready if it was not.
    Blow(u8, usize),
    /// In the fight or out of it.
    Whole(u8),
    /// The others go for them first.
    Aim(u8),
}
impl Click {
    /// "4:2", "4:whole", "4:aim"
    pub fn parse(s: &str) -> Option<Click> {
        let (p, what) = s.split_once(':')?;
        let p = p.parse::<u8>().ok()?.checked_sub(1).filter(|p| usize::from(*p) < PLAYERS)?;
        Some(match what {
            "whole" => Click::Whole(p),
            "aim" => Click::Aim(p),
            n => Click::Blow(p, n.parse().ok()?),
        })
    }
    pub fn words(self) -> String {
        match self {
            Click::Blow(p, n) => format!("{}:{n}", p + 1),
            Click::Whole(p) => format!("{}:whole", p + 1),
            Click::Aim(p) => format!("{}:aim", p + 1),
        }
    }
}
/// A question: of which moment, and all that is changed. The number tells its answer from that of an older one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Question {
    pub id: u32,
    pub t: Ms,
    pub clicks: Vec<Click>,
}
/// What the page has changed.
#[derive(Clone, Debug, Default)]
pub(crate) struct Changed {
    /// Somebody answers questions here.
    pub(crate) answers: bool,
    pub(crate) asked: Question,
    /// The fight and what it is made of as answered; None: as in the file.
    pub(crate) now: Option<(Fight, Breakdown)>,
    /// Why there is no answer.
    pub(crate) failed: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Word {
    Winning,
    Ahead,
    Even,
    Behind,
    Losing,
}
#[derive(Deserialize)]
struct Answer {
    was: [f64; 2],
    says: Word,
    ours: Half,
    theirs: Half,
}
#[derive(Deserialize)]
struct Half {
    after: f64,
    falls: Option<u8>,
    sure: Option<(f64, u8)>,
    cut: f64,
    players: Vec<Person>,
}
#[derive(Deserialize)]
struct Person {
    p: u8,
    damage: f64,
    more: f64,
    whole: f64,
    lost: f64,
    dies: Option<f64>,
    blows: Vec<(f64, f64, Option<String>)>,
}
/// Whole numbers as in the file.
fn whole(x: f64, by: f64) -> u16 {
    (x * by).round().clamp(0., f64::from(u16::MAX)) as u16
}
fn put(f: &mut Fight, d: &mut Breakdown, a: Answer) -> Result<(), &'static str> {
    const OTHER: &str = "The answer is about another fight";
    let m = d.moments.first_mut().ok_or(OTHER)?;
    f.says = match a.says {
        Word::Winning => Says::Winning,
        Word::Ahead => Says::Ahead,
        Word::Even => Says::Even,
        Word::Behind => Says::Behind,
        Word::Losing => Says::Losing,
    };
    (f.kill, f.die) = (whole(a.ours.after, 10.), whole(a.theirs.after, 10.));
    let from_one = |p: u8| p.checked_sub(1).ok_or(OTHER);
    for (i, h) in [a.ours, a.theirs].into_iter().enumerate() {
        f.falls[i] = h.falls.map(from_one).transpose()?;
        let side = &mut m.sides[i];
        side.sure = h.sure.map(|(t, p)| Ok::<_, &str>((whole(t, 10.), from_one(p)?))).transpose()?;
        side.cut = whole(h.cut, 1.);
        if h.players.len() != side.people.len() {
            return Err(OTHER);
        }
        for (x, p) in h.players.into_iter().zip(&mut side.people) {
            if from_one(x.p)? != p.player || x.blows.len() != p.blows.len() {
                return Err(OTHER);
            }
            (p.whole, p.lost, p.dies) = (whole(x.whole, 1.), whole(x.lost, 1.), x.dies.map(|t| whole(t, 10.)));
            p.more = p.more.map(|m| (whole(x.more, 1.), m.1, m.2));
            for ((n, damage, says), b) in x.blows.into_iter().zip(&mut p.blows) {
                (b.times, b.damage) = (whole(n, 100.), whole(damage, 1.));
                b.says = says.map(|s| {
                    d.words.push(s);
                    (d.words.len() - 1) as u16
                });
            }
            if let Some(who) = f.sides[i].iter_mut().find(|w| w.player == p.player) {
                who.damage = whole(x.damage, 1.);
                if who.damage > 0 {
                    who.does = Does::Fights;
                }
            }
        }
    }
    Ok(())
}

impl Replay {
    /// Whoever shows the page answers questions, or does not.
    pub fn set_answers(&mut self, on: bool) {
        self.changed.answers = on;
    }
    /// A fight of this player can be changed.
    pub fn can_ask(&self, me: Option<u8>) -> bool {
        self.asks && self.changed.answers && self.has_parts(me)
    }
    /// One more click in the fight of the card at `t`, or one less; the question is to be answered. None: there is nothing to ask, the fight is as it was.
    pub fn click(&mut self, me: Option<u8>, t: Ms, c: Click) -> Option<Question> {
        let at = self.can_ask(me).then(|| self.fight_now(me, t).ok().flatten()).flatten()?.t;
        let q = &mut self.changed.asked;
        if q.t != at {
            q.clicks.clear();
        }
        (q.id, q.t) = (q.id.wrapping_add(1), at);
        match q.clicks.iter().position(|x| *x == c) {
            Some(i) => drop(q.clicks.remove(i)),
            None => {
                // (one side goes for one)
                if let Click::Aim(p) = c {
                    q.clicks.retain(|x| !matches!(x, Click::Aim(o) if (*o < 5) == (p < 5)));
                }
                q.clicks.push(c);
            }
        }
        self.changed.failed.clear();
        if self.changed.asked.clicks.is_empty() {
            self.changed.now = None;
            return None;
        }
        Some(self.changed.asked.clone())
    }
    pub fn as_it_was(&mut self) {
        let q = &mut self.changed.asked;
        (q.id, q.clicks) = (q.id.wrapping_add(1), vec![]);
        (self.changed.now, self.changed.failed) = (None, String::new());
    }
    /// The answer to question `id`, or why there is none. One to an older question changes nothing.
    pub fn answer(&mut self, id: u32, said: Result<&str, &str>) {
        if id != self.changed.asked.id || self.changed.asked.clicks.is_empty() {
            return;
        }
        match said.map_err(String::from).and_then(|s| self.read(s)) {
            Ok(x) => (self.changed.now, self.changed.failed) = (Some(x), String::new()),
            Err(e) => (self.changed.now, self.changed.failed) = (None, e),
        }
    }
    fn read(&self, said: &str) -> Result<(Fight, Breakdown), String> {
        let t = self.changed.asked.t;
        let a: Answer = serde_json::from_str(said).map_err(|_| "The answer cannot be read")?;
        let (Some(f), Some(d)) = (self.fights().and_then(|f| f.list.iter().find(|f| f.t == t)), self.breakdown.as_ref()) else { return Err("There is no such fight".into()) };
        if a.was.map(|x| whole(x, 10.)) != [f.kill, f.die] {
            return Err("This game was made by another version: make it again to change its fights".into());
        }
        let mut f = f.clone();
        let mut d = Breakdown { words: d.words.clone(), moments: d.at(t).cloned().into_iter().collect() };
        put(&mut f, &mut d, a)?;
        Ok((f, d))
    }
    /// What is changed in the fight that began at `t`.
    pub(crate) fn clicks(&self, t: Ms) -> &[Click] {
        if self.changed.asked.t == t { &self.changed.asked.clicks } else { &[] }
    }
    /// The fight that began at `t` as it was answered.
    pub(crate) fn changed(&self, t: Ms) -> Option<&(Fight, Breakdown)> {
        self.changed.now.as_ref().filter(|x| x.0.t == t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_in_words() {
        assert_eq!(["4:2", "10:whole", "9:aim"].map(Click::parse), [Some(Click::Blow(3, 2)), Some(Click::Whole(9)), Some(Click::Aim(8))]);
        assert!(["4:2", "10:whole", "9:aim"].iter().all(|s| Click::parse(s).unwrap().words() == *s));
        assert_eq!(["0:1", "11:aim", "4", "x:1", "4:"].map(Click::parse), [None; 5]);
    }
    /// What the program really writes: the same text is in its own test (`how_an_answer_is_written`).
    const ANSWER: &str = r#"{"was":[0.1,75.0],"says":"even","ours":{"after":120.0,"falls":null,"sure":null,"cut":0.0,"players":[{"p":3,"damage":0.0,"more":0.0,"whole":1000.0,"lost":200.0,"dies":null,"blows":[[0.0,0.0,"misses"],[0.0,0.0,"too late"]]}]},"theirs":{"after":75.0,"falls":null,"sure":null,"cut":0.0,"players":[{"p":8,"damage":100.0,"more":0.0,"whole":300.0,"lost":0.0,"dies":null,"blows":[[1.0,100.0,null]]},{"p":9,"damage":100.0,"more":0.0,"whole":900.0,"lost":0.0,"dies":null,"blows":[[1.0,100.0,null]]}]}}"#;
    const ME: Option<u8> = Some(2);
    /// The fight of that answer: player 3 with two blows against 8 and 9 with one each. At 2 s its word turns, before its times do.
    fn game(kill: u16) -> Replay {
        let who = |player, damage| Fighter { player, hp: 500, hp_max: 900, damage, does: Does::Fights, ready: vec![] };
        let fight = |t| Fight { t, t1: t + 1000, says: Says::Winning, lead: 0, kill, die: 750, falls: [Some(7), None], why: String::new(), back: None, turret: None, sides: [vec![who(2, 400)], vec![who(7, 100), who(8, 100)]], unseen: vec![], gone: vec![] };
        let blow = || Blow { what: "Q".into(), kind: Hurt::True, times: 100, damage: 400, raw: 400, sure: true, back: None, says: None, how: 0, notes: vec![] };
        let one = |player, n: usize| Part { player, whole: 900, blows: (0..n).map(|_| blow()).collect(), ..Default::default() };
        let parts = |t| Parts { t, sides: [Side { people: vec![one(2, 2)], ..Default::default() }, Side { people: vec![one(7, 1), one(8, 1)], ..Default::default() }] };
        let players = (0..10).map(|i| Player { name: format!("P{i}"), ..Default::default() }).collect();
        let b = write(&Meta { end: 60_000, players, ..Default::default() }, &Tables::default(), None, None, &[]);
        let b = with_fights(b, &Fights { me: ME, why_not: String::new(), list: vec![fight(1000), Fight { says: Says::Losing, ..fight(2000) }] });
        let b = with_inputs(with_breakdown(b, &Breakdown { words: vec!["how".into()], moments: vec![parts(1000), parts(2000)] }), &Inputs::default());
        let mut r = Replay::default();
        r.push(&b).unwrap();
        r.set_answers(true);
        r
    }
    fn shown(r: &Replay, t: Ms) -> crate::parts::Shown {
        r.parts(ME, t, &|p| format!("P{p}")).unwrap()
    }

    #[test]
    fn an_answer_takes_the_place_of_the_file_until_the_next_moment() {
        let mut r = game(1);
        let was = shown(&r, 1500);
        let q = r.click(ME, 1500, Click::Blow(2, 0)).unwrap();
        assert_eq!((q.t, q.clicks.clone()), (1000, vec![Click::Blow(2, 0)]));
        r.answer(q.id, Ok(ANSWER));
        let now = shown(&r, 1500);
        // (at the pace of the first 15 s it would be 75 s for them: not said, a miss could make it shorter)
        assert_eq!((now.title.as_str(), now.times.clone(), now.changed), ("What if: even", ["You kill nobody within 15 s", "They kill nobody within 15 s"].map(String::from), true));
        assert_eq!((now.sides[0].without[0].2.as_str(), now.sides[1].walls[0].lost), ("no damage in time", 200));
        assert!(!shown(&r, 2500).changed);
        r.as_it_was();
        assert_eq!(shown(&r, 1500), was);
    }
    #[test]
    fn while_the_word_turns_it_is_of_its_moment() {
        let mut r = game(1);
        assert_eq!([r.steady_fight(ME, 2100).unwrap().unwrap().t, shown(&r, 2100).t], [1000, 2000]);
        assert_eq!(r.click(ME, 2100, Click::Blow(2, 0)).unwrap().t, 2000);
    }
    #[test]
    fn everybody_in_an_answer_dies_when_they_die() {
        let mut r = game(1);
        let q = r.click(ME, 1500, Click::Blow(2, 0)).unwrap();
        // (as if everybody died, each at another time)
        let deaths = [("3", "1.2"), ("8", "2.2"), ("9", "5.2")];
        let said: Vec<String> = ANSWER.split("{\"p\":").map(|x| match deaths.iter().find(|d| x.starts_with(d.0) && x[1..].starts_with(',')) {
            Some(d) => x.replacen("\"dies\":null", &format!("\"dies\":{}", d.1), 1),
            None => x.into(),
        }).collect();
        let said = said.join("{\"p\":");
        assert_eq!(deaths.map(|d| said.matches(&format!("\"dies\":{}", d.1)).count()), [1; 3], "{said}");
        r.answer(q.id, Ok(&said));
        let s = shown(&r, 1500);
        let walls = s.sides.each_ref().map(|c| c.walls.iter().map(|w| (w.player, w.says.as_str())).collect::<Vec<_>>());
        assert_eq!(walls, [vec![(7, "dies after 2.2 s"), (8, "dies after 5.2 s")], vec![(2, "dies after 1.2 s")]]);
    }
    #[test]
    fn what_was_clicked_says_what_it_is_now() {
        let mut r = game(1);
        let half = |hits: &str| ANSWER.replace("\"p\":3,\"damage\":0.0", "\"p\":3,\"damage\":90.0").replace("[0.0,0.0,\"too late\"]", hits);
        let q = r.click(ME, 1500, Click::Blow(2, 1)).unwrap();
        r.answer(q.id, Ok(&half("[2.0,90.0,null]")));
        let me = shown(&r, 1500).sides[0].people[0].clone();
        assert_eq!((me.blows[0].says.as_str(), me.idle[0].1.as_str()), ("if ready 2 x 45", "Q (misses)"));
    }
    #[test]
    fn only_the_newest_question_is_answered() {
        let mut r = game(1);
        let old = r.click(ME, 1500, Click::Blow(2, 0)).unwrap();
        let new = r.click(ME, 1500, Click::Whole(7)).unwrap();
        r.answer(old.id, Ok(ANSWER));
        assert!(r.changed(1000).is_none());
        r.answer(new.id, Ok(ANSWER));
        assert!(r.changed(1000).is_some());
    }
    #[test]
    fn the_second_click_takes_the_first_back() {
        let mut r = game(1);
        r.click(ME, 1500, Click::Whole(7)).unwrap();
        assert_eq!(r.click(ME, 1500, Click::Whole(7)), None);
        r.click(ME, 1500, Click::Aim(7)).unwrap();
        assert_eq!(r.click(ME, 1500, Click::Aim(8)).unwrap().clicks, [Click::Aim(8)], "one side goes for one");
        assert_eq!(r.click(ME, 2500, Click::Aim(2)).unwrap().clicks, [Click::Aim(2)], "another moment starts anew");
    }
    #[test]
    fn what_does_not_fit_says_why_and_changes_nothing() {
        let why = |kill: u16, said: Result<&str, &str>| {
            let mut r = game(kill);
            let q = r.click(ME, 1500, Click::Blow(2, 0)).unwrap();
            r.answer(q.id, said);
            assert!(r.changed(1000).is_none());
            shown(&r, 1500).failed
        };
        assert_eq!(why(2, Ok(ANSWER)), "This game was made by another version: make it again to change its fights");
        assert_eq!([why(1, Ok("{}")), why(1, Err("No answer in 2 s"))], ["The answer cannot be read", "No answer in 2 s"]);
        assert_eq!(why(1, Ok(&ANSWER.replace("\"p\":9", "\"p\":10"))), "The answer is about another fight");
    }
    #[test]
    fn nobody_answers_outside_of_overseer() {
        let mut r = game(1);
        r.set_answers(false);
        assert!(r.has_parts(ME) && !r.can_ask(ME) && r.click(ME, 1500, Click::Whole(7)).is_none());
    }
}
