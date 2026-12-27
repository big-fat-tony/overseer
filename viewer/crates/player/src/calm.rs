//! What keeps the picture readable with every helper on: an order of importance, words that give way (`places`) to each other, to health bars and to the fixed
//! panels, a limit on how much is there at once, and less of it in big fights. All of it goes by the moment alone, so a jump shows what playing shows.
use crate::room::{meet, Room};
use crate::ChampionNow;

/// How important something is, the most important first. It is placed first, drawn on top, and left out last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// A skill shot that comes at the player.
    Dodge,
    /// Which minion now.
    LastHit,
    /// How far the player reaches.
    Range,
    /// What can hurt the player now, or a chance that is there now: turrets, hooks, free hits.
    Danger,
    /// What helps to judge a fight: their spells, their ranges.
    Fight,
    /// Damage and gold over the heads.
    Number,
    /// What goes on elsewhere on the map.
    Map,
    /// What is over, and nice to know: missed minions, ranges of allies.
    Past,
}
impl Rank {
    pub const ALL: [Rank; 8] = [Rank::Dodge, Rank::LastHit, Rank::Range, Rank::Danger, Rank::Fight, Rank::Number, Rank::Map, Rank::Past];
    /// Never made fainter, never left out to have less in the picture.
    pub fn first(self) -> bool {
        self <= Rank::Range
    }
    /// How much of it is left, 0-1. `busy`: see `busy`.
    pub fn left(self, busy: f64) -> f64 {
        let goes = match self {
            Rank::Dodge | Rank::LastHit | Rank::Range | Rank::Number => 0.,
            Rank::Danger => 0.2,
            Rank::Fight => 0.4,
            Rank::Map => 0.8,
            Rank::Past => 1.,
        };
        1. - goes * busy.clamp(0., 1.)
    }
}

/// How big the fight around `me` is: 0 up to a lane of two against two, 1 from seven champions on. Whom their team doesn't see doesn't count.
/// Somebody comes in over a stretch, so that nothing blinks.
pub fn busy(all: &[ChampionNow], me: u8) -> f64 {
    let Some(m) = all.iter().find(|c| c.player == me && !c.dead) else { return 0. };
    let there = all.iter().filter(|c| !c.dead && (c.seen_by_enemy || (c.player < 5) == (me < 5)));
    let n: f64 = there.map(|c| ((2200. - (c.at[0] - m.at[0]).hypot(c.at[1] - m.at[1])) / 600.).clamp(0., 1.)).sum();
    ((n - 4.) / 3.).clamp(0., 1.)
}

/// The places for what stands still.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The upper left corner, one below the other: counts, camps, the lane as a strip.
    Corner,
    /// On the left above the followed champion's panel, one above the other.
    Low,
    /// On the right above the small map, one above the other.
    Map,
}
/// From the edges of the picture, and between two.
const EDGE: f64 = 10.;
const BETWEEN: f64 = 4.;
/// So much at the bottom is kept for the followed champion's panel with its buffs, there or not, so that nothing above it moves.
const PANEL: f64 = 172.;
/// In a small picture that panel is smaller (`style.css`).
pub fn panel([w, h]: [f64; 2]) -> f64 {
    PANEL
        * if w <= 760. || h <= 330. {
            0.62
        } else if w <= 890. {
            0.8
        } else {
            1.
        }
}
/// Room for a box of that size at a place, past whatever stands there already. None: there is none. `standing`: panels, and the boxes before it.
/// `followed`: the bar and the name of the champion the camera follows, which nothing may cover. What belongs in the corner and has no room above
/// is left out rather than put below, where the lower boxes need it.
pub fn stand(place: Place, size: [f64; 2], standing: &[Room], followed: Option<Room>, page: [f64; 2]) -> Option<Room> {
    let left = if place == Place::Map { page[0] - EDGE - size[0] } else { EDGE };
    let room = |y: f64| [left, y, left + size[0], y + size[1]];
    let mut y = match place {
        Place::Corner => EDGE,
        Place::Low => page[1] - panel(page) - size[1],
        Place::Map => page[1] - EDGE - size[1],
    };
    loop {
        let r = room(y);
        if r[0] < 0. || r[1] < 0. || r[2] > page[0] || r[3] > page[1] {
            return None;
        }
        if place == Place::Corner && followed.is_some_and(|f| meet(&r, &f)) {
            return None;
        }
        let there = standing.iter().chain(&followed).filter(|s| meet(&r, s));
        let next =
            if place == Place::Corner { there.map(|s| s[3] + BETWEEN).reduce(f64::max) } else { there.map(|s| s[1] - BETWEEN - size[1]).reduce(f64::min) };
        match next {
            Some(n) => y = n,
            None => return Some(r),
        }
    }
}

