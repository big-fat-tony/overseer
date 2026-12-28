//! The followed player against the one who plays the same lane: gold, level and creep score. The rule and the words are those of the in-game review.
//! The opponent's level and creep score are those of the last moment the player's team had them in sight, as on the game's scoreboard. The gold is
//! everybody's own at this moment, from the replay: nobody sees the enemies' in a game.
use crate::more::team_of;
use crate::Replay;
use ovr_format::*;

/// Gold differences under this are no lead.
const EVEN: i32 = 50;

/// Who is ahead by how much; above 0: the followed player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Matchup {
    pub foe: u8,
    /// Earned so far, spent or not, at this moment. None: not known, or with one team's eyes.
    pub gold: Option<i32>,
    /// Two against two; None but in the bottom lane.
    pub two: Option<i32>,
    /// (levels, creep score) as last seen, and how long ago that was; None: not seen yet.
    pub seen: Option<(i32, i32, Ms)>,
}

impl Replay {
    /// None: nobody is followed, or the file does not say who plays where (it says so last).
    pub fn matchup(&self, follow: Option<u8>, t: Ms) -> Option<Matchup> {
        let me = self.helped(follow)?;
        let role = |p: u8| self.ranks().of.iter().find(|r| r.player == p).map(|r| r.role.as_str());
        let mine = role(me)?;
        let at = |role_of: &str, foe: bool| (0..10).find(|p| (team_of(*p) != team_of(me)) == foe && role(*p) == Some(role_of));
        let foe = at(mine, true)?;
        let ahead = |a: u8, b: u8| self.eyes.is_none().then_some(self.score(a, t).gold? - self.score(b, t).gold?);
        let two = || Some(ahead(at("bot", false)?, at("bot", true)?)? + ahead(at("support", false)?, at("support", true)?)?);
        let seen = self.last_sight(foe, t).and_then(|then| {
            let (a, b) = (self.score(me, t), self.score(foe, then));
            Some((a.level? - b.level?, a.cs as i32 - b.cs as i32, t - then))
        });
        Some(Matchup { foe, gold: ahead(me, foe), two: ["bot", "support"].contains(&mine).then(two).flatten(), seen })
    }
}

/// One role: who of the two earned more. The rule and the words are those of the followed player's own lane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lane {
    /// "Top"
    pub role: &'static str,
    pub blue: u8,
    pub red: u8,
    /// The followed player's own.
    pub mine: bool,
    /// The team that earned more, and "1,250". None: even.
    pub ahead: Option<(Team, String)>,
}
const ROLES: [(&str, &str); 5] = [("top", "Top"), ("the jungle", "Jungle"), ("mid", "Mid"), ("bot", "Bot"), ("support", "Support")];

impl Replay {
    /// All five side by side. Empty where `matchup` knows no gold: with one team's eyes, or in a file that does not say who plays where.
    pub fn lanes(&self, follow: Option<u8>, t: Ms) -> Vec<Lane> {
        let Some(me) = self.helped(follow).filter(|_| self.eyes.is_none()) else { return vec![] };
        let of = |team: Team, role: &str| self.ranks().of.iter().find(|r| team_of(r.player) == team && r.role == role).map(|r| r.player);
        let one = |(role, words): (&str, &'static str)| {
            let (blue, red) = (of(Team::Blue, role)?, of(Team::Red, role)?);
            let gold = self.score(blue, t).gold? - self.score(red, t).gold?;
            let team = if gold > 0 { Team::Blue } else { Team::Red };
            Some(Lane { role: words, blue, red, mine: [blue, red].contains(&me), ahead: (gold.abs() >= EVEN).then(|| (team, thousands(gold))) })
        };
        ROLES.into_iter().filter_map(one).collect()
    }
}

/// One part of the line: what it says, and whether that is a lead.
pub type Part = (String, Option<bool>);

