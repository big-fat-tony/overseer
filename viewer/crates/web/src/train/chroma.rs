//! A chroma the player chose: the app fetches its file, and until it is here the champion has its skin on.
use super::*;
use js_sys::{Function, Promise};
use ovr_scene::chroma::Listed;
use std::collections::HashMap;
use wasm_bindgen_futures::{spawn_local, JsFuture};

#[derive(Clone, PartialEq)]
enum State {
    Coming,
    Here,
    /// And why, in a line for the player.
    Failed(String),
}
pub struct Fetching {
    /// `chroma(champion, skin)`: a promise that its file is in the pack. None: whoever made this page has put them all there.
    ask: Option<Function>,
    /// By file.
    all: Rc<RefCell<HashMap<String, State>>>,
}
impl Fetching {
    pub fn new(options: &JsValue) -> Fetching {
        Fetching { ask: option(options, "chroma").and_then(|v| v.dyn_into().ok()), all: Rc::default() }
    }
    /// Asks for this one, unless another is on its way: then it is asked for after that. `news` is set when it has ended, well or not.
    fn get(&self, c: &Listed, news: &Rc<Cell<bool>>) {
        let mut all = self.all.borrow_mut();
        if all.contains_key(&c.file) || all.values().any(|s| *s == State::Coming) {
            return;
        }
        let Some(ask) = &self.ask else {
            all.insert(c.file.clone(), State::Here);
            return news.set(true);
        };
        all.insert(c.file.clone(), State::Coming);
        let answer = ask.call2(&JsValue::NULL, &c.champion.as_str().into(), &c.skin.into()).and_then(|p| p.dyn_into::<Promise>());
        let (file, to, news) = (c.file.clone(), self.all.clone(), news.clone());
        spawn_local(async move {
            let end = match answer {
                Ok(p) => JsFuture::from(p).await,
                Err(e) => Err(e),
            };
            let end = end.map_or_else(|e| State::Failed(e.as_string().unwrap_or("This chroma could not be fetched".into())), |_| State::Here);
            to.borrow_mut().insert(file, end);
            news.set(true);
        });
    }
}

impl App {
    /// The skin to show now: the chosen one, or of a chroma that is not here its skin. Asks for it then.
    pub(super) fn dressed(&mut self) -> u32 {
        let (me, n) = (self.setup.me.clone(), self.setup.skin());
        let Some(w) = &mut self.world else { return n };
        let Some(c) = w.chroma(&me, n) else { return n };
        let state = self.chroma.all.borrow().get(&c.file).cloned();
        match state {
            Some(State::Here) if w.misfit(&c) => {
                let why = "This chroma does not fit the models here".into();
                self.chroma.all.borrow_mut().insert(c.file.clone(), State::Failed(why));
                c.of
            }
            Some(State::Here) => {
                w.put_on(&c);
                n
            }
            Some(_) => c.of,
            None => {
                self.chroma.get(&c, &self.dress);
                c.of
            }
        }
    }
    /// Chosen by hand: one that could not be had is asked for again.
    pub(super) fn try_again(&mut self) {
        let Some(w) = &mut self.world else { return };
        let Some(c) = w.chroma(&self.setup.me, self.setup.skin()) else { return };
        let mut all = self.chroma.all.borrow_mut();
        if matches!(all.get(&c.file), Some(State::Failed(_))) {
            all.remove(&c.file);
            w.forgive(&c);
        }
    }
    /// Whether the picture is of the skin because its chroma turned out not to fit.
    pub(super) fn chroma_failed(&self) -> bool {
        let Some(c) = self.world.as_ref().and_then(|w| w.chroma(&self.setup.me, self.setup.skin()).filter(|c| w.misfit(c))) else { return false };
        self.chroma.all.borrow().get(&c.file) == Some(&State::Here)
    }
    /// The line below the chromas.
    pub(super) fn say_chroma(&self, p: &Element) {
        let c = self.world.as_ref().and_then(|w| w.chroma(&self.setup.me, self.setup.skin()));
        let state = c.and_then(|c| self.chroma.all.borrow().get(&c.file).cloned());
        match state {
            Some(State::Coming) => drop(text(p, "p", "", "Fetching this chroma")),
            Some(State::Failed(why)) => drop(text(p, "p", "bad", &format!("{}. You play in the main skin.", why.trim_end_matches('.')))),
            _ => {}
        }
        text(p, "p", "", "With a chroma, spells keep the main skin's colors for now.");
    }
}
