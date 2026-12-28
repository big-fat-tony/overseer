//! What to do now, beside the player's own champion: the headline of the coach's card. (Without the time until what comes next: "Get out now 6 s" would
//! read as six seconds to do it.)
use crate::calm::busy;
use crate::Replay;
use ovr_format::{Ms, PLACE_MS};

/// So long a headline stays when nothing follows it, so that it does not blink where the coach is silent for a moment.
const STAYS: Ms = 1000;
/// Words that are there for less than this are not read, they flash: then rather none at all.
const READ: Ms = 1000;
/// From so big a fight on (`calm::busy`) there is no time to read.
const BIG: f64 = 0.5;
/// The countdown over the body says it already.
const DEAD: &str = "You are dead";

/// What is `there` at the tenth of a second `t`: is it there long enough, all in all, to be read? Looks a second back and ahead.
pub fn long_enough(t: Ms, there: &mut dyn FnMut(Ms) -> bool) -> bool {
    // (one more: what is asked at another moment of the same tenth may differ at both ends)
    let most = READ / PLACE_MS + 1;
    let before = (1..most).take_while(|&i| i <= t && there(t - i)).count() as Ms;
    before + 1 + (1..most - before).take_while(|&i| there(t + i)).count() as Ms >= most
}

impl Replay {
    /// The headline, if it is there long enough to be read: then from its first moment on. None while the coach has nothing to say. `free`: may it stand
    /// there at that moment (`may_say`, and nothing more urgent is said)? Asked for tenths of a second up to one before and after `t`.
    pub fn headline(&self, me: u8, t: Ms, free: &mut dyn FnMut(Ms) -> bool) -> Option<&str> {
        let t = t / PLACE_MS;
        let says = self.says(me, t * PLACE_MS)?;
        let mut there = |i: Ms| self.says(me, i * PLACE_MS) == Some(says) && free(i * PLACE_MS);
        if !there(t) {
            return None;
        }
        long_enough(t, &mut there).then_some(says)
    }
    /// Not to the dead, and not in a big fight.
    pub fn may_say(&self, me: u8, t: Ms) -> bool {
        let all = self.champions(f64::from(t));
        all.iter().any(|c| c.player == me && !c.dead) && busy(&all, me) <= BIG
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
        let says = |t: [Ms; 3]| t.map(|t| r.headline(0, t, &mut |t| !dead(t)));
        assert_eq!(says([999, 1000, 4999]), [None, Some("Back off"), Some("Back off")]);
        assert_eq!(says([5400, 5500, 9999]), [Some("Back off"), Some("Play the wave"), Some("Play the wave")], "it does not blink");
        assert_eq!(says([10_000, 11_950, 13_000]), [None; 3], "nothing to say, and dead");
        assert_eq!(says([20_400, 20_500, 24_000]), [None, Some("Go home"), None]);
        assert!(r.may_say(0, 1000) && !r.may_say(0, 13_000), "nor to the dead");
    }
    #[test]
    fn nothing_flashes() {
        let r = game(vec![advice(1000, 1500, "Go in"), advice(1500, 4000, "Back off"), advice(4000, 4500, "Go in"), advice(4500, 5000, "Back off"), advice(5000, 9000, "Back off")]);
        // a spell comes twice, with half a second between, and the second is over just before the end
        let free = |t: Ms| !(5500..6000).contains(&t) && !(6500..8000).contains(&t);
        let mut runs: Vec<(Ms, Ms, &str)> = vec![];
        for t in (0..12_000).step_by(20) {
            let Some(says) = r.headline(0, t, &mut |t| free(t)) else { continue };
            match runs.last_mut().filter(|x| x.1 == t && x.2 == says) {
                Some(x) => x.1 = t + 20,
                None => runs.push((t, t + 20, says)),
            }
        }
        assert_eq!(runs, [(1500, 4000, "Back off"), (8000, 10_000, "Back off")], "from their first moment on, or not at all");
        // jumped there, in another viewer that has shown nothing before, back and forth: the same
        let again = game(r.coach(Some(0)).plan.clone());
        for t in (0..12_000).step_by(20).rev().step_by(7) {
            let says = runs.iter().find(|x| x.0 <= t && t < x.1).map(|x| x.2);
            assert_eq!(again.headline(0, t, &mut |t| free(t)), says, "{t}");
        }
    }
}
