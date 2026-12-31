//! The replay viewer for web pages and web views. From JavaScript:
//!
//! ```js
//! import init, { Viewer } from "./pkg/ovr_web.js"
//! await init()
//! const v = new Viewer(element, { map: "map11.ovmap" })
//! await v.load("game.ovr")   // or v.loadBytes(uint8array)
//! v.on("time", s => ...)           // also "event", "state", "ready", "error"
//! v.seek(754.2); v.play(); v.follow(3); v.destroy()
//! ```
//! Times are seconds of game time, players 0-9.
mod book;
#[cfg(feature = "count")]
mod count;
mod cursor;
mod dom;
mod ears;
mod gold;
mod helpers;
mod hud;
mod icons;
mod load;
mod paint;
mod over;
mod mine;
mod noise;
mod panel;
mod parts;
mod sparks;
mod pictures;
mod tip;
mod train;
mod world;

use dom::*;
use load::Pack;
use ovr_player::format::{BuildingKind, Ms, Team, UnitKind, Who, PLAYERS};
use ovr_motion::eye::{self, Camera3};
use ovr_player::aim::{self, from_distance};
use ovr_player::room::{hidden, Room};
use ovr_player::{Camera, Clock, Colours, Replay};
use paint::{Ground, Painter, Sight, View};
use panel::{Ask, Hold, Panel, Whose};
use tip::{Over, Tip};
use world::World;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Element, HtmlElement, KeyboardEvent, MouseEvent, PointerEvent, ReadableStreamDefaultReader, Response, WheelEvent};

const DDRAGON: &str = "https://ddragon.leagueoflegends.com/cdn";
/// So much of the map is across the screen when following starts.
const FOLLOW_WIDTH: f64 = 3800.;
/// The words around the map change this often while it plays, in ms.
const WORDS_MS: f64 = 100.;
/// A frame's jump in game time that counts as a seek and not as playing: no events are told for it.
const LEAP_MS: f64 = 10_000.;
/// After the last change the same picture is drawn this many times more: in the web view of macOS the canvas gives a picture drawn only once
/// one drawing late, so that a paused jump would leave the place before it standing under the new words.
const AGAIN: u8 = 2;

/// So often it looks for the game's cursor, and so long (ms) after the last time.
const CURSOR_TIMES: usize = 30;
const CURSOR_AGAIN_MS: i32 = 10_000;

/// Within so many pixels of the edge of the picture, for so many ms, the pointer pushes the camera: passing by to the lists beside it does not.
const EDGE: f64 = 12.;
const REST_MS: f64 = 300.;

/// A jump no longer than this is a step.
const STEP_MS: f64 = 1000.;

struct App {
    replay: Replay,
    clock: Clock,
    /// Of the flat map, which is there until the 3D picture is, or where that can't be.
    camera: Camera,
    world: Option<World>,
    /// The 3D picture is on its way, from this pack if there is one.
    comes: Option<Option<Pack>>,
    /// The moment and place whose models were asked for while it comes.
    ahead: Option<(u32, [f32; 2], usize, usize)>,
    camera3: Camera3,
    /// The view of the last picture: on its way back to the one followed it is not yet where `camera3` is.
    drawn: Camera3,
    /// Who was followed last in this replay. The words, helpers, teammates and colours are theirs also on the whole map; the key goes back to them.
    last: Option<u8>,
    /// Arrow keys that are down (left, right, up, down), and where the pointer rests at the edge of the picture, since when; never, if the
    /// camera was given back meanwhile: then it has to leave the edge first.
    arrows: [bool; 4],
    edge: Option<([f32; 2], f64)>,
    /// Where the player's own camera was; whether it has the camera now, and how far away the camera was before.
    mine: mine::MyView,
    on_mine: Option<f32>,
    /// The way of the smart camera, and for whom and what it was worked out.
    way: Option<(WayKey, Option<aim::Path>)>,
    sight: Sight,
    painter: Painter,
    /// The map in the corner, always whole.
    mini: Painter,
    mini_camera: Camera,
    panel: Panel,
    dirty: Rc<Cell<bool>>,
    /// How many pictures of the same moment are still to be drawn.
    again: u8,
    /// (the words are behind, last written at)
    words: (bool, f64),
    /// What lies fixed over the picture, as of the last words.
    fixed: Vec<Room>,
    frame: f64,
    waiting: bool,
    /// It plays as soon as there is a picture (`setState`).
    resume: bool,
    filled: bool,
    /// The last time told to the page.
    told: f64,
    told_state: Option<(bool, f64, Option<u8>)>,
    /// Where the last jump in time went; nothing from before it is told as news.
    jumped: f64,
    /// Told after the borrow ends: the page may call back.
    out: Vec<(&'static str, JsValue)>,
    drag: Option<(i32, f64, f64, f64)>,
    /// The drag turns the camera instead of moving it.
    turning: bool,
    scrub: Option<i32>,
    /// The pointer that holds the small map.
    on_mini: Option<i32>,
    /// Which loading is the current one.
    load: u32,
    closed: bool,
    icons: String,
    /// The page answers "whatif".
    answers: bool,
    book: book::Book,
    tip: Tip,
    /// Where the pointer is on the page, and over what; None: elsewhere, or holding the map.
    pointer: Option<([f64; 2], Element)>,
    /// On which of the spells over the health bars.
    hover: ovr_player::above::Hover,
    /// The game's cursor, and whether it is now that over an enemy; None: the usual pointer.
    cursor: Option<(cursor::Cursor, bool)>,
    switches: helpers::Switches,
    noise: noise::Noise,
    /// Where the pack is.
    assets: Option<String>,
    board: ovr_player::shown::Board,
    bar: ovr_player::shown::Bar,
    /// The small map: how large, and is it on the left?
    corner: (i32, bool),
    /// The pointer asks for the timeline (None: it stays as it is), and so does a key that went to one of its buttons.
    low: Option<bool>,
    on_bar: bool,
    /// Where one can walk.
    floor: Option<ovr_map::Floor>,
    /// The same walls, and what is known of the turrets, for as long as there is no pack with a map.
    flat: (ovr_scene::sight::Cover, ovr_motion::platings::Counter),
}
/// Player, with the eyes of which team, 100 times the width over the height, the height in pixels, up to when the game is there, and whether the
/// wishes are.
type WayKey = (u8, Option<Team>, i32, i32, (Ms, u32), bool);
/// Left, right, up, down.
fn arrow(key: &str) -> Option<usize> {
    ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].iter().position(|k| *k == key)
}
type Shared = Rc<RefCell<App>>;
/// Whether a team sees a champion.
fn sees(r: &Replay, team: Team, h: u8, t: f64) -> bool {
    r.champions(t).iter().any(|c| c.player == h && r.seen_by(Some(team), c, t.max(0.) as Ms))
}
/// The walls of the flat map, for whom a turret hides from. Its brush is left out: no building stands in any.
fn walls(floor: &ovr_map::Floor) -> ovr_scene::sight::Cover {
    const CELL: f32 = 50.;
    const SIDE: u32 = 300;
    let middle = |i: u32| (f64::from(i) + 0.5) * f64::from(CELL);
    let cells = (0..SIDE * SIDE).map(|i| u8::from(floor.wall([middle(i % SIDE), middle(i / SIDE)]))).collect();
    ovr_scene::sight::Cover::new(&ovr_scene::Ground { low: [0.; 2], cell: CELL, width: SIDE, height: SIDE, heights: vec![], cells })
}

fn object(fields: &[(&str, JsValue)]) -> JsValue {
    let o = js_sys::Object::new();
    for (k, v) in fields {
        let _ = js_sys::Reflect::set(&o, &(*k).into(), v);
    }
    o.into()
}

