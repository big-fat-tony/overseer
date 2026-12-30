//! Where the user's own mouse was, if Overseer saved it while they played: a small picture of their screen, and over the picture itself while "My view" has
//! the camera. What there is to see is worked out in `ovr_mouse`.
use super::Helper;
use crate::cursor::Cursor;
use crate::dom::*;
use ovr_league::cursor::{drawn, pointer, Pointer};
use ovr_mouse::{Saved, Shown, Track};
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlImageElement};

/// (Not the name it had: it was shown to look for faults, so whoever had it on begins with it off.)
pub const MOUSE: &str = "mouse-screen";
pub const LIST: &[Helper] = &[Helper {
    id: MOUSE,
    group: "Your mouse",
    name: "Small picture of your screen",
    tip: "For finding faults: a small picture of your screen with the mouse as it was while you played, and its way of the last half second. Below it: how well your clicks say where your camera was, for the camera \"My view\"",
    on: false,
}];

/// So wide is the drawing, whatever its size on the page.
const WIDE: f64 = 240.;

/// Where the mouse was over the picture.
#[derive(Clone, Copy)]
pub struct Place {
    pub at: [f64; 2],
    /// So high the player's screen was then, in its pixels.
    screen: f64,
}

pub struct Frame {
    e: HtmlElement,
    screen: HtmlElement,
    svg: Element,
    way: Element,
    pointer: Element,
    not: Words,
    /// How well "My view" fits.
    fits: Words,
    /// Over the picture, at its real place.
    real: Element,
    /// The same as the game draws it, usual and over an enemy, if that is known.
    game: [HtmlImageElement; 2],
    saved: Option<Saved>,
    tall: f64,
}

impl Frame {
    pub fn new(stage: &Element) -> Frame {
        let e = add(stage, "div", "ovr-mouse");
        text(&e, "p", "", "Your mouse on the screen");
        let screen = add(&e, "div", "ovr-mouse-screen");
        let draw = |parent: &Element, tag: &str, set: &[(&str, &str)]| {
            let x = document().create_element_ns(Some("http://www.w3.org/2000/svg"), tag).expect("a valid tag");
            for (k, v) in set {
                let _ = x.set_attribute(k, v);
            }
            let _ = parent.append_child(&x);
            x
        };
        let svg = draw(&screen, "svg", &[("aria-hidden", "true")]);
        let way = draw(&svg, "polyline", &[]);
        let pointer = draw(&svg, "path", &[("d", "M0 0V14L3.6 10.8L6 16L8.4 14.9L6 9.8H10.6Z")]);
        let not = Words::new(add(&screen, "span", ""));
        let fits = Words::new(add(&e, "div", "ovr-mouse-fits"));
        let real = draw(stage, "svg", &[("class", "ovr-mouse-real"), ("aria-hidden", "true"), ("hidden", "")]);
        draw(&real, "path", &[("d", "M1 1V19.7L6 15.2L9.4 22.5L12.8 21L9.4 13.8H15.9Z")]);
        let game = [(); 2].map(|_| {
            let e: HtmlImageElement = add(stage, "img", "ovr-mouse-real").unchecked_into();
            let _ = e.toggle_attribute_with_force("hidden", true);
            e.set_alt("");
            e
        });
        Frame { e, screen, svg, way, pointer, not, fits, real, game, saved: None, tall: 0. }
    }
    /// Of the game that is loaded; None: nothing was saved, or another game comes.
    pub fn set(&mut self, saved: Option<Saved>) {
        self.saved = saved;
        let shape = self.saved.as_ref().map_or(16. / 9., Saved::shape);
        self.tall = WIDE / shape;
        style(&self.screen, "aspect-ratio", &format!("{shape:.4}"));
        let _ = self.svg.set_attribute("viewBox", &format!("0 0 {WIDE} {:.2}", self.tall));
    }
    pub fn track(&self) -> Option<&Rc<Track>> {
        if let Some(Saved::Whole(t)) = &self.saved { Some(t) } else { None }
    }
    /// What "My view" says of itself, line by line.
    pub fn fits(&self, words: &str) {
        self.fits.set(words);
    }
    /// Where the mouse was over the picture, `size` large, at that time. The picture shows as much from top to bottom as the game does, so it is the
    /// height that counts, from the middle. None: "My view" does not have the camera.
    pub fn place(&self, t: Option<f64>, size: [f64; 2]) -> Option<Place> {
        let (track, t) = (self.track()?, t.filter(|t| *t >= 0.)? as u32);
        let saved = self.saved.as_ref()?;
        let Shown::At(way) = saved.at(t) else { return None };
        way.first().map(|[x, y]| Place { at: [size[0] / 2. + (x - 0.5) * saved.shape() * size[1], y * size[1]], screen: track.screen_height(t) })
    }
    /// Draws it there. `cursor`: the game's, and whether it is over an enemy. `tall`: the picture.
    pub fn over(&self, place: Option<Place>, cursor: Option<(&Cursor, bool)>, tall: f64) {
        if let Some((c, _)) = cursor {
            // (both from the start, so that there is no gap when it changes)
            for (e, enemy) in self.game.iter().zip([false, true]) {
                let url = &c.drawn(enemy).url;
                if e.get_attribute("src").as_ref() != Some(url) {
                    e.set_src(url);
                }
            }
        }
        let which = usize::from(cursor.is_some_and(|c| c.1));
        // (no width: it is still on its way, or could not be read)
        let shows = pointer(place.is_some(), cursor.is_some() && self.game[which].complete() && self.game[which].natural_width() > 0);
        let _ = self.real.toggle_attribute_with_force("hidden", shows != Pointer::Plain);
        for (i, e) in self.game.iter().enumerate() {
            let _ = e.toggle_attribute_with_force("hidden", shows != Pointer::Game || i != which);
        }
        let Some(Place { at: [x, y], screen }) = place else { return };
        let _ = self.real.set_attribute("style", &format!("transform:translate({x:.1}px,{y:.1}px)"));
        let Some((c, enemy)) = cursor else { return };
        let (d, wide) = (c.drawn(enemy), drawn(c.wide, screen, tall));
        let k = wide / d.wide;
        let _ = self.game[which].set_attribute("style", &format!("width:{wide:.1}px;height:auto;transform:translate({:.1}px,{:.1}px)", x - d.tip[0] * k, y - d.tip[1] * k));
    }
    pub fn there(&self) -> bool {
        self.saved.is_some()
    }
    /// For every picture. True: it came or went, so that what stands around it has to look again.
    pub fn draw(&self, on: bool, t: f64) -> bool {
        let saved = self.saved.as_ref().filter(|_| on);
        let was = self.e.class_list().contains("on");
        if was != saved.is_some() {
            class(&self.e, "on", saved.is_some());
        }
        let Some(saved) = saved else { return was };
        let seen = saved.at(t.max(0.) as u32);
        let (way, not) = match &seen {
            Shown::At(way) => (&way[..], ""),
            Shown::Not(why) => (&[][..], *why),
        };
        self.not.set(not);
        let at = |p: &[f64; 2]| [p[0] * WIDE, p[1] * self.tall];
        let points: Vec<String> = way.iter().map(at).map(|[x, y]| format!("{x:.1},{y:.1}")).collect();
        let _ = self.way.set_attribute("points", &points.join(" "));
        if let Some([x, y]) = way.first().map(at) {
            let _ = self.pointer.set_attribute("transform", &format!("translate({x:.1} {y:.1})"));
        }
        let _ = self.pointer.toggle_attribute_with_force("hidden", way.is_empty());
        !was
    }
}
