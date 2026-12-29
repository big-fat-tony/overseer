//! Which camps a team takes to be there: until it has seen them gone.
use crate::watchers;
use ovr_player::format::{Camp, Ms, Point, Team, UnitKind};
use ovr_player::Replay;
use ovr_scene::sight::Cover;
use std::cell::RefCell;

use ovr_player::more::CAMPS;
/// So often it is asked what the team sees.
const LOOKS: Ms = 500;
/// The great monsters stand this close to their place.
const NEAR: f64 = 2500.;
/// Two camps of a name this close to each other are at one place.
const SAME: f64 = 1000.;

fn apart(a: Point, b: Point) -> f64 {
    (f64::from(a[0]) - f64::from(b[0])).hypot(f64::from(a[1]) - f64::from(b[1]))
}

/// What each team saw, a bit for every camp's place, from the start on: worked out once.
#[derive(Default)]
pub struct Camps {
    seen: RefCell<[Vec<u32>; 2]>,
}
impl Camps {
    /// Another replay.
    pub fn forget(&self) {
        *self.seen.borrow_mut() = Default::default();
    }
    /// The camps that `team` takes to be there at `t`. What the great ones do is told to both teams. Of the others it knows what it saw: one is there
    /// from its first time on, and gone once the team saw its place empty. Who saw it die knows when it is back; who did not, only when it sees it again.
    /// The scuttle crabs walk about: they are not among them. Before all until `t` has arrived, and without the map, nobody knows: the great ones only.
    pub fn there<'a>(&self, r: &'a Replay, cover: &Cover, team: Team, t: f64) -> Vec<&'a Camp> {
        let ms = t.max(0.) as Ms;
        let Some(shown) = r.shown() else { return vec![] };
        let great: Vec<_> = r
            .units(t)
            .filter(|u| matches!(u.unit.kind, UnitKind::Dragon | UnitKind::Baron | UnitKind::Herald | UnitKind::Grub))
            .map(|u| (u.unit.kind, u.at))
            .collect();
        let stands = |c: &Camp, k: UnitKind| great.iter().any(|g| g.0 == k && (g.1[0] - f64::from(c.at[0])).hypot(g.1[1] - f64::from(c.at[1])) < NEAR);
        let up = |c: &&Camp| c.up <= ms && c.cleared.is_none_or(|x| x > ms);
        let mut out: Vec<&Camp> = shown.camps.iter().filter(up).filter(|c| ovr_player::small::great(&c.name).is_some_and(|k| stands(c, k))).collect();
        if cover.side() == 0 || r.loaded() < ms {
            return out;
        }
        let mut places: Vec<(&str, Point)> = vec![];
        for c in shown.camps.iter().filter(|c| CAMPS.contains(&c.name.as_str())) {
            if !places.iter().any(|p| p.0 == c.name && apart(p.1, c.at) < SAME) {
                places.push((&c.name, c.at));
            }
        }
        let mut all = self.seen.borrow_mut();
        let seen = &mut all[usize::from(team == Team::Red)];
        while seen.len() as Ms * LOOKS <= ms {
            let w = watchers(r, cover, team, f64::from(seen.len() as Ms * LOOKS));
            let sees = |at: Point| w.iter().any(|w| cover.sees(w, at.map(f32::from)));
            seen.push(places.iter().enumerate().filter(|p| sees(p.1 .1)).fold(0, |bits, p| bits | 1 << p.0));
        }
        for (n, place) in places.iter().enumerate() {
            let its = shown.camps.iter().filter(|c| c.name == place.0 && apart(place.1, c.at) < SAME && c.up <= ms);
            // (from one look to the last before `to`)
            let saw = |from: Ms, to: Ms| (from.div_ceil(LOOKS)..=to / LOOKS).any(|i| seen[i as usize] >> n & 1 == 1);
            out.extend(known(its, ms, saw));
        }
        out
    }
}
/// `its`: the camps of one place, one after the other. The one the team takes to be there now. `saw`: did it see the place from then until then?
fn known<'a>(its: impl Iterator<Item = &'a Camp>, now: Ms, saw: impl Fn(Ms, Ms) -> bool) -> Option<&'a Camp> {
    let mut its = its.peekable();
    let mut there = true;
    let mut last = None;
    while let Some(c) = its.next() {
        last = Some(c);
        let until = its.peek().map_or(now, |n| n.up.min(now));
        let gone = c.cleared.filter(|x| *x <= until);
        there |= saw(c.up, gone.unwrap_or(until));
        if let Some(gone) = gone {
            // (seen to die: known when it comes back)
            let died = saw(gone.saturating_sub(LOOKS), gone);
            there &= !died && !saw(gone, until);
            if died && until < now {
                there = true;
            }
        }
    }
    last.filter(|_| there)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camp up at 90 s, cleared at 100 s, back at 235 s. Does a team that looks at its place at these times take it to be there?
    fn there(looks: &[Ms], now: Ms) -> bool {
        let camp = |up, cleared| Camp { name: "gromp".into(), at: [2000, 8000], up, cleared, next: None };
        let all = [camp(90_000, Some(100_000)), camp(235_000, None)];
        let saw = |from, to| looks.iter().any(|l| from <= *l && *l <= to);
        known(all.iter().filter(|c| c.up <= now), now, saw).is_some()
    }
    #[test]
    fn it_is_there_until_seen_gone() {
        assert!(!there(&[], 89_000), "before its first time");
        assert_eq!([there(&[], 120_000), there(&[120_000], 119_000), there(&[120_000], 121_000)], [true, true, false]);
        assert!(there(&[95_000], 120_000), "seen before it died: nothing new");
    }
    #[test]
    fn who_saw_it_die_knows_when_it_is_back() {
        assert_eq!([there(&[100_000], 234_000), there(&[100_000], 236_000)], [false, true]);
    }
    #[test]
    fn who_saw_the_empty_place_does_not_know_when_it_is_back() {
        assert_eq!([there(&[120_000], 236_000), there(&[120_000, 240_000], 239_000), there(&[120_000, 240_000], 241_000)], [false, false, true]);
    }
    #[test]
    fn who_never_looked_is_told_nothing_by_its_coming_back() {
        assert_eq!([there(&[], 234_000), there(&[], 236_000)], [true, true]);
    }
}
