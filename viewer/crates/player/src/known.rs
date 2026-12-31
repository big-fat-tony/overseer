//! What a team knows of the other one, for the page while it shows the game with that team's eyes. `team` None: everything is shown.
use crate::more::team_of;
use crate::{BuildingNow, ChampionNow, Replay, Score, UnitNow};
use ovr_format::*;

/// Who is seen to fall is seen until so shortly before.
const FALLS: Ms = 500;

impl Replay {
    /// With whose eyes the page looks. None: with everybody's.
    pub fn look_with(&mut self, team: Option<Team>) {
        self.eyes = team;
    }
    pub fn looking(&self) -> Option<Team> {
        self.eyes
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
    /// Whether `team` sees somebody all the time from `from` to `to`, without a gap however short.
    pub fn visible_all_along(&self, team: Option<Team>, who: Who, from: f64, to: f64) -> bool {
        let mut t = from;
        while t < to {
            if !self.visible_to(team, who, t) {
                return false;
            }
            let ms = t.max(0.) as Ms;
            let end = |v: &[(Ms, Ms)]| v.iter().filter(|s| s.0 <= ms && ms < s.1).map(|s| s.1).max();
            let end = match u8::try_from(who).ok().filter(|h| usize::from(*h) < PLAYERS) {
                Some(h) => self.champion_body(h, t).and_then(|b| end(&b.c.seen)),
                None => self.unit_body(who, t).and_then(|b| end(&b.u.seen[usize::from(team == Some(Team::Red))])),
            };
            // (who is seen without a time of it is one of their own, or has fallen in sight: they are asked about again a moment later)
            t = end.map_or(t + PLACE_MS as f64, f64::from);
        }
        self.visible_to(team, who, to)
    }
    /// The champion a building shoots at, if `team` sees it. `all`: `champions(t)`.
    pub fn shot_at<'a, 'b>(&self, b: &BuildingNow, all: &'a [ChampionNow<'b>], team: Option<Team>, t: Ms) -> Option<&'a ChampionNow<'b>> {
        all.iter().find(|c| b.target == Some(c.player.into()) && !c.dead && self.seen_by(team, c, t))
    }
    /// Damage of the last `back` milliseconds to be written over the heads: `me`'s, or without one that of whoever `team` is. With one team's eyes
    /// only on what is there for them (`there`): on one out of sight it would show where they went.
    pub fn numbers(&self, t: f64, back: Ms, team: Option<Team>, me: Option<u8>, there: impl Fn(Who) -> bool) -> impl Iterator<Item = &Hit> {
        let wanted = move |p: Who| me.map_or_else(|| (p as usize) < PLAYERS && team.is_none_or(|t| t == team_of(p as u8)), |m| Who::from(m) == p);
        self.hits(t, back).iter().filter(move |h| (wanted(h.by) || wanted(h.to)) && (team.is_none() || there(h.to)))
    }
    /// The units `team` sees, on both maps.
    pub fn units_for(&self, team: Option<Team>, t: f64) -> impl Iterator<Item = UnitNow<'_>> {
        // (the crystals around a turret are only in the 3D picture)
        self.units(t).filter(|u| !u.unit.crystals()).filter(move |u| team.is_none_or(|x| u.seen[usize::from(x == Team::Red)]))
    }
    /// The pings `team` hears: its own.
    pub fn pings_for(&self, team: Option<Team>, t: f64, back: Ms) -> impl Iterator<Item = &Ping> {
        self.pings(t, back).filter(move |g| team.is_none_or(|x| x == team_of(g.by)))
    }
    /// The camps that are gone, and when they come back. What the great ones do is told to both teams. Of the others a team would
    /// know it only of those it saw fall, which the replay does not say: nothing.
    pub fn gone_for(&self, team: Option<Team>, t: Ms) -> impl Iterator<Item = (&Camp, Ms)> {
        self.gone(t).filter(move |c| team.is_none() || crate::small::great(&c.0.name).is_some())
    }
    /// Who has a new level since less than `back` milliseconds: (player, since when, which). Only of those who are there for the team (`there`).
    pub fn levels(&self, all: &[ChampionNow], t: f64, back: Ms, there: impl Fn(Who) -> bool) -> Vec<(u8, Ms, i32)> {
        let new = |c: &ChampionNow| self.level_since(c.player, t as Ms).filter(|l| l.1 > 1 && t - f64::from(l.0) < f64::from(back)).map(|l| (c.player, l.0, l.1));
        all.iter().filter(|c| !c.dead && there(c.player.into())).filter_map(new).collect()
    }
    /// The gold `p` got in the last `back` milliseconds. Of the other team nobody is told.
    pub fn gold_for(&self, team: Option<Team>, p: u8, t: f64, back: Ms) -> &[Gold] {
        if team.is_none_or(|x| x == team_of(p)) { self.gold(p, t, back) } else { &[] }
    }
    /// Where that gold is written: over what it was paid for, where `team` saw it last if it went just out of sight. None if that has no place, or `team` did
    /// not see it go: it would show where.
    pub fn paid_at(&self, team: Option<Team>, g: &Gold) -> Option<[f64; 2]> {
        let t = f64::from(g.t);
        if self.visible_to(team, g.on, t) {
            return self.whereabouts(g.on, t);
        }
        self.place_for(team, g.on, t).filter(|_| self.visible_to(team, g.on, t - f64::from(FALLS)))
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
        let casts = crate::waits::presses(5, &players[5].cooldowns);
        let meta = Meta { end: 30_000, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        let f = write(&meta, &Tables { players, ..Default::default() }, None, None, &[Segment { champions, casts, ..Default::default() }]);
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
    /// Blue's 0 hurts red's 5 at 4 s, while he is in sight, and at 9 s; red's 6 hurts 5 too. A blue turret shoots at 5 all the time.
    fn struck() -> Replay {
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        champions[5].seen = vec![(0, 5000)];
        let turret = Building {
            id: 0x4000_2000,
            team: Team::Blue,
            kind: BuildingKind::Outer,
            lane: Lane::Mid,
            at: [900, 500],
            hp: Steps::default(),
            hp_max: None,
            standing: vec![],
            target: vec![(0, Some(5))],
            strikes: Marks::default(),
            starts: Marks::default(),
            windups: vec![],
        };
        let hit = |t, by| Hit { t, by, to: 5, amount: 50, kind: Hurt::Magic, crit: false };
        let shown = Shown { hits: vec![hit(4000, 0), hit(9000, 0), hit(9000, 6)], ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default(); 10], buildings: vec![turret], ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &tables, None, Some(&shown), &[Segment { champions, ..Default::default() }])).unwrap();
        r
    }
    const BLUE: Option<Team> = Some(Team::Blue);
    #[test]
    fn no_line_from_a_turret_to_one_out_of_sight() {
        let r = struck();
        let line = |team, t: Ms| {
            let all = r.champions(t.into());
            let b = r.buildings(t).next().unwrap();
            r.shot_at(&b, &all, team, t).map(|c| c.player)
        };
        assert_eq!([line(BLUE, 4100), line(BLUE, 9100), line(None, 9100), line(Some(Team::Red), 9100)], [Some(5), None, Some(5), Some(5)]);
    }
    #[test]
    fn no_damage_number_on_one_out_of_sight() {
        let r = struck();
        let n = |team, me, t: f64| r.numbers(t, 900, team, me, |w| r.visible_to(team, w, t)).count();
        assert_eq!([n(BLUE, Some(0), 4100.), n(BLUE, Some(0), 9100.), n(BLUE, None, 9100.)], [1, 0, 0]);
        // everybody's eyes: his own, or all of them; red's: also what red did to its own
        assert_eq!([n(None, Some(0), 9100.), n(None, None, 9100.), n(Some(Team::Red), None, 9100.)], [1, 2, 2]);
    }
    /// Blue's 0 is paid for red's 5 at 4 s and at 9 s, and for two monsters: one blue sees, one it does not. Red's 5 is somewhere else soon after blue saw him last.
    #[test]
    fn gold_is_not_written_where_nobody_looked() {
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        (champions[0].places, champions[5].seen) = (Places::new(&[[100, 100]; 301]), vec![(0, 5000)]);
        champions[5].places = Places::new(&(0..=300).map(|i| if i <= 50 { [500, 500] } else { [900, 500] }).collect::<Vec<_>>());
        let monster = |id, seen: &[(Ms, Ms)]| Unit { id, gone: Some(9000), ..crate::twins::monster(0, seen) };
        let units = vec![monster(0x4000_3000, &[(0, 9000)]), monster(0x4000_3001, &[])];
        let shown = Shown { gold: vec![vec![], vec![Gold { t: 9000, on: 5, tenths: 3000 }]], ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables { players: vec![PlayerTable::default(); 10], ..Default::default() }, None, Some(&shown), &[Segment { champions, units, ..Default::default() }])).unwrap();
        let at = |team, on, t| r.paid_at(team, &Gold { t, on, tenths: 3000 });
        let (five, monster) = (Some([500., 500.]), Some([700., 700.]));
        assert_eq!([at(BLUE, 5, 4000), at(BLUE, 5, 5300), at(BLUE, 5, 9000), at(None, 5, 9000)], [five, five, None, Some([900., 500.])]);
        assert_eq!([at(BLUE, 0x4000_3000, 9000), at(BLUE, 0x4000_3001, 9000), at(None, 0x4000_3001, 9000)], [monster, None, monster]);
        assert_eq!([BLUE, Some(Team::Red), None].map(|team| r.gold_for(team, 1, 9100., 900).len()), [1, 0, 1], "what the others get is told to nobody");
    }
    #[test]
    fn who_follows_one_of_the_others_gets_no_help_of_theirs() {
        let mut r = game();
        let of = |r: &Replay| [r.helped(Some(0)), r.helped(Some(5)), r.helped(None)];
        assert_eq!(of(&r), [Some(0), Some(5), None], "nobody's eyes");
        r.look_with(BLUE);
        assert_eq!(of(&r), [Some(0), None, None]);
        r.look_with(Some(Team::Red));
        assert_eq!(of(&r), [None, Some(5), None]);
    }
}
