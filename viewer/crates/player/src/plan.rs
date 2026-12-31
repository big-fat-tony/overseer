//! What to do now, beside the player's own champion: the headline of the coach's card. (Without the time until what comes next: "Get out now 6 s" would
//! read as six seconds to do it.)
use crate::calm::busy;
use crate::Replay;
use ovr_format::{Ms, PLACE_MS};

/// So long a headline stays when nothing follows it, so that it does not blink where the coach is silent for a moment.
const STAYS: Ms = 1000;
/// Words that are there for less than this are not read, they flash: so each stays that long. (what is to come is not asked: it would be told)
const READ: Ms = 1000;
/// From so big a fight on (`calm::busy`) there is no time to read.
const BIG: f64 = 0.5;
/// The countdown over the body says it already.
const DEAD: &str = "You are dead";

/// What there is to say at a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word<T> {
    /// This, or nothing.
    Is(Option<T>),
    /// Nothing, and what stands there goes at once: something else is more urgent.
    Hush,
}
/// May words stand there?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum May {
    Yes,
    /// No new ones, but the last may be read to its end.
    NoNew,
    No,
}
/// What stands there at the tenth of a second `t`, if there is `word` to say at each tenth: everything from its first moment on and for at least [`READ`],
/// then what there is to say by then. Asked is only what was, never what comes, and the same comes out wherever one jumps to.
pub fn held<T: PartialEq>(t: Ms, word: &mut dyn FnMut(Ms) -> Word<T>) -> Option<T> {
    let stays = READ / PLACE_MS;
    // (after the same word for twice that long nothing before it matters: the one it followed is gone, and it has stood long enough itself)
    let (mut words, mut same) = (vec![word(t)], 1);
    while words.last() != Some(&Word::Hush) && same < 2 * stays && words.len() <= t as usize {
        let before = word(t - words.len() as Ms);
        same = if words.last() == Some(&before) { same + 1 } else { 1 };
        words.push(before);
    }
    let mut now: Option<(T, Ms)> = None;
    for (i, word) in (0..).zip(words.into_iter().rev()) {
        now = match (word, now) {
            (Word::Hush, _) => None,
            (Word::Is(Some(new)), Some((old, since))) if new == old => Some((old, since)),
            (_, Some((old, since))) if i < since + stays => Some((old, since)),
            (Word::Is(new), _) => new.map(|w| (w, i)),
        };
    }
    now.map(|(w, _)| w)
}

