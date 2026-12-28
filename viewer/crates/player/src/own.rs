//! The followed player's own bar: what is on them and how far they are to the next level.
use crate::more::team_of;
use crate::replay::held;
use crate::Replay;
use ovr_format::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bar<'a> {
    /// By their beginning.
    pub effects: Vec<Now<'a>>,
    /// Experience since this level began, and how much the level takes. None: not known, or there is no further level.
    pub level: Option<[i32; 2]>,
}

/// One effect, as the player knows it at that time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Now<'a> {
    /// Ready to be shown.
    pub name: &'a str,
    pub good: bool,
    pub since: Ms,
    /// Whose it is. None: not known, or the player's team did not see them as it began.
    pub by: Option<Who>,
    /// Since when it runs, when it runs out as the game says it now, and how many. None: not known. The real end is not in here: nobody knows it before.
    pub said: Option<Said>,
    /// Only for a shield: whether it held off damage as it came.
    pub blocks: Option<bool>,
}

impl Replay {
    /// The bar of `who` at `t`. None: the file has none of this player, or `team` is not theirs.
    pub fn own(&self, team: Option<Team>, who: u8, t: Ms) -> Option<Bar<'_>> {
        let own = self.own.as_ref().filter(|o| o.0.player == who && team.is_none_or(|x| x == team_of(who)))?;
        let (o, xp) = (&own.0, &own.1);
        let now = o.on[..o.on.partition_point(|e| e.t <= t)].iter().filter(|e| t < e.t1);
        let by = |e: &OnBar| e.by.filter(|w| self.visible_to(Some(team_of(who)), *w, e.t.into()));
        let said = |e: &OnBar| e.said[..e.said.partition_point(|s| s.t <= t)].last().copied();
        let one = |e: &OnBar| o.kinds.get(usize::from(e.kind)).map(|k| Now { name: &k.name, good: k.good, since: e.t, by: by(e), said: said(e), blocks: e.blocks });
        let effects = now.filter_map(one).collect();
        let level = held(xp, t).and_then(|x| {
            let next = o.levels.iter().position(|l| *l > x).filter(|n| *n > 0)?;
            Some([x - o.levels[next - 1], o.levels[next] - o.levels[next - 1]])
        });
        Some(Bar { effects, level })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar of 0. Of the enemies 6 is seen from 2 s to 5 s and 7 never.
    fn game() -> Replay {
        let e = |t, t1, kind, by| OnBar { t, t1, kind, by, said: vec![], blocks: None };
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        champions[6].seen = vec![(2000, 5000)];
        let meta = Meta { end: 30_000, players: vec![Player::default(); 10], ..Default::default() };
        let f = write(&meta, &Tables::default(), None, None, &[Segment { champions, ..Default::default() }]);
        let mut on = vec![e(3000, 7000, 0, Some(6)), e(3500, 7000, 1, Some(7)), e(3600, 7000, 9, Some(6))];
        on[0].said = vec![Said { t: 3000, until: Some(5000), count: 1 }, Said { t: 4500, until: Some(8000), count: 2 }];
        let kind = |name: &str| Kind { name: name.into(), good: false };
        let o = Own { player: 0, kinds: vec![kind("Slow"), kind("Stun")], on, xp: Steps::new([(1000, 0), (4000, 300), (9000, 700)]), levels: vec![0, 280, 660] };
        let mut r = Replay::default();
        r.push(&with_own(f, &o)).unwrap();
        r
    }
    #[test]
    fn effects_are_there_until_they_are_gone_and_one_from_the_dark_says_no_source() {
        let r = game();
        let at = |t| r.own(None, 0, t).unwrap().effects.iter().map(|l| (l.name, l.since, l.by)).collect::<Vec<_>>();
        assert_eq!(at(2999), []);
        // (the third has a name that is not in the list)
        assert_eq!(at(6999), [("Slow", 3000, Some(6)), ("Stun", 3500, None)]);
        assert_eq!(at(7000), []);
    }
    #[test]
    fn a_renewal_is_not_told_before_it_comes() {
        let r = game();
        let at = |t| r.own(None, 0, t).unwrap().effects[0].said.map(|s| (s.until, s.count));
        assert_eq!([3000, 4499, 4500].map(at), [Some((Some(5000), 1)), Some((Some(5000), 1)), Some((Some(8000), 2))]);
        assert_eq!(r.own(None, 0, 4500).unwrap().effects[1].said, None, "nothing is known of this one");
    }
    #[test]
    fn experience_counts_from_the_beginning_of_the_level() {
        let r = game();
        assert_eq!([500, 1000, 4000, 9000].map(|t| r.own(None, 0, t).unwrap().level), [None, Some([0, 280]), Some([20, 380]), None]);
    }
    #[test]
    fn only_for_the_player_themself_and_not_for_the_other_team() {
        let r = game();
        assert!(r.own(Some(Team::Blue), 0, 4000).is_some());
        assert!(r.own(Some(Team::Red), 0, 4000).is_none());
        assert!(r.own(None, 1, 4000).is_none());
        assert!(Replay::default().own(None, 0, 0).is_none(), "older files");
    }
}