impl App {
    fn touch(&mut self) {
        self.dirty.set(true);
        self.words.0 = true;
    }
    fn seek(&mut self, t: f64) {
        let was = self.clock.t();
        self.clock.seek(t);
        self.noise.stop();
        self.camera3.no_glide();
        // (step by step is like playing)
        if (self.clock.t() - was).abs() > STEP_MS || self.clock.t() < self.jumped {
            self.jumped = self.clock.t();
        }
        // (also to where it already is: a moment looks the same whatever was before)
        let by = self.clock.t() - was;
        // (seconds of the page and back again are a hair off)
        if by <= 0. || by > STEP_MS + 1. {
            self.words_anew();
        }
        self.told = self.clock.t();
        self.out.push(("time", (self.clock.t() / 1000.).into()));
        self.touch();
    }
    /// To a moment of the coach's list: where it begins and ends.
    fn go_to(&mut self, [t, end]: [f64; 2]) {
        self.seek(t);
        if self.switches.on(helpers::SLOW) {
            self.clock.moment(t, end, helpers::SLOWLY);
        }
    }
    fn words_anew(&mut self) {
        if let Some(w) = &mut self.world {
            w.jumped();
        }
    }
    fn following(&self) -> Option<u8> {
        if self.world.is_some() { self.camera3.follow } else { self.camera.follow }
    }
    /// By the one followed last: the whole map does not turn them.
    fn colours(&self) -> Colours {
        Colours::in_game(self.last, self.replay.meta().and_then(|m| m.pov)).green(self.switches.on(helpers::OWN_GREEN))
    }
    fn follow(&mut self, p: Option<u8>) {
        match p.filter(|p| self.replay.meta().is_some_and(|m| (*p as usize) < m.players.len())) {
            Some(p) => {
                self.last = Some(p);
                self.camera3.no_glide();
                self.camera3.follow(p);
                if self.camera.follow.is_none() {
                    self.camera.show_width(FOLLOW_WIDTH);
                }
                self.camera.follow = Some(p);
            }
            None => self.show_all(),
        }
        self.words_anew();
        self.touch();
    }
    fn goes_smart(&self) -> bool {
        self.switches.on(helpers::SMART) && self.replay.has_aims()
    }
    /// Whether there may be a view of the player's own for the one followed.
    fn has_mine(&self) -> bool {
        let whose = self.replay.orders.as_ref().map(|o| o.player);
        whose.is_some() && self.camera3.follow == whose && self.panel.mouse.track().is_some() && !matches!(self.mine, mine::MyView::Never(_))
    }
    /// Works out the player's own view as soon as all of the game is there, a few milliseconds a picture.
    fn find_mine(&mut self) {
        const A_PICTURE: f64 = 4.;
        let whole = self.filled && self.replay.end() > 0 && self.replay.loaded() >= self.replay.end();
        let (Some(w), Some(track), false) = (&self.world, self.panel.mouse.track(), self.mine.done()) else { return };
        if !whole {
            return;
        }
        let until = now() + A_PICTURE;
        self.mine.go(&self.replay, track, |x, y| w.renderer.ground(x, y), || now() < until);
        if self.mine.done() {
            self.panel.mouse.fits(&match &self.mine {
                mine::MyView::Never(why) => format!("My view: {why}"),
                m => m.mine().map(|m| m.check().iter().map(|(what, n)| format!("{what}: {n}")).collect::<Vec<_>>().join("\n")).unwrap_or_default(),
            });
            self.touch();
        }
    }
    fn hold(&self) -> Hold {
        match self.camera3.follow.filter(|_| self.world.is_some()) {
            None => Hold::Nobody,
            Some(_) if self.camera3.free => Hold::Free,
            Some(_) if self.switches.on(helpers::MINE) && self.has_mine() => Hold::Mine,
            Some(_) if self.goes_smart() => Hold::Smart,
            Some(_) => Hold::Locked,
        }
    }
    /// Both cameras to the one followed, by the moment alone. With the eyes of a team that does not see them: where they went out of sight.
    fn go_along(&mut self, t: f64) {
        let Some(p) = self.following() else { return };
        let t = self.replay.looked_at(self.sight.team(), p, t);
        let Some(me) = self.replay.champions(t).iter().find(|c| c.player == p).map(|c| c.at) else { return };
        self.camera.look_at(me);
        let hold = self.hold();
        let mine = if hold == Hold::Mine { self.mine.at(self.clock.t()) } else { None };
        let word = match mine {
            Some(p) if p.guess => "my view, a guess",
            Some(_) => "my view",
            None if self.mine.mine().is_none() => "my view: working it out",
            None if self.goes_smart() => "my view: unknown here, smart",
            None => "my view: unknown here, locked",
        };
        // (the button's words are written before the picture is made)
        self.words.0 |= std::mem::replace(&mut self.panel.view, word) != word && hold == Hold::Mine;
        // (a view that comes or goes is another view asked for, but by the game's clock: after a jump it is simply there)
        let mut was = None;
        if mine.is_some() != self.on_mine.is_some() {
            was = (hold != Hold::Free && self.clock.playing()).then(|| self.camera3.stands(now()));
            match self.on_mine.take() {
                Some(before) if hold != Hold::Free => self.camera3.distance = before,
                Some(_) => {}
                None => self.on_mine = Some(self.camera3.distance),
            }
        }
        let at = match hold {
            Hold::Free => return,
            Hold::Mine if mine.is_some() => mine.map_or(me, |p| {
                self.camera3.distance = p.distance as f32;
                p.at
            }),
            Hold::Smart | Hold::Mine if self.goes_smart() => {
                let (w, h) = (self.painter.canvas.client_width().max(1), self.painter.canvas.client_height().max(1));
                let key = (p, self.sight.team(), 100 * w / h, h, (self.replay.loaded(), self.replay.sights()), self.replay.has_aims());
                if self.way.as_ref().is_none_or(|x| x.0 != key) {
                    let screen = aim::Screen { wide: f64::from(w) / f64::from(h), covered: panel::covered(w, h) };
                    self.way = Some((key, aim::Path::of(&self.replay, p, self.sight.team(), &screen)));
                }
                self.way.as_ref().and_then(|x| x.1.as_ref()).map_or(me, |x| from_distance(x.at(t), me, f64::from(self.camera3.distance / eye::FAR)))
            }
            _ => me,
        };
        self.camera3.look_at(at.map(|v| v as f32));
        if let Some(was) = was {
            self.camera3.glide_from(was, now());
        }
    }
    /// A hand takes the camera, wherever it is just then. False: there is only the flat map, or nothing yet.
    fn take(&mut self) -> bool {
        if self.world.is_some() {
            self.camera3.take(now());
        }
        self.world.is_some()
    }
    /// Which way the keys and the edge push, to the right and up. The edge only while the camera is not locked, as in the game, and not over the
    /// whole map.
    fn pushed(&self, now: f64) -> Option<[f32; 2]> {
        let [left, right, up, down] = self.arrows.map(|a| f32::from(u8::from(a)));
        let keys = [right - left, up - down];
        let edge = self.edge.filter(|e| now - e.1 >= REST_MS && self.drag.is_none() && self.on_mini.is_none() && self.switches.on(helpers::EDGE));
        let edge = edge.filter(|_| self.hold() != Hold::Locked && !self.camera3.far_away()).map(|e| e.0);
        if keys != [0.; 2] { Some(keys) } else { edge }.filter(|_| self.world.is_some())
    }
    /// At which edge of the picture this place of the page is. Not the lower one: whoever goes there wants the timeline.
    fn at_edge(&self, at: [f64; 2]) -> Option<[f32; 2]> {
        let r = self.painter.canvas.get_bounding_client_rect();
        let side = |near: bool, far: bool| f32::from(u8::from(far)) - f32::from(u8::from(near));
        let way = [side(at[0] < r.left() + EDGE, at[0] >= r.right() - EDGE), side(false, at[1] < r.top() + EDGE)];
        (way != [0.; 2]).then_some(way)
    }
    fn show_all(&mut self) {
        self.camera.show_all();
        self.camera3.whole_map();
    }
    fn do_it(&mut self, a: Ask) {
        // (whoever asks for another view sees where it goes; a jump in time is one for the camera too)
        let glides = matches!(&a, Ask::Follow(_) | Ask::Camera | Ask::Sight(_)) || matches!(&a, Ask::Helper(id) if id == helpers::SMART || id == helpers::MINE);
        let was = glides.then(|| self.camera3.stands(now()));
        self.do_that(a);
        if let Some(was) = was.filter(|_| matches!(self.hold(), Hold::Smart | Hold::Mine | Hold::Locked)) {
            self.go_along(self.clock.t());
            self.camera3.glide_from(was, now());
            self.edge = self.edge.map(|e| (e.0, f64::INFINITY));
        }
        self.touch();
    }
    fn do_that(&mut self, a: Ask) {
        match a {
            Ask::Toggle if self.clock.playing() => self.clock.pause(),
            Ask::Toggle => self.clock.play(),
            Ask::By(ms) => {
                if ms.abs() < 1000. {
                    self.clock.pause();
                }
                self.seek(self.clock.t() + ms)
            }
            Ask::Seek(t) => self.seek(t),
            Ask::Note(i) => {
                if let Some(t) = self.replay.coach(self.panel.speaks_to()).moments.get(i).map(|m| [m.t as f64, m.t1 as f64]) {
                    self.panel.picked = Some(i);
                    self.go_to(t)
                }
            }
            Ask::Use(i) => {
                if let Some(t) = self.panel.landing(i) {
                    self.go_to([t, self.panel.until(t).unwrap_or(t)])
                }
            }
            Ask::Jump(on) => {
                self.panel.bring();
                if let Some(t) = self.panel.neighbour(&self.replay, self.clock.t(), on) {
                    match self.panel.until(t) {
                        Some(end) => self.go_to([t, end]),
                        None => self.seek(t),
                    }
                }
            }
            Ask::Goal => {
                if let Some(t) = self.panel.first_of_goal() {
                    self.go_to([t, self.panel.until(t).unwrap_or(t)])
                }
            }
            Ask::Speed(s) => self.clock.set_speed(s),
            Ask::Follow(p) if self.hold() == Hold::Free && self.following() == Some(p) => self.camera3.back(),
            Ask::Follow(p) => self.follow((self.following() != Some(p)).then_some(p)),
            Ask::ShowAll => self.show_all(),
            Ask::Sight(s) => self.sight = s,
            Ask::Tool(t) => self.panel.set_tool(&t),
            Ask::About => self.panel.toggle_about(),
            Ask::Sound => {
                self.noise.turn();
                self.panel.show_sound(self.noise.on, self.noise.loud);
            }
            Ask::Board => {
                self.board.toggle();
                self.show_board();
            }
            Ask::Side => {
                self.switches.turn_side();
                self.panel.show_side(self.switches.side());
            }
            Ask::Camera => match self.hold() {
                Hold::Nobody => {
                    let who = self.last.or_else(|| self.replay.meta().and_then(|m| m.pov));
                    self.follow(who.or(Some(0)))
                }
                Hold::Free => self.camera3.back(),
                hold => {
                    // smart, the player's own if there is one, locked
                    match hold {
                        Hold::Smart if self.has_mine() => self.switches.toggle(helpers::MINE),
                        Hold::Mine => {
                            self.switches.toggle(helpers::MINE);
                            if self.switches.on(helpers::SMART) {
                                self.switches.toggle(helpers::SMART);
                            }
                        }
                        _ => self.switches.toggle(helpers::SMART),
                    }
                    self.camera3.back();
                    self.show_menu();
                }
            },
            Ask::Helpers => {
                self.show_menu();
                self.panel.menu.toggle();
            }
            Ask::Overlays(usual) => {
                self.switches.overlays(usual);
                self.show_menu();
            }
            Ask::Lanes => {
                self.panel.lanes_open = !self.panel.lanes_open;
                self.touch();
            }
            Ask::Parts => {
                let open = !self.panel.parts.is_open() && (self.replay.has_parts(self.whose()) || self.replay.lacks_parts(self.whose()));
                self.panel.parts.show(open);
                self.switches.opened(open);
            }
            // (it stands still: the next moment forgets what was clicked)
            Ask::Flip(c) => {
                self.clock.pause();
                let q = self.replay.click(self.whose(), self.clock.t() as u32, c);
                if let Some(q) = q {
                    let clicks: js_sys::Array = q.clicks.iter().map(|c| JsValue::from(c.words())).collect();
                    self.out.push(("whatif", object(&[("id", q.id.into()), ("at", q.t.into()), ("clicks", clicks.into())])));
                }
                self.touch();
            }
            Ask::AsItWas => {
                self.replay.as_it_was();
                self.touch();
            }
            Ask::Areas(a) => {
                self.switches.set_areas(a);
                self.show_menu();
            }
            Ask::Rank(r) => {
                self.switches.choose_rank(r);
                self.switches.leave_out(&mut self.replay);
                self.show_menu();
            }
            Ask::Helper(id) => {
                self.switches.toggle(&id);
                self.switches.leave_out(&mut self.replay);
                self.show_menu();
            }
        }
    }
    /// Where the pointer is now, on the page; None: elsewhere.
    fn pointed(&mut self, at: Option<[f64; 2]>) {
        self.low = at.map_or(Some(false), |at| {
            let r = self.panel.stage.get_bounding_client_rect();
            let [map, bar] = self.panel.moving();
            let tall = if self.bar.on() { f64::from(self.panel.bar.offset_height()) } else { 0. };
            ovr_player::shown::wants_bar([at[0] - r.left(), at[1] - r.top()], [r.width(), r.height()], tall, [&map, &bar])
        });
    }
    /// The timeline comes and goes.
    fn show_bar(&mut self, now: f64) {
        // (the menu lies over it and would move under the pointer; whoever pulls the map does not mean it; it says that the sound is asleep)
        let stays = self.panel.menu.is_open() || self.drag.is_some() || self.on_mini.is_some();
        let wanted = if self.scrub.is_some() || self.on_bar || self.noise.asleep(now) { Some(true) } else { self.low.filter(|_| !stays) };
        if self.bar.look(now, wanted) {
            self.panel.show_bar(self.bar.on());
            // (something else lies under the pointer now; an open tooltip of a spell over a bar stays)
            if self.hover.held().is_none() {
                self.pointer = None;
            }
            self.look();
            self.touch();
        }
    }
    fn show_board(&mut self) {
        self.panel.show_board(self.board.on());
        self.touch();
    }
    /// Whose helpers; None: nobody's, or not for these eyes.
    fn whose(&self) -> Option<u8> {
        self.replay.helped(self.last).filter(|_| self.replay.kept_from(self.last).is_none())
    }
    /// True if the key was for the viewer.
    fn key(&mut self, e: &KeyboardEvent) -> bool {
        if e.ctrl_key() || e.meta_key() {
            return false;
        }
        // (its own arrows move the slider)
        if e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t| t.tag_name() == "INPUT") && e.key().starts_with("Arrow") {
            return false;
        }
        // (the bare arrows are for the time)
        if e.alt_key() {
            let Some(k) = arrow(&e.key()).filter(|_| self.filled && self.take()) else { return false };
            self.arrows[k] = true;
            return true;
        }
        // (Shift+Tab goes through the buttons; elsewhere on the page Tab does too)
        if e.key() == "Tab" {
            let at = e.target().and_then(|t| t.dyn_into::<Element>().ok());
            let ours = at.is_some_and(|t| t.tag_name() == "BODY" || self.panel.root().contains(Some(&t)));
            if e.shift_key() || !ours {
                return false;
            }
            self.board.down();
            self.show_board();
            return true;
        }
        let step = if e.shift_key() { 1000. } else { 10_000. };
        let ask = match e.key().as_str() {
            // on a button, space and enter press the button
            " " if e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t| t.tag_name() == "BUTTON") => return false,
            " " | "k" => Ask::Toggle,
            "ArrowLeft" => Ask::By(-step),
            "ArrowRight" => Ask::By(step),
            "," => Ask::By(-100.),
            "." => Ask::By(100.),
            "n" | "N" => Ask::Jump(true),
            "p" | "P" => Ask::Jump(false),
            "m" | "M" => Ask::ShowAll,
            "s" | "S" => Ask::Side,
            "i" | "I" => Ask::About,
            "g" | "G" => Ask::Helper(helpers::GOLD.into()),
            "d" | "D" => Ask::Helper(helpers::DAMAGE.into()),
            "h" | "H" => Ask::Helpers,
            "b" | "B" => Ask::Parts,
            "c" | "C" => Ask::Camera,
            "Home" => Ask::Seek(0.),
            "End" => Ask::Seek(self.clock.end()),
            "v" | "V" => Ask::Sight(match self.sight {
                Sight::All => Sight::Team(Team::Blue),
                Sight::Team(Team::Blue) => Sight::Team(Team::Red),
                _ => Sight::All,
            }),
            "Escape" if self.panel.menu.close() => return true,
            "Escape" if self.board.close() => {
                self.show_board();
                return true;
            }
            "Escape" if self.panel.parts.is_open() => Ask::Parts,
            "Escape" => return self.panel.close_about(),
            "ArrowUp" | "ArrowDown" => {
                self.clock.shift_speed(e.key() == "ArrowUp");
                self.touch();
                return true;
            }
            k => match k.parse::<u8>() {
                Ok(n) if k.len() == 1 => Ask::Follow((n + 9) % 10),
                _ => return false,
            },
        };
        self.do_it(ask);
        true
    }
    /// Where on the timeline the pointer is, as a time.
    fn on_track(&self, x: f64) -> f64 {
        let r = self.panel.track.get_bounding_client_rect();
        self.clock.end() * ((x - r.left()) / r.width().max(1.)).clamp(0., 1.)
    }

    /// More of the file has arrived.
    fn arrived(&mut self) {
        self.replay.set_answers(self.answers);
        self.switches.leave_out(&mut self.replay);
        if !self.filled && self.replay.meta().is_some() && self.replay.loaded() > 0 {
            self.filled = true;
            self.bar.hello(now());
            self.panel.show_bar(true);
            self.clock.set_end(self.replay.end() as f64);
            self.panel.fill(&self.replay, &self.icons);
            if let Some(m) = self.replay.meta().filter(|m| !m.icons.is_empty()) {
                self.book.open(&format!("{}/{}", self.icons, m.icons), m.players.iter().map(|p| p.champion.clone()), &self.dirty);
            }
            if let Some((pack, m)) = self.assets.clone().zip(self.replay.meta()).filter(|(_, m)| !self.book.has_numbers(&m.patch)) {
                let (book, dirty, patch) = (self.book.clone(), self.dirty.clone(), m.patch.clone());
                wasm_bindgen_futures::spawn_local(async move {
                    // (a pack without them: the words stay as Data Dragon has them)
                    if let Ok(n) = load::numbers_of(pack, patch).await {
                        book.count_with(n);
                        dirty.set(true);
                    }
                });
            }
            self.panel.note("");
            let colours = self.colours();
            if let Some(w) = &mut self.world {
                w.prepare(&self.replay, colours);
            }
            self.out.push(("ready", JsValue::UNDEFINED));
        }
        self.touch();
    }
    fn failed(&mut self, words: &str) {
        self.panel.note(words);
        self.out.push(("error", words.into()));
    }

    fn frame(&mut self, now: f64) {
        let real = now - std::mem::replace(&mut self.frame, now);
        self.board.frame(now);
        let was = self.clock.t();
        self.replay.look_with(self.sight.team());
        let follow = self.following();
        let cover = self.world.as_ref().filter(|w| w.cover.side() > 0).map_or(&self.flat.0, |w| &w.cover);
        ovr_motion::look_inside(&mut self.replay, cover, follow);
        ovr_motion::late(&mut self.replay, cover, self.last);
        let loaded = self.replay.loaded();
        let waits = self.clock.tick(real, loaded as f64);
        if self.filled && waits != self.waiting {
            self.waiting = waits;
            self.panel.note(if waits { "Loading" } else { "" });
        }
        let t = self.clock.t();
        if let Some(w) = &self.world {
            ovr_motion::fly_on(&mut self.replay, cover, w.timings(), t);
        }
        if t != was {
            self.touch();
        }
        self.sound(was, t, now);
        self.panel.say_sound(self.noise.note(now));
        if let Some(way) = self.pushed(now) {
            if !self.camera3.free {
                self.take();
            }
            // (after a pause in the frames it does not leap)
            self.camera3.push(way, real.clamp(0., 50.));
            self.touch();
        }
        if let Some((w, h)) = self.painter.fit(window().device_pixel_ratio()) {
            self.camera.resize(w, h);
            self.panel.show_corner(self.corner.0, self.corner.1);
            // (the buttons may take one line more or less)
            self.panel.show_bar(self.bar.on());
            if let Some(x) = &mut self.world {
                x.renderer.resize((self.painter.canvas.width(), self.painter.canvas.height()));
            }
            self.touch();
        }
        self.show_bar(now);
        if let Some((w, h)) = self.mini.fit(window().device_pixel_ratio()) {
            self.mini_camera.resize(w, h);
            self.dirty.set(true);
        }
        let state = (self.clock.playing(), self.clock.speed(), self.following());
        self.replay.set_still(!state.0);
        if self.told_state != Some(state) {
            self.told_state = Some(state);
            let follow = state.2.map_or(JsValue::NULL, |p| p.into());
            self.out.push(("state", object(&[("playing", state.0.into()), ("speed", state.1.into()), ("follow", follow)])));
            self.touch();
        }
        if t != self.told {
            if t > self.told && t - self.told < LEAP_MS {
                let events = self.replay.tables().map_or(&[][..], |x| &x.events);
                for e in events.iter().filter(|e| (e.t as f64) > self.told && e.t as f64 <= t) {
                    let (at, kind, words) = panel::event_for_page(&self.replay, e, self.colours());
                    self.out.push(("event", object(&[("time", at.into()), ("kind", kind.into()), ("text", words.into())])));
                }
                // (once its story is over, as in the list: the name says how it went)
                let to = self.last;
                let heard = self.replay.coach(to).moments.iter().enumerate().filter(|(i, _)| self.replay.hears(to, *i)).map(|x| x.1);
                for m in heard.filter(|m| (m.t1 as f64) > self.told && m.t1 as f64 <= t) {
                    self.out.push(("event", object(&[("time", (m.t as f64 / 1000.).into()), ("kind", "coach".into()), ("text", m.name.as_str().into()), ("tool", m.tool.as_str().into())])));
                }
            }
            self.told = t;
            self.out.push(("time", (t / 1000.).into()));
        }
        self.find_mine();
        self.say_what_comes();
        if self.words.0 && (now - self.words.1 >= WORDS_MS || !self.clock.playing()) {
            self.words = (false, now);
            self.panel.all_notes = self.switches.on(helpers::ALL_NOTES.id);
            self.panel.update(&self.replay, t as u32, self.jumped as u32, [self.following(), self.last], self.colours(), self.sight.team(), &self.icons, &self.book);
            self.panel.parts.update(&self.replay, self.whose(), t as u32);
            self.switches.opened(self.panel.parts.is_open());
            self.panel.choices(self.clock.speed(), self.sight, self.following(), self.hold(), self.goes_smart(), [helpers::NEWS, helpers::TIMES, helpers::MARKS].map(|id| self.switches.on(id)));
            // (somebody else may be followed by now, and the 3D picture come)
            if self.panel.menu.is_open() {
                self.show_menu();
            }
            self.fixed = self.panel.rooms();
            self.look();
        }
        if self.dirty.replace(false) {
            // (something arrived that the words may need: pictures, Data Dragon)
            self.words.0 |= !self.clock.playing() && now - self.words.1 >= WORDS_MS;
            self.panel.tick(&self.clock, loaded);
            self.paint();
            self.again = AGAIN;
        } else if self.again > 0 {
            self.again -= 1;
            self.paint();
        }
        // (whoever went out of sight takes the words along at once)
        let me = self.hover.held().and(self.replay.helped(self.last)).map(ovr_player::more::team_of);
        if me.zip(self.world.as_ref()).is_some_and(|(team, w)| !self.hover.stays(&w.icons.borrow(), |h| sees(&self.replay, team, h, self.clock.t()))) {
            self.look();
        }
    }
    /// What began between the two moments. A pause, a gap, more than twice as fast and another team's eyes end all that sounds.
    fn sound(&mut self, was: f64, t: f64, now: f64) {
        if self.noise.other_eyes(self.sight.team()) || !self.clock.playing() || self.clock.speed() > noise::FASTEST || !(0. ..=noise::GAP_MS).contains(&(t - was)) {
            return self.noise.stop();
        }
        if let Some(w) = self.world.as_ref().filter(|_| t > was && self.noise.audible()) {
            let all = ovr_motion::heard::heard(&self.replay, w.timings(), self.sight.team(), was, t);
            self.noise.play(&self.replay, t, &all, self.drawn.at.map(f64::from), self.last, now);
            if self.last.is_some_and(|p| self.replay.last_hits(self.sight.team(), p, was, t) > 0) {
                self.noise.play_gold();
            }
        }
    }
    /// While the 3D picture is on its way: what it waits for.
    fn say_what_comes(&mut self) {
        let Some(pack) = self.comes.as_ref().filter(|_| self.filled) else { return };
        self.panel.note(if pack.as_ref().is_some_and(|p| !p.map_came()) { "Loading the map" } else { "Starting the 3D view" });
        // (not in every frame: all of them together wait for the same thread)
        let Some(pack) = pack else { return };
        let t = self.clock.t();
        let what = Some((t as u32 / 1000, self.camera3.at, pack.index().champions.len(), pack.things().len()));
        if self.ahead != what {
            self.ahead = what;
            world::look_ahead(pack, &self.replay, t, &self.camera3, self.colours());
        }
    }
    fn show_menu(&self) {
        self.panel.menu.show(&self.switches, &self.replay, self.replay.helped(self.last), self.world.is_none() && self.comes.is_none());
    }
    /// Where the user's mouse was in this game, if it was saved.
    fn set_mouse(&mut self, saved: Option<ovr_mouse::Saved>) {
        self.corner = helpers::Switches::minimap(saved.as_ref());
        self.panel.show_corner(self.corner.0, self.corner.1);
        self.panel.mouse.set(saved);
        self.panel.mouse.fits("");
        (self.mine, self.on_mine) = Default::default();
        self.panel.menu.mouse = self.panel.mouse.there();
        self.show_menu();
        self.touch();
    }
    fn paint(&mut self) {
        let t = self.clock.t();
        if self.panel.mouse.draw(self.filled && self.switches.on(helpers::mouse::MOUSE), t) {
            self.fixed = self.panel.rooms();
        }
        self.go_along(t);
        let (view, glides) = self.camera3.shown(now());
        let real = self.on_mine.filter(|_| self.hold() == Hold::Mine).and(self.mine.mine()).map(|m| m.mouse_time(t));
        let at = self.panel.mouse.place(real, [f64::from(self.painter.canvas.client_width()), f64::from(self.painter.canvas.client_height())]);
        let enemy = at.filter(|_| self.cursor.is_some()).and_then(|p| self.in_picture(p.at)).is_some_and(|o| self.is_enemy(&o));
        self.panel.mouse.over(at, self.cursor.as_ref().map(|c| (&c.0, enemy)), f64::from(self.painter.canvas.client_height()));
        self.drawn = view;
        if glides {
            self.dirty.set(true);
        }
        let size = (self.painter.canvas.client_width() as f64, self.painter.canvas.client_height() as f64, window().device_pixel_ratio());
        let (w, h, ratio) = size;
        let corners = [[0., 0.], [w, 0.], [w, h], [0., h]];
        let mut seen = corners.map(|p| self.camera.to_map(p));
        let resource = |p: u8| {
            let kind = || self.book.champion(&self.replay.meta()?.players.get(p as usize)?.champion).and_then(|c| book::words(&c, &["partype"]));
            over::Resource::of(&kind().unwrap_or_default())
        };
        let numbers = world::Numbers { gold: self.switches.whose(helpers::GOLD), damage: self.switches.whose(helpers::DAMAGE), me: self.replay.helped(self.last), kept: self.replay.kept_from(self.last), colours: self.colours(), helpers: &self.switches, panels: &self.fixed, floor: self.floor.as_ref(), resource: &resource, chips: None };
        let (hold, smart, team, who) = (self.hold(), self.goes_smart(), self.sight.team(), self.following());
        let (replay, mine, way, high) = (&self.replay, &self.mine, &self.way, f64::from(self.camera3.distance / eye::FAR));
        // (as `go_along` has it)
        let along = |t: f64| {
            let p = who.filter(|_| hold != Hold::Free)?;
            let seen = replay.looked_at(team, p, t);
            let me = replay.champions(seen).iter().find(|c| c.player == p).map(|c| c.at)?;
            Some(match (hold, if hold == Hold::Mine { mine.at(t) } else { None }) {
                (_, Some(p)) => p.at,
                (Hold::Smart | Hold::Mine, _) if smart => way.as_ref().and_then(|x| x.1.as_ref()).map_or(me, |x| from_distance(x.at(seen), me, high)),
                _ => me,
            })
        };
        let big = match &mut self.world {
            Some(x) => {
                x.paused(!self.clock.playing());
                let eye = x.eye(&self.drawn);
                for (s, p) in seen.iter_mut().zip(corners) {
                    let at = x.renderer.unproject(&eye, p.map(|v| (v * ratio) as f32));
                    *s = at.map_or(*s, |a| [a[0] as f64, a[2] as f64]);
                }
                // (the player's own, and only while the picture is what they saw)
                let mine = self.on_mine.filter(|_| hold == Hold::Mine && who.is_some() && who == replay.orders.as_ref().map(|o| o.player)).and(mine.mine());
                x.clicked = mine.map_or(vec![], |m| m.clicked(t, ovr_motion::clicks::LONG).map(|(t, at)| ovr_motion::clicks::Click { t, at }).collect());
                x.draw(&self.replay, t, &self.drawn, &along, self.sight, &numbers, &self.painter, size).map(|more| self.dirty.set(self.dirty.get() || more))
            }
            None if self.comes.is_some() => {
                let (c, all) = (self.painter.ctx(), &self.painter.canvas);
                c.set_transform(1., 0., 0., 1., 0., 0.).map(|_| c.clear_rect(0., 0., all.width() as f64, all.height() as f64))
            }
            None => self.painter.paint(&self.view(&|n| self.health(n))),
        };
        self.panel.make_way(&self.world.as_ref().map_or(vec![], |w| w.champions.borrow().clone()));
        // (seen from high above, the frame would be the whole small map)
        let window = (self.world.is_none() || !self.camera3.far_away()).then_some(seen);
        // (only the game's own pictures have a place for them)
        let world = self.world.as_ref().filter(|_| self.mini.small.is_some());
        let (dark, nexus, platings) = world.map_or((None, vec![], vec![]), |w| (w.dark(), w.nexus(), w.platings(&self.replay, self.sight.team(), t)));
        let camps = world.zip(self.sight.team()).map_or(vec![], |(w, team)| w.camps(&self.replay, team, t));
        let pixel = ovr_player::shown::corner(self.corner.0, [w, h]).pixel;
        let small = self.mini.paint(&View { camera: &self.mini_camera, window, dark, nexus, platings, camps, pixel, ..self.view(&|n| self.health(n)) }).and_then(|_| {
            // (nothing on the small map asks for the size of a pixel or of a spell)
            let (none, cover) = (ovr_scene::Timings::default(), ovr_scene::sight::Cover::default());
            let now = helpers::Now { replay: &self.replay, t, me: self.replay.helped(self.last), kept: self.replay.kept_from(self.last), colours: self.colours(), on: &self.switches, px: 1., timings: &none, cover: &cover, lit: &|_, _, _| false, step: None };
            helpers::map(&now, self.mini.ctx(), &self.mini_camera)
        });
        for e in [big, small].into_iter().filter_map(Result::err) {
            log(&e);
        }
    }
    fn view<'a>(&'a self, health: &'a dyn Fn(usize) -> Option<i32>) -> View<'a> {
        View { replay: &self.replay, t: self.clock.t(), camera: &self.camera, sight: self.sight, window: None, follow: self.last, colours: self.colours(), health, marks: self.switches.on(helpers::MARKS), dark: None, nexus: vec![], platings: vec![], camps: vec![], pixel: 1. }
    }
    /// The health of the n-th building as far as the chosen team knows, the same on all maps and in the tip.
    fn health(&self, n: usize) -> Option<i32> {
        let (cover, known) = self.world.as_ref().filter(|w| w.cover.side() > 0).map_or((&self.flat.0, &self.flat.1), |w| (&w.cover, &w.platings));
        known.health(&self.replay, cover, self.sight.team(), n, self.clock.t())
    }
    /// The pointer went from one pixel to another with the map in its hand.
    fn pull(&mut self, from: [f64; 2], to: [f64; 2]) {
        self.camera.drag(to[0] - from[0], to[1] - from[1]);
        self.take();
        if let Some(w) = &self.world {
            let (k, eye) = (window().device_pixel_ratio(), w.eye(&self.camera3));
            let at = |p: [f64; 2]| w.renderer.unproject(&eye, p.map(|v| (v * k) as f32)).map(|a| [a[0], a[2]]);
            if let (Some(a), Some(b)) = (at(from), at(to)) {
                self.camera3.pull(a, b);
            }
        }
    }
    fn look_from_mini(&mut self, p: [f64; 2]) {
        let at = self.mini_camera.to_map(p);
        self.camera3.take(now());
        if self.camera3.far_away() {
            self.camera3.as_in_game();
        }
        self.camera3.look_at(at.map(|v| v as f32));
        self.camera.follow = None;
        self.camera.show_width(FOLLOW_WIDTH);
        self.camera.look_at(at);
        self.touch();
    }
    /// What the pointer is over. `at`: in the page.
    fn over(&self, at: [f64; 2], e: &Element) -> Option<Over> {
        let on = |sel: &str| e.closest(sel).ok().flatten();
        let key = |e: &Element| e.get_attribute("data-tip").map(Over::Key);
        if let Some(k) = on("[data-tip]") {
            return key(&k);
        }
        if on(".ovr-track").is_some() {
            return Some(Over::Time(self.on_track(at[0])));
        }
        let small = on(".ovr-mini").is_some();
        if !small && on("canvas").is_none() {
            return None;
        }
        if !small {
            // what floats on the picture lets the pointer through, so it is found by its place; of two the inner one, which comes later
            let list = self.panel.stage.query_selector_all("[data-tip]").ok()?;
            let there = |e: &Element| {
                let r = e.get_bounding_client_rect();
                r.width() > 0. && r.left() <= at[0] && at[0] < r.right() && r.top() <= at[1] && at[1] < r.bottom()
            };
            if let Some(e) = (0..list.length()).rev().filter_map(|i| list.item(i)?.dyn_into::<Element>().ok()).find(there) {
                return key(&e);
            }
        }
        let canvas = if small { &self.mini.canvas } else { &self.painter.canvas };
        let r = canvas.get_bounding_client_rect();
        let p = [at[0] - r.left(), at[1] - r.top()];
        if small { self.on_map(p, true) } else { self.in_picture(p) }
    }
    /// What is at a place of the large picture.
    fn in_picture(&self, p: [f64; 2]) -> Option<Over> {
        match &self.world {
            Some(w) => {
                let k = window().device_pixel_ratio();
                let who = w.renderer.pick(&w.eye(&self.drawn), p.map(|v| (v * k) as f32));
                let t = self.clock.t();
                let known = |id: &u32| *id < 10 || self.replay.units(t).any(|u| u.unit.id == *id);
                who.filter(known).map(Over::Who).or_else(|| w.building_at(&self.replay, t, &self.drawn, p, k).map(Over::Building))
            }
            None => self.on_map(p, false),
        }
    }
    /// The nearest thing on one of the flat maps.
    fn on_map(&self, p: [f64; 2], small: bool) -> Option<Over> {
        let (painter, camera) = if small { (&self.mini, &self.mini_camera) } else { (&self.painter, &self.camera) };
        let v = View { camera, ..self.view(&|_| None) };
        let t = v.t;
        let far = |at: [f64; 2]| {
            let q = camera.to_screen(at);
            (q[0] - p[0]).hypot(q[1] - p[1])
        };
        let near = |list: &mut dyn Iterator<Item = (f64, Over)>, most: f64| list.filter(|x| x.0 <= most).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
        let all = self.replay.champions(t);
        let face = if small { painter.canvas.client_width() as f64 * 0.042 } else { Painter::radius(camera) };
        let mut champions = all.iter().filter(|c| paint::visible(&v, c) && !(small && c.dead)).map(|c| (far(c.at), Over::Who(c.player as Who)));
        let mut units = self.replay.units_for(v.sight.team(), t).filter(|u| !small || u.unit.kind != UnitKind::Other).map(|u| (far(u.at), Over::Who(u.unit.id)));
        let mut buildings = self.replay.buildings(t as Ms).enumerate().filter(|b| b.1.building.kind != BuildingKind::Fountain).map(|(i, b)| (far(b.building.at.map(f64::from)), Over::Building(i)));
        near(&mut champions, face + 1.).or_else(|| near(&mut units, 6.)).or_else(|| near(&mut buildings, 9.))
    }
    /// Brings the tooltip up to date with the pointer and the moment.
    fn look(&mut self) {
        // (what was under it may be gone while it stands still, like the scoreboard)
        if let Some((at, e)) = &mut self.pointer {
            let r = e.get_bounding_client_rect();
            if r.width() == 0. && r.height() == 0. {
                let there = document().element_from_point(at[0] as f32, at[1] as f32).filter(|e| self.panel.root().contains(Some(e)));
                match there {
                    Some(new) => *e = new,
                    None => self.pointer = None,
                }
            }
        }
        let held = self.drag.is_some_and(|d| d.3 >= 1e9) || self.on_mini.is_some();
        let at = self.pointer.as_ref().filter(|_| !held && self.filled);
        let notes = tip::Notes { picked: self.panel.picked, all: self.switches.on(helpers::ALL_NOTES.id) };
        let over = at.and_then(|(at, e)| self.over(*at, e));
        // (before what stands behind them; what floats over the picture hides them)
        let p = at.filter(|(_, e)| self.painter.canvas.is_same_node(Some(e))).map(|(at, _)| {
            let r = self.painter.canvas.get_bounding_client_rect();
            [at[0] - r.left(), at[1] - r.top()]
        });
        let icon = self.world.as_ref().zip(self.replay.helped(self.last)).and_then(|(w, me)| {
            let under = if matches!(over, Some(Over::Key(_))) { vec![] } else { w.icons.borrow().clone() };
            let team = ovr_player::more::team_of(me);
            let icon = self.hover.on(&under, p, |h| sees(&self.replay, team, h, self.clock.t()));
            if w.open.replace(icon) != icon {
                self.dirty.set(true);
            }
            icon.map(|(p, k)| Over::Spell(p, k, team))
        });
        let over = icon.or(over);
        let enemy = over.as_ref().is_some_and(|o| self.is_enemy(o));
        if let Some((c, was)) = self.cursor.as_mut().filter(|c| c.1 != enemy) {
            *was = enemy;
            style(&self.painter.canvas, "cursor", &c.words(enemy));
        }
        let told = over.and_then(|o| tip::tell(&o, &self.replay, self.clock.t(), self.sight.team(), self.colours(), &self.book, &notes, &|n| self.health(n)));
        // (beside the menu: over it, it would hide the next switches)
        let at = at.map_or([0.; 2], |(at, e)| [self.panel.menu.right_of(e).unwrap_or(at[0]), at[1]]);
        self.tip.show(told, at, self.panel.root(), self.replay.meta());
    }
    /// Whether who is followed would attack it with a click there.
    fn is_enemy(&self, o: &Over) -> bool {
        let Some(mine) = self.last.map(ovr_player::more::team_of) else { return false };
        match o {
            Over::Who(id) if *id < PLAYERS as Who => ovr_player::more::team_of(*id as u8) != mine,
            Over::Who(id) => self.replay.unit_body(*id, self.clock.t()).is_some_and(|b| b.u.kind != UnitKind::Other && b.u.team != mine),
            Over::Building(i) => self.replay.tables().and_then(|t| t.buildings.get(*i)).is_some_and(|b| b.team != mine),
            _ => false,
        }
    }
    /// The champion at a place on the canvas.
    fn champion_at(&self, x: f64, y: f64) -> Option<u8> {
        if let Some(w) = &self.world {
            let k = window().device_pixel_ratio();
            return w.renderer.pick(&w.eye(&self.drawn), [(x * k) as f32, (y * k) as f32]).filter(|i| *i < 10).map(|i| i as u8);
        }
        let r = Painter::radius(&self.camera) + 2.;
        let near = |c: &ovr_player::ChampionNow| {
            let p = self.camera.to_screen(c.at);
            (p[0] - x).hypot(p[1] - y)
        };
        self.replay.champions(self.clock.t()).iter().map(|c| (near(c), c.player)).filter(|c| c.0 <= r).min_by(|a, b| a.0.total_cmp(&b.0)).map(|c| c.1)
    }
}

