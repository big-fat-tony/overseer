//! The effects that last on a champion, as far as a team knows of them.
use crate::Replay;
use ovr_format::*;

/// When it will be gone is not in here: nobody knows it before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lasts<'a> {
    /// The game's name in small letters.
    pub name: &'a str,
    /// Since when it is on them.
    pub since: Ms,
    /// Whose it is. None: not known, or `team` did not see them as it began.
    pub by: Option<Who>,
}

impl Replay {
    pub(crate) fn lasting_names(&self) -> &[String] {
        &self.lasting.names
    }
    /// Those on everybody, of the whole game.
    pub(crate) fn all_lasting(&self) -> impl Iterator<Item = &Effect> {
        self.lasting.on.iter().flatten()
    }
    /// What is on champion `on` at `t`. `team` None: everything; else nothing while that team does not see them.
    pub fn lasting(&self, team: Option<Team>, on: u8, t: Ms) -> Vec<Lasts<'_>> {
        let there = self.visible_to(team, on.into(), t.into());
        let all = self.lasting.on.get(usize::from(on)).filter(|_| there).map_or(&[][..], |v| v);
        let now = all[..all.partition_point(|e| e.t <= t)].iter().filter(|e| t < e.t1);
        let by = |e: &Effect| e.by.filter(|w| self.visible_to(team, *w, e.t.into()));
        now.filter_map(|e| Some(Lasts { name: self.lasting.names.get(usize::from(e.name))?, since: e.t, by: by(e) })).collect()
    }
    /// The same with what was gone at most `back` ms before `t`, and since when: (what, when it was gone). What ended out of the sight of `team` it does
    /// not know.
    pub fn lasted(&self, team: Option<Team>, on: u8, t: Ms, back: Ms) -> Vec<(Lasts<'_>, Option<Ms>)> {
        let there = self.visible_to(team, on.into(), t.into());
        let all = self.lasting.on.get(usize::from(on)).filter(|_| there).map_or(&[][..], |v| v);
        let known = |e: &&Effect| t < e.t1 || t < e.t1.saturating_add(back) && self.visible_to(team, on.into(), e.t1.into());
        let now = all[..all.partition_point(|e| e.t <= t)].iter().filter(known);
        let by = |e: &Effect| e.by.filter(|w| self.visible_to(team, *w, e.t.into()));
        let one = |e: &Effect| Some((Lasts { name: self.lasting.names.get(usize::from(e.name))?, since: e.t, by: by(e) }, Some(e.t1).filter(|g| *g <= t)));
        now.filter_map(one).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Red's 6 is seen from 2 s to 5 s, and 7 never. Something burns on 0 by each of them, and 6 has a shield from 4 s to 6 s.
    fn game() -> Replay {
        seen(vec![(2000, 5000)])
    }
    /// The same with 6 seen at these times.
    fn seen(times: Vec<(Ms, Ms)>) -> Replay {
        let e = |t, t1, name, by| Effect { t, t1, name, by };
        let mut on = vec![vec![]; 10];
        on[0] = vec![e(3000, 7000, 0, Some(6)), e(3500, 7000, 0, Some(7)), e(3600, 7000, 9, Some(6))];
        on[6] = vec![e(4000, 6000, 1, Some(6))];
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        champions[6].seen = times;
        let meta = Meta { end: 30_000, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        let f = write(&meta, &Tables::default(), None, None, &[Segment { champions, ..Default::default() }]);
        r.push(&with_lasting(f, &Lasting { names: vec!["burns".into(), "shield".into()], on })).unwrap();
        r
    }
    #[test]
    fn from_its_beginning_until_it_is_gone() {
        let r = game();
        let at = |t| r.lasting(None, 6, t).len();
        assert_eq!([3999, 4000, 5999, 6000].map(at), [0, 1, 1, 0]);
        // (the third has a name that is not in the list)
        assert_eq!(r.lasting(None, 0, 4000).iter().map(|l| (l.name, l.since, l.by)).collect::<Vec<_>>(), [("burns", 3000, Some(6)), ("burns", 3500, Some(7))]);
    }
    #[test]
    fn a_team_sees_it_only_on_whom_it_sees_and_not_from_whom_if_they_were_hidden() {
        let r = game();
        let blue = |on, t| r.lasting(Some(Team::Blue), on, t);
        assert_eq!([4500, 5500].map(|t| blue(6, t).len()), [1, 0]);
        assert_eq!(r.lasting(Some(Team::Red), 6, 5500).len(), 1);
        assert_eq!(blue(0, 6000).iter().map(|l| l.by).collect::<Vec<_>>(), [Some(6), None]);
    }
    #[test]
    fn what_was_gone_a_moment_ago_and_since_when() {
        let r = game();
        let at = |team, t| r.lasted(team, 6, t, 500).iter().map(|x| (x.0.name, x.1)).collect::<Vec<_>>();
        assert_eq!([3999, 5999, 6000, 6499, 6500].map(|t| at(None, t)), [vec![], vec![("shield", None)], vec![("shield", Some(6000))], vec![("shield", Some(6000))], vec![]]);
        assert!(at(Some(Team::Blue), 6000).is_empty(), "blue does not see them any more");
    }
    #[test]
    fn what_ended_out_of_sight_is_not_told_when_they_come_back() {
        let at = |back| seen(vec![(2000, 5000), (back, 9000)]).lasted(Some(Team::Blue), 6, 6300, 500).len();
        assert_eq!([6200, 5900].map(at), [0, 1], "it ended at 6 s");
    }
    #[test]
    fn older_files_have_none() {
        assert!(Replay::default().lasting(None, 0, 0).is_empty());
    }
}
