//! Where the user's own mouse was, if Overseer saved it while they played: a small picture of their screen, and over the picture itself while "My view" has
//! the camera. What there is to see is worked out in `ovr_mouse`.
use super::Helper;
use crate::dom::*;
use ovr_mouse::{Saved, Shown, Track};
use std::rc::Rc;
use web_sys::{Element, HtmlElement};

pub const MOUSE: &str = "mouse";
pub const LIST: &[Helper] = &[Helper {
    id: MOUSE,
    group: "Your mouse",
    name: "Mouse on your screen",
    tip: "A small picture of your screen with the mouse as it was while you played, and its way of the last half second. Below it: how well your clicks say where your camera was, for the camera \"My view\"",
    on: false,
}];

/// So wide is the drawing, whatever its size on the page.
const WIDE: f64 = 240.;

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
        Frame { e, screen, svg, way, pointer, not, fits, real, saved: None, tall: 0. }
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
    /// The mouse over the picture, `size` large, as it stood on the screen at that time. The picture shows as much from top to bottom as the game does, so
    /// it is the height that counts, from the middle. None: "My view" does not have the camera.
    pub fn over(&self, t: Option<f64>, size: [f64; 2]) {
        let at = t.filter(|t| *t >= 0.).and_then(|t| match self.saved.as_ref()?.at(t as u32) {
            Shown::At(way) => way.first().copied(),
            Shown::Not(_) => None,
        });
        let _ = self.real.toggle_attribute_with_force("hidden", at.is_none());
        if let (Some([x, y]), Some(saved)) = (at, &self.saved) {
            let _ = self.real.set_attribute("style", &format!("transform:translate({:.1}px,{:.1}px)", size[0] / 2. + (x - 0.5) * saved.shape() * size[1], y * size[1]));
        }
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
