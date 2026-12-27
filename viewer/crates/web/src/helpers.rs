//! Helpers drawn over the game, as the replay watcher has them: ranges, last hits, skill shots and more. Each has its own switch in one menu, kept
//! between games. What they show is worked out from the game (`ovr_player`), or was before (`format::Helpers`). One file for each kind.
mod dodge;
mod farm;
mod more;
mod ranges;

use crate::dom::*;
use ovr_player::format::{Helpers, Ms, Who};
use ovr_player::Replay;
use ovr_scene::stage::Drawn;
use wasm_bindgen::JsValue;
use web_sys::{CanvasRenderingContext2d as Ctx, Element, HtmlElement};

/// One switch.
pub struct Helper {
    /// Its own, without spaces or colons. Never changes: the choice is kept under it.
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    /// What it means, for the tooltip.
    pub tip: &'static str,
    /// On until the user says otherwise.
    pub on: bool,
}
/// All of them in the order of the menu.
fn all() -> impl Iterator<Item = &'static Helper> {
    [ranges::LIST, farm::LIST, dodge::LIST, more::LIST].into_iter().flatten()
}
const KEPT: &str = "overseer.viewer.helpers";

/// Which are on, kept in the browser.
pub struct Switches(ovr_player::switches::Switches);
impl Switches {
    fn storage() -> Option<web_sys::Storage> {
        window().local_storage().ok()?
    }
    pub fn load() -> Switches {
        Switches(ovr_player::switches::Switches::parse(&Switches::storage().and_then(|s| s.get_item(KEPT).ok()?).unwrap_or_default()))
    }
    pub fn on(&self, id: &str) -> bool {
        self.0.on(id, all().any(|h| h.id == id && h.on))
    }
    pub fn toggle(&mut self, id: &str) {
        let Some(h) = all().find(|h| h.id == id) else { return };
        self.0.toggle(id, h.on);
        // (a page that may not store keeps the choice until it is closed)
        if let Some(s) = Switches::storage() {
            let _ = s.set_item(KEPT, &self.0.words());
        }
    }
}

/// The moment a helper draws. Everything is asked for by time alone, so that a jump shows what playing shows.
pub struct Now<'a> {
    pub replay: &'a Replay,
    pub t: f64,
    /// Whose helpers: the one followed, else the player of the replay.
    pub me: Option<u8>,
    pub on: &'a Switches,
    /// Map units a pixel of the page is wide in the middle of the picture: for lines as thin from every height.
    pub px: f64,
    /// How wide and fast spells are; empty without the game's files.
    pub timings: &'a ovr_scene::Timings,
}
impl Now<'_> {
    pub fn ms(&self) -> Ms {
        self.t as Ms
    }
    /// What was worked out beforehand, if it is about `me`.
    pub fn made(&self) -> Option<&Helpers> {
        self.replay.helpers().filter(|h| h.me.is_some() && h.me == self.me)
    }
}
/// Where to write over the picture, in pixels of the page.
pub struct Paper<'a> {
    pub ctx: &'a Ctx,
    /// How large things are drawn: 1 in the game's own view on a usual screen.
    pub k: f64,
    /// A place on the map, so many units above the ground; None: not in the picture.
    pub pixel: &'a dyn Fn([f64; 2], f32) -> Option<[f64; 2]>,
    /// The health bar of a unit: left, top, width, height; None: not in the picture.
    pub bar: &'a dyn Fn(Who) -> Option<[f64; 4]>,
}

/// (player, slot) of spells whose ground a helper draws at this moment, so that nobody else does.
pub fn taken(n: &Now) -> Vec<(u8, u8)> {
    dodge::taken(n)
}
/// What lies on the ground.
pub fn shapes(n: &Now, out: &mut Vec<Drawn>) {
    ranges::shapes(n, out);
    farm::shapes(n, out);
    dodge::shapes(n, out);
    more::shapes(n, out);
}
/// What is written over the picture.
pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    ranges::write(n, p)?;
    farm::write(n, p)?;
    dodge::write(n, p)?;
    more::write(n, p)
}

/// Over the small map.
pub fn map(n: &Now, ctx: &Ctx, camera: &ovr_player::Camera) -> Result<(), JsValue> {
    more::map(n, ctx, camera)
}

/// The menu: a list of switches over the button that opens it.
pub struct Menu {
    e: HtmlElement,
    rows: Vec<(&'static str, HtmlElement)>,
}
impl Menu {
    pub fn new(parent: &Element) -> Menu {
        let e = add(parent, "div", "ovr-menu");
        let _ = e.set_attribute("role", "group");
        let _ = e.set_attribute("aria-label", "Helpers");
        let (mut rows, mut group) = (vec![], "");
        for h in all() {
            if h.group != group {
                group = h.group;
                text(&e, "p", "ovr-side-name", group);
            }
            let b = text(&e, "button", "ovr-switch", h.name);
            let _ = b.set_attribute("type", "button");
            let _ = b.set_attribute("role", "switch");
            crate::panel::ask(&b, &format!("helper {}", h.id));
            tip(&b, &format!("say {}", h.tip));
            rows.push((h.id, b));
        }
        Menu { e, rows }
    }
    pub fn toggle(&self) {
        let _ = self.e.class_list().toggle("on");
    }
    /// True if it was open.
    pub fn close(&self) -> bool {
        let was = self.e.class_list().contains("on");
        class(&self.e, "on", false);
        was
    }
    pub fn show(&self, s: &Switches) {
        for (id, b) in &self.rows {
            let _ = b.set_attribute("aria-checked", if s.on(id) { "true" } else { "false" });
        }
    }
}