type Tell = Rc<RefCell<Vec<(String, js_sys::Function)>>>;
type Frame = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

/// Runs `f` on the app and then tells the page what came of it, when nothing is borrowed any more.
fn with<T>(app: &Shared, tell: &Tell, f: impl FnOnce(&mut App) -> T) -> Option<T> {
    // (busy: the page called back from inside; cannot happen as long as everything is told here)
    let (x, out) = {
        let mut a = app.try_borrow_mut().ok()?;
        let x = f(&mut a);
        (x, std::mem::take(&mut a.out))
    };
    for (name, v) in out {
        let to: Vec<_> = tell.borrow().iter().filter(|t| t.0 == name).map(|t| t.1.clone()).collect();
        for f in to {
            if let Err(e) = f.call1(&JsValue::NULL, &v) {
                log(&e);
            }
        }
    }
    Some(x)
}

#[wasm_bindgen]
pub struct Viewer {
    app: Shared,
    tell: Tell,
    listeners: Listeners,
    frame: Frame,
    handle: Rc<Cell<i32>>,
}

/// The viewer's own look, once a page.
fn style_page() -> Result<(), JsValue> {
    if document().get_element_by_id("ovr-style").is_none() {
        let e = document().create_element("style")?;
        e.set_id("ovr-style");
        e.set_text_content(Some(include_str!("style.css")));
        document().document_element().ok_or("no page")?.append_child(&e)?;
    }
    Ok(())
}
fn option(o: &JsValue, k: &str) -> Option<JsValue> {
    js_sys::Reflect::get(o, &k.into()).ok().filter(|v| !v.is_undefined() && !v.is_null())
}
/// So large the memory of WebAssembly has grown.
fn wasm_bytes() -> f64 {
    let m: Result<js_sys::WebAssembly::Memory, _> = wasm_bindgen::memory().dyn_into();
    m.ok().and_then(|m| m.buffer().dyn_into::<js_sys::ArrayBuffer>().ok()).map_or(0., |b| f64::from(b.byte_length()))
}
/// What `sight` reads.
fn sight_word(s: Sight) -> &'static str {
    match s {
        Sight::Team(Team::Blue) => "blue",
        Sight::Team(Team::Red) => "red",
        _ => "all",
    }
}
/// On which team's side a page wants to see.
fn sight(s: &str) -> Sight {
    match s {
        "blue" => Sight::Team(Team::Blue),
        "red" => Sight::Team(Team::Red),
        _ => Sight::All,
    }
}

