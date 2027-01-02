//! The dodge trainer's page. The round itself is `ovr_train`; here it gets the mouse and the keys, a picture, and words around it.
//!
//! ```js
//! // as for Viewer; `volume` and `cursor`: how loud the game is (0 to 1) and its `CursorScale`
//! // `keys`: the player's own, `{ evtPlayerAttackMoveClick: "[a]", ... }` as in the game's settings (`ovr_train::keys`)
//! // `skins(number of a champion)`: a promise of its skins, as the app's skins page has them
//! // `chroma("ashe", 24)`: a promise that the pack has the file of this chroma, or why not, as words
//! // `sounds(["ashe", "flash"])`: a promise of the files of these sounds that are in the pack, as `Viewer.setSounds` takes them
//! const t = new Trainer(element, { assets, pack, map, volume, cursor, keys, skins, chroma, sounds })
//! t.destroy()
//! ```
use crate::book::Book;
use crate::dom::*;
use crate::load::{self, Pack};
use crate::world::{self, live::Live, World};
use crate::{icons, option, style_page};
use ovr_motion::clicks::{Click, LONG as CLICK_MS};
use ovr_motion::eye::{Camera3, FAR};
use ovr_player::format::{Section, Segment};
use ovr_player::{Colours, Replay};
use ovr_scene::stage::{Drawn, Shape};
use ovr_train::book::{Shot, PLAYED};
use ovr_train::film::{self, Film, FIRST_FOE};
use ovr_train::manner::Style;
use ovr_train::game::{Event, Game, FLASH_AGAIN, LEVELS, LIVES};
use ovr_train::rounds::{Round, Rounds, TREND};
use ovr_train::heard::heard;
use ovr_train::keys::{Deed, Hands, Key, Keys, With};
use ovr_train::lane::LANES;
use ovr_train::setup::{Setup, LOUD, SPEEDS};
use ovr_train::{shot, At};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use farm::LastHit;
use own::Own;
use sound::Sound;
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};
use web_sys::{Element, HtmlElement, HtmlSelectElement, KeyboardEvent, MouseEvent, PointerEvent, WheelEvent};

mod chroma;
mod farm;
mod look;
mod own;
mod sound;

const KEPT: &str = "ovr-train";
const ROUNDS: &str = "ovr-train-rounds";
/// So many of the best ones are listed.
const BEST: usize = 10;
/// While the button is down the champion walks after the pointer: a new order so often, in ms.
const HELD_MS: f64 = 60.;
/// Where a shot that hit went, and why it hit, stay so long.
const HIT_MS: f64 = 1500.;
const HURT_MS: f64 = 300.;
const WORDS_MS: f64 = 2600.;
/// Within so many pixels of the edge the pointer moves a camera that is not locked.
const EDGE: f64 = 14.;
/// The camera can go a little farther out than the game's, and nearer.
const ZOOM: [f32; 2] = [1200., 1.25 * FAR];

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Setup,
    /// Started, but not everybody is there yet.
    Coming,
    Playing,
    Paused,
    /// `place`: among all rounds, 1 is the best; None: this one does not count.
    Over { place: Option<usize> },
    /// What was played so far.
    Rounds,
    /// Who to play and in which skin.
    Look,
}

struct App {
    /// The page's `runs(on, new)`: true when a round begins to run (`new`: from its start) and with each picture of it, false when it is paused or over.
    runs: Option<js_sys::Function>,
    root: HtmlElement,
    stage: HtmlElement,
    panel: HtmlElement,
    hud: Hud,
    world: Option<World>,
    floor: Option<Rc<ovr_map::Floor>>,
    /// The middles of the map's brushes.
    brush: Vec<At>,
    /// The names of skins, and whether some have just arrived, or the sounds.
    names: Book,
    named: Rc<Cell<bool>>,
    wardrobe: look::Wardrobe,
    chroma: chroma::Fetching,
    /// A chroma came or did not, or the list of them: the champion may look different now.
    dress: Rc<Cell<bool>>,
    /// Why there is no picture.
    trouble: Option<String>,
    phase: Phase,
    setup: Setup,
    rounds: Rounds,
    /// The last of them could not be saved: they are only here.
    unsaved: bool,
    seed: u64,
    book: Vec<Shot>,
    replay: Replay,
    film: Film,
    game: Option<Game>,
    camera: Camera3,
    /// Where the pointer is in the picture.
    pointer: [f64; 2],
    /// Its right button is down, and when the last order went out.
    held: Option<f64>,
    /// Which key does what, and which are down.
    keys: Keys,
    hands: Hands,
    centre: bool,
    frame: f64,
    /// The picture has to be made again though nothing goes on.
    dirty: bool,
    /// By the moment of the round.
    clicks: Vec<Click>,
    /// (words, good, until)
    said: Option<(String, bool, f64)>,
    own: Own,
    /// The pack's, of what abilities do.
    numbers: Option<Rc<ovr_scene::numbers::Numbers>>,
    farm: LastHit,
    sound: Sound,
}
struct Hud {
    all: HtmlElement,
    level: Words,
    time: Words,
    points: Words,
    dodged: Words,
    lives: HtmlElement,
    row: Words,
    say: Words,
    flash: HtmlElement,
    flash_in: Words,
    keys: Words,
    hurt: HtmlElement,
}
impl Hud {
    fn new(stage: &Element, flash_key: &str) -> Hud {
        let hurt = add(stage, "div", "ovr-train-hurt");
        let all = add(stage, "div", "ovr-train-hud");
        let top = add(&all, "div", "ovr-top");
        let level = Words::new(add(&top, "span", "ovr-train-level"));
        let time = Words::new(add(&top, "span", "ovr-time"));
        let points = Words::new(add(&top, "span", "ovr-train-points"));
        let dodged = Words::new(add(&top, "span", ""));
        let lives = add(&top, "span", "ovr-train-lives");
        for _ in 0..LIVES {
            add(&lives, "i", "").set_inner_html(icons::HEART);
        }
        let row = Words::new(add(&all, "div", "ovr-train-row"));
        let say = Words::new(add(&all, "div", "ovr-train-say"));
        let low = add(&all, "div", "ovr-train-low");
        let flash = add(&low, "span", "ovr-key ovr-train-flash");
        text(&flash, "i", "", "Flash");
        text(&flash, "u", "", flash_key);
        let flash_in = Words::new(add(&flash, "b", ""));
        let keys = Words::new(add(&low, "span", "ovr-train-keys"));
        Hud { all, level, time, points, dodged, lives, row, say, flash, flash_in, keys, hurt }
    }
    fn update(&self, g: &Game) {
        let practice = g.lives().is_none();
        self.level.set(&format!("{} {}", if practice { "Practice, level" } else { "Level" }, g.level()));
        self.time.set(&clock(g.now(), false));
        self.points.set(&thousands(g.points()));
        self.dodged.set(&format!("{} dodged", g.tally.dodged));
        class(&self.lives, "none", practice);
        for i in 0..LIVES {
            if let Some(e) = self.lives.children().item(i) {
                class(&e, "gone", i >= g.lives().unwrap_or(LIVES));
            }
        }
        class(self.row.element(), "idle", g.idle());
        self.row.set(&if g.idle() { "Keep moving: no points from standing".into() } else if g.tally.row >= 5 { format!("{} in a row", g.tally.row) } else { String::new() });
        let left = g.flash_in();
        class(&self.flash, "cooling", left > 0.);
        style(&self.flash, "--done", &format!("{:.3}", 1. - left / FLASH_AGAIN));
        self.flash_in.set(&if left > 0. { format!("{:.0}", (left / 1000.).ceil()) } else { String::new() });
        class(&self.hurt, "on", g.past.iter().any(|p| p.hit.is_some_and(|h| g.now() - h < HURT_MS)));
    }
}

