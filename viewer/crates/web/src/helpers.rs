//! Helpers drawn over the game, as the replay watcher has them: ranges, last hits, skill shots and more. Each has its own switch in one menu, "Overlays", kept
//! between games. What they show is worked out from the game (`ovr_player`), or was before (`format::Helpers`). One file for each kind.
pub mod above;
mod bounce;
pub mod desk;
mod dodge;
mod farm;
mod fight;
mod looks;
mod more;
pub mod mouse;
pub mod ranges;
mod told;
pub mod under;
mod wave;

use crate::dom::*;
use crate::panel::Whose;
pub use desk::{Desk, Ground};
use ovr_motion::Areas;
use ovr_player::calm::Rank;
use ovr_player::laners::{of_another, Came};
use ovr_player::plan::{held, May, Word};
use ovr_player::format::{Helpers, Ms, Team, Who, PLACE_MS};
use ovr_player::rank::Own;
use ovr_player::room::Room;
use ovr_player::{Colours, Replay};
use under::Label;
use std::cell::Cell;
use std::collections::HashMap;
use std::hash::Hash;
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
/// One's own champion is green, not yellow.
pub const OWN_GREEN: &str = "own-green";
/// The camera goes where the player's own did.
pub const MINE: &str = "my-view";
const VIEW: [Helper; 3] = [Helper { id: MINE, group: "Camera", name: "My view", tip: "The camera moves as yours did while you played, with your mouse where it was. Worked out from your clicks and camera keys; where that says too little, the camera chosen below takes over", on: false }, Helper { id: SMART, group: "Camera", name: "Smart camera", tip: "Follows as a good player looks: ahead in lane, toward the enemies in a fight, ahead of the way when walking. Off: the champion stays in the middle", on: true }, Helper { id: EDGE, group: "Camera", name: "Move at the edge", tip: "The pointer resting at the edge of the picture moves the camera, as in the game; not while it is locked on the champion", on: true }];
/// Only the words for one's rank; the ranks to choose from stand below it.
pub const FOR_RANK: &str = "rank";
/// The speed of a moment that was chosen from the list, with `SLOW` on.
pub const SLOW: &str = "slow";
pub const SLOWLY: f64 = 0.5;
const COACH: [Helper; 2] = [Helper { id: SLOW, group: "Coach", name: "Play moments slowly", tip: "A moment you go to in the coach's list plays at half speed. When it is over your own speed is back; a speed you choose meanwhile stays", on: false }, Helper { id: FOR_RANK, group: "Coach", name: "Only advice for my rank", tip: "One new thing a rank, on top of those before: the coach leaves out what comes later. Choose your rank below, or go by the one Overseer knows", on: false }];
/// What the picture has of the game itself, in numbers and words.
pub const GOLD: &str = "gold";
pub const DAMAGE: &str = "damage";
/// Those of every champion, not only of the one followed.
const EVERYBODY: &str = "numbers-all";
pub const LEVELS: &str = "levels";
pub const NEWS: &str = "news";
pub const MARKS: &str = "coach-marks";
/// The ground of every spell: off, only where the spell has no look of its own at that moment, or with `AREAS_ALWAYS` everywhere. One row of three.
const AREAS: &str = "spell-areas";
const AREAS_ALWAYS: &str = "spell-areas-always";
pub const HIT_RINGS: &str = "hit-rings";
/// (what, its word in `Ask`, its button)
const CHOICES: [(Areas, &str, &str); 3] = [(Areas::Usual, "usual", "Usual"), (Areas::Always, "always", "Always"), (Areas::Never, "off", "Off")];
/// "usual"
pub fn areas_of(word: &str) -> Option<Areas> {
    CHOICES.iter().find(|c| c.1 == word).map(|c| c.0)
}
const NOTES: &str = "Notes in the picture";
pub const TIMES: &str = "great-monsters";
const TOLD: &str = "Numbers and news";
/// What the flat map has too, for when there is no 3D: the menu leaves out the others there.
const FLAT: [&str; 9] = [MARKS, TIMES, NEWS, "jungler", "lost", OWN_GREEN, mouse::MOUSE, SLOW, FOR_RANK];
const NUMBERS: [Helper; 10] = [
    Helper {
        id: AREAS,
        group: "Spells and dodging",
        name: "Areas of spells",
        tip: "The ground a spell takes, in colour, and lines between champions. Usual: only where the game's own look of the spell is not to be seen here. Off: never, then a few spells are hardly to be seen",
        on: true,
    },
    // (a button in the row before)
    Helper { id: AREAS_ALWAYS, group: "Spells and dodging", name: "Areas of spells, always", tip: "", on: false },
    Helper { id: HIT_RINGS, group: "Spells and dodging", name: "Rings at a hit", tip: "A ring around whoever a spell hits, and a short glow at the feet of whoever is hurt, healed or shielded", on: true },
    Helper { id: MARKS, group: NOTES, name: "What the coach marks", tip: "Rings, lines and words on the picture that belong to a note of the coach, while it lasts", on: true },
    Helper { id: TIMES, group: "Map and sight", name: "Dragon, grubs and Baron", tip: "At the top of the picture: which of the great monsters are up, and when the next ones come", on: true },
    Helper { id: DAMAGE, group: TOLD, name: "Damage numbers", tip: "Over whom you hit, and smaller over you what you take (D)", on: true },
    Helper { id: GOLD, group: TOLD, name: "Gold numbers", tip: "The gold you get, where you get it (G)", on: true },
    Helper {
        id: EVERYBODY,
        group: TOLD,
        name: "Numbers of all champions",
        tip: "Damage and gold of everybody, not only of the champion you follow",
        on: false,
    },
    Helper { id: LEVELS, group: TOLD, name: "Level ups", tip: "The new level over a champion who gets one", on: true },
    Helper {
        id: NEWS,
        group: TOLD,
        name: "Kills and purchases",
        tip: "At the right of the picture: who killed whom, towers and monsters, and what was bought",
        on: true,
    },
];
/// The groups of the menu from top to bottom: what is drawn over the game. `All off` turns off these.
const OVERLAYS: [&str; 9] =
    ["Ranges", "Spells and dodging", "Cooldowns", "Last hits and waves", "Fights", "Map and sight", TOLD, NOTES, "Your mouse"];