#[wasm_bindgen]
impl Viewer {
    /// `options`: `map` (address of the terrain, map11.ovmap), `icons` (Data Dragon's cdn folder), `panel: false` (only map and timeline),
    /// `assets` (address of a pack of models; what it lacks, or all without it, comes from ovr-own), `pack` (its version: with another one nothing is taken over from the viewer before), `view: "flat"` or `"webgl"` (not WebGPU), for tests,
    /// `cursor` (`CursorScale` of the game's settings: how large its cursor is, if the pack has that),
    /// `rank` (see `setRank`), `keys: "page"` (keys work anywhere on the page, not only when the viewer has the focus).
    #[wasm_bindgen(constructor)]
    pub fn new(host: HtmlElement, options: JsValue) -> Result<Viewer, JsValue> {
        let words = |k: &str| option(&options, k).and_then(|v| v.as_string());
        host.set_text_content(None);
        style_page()?;
        let root = add(&host, "div", "");
        let panel = Panel::new(&root, option(&options, "panel").is_none_or(|v| v.is_truthy()));
        let canvas = document().create_element("canvas")?;
        panel.stage.insert_before(&canvas, panel.stage.first_child().as_ref())?;
        let dirty = Rc::new(Cell::new(true));
        let icons = words("icons").unwrap_or(DDRAGON.into()).trim_end_matches('/').to_string();
        let painter = Painter::new(canvas.unchecked_into(), icons.clone(), false, dirty.clone())?;
        let mini = Painter::new(add(&panel.mini, "canvas", "").unchecked_into(), icons.clone(), true, dirty.clone())?;
        let mut app = App {
            replay: Replay::default(),
            clock: Clock::default(),
            camera: Camera::default(),
            world: None,
            comes: None,
            ahead: None,
            camera3: Camera3::default(),
            mine: Default::default(),
            on_mine: None,
            drawn: Camera3::default(),
            last: None,
            arrows: [false; 4],
            edge: None,
            way: None,
            sight: Sight::All,
            painter,
            mini,
            mini_camera: Camera::default(),
            panel,
            dirty,
            again: 0,
            words: (true, 0.),
            fixed: vec![],
            frame: now(),
            waiting: false,
            resume: false,
            filled: false,
            told: 0.,
            told_state: None,
            jumped: 0.,
            out: vec![],
            drag: None,
            turning: false,
            scrub: None,
            on_mini: None,
            load: 0,
            closed: false,
            icons,
            answers: option(&options, "whatif").is_some_and(|v| v.is_truthy()),
            book: book::Book::default(),
            tip: Tip::new(&root),
            pointer: None,
            hover: Default::default(),
            cursor: None,
            switches: helpers::Switches::load(),
            noise: noise::Noise::new(option(&options, "volume").and_then(|v| v.as_f64())),
            assets: words("assets").map(|u| u.trim_end_matches('/').to_string()),
            board: Default::default(),
            bar: Default::default(),
            corner: helpers::Switches::minimap(None),
            low: Some(false),
            on_bar: false,
            floor: None,
            flat: Default::default(),
        };
        app.panel.show_side(app.switches.side());
        app.panel.show_sound(app.noise.on, app.noise.loud);
        app.switches.know_rank(words("rank").and_then(|r| ovr_player::rank_of(&r)));
        let mut v = Viewer { app: Rc::new(RefCell::new(app)), tell: Tell::default(), listeners: Listeners::default(), frame: Frame::default(), handle: Rc::default() };
        v.listen(words("keys").as_deref() == Some("page"));
        v.run()?;
        v.get_map(words("map"));
        v.get_gold(words("assets").map(|u| u.trim_end_matches('/').to_string()));
        v.get_cursor(words("assets").map(|u| u.trim_end_matches('/').to_string()), option(&options, "cursor").and_then(|v| v.as_f64()));
        if words("view").as_deref() != Some("flat") {
            v.get_world(words("assets").map(|u| u.trim_end_matches('/').to_string()), words("pack"), words("view").as_deref() == Some("webgl"));
        }
        Ok(v)
    }

