//! Choosing the champion one plays and its skin, by their pictures.
use super::*;
use crate::DDRAGON;
use js_sys::{Array, Function, Promise};
use ovr_train::skins::{card_of, cards, Skin};
use std::collections::HashMap;
use wasm_bindgen_futures::{spawn_local, JsFuture};

/// How near the camera is while one chooses.
pub const NEAR: f32 = 900.;

/// The chromas' names, colours and pictures: the app knows them.
pub struct Wardrobe {
    /// `skins(champion's number)`: a promise of a list of `{ id, name, chromaOf, colors, image, tier }`.
    ask: Option<Function>,
    /// By champion. Empty: nothing is known, or it is still on its way.
    had: Rc<RefCell<HashMap<String, Vec<Skin>>>>,
}
/// One of the app's list. Its ids are the champion's number, then three digits of the skin's.
fn skin(v: &JsValue) -> Option<Skin> {
    let words = |k: &str| crate::book::words(v, &[k]);
    let number = |k: &str| crate::book::number(v, &[k]).map(|n| n as u32 % 1000);
    let colours = option(v, "colors").and_then(|v| v.dyn_into::<Array>().ok()).unwrap_or_default();
    let image = words("image").filter(|s| s.starts_with("https://"));
    Some(Skin { num: number("id")?, name: words("name")?, chroma_of: number("chromaOf"), colours: colours.iter().filter_map(|c| c.as_string()).collect(), image, tier: words("tier") })
}
impl Wardrobe {
    pub fn new(options: &JsValue) -> Wardrobe {
        Wardrobe { ask: option(options, "skins").and_then(|v| v.dyn_into().ok()), had: Rc::default() }
    }
    /// Asks for a champion's skins, once; `news` is set when they are there.
    fn open(&self, champion: &str, number: Option<f64>, news: &Rc<Cell<bool>>) {
        let (Some(ask), Some(n)) = (&self.ask, number) else { return };
        if self.had.borrow().contains_key(champion) {
            return;
        }
        self.had.borrow_mut().insert(champion.into(), vec![]);
        let Some(all) = ask.call1(&JsValue::NULL, &n.into()).ok().and_then(|p| p.dyn_into::<Promise>().ok()) else { return };
        let (had, news, champion) = (self.had.clone(), news.clone(), champion.to_string());
        spawn_local(async move {
            match JsFuture::from(all).await {
                Ok(v) => {
                    had.borrow_mut().insert(champion, v.dyn_into::<Array>().unwrap_or_default().iter().filter_map(|x| skin(&x)).collect());
                    news.set(true);
                }
                Err(e) => log(&e),
            }
        });
    }
}

/// A champion's picture as at the game's loading screen, and the small square one.
fn loading(champion: &str, skin: u32) -> String {
    format!("https://ddragon.leagueoflegends.com/cdn/img/champion/loading/{champion}_{skin}.jpg")
}
fn tile(champion: &str) -> String {
    format!("https://ddragon.leagueoflegends.com/cdn/img/champion/tiles/{champion}_0.jpg")
}
fn picture(parent: &Element, url: &str) {
    let i = add(parent, "img", "");
    let _ = i.set_attribute("alt", "");
    let _ = i.set_attribute("draggable", "false");
    // (without a connection the colours behind it stay, no torn picture)
    let gone = i.clone();
    i.set_onerror(Some(Closure::once_into_js(move || gone.remove()).unchecked_ref()));
    let _ = i.set_attribute("src", url);
}
/// A picture to press with its name below.
fn choice(parent: &Element, class_: &str, act: &str, name: &str, on: bool) -> [HtmlElement; 2] {
    let b = button(parent, act, "", &format!("look {class_}"));
    class(&b, "on", on);
    let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
    let _ = b.set_attribute("title", name);
    let art = add(&b, "span", "art");
    text(&b, "span", "name", name);
    [b, art]
}