/// Something that lies on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub rank: Rank,
    pub at: [f64; 2],
    /// Of a circle, inside and outside; None: a band.
    pub edges: Option<[f64; 2]>,
    /// As it was meant: 0-1.
    pub alpha: f64,
    /// Some of it is in the picture. What isn't takes nothing from the others.
    pub there: bool,
}
/// The strength of everything together that is not of the first ranks.
const INK: f64 = 1.8;
/// Two edges closer than this look like one line.
const SAME: f64 = 14.;

/// What each one's strength is multiplied with. The more there are the fainter they get, the less important first; an edge that a more important
/// one draws already is left out.
pub fn strengths(all: &[Area], busy: f64) -> Vec<f64> {
    let twice = |i: usize| {
        let a = &all[i];
        let Some([low, high]) = a.edges.filter(|e| e[1] - e[0] < 2. * SAME) else { return false };
        let middle = (low + high) / 2.;
        let there = |(j, b): (usize, &Area)| {
            // (of two alike the earlier stays)
            let before = (b.rank, j) < (a.rank, i);
            let same = b.edges.is_some_and(|e| e[1] > SAME && e.iter().any(|e| (e - middle).abs() < SAME));
            before && same && (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1]) < SAME
        };
        all.iter().enumerate().any(there)
    };
    let mut out: Vec<f64> = all
        .iter()
        .enumerate()
        .map(|(i, a)| {
            if a.rank.first() {
                1.
            } else if twice(i) {
                0.
            } else {
                a.rank.left(busy)
            }
        })
        .collect();
    let mut ink = INK;
    for r in Rank::ALL.into_iter().filter(|r| !r.first()) {
        let asked: f64 = all.iter().zip(&out).filter(|(a, _)| a.rank == r && a.there).map(|(a, s)| a.alpha * s).sum();
        if asked > 0. {
            let share = (ink / asked).min(1.);
            all.iter().zip(&mut out).filter(|(a, _)| a.rank == r).for_each(|(_, s)| *s *= share);
            ink -= asked * share;
        }
        // (a little is left for every rank)
        ink = ink.max(0.3);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: [f64; 2] = [1000., 600.];
    fn who(player: u8, x: f64) -> ChampionNow<'static> {
        ChampionNow {
            player,
            at: [x, 0.],
            unsure: false,
            hp: None,
            hp_max: None,
            mana: None,
            mana_max: None,
            shield: None,
            level: None,
            dead: false,
            risen: false,
            back: None,
            seen_by_enemy: true,
            control: vec![],
            recall: None,
        }
    }

    #[test]
    fn how_big_a_fight() {
        let n = |k: usize| busy(&(0..k).map(|i| who(i as u8, 100. * i as f64)).collect::<Vec<_>>(), 0);
        assert_eq!([1, 4, 7, 10].map(n), [0., 0., 1., 1.]);
        let mut all: Vec<_> = (0..7).map(|i| who(i, 0.)).collect();
        all[6].at[0] = 1900.;
        assert!((busy(&all, 0) - 2.5 / 3.).abs() < 1e-9, "half way in");
        all[6].seen_by_enemy = false;
        assert!((busy(&all, 0) - 2. / 3.).abs() < 1e-9, "not seen");
        all[0].dead = true;
        assert_eq!(busy(&all, 0), 0.);
    }
    #[test]
    fn what_stands_still() {
        // score line, small map, the followed champion's panel
        let mut all: Vec<Room> = vec![[300., 0., 700., 70.], [800., 400., 990., 590.], [100., 480., 700., 590.]];
        let mut take = |place, size| {
            let r = stand(place, size, &all, None, PAGE);
            all.extend(r);
            r
        };
        assert_eq!(take(Place::Corner, [200., 20.]), Some([10., 10., 210., 30.]));
        assert_eq!(take(Place::Corner, [200., 20.]), Some([10., 34., 210., 54.]));
        assert_eq!(take(Place::Corner, [400., 20.]), Some([10., 74., 410., 94.]), "a wide one goes below the score line");
        assert_eq!(take(Place::Low, [250., 200.]), Some([10., 228., 260., 428.]));
        assert_eq!(take(Place::Low, [250., 200.]), None, "no room up to the corner");
        assert_eq!(take(Place::Map, [200., 80.]), Some([790., 316., 990., 396.]));
        assert_eq!(take(Place::Map, [180., 80.]), Some([810., 232., 990., 312.]));
    }
    #[test]
    fn the_followed_bar_stays_free() {
        // pictures of overseer's window at 1150 and 960 pixels: where the bar is there, and a card for four players
        for (page, bar) in [([562., 499.], [208., 120., 352., 192.]), ([373., 438.], [112., 104., 256., 168.])] {
            let card = [250., 154.];
            let low = stand(Place::Low, card, &[], Some(bar), page).expect("room for the card");
            assert!(low[1] >= bar[3] && low[3] <= page[1] - 100., "{low:?}");
            assert_eq!(stand(Place::Low, [250., 220.], &[], Some(bar), page), None, "neither below nor above");
            let mut all = vec![];
            while let Some(r) = stand(Place::Corner, [200., 20.], &all, Some(bar), page) {
                assert!(!meet(&r, &bar), "{r:?}");
                all.push(r);
            }
            assert!(all.len() >= 3);
        }
        assert_eq!([panel([1200., 800.]), panel([373., 438.])], [172., 172. * 0.62]);
    }
    #[test]
    fn circles_share_the_ink() {
        let ring = |rank, x: f64, r: f64| Area { rank, at: [x, 0.], edges: Some([r - 6., r]), alpha: 0.6, there: true };
        let few = [ring(Rank::Range, 0., 600.), ring(Rank::Fight, 500., 600.)];
        assert_eq!(strengths(&few, 0.), [1., 1.]);
        let many: Vec<Area> =
            (0..5).map(|i| ring(Rank::Fight, 100. * i as f64, 600.)).chain([ring(Rank::Past, 900., 600.), ring(Rank::Range, 0., 640.)]).collect();
        let s = strengths(&many, 0.);
        assert!((s[..5].iter().sum::<f64>() * 0.6 - INK).abs() < 1e-9 && s[5] <= s[0] && s[6] == 1.);
        let s = strengths(&many, 1.);
        assert!((s[0] - 0.6).abs() < 1e-9 && s[5] == 0. && s[6] == 1.);
    }
    #[test]
    fn what_is_elsewhere_takes_no_ink() {
        let ring = |rank, x: f64, there| Area { rank, at: [x, 0.], edges: Some([594., 600.]), alpha: 0.6, there };
        let with = |there| {
            strengths(&[ring(Rank::Danger, 9000., there), ring(Rank::Danger, 7000., there), ring(Rank::Danger, 5000., there), ring(Rank::Fight, 0., true)], 0.)
                [3]
        };
        assert!(with(true) < 0.6 && with(false) == 1.);
    }

    #[test]
    fn no_line_twice() {
        let ring = |rank, low: f64, high: f64| Area { rank, at: [0.; 2], edges: Some([low, high]), alpha: 0.5, there: true };
        // the ring of free hits ends where the enemy's range ends
        let all = [ring(Rank::Fight, 544., 550.), ring(Rank::Danger, 550., 600.), ring(Rank::Fight, 400., 406.)];
        assert_eq!(strengths(&all, 0.), [0., 1., 1.]);
    }
}
