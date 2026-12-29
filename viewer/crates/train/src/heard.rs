//! Which sounds of the shots begin at what moment, and from where.
pub use ovr_league::sounds::Kind;

use crate::book::Shot;
use crate::farm::Farm;
use crate::game::Game;
use crate::moment::{Came, Drill};
use crate::shot::Live;
use crate::At;

/// One sound that begins.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard<'a> {
    pub kind: Kind,
    /// None: the player's Flash.
    pub shot: Option<&'a Shot>,
    /// Where it comes from.
    pub at: At,
}
fn of(l: &Live, hit: Option<f64>, me: At, since: f64, now: f64) -> Vec<Heard<'_>> {
    let leaves = if l.flies() { l.leaves() } else { l.goes };
    let lands = (!l.flies()).then_some(l.ends);
    let all = [(Kind::Cast, Some(l.begins), l.from), (Kind::Flight, Some(leaves), l.from), (Kind::Land, lands, l.to), (Kind::Hit, hit, me)];
    all.into_iter().filter(|x| x.1.is_some_and(|t| t > since && t <= now)).map(|(kind, _, at)| Heard { kind, shot: Some(&l.shot), at }).collect()
}
/// The shots of a round of last hitting.
pub fn heard_farm(g: &Farm, since: f64) -> Vec<Heard<'_>> {
    let of = |l, hit| of(l, hit, g.fight.me.walk.at, since, g.now());
    g.under.iter().flat_map(|u| of(&u.live, None)).chain(g.past.iter().flat_map(|p| of(&p.live, p.hit))).collect()
}
/// What began after `since`, until now.
pub fn heard(g: &Game, since: f64) -> Vec<Heard<'_>> {
    let of = |l, hit| of(l, hit, g.me.at, since, g.now());
    // (a key goes down between two moments, so it counts from the one before)
    let flash = g.blinks.iter().filter(|b| (since..g.now()).contains(&f64::from(b.0))).map(|b| Heard { kind: Kind::Cast, shot: None, at: b.1 });
    g.under.iter().flat_map(|u| of(&u.live, None)).chain(g.past.iter().flat_map(|p| of(&p.live, p.hit))).chain(flash).collect()
}

/// The same of a shot that once hit the player: `shot` is what the book has of it. `news`: what came of it, if that was just now.
pub fn heard_again<'a>(d: &Drill, shot: &'a Shot, since: f64, news: Option<Came>) -> Vec<Heard<'a>> {
    let new = |t: f64| t > since && t <= d.now();
    let (m, me) = (d.this(), d.at());
    let Some(l) = m.lanes.first() else { return vec![] };
    let hit = matches!(news, Some(Came::Hit { .. }));
    let leaves = l.flies.map(|f| f.leaves);
    let all = [(Kind::Cast, new(m.seen), l.from), (Kind::Flight, leaves.is_some_and(new), l.from), (Kind::Land, leaves.is_none() && new(m.hit), l.to), (Kind::Hit, hit, me)];
    all.into_iter().filter(|x| x.1).map(|(kind, _, at)| Heard { kind, shot: Some(shot), at }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{tests::round, Mode};
    #[test]
    fn every_shot_is_heard_once() {
        let mut g = round(Mode::Survive, &["bolt", "ball", "blast"], 3);
        let (mut casts, mut flights, mut lands, mut hits, mut since) = (0, 0, 0, 0, 0.);
        while !g.over() {
            g.go_on(17.);
            for h in heard(&g, since) {
                match h.kind {
                    Kind::Cast => casts += 1,
                    Kind::Flight => flights += 1,
                    Kind::Land => lands += 1,
                    Kind::Hit => hits += 1,
                    Kind::Release => panic!("only the replay has these"),
                }
            }
            since = g.now();
        }
        assert_eq!((hits, g.tally.hit), (3, 3));
        let still = g.under.iter().filter(|u| u.live.leaves() > g.now()).count();
        assert!(lands <= flights);
        assert!(casts >= 3 && flights == casts - still, "{casts} {flights} {still}");
    }
    #[test]
    fn a_circle_lands_and_a_flash_is_heard() {
        let mut g = round(Mode::Practice(1), &["blast"], 3);
        let mut landed = 0;
        while landed == 0 && g.now() < 20_000. {
            let since = g.now();
            g.go_on(17.);
            landed = heard(&g, since).iter().filter(|h| h.kind == Kind::Land).count();
        }
        assert_eq!(landed, 1);
        let since = g.now();
        g.flash([g.me.at[0] + 300., g.me.at[1]]);
        g.go_on(17.);
        assert_eq!(heard(&g, since).iter().filter(|h| h.shot.is_none()).count(), 1);
    }
    #[test]
    fn a_shot_of_a_real_game_is_heard_again() {
        let r = crate::moment::tests::game();
        let mut d = crate::moment::tests::drill(&r);
        let g = round(Mode::Survive, &["bolt"], 1);
        let shot = &g.foes[0].shots()[0];
        let mut v = vec![];
        while d.i == 0 && d.came.is_none() {
            let since = d.now();
            let news = d.go_on(&r, 17., &|_, _| true);
            v.extend(heard_again(&d, shot, since, news).iter().map(|h| h.kind));
        }
        assert_eq!(v, [Kind::Cast, Kind::Flight, Kind::Hit]);
    }
}
