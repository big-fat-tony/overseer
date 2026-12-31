//! Whose colour and whose look a team has. The one place that decides it: everything drawn or written about a side asks here.
use ovr_format::Team;

/// As in the game with its usual setting: the team of the one that is followed is blue and the other one red, whichever side of the map they play
/// on. On the whole map it stays the team of the one followed last. Until somebody is followed it is the team of the replay's own player: whoever opens a game follows
/// them next, and nothing changes its colour then, nor is anything fetched in both. Only for what is shown: who sees what, and where things stand, goes by the team itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Colours {
    own: Option<Team>,
    you: Option<u8>,
    green: bool,
}
/// One's own champion: its bar, its mark on the small map, its name in the lists. A lemon yellow, away from the gold of what one earns and of the
/// monsters.
pub const OWN: &str = "#f0f04a";
pub const OWN_GREEN: &str = "#3ddc97";
impl Colours {
    /// `follow`: the number of the player that is followed, or was last in this game.
    pub fn of(follow: Option<u8>) -> Colours {
        Colours { own: follow.map(|p| if p < 5 { Team::Blue } else { Team::Red }), you: follow, green: false }
    }
    /// `last`: who was followed last in this game; `pov`: whose replay it is, if the file says so.
    pub fn in_game(last: Option<u8>, pov: Option<u8>) -> Colours {
        Colours::of(last.or(pov))
    }
    /// The side that `team` looks like: its colour, its minions and its towers.
    pub fn shown(self, team: Team) -> Team {
        match (self.turned(), team) {
            (true, Team::Blue) => Team::Red,
            (true, Team::Red) => Team::Blue,
            _ => team,
        }
    }
    /// One's own champion is green instead of yellow.
    pub fn green(self, green: bool) -> Colours {
        Colours { green, ..self }
    }
    pub fn is_green(self) -> bool {
        self.green
    }
    /// The colour of one's own champion.
    pub fn own(self) -> &'static str {
        if self.green {
            OWN_GREEN
        } else {
            OWN
        }
    }
    /// Who has the colour of one's own champion: the one that is followed, else the replay's own player.
    pub fn you(self, pov: Option<u8>) -> Option<u8> {
        self.you.or(pov)
    }
    /// The two sides have each other's colours.
    pub fn turned(self) -> bool {
        self.own == Some(Team::Red)
    }
    /// "Blue lost its tower", "Allies lost their tower".
    pub fn whose(self) -> &'static str {
        if self.own.is_some() {
            "their"
        } else {
            "its"
        }
    }
    /// What a team is called, so that no "Blue" is written in red.
    pub fn name(self, team: Team) -> &'static str {
        match (self.own, team) {
            (_, Team::Neutral) => "Nobody",
            (Some(own), _) if own == team => "Allies",
            (Some(_), _) => "Enemies",
            (None, Team::Blue) => "Blue",
            (None, Team::Red) => "Red",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Team::*;

    #[test]
    fn own_team_is_blue_on_either_side() {
        for (follow, own, other) in [(0, Blue, Red), (4, Blue, Red), (5, Red, Blue), (9, Red, Blue)] {
            let c = Colours::of(Some(follow));
            assert_eq!((c.shown(own), c.shown(other)), (Blue, Red), "{follow}");
        }
    }
    #[test]
    fn nobody_followed_goes_by_the_map() {
        let c = Colours::of(None);
        assert_eq!([Blue, Red].map(|t| (c.shown(t), c.name(t))), [(Blue, "Blue"), (Red, "Red")]);
    }
    #[test]
    fn until_somebody_is_followed_the_replays_own_player_counts() {
        let turned = |last, pov| Colours::in_game(last, pov).turned();
        assert_eq!([turned(None, Some(8)), turned(None, Some(3)), turned(Some(0), Some(8)), turned(Some(8), Some(0)), turned(None, None)], [true, false, false, true, false]);
    }
    #[test]
    fn monsters_are_nobodys() {
        assert!([None, Some(0), Some(9)].iter().all(|f| Colours::of(*f).shown(Neutral) == Neutral));
    }
    #[test]
    fn the_followed_one_is_you_and_nobody_else() {
        assert_eq!([None, Some(8)].map(|f| Colours::of(f).you(Some(2))), [Some(2), Some(8)]);
    }
    #[test]
    fn ones_own_is_yellow_until_green_is_chosen() {
        let c = Colours::of(Some(8));
        assert_eq!([c.own(), c.green(true).own(), c.green(true).green(false).own()], [OWN, OWN_GREEN, OWN]);
        assert!(c.green(true) != c && c.green(true).shown(Red) == Blue, "only that colour");
    }
    #[test]
    fn allies_are_several() {
        let lost = |follow| [Blue, Red].map(|t| format!("{} lost {}", Colours::of(follow).name(t), Colours::of(follow).whose()));
        assert_eq!((lost(None), lost(Some(8))), (["Blue lost its", "Red lost its"].map(String::from), ["Enemies lost their", "Allies lost their"].map(String::from)));
    }
    #[test]
    fn names_fit_the_colours() {
        for follow in [0, 9] {
            let c = Colours::of(Some(follow));
            for t in [Blue, Red] {
                assert_eq!(c.name(t) == "Allies", c.shown(t) == Blue);
            }
        }
    }
}