/// 2625: "2,625"
fn thousands(v: i32) -> String {
    let v = v.abs();
    if v < 1000 { v.to_string() } else { format!("{},{:03}", v / 1000, v % 1000) }
}
fn part(v: i32, before: &str, words: String) -> Part {
    (format!("{before}{}{words}", if v > 0 { '+' } else { '\u{2212}' }), Some(v > 0))
}
impl Matchup {
    /// Levels and creep score; what is even is left out.
    pub fn level_and_cs(&self) -> Vec<Part> {
        let Some((level, cs, _)) = self.seen else { return vec![("Level and CS not known yet".into(), None)] };
        let mut out = vec![];
        if level != 0 {
            out.push(part(level, "", format!("{} level{}", level.abs(), if level.abs() == 1 { "" } else { "s" })));
        }
        if cs != 0 {
            out.push(part(cs, "", format!("{} CS", cs.abs())));
        }
        if out.is_empty() {
            out.push(("Level and CS even".into(), None));
        }
        out
    }
    /// The gold, and in the bottom lane that of two against two.
    pub fn gold_words(&self) -> Vec<Part> {
        let own = self.gold.map(|g| if g.abs() < EVEN { ("Gold even".into(), None) } else { part(g, "", format!("{} gold", thousands(g))) });
        let two = self.two.filter(|g| g.abs() >= EVEN).map(|g| part(g, "2v2 ", format!("{} gold", thousands(g))));
        own.into_iter().chain(two).collect()
    }
    /// How long ago the opponent was in sight; empty: now.
    pub fn age(&self) -> String {
        match self.seen {
            Some((_, _, ms)) if ms >= 60_000 => format!("seen {}:{:02} ago", ms / 60_000, ms / 1000 % 60),
            Some((_, _, ms)) if ms >= 1000 => format!("seen {} s ago", ms / 1000),
            _ => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Player 0 is top against player 5, who is in sight for the first 5 s and has a level and a minion more at 9 s. 3 and 4 against 8 and 9 below.
    fn game() -> Replay {
        let gold = |a: i32, b: i32| PlayerTable { level: Steps::new([(0, 1)]), gold: Steps::new([(0, a), (9000, b)]), ..Default::default() };
        let mut players = vec![gold(500, 500); 10];
        players[0] = PlayerTable { level: Steps::new([(0, 1), (3000, 3)]), minions: vec![3000], ..gold(500, 900) };
        players[5] = PlayerTable { level: Steps::new([(0, 1), (9000, 2)]), minions: vec![1000, 2000, 9000], ..gold(500, 1000) };
        (players[3], players[4]) = (gold(500, 3125), gold(500, 700));
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        champions[5].seen = vec![(1500, 5000)];
        let role = |p: u8| ["top", "the jungle", "mid", "bot", "support"][usize::from(p) % 5].to_string();
        let ranks = Ranks { of: (0..10).map(|player| ForRank { player, role: role(player), ..Default::default() }).collect() };
        let meta = Meta { end: 30_000, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        r.push(&with_ranks(write(&meta, &Tables { players, ..Default::default() }, None, None, &[Segment { champions, ..Default::default() }]), &ranks)).unwrap();
        r
    }
    fn said(m: &Matchup) -> String {
        m.level_and_cs().into_iter().chain(m.gold_words()).map(|p| p.0).collect::<Vec<_>>().join(" | ")
    }
    #[test]
    fn the_opponent_is_as_last_seen_and_the_gold_of_now() {
        let r = game();
        let at = |t| r.matchup(Some(0), t).unwrap();
        assert_eq!(at(1000), Matchup { foe: 5, gold: Some(0), two: None, seen: None });
        assert_eq!(at(4000).seen, Some((2, -1, 0)));
        // (the level and the minion of 9 s are not known; the gold is)
        assert_eq!(at(10_000), Matchup { foe: 5, gold: Some(-100), two: None, seen: Some((2, -1, 5000)) });
        assert_eq!((said(&at(10_000)).as_str(), at(10_000).age().as_str()), ("+2 levels | \u{2212}1 CS | \u{2212}100 gold", "seen 5 s ago"));
        assert_eq!(said(&at(1000)), "Level and CS not known yet | Gold even");
    }
    #[test]
    fn two_against_two_in_the_bottom_lane() {
        let r = game();
        assert_eq!(said(&r.matchup(Some(3), 10_000).unwrap()), "Level and CS not known yet | +2,625 gold | 2v2 +2,825 gold");
        assert_eq!([4, 2].map(|p| r.matchup(Some(p), 10_000).unwrap().two), [Some(2825), None]);
    }
    #[test]
    fn every_role_and_who_earned_more() {
        let mut r = game();
        let all = r.lanes(Some(8), 10_000);
        assert_eq!(
            all.iter().map(|l| (l.role, l.blue, l.red, l.mine)).collect::<Vec<_>>(),
            [("Top", 0, 5, false), ("Jungle", 1, 6, false), ("Mid", 2, 7, false), ("Bot", 3, 8, true), ("Support", 4, 9, false)]
        );
        let (blue, red) = (|s: &str| Some((Team::Blue, s.into())), |s: &str| Some((Team::Red, s.into())));
        assert_eq!(all.into_iter().map(|l| l.ahead).collect::<Vec<_>>(), [red("100"), None, None, blue("2,625"), blue("200")]);
        r.eyes = Some(Team::Blue);
        assert!(r.lanes(Some(3), 10_000).is_empty(), "nobody sees the enemies' gold in a game");
    }
    #[test]
    fn with_one_teams_eyes_no_gold_of_theirs_and_nothing_for_the_others() {
        let mut r = game();
        r.eyes = Some(Team::Blue);
        let m = r.matchup(Some(3), 10_000).unwrap();
        assert_eq!((m.gold, m.two), (None, None));
        assert_eq!(r.matchup(Some(5), 10_000), None);
    }
    #[test]
    fn a_file_without_roles_says_nothing() {
        let mut r = game();
        r.ranks = Ranks::default();
        assert_eq!(r.matchup(Some(0), 10_000), None);
    }
}