impl Replay {
    /// The headline that stands there, see [`held`]. None while the coach has nothing to say. `may` it (`may_say`, and nothing more urgent is said)? Asked
    /// for tenths of a second up to `t`.
    pub fn headline(&self, me: u8, t: Ms, may: &mut dyn FnMut(Ms) -> May) -> Option<&str> {
        held(t / PLACE_MS, &mut |i| match may(i * PLACE_MS) {
            May::Yes => Word::Is(self.says(me, i * PLACE_MS)),
            May::NoNew => Word::Is(None),
            May::No => Word::Hush,
        })
    }
    /// Not to the dead, and nothing new in a big fight.
    pub fn may_say(&self, me: u8, t: Ms) -> May {
        let all = self.champions(f64::from(t));
        match all.iter().any(|c| c.player == me && !c.dead) {
            false => May::No,
            true if busy(&all, me) > BIG => May::NoNew,
            true => May::Yes,
        }
    }
    fn says(&self, me: u8, t: Ms) -> Option<&str> {
        let last = || self.plan(Some(me)).iter().rfind(|a| a.t1 <= t && t < a.t1 + STAYS).filter(|a| self.advice(Some(me), a.t).is_some());
        self.advice(Some(me), t).or_else(last).map(|a| a.now.as_str()).filter(|now| *now != DEAD)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_format::*;

    fn game(plan: Vec<Advice>) -> Replay {
        let coach = Coach { plan, ..Default::default() };
        let champions = (0..10).map(|_| Champion { places: Places::new(&[[5000, 5000]; 301]), ..Default::default() }).collect();
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], pov: Some(0), ..Default::default() };
        let mut tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        tables.players[0].dead = vec![(12_000, Some(20_500))];
        let mut r = Replay::default();
        r.push(&write(&meta, &tables, Some(&coach), None, &[Segment { champions, ..Default::default() }])).unwrap();
        r
    }
    fn advice(t: Ms, t1: Ms, now: &str) -> Advice {
        Advice { t, t1, now: now.into(), why: "why".into(), next: Some((t1, "the cannon wave arrives".into())), mark: Mark::None, did: None }
    }

    #[test]
    fn only_while_there_is_something_to_do() {
        let r = game(vec![advice(1000, 5000, "Back off"), advice(5500, 9000, "Play the wave"), advice(11_900, 20_000, DEAD), advice(20_000, 23_000, "Go home")]);
        let dead = |t: Ms| r.champions(f64::from(t))[0].dead;
        let says = |t: [Ms; 3]| t.map(|t| r.headline(0, t, &mut |t| if dead(t) { May::No } else { May::Yes }));
        assert_eq!(says([999, 1000, 4999]), [None, Some("Back off"), Some("Back off")]);
        assert_eq!(says([5400, 5500, 9999]), [Some("Back off"), Some("Play the wave"), Some("Play the wave")], "it does not blink");
        assert_eq!(says([10_000, 11_950, 13_000]), [None; 3], "nothing to say, and dead");
        assert_eq!(says([20_400, 20_500, 24_000]), [None, Some("Go home"), None]);
        assert_eq!([r.may_say(0, 1000), r.may_say(0, 13_000)], [May::Yes, May::No], "nor to the dead");
    }
    /// From when to when `r` has which words.
    fn runs(r: &Replay, may: &dyn Fn(Ms) -> May) -> Vec<(Ms, Ms, String)> {
        let mut runs: Vec<(Ms, Ms, String)> = vec![];
        for t in (0..12_000).step_by(20) {
            let Some(says) = r.headline(0, t, &mut |t| may(t)) else { continue };
            match runs.last_mut().filter(|x| x.1 == t && x.2 == says) {
                Some(x) => x.1 = t + 20,
                None => runs.push((t, t + 20, says.into())),
            }
        }
        runs
    }
    #[test]
    fn nothing_flashes() {
        let r = game(vec![advice(1000, 1500, "Go in"), advice(1500, 4000, "Back off"), advice(4000, 4300, "Go in"), advice(4300, 9000, "Back off")]);
        // a big fight begins twice, the second time just after the words came back
        let may = |t: Ms| if (5500..6500).contains(&t) || (6700..8000).contains(&t) { May::NoNew } else { May::Yes };
        let is = runs(&r, &may);
        let all = [(1000, 2000, "Go in"), (2000, 4000, "Back off"), (4000, 5000, "Go in"), (5000, 6000, "Back off"), (6500, 7500, "Back off"), (8000, 10_000, "Back off")];
        assert_eq!(is, all.map(|(a, b, w)| (a, b, w.to_string())), "each for a second at least");
        // jumped there, in another viewer that has shown nothing before, back and forth: the same
        let again = game(r.coach(Some(0)).plan.clone());
        for t in (0..12_000).step_by(20).rev().step_by(7) {
            let says = is.iter().find(|x| x.0 <= t && t < x.1).map(|x| x.2.as_str());
            assert_eq!(again.headline(0, t, &mut |t| may(t)), says, "{t}");
        }
        // (death or a spell that comes takes them away at once)
        let spell = |t: Ms| if (1200..1600).contains(&t) { May::No } else { May::Yes };
        assert_eq!(runs(&r, &spell)[..2], [(1000, 1200, "Go in".into()), (1600, 4000, "Back off".into())]);
    }
    /// What comes later may be anything: until then the words are the same.
    #[test]
    fn no_word_tells_what_is_to_come() {
        let r = |ends| game(vec![advice(1000, ends, "Back off"), advice(ends, 9000, "Go in")]);
        for from in [1100, 1500, 2300] {
            let until = |r: &Replay, may: &dyn Fn(Ms) -> May| (0..from).step_by(100).map(|t| r.headline(0, t, &mut |t| may(t)).map(String::from)).collect::<Vec<_>>();
            let calm = until(&r(5000), &|_| May::Yes);
            assert!(calm[10].is_some());
            assert_eq!(until(&r(from), &|_| May::Yes), calm, "another advice at {from}");
            for then in [May::No, May::NoNew] {
                assert_eq!(until(&r(5000), &|t| if t >= from { then } else { May::Yes }), calm, "{then:?} at {from}");
            }
        }
    }
}