fn kept(key: &str) -> String {
    window().local_storage().ok().flatten().and_then(|s| s.get_item(key).ok()?).unwrap_or_default()
}
/// False: it could not be kept, as when there is no room left.
fn put(key: &str, words: &str) -> bool {
    window().local_storage().ok().flatten().is_some_and(|s| s.set_item(key, words).is_ok())
}
fn keep(s: &Setup) {
    let _ = put(KEPT, &s.words());
}
fn seed() -> u64 {
    (js_sys::Math::random() * 9e15) as u64
}

impl App {
    /// A round that waits for its start: whoever is in it is fetched meanwhile.
    fn lay_out(&mut self) {
        if self.own.on {
            return self.lay_out_own(None);
        }
        if self.farming() {
            return self.lay_out_farm();
        }
        let skin = self.dressed();
        let (Some(w), Some(floor)) = (&mut self.world, &self.floor) else { return };
        w.open_chromas(&self.dress);
        self.book = w.book();
        let settings = self.setup.settings(&self.book, self.seed);
        let floor = floor.clone();
        let mut g = Game::new(&settings, Box::new(move |a, b| floor.open(a, b))).with_brush(&self.brush);
        self.film = Film::default();
        self.film.go_on(&mut g, 0.);
        self.replay = Replay::default();
        let mut m = film::meta(self.setup.played(), skin, &g);
        m.patch = w.patch().into();
        self.replay.take(Section::Meta(m));
        self.replay.take(Section::Tables(film::tables()));
        self.replay.take(Section::Segment(self.film.segment(&g)));
        w.prepare(&self.replay, Colours::of(Some(0)));
        w.no_fog();
        (self.clicks, self.said, self.held) = (vec![], None, None);
        self.camera.as_in_game();
        self.camera.look_at(g.me.at.map(|v| v as f32));
        self.sound.prepare(g.foes.iter().flat_map(|f| f.shots()));
        self.sound.until = 0.;
        self.game = Some(g);
        self.dirty = true;
    }
    /// Tells whoever wants to know that a round runs, or no longer does.
    fn tell(&self, runs: bool, new: bool) {
        if let Some(f) = &self.runs {
            let _ = f.call2(&JsValue::NULL, &runs.into(), &new.into());
        }
    }
    fn to(&mut self, p: Phase) {
        let runs = [self.phase, p].map(|p| p == Phase::Playing);
        if runs[0] != runs[1] {
            self.tell(runs[1], self.phase == Phase::Coming);
        }
        self.phase = p;
        self.held = None;
        self.hands.let_go();
        // (what still sounds when a round is over may end)
        match p {
            Phase::Coming | Phase::Playing => self.sound.wake(),
            Phase::Paused => {
                self.sound.hush();
                self.farm.attacks.hush();
            }
            _ => {}
        }
        self.show_panel();
        self.dirty = true;
    }
    fn act(&mut self, what: &str) {
        let (what, of) = what.split_once(' ').unwrap_or((what, ""));
        match what {
            "start" | "again" => {
                let there = if self.farming() { self.farm.round.is_some() } else if self.own.on { self.own.drill.is_some() } else { self.game.is_some() };
                if !there {
                    return;
                }
                if what == "again" {
                    self.lay_out();
                }
                self.to(Phase::Coming);
            }
            "others" => {
                self.seed = seed();
                self.lay_out();
                if self.phase == Phase::Setup { self.show_panel() } else { self.to(Phase::Coming) }
            }
            "go" => self.to(Phase::Playing),
            "end" => self.end(),
            "rounds" => self.to(Phase::Rounds),
            "look" => {
                self.to(Phase::Look);
                self.come_near();
            }
            "setup" => {
                self.lay_out();
                self.to(Phase::Setup)
            }
            "moments" => {
                self.own.back();
                self.lay_out();
                self.show_panel();
            }
            "missed" => {
                let list = self.own.drill.as_ref().map(|d| d.missed());
                self.lay_out_own(list);
                self.to(Phase::Coming);
            }
            "dodge" | "farm" => {
                self.own.on = false;
                self.set(|s| s.farm = what == "farm")
            }
            "step" => self.set(|s| s.step = of.parse().unwrap_or(s.step)),
            "against" => self.set(|s| s.against = Some(of.to_string()).filter(|w| !w.is_empty())),
            "survive" | "practice" => {
                self.own.on = false;
                self.set(|s| s.survive = what == "survive")
            }
            "level" => self.set(|s| s.level = of.parse().unwrap_or(s.level)),
            "lane" => self.set(|s| s.go_to(LANES.get(of.parse().unwrap_or(0)).map_or(s.lane, |l| l.0))),
            "speed" => self.set(|s| s.speed = of.parse().unwrap_or(s.speed)),
            "me" => self.set(|s| s.me = of.into()),
            "skin" => {
                self.setup.wear(of.parse().unwrap_or(0));
                self.try_again();
                self.set(|_| {})
            }
            "sound" => {
                self.set(|s| s.sound = of.parse().unwrap_or(s.sound));
                self.sound.sample(LOUD[self.setup.sound].0);
            }
            "cooldowns" => self.set(|s| s.cooldowns = !s.cooldowns),
            "ways" => self.set(|s| s.ways = !s.ways),
            "typical" | "aggressive" => self.set(|s| s.style = if what == "aggressive" { Style::Aggressive } else { Style::Typical }),
            "locked" => self.set(|s| s.locked = !s.locked),
            "foe" => self.set(|s| {
                s.toggle(of);
            }),
            "random" => self.set(|s| s.foes.clear()),
            _ => {}
        }
    }
    fn set(&mut self, f: impl FnOnce(&mut Setup)) {
        f(&mut self.setup);
        self.setup.foes.sort();
        keep(&self.setup);
        self.lay_out();
        if self.phase == Phase::Look {
            self.come_near();
        }
        self.show_again();
    }
    /// The same page with what is new, scrolled to where it was.
    fn show_again(&self) {
        let was = self.panel.scroll_top();
        self.show_panel();
        self.panel.set_scroll_top(was);
    }
    fn end(&mut self) {
        if self.own.on || self.farming() {
            return self.to(Phase::Over { place: None });
        }
        let Some(g) = &self.game else { return };
        // (one that was broken off is none)
        let place = g.over().then(|| {
            // (another window may have played meanwhile)
            let there = Rounds::parse(&kept(ROUNDS));
            if self.unsaved {
                self.rounds.join(there);
            } else {
                self.rounds = there;
            }
            let t = &g.tally;
            let place = self.rounds.add(Round {
                when: js_sys::Date::now() as u64,
                points: g.points(),
                ms: g.now() as u32,
                dodged: t.dodged,
                hit: t.hit,
                best_row: t.best_row,
                level: g.level(),
                reaction: t.reaction().unwrap_or(0.).round() as u32,
                me: self.setup.me.clone(),
            });
            self.unsaved = !put(ROUNDS, &self.rounds.words());
            place
        });
        self.to(Phase::Over { place });
    }