    /// Loads a replay from an address; it can play as soon as its start has arrived.
    pub fn load(&self, url: String) -> js_sys::Promise {
        let (app, tell, n) = (Rc::downgrade(&self.app), self.tell.clone(), self.begin());
        wasm_bindgen_futures::future_to_promise(async move {
            let done = stream(&app, &tell, &url, n).await;
            if let (Err(e), Some(app)) = (&done, app.upgrade()) {
                let words = e.as_string().or_else(|| e.dyn_ref::<js_sys::Error>().map(|e| String::from(e.message()))).unwrap_or("not readable".into());
                with(&app, &tell, |a| (a.load == n).then(|| a.failed(&format!("This replay cannot be shown: {words}"))));
            }
            done.map(|_| JsValue::UNDEFINED)
        })
    }
    /// The same with the whole file in hand.
    #[wasm_bindgen(js_name = loadBytes)]
    pub fn load_bytes(&self, bytes: &[u8]) -> Result<(), JsValue> {
        self.begin();
        let done = self.with(|a| {
            let done = a.replay.push(bytes).and_then(|_| a.replay.finish());
            match &done {
                Ok(()) => a.arrived(),
                Err(e) => a.failed(&format!("This replay cannot be shown: {e}")),
            }
            done.map_err(|e| JsValue::from(js_sys::Error::new(&e.to_string())))
        });
        done.unwrap_or(Ok(()))
    }
    pub fn play(&self) {
        self.with(|a| a.clock.play());
    }
    pub fn pause(&self) {
        self.with(|a| a.clock.pause());
    }
    pub fn seek(&self, seconds: f64) {
        self.with(|a| a.seek(seconds * 1000.));
    }
    /// 0.1 to 32
    #[wasm_bindgen(js_name = setSpeed)]
    pub fn set_speed(&self, speed: f64) {
        self.with(|a| a.clock.set_speed(speed));
    }
    /// A player 0-9, or null for the whole map.
    pub fn follow(&self, player: Option<u8>) {
        self.with(|a| a.follow(player));
    }
    /// What went right and wrong in the player's games before the one that is loaded, for what to work on: oldest first, for each game its notes as
    /// [name, good, bad] (`crates/player/contract/before.json`). After `load` was called; another game forgets them.
    #[wasm_bindgen(js_name = setBefore)]
    pub fn set_before(&self, games: js_sys::Array) {
        let note = |n: JsValue| {
            let n = js_sys::Array::from(&n);
            Some((n.get(0).as_string()?, [n.get(1).as_f64()? as usize, n.get(2).as_f64()? as usize]))
        };
        let games = games.iter().map(|g| {
            let notes: Vec<(String, [usize; 2])> = js_sys::Array::from(&g).iter().filter_map(note).collect();
            ovr_player::goal::tally(notes.iter().map(|(name, n)| (name.as_str(), *n)))
        });
        let games = games.collect();
        self.with(|a| {
            a.replay.set_before(games);
            a.touch()
        });
    }
    /// The user's rank as the League client names it ("GOLD"), for the switch "Only advice for my rank"; what is no rank changes nothing. One
    /// chosen by hand in the menu wins over it. The option `rank` does the same from the start.
    #[wasm_bindgen(js_name = setRank)]
    pub fn set_rank(&self, tier: &str) {
        self.with(|a| {
            a.switches.know_rank(ovr_player::rank_of(tier));
            a.switches.leave_out(&mut a.replay);
            a.show_menu();
            a.touch()
        });
    }
    /// Where the user's mouse was in the game that is loaded: the file Overseer saved while they played (`ovr_mouse`), empty if there is none. After
    /// `load` was called; another game forgets it. One that cannot be read only says so in its frame.
    #[wasm_bindgen(js_name = setMouse)]
    pub fn set_mouse(&self, file: &[u8]) {
        let saved = ovr_mouse::Saved::read(file);
        self.with(|a| a.set_mouse(saved));
    }
    /// The exact stats of a game that was made before its file had them: what `ovr stats GAME` prints. After `load` is done; the file's own are never replaced.
    #[wasm_bindgen(js_name = setStats)]
    pub fn set_stats(&self, said: &str) {
        self.with(|a| {
            if let Err(e) = a.replay.put_stats(said) {
                log(&format!("no stats: {e}").into());
            }
            a.touch()
        });
    }
    /// Whether they are asked for: this game's file has none, but its patch may have some.
    #[wasm_bindgen(js_name = wantsStats)]
    pub fn wants_stats(&self) -> bool {
        self.with(|a| !a.replay.has_stats()).unwrap_or(false)
    }
    /// Whose sounds this game wants, for `setSounds`: names of champions, lower case, and "flash". After `load` is done.
    #[wasm_bindgen(js_name = soundsWanted)]
    pub fn sounds_wanted(&self) -> js_sys::Array {
        self.with(|a| noise::Noise::wanted(&a.replay)).into_iter().flatten().map(JsValue::from).collect()
    }
    /// Which files of sounds are in the pack now ("sound/ashe.ova"): those of the game that is loaded are heard from then on. Without a call it is silent.
    /// The option `volume` is how loud the user's game is, 0 to 1: it starts like that until they choose something here, or at 30 % if the game is muted, very quiet or not known.
    #[wasm_bindgen(js_name = setSounds)]
    pub fn set_sounds(&self, files: js_sys::Array) {
        let there: Vec<String> = files.iter().filter_map(|f| f.as_string()).collect();
        self.with(|a| {
            if let Some(from) = &a.assets {
                a.noise.get(from, &noise::Noise::wanted(&a.replay), &there);
            }
        });
    }
    /// Something else is heard now, as the game's video: silent until it is taken back. What the user chose stays.
    #[wasm_bindgen(js_name = setQuiet)]
    pub fn set_quiet(&self, quiet: bool) {
        self.with(|a| a.noise.set_quiet(quiet));
    }
    /// For tests: [champions with sounds, pieces of audio, of them not readable here, sounds begun so far].
    pub fn sounds(&self) -> js_sys::Array {
        self.with(|a| a.noise.stats()).into_iter().flatten().map(JsValue::from).collect()
    }
    /// The answer to the question `id`: what `ovr whatif GAME --at AT --click CLICK ...` prints, or null and why there is none. Too late, it changes nothing.
    #[wasm_bindgen(js_name = setAnswer)]
    pub fn set_answer(&self, id: u32, answer: Option<String>, why: Option<String>) {
        self.with(|a| {
            a.replay.answer(id, answer.as_deref().ok_or(why.as_deref().unwrap_or("This could not be worked out")));
            a.touch()
        });
    }
    /// "all", "blue", "red"
    #[wasm_bindgen(js_name = setVision)]
    pub fn set_vision(&self, of: &str) {
        self.with(|a| {
            a.sight = sight(of);
            a.touch()
        });
    }
    #[wasm_bindgen(getter)]
    pub fn time(&self) -> f64 {
        self.with(|a| a.clock.t() / 1000.).unwrap_or(0.)
    }
    #[wasm_bindgen(getter)]
    pub fn duration(&self) -> f64 {
        self.with(|a| a.clock.end() / 1000.).unwrap_or(0.)
    }
    #[wasm_bindgen(getter)]
    pub fn playing(&self) -> bool {
        self.with(|a| a.clock.playing()).unwrap_or(false)
    }
    /// "time" (seconds), "event" ({time, kind, text, tool}: kills, objectives, coach moments passed while playing),
    /// "state" ({playing, speed, follow}), "ready", "error" (words), "whatif" ({id, at, clicks}: a fight with something changed, to be answered with
    /// `setAnswer`; only with the option `whatif`).
    pub fn on(&self, name: String, f: js_sys::Function) {
        self.tell.borrow_mut().push((name, f));
    }
    pub fn off(&self, name: &str, f: &js_sys::Function) {
        self.tell.borrow_mut().retain(|t| t.0 != name || &t.1 != f);
    }
    /// Who plays: per player their champion, as people say it ("Wukong"). The first five are blue; the place in the list is the number to follow.
    pub fn players(&self) -> js_sys::Array {
        let list = self.with(|a| a.replay.meta().map(|m| m.players.iter().map(|p| JsValue::from(p.name.as_str())).collect()));
        list.flatten().unwrap_or_default()
    }
    /// What is drawn at this moment, for tests: per champion [player, x, y, health, dead], places in map units.
    pub fn champions(&self) -> js_sys::Array {
        let list = self.with(|a| {
            let row = |c: &ovr_player::ChampionNow| -> JsValue {
                let hp = c.hp.map_or(JsValue::NULL, |h| h.into());
                js_sys::Array::of5(&c.player.into(), &c.at[0].into(), &c.at[1].into(), &hp, &c.dead.into()).into()
            };
            a.replay.champions(a.clock.t()).iter().map(row).collect()
        });
        list.unwrap_or_default()
    }
    /// Looks at a place of the map, as in the game: x to the east, z to the north. `distance` in the game's units (the game's camera: 2100), kept if
    /// left out. `pitch` and `yaw` in degrees, 56 and 0 if left out. Ends following.
    #[wasm_bindgen(js_name = lookAt)]
    pub fn look_at(&self, x: f64, z: f64, distance: Option<f64>, pitch: Option<f64>, yaw: Option<f64>) {
        self.with(|a| {
            let c = &mut a.camera3;
            (c.follow, c.free) = (None, false);
            c.no_glide();
            c.look_at([x as f32, z as f32]);
            c.zoom(distance.map_or(1., |d| c.distance / (d as f32).max(1.)));
            c.pitch = (pitch.unwrap_or(eye::PITCH as f64) as f32).to_radians().clamp(0.3, 1.55);
            c.yaw = (yaw.unwrap_or(0.) as f32).to_radians();
            a.camera.look_at([x, z]);
            a.touch();
        });
    }
    /// The camera, for tests: [the word at its button, east, north, distance, pitch, yaw, still on its way].
    pub fn camera(&self) -> js_sys::Array {
        let made = self.with(|a| {
            let (c, more) = a.camera3.shown(now());
            let n = |v: f32| JsValue::from(f64::from(v));
            [a.hold().word().into(), n(c.at[0]), n(c.at[1]), n(c.distance), n(c.pitch.to_degrees()), n(c.yaw.to_degrees()), more.into()]
        });
        made.into_iter().flatten().collect()
    }
    /// About the 3D picture, for tests: null, or {backend, draws, triangles, actors, memory, waiting, lost, decide, draw}. `memory`: on the graphics card;
    /// `wasm`: of WebAssembly, in bytes, which never shrinks; `used` and `most`: of it in use now and at most since asked last (`ovr-build --count`).
    pub fn stats(&self) -> JsValue {
        let made = self.with(|a| {
            let w = a.world.as_ref()?;
            let s = w.renderer.stats();
            let lost: js_sys::Array = w.lost.iter().map(|l| JsValue::from(l.as_str())).collect();
            let error = w.renderer.error().map_or(JsValue::NULL, |e| e.into());
            let n = |x: f64| JsValue::from(x);
            #[cfg(feature = "count")]
            let [used, most] = count::used().map(|x| n(x as f64));
            #[cfg(not(feature = "count"))]
            let [used, most] = [JsValue::NULL; 2];
            Some(object(&[("backend", w.renderer.backend().into()), ("draws", n(s.draws as f64)), ("triangles", n(s.triangles as f64)), ("actors", n(s.actors as f64)), ("memory", n(s.memory as f64)), ("wasm", n(wasm_bytes())), ("used", used), ("most", most), ("waiting", n((s.waiting + w.sparks.to_come()) as f64)), ("lost", lost.into()), ("covered", w.covered.get().iter().map(|x| JsValue::from(*x)).collect::<js_sys::Array>().into()), ("error", error), ("decide", n(w.ms[0])), ("draw", n(w.ms[1]))]))
        });
        made.flatten().unwrap_or(JsValue::NULL)
    }
    /// For tests: shots as plain streaks, or with their effects, whatever the switch says.
    pub fn streaks(&self, on: bool) {
        self.with(|a| {
            if let Some(w) = &mut a.world {
                w.sparks.test = Some(!on);
            }
            a.touch();
        });
    }
    /// For tests: draws the moment and says of everything written over the picture what it is and where, and whether anything else covers it:
    /// [kind, left, top, right, bottom, covered]. Kinds: "words", "plate", "bar", "panel" (the last two are only what others can cover).
    /// Then ["map wish" or "map name", covered]: names on the small map, as they would lie without making room, and as they do.
    /// Then ["at " and whose words, x, y wanted, x, y drawn], the same whose from picture to picture.
    pub fn overlaps(&self) -> js_sys::Array {
        let list = self.with(|a| {
            over::note();
            a.paint();
            let page = [a.painter.canvas.client_width() as f64, a.painter.canvas.client_height() as f64];
            let inside = |r: &Room| r[2] > 0. && r[3] > 0. && r[0] < page[0] && r[1] < page[1];
            let mut all: Vec<(&str, Room)> = vec![];
            let mut small: Vec<(&str, Room)> = vec![];
            let mut ids: Vec<JsValue> = vec![];
            let mut plate: Option<Room> = None;
            for (what, r) in over::noted().into_iter().filter(|(k, r)| matches!(k, over::Kind::At(_)) || inside(r)) {
                match what {
                    over::Kind::Words => {
                        // (what stands on the plate that was just drawn is part of it)
                        if plate.is_none_or(|p| r[0] < p[0] - 1. || r[2] > p[2] + 1. || r[1] < p[1] - 4. || r[3] > p[3] + 4.) {
                            all.push(("words", r));
                        }
                    }
                    over::Kind::Plate => {
                        plate = Some(r);
                        all.push(("plate", r));
                    }
                    over::Kind::Bar => all.push(("bar", r)),
                    over::Kind::At(id) => ids.push(js_sys::Array::of5(&format!("at {id}").into(), &r[0].into(), &r[1].into(), &r[2].into(), &r[3].into()).into()),
                    over::Kind::Small(what) => small.push((what, r)),
                }
            }
            all.extend(a.panel.rooms().into_iter().map(|r| ("panel", r)));
            let row = |(i, (what, r)): (usize, &(&str, Room))| -> JsValue {
                let others = all.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, o)| &o.1);
                let covered = matches!(*what, "words" | "plate") && hidden(r, others, page);
                let list = js_sys::Array::of1(&(*what).into());
                r.iter().for_each(|v| {
                    list.push(&v.round().into());
                });
                list.push(&covered.into());
                list.into()
            };
            // on the small map a name covers another or a camp's time
            let of = |kind: &'static str| small.iter().enumerate().filter(move |s| s.1 .0 == kind);
            let covered = |i: usize, kind: &str, r: &Room| small.iter().enumerate().any(|(j, o)| j != i && (o.0 == "time" || o.0 == kind) && hidden(r, [&o.1], [f64::MAX; 2]));
            let names = ["wish", "name"].into_iter().flat_map(|kind| of(kind).map(move |(i, s)| (kind, i, s.1)));
            let names = names.map(|(kind, i, r)| js_sys::Array::of2(&format!("map {kind}").into(), &covered(i, kind, &r).into()).into());
            all.iter().enumerate().map(row).chain(names).chain(ids).collect()
        });
        list.unwrap_or_default()
    }
    /// For tests: [what, file, when] of everything loaded so far; "asked", "came", "unpacked", "taken" (drawn from then on), milliseconds of the page.
    pub fn loads(&self) -> js_sys::Array {
        load::marks().into_iter().map(|(what, of, at)| js_sys::Array::of3(&what.into(), &of.into(), &at.into())).collect()
    }
    /// For tests: draws the moment `n` times; milliseconds each took on this side of the graphics card, [deciding, drawing and writing].
    pub fn pace(&self, n: u32) -> js_sys::Array {
        let all = self.with(|a| {
            let mut sum = [0.; 2];
            for _ in 0..n.max(1) {
                a.paint();
                let ms = a.world.as_ref().map_or([f64::NAN; 2], |w| w.ms);
                sum = [sum[0] + ms[0], sum[1] + ms[1]];
            }
            sum.map(|s| s / n.max(1) as f64)
        });
        all.into_iter().flatten().map(JsValue::from).collect()
    }
    /// Milliseconds to draw one picture at the current moment, over `n` in a row.
    pub fn measure(&self, n: u32) -> f64 {
        self.with(|a| a.painter.measure(&a.view(&|n| a.health(n)), n.max(1)).unwrap_or(f64::NAN)).unwrap_or(f64::NAN)
    }
    /// How it stands: the moment, who is followed, from where one looks and what is chosen, as plain values for `setState`, also of a viewer in
    /// another window. (The switches are not in it: they are kept in the browser.)
    pub fn state(&self) -> JsValue {
        let made = self.with(|a| {
            let c = a.camera3.shown(now()).0;
            let n = |v: Option<u8>| v.map_or(JsValue::NULL, |p| p.into());
            let camera: js_sys::Array = [c.at[0], c.at[1], c.distance, c.pitch, c.yaw].iter().map(|v| JsValue::from(f64::from(*v))).collect();
            let [tool, kind] = a.panel.choice();
            object(&[
                ("time", (a.clock.t() / 1000.).into()),
                ("playing", (a.clock.playing() || a.resume).into()),
                ("speed", a.clock.speed().into()),
                ("follow", n(a.following())),
                ("last", n(a.last)),
                ("free", c.free.into()),
                ("camera", camera.into()),
                ("vision", sight_word(a.sight).into()),
                ("gold", a.switches.whose(helpers::GOLD).words().into()),
                ("damage", a.switches.whose(helpers::DAMAGE).words().into()),
                ("tool", tool.into()),
                ("kind", kind.into()),
            ])
        });
        made.unwrap_or(JsValue::NULL)
    }
    /// Goes on from what `state` said. After `load` is done; what is missing or not understood stays as it is.
    #[wasm_bindgen(js_name = setState)]
    pub fn set_state(&self, state: JsValue) {
        let words = |k: &str| option(&state, k).and_then(|v| v.as_string());
        let number = |k: &str| option(&state, k).and_then(|v| v.as_f64()).filter(|v| v.is_finite());
        let yes = |k: &str| option(&state, k).is_some_and(|v| v.is_truthy());
        let who = |k: &str| number(k).map(|v| v as u8);
        self.with(|a| {
            if let Some(v) = words("vision") {
                a.sight = sight(&v);
            }
            a.follow(who("follow"));
            a.last = who("last").or(a.last);
            let seen: Vec<f32> = option(&state, "camera").map(|v| js_sys::Array::from(&v).iter().filter_map(|v| v.as_f64()).map(|v| v as f32).collect()).unwrap_or_default();
            if let [x, z, distance, pitch, yaw] = seen[..] {
                if seen.iter().all(|v| v.is_finite()) {
                    let c = &mut a.camera3;
                    c.look_at([x, z]);
                    c.zoom(c.distance / distance.max(1.));
                    (c.pitch, c.yaw, c.free) = (pitch.clamp(0.3, 1.56), yaw, yes("free"));
                }
            }
            if let Some(w) = words("gold").and_then(|w| Whose::of(&w)) {
                a.switches.set_whose(helpers::GOLD, w);
            }
            if let Some(w) = words("damage").and_then(|w| Whose::of(&w)) {
                a.switches.set_whose(helpers::DAMAGE, w);
            }
            if let (Some(tool), Some(kind)) = (words("tool"), words("kind")) {
                a.panel.take_up([&tool, &kind]);
            }
            if let Some(v) = number("speed") {
                a.clock.set_speed(v);
            }
            if let Some(t) = number("time") {
                a.seek(t * 1000.);
            }
            // (what plays while the picture is still on its way is missed)
            a.resume = yes("playing") && a.comes.is_some();
            if yes("playing") && !a.resume {
                a.clock.play();
            }
            a.touch();
        });
    }
    /// Stops everything and empties the element. The viewer is of no use afterwards.
    pub fn destroy(mut self) {
        self.stop();
    }
    /// The same, and nothing is kept for the next viewer: another window takes over, and the graphics card should not hold everything twice.
    #[wasm_bindgen(js_name = letGo)]
    pub fn let_go(mut self) {
        self.stop();
        world::let_go();
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.stop();
    }
}
impl Viewer {
    fn with<T>(&self, f: impl FnOnce(&mut App) -> T) -> Option<T> {
        with(&self.app, &self.tell, f)
    }
    fn stop(&mut self) {
        let _ = window().cancel_animation_frame(self.handle.get());
        self.listeners = Listeners::default();
        self.tell.borrow_mut().clear();
        // (frees the closure, which holds the app only weakly)
        self.frame.borrow_mut().take();
        if let Ok(mut a) = self.app.try_borrow_mut() {
            a.load += 1;
            a.closed = true;
            a.noise.forget();
            a.panel.root().remove();
            a.world.take().into_iter().for_each(world::park);
        }
    }
    /// Empty, for a new replay.
    fn begin(&self) -> u32 {
        let n = self.with(|a| {
            a.replay = Replay::default();
            a.clock = Clock::default();
            a.noise.forget();
            a.flat.1.forget();
            a.camera.show_all();
            a.camera3.whole_map();
            (a.way, a.last) = (None, None);
            if let Some(w) = &mut a.world {
                w.forget();
            }
            (a.filled, a.waiting, a.resume, a.told, a.jumped) = (false, false, false, 0., 0.);
            a.panel.clear();
            a.set_mouse(None);
            a.panel.menu.close();
            a.panel.note("Loading");
            a.touch();
            a.load += 1;
            a.load
        });
        n.unwrap_or(0)
    }
    /// The sound of the followed one's last hits. As with the cursor: it can come a few minutes later.
    fn get_gold(&self, assets: Option<String>) {
        let (Some(assets), app, tell) = (assets, Rc::downgrade(&self.app), self.tell.clone()) else { return };
        wasm_bindgen_futures::spawn_local(async move {
            for _ in 0..CURSOR_TIMES {
                let gold = gold::Gold::get(&assets).await;
                let Some(app) = app.upgrade() else { return };
                if gold.is_some() {
                    with(&app, &tell, |a| a.noise.gold = gold);
                    return;
                }
                drop(app);
                load::pause(CURSOR_AGAIN_MS).await;
            }
        });
    }
    /// The game's cursor instead of the usual pointer. An older pack does not have it, and a new one comes a few minutes later than the app.
    fn get_cursor(&self, assets: Option<String>, scale: Option<f64>) {
        let (Some(assets), app, tell) = (assets, Rc::downgrade(&self.app), self.tell.clone()) else { return };
        wasm_bindgen_futures::spawn_local(async move {
            for _ in 0..CURSOR_TIMES {
                if let Some(c) = cursor::Cursor::get(&assets, scale).await {
                    let Some(app) = app.upgrade() else { return };
                    with(&app, &tell, |a| {
                        style(&a.painter.canvas, "cursor", &c.words(false));
                        a.cursor = Some((c, false));
                        a.touch();
                    });
                    return;
                }
                load::pause(CURSOR_AGAIN_MS).await;
                if app.strong_count() == 0 {
                    return;
                }
            }
        });
    }
    fn get_world(&self, url: Option<String>, version: Option<String>, only_webgl: bool) {
        let (app, tell, pack) = (Rc::downgrade(&self.app), self.tell.clone(), url.clone().map(Pack::new));
        self.app.borrow_mut().comes = Some(pack.clone());
        if let Some(p) = pack.clone() {
            let app = app.clone();
            // (an older pack has none: then the small map is our own)
            wasm_bindgen_futures::spawn_local(async move {
                let Ok(m) = p.get::<ovr_scene::small::SmallMap>(ovr_scene::small::SMALL).await else { return };
                let made = paint::small::Small::new(m).await;
                if let (Ok(m), Some(app)) = (made.inspect_err(log), app.upgrade()) {
                    let mut a = app.borrow_mut();
                    a.mini.small = Some(Rc::new(m));
                    a.dirty.set(true);
                }
            });
        }
        wasm_bindgen_futures::spawn_local(async move {
            // under everything else
            let put = |c: &web_sys::HtmlCanvasElement| {
                let app = app.upgrade()?;
                let stage = app.borrow().panel.stage.clone();
                stage.insert_before(c, stage.first_child().as_ref()).ok()
            };
            let kept = world::unpark(url.as_deref(), version.as_deref(), only_webgl).await;
            let made = match kept {
                Some(w) => put(&w.canvas).map(|_| w).ok_or(String::new()),
                None => {
                    let c: web_sys::HtmlCanvasElement = document().create_element("canvas").expect("a canvas").unchecked_into();
                    if put(&c).is_none() {
                        return;
                    }
                    c.set_width(c.client_width().max(1) as u32);
                    c.set_height(c.client_height().max(1) as u32);
                    let made = World::new(c.clone(), pack, version, only_webgl).await;
                    made.inspect_err(|_| c.remove())
                }
            };
            let Some(app) = app.upgrade() else { return };
            with(&app, &tell, |a| {
                (a.comes, a.ahead) = (None, None);
                if std::mem::take(&mut a.resume) {
                    a.clock.play();
                }
                if a.filled {
                    a.panel.note(if a.waiting { "Loading" } else { "" });
                }
                a.touch();
                match made {
                    // (closed meanwhile)
                    Ok(w) if a.closed => world::park(w),
                    Ok(mut w) => {
                        w.renderer.resize((a.painter.canvas.width(), a.painter.canvas.height()));
                        w.prepare(&a.replay, a.colours());
                        // (where to look may have been said already)
                        if a.load == 0 {
                            a.camera3.whole_map();
                        }
                        a.world = Some(w);
                        a.out.push(("world", JsValue::UNDEFINED));
                    }
                    Err(e) => log(&format!("no 3D picture, the map stays flat: {e}").into()),
                }
            });
        });
    }
    fn get_map(&self, url: Option<String>) {
        let app = Rc::downgrade(&self.app);
        wasm_bindgen_futures::spawn_local(async move {
            let got: Result<(Ground, ovr_map::Floor), JsValue> = async {
                let file = match &url {
                    Some(u) => load::fetch(u).await.and_then(|b| ovr_map::RiftMap::decode(&b)).map_err(|e| log(&e.into())).ok(),
                    None => None,
                };
                let map = file.unwrap_or_else(ovr_own::rift::map);
                Ok((Ground::new(&map)?, ovr_map::Floor::new(&map)))
            }
            .await;
            match (got, app.upgrade()) {
                (Ok((g, floor)), Some(app)) => {
                    let mut a = app.borrow_mut();
                    a.flat.0 = walls(&floor);
                    a.floor = Some(floor);
                    let g = Rc::new(g);
                    a.mini.ground = Some(g.clone());
                    a.painter.ground = Some(g);
                    a.dirty.set(true);
                }
                (Err(e), _) => log(&e),
                _ => {}
            }
        });
    }
    fn run(&self) -> Result<(), JsValue> {
        let (app, tell, frame, handle) = (Rc::downgrade(&self.app), self.tell.clone(), Rc::downgrade(&self.frame), self.handle.clone());
        #[allow(clippy::type_complexity)]
        let next = move |frame: &Weak<RefCell<Option<Closure<dyn FnMut(f64)>>>>| {
            if let Some(f) = frame.upgrade() {
                if let Some(c) = &*f.borrow() {
                    handle.set(window().request_animation_frame(c.as_ref().unchecked_ref()).unwrap_or(0));
                }
            }
        };
        let c = Closure::<dyn FnMut(f64)>::new(move |now: f64| {
            // the next one first: a page's callback may destroy the viewer, which cancels it
            next(&frame);
            if let Some(app) = app.upgrade() {
                with(&app, &tell, |a| a.frame(now));
            }
        });
        self.handle.set(window().request_animation_frame(c.as_ref().unchecked_ref())?);
        *self.frame.borrow_mut() = Some(c);
        Ok(())
    }
    fn listen(&mut self, keys_of_page: bool) {
        let (root, canvas, track, side, mini) = {
            let a = self.app.borrow();
            (a.panel.root().clone(), a.painter.canvas.clone(), a.panel.track.clone(), a.panel.side.clone(), a.panel.mini.clone())
        };
        // each listener holds the app weakly
        let act = {
            let (app, tell) = (Rc::downgrade(&self.app), self.tell.clone());
            move |f: &mut dyn FnMut(&mut App)| {
                if let Some(app) = app.upgrade() {
                    with(&app, &tell, f);
                }
            }
        };
        let l = &mut self.listeners;
        let place = |e: &MouseEvent, c: &Element| {
            let r = c.get_bounding_client_rect();
            [e.client_x() as f64 - r.left(), e.client_y() as f64 - r.top()]
        };

        let f = act.clone();
        l.on(&root, "input", move |e: web_sys::Event| {
            let slider = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()).filter(|i| i.class_name() == "ovr-loud");
            if let Some(v) = slider.map(|i| i.value_as_number() / 100.).filter(|v| v.is_finite()) {
                f(&mut |app| {
                    app.noise.set_loud(v);
                    app.panel.show_sound(app.noise.on, app.noise.loud);
                });
            }
        });
        let f = act.clone();
        l.on(&root, "click", move |e: MouseEvent| {
            // (marks on the timeline are taken when the pointer goes down)
            let on_track = e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t| t.closest(".ovr-track").ok().flatten().is_some());
            if let (Some(a), false) = (Ask::at(e.target()), on_track) {
                f(&mut |app| app.do_it(a.clone()));
            }
        });
        // (wherever in the page: the first one lets the browser sound)
        for name in ["pointerdown", "click", "keydown"] {
            let f = act.clone();
            l.on(&window(), name, move |e: web_sys::Event| f(&mut |app| {
                app.noise.touched(e.is_trusted());
                // (who pauses wants to read it)
                let pauses = e.dyn_ref::<KeyboardEvent>().is_some_and(|k| matches!(k.key().as_str(), " " | "k"));
                if name != "click" && !pauses && app.hover.close() {
                    app.look();
                }
            }));
        }
        // (a press beside the open menu closes it, and is for nothing else: on the picture it would follow somebody. So before all others)
        let (f, c) = (act.clone(), canvas.clone());
        l.on_way_in(&window(), "pointerdown", move |e: PointerEvent| {
            let at = e.target().and_then(|t| t.dyn_into::<Element>().ok());
            f(&mut |app| {
                let menu = &app.panel.menu;
                if menu.is_open() && !at.as_ref().is_some_and(|x| menu.has(x)) {
                    menu.close();
                    app.touch();
                    if at.as_ref().is_some_and(|x| c.is_same_node(Some(x))) {
                        e.stop_propagation();
                    }
                }
            });
        });
        // (it lets go of the keys at once, so that N and P go on from there)
        let f = act.clone();
        l.on(&root, "change", move |e: web_sys::Event| {
            let field = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok());
            if let Some(s) = field.filter(|s| s.closest(".ovr-steps").ok().flatten().is_some()) {
                f(&mut |app| {
                    app.panel.set_kind(&s.value());
                    app.touch();
                });
                let _ = s.blur();
            }
        });
        // (before the others: they may take the pointer)
        let f = act.clone();
        l.on(&root, "pointermove", move |e: PointerEvent| {
            let on = e.target().and_then(|t| t.dyn_into::<Element>().ok()).filter(|_| e.pointer_type() == "mouse" || e.pointer_type() == "pen");
            f(&mut |app| {
                app.pointer = on.clone().map(|x| ([e.client_x() as f64, e.client_y() as f64], x));
                let way = app.pointer.as_ref().filter(|(_, x)| x.tag_name() == "CANVAS" && x.closest(".ovr-mini").ok().flatten().is_none());
                let way = way.and_then(|(at, _)| app.at_edge(*at));
                if on.is_some() {
                    app.pointed(Some([e.client_x() as f64, e.client_y() as f64]));
                }
                app.edge = way.map(|w| (w, app.edge.map_or_else(now, |e| e.1)));
                app.look();
            });
        });
        let f = act.clone();
        l.on(&root, "pointerleave", move |e: PointerEvent| {
            f(&mut |app| {
                // (a finger that is lifted leaves too)
                if e.pointer_type() != "touch" {
                    app.pointed(None);
                }
                (app.pointer, app.edge) = (None, None);
                app.look();
            })
        });
        let f = act.clone();
        l.on(&root, "pointerdown", move |e: PointerEvent| {
            if e.pointer_type() == "touch" {
                f(&mut |app| app.pointed(Some([e.client_x() as f64, e.client_y() as f64])));
            }
        });
        for name in ["focusin", "focusout"] {
            let f = act.clone();
            l.on(&root, name, move |e: web_sys::Event| {
                let to = e.target().and_then(|t| t.dyn_into::<Element>().ok()).filter(|_| name == "focusin");
                // (a button that the mouse pressed has it too, but not visibly)
                let on = to.is_some_and(|t| t.closest(".ovr-bar").ok().flatten().is_some() && t.matches(":focus-visible").unwrap_or(false));
                f(&mut |app| app.on_bar = on);
            });
        }
        let keys: web_sys::EventTarget = if keys_of_page { document().into() } else { root.clone().into() };
        let f = act.clone();
        l.on(&keys, "keydown", move |e: KeyboardEvent| {
            let typing = e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t| t.closest("input, textarea, select, [contenteditable]").ok().flatten().is_some());
            if !typing {
                f(&mut |app| {
                    if app.key(&e) {
                        e.prevent_default();
                    }
                });
            }
        });
        // (an arrow let go without Alt, which was let go before, is one too)
        let f = act.clone();
        l.on(&document(), "keyup", move |e: KeyboardEvent| {
            f(&mut |app| match (arrow(&e.key()), e.key().as_str()) {
                (Some(k), _) => app.arrows[k] = false,
                (_, "Alt") => app.arrows = [false; 4],
                (_, "Tab") => {
                    app.board.up(now());
                    app.show_board();
                }
                _ => {}
            })
        });
        let f = act.clone();
        l.on(&window(), "blur", move |_: JsValue| {
            f(&mut |app| {
                (app.arrows, app.edge) = ([false; 4], None);
                app.board.lost();
                app.show_board();
            })
        });
        let (f, c) = (act.clone(), canvas.clone());
        l.on(&canvas, "wheel", move |e: WheelEvent| {
            e.prevent_default();
            let lines = if e.delta_mode() == 0 { 1. } else { 30. };
            let p = place(&e, &c);
            f(&mut |app| {
                // (sideways on a trackpad is nothing)
                if e.delta_y() == 0. {
                    return;
                }
                let by = (-e.delta_y() * lines * 0.0015).clamp(-0.7, 0.7).exp();
                if matches!(app.hold(), Hold::Smart | Hold::Mine) {
                    app.take();
                }
                app.camera.zoom(by, p);
                app.camera3.zoom(by as f32);
                app.touch()
            });
        });
        let (f, c) = (act.clone(), canvas.clone());
        l.on(&canvas, "pointerdown", move |e: PointerEvent| {
            let _ = c.set_pointer_capture(e.pointer_id());
            let p = place(&e, &c);
            f(&mut |app| {
                app.drag = Some((e.pointer_id(), p[0], p[1], 0.));
                app.turning = e.button() != 0;
            });
        });
        let (f, c) = (act.clone(), canvas.clone());
        l.on(&canvas, "pointermove", move |e: PointerEvent| {
            let p = place(&e, &c);
            f(&mut |app| {
                let Some((id, x, y, far)) = app.drag.filter(|d| d.0 == e.pointer_id()) else { return };
                let (dx, dy) = (p[0] - x, p[1] - y);
                // a click that trembles is no drag
                if far + dx.hypot(dy) > 4. {
                    if app.turning {
                        if matches!(app.hold(), Hold::Smart | Hold::Mine) {
                            app.take();
                        }
                        app.camera3.turn(dx as f32 * 0.005, dy as f32 * 0.004);
                    } else {
                        app.pull([x, y], p);
                    }
                    app.drag = Some((id, p[0], p[1], 1e9));
                    app.touch();
                }
            });
        });
        let (f, c) = (act.clone(), canvas.clone());
        l.on(&canvas, "pointerup", move |e: PointerEvent| {
            let p = place(&e, &c);
            f(&mut |app| {
                if app.drag.take().is_some_and(|d| d.3 < 1e9) && !app.turning {
                    if app.switches.on_card(p) {
                        app.do_it(Ask::Parts);
                    } else if let Some(h) = app.champion_at(p[0], p[1]) {
                        app.do_it(Ask::Follow(h));
                    }
                }
            });
        });
        l.on(&canvas, "contextmenu", |e: MouseEvent| e.prevent_default());
        let f = act.clone();
        l.on(&canvas, "pointercancel", move |_: PointerEvent| f(&mut |app| app.drag = None));

        let (f, c) = (act.clone(), mini.clone());
        l.on(&mini, "pointerdown", move |e: PointerEvent| {
            let _ = c.set_pointer_capture(e.pointer_id());
            let p = place(&e, &c);
            f(&mut |app| {
                app.on_mini = Some(e.pointer_id());
                app.look_from_mini(p);
            });
        });
        let (f, c) = (act.clone(), mini.clone());
        l.on(&mini, "pointermove", move |e: PointerEvent| {
            let p = place(&e, &c);
            f(&mut |app| {
                if app.on_mini == Some(e.pointer_id()) {
                    app.look_from_mini(p)
                }
            });
        });
        for name in ["pointerup", "pointercancel"] {
            let f = act.clone();
            l.on(&mini, name, move |_: PointerEvent| f(&mut |app| app.on_mini = None));
        }

        let (f, c) = (act.clone(), track.clone());
        l.on(&track, "pointerdown", move |e: PointerEvent| {
            if e.button() != 0 {
                return;
            }
            let mark = Ask::at(e.target());
            if mark.is_none() {
                let _ = c.set_pointer_capture(e.pointer_id());
            }
            f(&mut |app| match &mark {
                Some(a) => app.do_it(a.clone()),
                None => {
                    app.scrub = Some(e.pointer_id());
                    app.seek(app.on_track(e.client_x() as f64));
                }
            });
        });
        let f = act.clone();
        l.on(&track, "pointermove", move |e: PointerEvent| {
            f(&mut |app| {
                if app.scrub == Some(e.pointer_id()) {
                    app.seek(app.on_track(e.client_x() as f64));
                }
            })
        });
        for name in ["pointerup", "pointercancel"] {
            let f = act.clone();
            l.on(&track, name, move |_: PointerEvent| f(&mut |app| app.scrub = None));
        }
        for (name, over) in [("pointerenter", true), ("pointerleave", false)] {
            let f = act.clone();
            l.on(&side, name, move |_: PointerEvent| f(&mut |app| app.panel.over_list = over));
        }
    }
}

