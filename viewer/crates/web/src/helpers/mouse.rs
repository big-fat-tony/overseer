//! Where the user's own mouse was, if Overseer saved it while they played: a small picture of their screen, not a dot on the map, for where their camera
//! stood is not known. What there is to see is worked out in `ovr_mouse`.
use super::Helper;
use crate::dom::*;
use ovr_mouse::{Saved, Shown};
use web_sys::{Element, HtmlElement};

pub const MOUSE: &str = "mouse";
pub const LIST: &[Helper] = &[Helper {
    id: MOUSE,
    group: "Your mouse",
    name: "Mouse on your screen",
    tip: "A small picture of your screen with the mouse as it was while you played, and its way of the last half second. Where that is on the map is not known: your camera was not saved",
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
        Frame { e, screen, svg, way, pointer, not, saved: None, tall: 0. }
    }
    /// Of the game that is loaded; None: nothing was saved, or another game comes.
    pub fn set(&mut self, saved: Option<Saved>) {
        self.saved = saved;
        let shape = self.saved.as_ref().map_or(16. / 9., Saved::shape);
        self.tall = WIDE / shape;
        style(&self.screen, "aspect-ratio", &format!("{shape:.4}"));
        let _ = self.svg.set_attribute("viewBox", &format!("0 0 {WIDE} {:.2}", self.tall));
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
