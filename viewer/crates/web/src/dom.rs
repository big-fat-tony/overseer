//! The little that is needed to build a page from Rust.
use ovr_player::format::{Meta, Team};
use ovr_player::names::names;
use std::cell::RefCell;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use web_sys::{Document, Element, Event, EventTarget, HtmlElement, Window};

pub fn window() -> Window {
    web_sys::window().expect("a browser window")
}
pub fn document() -> Document {
    window().document().expect("a page")
}
pub fn now() -> f64 {
    window().performance().map_or(0., |p| p.now())
}
/// A new element with classes, at the end of `parent`.
pub fn add(parent: &Element, tag: &str, class: &str) -> HtmlElement {
    let e = document().create_element(tag).expect("a valid tag");
    e.set_class_name(class);
    let _ = parent.append_child(&e);
    e.unchecked_into()
}
pub fn text(parent: &Element, tag: &str, class: &str, words: &str) -> HtmlElement {
    let e = add(parent, tag, class);
    e.set_text_content(Some(words));
    e
}
fn pieces(e: &HtmlElement, words: &str, m: &Meta) {
    for (piece, team) in names(words, m) {
        match team {
            Some(team) => drop(text(e, "span", if team == Team::Blue { "ovr-of blue" } else { "ovr-of red" }, piece)),
            None => drop(e.append_with_str_1(piece)),
        }
    }
}
/// `text` with the champions' names in their team's colour.
pub fn named(parent: &Element, tag: &str, class: &str, words: &str, m: &Meta) -> HtmlElement {
    let e = add(parent, tag, class);
    pieces(&e, words, m);
    e
}
/// A button that is only an icon has its words as label and tooltip: "Play (Space)".
pub fn icon_button(parent: &Element, icon: &str, words: &str) -> HtmlElement {
    let b = add(parent, "button", "ovr-btn");
    b.set_inner_html(icon);
    let _ = b.set_attribute("type", "button");
    let _ = b.set_attribute("aria-label", words);
    tip(&b, &format!("say {words}"));
    b
}
/// What the tooltip over an element tells: see `tip::key`.
pub fn tip(e: &Element, what: &str) {
    if e.get_attribute("data-tip").as_deref() != Some(what) {
        let _ = e.set_attribute("data-tip", what);
    }
}
pub fn style(e: &HtmlElement, k: &str, v: &str) {
    let _ = e.style().set_property(k, v);
}
pub fn class(e: &Element, name: &str, on: bool) {
    let _ = e.class_list().toggle_with_force(name, on);
}

/// Text that is only written when it changes: the page is not touched otherwise.
pub struct Words {
    e: HtmlElement,
    was: RefCell<String>,
}
impl Words {
    pub fn new(e: HtmlElement) -> Words {
        let was = RefCell::new(e.text_content().unwrap_or_default());
        Words { e, was }
    }
    pub fn set(&self, s: &str) {
        if *self.was.borrow() != s {
            self.e.set_text_content(Some(s));
            *self.was.borrow_mut() = s.into();
        }
    }
    /// The same with the champions' names in their team's colour.
    pub fn set_named(&self, s: &str, m: &Meta) {
        if *self.was.borrow() != s {
            self.e.set_text_content(None);
            pieces(&self.e, s, m);
            *self.was.borrow_mut() = s.into();
        }
    }
    pub fn element(&self) -> &HtmlElement {
        &self.e
    }
}
/// A picture that may have to go away or change. An address that fails leaves an empty box.
pub struct Picture {
    e: HtmlElement,
    was: RefCell<String>,
}
impl Picture {
    pub fn new(e: HtmlElement) -> Picture {
        Picture { e, was: RefCell::default() }
    }
    /// Hatched: what belongs here is not known.
    pub fn unknown(&self, yes: bool) {
        class(&self.e, "unknown", yes);
    }
    pub fn element(&self) -> &HtmlElement {
        &self.e
    }
    /// `url` empty: no picture.
    pub fn set(&self, url: &str) {
        if *self.was.borrow() != url {
            style(&self.e, "background-image", &if url.is_empty() { "none".into() } else { format!("url(\"{}\")", url.replace(['"', '\\', '\n'], "")) });
            *self.was.borrow_mut() = url.into();
        }
    }
}

/// Listeners that go away with this.
#[derive(Default)]
#[allow(clippy::type_complexity)]
pub struct Listeners(Vec<(EventTarget, &'static str, Closure<dyn FnMut(Event)>)>);
impl Listeners {
    pub fn on<E: JsCast>(&mut self, to: &EventTarget, name: &'static str, mut f: impl FnMut(E) + 'static) {
        let c = Closure::<dyn FnMut(Event)>::new(move |e: Event| f(e.unchecked_into()));
        // (wheel and keys must be able to keep the page from scrolling)
        let _ = to.add_event_listener_with_callback(name, c.as_ref().unchecked_ref());
        self.0.push((to.clone(), name, c));
    }
}
impl Drop for Listeners {
    fn drop(&mut self) {
        for (to, name, c) in &self.0 {
            let _ = to.remove_event_listener_with_callback(name, c.as_ref().unchecked_ref());
        }
    }
}
pub fn log(e: &JsValue) {
    web_sys::console::error_1(e);
}

/// "12:05"; with tenths "12:05.3"
pub fn clock(ms: f64, tenths: bool) -> String {
    let t = (ms.max(0.) / 100.) as u64;
    if tenths {
        format!("{}:{:02}.{}", t / 600, t / 10 % 60, t % 10)
    } else {
        format!("{}:{:02}", t / 600, t / 10 % 60)
    }
}
