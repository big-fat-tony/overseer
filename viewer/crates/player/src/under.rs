//! Where the words under the champions stand (`plan`, `laners`): by where the champions are at this moment and nothing else, so that a jump shows what
//! playing shows. They give way to the edge of the picture and to each other; those of the others also to where kills are told.
//! Not to the bars of champions: whatever makes way for those leaps about in a crowd. Instead the words pass behind them.
use crate::room::{meet, Room};

/// Between two of them.
const GAP: f64 = 3.;
/// A panel that ends so near to the lower edge stands there.
const EDGE: f64 = 24.;

/// Where kills are told, whether there is one or not: what was told is not the same after a jump. Three
/// lines of it, as high and wide as `.ovr-feed` can be in the page's style; more are rarely there outside of big fights.
pub fn news([w, h]: [f64; 2]) -> Room {
    let [wide, lower] = if w <= 760. || h <= 330. { [0.6 * w + 6., 140.] } else { [430., if w <= 1240. { 210. } else { 144. }] };
    [w - wide, 0., w, lower]
}

/// `wishes`: the room each would like, the first the most important; None: not in the picture. Whoever's middle is outside has none. `panels`: what lies
/// over the picture. Words go over one at the lower edge, if that is at most `up`: so far above their wish the champion's feet are. `own`: which is one's own champion's,
/// that does not give way to `news`.
pub fn places(wishes: &[Option<Room>], own: &[bool], [w, h]: [f64; 2], panels: &[Room], up: f64) -> Vec<Option<Room>> {
    let mut out: Vec<Option<Room>> = vec![];
    let news = news([w, h]);
    for (wish, own) in wishes.iter().zip(own) {
        let place = wish.filter(|r| (0. ..w).contains(&((r[0] + r[2]) / 2.)) && r[2] - r[0] <= w).and_then(|r| {
            let mut x = (-r[0]).max(0.) + (w - r[2]).min(0.);
            let high = r[3] - r[1];
            let mut top = r[1];
            // beside the news while it is still under its champion, else below them
            if !own && meet(&[r[0] + x, r[1], r[2] + x, r[3]], &news) {
                let aside = news[0] - GAP - r[2];
                if r[0] + aside >= 0. && -aside <= (r[2] - r[0]) / 2. {
                    x = aside;
                } else {
                    top = news[3] + GAP;
                }
            }
            let at = |top: f64| [r[0] + x, top, r[2] + x, top + high];
            // (only what stands at the lower edge: news, as of a kill or of what was bought, is not the same after a jump)
            let low = panels.iter().filter(|p| p[3] > h - EDGE && p[0] < r[2] + x && r[0] + x < p[2]).map(|p| p[1] - GAP);
            let floor = low.filter(|f| top + high - f <= up).fold(h, f64::min);
            let start = top.min(floor - high).max(0.);
            let go = |down: bool| {
                let mut top = start;
                // (each one there moves it at most once)
                for _ in 0..=wishes.len() {
                    let there = out.iter().flatten().filter(|o| meet(&at(top), o));
                    match if down { there.map(|o| o[3] + GAP).reduce(f64::max) } else { there.map(|o| o[1] - GAP - high).reduce(f64::min) } {
                        Some(next) => top = next,
                        None => return (top >= 0. && top + high <= floor && (*own || !meet(&at(top), &news))).then(|| at(top)),
                    }
                }
                None
            };
            go(true).or_else(|| go(false))
        });
        out.push(place);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: [f64; 2] = [1000., 600.];
    fn wish(x: f64, y: f64) -> Option<Room> {
        Some([x - 60., y, x + 60., y + 15.])
    }

    /// All as one's own.
    fn all(wishes: &[Option<Room>], panels: &[Room]) -> Vec<Option<Room>> {
        places(wishes, &[true; 4][..wishes.len()], PAGE, panels, 60.)
    }
    /// The second line is another's.
    fn other(own: Option<Room>, x: f64, y: f64, panels: &[Room]) -> Option<Room> {
        places(&[own, wish(x, y)], &[true, false], PAGE, panels, 60.)[1]
    }

    #[test]
    fn under_each_other_and_never_outside() {
        let got = all(&[wish(500., 300.), wish(520., 305.), wish(510., 300.), wish(900., 100.)], &[]);
        assert_eq!(got, [wish(500., 300.), wish(520., 318.), wish(510., 336.), wish(900., 100.)]);
        assert_eq!(all(&[wish(10., 595.), wish(990., -5.)], &[]), [Some([0., 585., 120., 600.]), Some([880., 0., 1000., 15.])], "pushed in");
        assert_eq!(all(&[wish(-1., 300.), wish(1001., 300.), None], &[]), [None; 3], "the champion is not in the picture");
        assert_eq!(all(&[wish(500., 590.), wish(500., 590.)], &[])[1], wish(500., 567.), "no room below the first");
    }
    #[test]
    fn over_the_panel_below() {
        let panel = [300., 500., 700., 600.];
        let got = |y: f64| all(&[wish(500., y), wish(500., y)], &[panel, [300., 0., 700., 50.], [450., 440., 550., 480.]]);
        assert_eq!(got(400.), [wish(500., 400.), wish(500., 418.)]);
        assert_eq!(got(520.), [wish(500., 482.), wish(500., 464.)], "the second above the first");
        assert_eq!(got(580.)[0], wish(500., 580.), "the champion itself is behind the panel");
        assert_eq!(got(20.)[0], wish(500., 20.));
    }
    #[test]
    fn never_where_kills_are_told() {
        let corner = news(PAGE);
        assert_eq!(corner, [570., 0., 1000., 210.]);
        assert_eq!(other(None, 520., 100., &[]), wish(507., 100.), "beside it");
        assert_eq!(other(None, 800., 100., &[]), wish(800., 213.), "below it");
        assert_eq!(other(None, 800., 100., &[[700., 220., 900., 600.]]), None, "no room below, and never in it");
        for (x, y) in (0..100).flat_map(|x| (0..60).map(move |y| (x as f64 * 10., y as f64 * 10.))) {
            assert!(other(wish(800., 215.), x, y, &[[700., 500., 1000., 600.]]).is_none_or(|r| !meet(&r, &corner)), "{x} {y}");
        }
        assert_eq!(news([588., 480.])[3], 140.);
    }
}