    /// Where on the ground the pointer is.
    fn under(&self, p: [f64; 2]) -> Option<At> {
        let w = self.world.as_ref()?;
        let k = window().device_pixel_ratio();
        let a = w.renderer.unproject(&w.eye(&self.camera), p.map(|v| (v * k) as f32))?;
        Some([a[0].into(), a[2].into()])
    }
    /// A right click there, or the pointer moved on with the button down.
    fn order(&mut self, first: bool) {
        if self.farming() {
            return self.order_farm(first);
        }
        let Some(at) = self.under(self.pointer) else { return };
        if self.own.on {
            return self.order_own(at, first);
        }
        let Some(g) = &mut self.game else { return };
        g.go(at);
        self.held = Some(now());
        if first {
            self.clicks.push(Click { t: g.now(), at });
        }
    }
    /// A key or a button of the mouse goes down and is for something here. `again`: it is only held on.
    fn press(&mut self, key: Key, with: With, again: bool) -> bool {
        if self.phase != Phase::Playing {
            return false;
        }
        let farming = self.farming();
        let mut deeds = self.keys.deeds(key, with);
        deeds.retain(|d| match d {
            Deed::Stop => true,
            Deed::Flash => !farming && !self.own.on,
            _ => farming,
        });
        let some = !deeds.is_empty();
        for d in self.hands.press(key, deeds, again) {
            self.hands.aims = d == Deed::Aim || (d == Deed::Range && self.hands.aims);
            match d {
                Deed::Strike => self.strike(),
                Deed::Stop => self.stop(),
                Deed::Flash => {
                    let to = self.under(self.pointer);
                    if let (Some(g), Some(to)) = (&mut self.game, to) {
                        g.flash(to);
                    }
                }
                Deed::Aim | Deed::Range => {}
            }
        }
        some
    }
    fn stop(&mut self) {
        self.held = None;
        if self.farming() {
            self.stop_farm()
        } else if self.own.on {
            self.drill().into_iter().for_each(|d| d.stop())
        } else {
            self.game.iter_mut().for_each(|g| g.stop())
        }
    }
    fn key(&mut self, key: &str, down: bool) -> bool {
        let key = key.to_lowercase();
        if key == " " && self.phase == Phase::Playing {
            self.centre = down;
            return true;
        }
        if !down {
            return false;
        }
        match (self.phase, key.as_str()) {
            (Phase::Playing, k) if !self.own.on && k == self.keys.camera().to_lowercase().to_string() => {
                self.setup.locked = !self.setup.locked;
                keep(&self.setup);
            }
            (Phase::Playing, "escape" | "p") => self.to(Phase::Paused),
            (Phase::Paused, "escape" | "p" | "enter") => self.to(Phase::Playing),
            (Phase::Setup, "enter") => self.act("start"),
            (Phase::Over { .. }, "enter" | " ") => self.act("again"),
            (Phase::Rounds | Phase::Look, "escape" | "enter") => self.act("setup"),
            _ => return false,
        }
        true
    }

