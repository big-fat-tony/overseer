//! What the smaller helpers say: where an enemy was last seen, how many camps the junglers took, which key spells are up, whether a hook would
//! hit, when to go in. Only what the player's team could see counts. Everything is asked for by time alone.
mod camps;
mod hook;
mod lost;
mod spells;
mod strip;
pub use camps::{Camps, CAMPS};
pub use hook::{Hook, Throw};
pub use lost::{Lost, WALK};
pub use spells::{holds, Key};
pub use strip::Stretch;

use crate::Replay;
use ovr_format::*;

pub fn team_of(p: u8) -> Team {
    if p < 5 {
        Team::Blue
    } else {
        Team::Red
    }
}
/// The five on the other side of `me`.
pub fn foes(me: u8) -> std::ops::Range<u8> {
    if me < 5 {
        5..10
    } else {
        0..5
    }
}

impl Replay {
    /// Whether the other team sees a champion.
    pub(crate) fn in_sight(&self, h: u8, t: Ms) -> bool {
        self.champion_part(h, t).is_some_and(|c| c.seen.iter().any(|s| s.0 <= t && t < s.1))
    }
    /// The one on the side of `me` or against them who has Smite.
    pub fn jungler(&self, me: u8, against: bool) -> Option<u8> {
        let m = self.meta()?;
        (0..m.players.len() as u8)
            .filter(|p| (team_of(*p) != team_of(me)) == against)
            .find(|p| m.players[*p as usize].spells.iter().skip(4).any(|s| s.to_lowercase().contains("smite")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_format::write;

    /// Blue's Thresh and jungler Zac against red's; red's jungler is seen for 5 s, dies later unseen and comes back.
    fn game() -> Replay {
        let player = |c: &str, smite| Player {
            champion: c.into(),
            name: c.into(),
            spells: ["Q", "W", "E", "R", "Flash", if smite { "SummonerSmite.png" } else { "Dot" }].map(String::from).to_vec(),
            ..Default::default()
        };
        let players = (0..10).map(|i| player(["Ashe", "Zac", "Thresh", "Lux", "Sona"][i % 5], i % 5 == 1)).collect();
        let meta = Meta { end: 60_000, players, pov: Some(0), ..Default::default() };
        let mut tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        tables.players[6].dead = vec![(20_000, Some(40_000))];
        // the second cast is not seen
        tables.players[7].cooldowns = vec![(3000, 0, 13_000), (14_000, 0, 24_000)];
        tables.players[7].level = Steps::new([(0, 1)]);
        tables.buildings = vec![Building {
            id: 200,
            team: Team::Red,
            kind: BuildingKind::Fountain,
            lane: Lane::Base,
            at: [14_500, 14_500],
            hp: Steps::default(),
            hp_max: None,
            standing: vec![],
            target: vec![],
            strikes: Default::default(),
            starts: Default::default(),
            windups: vec![],
        }];
        let casts = crate::waits::presses(7, &tables.players[7].cooldowns);
        let part = |t0: Ms| {
            let mut champions = vec![Champion::default(); 10];
            champions[6].places = Places::new(&(0..=300).map(|i| [((t0 / 100 + i) * 10) as i16, 0]).collect::<Vec<_>>());
            (champions[6].seen, champions[7].seen) = if t0 == 0 { (vec![(1000, 6000)], vec![(2000, 8000)]) } else { (vec![], vec![]) };
            let monster = Unit {
                id: 0x4000_0001,
                kind: UnitKind::Monster,
                team: Team::Neutral,
                name: None,
                owner: None,
                born: 500,
                gone: Some(4000),
                killer: Some(6),
                legs: vec![Leg { t: 0, speed: 0, path: vec![[3000, 3000]], dash: false }],
                hp: Steps::default(),
                hp_max: Steps::default(),
                strikes: Default::default(),
                starts: Default::default(),
                slots: vec![],
                windups: vec![],
                walked: 0,
                seen: [vec![], vec![]],
            };
            let second =
                Unit { id: 0x4000_0002, gone: Some(9000), legs: vec![Leg { t: 0, speed: 0, path: vec![[8000, 8000]], dash: false }], ..monster.clone() };
            Segment { t0, champions, units: if t0 == 0 { vec![monster, second] } else { vec![] }, casts: if t0 == 0 { casts.clone() } else { vec![] }, ..Default::default() }
        };
        let camp = |name: &str, at, cleared| Camp { name: name.into(), at, up: 500, cleared: Some(cleared), next: None };
        // (the small ones die after the big one; a crab does not count)
        let shown =
            Shown { camps: vec![camp("krug", [3000, 3000], 4500), camp("red", [8000, 8000], 9000), camp("crab", [3000, 3000], 4500)], ..Default::default() };
        let said =
            |t: Ms, name: &str, tool: &str| Moment { t, t1: t + 2000, name: name.into(), detail: "why".into(), ask: None, mark: Mark::Bad, tool: tool.into() };
        let coach = Coach {
            moments: vec![
                said(5000, "Should have gone in", "trade"),
                said(9000, "They were stronger, but unseen", "trade"),
                said(9000, "Should have gone in", "review"),
            ],
            ..Default::default()
        };
        let mut r = Replay::default();
        r.push(&write(&meta, &tables, Some(&coach), Some(&shown), &[part(0), part(30_000)])).unwrap();
        r
    }

    #[test]
    fn last_seen_there_and_back_from_the_dead() {
        let r = game();
        assert_eq!((r.jungler(0, true), r.jungler(0, false), r.jungler(9, true)), (Some(6), Some(1), Some(1)));
        assert_eq!([r.lost(6, 500), r.lost(6, 3000), r.lost(6, 20_000), r.lost(6, 39_999)], [None; 4], "not seen yet, in sight, dead");
        let l = r.lost(6, 10_000).unwrap();
        assert_eq!((l.t, l.home, l.at[0].round()), (6000, false, 600.));
        let l = r.lost(6, 41_000).unwrap();
        assert_eq!((l.t, l.home, l.at), (40_000, true, [14_500.; 2]));
    }
    #[test]
    fn theirs_count_at_the_last_look() {
        let r = game();
        let n = |t: Ms| r.camp_counts(0, t).iter().map(|c| (c.player, c.n, c.known)).collect::<Vec<_>>();
        assert_eq!(n(500), [(1, 0, 500)], "never seen");
        assert_eq!((n(4400)[1], n(5000)[1], n(12_000)[1]), ((6, 0, 4400), (6, 1, 5000), (6, 1, 6000)));
        assert_eq!([8999, 9000, 12_000].map(|t| r.camps_taken(6, t)), [1, 2, 2], "one that is taken later does not count yet");
    }
    #[test]
    fn a_cast_nobody_saw_is_not_known() {
        let r = game();
        let q = |t: Ms| r.keys(7, t).first().map(|k| (k.slot, k.left));
        assert_eq!([q(2500), q(3000), q(12_000), q(15_000)], [None, Some((0, 10_000)), Some((0, 1000)), Some((0, 0))]);
        assert!(r.keys(5, 15_000).is_empty(), "level not known, never seen to cast");
    }
    #[test]
    fn the_coachs_stretches() {
        let r = game();
        assert_eq!(r.stretches(0).iter().map(|s| (s.t, s.go)).collect::<Vec<_>>(), [(5000, true), (9000, false)]);
        assert!(r.stretches(3).is_empty(), "about somebody else");
        // what comes later is not told, nor how it ends
        let until = |t: Ms| r.stretches_until(0, t).iter().map(|s| (s.t, s.t1, s.mark)).collect::<Vec<_>>();
        assert_eq!(until(7999), [], "it may be over at once");
        assert_eq!(until(8000), [(5000, 7000, Mark::None)], "what came of it is still counted");
        let first = r.stretches(0)[0];
        assert_eq!(until(9000), [(5000, first.t1, first.mark)]);
        assert_eq!(r.lane(0, 95_000), (90_000, 14 * 60_000), "when it will end is not known");
    }
}
