//! What lies over the picture only for a while: the scoreboard, and the timeline with its buttons.
use crate::room::Room;

/// A press of Tab that ends sooner than this after the first picture with the scoreboard leaves the scoreboard open; a longer one shows it only as long as it lasts, like in the game.
const SHORT_MS: f64 = 300.;

#[derive(Clone, Copy, Debug, Default)]
pub struct Board {
    on: bool,
    /// The key is down: since when there are pictures with it, and how it was before.
    held: Option<(Option<f64>, bool)>,
}
impl Board {
    pub fn on(&self) -> bool {
        self.on
    }
    /// (a key that is held says so again and again)
    pub fn down(&mut self) {
        if self.held.is_none() {
            self.held = Some((None, self.on));
            self.on = true;
        }
    }
    /// A picture is made. (When it is slow a short press looks long: it counts from here.)
    pub fn frame(&mut self, now: f64) {
        if let Some((since, _)) = &mut self.held {
            since.get_or_insert(now);
        }
    }
    pub fn up(&mut self, now: f64) {
        if let Some((since, was)) = self.held.take() {
            self.on = since.is_none_or(|s| now - s < SHORT_MS) && !was;
        }
    }
    /// The window lost the keys: nobody will say that this one was let go.
    pub fn lost(&mut self) {
        if let Some((_, was)) = self.held.take() {
            self.on = was;
        }
    }
    pub fn toggle(&mut self) {
        *self = Board { on: !self.on, held: None };
    }
    /// Was there something to close?
    pub fn close(&mut self) -> bool {
        std::mem::take(self).on
    }
}

/// The timeline goes this long after nothing wants it any more, and is there so long at the start, so that one knows of it.
const AFTER_MS: f64 = 500.;
const HELLO_MS: f64 = 4000.;
/// So near to the lower edge the pointer asks for the timeline, in pixels: over the small map, over the followed champion's own bar, and where neither is.
const ON_MAP: f64 = 14.;
const ON_BAR: f64 = 36.;
const LOW: f64 = 72.;

#[derive(Clone, Copy, Debug, Default)]
pub struct Bar {
    on: bool,
    /// It goes at this time.
    until: Option<f64>,
}
impl Bar {
    pub fn on(&self) -> bool {
        self.on
    }
    pub fn hello(&mut self, now: f64) {
        *self = Bar { on: true, until: Some(now + HELLO_MS) };
    }
    /// `wanted`: None if it is to stay as it is. True if it came or went.
    pub fn look(&mut self, now: f64, wanted: Option<bool>) -> bool {
        let was = self.on;
        match wanted {
            Some(true) => *self = Bar { on: true, until: None },
            Some(false) if self.on => {
                let until = *self.until.get_or_insert(now + AFTER_MS);
                if now >= until {
                    *self = Bar::default();
                }
            }
            _ => {}
        }
        was != self.on
    }
}
/// Does a pointer here, in a picture of this size, want the timeline (`tall` pixels high while it is there, else 0)? None over what moves out of its way,
/// the small map and the own bar: they should not move under the pointer.
pub fn wants_bar(at: [f64; 2], size: [f64; 2], tall: f64, [maps, bars]: [&[Room]; 2]) -> Option<bool> {
    let up = size[1] - at[1];
    if up < 0. || at[0] < 0. || at[0] > size[0] {
        return Some(false);
    }
    let over = |all: &[Room]| all.iter().any(|r| at[0] >= r[0] && at[1] >= r[1] && at[0] <= r[2] && at[1] <= r[3]);
    if up > ON_MAP && over(maps) || up > ON_BAR && over(bars) {
        return None;
    }
    Some(up <= tall.max(LOW))
}

