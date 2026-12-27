//! What a team knows of the other one, for the page while it shows the game with that team's eyes. `team` None: everything is shown.
use crate::more::team_of;
use crate::{ChampionNow, Replay, Score};
use ovr_format::*;

/// Who is seen to fall is seen until so shortly before.
const FALLS: Ms = 500;

impl Replay {
    /// Whether `team` sees a champion. A body: whether it was seen to fall.
    pub fn seen_by(&self, team: Option<Team>, c: &ChampionNow, t: Ms) -> bool {
        if team.is_none_or(|x| x == team_of(c.player)) || c.seen_by_enemy {
            return true;
        }
        c.dead && self.fell_seen(c.player, t)
    }
    /// Whether the other team saw the last death of `h`.
    pub fn fell_seen(&self, h: u8, t: Ms) -> bool {
        let died = self.tables().and_then(|x| x.players.get(h as usize)?.dead.iter().rev().find(|d| d.0 <= t)).map(|d| d.0);
        died.is_some_and(|d| self.last_sight(h, d).is_some_and(|l| l + FALLS >= d))
    }
    /// The last moment `team` saw `h`: `t` itself while it does, 0: not yet.
    pub fn known_at(&self, team: Option<Team>, h: u8, t: Ms) -> Ms {
        if team.is_none_or(|x| x == team_of(h)) {
            t
        } else {
            self.last_sight(h, t).unwrap_or(0)
        }
    }
    /// What a team can write down of a player: kills are told to all; level, items and creep score are those of the last look; of a spell only a cast
    /// that was seen; gold is never told.
    pub fn score_for(&self, team: Option<Team>, h: u8, t: Ms) -> Score {
        let now = self.score(h, t);
        if team.is_none_or(|x| x == team_of(h)) {
            return now;
        }
        let then = self.score(h, self.known_at(team, h, t));
        let ready_at = std::array::from_fn(|slot| self.cast_seen(h, slot as u8, t));
        Score { kills: now.kills, deaths: now.deaths, assists: now.assists, gold: None, ready_at, ..then }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Red's first player is seen for the first 5 s; at 9 s he has a level, an item, a minion and a cast more, at 12 s he dies unseen.
    fn game() -> Replay {
        let mut players = vec![PlayerTable::default(); 10];
        players[5] = PlayerTable {
            level: Steps::new([(0, 1), (4000, 2), (9000, 3)]),
            gold: Steps::new([(0, 500), (9000, 900)]),
            items: vec![(1000, 0, Some(1055), 1), (9000, 1, Some(1001), 1)],
            minions: vec![3000, 9000],
            cooldowns: vec![(4000, 0, 14_000), (9000, 1, 20_000)],
            dead: vec![(12_000, Some(20_000))],
            ..Default::default()
        };
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        champions[5].seen = vec![(0, 5000)];
        let meta = Meta { end: 30_000, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables { players, ..Default::default() }, None, None, &[Segment { champions, ..Default::default() }])).unwrap();
        r
    }
    #[test]
    fn a_team_knows_the_last_look() {
        let r = game();
        let s = r.score_for(Some(Team::Blue), 5, 10_000);
        assert_eq!((s.level, s.cs, s.items[0], s.items[1], s.gold), (Some(2), 1, Some(1055), None, None));
        assert_eq!([s.ready_at[0], s.ready_at[1]], [Some(14_000), None], "the second cast was not seen");
        for all in [None, Some(Team::Red)] {
            assert_eq!(r.score_for(all, 5, 10_000), r.score(5, 10_000));
        }
        assert_eq!([r.known_at(Some(Team::Blue), 5, 3000), r.known_at(Some(Team::Blue), 5, 10_000)], [3000, 5000]);
    }
    #[test]
    fn a_body_nobody_saw_fall_is_not_shown() {
        let r = game();
        let seen = |team, t: Ms| r.seen_by(team, r.champions(t.into()).iter().find(|c| c.player == 5).unwrap(), t);
        assert_eq!(
            [seen(Some(Team::Blue), 3000), seen(Some(Team::Blue), 13_000), seen(Some(Team::Red), 13_000), seen(None, 13_000)],
            [true, false, true, true]
        );
    }
}
