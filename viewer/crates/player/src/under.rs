//! Where the words under the champions stand (`plan`, `laners`): by where the champions are at this moment and nothing else, so that a jump shows what
//! playing shows. They give way to nothing but the edge of the picture and each other.
use crate::room::{meet, Room};

/// Between two of them.
const GAP: f64 = 3.;
/// A panel that ends so near to the lower edge stands there.
const EDGE: f64 = 24.;

/// `wishes`: the room each would like, the first the most important; None: not in the picture. Whoever's middle is outside has none. `panels`: what lies
/// over the picture. Words go over one at the lower edge, if that is at most `up`: so far above their wish the champion's feet are.
pub fn places(wishes: &[Option<Room>], [w, h]: [f64; 2], panels: &[Room], up: f64) -> Vec<Option<Room>> {
    let mut out: Vec<Option<Room>> = vec![];
    for wish in wishes {
        let place = wish.filter(|r| (0. ..w).contains(&((r[0] + r[2]) / 2.)) && r[2] - r[0] <= w).and_then(|r| {
            let x = (-r[0]).max(0.) + (w - r[2]).min(0.);
            let high = r[3] - r[1];
            let at = |top: f64| [r[0] + x, top, r[2] + x, top + high];
            // (only what stands at the lower edge: news, as of a kill or of what was bought, is not the same after a jump)
            let low = panels.iter().filter(|p| p[3] > h - EDGE && p[0] < r[2] + x && r[0] + x < p[2]).map(|p| p[1] - GAP);
            let floor = low.filter(|f| r[1] + high - f <= up).fold(h, f64::min);
            let start = r[1].min(floor - high).max(0.);
            let go = |down: bool| {
                let mut top = start;
                // (each one there moves it at most once)
                for _ in 0..=wishes.len() {
                    let there = out.iter().flatten().filter(|o| meet(&at(top), o));
                    match if down { there.map(|o| o[3] + GAP).reduce(f64::max) } else { there.map(|o| o[1] - GAP - high).reduce(f64::min) } {
                        Some(next) => top = next,
                        None => return (top >= 0. && top + high <= floor).then(|| at(top)),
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

    #[test]
    fn under_each_other_and_never_outside() {
        let got = places(&[wish(500., 300.), wish(520., 305.), wish(510., 300.), wish(900., 100.)], PAGE, &[], 60.);
        assert_eq!(got, [wish(500., 300.), wish(520., 318.), wish(510., 336.), wish(900., 100.)]);
        assert_eq!(places(&[wish(10., 595.), wish(990., -5.)], PAGE, &[], 60.), [Some([0., 585., 120., 600.]), Some([880., 0., 1000., 15.])], "pushed in");
        assert_eq!(places(&[wish(-1., 300.), wish(1001., 300.), None], PAGE, &[], 60.), [None; 3], "the champion is not in the picture");
        assert_eq!(places(&[wish(500., 590.), wish(500., 590.)], PAGE, &[], 60.)[1], wish(500., 567.), "no room below the first");
    }
    #[test]
    fn over_the_panel_below() {
        let panel = [300., 500., 700., 600.];
        let got = |y: f64| places(&[wish(500., y), wish(500., y)], PAGE, &[panel, [300., 0., 700., 50.], [450., 440., 550., 480.]], 60.);
        assert_eq!(got(400.), [wish(500., 400.), wish(500., 418.)]);
        assert_eq!(got(520.), [wish(500., 482.), wish(500., 464.)], "the second above the first");
        assert_eq!(got(580.)[0], wish(500., 580.), "the champion itself is behind the panel");
        assert_eq!(got(20.)[0], wish(500., 20.));
    }
}