async fn stream(app: &Weak<RefCell<App>>, tell: &Tell, url: &str, n: u32) -> Result<(), JsValue> {
    let bad = |w: String| JsValue::from(js_sys::Error::new(&w));
    let r: Response = JsFuture::from(window().fetch_with_str(url)).await?.dyn_into()?;
    if !r.ok() {
        return Err(bad(format!("the server answered {}", r.status())));
    }
    let body = r.body().ok_or_else(|| bad("the answer is empty".into()))?;
    let reader: ReadableStreamDefaultReader = body.get_reader().dyn_into()?;
    loop {
        let part = JsFuture::from(reader.read()).await?;
        let more = js_sys::Reflect::get(&part, &"value".into())?.dyn_into::<js_sys::Uint8Array>().ok();
        let app = app.upgrade().ok_or_else(|| bad("the viewer was closed".into()))?;
        let last = more.is_none();
        let step = with(&app, tell, |a| {
            // another replay was asked for meanwhile
            if a.load != n {
                return Ok(false);
            }
            match &more {
                Some(b) => a.replay.push(&b.to_vec()),
                None => a.replay.finish(),
            }
            .map_err(|e| e.to_string())?;
            a.arrived();
            Ok(true)
        });
        match step.unwrap_or(Ok(true)) {
            Err(e) => {
                let _ = reader.cancel();
                return Err(bad(e));
            }
            Ok(false) => {
                let _ = reader.cancel();
                return Ok(());
            }
            Ok(true) if last => return Ok(()),
            Ok(true) => {}
        }
    }
}
