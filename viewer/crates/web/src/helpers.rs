//! Helpers drawn over the game, as the replay watcher has them: ranges, last hits, skill shots and more. Each has its own switch in one menu, kept
//! between games. What they show is worked out from the game (`ovr_player`), or was before (`format::Helpers`). One file for each kind.
mod bounce;
pub mod desk;
mod dodge;
mod farm;
mod fight;
mod looks;
mod more;
pub mod mouse;
mod ranges;
mod told;
mod wave;

use crate::dom::*;
pub use desk::{Desk, Ground};
use ovr_player::calm::Rank;
use ovr_player::format::{Helpers, Ms, Team, Who};
use ovr_player::rank::Own;
use ovr_player::room::Room;
use ovr_player::Replay;
use std::cell::Cell;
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
/// The camera looks where a good player would, else the one followed is always in the middle.
pub const SMART: &str = "camera";
/// The pointer at the edge of the picture moves the camera.
pub const EDGE: &str = "edge";
const VIEW: [Helper; 2] = [Helper { id: SMART, group: "Camera", name: "Smart camera", tip: "Follows as a good player looks: ahead in lane, toward the enemies in a fight, ahead of the way when walking. Off: the champion stays in the middle", on: true }, Helper { id: EDGE, group: "Camera", name: "Move at the edge", tip: "The pointer resting at the edge of the picture moves the camera, as in the game; not while it is locked on the champion", on: true }];
/// Only the words for one's rank; the ranks to choose from stand below it.
pub const FOR_RANK: &str = "rank";
/// The speed of a moment that was chosen from the list, with `SLOW` on.
pub const SLOW: &str = "slow";
pub const SLOWLY: f64 = 0.5;
const COACH: [Helper; 2] = [Helper { id: SLOW, group: "Coach", name: "Play moments slowly", tip: "A moment you go to in the coach's list plays at half speed. When it is over your own speed is back; a speed you choose meanwhile stays", on: false }, Helper { id: FOR_RANK, group: "Coach", name: "Only advice for my rank", tip: "One new thing a rank, on top of those before: the coach leaves out what comes later. Choose your rank below, or go by the one Overseer knows", on: false }];
/// All of them in the order of the menu.
fn all() -> impl Iterator<Item = &'static Helper> {
    [ranges::LIST, farm::LIST, wave::LIST, dodge::LIST, fight::LIST, told::LIST, more::LIST, bounce::LIST, looks::LIST, mouse::LIST, &VIEW, &COACH].into_iter().flatten()
}
/// It stands over the coach's list, not in the menu.
pub const ALL_NOTES: Helper = Helper {
    id: "notes-all",
    group: "Coach",
    name: "Show all notes",
    tip: "Also the notes on what is still to come: they tell how it ends. Off: a note opens once it is over, or when you click it",
    on: false,
};
/// Every switch there is.
fn known() -> impl Iterator<Item = &'static Helper> {
    all().chain([&ALL_NOTES])
}
const KEPT: &str = "overseer.viewer.helpers";
const KEPT_RANK: &str = "overseer.viewer.rank";