/// The game's MinimapScale at its largest, in ten-thousandths, as it is saved.
pub const LARGEST: i32 = 30_000;
pub struct Corner {
    /// How wide the small map is, in pixels.
    pub map: f64,
    /// And each of the four teammates above it.
    pub mate: f64,
    /// A pixel of the game's own drawing, for the bar of the followed champion and for the score.
    pub one: f64,
    /// The same for the marks on the small map, which do not get smaller in a small picture: in one 720 high they are as large as their own pixels.
    pub pixel: f64,
}
/// So wide and high is the followed champion's bar in that drawing.
pub const BAR: [f64; 2] = [888., 170.];
/// How large what the game has over its picture is in a picture of this size: as large as on a screen that fits into it. The game's own files draw the map 310 and a teammate 72 wide on a screen 1200 high. At the largest setting the map is half as large again, as
/// pictures of the game show; that 1.0 is the drawn size and that it goes evenly between them is assumed. How the HUD's own setting changes the
/// teammates is not known, so it does not.
pub fn corner(scale: i32, [w, h]: [f64; 2]) -> Corner {
    let one = h.min(w * 9. / 16.) / 1200.;
    let times = 0.75 + 0.25 * f64::from(scale.clamp(0, LARGEST)) / 10_000.;
    // (still to be read in a small picture)
    let map = (310. * times * one).max(100.).min(0.45 * h);
    // (a smaller bar can't be read, and beside the map there has to be room for it)
    let bar = one.max(0.54).min((w - map - 16.) / BAR[0]).max(0.2);
    Corner { map: map.round(), mate: (72. * one).max(40.).min(map / 4.).floor(), one: bar, pixel: one.max(1.) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timeline_comes_at_once_and_goes_after_a_moment() {
        let mut b = Bar::default();
        assert!(!b.look(0., Some(false)) && !b.on());
        assert!(b.look(10., Some(true)) && b.on());
        assert!(!b.look(20., Some(false)) && b.on());
        assert!(!b.look(300., Some(true)), "back in time");
        assert!(!b.look(600., Some(false)) && !b.look(1000., Some(false)) && b.on());
        assert!(b.look(1101., Some(false)) && !b.on());
        assert!(!b.look(1200., None) && !b.on(), "as it is");
        b.hello(2000.);
        assert!(!b.look(5900., Some(false)) && b.on());
        assert!(b.look(6000., Some(false)));
    }
    #[test]
    fn the_small_map_is_as_large_as_in_the_game() {
        let of = |scale: i32, size: [f64; 2]| {
            let c = corner(scale, size);
            (c.map, c.mate, (c.one * 100.).round())
        };
        assert_eq!(of(LARGEST, [1920., 1080.]), (419., 64., 90.), "21.8 % of the width");
        assert_eq!(of(10_000, [1920., 1080.]), (279., 64., 90.));
        assert_eq!(of(LARGEST, [900., 1000.]), (196., 40., 54.), "of a screen that fits into the picture");
        assert_eq!(of(0, [480., 263.]), (100., 25., 41.), "the bar ends before the map");
        assert_eq!(of(90_000, [1920., 1080.]), of(LARGEST, [1920., 1080.]));
    }
    #[test]
    fn the_pointer_asks_for_it_low_in_the_picture_but_not_on_the_small_map() {
        let (map, bar) = ([[700., 390., 890., 590.]], [[400., 490., 690., 590.]]);
        let wants = |x: f64, y: f64, tall: f64| wants_bar([x, y], [900., 600.], tall, [&map, &bar]);
        assert_eq!((wants(300., 300., 0.), wants(300., 540., 0.)), (Some(false), Some(true)));
        assert_eq!((wants(800., 540., 0.), wants(800., 400., 90.)), (None, None));
        assert_eq!((wants(500., 540., 0.), wants(500., 570., 0.)), (None, Some(true)), "the abilities stay, the lower part gives way");
        assert_eq!(wants(800., 595., 0.), Some(true), "the very edge");
        assert_eq!((wants(300., 515., 90.), wants(300., 515., 0.)), (Some(true), Some(false)), "it is taller than what asks for it");
        assert_eq!((wants(950., 590., 90.), wants(300., 610., 90.)), (Some(false), Some(false)), "beside the picture");
    }

    #[test]
    fn the_scoreboard_is_there_while_tab_is_held_and_stays_after_a_short_press() {
        let mut b = Board::default();
        b.down();
        b.frame(10.);
        b.down();
        b.frame(500.);
        assert!(b.on());
        b.up(2000.);
        assert!(!b.on(), "held");
        b.down();
        b.frame(3010.);
        b.up(3100.);
        assert!(b.on(), "a short press");
        b.down();
        b.up(4100.);
        assert!(!b.on(), "the next one");
        b.down();
        b.frame(5600.);
        b.up(5610.);
        assert!(b.on(), "short, though the first picture took 600 ms");
        assert!(b.close());
        b.up(4200.);
        assert!(!b.on(), "let go without having been pressed here");
    }
    #[test]
    fn a_window_that_is_left_with_tab_down_does_not_keep_it_open() {
        let mut b = Board::default();
        b.down();
        b.lost();
        assert!(!b.on());
        b.toggle();
        b.down();
        b.lost();
        assert!(b.on(), "it was open before");
        assert!(b.close() && !b.close());
    }
}
