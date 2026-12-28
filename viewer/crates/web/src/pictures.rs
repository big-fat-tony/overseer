//! Pictures from the internet. Each address is asked for once, whoever shows it; one that does not come is asked for again twice, and until then its place
//! shows something plain.
use crate::dom::{class, style, window};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use wasm_bindgen::{closure::Closure, JsCast};
use web_sys::{HtmlElement, HtmlImageElement};

/// How long after each failure an address is asked for again, in ms; after the last one not until the page is loaded anew.
const AGAIN: [i32; 2] = [5_000, 60_000];

/// A place on the page, and the address it wants now.
type Place = (HtmlElement, Rc<RefCell<String>>);
struct One {
    image: HtmlImageElement,
    came: bool,
    failed: usize,
    /// Those who wait for it.
    places: Vec<Place>,
    painted: Vec<Weak<Cell<bool>>>,
    _on: [Closure<dyn FnMut()>; 2],
}
thread_local!(static ALL: RefCell<HashMap<String, One>> = RefCell::default());

fn show(e: &HtmlElement, url: &str) {
    style(e, "background-image", &if url.is_empty() { "none".into() } else { format!("url(\"{}\")", url.replace(['"', '\\', '\n'], "")) });
}
fn ask(all: &mut HashMap<String, One>, url: &str) {
    if all.contains_key(url) {
        return;
    }
    let image = HtmlImageElement::new().expect("an image");
    let on = [true, false].map(|came| {
        let url = url.to_string();
        Closure::<dyn FnMut()>::new(move || answer(&url, came))
    });
    image.set_onload(Some(on[0].as_ref().unchecked_ref()));
    image.set_onerror(Some(on[1].as_ref().unchecked_ref()));
    image.set_src(url);
    all.insert(url.into(), One { image, came: false, failed: 0, places: vec![], painted: vec![], _on: on });
}
fn answer(url: &str, came: bool) {
    ALL.with_borrow_mut(|all| {
        let Some(one) = all.get_mut(url) else { return };
        // (those that want another one by now are no longer asked for)
        one.places.retain(|p| *p.1.borrow() == url);
        one.places.iter().for_each(|p| class(&p.0, "lost", !came));
        if came {
            one.came = true;
            one.places.drain(..).for_each(|p| show(&p.0, url));
            one.painted.drain(..).filter_map(|d| d.upgrade()).for_each(|d| d.set(true));
            return;
        }
        let next = AGAIN.get(one.failed);
        one.failed += 1;
        if let Some(ms) = next {
            let url = url.to_string();
            let f = Closure::once_into_js(move || ALL.with_borrow(|all| all.get(&url).iter().for_each(|o| o.image.set_src(&url))));
            let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), *ms);
        } else {
            one.places.clear();
            one.painted.clear();
        }
    });
}

/// A picture that may have to go away or change. While it is not to be had, its place has the class `lost`.
pub struct Picture {
    e: HtmlElement,
    was: Rc<RefCell<String>>,
}
impl Picture {
    pub fn new(e: HtmlElement) -> Picture {
        Picture { e, was: Rc::default() }
    }
    /// The face of a champion: its first letters stand there while the picture is lost.
    pub fn face(e: HtmlElement, name: &str) -> Picture {
        let p = Picture::new(e);
        p.named(name);
        p
    }
    pub fn named(&self, name: &str) {
        let short: String = name.chars().take(3).collect();
        if self.e.get_attribute("data-short").as_deref() != Some(&short) {
            let _ = self.e.set_attribute("data-short", &short);
        }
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
        if *self.was.borrow() == url {
            return;
        }
        *self.was.borrow_mut() = url.into();
        class(&self.e, "lost", false);
        if url.is_empty() {
            return show(&self.e, "");
        }
        ALL.with_borrow_mut(|all| {
            ask(all, url);
            let one = all.get_mut(url).expect("asked for");
            show(&self.e, if one.came { url } else { "" });
            if !one.came {
                class(&self.e, "lost", one.failed > 0);
                if one.failed <= AGAIN.len() {
                    one.places.push((self.e.clone(), self.was.clone()));
                }
            }
        });
    }
}

/// Those that are drawn on a canvas; a repaint is asked for when one arrives.
pub struct Pictures(Rc<Cell<bool>>);
impl Pictures {
    pub fn new(dirty: Rc<Cell<bool>>) -> Pictures {
        Pictures(dirty)
    }
    /// None while it is not there.
    pub fn get(&self, url: &str) -> Option<HtmlImageElement> {
        if url.is_empty() {
            return None;
        }
        ALL.with_borrow_mut(|all| {
            ask(all, url);
            let one = all.get_mut(url).expect("asked for");
            if one.came {
                return Some(one.image.clone());
            }
            let me = Rc::downgrade(&self.0);
            if one.failed <= AGAIN.len() && !one.painted.iter().any(|p| p.ptr_eq(&me)) {
                one.painted.push(me);
            }
            None
        })
    }
}