/// Which are on, and the rank chosen by hand, both kept in the browser.
pub struct Switches(ovr_player::switches::Switches, Own, Card);
/// The card of the fight on the picture.
#[derive(Default)]
pub struct Card {
    /// What it is made of stands in its place.
    opened: bool,
    /// Where it was drawn last, if a click opens it.
    at: Cell<Option<Room>>,
}
impl Switches {
    fn storage() -> Option<web_sys::Storage> {
        window().local_storage().ok()?
    }
    pub fn load() -> Switches {
        let kept = |key| Switches::storage().and_then(|s| s.get_item(key).ok()?).unwrap_or_default();
        Switches(ovr_player::switches::Switches::parse(&kept(KEPT)), Own::kept(&kept(KEPT_RANK)), Card::default())
    }
    pub fn opened(&mut self, on: bool) {
        self.2.opened = on;
    }
    pub fn on_card(&self, [x, y]: [f64; 2]) -> bool {
        self.2.at.get().is_some_and(|r| (r[0]..r[2]).contains(&x) && (r[1]..r[3]).contains(&y))
    }
    /// Leaves out the words for higher ranks, if that is on.
    pub fn leave_out(&self, r: &mut Replay) {
        r.for_my_rank(self.on(FOR_RANK), self.1.rank());
    }
    /// What the page knows.
    pub fn know_rank(&mut self, rank: Option<u8>) {
        self.1.page_says(rank);
    }
    /// Chosen by hand, or None for the page's, which also turns the switch on.
    pub fn choose_rank(&mut self, rank: Option<u8>) {
        self.1.choose(rank);
        if let Some(s) = Switches::storage() {
            let _ = match rank {
                Some(r) => s.set_item(KEPT_RANK, &r.to_string()),
                None => s.remove_item(KEPT_RANK),
            };
        }
        if !self.on(FOR_RANK) {
            self.toggle(FOR_RANK);
        }
    }
    pub fn on(&self, id: &str) -> bool {
        self.0.on(id, known().any(|h| h.id == id && h.on))
    }
    pub fn toggle(&mut self, id: &str) {
        let Some(h) = known().find(|h| h.id == id) else { return };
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
    /// This team's eyes are chosen and the player is of the other: helpers rest on what his team knew, so there are none.
    pub kept: Option<Team>,
    pub on: &'a Switches,
    /// Map units a pixel of the page is wide in the middle of the picture: for lines as thin from every height.
    pub px: f64,
    /// How wide and fast spells are; empty without the game's files.
    pub timings: &'a ovr_scene::Timings,
    pub cover: &'a ovr_scene::sight::Cover,
    /// Does this team see the ground at this place then?
    pub lit: &'a dyn Fn(ovr_player::format::Team, f64, [f64; 2]) -> bool,
    /// Something is about to hit: from where to where out of its way; None: there is no way out.
    pub step: Option<([f64; 2], Option<[f64; 2]>)>,
}
/// What `Steps` asks the ground: can one walk straight from one place to the other, and does this team see this place then?
pub struct Land<'a> {
    pub open: &'a dyn Fn([f64; 2], [f64; 2]) -> bool,
    pub lit: &'a dyn Fn(ovr_player::format::Team, f64, [f64; 2]) -> bool,
}
/// Worked out ten times a second, not for every picture.
#[derive(Default)]
pub struct Steps(Option<(StepKey, Option<Option<[f64; 2]>>)>);
/// Whose, the sample, how much of the file was there, and of which patch the spells.
type StepKey = (u8, Ms, Ms, String);
impl Steps {
    pub fn at(
        &mut self,
        r: &Replay,
        timings: &ovr_scene::Timings,
        me: Option<u8>,
        on: &Switches,
        t: f64,
        land: Land,
    ) -> Option<([f64; 2], Option<[f64; 2]>)> {
        let me = me.filter(|_| on.on(dodge::STEP))?;
        let key = (me, t.max(0.) as Ms / ovr_player::format::PLACE_MS, r.loaded(), timings.patch.clone());
        if self.0.as_ref().is_none_or(|x| x.0 != key) {
            self.0 = Some((key, ovr_motion::way(r, timings, me, t, land.open, &|t, at| (land.lit)(ovr_player::more::team_of(me), t, at)).map(|s| s.map(|s| s.to))));
        }
        let to = self.0.as_ref()?.1?;
        Some((r.champions(t).iter().find(|c| c.player == me)?.at, to))
    }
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

/// Why there is no word for the one that is followed.
pub fn eyes(team: Team) -> String {
    format!("You look with {}'s eyes: no notes and helpers for the other team", if team == Team::Blue { "Blue" } else { "Red" })
}
/// (player, slot) of spells whose ground a helper draws at this moment, so that nobody else does.
pub fn taken(n: &Now) -> Vec<(u8, u8)> {
    if n.kept.is_some() { vec![] } else { dodge::taken(n) }
}
/// What lies on the ground.
pub fn shapes(n: &Now, out: &mut Ground) {
    if n.kept.is_some() {
        return;
    }
    ranges::shapes(n, out);
    farm::shapes(n, out.at(Rank::LastHit));
    dodge::shapes(n, out.at(Rank::Dodge));
    more::shapes(n, out);
    bounce::shapes(n, out);
}
/// What is written over the picture.
pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    if let Some(team) = n.kept {
        return told::corner(p, &eyes(team));
    }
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
    if n.kept.is_some() {
        return Ok(());
    }
    more::map(n, ctx, camera)
}

/// The menu: a list of switches over the button that opens it.
pub struct Menu {
    e: HtmlElement,
    rows: Vec<(&'static str, HtmlElement)>,
    /// The groups, and the switch each begins with.
    groups: Vec<(&'static str, HtmlElement)>,
    /// The page's rank, then each to choose by hand.
    ranks: Vec<HtmlElement>,
    /// The mouse was saved in this game.
    pub mouse: bool,
}
impl Menu {
    pub fn new(parent: &Element) -> Menu {
        let e = add(parent, "div", "ovr-menu");
        let _ = e.set_attribute("role", "group");
        let _ = e.set_attribute("aria-label", "Helpers");
        // (columns in a box that is itself cut to the height of the picture go on sideways)
        let list = add(&e, "div", "ovr-menu-all");
        let (mut rows, mut groups, mut group, mut part) = (vec![], vec![], "", e.clone());
        let mut ranks = vec![];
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
            if h.id == FOR_RANK {
                let row = add(&part, "div", "ovr-ranks");
                let _ = row.set_attribute("role", "group");
                let _ = row.set_attribute("aria-label", "Your rank");
                let hand = ovr_player::format::RANKS.iter().enumerate().map(|(i, name)| (i.to_string(), *name));
                for (which, name) in std::iter::once(("page".to_string(), "")).chain(hand) {
                    let b = text(&row, "button", "", name);
                    let _ = b.set_attribute("type", "button");
                    crate::panel::ask(&b, &format!("rank {which}"));
                    ranks.push(b);
                }
            }
        }
        Menu { e, rows, groups, ranks, mouse: false }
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
        let there = |id: &str| match id {
            FOR_RANK => r.has_ranks(),
            mouse::MOUSE => self.mouse,
            _ => bounce::there(id, r),
        };
        for (id, name) in &self.groups {
            let _ = name.toggle_attribute_with_force("hidden", !there(id));
        }
        for (i, b) in self.ranks.iter().enumerate() {
            let on = s.1.hand().map_or(0, |r| usize::from(r) + 1) == i;
            if i == 0 {
                b.set_text_content(Some(&s.1.from_page()));
            }
            class(b, "on", on);
            let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
        }
        for (id, b) in &self.rows {
            let _ = b.toggle_attribute_with_force("hidden", !there(id));
            let _ = b.set_attribute("aria-checked", if s.on(id) { "true" } else { "false" });
        }
    }
}
