//! What items and runes show on a champion, as far as a team sees it.
use crate::{Lasts, Replay};
use ovr_format::*;

/// What an item or a rune leaves on somebody.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Geared<'a> {
    pub what: Lasts<'a>,
    /// Since when it is gone.
    pub gone: Option<Ms>,
    /// How many of it, and since when.
    pub many: (u16, Ms),
}
impl Replay {
    pub fn gear_names(&self) -> &[String] {
        &self.gear.names
    }
    /// What is on champion `on` at `t`, and how many of it. `team` None: everything; else nothing while that team does not see them.
    pub fn gear(&self, team: Option<Team>, on: u8, t: Ms) -> Vec<(Lasts<'_>, u16)> {
        let there = self.visible_to(team, on.into(), t.into());
        let all = self.gear.on.get(usize::from(on)).filter(|_| there).map_or(&[][..], |v| v);
        let now = all[..all.partition_point(|e| e.t <= t)].iter().filter(|e| t - e.t < e.lasts);
        let by = |e: &Worn| e.by.filter(|w| self.visible_to(team, *w, e.t.into()));
        let many = |e: &Worn| e.counts.iter().rev().find(|c| c.0 <= t - e.t).map_or(1, |c| c.1);
        now.filter_map(|e| Some((Lasts { name: self.gear.names.get(usize::from(e.name))?, since: e.t, by: by(e) }, many(e)))).collect()
    }
    /// What is on them, and what was gone at most `back` ms before `t`, and since when, as [`Replay::lasted`] says it; and how many of it, since when.
    pub fn geared(&self, team: Option<Team>, on: u8, t: Ms, back: Ms) -> Vec<Geared<'_>> {
        let there = self.visible_to(team, on.into(), t.into());
        let all = self.gear.on.get(usize::from(on)).filter(|_| there).map_or(&[][..], |v| v);
        let end = |e: &Worn| e.t.saturating_add(e.lasts);
        let known = |e: &&Worn| t < end(e) || t < end(e).saturating_add(back) && self.visible_to(team, on.into(), end(e).into());
        let by = |e: &Worn| e.by.filter(|w| self.visible_to(team, *w, e.t.into()));
        let many = |e: &Worn| e.counts.iter().rev().find(|c| c.0 <= t - e.t).map_or((1, e.t), |c| (c.1, e.t + c.0));
        let one = |e: &Worn| {
            let what = Lasts { name: self.gear.names.get(usize::from(e.name))?, since: e.t, by: by(e) };
            Some(Geared { what, gone: Some(end(e)).filter(|g| *g <= t), many: many(e) })
        };
        all[..all.partition_point(|e| e.t <= t)].iter().filter(known).filter_map(one).collect()
    }
    /// The items used in the last `back` ms: (who, what, the use). With one team's eyes only what it saw at that moment; whom it was for only if it saw them too.
    pub fn used(&self, team: Option<Team>, t: Ms, back: Ms) -> Vec<(&str, Used)> {
        let all = &self.gear.uses;
        let now = all[..all.partition_point(|u| u.t <= t)].iter().rev().take_while(|u| t - u.t < back).filter(|u| self.visible_to(team, u.by.into(), u.t.into()));
        let target = |u: &Used| u.target.filter(|w| self.visible_to(team, *w, u.t.into()));
        let one = |u: &Used| {
            let hidden = u.target.is_some() && target(u).is_none();
            Some((self.gear.names.get(usize::from(u.name))?.as_str(), Used { target: target(u), aim: u.aim.filter(|_| !hidden), ..u.clone() }))
        };
        now.filter_map(one).collect()
    }
    /// How large this champion is, 1: as usual or not known. Nobody asks for one they do not see.
    pub fn grown(&self, h: u8, t: Ms) -> f32 {
        let rows = self.sizes.get(usize::from(h)).map_or(&[][..], |v| v);
        rows[..rows.partition_point(|r| r.0 <= t)].last().map_or(1., |r| r.1 as f32 / 1000.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Red's 6 is seen from 2 s to 5 s, and 7 never. Both have something on, and use an item at 3 s.
    fn game() -> Replay {
        let worn = |t, lasts, by| Worn { t, lasts, name: 0, by, counts: vec![(0, 2), (1000, 5)] };
        let mut on = vec![vec![]; 10];
        on[6] = vec![worn(1000, 6000, Some(7))];
        on[7] = vec![worn(1000, 6000, None)];
        let used = |t, by, target| Used { t, by, name: 1, target, aim: Some([5, 5]) };
        let uses = vec![used(1000, 6, None), used(3000, 6, Some(7)), used(3000, 7, None), used(3500, 0, None)];
        let size = (0..10).map(|h| Steps::new(if h == 6 { vec![(0, 1000), (2000, 1200)] } else { vec![] })).collect();
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        champions[6].seen = vec![(2000, 5000)];
        let mut r = Replay::default();
        let file = write(&Meta { end: 30_000, ..Default::default() }, &Tables::default(), None, None, &[Segment { champions, ..Default::default() }]);
        r.push(&with_gear(file, &Gear { names: vec!["stacks".into(), "hourglass".into()], on, uses, size })).unwrap();
        r
    }
    #[test]
    fn a_recording_from_before_shows_nothing_of_it() {
        let r = Replay::default();
        assert!(r.gear(None, 0, 0).is_empty() && r.geared(None, 0, 0, 500).is_empty() && r.used(None, 0, 500).is_empty());
        assert_eq!(r.grown(0, 0), 1.);
    }
    #[test]
    fn how_many_there_are_from_beginning_to_end() {
        let r = game();
        let many = |t| r.gear(None, 6, t).iter().map(|g| g.1).collect::<Vec<_>>();
        assert_eq!([500, 1000, 1999, 2000, 6999, 7000].map(many), [vec![], vec![2], vec![2], vec![5], vec![5], vec![]]);
    }
    #[test]
    fn a_team_knows_only_what_is_on_those_it_sees() {
        let (r, blue) = (game(), Some(Team::Blue));
        assert_eq!([1500, 3000, 5000].map(|t| r.gear(blue, 6, t).len()), [0, 1, 0]);
        assert_eq!(r.gear(blue, 6, 3000)[0].0.by, None, "nor whose it is, if it did not see them");
        assert!(r.gear(blue, 7, 3000).is_empty());
        assert_eq!(r.gear(Some(Team::Red), 7, 3000).len(), 1);
    }
    #[test]
    fn what_was_on_somebody_is_known_a_little_longer_if_its_end_was_seen() {
        let r = game();
        let at = |team, t| r.geared(team, 6, t, 500).iter().map(|x| x.gone).collect::<Vec<_>>();
        assert_eq!([1500, 2500].map(|t| r.geared(None, 6, t, 0)[0].many), [(2, 1000), (5, 2000)]);
        assert_eq!([999, 3000, 7000, 7500].map(|t| at(None, t)), [vec![], vec![None], vec![Some(7000)], vec![]]);
        assert_eq!([1500, 3000, 5500].map(|t| at(Some(Team::Blue), t).len()), [0, 1, 0]);
        let mut again = game();
        again.gear.on[6][0].lasts = 500;
        assert!(again.geared(Some(Team::Blue), 6, 2000, 1000).is_empty(), "it ended before blue saw them");
        assert_eq!(again.geared(None, 6, 2000, 1000).len(), 1);
    }
    #[test]
    fn a_team_knows_only_the_items_it_saw_used() {
        let r = game();
        let who = |team, t| r.used(team, t, 4000).iter().map(|u| u.1.by).collect::<Vec<_>>();
        assert_eq!(who(None, 3500), [0, 7, 6, 6]);
        assert_eq!(who(Some(Team::Blue), 3500), [0, 6]);
        let seen = r.used(Some(Team::Blue), 3000, 100);
        assert_eq!((seen[0].0, seen[0].1.target, seen[0].1.aim), ("hourglass", None, None), "nor where one stands it did not see");
    }
    #[test]
    fn how_large_somebody_is() {
        let r = game();
        assert_eq!([1000, 2000].map(|t| r.grown(6, t)), [1., 1.2]);
        assert_eq!((r.grown(0, 1000), Replay::default().grown(0, 0)), (1., 1.));
    }
}
