//! What a team knows of the other one, for the page while it shows the game with that team's eyes. `team` None: everything is shown.
use crate::more::team_of;
use crate::{ChampionNow, Replay, Score};
use ovr_format::*;

/// Who is seen to fall is seen until so shortly before.
const FALLS: Ms = 500;

impl Replay {
    /// With whose eyes the page looks. None: with everybody's.
    pub fn look_with(&mut self, team: Option<Team>) {
        self.eyes = team;
    }
    /// The team with whose eyes the page looks, if the helpers and the coach's words of the one that is followed (else of the file's own player) are
    /// those of the other team: they rest on what that team knew, so they are not shown.
    pub fn kept_from(&self, follow: Option<u8>) -> Option<Team> {
        let own = self.meta()?.pov;
        self.eyes.filter(|v| [follow.or(own), self.words_of(follow)].into_iter().flatten().any(|p| team_of(p) != *v))
    }
    /// Whom the helpers work for: the one that is followed, else the file's own player.
    pub fn helped(&self, follow: Option<u8>) -> Option<u8> {
        follow.or(self.meta()?.pov).filter(|p| self.eyes.is_none_or(|v| team_of(*p) == v))
    }
    /// Whether `team` sees a champion. A body: whether it was seen to fall.
    pub fn seen_by(&self, team: Option<Team>, c: &ChampionNow, t: Ms) -> bool {
        if team.is_none_or(|x| x == team_of(c.player)) || c.seen_by_enemy {
            return true;
        }
        c.dead && self.fell_seen(c.player, t)
    }
    /// Whether `team` sees anybody or anything: a champion, a unit, a building.
    pub fn visible_to(&self, team: Option<Team>, who: Who, t: f64) -> bool {
        let ms = t.max(0.) as Ms;
        let on = |v: &[(Ms, Ms)]| v.iter().any(|s| s.0 <= ms && ms < s.1);
        let Some(team) = team else { return true };
        if (who as usize) < PLAYERS {
            let h = who as u8;
            return team == team_of(h) || self.champion_body(h, t).is_some_and(|b| on(&b.c.seen)) || self.fallen_there(h, ms);
        }
        self.unit_body(who, t).is_none_or(|b| b.u.team == team || on(&b.u.seen[usize::from(team == Team::Red)]))
    }
    /// It lies dead where it was seen to fall.
    fn fallen_there(&self, h: u8, t: Ms) -> bool {
        let dead = |d: &(Ms, Option<Ms>)| d.0 <= t && d.1.is_none_or(|b| t < b);
        self.tables().and_then(|x| x.players.get(h as usize)).is_some_and(|p| p.dead.iter().any(dead)) && self.fell_seen(h, t)
    }
    /// Where `team` knows somebody to be: the place itself while it sees it, else that of its last look. None: it never saw it, or long ago.
    pub fn place_for(&self, team: Option<Team>, who: Who, t: f64) -> Option<[f64; 2]> {
        if self.visible_to(team, who, t) {
            return self.place_of(who, t);
        }
        let ms = t.max(0.) as Ms;
        let last = if (who as usize) < PLAYERS {
            self.last_sight(who as u8, ms)?
        } else {
            let side = usize::from(team == Some(Team::Red));
            let until = |at: f64| self.unit_body(who, at).and_then(|b| b.u.seen[side].iter().filter(|s| s.0 <= ms).map(|s| s.1.min(ms)).max());
            until(t).or_else(|| until(t - SEGMENT_MS as f64))?
        };
        self.place_of(who, last.saturating_sub(1) as f64)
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
    /// The moment to look at `h` at `t` with the eyes of `team`: `t` itself while it is seen, or was seen to fall, else the last look.
    pub fn looked_at(&self, team: Option<Team>, h: u8, t: f64) -> f64 {
        let ms = t.max(0.) as Ms;
        let known = self.known_at(team, h, ms);
        if known == ms || self.champions(t).iter().any(|c| c.player == h && self.seen_by(team, c, ms)) {
            t
        } else {
            f64::from(known)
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
        Score { kills: now.kills, deaths: now.deaths, assists: now.assists, gold: None, purse: None, ready_at, ..then }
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
        let f = write(&meta, &Tables { players, ..Default::default() }, None, None, &[Segment { champions, ..Default::default() }]);
        r.push(&with_purses(f, &Purses { of: vec![Steps::new([(0, 500), (4000, 50)]); 10] })).unwrap();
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
    fn only_the_own_team_knows_what_is_in_hand() {
        let purse = |team, t| game().score_for(team, 5, t).purse;
        assert_eq!([purse(None, 3999), purse(Some(Team::Red), 4000), purse(Some(Team::Blue), 3000)], [Some(500), Some(50), None]);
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
