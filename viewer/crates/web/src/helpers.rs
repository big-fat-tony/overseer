//! Helpers drawn over the game, as the replay watcher has them: ranges, last hits, skill shots and more. Each has its own switch in one menu, kept
//! between games. What they show is worked out from the game (`ovr_player`), or was before (`format::Helpers`). One file for each kind.
mod bounce;
pub mod desk;
mod dodge;
mod farm;
mod fight;
mod more;
mod ranges;
mod told;
mod wave;

use crate::dom::*;
pub use desk::{Desk, Ground};
use ovr_player::calm::Rank;
use ovr_player::format::{Helpers, Ms, Who};
use ovr_player::Replay;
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
    [ranges::LIST, farm::LIST, wave::LIST, dodge::LIST, fight::LIST, told::LIST, more::LIST, bounce::LIST].into_iter().flatten()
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
        self.replay.made(self.me?)
    }
}
/// Where to write over the picture, in pixels of the page. Words and boxes go through `say`, `put` and `corner`, which keep them apart; only what
/// belongs into a health bar is drawn at once on `ctx`.
pub struct Paper<'a> {
    pub ctx: &'a Ctx,
    /// How large things are drawn: 1 in the game's own view on a usual screen.
    pub k: f64,
    /// A place on the map, so many units above the ground; None: not in the picture.
    pub pixel: &'a dyn Fn([f64; 2], f32) -> Option<[f64; 2]>,
    /// The health bar of a unit: left, top, width, height; None: not in the picture.
    pub bar: &'a dyn Fn(Who) -> Option<[f64; 4]>,
    pub desk: &'a Desk,
}
impl Paper<'_> {
    /// Whom the next words are about, see `Desk::of`: `p.of(unit).say(..)`
    pub fn of(&self, who: impl std::hash::Hash) -> &Self {
        self.desk.of(who);
        self
    }
    /// Words around a place, or as near as there is room. `size` for `k` = 1.
    #[track_caller]
    pub fn say(&self, rank: Rank, s: impl Into<String>, at: [f64; 2], size: f64, colour: &'static str) {
        self.say_faint(rank, s, at, size, colour, 1.);
    }
    #[track_caller]
    pub fn say_faint(&self, rank: Rank, s: impl Into<String>, at: [f64; 2], size: f64, colour: &'static str, alpha: f64) {
        self.desk.say(self.ctx, rank, s, at, size * self.k, colour, alpha);
    }
}

/// (player, slot) of spells whose ground a helper draws at this moment, so that nobody else does.
pub fn taken(n: &Now) -> Vec<(u8, u8)> {
    dodge::taken(n)
}
/// What lies on the ground.
pub fn shapes(n: &Now, out: &mut Ground) {
    ranges::shapes(n, out);
    farm::shapes(n, out.at(Rank::LastHit));
    dodge::shapes(n, out.at(Rank::Dodge));
    more::shapes(n, out);
    bounce::shapes(n, out);
}
/// What is written over the picture.
pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    ranges::write(n, p)?;
    farm::write(n, p)?;
    dodge::write(n, p)?;
    more::write(n, p)?;
    wave::write(n, p)?;
    fight::write(n, p)?;
    told::write(n, p)?;
    bounce::write(n, p)
}

/// Over the small map.
pub fn map(n: &Now, ctx: &Ctx, camera: &ovr_player::Camera) -> Result<(), JsValue> {
    more::map(n, ctx, camera)
}

/// The menu: a list of switches over the button that opens it.
pub struct Menu {
    e: HtmlElement,
    rows: Vec<(&'static str, HtmlElement)>,
    /// The groups, and the switch each begins with.
    groups: Vec<(&'static str, HtmlElement)>,
}
impl Menu {
    pub fn new(parent: &Element) -> Menu {
        let e = add(parent, "div", "ovr-menu");
        let _ = e.set_attribute("role", "group");
        let _ = e.set_attribute("aria-label", "Helpers");
        // (columns in a box that is itself cut to the height of the picture go on sideways)
        let list = add(&e, "div", "ovr-menu-all");
        let (mut rows, mut groups, mut group, mut part) = (vec![], vec![], "", e.clone());
        for h in all() {
            if h.group != group {
                group = h.group;
                part = add(&list, "div", "ovr-menu-group");
                text(&part, "p", "ovr-side-name", group);
                groups.push((h.id, part.clone()));
            }
            let b = text(&part, "button", "ovr-switch", h.name);
            let _ = b.set_attribute("type", "button");
            let _ = b.set_attribute("role", "switch");
            crate::panel::ask(&b, &format!("helper {}", h.id));
            tip(&b, &format!("say {}", h.tip));
            rows.push((h.id, b));
        }
        Menu { e, rows, groups }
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
    /// Switches this game has no use for are left out.
    pub fn show(&self, s: &Switches, r: &Replay) {
        for (id, name) in &self.groups {
            let _ = name.toggle_attribute_with_force("hidden", !bounce::there(id, r));
        }
        for (id, b) in &self.rows {
            let _ = b.toggle_attribute_with_force("hidden", !bounce::there(id, r));
            let _ = b.set_attribute("aria-checked", if s.on(id) { "true" } else { "false" });
        }
    }
}