impl App {
    /// The camera goes near the champion, to where its face is.
    pub(super) fn come_near(&mut self) {
        (self.camera.distance, self.camera.yaw) = (NEAR, std::f32::consts::PI);
    }
    /// The champion in the middle of what the panel leaves free.
    pub(super) fn stand_beside(&mut self) {
        let me = if self.farming() { self.farm.round.as_ref().map(|g| g.fight.me.walk.at) } else { self.game.as_ref().map(|g| g.me.at) };
        let Some(me) = me else { return };
        self.camera.look_at(me.map(|v| v as f32));
        let [w, h] = [self.stage.client_width(), self.stage.client_height()].map(f64::from);
        let free = f64::from(self.panel.offset_left());
        if let Some(at) = self.under([w - free / 2., h / 2.]) {
            self.camera.look_at(at.map(|v| v as f32));
        }
    }
    /// What is known of the skins of the champion played, those the pack has.
    fn cards(&self) -> Vec<ovr_train::skins::Card> {
        let me = self.setup.me.as_str();
        let Some(w) = &self.world else { return vec![] };
        let there = w.skins(me);
        self.names.open(&format!("{DDRAGON}/{}.1", ovr_scene::short(w.patch())), std::iter::once(me.to_string()), &self.named);
        let number = self.names.champion(me).and_then(|c| crate::book::words(&c, &["key"])?.parse().ok());
        self.wardrobe.open(me, number, &self.named);
        let had = self.wardrobe.had.borrow();
        let known = had.get(me).filter(|v| !v.is_empty()).cloned();
        // (the list of chromas says whose they are, also where nobody knows their names)
        let of = |n: u32| w.chroma(me, n).map(|c| c.of);
        let named = |n: &u32| {
            let name = self.names.skin(me, *n).or_else(|| of(*n).map(|_| format!("Chroma {n}")))?;
            Some(Skin { num: *n, name, chroma_of: of(*n), ..Default::default() })
        };
        let mut known = known.unwrap_or_default();
        let more: Vec<Skin> = there.iter().filter(|n| (known.is_empty() || of(**n).is_some()) && !known.iter().any(|k| k.num == **n)).filter_map(named).collect();
        known.extend(more);
        cards(&known, &there)
    }
    /// In the setup: who it is now.
    pub(super) fn show_me(&self, e: &Element) {
        let (id, name) = self.setup.played();
        let (cards, worn) = (self.cards(), self.setup.skin());
        let card = card_of(&cards, worn).filter(|_| worn > 0);
        let skin = card.and_then(|c| c.chromas.iter().find(|x| x.num == worn).or(Some(&c.skin)));
        let b = button(e, "look", "", "me");
        picture(&b, &loading(id, card.map_or(0, |c| c.skin.num)));
        let words = add(&b, "span", "");
        text(&words, "b", "", name);
        text(&words, "span", "", skin.map_or("Default skin", |s| s.name.as_str()));
        text(&b, "i", "", "Change");
    }
    /// All of them.
    pub(super) fn show_look(&self, p: &Element) {
        let me = self.setup.me.as_str();
        text(p, "h2", "", "Your champion");
        let all = add(p, "div", "ovr-look-champions");
        for (id, name) in PLAYED {
            let [_, art] = choice(&all, "small", &format!("me {id}"), name, id == me);
            picture(&art, &tile(id));
        }
        let (cards, worn) = (self.cards(), self.setup.skin());
        if cards.len() > 1 {
            let on = card_of(&cards, worn).map_or(0, |c| c.skin.num);
            let grid = add(p, "div", "ovr-look-skins");
            for c in &cards {
                let s = &c.skin;
                let act = if s.num == on { worn } else { s.num };
                let [b, art] = choice(&grid, "card", &format!("skin {act}"), &s.name, s.num == on);
                if let Some(q) = s.quality() {
                    style(&b, "--q", q);
                    class(&b, "q", true);
                }
                picture(&art, &loading(me, s.num));
                if !c.chromas.is_empty() {
                    let e = text(&art, "span", "count", &c.chromas.len().to_string());
                    let _ = e.insert_adjacent_html("afterbegin", icons::PALETTE);
                }
                if s.num != on || c.chromas.is_empty() {
                    continue;
                }
                let row = add(&grid, "div", "ovr-look-chromas");
                let [_, art] = choice(&row, "small", &format!("skin {}", s.num), "Base", worn == s.num);
                picture(&art, &loading(me, s.num));
                for x in &c.chromas {
                    let [_, art] = choice(&row, "small", &format!("skin {}", x.num), x.short(s), worn == x.num);
                    for (i, k) in ["--a", "--b"].iter().enumerate() {
                        x.colours.get(i).or(x.colours.first()).into_iter().for_each(|c| style(&art, k, c));
                    }
                    x.image.iter().for_each(|u| picture(&art, u));
                }
                self.say_chroma(&row);
            }
        } else if self.world.as_ref().is_some_and(|w| w.plain()) {
            text(p, "p", "", "Skins need the League models.");
        }
        let row = add(p, "div", "ovr-train-go");
        button(&row, "setup", "Done", "main");
    }
}