    fn frame(&mut self, at: f64) {
        let ms = (at - self.frame).clamp(0., 50.);
        self.frame = at;
        // (not while a round goes on: the next one has it)
        if matches!(self.phase, Phase::Setup | Phase::Look) && !self.own.on && (self.dress.take() || self.chroma_failed()) {
            return self.set(|_| {});
        }
        let Some(w) = &mut self.world else { return };
        let k = window().device_pixel_ratio();
        let size = [self.stage.client_width(), self.stage.client_height()].map(|v| (f64::from(v) * k).round().max(1.) as u32);
        if (w.canvas.width(), w.canvas.height()) != (size[0], size[1]) {
            w.canvas.set_width(size[0]);
            w.canvas.set_height(size[1]);
            w.renderer.resize((size[0], size[1]));
            self.dirty = true;
        }
        if self.named.take() {
            if matches!(self.phase, Phase::Setup | Phase::Look | Phase::Paused) {
                self.dirty = true;
                return self.show_again();
            }
            let why = self.sound.why_silent(LOUD[self.setup.sound].0);
            if self.phase == Phase::Playing && !why.is_empty() {
                self.said = Some((why.into(), false, at + 4000.));
            }
        }
        if self.own.on && self.own.early && !w.waits() && matches!(self.phase, Phase::Setup | Phase::Coming) {
            self.lay_out_own(None);
            return self.show_panel();
        }
        if self.phase == Phase::Coming && w.all_there() && !self.dirty {
            self.to(Phase::Playing);
        }
        if self.phase == Phase::Playing {
            self.go_on(ms, at);
        }
        if self.phase == Phase::Playing || self.dirty {
            if self.phase == Phase::Look {
                self.stand_beside();
            }
            self.dirty = self.draw();
            if self.phase == Phase::Playing {
                self.tell(true, false);
            }
        }
    }
    fn go_on(&mut self, ms: f64, at: f64) {
        if self.held.is_some_and(|t| at - t >= HELD_MS) {
            self.order(false);
        }
        if self.own.on {
            self.go_on_own(ms, at);
            return self.say(at);
        }
        if self.farming() {
            return self.go_on_farm(ms, at);
        }
        let Some(g) = &mut self.game else { return };
        for e in self.film.go_on(g, ms) {
            match e {
                Event::Hit { by, why } => self.said = Some((format!("{by}. {}", why.words()), false, at + WORDS_MS)),
                Event::Dodged { close: true, points } if points > 0 => self.said = Some((format!("Close one. +{points}"), true, at + 700.)),
                Event::Level(n) => {
                    // (one more comes at each level until there are five)
                    let new = g.foes.get(n as usize - 1).filter(|f| f.came.is_some());
                    self.said = Some((new.map_or(format!("Level {n}"), |f| format!("Level {n}. {} joins.", f.name)), true, at + 1600.))
                }
                _ => {}
            }
        }
        let s: Segment = self.film.segment(g);
        self.replay.take(Section::Segment(s));
        self.hud.update(g);
        let loud = LOUD[self.setup.sound].0;
        if loud > 0. {
            heard(g, self.sound.until).iter().for_each(|h| self.sound.play(h, self.camera.at.map(f64::from), loud));
        }
        self.sound.until = g.now();
        let (me, over) = (g.me_shown(), g.over());
        self.say(at);
        self.look(me, ms);
        if over {
            self.end();
        }
    }
    fn say(&mut self, at: f64) {
        if self.said.as_ref().is_some_and(|s| s.2 < at) {
            self.said = None;
        }
        let (words, good) = self.said.as_ref().map_or(("", true), |s| (&s.0, s.1));
        self.hud.say.set(words);
        class(self.hud.say.element(), "good", good);
    }
    /// The camera follows the player, or goes where the pointer pushes it.
    fn look(&mut self, me: At, ms: f64) {
        if self.setup.locked || self.centre || self.own.on {
            self.camera.look_at(me.map(|v| v as f32));
            return;
        }
        let (x, y) = (f64::from(self.stage.client_width()), f64::from(self.stage.client_height()));
        let side = |v: f64, long: f64| f32::from(u8::from(v >= long - EDGE)) - f32::from(u8::from(v < EDGE));
        let way = [side(self.pointer[0], x), -side(self.pointer[1], y)];
        if way != [0.; 2] {
            self.camera.push(way, ms);
        }
    }
    /// True: it has to be made again.
    fn draw(&mut self) -> bool {
        if self.own.on {
            return self.draw_own();
        }
        if self.farming() {
            return self.draw_farm();
        }
        let (Some(w), Some(g)) = (&mut self.world, &self.game) else { return false };
        let t = g.shown();
        let flying = g.foes.iter().enumerate().flat_map(|(i, f)| f.shots().iter().filter(|s| !s.round() && s.area.speed.is_some()).map(move |s| ((FIRST_FOE + i) as u8, s.slot)));
        let bare: Vec<(u8, u8)> = if self.setup.ways { vec![] } else { flying.collect() };
        self.clicks.retain(|c| t - c.t < CLICK_MS);
        w.clicked.clone_from(&self.clicks);
        let mut shapes = vec![];
        for p in g.past.iter().filter(|p| p.hit.is_some_and(|h| t - h < HIT_MS)) {
            shapes.push(ground(&p.live, 0.3 * (1. - (t - p.hit.unwrap_or(t)) / HIT_MS)));
        }
        if w.plain() {
            // (a shot of the pack shows how wide it is)
            let round = |u: &ovr_train::game::Under| Some(disc(u.live.at(t)?, u.live.shot.size(), 0., [1., 0.45, 0.35, 0.45]));
            shapes.extend(g.under.iter().filter_map(round));
        }
        if g.safe() {
            shapes.push(ring(g.me_shown(), 90., [0.95, 0.95, 1., 0.5]));
        }
        w.draw_live(&self.replay, t, &self.camera, Live { bare: &bare, shapes, book: &self.book })
    }

