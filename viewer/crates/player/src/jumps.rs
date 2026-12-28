//! From one use of an ability to the next, or from death to death, of one player.
use crate::more::team_of;
use crate::Replay;
use ovr_format::*;

/// A jump lands this long before it.
pub const LEAD: Ms = 1000;
/// While the replay plays, "back" soon after one goes to the one before.
const JUST: f64 = 1500.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jump {
    /// Slots as in `Cast`: Q W E R and the two summoner spells.
    Cast(u8),
    Death,
}
impl Jump {
    const ALL: [Jump; 7] = [Jump::Cast(0), Jump::Cast(1), Jump::Cast(2), Jump::Cast(3), Jump::Cast(4), Jump::Cast(5), Jump::Death];
    /// Its name in the page, which no note has.
    pub fn id(self) -> String {
        match self {
            Jump::Cast(k) => format!("#{k}"),
            Jump::Death => "#death".into(),
        }
    }
    pub fn parse(id: &str) -> Option<Jump> {
        Jump::ALL.into_iter().find(|j| j.id() == id)
    }
}

impl Replay {
    /// All that a player did of each kind, as far as the game has arrived; a kind without any is left out. With one team's eyes, of an enemy only the
    /// casts that team saw. (Everybody is told of a death.)
    pub fn jumps(&self, who: u8) -> Vec<(Jump, Vec<Ms>)> {
        let saw = |t: Ms| self.eyes.is_none_or(|v| v == team_of(who)) || self.noticed(who, t);
        let mut casts: Vec<(Ms, u8)> = self.parts.values().flat_map(|p| &p.s.casts).filter(|c| c.by == who && c.slot < SLOT_OTHER && !c.stopped && saw(c.t)).map(|c| (c.t, c.slot)).collect();
        // (one near the border of two segments is in both)
        casts.sort_unstable();
        casts.dedup();
        let died = || self.tables().and_then(|t| t.players.get(usize::from(who))).map_or(vec![], |p| p.dead.iter().map(|d| d.0).collect());
        let of = |j: Jump| match j {
            Jump::Cast(k) => casts.iter().filter(|c| c.1 == k).map(|c| c.0).collect(),
            Jump::Death => died(),
        };
        Jump::ALL.into_iter().map(|j| (j, of(j))).filter(|x| !x.1.is_empty()).collect()
    }
}
/// Where a jump to it lands.
pub fn landing(t: Ms) -> Ms {
    t.saturating_sub(LEAD)
}
/// How many of them a jump has come to by `t`: 3 is "3 of 28".
pub fn place(all: &[Ms], t: f64) -> usize {
    all.partition_point(|x| f64::from(landing(*x)) <= t + 1.)
}
/// Which one is next, or before. However close together they are, none is passed over.
pub fn step(all: &[Ms], t: f64, on: bool) -> Option<usize> {
    let n = place(all, t);
    if on {
        return (n < all.len()).then_some(n);
    }
    let now = n.checked_sub(1)?;
    if t - f64::from(landing(all[now])) >= JUST { Some(now) } else { now.checked_sub(1) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Replay {
        let cast = |by, slot, t, stopped| Cast { by, slot, t, stopped, aim: None, target: None, spell: String::new(), windup: 0, total: 0, until: None };
        // player 5 is seen for the first 10 s, and from 20.2 s on
        let champions = |t0: Ms| (0..10).map(|_| Champion { seen: vec![(t0, t0 + 10_000), (t0 + 20_200, t0 + 30_000)], ..Default::default() }).collect();
        let first = vec![cast(5, 0, 5000, false), cast(5, 0, 12_000, false), cast(5, 0, 20_000, false), cast(5, 1, 6000, true), cast(5, 50, 7000, false), cast(0, 3, 8000, false), cast(5, 0, 29_000, false)];
        let second = vec![cast(5, 0, 29_000, false), cast(5, 4, 31_000, false)];
        let segments = [(0, first), (SEGMENT_MS, second)].map(|(t0, casts)| Segment { t0, champions: champions(t0), casts, ..Default::default() });
        let meta = Meta { end: 2 * SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let mut tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        tables.players[5].dead = vec![(15_000, Some(18_000))];
        let mut r = Replay::default();
        r.push(&write(&meta, &tables, None, None, &segments)).unwrap();
        r
    }
    #[test]
    fn every_use_once_and_no_more_than_that_team_saw() {
        let mut r = game();
        let all = vec![(Jump::Cast(0), vec![5000, 12_000, 20_000, 29_000]), (Jump::Cast(4), vec![31_000]), (Jump::Death, vec![15_000])];
        assert_eq!(r.jumps(5), all, "none that was stopped, no parts of spells, none of others");
        r.look_with(Some(Team::Red));
        assert_eq!(r.jumps(5), all, "their own");
        r.look_with(Some(Team::Blue));
        assert_eq!(r.jumps(5), [(Jump::Cast(0), vec![5000, 20_000, 29_000]), (Jump::Cast(4), vec![31_000]), (Jump::Death, vec![15_000])]);
        assert_eq!(r.jumps(77), []);
    }
    #[test]
    fn none_is_passed_over() {
        // (the third half a second after the second)
        let all = [500, 10_000, 10_500, 30_000];
        assert_eq!([0., 9000., 9500., 29_000.].map(|t| step(&all, t, true)), [Some(1), Some(2), Some(3), None]);
        assert_eq!([0., 9000., 9500., 29_000.].map(|t| step(&all, t, false)), [None, Some(0), Some(1), Some(2)]);
        assert_eq!([10_900., 11_001.].map(|t| step(&all, t, false)), [Some(1), Some(2)], "a while after it: to it again");
        assert_eq!([0., 8000., 9000., 99_000.].map(|t| place(&all, t)), [1, 1, 2, 4]);
        assert_eq!((step(&[], 5., true), step(&[], 5., false)), (None, None));
    }
    #[test]
    fn a_name_for_each() {
        assert!(Jump::ALL.iter().all(|j| Jump::parse(&j.id()) == Some(*j)));
        assert_eq!(Jump::parse("Caught out"), None);
    }
}