/// And below them what is none: how the picture looks and moves, and what the coach says.
const OTHERS: [&str; 3] = ["Camera", "Picture", "Coach"];
fn overlays() -> impl Iterator<Item = (&'static str, bool)> {
    all().filter(|h| OVERLAYS.contains(&h.group)).map(|h| (h.id, h.on))
}
/// All of them; the menu has them by their groups.
fn all() -> impl Iterator<Item = &'static Helper> {
    [
        ranges::LIST,
        farm::LIST,
        wave::LIST,
        dodge::LIST,
        fight::LIST,
        bounce::LIST,
        above::LIST,
        told::LIST,
        more::LIST,
        looks::LIST,
        &NUMBERS,
        mouse::LIST,
        &VIEW,
        under::LIST,
        &COACH,
    ]
    .into_iter()
    .flatten()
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
const KEPT_SIDE: &str = "overseer.viewer.side";
/// "30000 1": the minimap's size and side in the game of the last recording.
const KEPT_MAP: &str = "overseer.viewer.minimap";
const KEPT_RANK: &str = "overseer.viewer.rank";

/// Which are on, and the rank chosen by hand, both kept in the browser.
pub struct Switches(ovr_player::switches::Switches, Own, Card, bool);
/// The card of the fight on the picture.
#[derive(Default)]
pub struct Card {
    /// What it is made of stands in its place.
    opened: bool,
    /// Where it was drawn last, if a click opens it.
    at: Cell<Option<Room>>,
}
impl Switches {
    pub fn storage() -> Option<web_sys::Storage> {
        window().local_storage().ok()?
    }
    pub fn load() -> Switches {
        let kept = |key| Switches::storage().and_then(|s| s.get_item(key).ok()?).unwrap_or_default();
        Switches(ovr_player::switches::Switches::parse(&kept(KEPT)).moved("above", above::OWN), Own::kept(&kept(KEPT_RANK)), Card::default(), kept(KEPT_SIDE) != "closed")
    }
    /// Nothing is on, whatever is kept.
    pub fn none() -> Switches {
        let all: Vec<String> = known().map(|h| format!("{}:0", h.id)).collect();
        Switches(ovr_player::switches::Switches::parse(&all.join(" ")), Own::kept(""), Card::default(), false)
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
    /// How large the small map is in the player's own game, and is it on the left? From the settings saved with the mouse: of this game, else of the last one that
    /// had them, for they hardly change; else the largest, which is the easiest to read.
    pub fn minimap(saved: Option<&ovr_mouse::Saved>) -> (i32, bool) {
        use ovr_mouse::{format::Setting, Saved};
        let kept = Switches::storage();
        if let Some(Saved::Whole(t)) = saved {
            if let Some(scale) = t.setting(Setting::MinimapScale) {
                let left = t.setting(Setting::MinimapFlipped).is_some_and(|v| v > 0);
                if let Some(s) = kept {
                    let _ = s.set_item(KEPT_MAP, &format!("{scale} {}", u8::from(left)));
                }
                return (scale, left);
            }
        }
        let words = kept.and_then(|s| s.get_item(KEPT_MAP).ok()?).unwrap_or_default();
        let read = words.split_once(' ').and_then(|(s, l)| Some((s.parse().ok()?, l == "1")));
        read.unwrap_or((ovr_player::shown::LARGEST, false))
    }
    /// Are the notes beside the picture open? As it was left last time.
    pub fn side(&self) -> bool {
        self.3
    }
    pub fn turn_side(&mut self) {
        self.3 = !self.3;
        if let Some(s) = Switches::storage() {
            let _ = s.set_item(KEPT_SIDE, if self.3 { "open" } else { "closed" });
        }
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
        self.keep();
    }
    fn set(&mut self, id: &str, on: bool) {
        if self.on(id) != on {
            self.toggle(id);
        }
    }
    /// Nothing is drawn over the game any more; or what was from the start.
    pub fn overlays(&mut self, usual: bool) {
        if usual {
            self.0.as_usual(overlays())
        } else {
            self.0.all_off(overlays())
        }
        self.keep();
    }
    pub fn areas(&self) -> Areas {
        match (self.on(AREAS), self.on(AREAS_ALWAYS)) {
            (false, _) => Areas::Never,
            (true, false) => Areas::Usual,
            (true, true) => Areas::Always,
        }
    }
    pub fn set_areas(&mut self, a: Areas) {
        self.set(AREAS, a != Areas::Never);
        self.set(AREAS_ALWAYS, a == Areas::Always);
    }
    /// Whose numbers rise over the champions, `GOLD` or `DAMAGE`.
    pub fn whose(&self, id: &str) -> Whose {
        match (self.on(id), self.on(EVERYBODY)) {
            (false, _) => Whose::Nobody,
            (true, false) => Whose::Own,
            (true, true) => Whose::All,
        }
    }
    pub fn set_whose(&mut self, id: &str, whose: Whose) {
        self.set(id, whose != Whose::Nobody);
        if whose != Whose::Nobody {
            self.set(EVERYBODY, whose == Whose::All);
        }
    }
    fn keep(&self) {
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
    /// Which side has which colour.
    pub colours: Colours,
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
/// Worked out ten times a second, not for every picture: the last few.
#[derive(Default)]
pub struct Steps {
    key: StepKey,
    ways: HashMap<Ms, Option<Option<[f64; 2]>>>,
    /// See `Replay::may_say`.
    may: HashMap<(u8, Ms), May>,
    /// Does somebody's headline stand there?
    shown: HashMap<(u8, Ms), bool>,
    /// See `Replay::came`.
    came: HashMap<(u8, Ms), Option<Came>>,
}
/// Whose, how much of the file was there, and of which patch the spells.
type StepKey = (u8, (Ms, u32), String);
/// So many are kept: what the words ask for is mostly up to four seconds before, for four or five champions.
const SAMPLES: usize = 512;
fn kept<K: Eq + Hash, T: Clone>(all: &mut HashMap<K, T>, key: K, make: impl FnOnce() -> T) -> T {
    if all.len() >= SAMPLES && !all.contains_key(&key) {
        all.clear();
    }
    all.entry(key).or_insert_with(make).clone()
}
impl Steps {
    fn about(&mut self, r: &Replay, timings: &ovr_scene::Timings, me: u8) {
        if (self.key.0, self.key.1, &self.key.2) != (me, (r.loaded(), r.sights()), &timings.patch) {
            *self = Steps { key: (me, (r.loaded(), r.sights()), timings.patch.clone()), ..Default::default() };
        }
    }
    fn way(&mut self, r: &Replay, timings: &ovr_scene::Timings, me: u8, t: Ms, land: &Land) -> Option<Option<[f64; 2]>> {
        kept(&mut self.ways, t, || ovr_motion::way(r, timings, me, t.into(), land.open, &|t, at| (land.lit)(ovr_player::more::team_of(me), t, at)).map(|s| s.map(|s| s.to)))
    }
    pub fn at(&mut self, r: &Replay, timings: &ovr_scene::Timings, me: Option<u8>, on: &Switches, t: f64, land: &Land) -> Option<([f64; 2], Option<[f64; 2]>)> {
        let me = me.filter(|_| on.on(dodge::STEP))?;
        self.about(r, timings, me);
        let to = self.way(r, timings, me, t.max(0.) as Ms / PLACE_MS * PLACE_MS, land)?;
        Some((r.champions(t).iter().find(|c| c.player == me)?.at, to))
    }
    /// What stands under the champions, only by the moment. One's own has one line, whichever of the two switches is on, and none while a spell comes at them:
    /// then where to step is the one thing to do. `me`: whose side knows it.
    pub fn labels(&mut self, r: &Replay, timings: &ovr_scene::Timings, me: Option<u8>, on: &Switches, t: f64, land: &Land) -> Vec<Label> {
        let (plan, lane, step) = (on.on(under::PLAN), on.on(under::LANERS), on.on(dodge::STEP));
        let Some(me) = me.filter(|_| plan || lane) else { return vec![] };
        self.about(r, timings, me);
        let team = ovr_player::more::team_of(me);
        let tenth = t.max(0.) as Ms / PLACE_MS;
        let mut who: Vec<u8> = r.laners().filter(|p| lane && *p != me).collect();
        who.sort_by_key(|p| ovr_player::more::team_of(*p) != team);
        if plan || r.laners().any(|p| p == me) {
            who.insert(0, me);
        }
        let mut out = vec![];
        for p in who {
            let mut free = |s: &mut Steps, t: Ms| {
                let may = kept(&mut s.may, (p, t), || match r.may_say(p, t) {
                    May::Yes if !r.may_tell(Some(team), p, t) => May::NoNew,
                    may => may,
                });
                if step && p == me && s.way(r, timings, me, t, land).is_some() {
                    return May::No;
                }
                may
            };
            let Some(says) = r.headline(p, tenth * PLACE_MS, &mut |t| free(self, t)).filter(|s| p == me || Replay::wants(s)) else { continue };
            let came = |s: &mut Steps, t: Ms| kept(&mut s.came, (p, t), || r.came(Some(team), p, t));
            // (never without the headline)
            let how = held(tenth, &mut |i| match lane && self.stands(r, p, i * PLACE_MS, p == me, &mut free) {
                true => Word::Is(came(self, i * PLACE_MS)),
                false => Word::Hush,
            });
            let (name, says) = if p == me { (String::new(), says.into()) } else { (r.name(p).into(), of_another(says)) };
            out.push(Label { player: p, name, ours: ovr_player::more::team_of(p) == team, says, came: how });
        }
        out
    }
    /// Does a headline of `p` stand there at `t`?
    fn stands(&mut self, r: &Replay, p: u8, t: Ms, own: bool, free: &mut dyn FnMut(&mut Steps, Ms) -> May) -> bool {
        if let Some(was) = self.shown.get(&(p, t)) {
            return *was;
        }
        let is = r.headline(p, t, &mut |t| free(self, t)).is_some_and(|s| own || Replay::wants(s));
        kept(&mut self.shown, (p, t), || is)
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
pub fn eyes(team: Team, colours: Colours) -> String {
    let whose = match colours.name(team) {
        "Allies" => "your team's",
        "Enemies" => "the enemies'",
        "Blue" => "Blue's",
        _ => "Red's",
    };
    format!("You look with {whose} eyes: no notes and helpers for the other team")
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
        return told::corner(p, &eyes(team, n.colours));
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

/// The menu: a list of switches below the button that opens it. The button is always there, also while the timeline is away.
pub struct Menu {
    e: HtmlElement,
    button: HtmlElement,
    /// With the words that say why it has nothing for the one followed.
    rows: Vec<(&'static str, HtmlElement, HtmlElement)>,
    groups: Vec<(&'static str, HtmlElement)>,
    /// The page's rank, then each to choose by hand.
    ranks: Vec<HtmlElement>,
    /// What to do with the areas of spells, as in `CHOICES`.
    areas: Vec<HtmlElement>,
    /// The mouse was saved in this game.
    pub mouse: bool,
}
impl Menu {
    pub fn new(parent: &Element) -> Menu {
        let button = add(parent, "button", "ovr-overlays");
        button.set_inner_html(crate::icons::LAYERS);
        text(&button, "span", "", "Overlays");
        let _ = button.set_attribute("type", "button");
        let _ = button.set_attribute("aria-expanded", "false");
        tip(&button, "say Turn on and off what is drawn over the game: ranges, dodging, last hits and more (H)");
        crate::panel::ask(&button, "helpers");
        let e = add(parent, "div", "ovr-menu");
        let _ = e.set_attribute("role", "group");
        let _ = e.set_attribute("aria-label", "Overlays");
        // (columns in a box that is itself cut to the height of the picture go on sideways)
        let head = add(&e, "div", "ovr-menu-head");
        for (what, name, says) in
            [("off", "All off", "Nothing is drawn over the game"), ("usual", "Back to usual", "The overlays as they were when you first opened a replay")]
        {
            let b = text(&head, "button", "", name);
            let _ = b.set_attribute("type", "button");
            crate::panel::ask(&b, &format!("overlays {what}"));
            tip(&b, &format!("say {says}. Camera, picture and coach stay as they are"));
        }
        let (mut rows, mut groups, mut ranks, mut areas) = (vec![], vec![], vec![], vec![]);
        let lists = [add(&e, "div", "ovr-menu-all"), add(&e, "div", "ovr-menu-all ovr-menu-others")];
        for (group, list) in OVERLAYS.iter().map(|g| (*g, &lists[0])).chain(OTHERS.iter().map(|g| (*g, &lists[1]))) {
            let part = add(list, "div", "ovr-menu-group");
            text(&part, "p", "ovr-side-name", group);
            groups.push((group, part));
        }
        for h in all() {
            // (none gets lost: one with a group that is not named above stands at the end)
            let Some((_, part)) = groups.iter().find(|g| g.0 == h.group).or(groups.last()) else { continue };
            if h.id == AREAS_ALWAYS {
                continue;
            }
            if h.id == AREAS {
                let row = add(part, "div", "ovr-three");
                let name = text(&row, "span", "", h.name);
                tip(&name, &format!("say {}", h.tip));
                let _ = row.set_attribute("role", "group");
                let _ = row.set_attribute("aria-label", h.name);
                let all = add(&row, "div", "");
                for (_, word, name) in CHOICES {
                    let b = text(&all, "button", "", name);
                    let _ = b.set_attribute("type", "button");
                    crate::panel::ask(&b, &format!("areas {word}"));
                    areas.push(b);
                }
                let why = add(&name, "small", "");
                rows.push((h.id, row, why));
                continue;
            }
            let b = add(part, "button", "ovr-switch");
            let why = add(&text(&b, "span", "", h.name), "small", "");
            let _ = b.set_attribute("type", "button");
            let _ = b.set_attribute("role", "switch");
            crate::panel::ask(&b, &format!("helper {}", h.id));
            tip(&b, &format!("say {}", h.tip));
            rows.push((h.id, b, why));
            if h.id == FOR_RANK {
                let row = add(part, "div", "ovr-ranks");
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
        Menu { e, button, rows, groups, ranks, areas, mouse: false }
    }
    pub fn toggle(&self) {
        self.turn(!self.is_open());
    }
    fn turn(&self, on: bool) {
        class(&self.e, "on", on);
        class(&self.button, "on", on);
        let _ = self.button.set_attribute("aria-expanded", if on { "true" } else { "false" });
    }
    /// Is this a part of it, or its button?
    pub fn has(&self, e: &Element) -> bool {
        self.e.contains(Some(e)) || self.button.contains(Some(e))
    }
    pub fn is_open(&self) -> bool {
        self.e.class_list().contains("on")
    }
    /// Its right edge on the page, for one of its rows.
    pub fn right_of(&self, row: &Element) -> Option<f64> {
        self.e.contains(Some(row)).then(|| self.e.get_bounding_client_rect().right())
    }
    /// True if it was open.
    pub fn close(&self) -> bool {
        let was = self.is_open();
        self.turn(false);
        was
    }
    /// Switches this game, or the flat map, has no use for are left out. `me`: whom the helpers work for.
    pub fn show(&self, s: &Switches, r: &Replay, me: Option<u8>, flat: bool) {
        let there = |id: &str| match id {
            _ if flat && !FLAT.contains(&id) => false,
            FOR_RANK => r.has_ranks(),
            mouse::MOUSE => self.mouse,
            MINE => self.mouse && r.orders.is_some(),
            _ => bounce::there(id, r),
        };
        for (group, e) in &self.groups {
            let _ = e.toggle_attribute_with_force("hidden", !all().any(|h| h.group == *group && there(h.id)));
        }
        for (i, b) in self.ranks.iter().enumerate() {
            let on = s.1.hand().map_or(0, |r| usize::from(r) + 1) == i;
            if i == 0 {
                b.set_text_content(Some(&s.1.from_page()));
            }
            class(b, "on", on);
            let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
        }
        for ((a, ..), b) in CHOICES.iter().zip(&self.areas) {
            class(b, "on", *a == s.areas());
            let _ = b.set_attribute("aria-pressed", if *a == s.areas() { "true" } else { "false" });
        }
        // (nothing while the file is still on its way)
        let me = me.filter(|_| r.loaded() >= r.end());
        for (id, b, why) in &self.rows {
            let says = me.filter(|_| s.on(id)).and_then(|me| r.nothing_from(id, me));
            why.set_text_content(says.as_deref());
            let _ = b.toggle_attribute_with_force("hidden", !there(id));
            if *id != AREAS {
                let _ = b.set_attribute("aria-checked", if s.on(id) { "true" } else { "false" });
            }
        }
    }
}