    fn show_panel(&self) {
        let p = &self.panel;
        p.set_text_content(None);
        let on = !matches!(self.phase, Phase::Playing);
        class(p, "on", on);
        // (the champion stands beside it)
        class(p, "aside", self.phase == Phase::Look);
        class(&self.hud.all, "on", matches!(self.phase, Phase::Playing | Phase::Paused));
        class(&self.root, "playing", !on);
        // (lives and Flash are none of a real game's)
        class(&self.root, "own", self.own.on);
        class(&self.root, "farm", self.farming());
        self.hud.keys.set(&self.key_words());
        class(&self.hud.hurt, "on", false);
        if !on {
            let _ = self.root.focus();
            return;
        }
        if let Some(why) = &self.trouble {
            text(p, "h2", "", "The trainer cannot start");
            text(p, "p", "", why);
            return;
        }
        match self.phase {
            Phase::Setup => self.show_setup(p),
            Phase::Coming => drop(text(p, "p", "", "Loading the champions")),
            Phase::Paused => {
                text(p, "h2", "", "Paused");
                self.say_why_silent(p);
                let row = add(p, "div", "ovr-train-go");
                button(&row, "go", "Go on", "main");
                button(&row, "end", "End the round", "");
            }
            Phase::Over { .. } if self.own.on => self.show_own_result(p),
            Phase::Over { .. } if self.farming() => self.show_farm_result(p),
            Phase::Over { place } => self.show_result(p, place),
            Phase::Rounds => self.show_rounds(p),
            Phase::Look => self.show_look(p),
            Phase::Playing => {}
        }
    }
    fn key_words(&self) -> String {
        if self.farming() { self.keys.farming() } else { self.keys.dodging(self.own.on) }
    }
    fn say_why_silent(&self, p: &Element) {
        let why = self.sound.why_silent(LOUD[self.setup.sound].0);
        if !why.is_empty() {
            text(p, "span", "ovr-train-foes", why);
        }
    }
    fn show_setup(&self, p: &Element) {
        let s = &self.setup;
        text(p, "h2", "", if self.farming() { "Last hit trainer" } else { "Dodge trainer" });
        let real = "Shots from your own game that hit you, with the seconds before each. You walk from the moment you could see it.";
        text(p, "p", "", if self.farming() { farm::ABOUT } else if self.own.on { real } else if self.book.iter().all(|s| s.made_up) { "Made-up shots. With the League models it has the real ones." } else { "Real skill shots, as large and as fast as in the game." });
        let grid = add(p, "div", "ovr-train-set");
        let line = |name: &str| {
            text(&grid, "span", "", name);
            add(&grid, "div", "ovr-train-pick")
        };
        let sound = || {
            let e = line("Sound");
            LOUD.iter().enumerate().for_each(|(i, x)| pick(&e, &format!("sound {i}"), x.1, s.sound == i));
            self.say_why_silent(&e);
            text(&line("Keys"), "span", "ovr-train-foes", &self.key_words());
        };
        let e = line("Game");
        pick(&e, "dodge", "Dodge", !self.farming());
        pick(&e, "farm", "Last hit", self.farming());
        if self.farming() {
            self.show_farm(&line);
            sound();
            return self.show_farm_start(&add(p, "div", "ovr-train-go"));
        }
        let e = line("Round");
        let own = self.own.on;
        pick(&e, "survive", "Three lives", s.survive && !own);
        pick(&e, "practice", "Endless practice", !s.survive && !own);
        if !self.own.games.is_empty() {
            pick(&e, "moments", "Shots that hit you", own);
        }
        if own {
            self.show_own(&line);
            sound();
            return self.show_own_start(&add(p, "div", "ovr-train-go"));
        }
        if !s.survive {
            let e = line("Level");
            (1..=LEVELS).for_each(|l| pick(&e, &format!("level {l}"), &l.to_string(), s.level == l));
        }
        let e = line("You play");
        self.show_me(&e);
        SPEEDS.iter().enumerate().for_each(|(i, x)| pick(&e, &format!("speed {i}"), x.1, s.speed == i));
        let e = line("Lane");
        LANES.iter().enumerate().for_each(|(i, x)| pick(&e, &format!("lane {i}"), x.1, s.lane == x.0));
        let e = line("Enemies");
        pick(&e, "random", "Any five", s.foes.is_empty());
        let mut names: Vec<(&str, &str)> = self.book.iter().filter(|x| s.lane.has(x.champion)).map(|x| (x.champion, x.name)).collect();
        names.dedup();
        names.iter().for_each(|(id, name)| pick(&e, &format!("foe {id}"), name, s.foes.iter().any(|f| f == id)));
        let e = line("Help");
        pick(&e, "ways", "Show where shots will go", s.ways);
        pick(&e, "locked", "Locked camera", s.locked);
        sound();
        let row = add(p, "div", "ovr-train-go");
        match &self.game {
            Some(g) => {
                button(&row, "start", "Start", "main");
                let names: Vec<&str> = g.foes.iter().map(|f| f.name).collect();
                text(&row, "span", "ovr-train-foes", &format!("Against {}", names.join(", ")));
                if !self.rounds.0.is_empty() {
                    button(&row, "rounds", "Your rounds", "");
                }
                if s.foes.is_empty() {
                    button(&row, "others", "Others", "").insert_adjacent_html("afterbegin", icons::SHUFFLE).unwrap_or_default();
                }
            }
            None => drop(text(&row, "span", "", "Loading the map")),
        }
    }
    fn show_result(&self, p: &Element, place: Option<usize>) {
        let Some(g) = &self.game else { return };
        let t = &g.tally;
        text(p, "h2", "", &format!("{} points", thousands(g.points())));
        match (place, self.rounds.0.len()) {
            (Some(1), n) if n > 1 => drop(text(p, "p", "good", "Your best round so far.")),
            (Some(i), n) if n > 1 => drop(text(p, "p", "", &format!("Place {i} of your {n} rounds."))),
            _ => {}
        }
        if place.is_some() && self.unsaved {
            text(p, "p", "", "This round could not be saved. The app's storage may be full.");
        }
        let facts = add(p, "div", "ovr-train-facts");
        let fact = |v: String, name: &str| {
            let e = add(&facts, "div", "");
            text(&e, "b", "", &v);
            text(&e, "span", "", name);
        };
        fact(clock(g.now(), false), &format!("{}, level {}", if g.lives().is_some() { "you lasted" } else { "practised" }, g.level()));
        fact(t.share().map_or("-".into(), |s| format!("{s}%")), &format!("dodged, {} of {}", t.dodged, t.dodged + t.hit));
        fact(t.reaction().map_or("-".into(), |r| format!("{r:.0} ms")), "until you turned");
        fact(t.best_row.to_string(), "most in a row");
        let lessons = t.lessons(&g.habit);
        if !lessons.is_empty() {
            let list = add(p, "ul", "");
            lessons.iter().for_each(|l| drop(text(&list, "li", "", l)));
        }
        let shots = t.shots();
        if shots.len() > 1 {
            let table = add(p, "div", "ovr-train-shots");
            for (title, dodged, hit) in shots.iter().take(8) {
                let e = add(&table, "div", "");
                text(&e, "span", "", title);
                text(&e, "b", if *hit > 0 { "bad" } else { "good" }, &format!("{dodged} of {}", dodged + hit));
            }
        }
        let row = add(p, "div", "ovr-train-go");
        button(&row, "again", "Again", "main").insert_adjacent_html("afterbegin", icons::AGAIN).unwrap_or_default();
        if self.setup.foes.is_empty() {
            button(&row, "others", "New enemies", "").insert_adjacent_html("afterbegin", icons::SHUFFLE).unwrap_or_default();
        }
        if !self.rounds.0.is_empty() {
            button(&row, "rounds", "Your rounds", "");
        }
        button(&row, "setup", "Change the round", "");
    }
    /// How it went over time, and the best ones.
    fn show_rounds(&self, p: &Element) {
        let all = &self.rounds.0;
        text(p, "h2", "", "Your rounds");
        let (trend, best) = (self.rounds.trend(), self.rounds.best());
        let (Some(last), Some(top)) = (trend.last(), best.first()) else { return };
        let facts = add(p, "div", "ovr-train-facts");
        let fact = |v: String, name: &str| {
            let e = add(&facts, "div", "");
            text(&e, "b", "", &v);
            text(&e, "span", "", name);
        };
        fact(thousands(top.points), "your best");
        fact(thousands(last.round() as u32), &format!("average of your last {}", all.len().min(TREND)));
        fact(thousands(all.len() as u32), if all.len() == 1 { "round" } else { "rounds" });
        if all.len() > 1 {
            let e = add(p, "div", "ovr-train-chart");
            e.set_inner_html(&chart(all, &trend));
            text(p, "p", "", &format!("Points of each round, the oldest on the left. The line is the average of the last {TREND}."));
        }
        let table = add(p, "table", "ovr-train-best");
        let head = add(&add(&table, "thead", ""), "tr", "");
        ["", "Points", "Lasted", "Level", "Dodged", "Turned after", "In a row", "As", "On"].iter().for_each(|h| drop(text(&head, "th", "", h)));
        let body = add(&table, "tbody", "");
        let newest = all.last().map(|r| r.when);
        for (i, r) in best.iter().take(BEST).enumerate() {
            let row = add(&body, "tr", if Some(r.when) == newest { "new" } else { "" });
            let me = PLAYED.iter().find(|x| x.0 == r.me).map_or(r.me.as_str(), |x| x.1);
            let turned = if r.reaction > 0 { format!("{} ms", r.reaction) } else { "-".into() };
            let v = [(i + 1).to_string(), thousands(r.points), clock(r.ms.into(), false), r.level.to_string(), format!("{}%", r.share()), turned, r.best_row.to_string(), me.into(), day(r.when)];
            v.iter().for_each(|x| drop(text(&row, "td", "", x)));
        }
        let row = add(p, "div", "ovr-train-go");
        button(&row, "setup", "Back", "main");
    }
}
/// "12 345"
fn thousands(n: u32) -> String {
    let s = n.to_string();
    let first = s.len() % 3;
    let parts = (first > 0).then(|| &s[..first]).into_iter().chain((first..s.len()).step_by(3).map(|i| &s[i..i + 3]));
    parts.collect::<Vec<_>>().join("\u{202f}")
}
fn day(when: u64) -> String {
    js_sys::Date::new(&JsValue::from(when as f64)).to_locale_date_string("en-GB", &crate::object(&[("day", "numeric".into()), ("month", "short".into())])).into()
}
/// A point for each round and their average as a line.
fn chart(all: &[Round], trend: &[f64]) -> String {
    const SIZE: [f64; 2] = [640., 150.];
    const PAD: [f64; 2] = [44., 10.];
    let most = f64::from(all.iter().map(|r| r.points).max().unwrap_or(0)).max(1.);
    let step = [100., 200., 500., 1000., 2000., 5000., 10_000., 20_000., 50_000.].into_iter().find(|s| most / s <= 4.).unwrap_or(100_000.);
    let high = (most / step).ceil() * step;
    let x = |i: usize| PAD[0] + (SIZE[0] - PAD[0] - PAD[1]) * i as f64 / (all.len() - 1).max(1) as f64;
    let y = |v: f64| SIZE[1] - PAD[1] - (SIZE[1] - 2. * PAD[1]) * v / high;
    let mut s = format!("<svg viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"Points of each round\">", SIZE[0], SIZE[1]);
    for i in 0..=(high / step) as u32 {
        let v = f64::from(i) * step;
        s += &format!("<line class=\"grid\" x1=\"{}\" x2=\"{}\" y1=\"{y:.1}\" y2=\"{y:.1}\"/><text x=\"{}\" y=\"{:.1}\">{}</text>", PAD[0], SIZE[0] - PAD[1], PAD[0] - 8., y(v) + 4., thousands(v as u32), y = y(v));
    }
    let line: Vec<String> = trend.iter().enumerate().map(|(i, v)| format!("{:.1},{:.1}", x(i), y(*v))).collect();
    let radius = if all.len() > 150 { 2. } else { 4. };
    for (i, r) in all.iter().enumerate() {
        s += &format!("<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{radius}\"><title>{} points, {}</title></circle>", x(i), y(r.points.into()), thousands(r.points), day(r.when));
    }
    s + &format!("<polyline points=\"{}\"/></svg>", line.join(" "))
}
fn button(parent: &Element, act: &str, words: &str, more: &str) -> HtmlElement {
    let b = text(parent, "button", &format!("ovr-train-btn {more}"), words);
    let _ = b.set_attribute("type", "button");
    let _ = b.set_attribute("data-do", act);
    b
}
fn pick(parent: &Element, act: &str, words: &str, on: bool) {
    let b = button(parent, act, words, "pick");
    class(&b, "on", on);
    let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
}
fn disc(at: At, radius: f64, inner: f32, colour: [f32; 4]) -> Drawn {
    Drawn { shape: Shape::Disc { at: at.map(|v| v as f32), radius: radius as f32, inner, turn: 0., angle: std::f32::consts::PI }, colour, glows: false, lit: 0. }
}
fn ring(at: At, radius: f64, colour: [f32; 4]) -> Drawn {
    disc(at, radius, (1. - 8. / radius as f32).max(0.4), colour)
}
/// The ground a shot takes.
fn ground(l: &shot::Live, alpha: f64) -> Drawn {
    let colour = [1., 0.35, 0.37, alpha as f32];
    if l.shot.round() {
        return disc(l.to, l.shot.size(), 0., colour);
    }
    Drawn { shape: Shape::Band { from: l.from.map(|v| v as f32), to: l.to.map(|v| v as f32), half: l.shot.size() as f32 }, colour, glows: false, lit: 0. }
}

/// Those the page hands over (`keys`): the game's name of each, and its value there.
fn keys(options: &JsValue) -> Keys {
    let all = option(options, "keys");
    let value = |n: &str| Some((n.to_string(), option(all.as_ref()?, n)?.as_string()?));
    Keys::read(&Keys::names().filter_map(value).collect())
}
fn with(e: &MouseEvent) -> With {
    [e.shift_key(), e.ctrl_key(), e.alt_key()]
}

type Next = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;
#[wasm_bindgen]
pub struct Trainer {
    app: Rc<RefCell<App>>,
    listeners: Listeners,
    next: Next,
    handle: Rc<Cell<i32>>,
}
#[wasm_bindgen]
impl Trainer {
    /// `options`: `assets`, `pack`, `map` and `view` as for `Viewer`. `runs(on, new)`: called when a round begins to run (`new`: from its start), with each picture of it, and with false when it no longer runs.
    #[wasm_bindgen(constructor)]
    pub fn new(host: HtmlElement, options: JsValue) -> Result<Trainer, JsValue> {
        let words = |k: &str| option(&options, k).and_then(|v| v.as_string());
        host.set_text_content(None);
        style_page()?;
        let root = add(&host, "div", "ovr ovr-slim ovr-train");
        root.set_tab_index(-1);
        let stage = add(&root, "div", "ovr-stage");
        let keys = keys(&options);
        let hud = Hud::new(&stage, &keys.of(Deed::Flash).replace(" or ", " "));
        let panel = add(&stage, "div", "ovr-train-panel");
        let named = Rc::new(Cell::new(false));
        let sound = Sound::new(&options, &stage, named.clone());
        let farm = LastHit::new(&stage, &options)?;
        let app = App {
            root,
            stage,
            panel,
            hud,
            world: None,
            floor: None,
            brush: vec![],
            names: Book::default(),
            named,
            wardrobe: look::Wardrobe::new(&options),
            chroma: chroma::Fetching::new(&options),
            dress: Rc::default(),
            trouble: None,
            phase: Phase::Setup,
            setup: Setup::parse(&kept(KEPT)),
            rounds: Rounds::parse(&kept(ROUNDS)),
            unsaved: false,
            seed: seed(),
            book: vec![],
            replay: Replay::default(),
            film: Film::default(),
            game: None,
            camera: Camera3::default(),
            pointer: [0.; 2],
            held: None,
            keys,
            hands: Hands::default(),
            centre: false,
            frame: now(),
            dirty: false,
            clicks: vec![],
            said: None,
            numbers: None,
            own: Own::new(&options),
            farm,
            runs: option(&options, "runs").and_then(|f| f.dyn_into().ok()),
            sound,
        };
        app.show_panel();
        let mut t = Trainer { app: Rc::new(RefCell::new(app)), listeners: Listeners::default(), next: Rc::default(), handle: Rc::default() };
        t.listen();
        t.run()?;
        t.get_map(words("map"));
        t.get_world(words("assets").map(|u| u.trim_end_matches('/').to_string()), words("pack"), words("view").as_deref() == Some("webgl"));
        Ok(t)
    }
    pub fn destroy(mut self) {
        self.stop();
    }
    /// For tests: how the round stands.
    pub fn stats(&self) -> JsValue {
        let a = self.app.borrow();
        if a.farming() {
            return a.farm_stats();
        }
        let Some(g) = &a.game else { return JsValue::NULL };
        let shots: js_sys::Array = g.under.iter().filter(|u| u.threat).map(|u| [u.live.begins, u.live.turn(), u.live.beside(g.me.at).0].into_iter().map(JsValue::from).collect::<js_sys::Array>()).collect();
        let n = |v: f64| JsValue::from(v);
        crate::object(&[("t", n(g.now())), ("playing", (a.phase == Phase::Playing).into()), ("dodged", n(g.tally.dodged.into())), ("hit", n(g.tally.hit.into())), ("level", n(g.level().into())), ("shots", shots.into())])
    }
}
impl Drop for Trainer {
    fn drop(&mut self) {
        self.stop();
    }
}
impl Trainer {
    fn stop(&mut self) {
        let _ = window().cancel_animation_frame(self.handle.get());
        self.listeners = Listeners::default();
        self.next.borrow_mut().take();
        if let Ok(mut a) = self.app.try_borrow_mut() {
            if a.phase == Phase::Playing {
                a.tell(false, false);
            }
            a.root.remove();
            if let Some(mut w) = a.world.take() {
                w.as_before();
                world::park(w);
            }
        }
    }
    fn get_map(&self, url: Option<String>) {
        let app = Rc::downgrade(&self.app);
        wasm_bindgen_futures::spawn_local(async move {
            let file = match &url {
                Some(u) => load::fetch(u).await.and_then(|b| ovr_map::RiftMap::decode(&b)).map_err(|e| log(&e.into())).ok(),
                None => None,
            };
            let map = file.unwrap_or_else(ovr_own::rift::map);
            let floor = ovr_map::Floor::new(&map);
            if let Some(app) = app.upgrade() {
                let mut a = app.borrow_mut();
                a.floor = Some(Rc::new(floor));
                a.brush = map.brush_middles();
                a.lay_out();
                a.show_panel();
            }
        });
    }
    fn get_world(&self, url: Option<String>, version: Option<String>, only_webgl: bool) {
        let (app, pack) = (Rc::downgrade(&self.app), url.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let put = |c: &web_sys::HtmlCanvasElement| {
                let stage = app.upgrade()?.borrow().stage.clone();
                stage.insert_before(c, stage.first_child().as_ref()).ok()
            };
            let made = match world::unpark(url.as_deref(), version.as_deref(), only_webgl).await {
                Some(w) => put(&w.canvas).map(|_| w).ok_or(String::new()),
                None => {
                    let c: web_sys::HtmlCanvasElement = document().create_element("canvas").expect("a canvas").unchecked_into();
                    if put(&c).is_none() {
                        return;
                    }
                    World::new(c.clone(), url.map(Pack::new), version, only_webgl).await.inspect_err(|_| c.remove())
                }
            };
            // (closed meanwhile: the picture goes too)
            let Some(app) = app.upgrade() else { return };
            let mut a = app.borrow_mut();
            match made {
                Ok(w) if !a.root.is_connected() => world::park(w),
                Ok(w) => {
                    let patch = w.patch().to_string();
                    a.world = Some(w);
                    a.lay_out();
                    if let Some(pack) = pack {
                        get_numbers(Rc::downgrade(&app), pack, patch);
                    }
                }
                Err(e) => {
                    log(&format!("no 3D picture: {e}").into());
                    a.trouble = Some("It needs a graphics card, and none could be used.".into());
                }
            }
            a.show_panel();
        });
    }
    fn run(&self) -> Result<(), JsValue> {
        let (app, next, handle) = (Rc::downgrade(&self.app), Rc::downgrade(&self.next), self.handle.clone());
        let c = Closure::<dyn FnMut(f64)>::new(move |_: f64| {
            if let Some(f) = next.upgrade() {
                if let Some(c) = &*f.borrow() {
                    handle.set(window().request_animation_frame(c.as_ref().unchecked_ref()).unwrap_or(0));
                }
            }
            if let Some(app) = app.upgrade() {
                app.borrow_mut().frame(now());
                let want = app.borrow_mut().own.want.take();
                want.into_iter().for_each(|i| own::choose(&app, i));
            }
        });
        self.handle.set(window().request_animation_frame(c.as_ref().unchecked_ref())?);
        *self.next.borrow_mut() = Some(c);
        Ok(())
    }
    fn listen(&mut self) {
        let (root, stage) = {
            let a = self.app.borrow();
            (a.root.clone(), a.stage.clone())
        };
        let act = {
            let app = Rc::downgrade(&self.app);
            move |f: &mut dyn FnMut(&mut App)| {
                // (taking a button out of the page can tell of a lost focus at once)
                if let Some(app) = app.upgrade() {
                    if let Ok(mut a) = app.try_borrow_mut() {
                        f(&mut a);
                    }
                }
            }
        };
        let l = &mut self.listeners;
        let place = {
            let stage = stage.clone();
            move |e: &MouseEvent| {
                let r = stage.get_bounding_client_rect();
                [f64::from(e.client_x()) - r.left(), f64::from(e.client_y()) - r.top()]
            }
        };
        let f = act.clone();
        l.on(&root, "click", move |e: MouseEvent| {
            let on = e.target().and_then(|t| t.dyn_into::<Element>().ok()).and_then(|t| t.closest("[data-do]").ok().flatten());
            if let Some(what) = on.and_then(|x| x.get_attribute("data-do")) {
                f(&mut |a| a.act(&what));
            }
        });
        let f = act.clone();
        l.on(&root, "change", move |e: web_sys::Event| {
            if let Some(s) = e.target().and_then(|t| t.dyn_into::<HtmlSelectElement>().ok()) {
                f(&mut |a| a.own.want = s.value().parse().ok());
            }
        });
        l.on(&root, "contextmenu", |e: MouseEvent| e.prevent_default());
        let (f, p) = (act.clone(), place.clone());
        l.on(&stage, "pointerdown", move |e: PointerEvent| {
            f(&mut |a| {
                a.pointer = p(&e);
                if a.phase == Phase::Playing {
                    a.sound.wake();
                }
                // (it may be bound to something else with Shift)
                if e.button() == 2 && a.phase == Phase::Playing && a.keys.deeds(Key::Button(2), with(&e)).is_empty() {
                    a.hands.aims = false;
                    let _ = a.stage.set_pointer_capture(e.pointer_id());
                    a.order(true);
                }
            })
        });
        // (each button has one of these, also while another is down)
        for (name, down) in [("mousedown", true), ("mouseup", false)] {
            let f = act.clone();
            l.on(&stage, name, move |e: MouseEvent| {
                f(&mut |a| {
                    let key = Key::Button(e.button());
                    if !down {
                        a.hands.release(key);
                    } else if a.phase == Phase::Playing && e.button() == 0 && std::mem::take(&mut a.hands.aims) {
                        a.strike();
                    } else {
                        a.press(key, with(&e), false);
                    }
                    // (4 and 5 would leave the page)
                    if e.button() > 2 {
                        e.prevent_default();
                    }
                })
            });
        }
        let (f, p) = (act.clone(), place);
        l.on(&stage, "pointermove", move |e: PointerEvent| f(&mut |a| a.pointer = p(&e)));
        for name in ["pointerup", "pointercancel"] {
            let f = act.clone();
            // (another button that goes up while this one is down is no `pointerup`)
            l.on(&stage, name, move |_: PointerEvent| f(&mut |a| a.held = None));
        }
        let f = act.clone();
        l.on(&stage, "wheel", move |e: WheelEvent| {
            f(&mut |a| {
                if a.phase == Phase::Playing {
                    e.prevent_default();
                    a.camera.zoom(if e.delta_y() < 0. { 1.1 } else { 1. / 1.1 });
                    a.camera.distance = a.camera.distance.clamp(ZOOM[0], ZOOM[1]);
                }
            })
        });
        for (name, down) in [("keydown", true), ("keyup", false)] {
            let f = act.clone();
            l.on(&window(), name, move |e: KeyboardEvent| {
                let on_button = e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t| ["BUTTON", "SELECT", "INPUT"].contains(&t.tag_name().as_str()));
                let key = Key::of(e.key_code(), &e.code(), &e.key());
                f(&mut |a| {
                    if !down {
                        a.hands.release(key);
                    } else if e.key() != "Escape" && !e.meta_key() && a.press(key, [e.shift_key(), e.ctrl_key(), e.alt_key()], e.repeat()) {
                        return e.prevent_default();
                    }
                    if e.ctrl_key() || e.meta_key() || e.alt_key() || e.repeat() {
                        return;
                    }
                    // (on a button enter and space press the button)
                    if !(on_button && a.phase != Phase::Playing && matches!(e.key().as_str(), "Enter" | " ")) && a.key(&e.key(), down) {
                        e.prevent_default();
                    }
                });
            });
        }
        let f = act;
        l.on(&window(), "blur", move |_: web_sys::Event| {
            f(&mut |a| {
                if a.phase == Phase::Playing {
                    a.to(Phase::Paused);
                }
            })
        });
    }
}
/// What the abilities do, for the enemy who harasses. Without them a hit takes a made-up number.
fn get_numbers(app: std::rc::Weak<RefCell<App>>, pack: String, patch: String) {
    wasm_bindgen_futures::spawn_local(async move {
        match (load::numbers_of(pack, patch).await, app.upgrade()) {
            (Ok(n), Some(app)) => {
                let (n, mut a) = (Rc::new(n), app.borrow_mut());
                a.farm.round.iter_mut().for_each(|g| g.numbers = Some(n.clone()));
                a.numbers = Some(n);
            }
            (Err(e), _) => log(&format!("no numbers of abilities: {e}").into()),
            _ => {}
        }
    });
}
