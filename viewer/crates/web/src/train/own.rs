//! The other kind of round: the shots that hit the player in their own games, once more (`ovr_train::moment`).
use super::*;
use crate::load;
use ovr_motion::heard::{heard_instead, HitAgain};
use ovr_player::format::PLAYERS;
use ovr_player::Colours;
use ovr_train::heard::heard_again;
use ovr_train::moment::{moments, Drill, Lane, Moment, Came};

#[derive(Default)]
pub struct Own {
    /// This kind is chosen.
    pub on: bool,
    /// What there is to choose from, the newest first: address and words.
    pub games: Vec<(String, String)>,
    chosen: usize,
    /// One that is to be fetched.
    pub want: Option<usize>,
    /// Counts what was asked for, so that a game that comes too late is left out.
    asked: u32,
    pub came: Option<Game>,
    trouble: Option<String>,
    /// It was laid out before the numbers of its patch were there.
    pub early: bool,
    pub drill: Option<Drill>,
}
pub struct Game {
    pub replay: Replay,
    me: u8,
    pub list: Vec<Moment>,
    /// Somebody looked for them in this game.
    looked: bool,
}
impl Game {
    fn new(replay: Replay) -> Option<Game> {
        let me = replay.helpers().and_then(|h| h.me).or(replay.meta()?.pov).filter(|m| usize::from(*m) < PLAYERS)?;
        let looked = replay.made(me).is_some();
        Some(Game { replay, me, list: vec![], looked })
    }
    /// "Lux Q"
    fn title(&self, m: &Moment) -> String {
        let of = m.by.and_then(|(p, slot)| Some((&self.replay.meta()?.players.get(usize::from(p))?.champion, slot)));
        of.map_or("A shot".into(), |(c, slot)| format!("{c} {}", ["Q", "W", "E", "R"].get(usize::from(slot)).unwrap_or(&"")).trim_end().into())
    }
}
impl Own {
    pub fn new(options: &JsValue) -> Own {
        Own { games: games(options), ..Default::default() }
    }
    /// This kind is chosen again: with the game of before, which may still be on its way.
    pub fn back(&mut self) {
        self.on = true;
        if self.asked == 0 || self.trouble.is_some() {
            self.want = Some(self.chosen);
        }
    }
}
fn games(options: &JsValue) -> Vec<(String, String)> {
    let one = |g: JsValue| Some((option(&g, "url")?.as_string()?, option(&g, "title")?.as_string()?));
    option(options, "games").map_or(vec![], |v| js_sys::Array::from(&v).iter().filter_map(one).collect())
}

impl App {
    /// The drill, while this kind of round is chosen.
    pub(super) fn drill(&mut self) -> Option<&mut Drill> {
        if self.own.on { self.own.drill.as_mut() } else { None }
    }
    /// The first of them stands ready.
    pub(super) fn lay_out_own(&mut self, list: Option<Vec<Moment>>) {
        let (Some(w), Some(g)) = (&mut self.world, &mut self.own.came) else { return };
        w.as_before();
        w.prepare(&g.replay, Colours::of(Some(g.me)));
        self.own.early = w.waits();
        self.book = w.book();
        self.sound.until = 0.;
        // (they fly as they are drawn)
        let players = g.replay.meta().map_or(&[][..], |m| &m.players);
        g.list = moments(&g.replay, g.me, &|p| w.gains(&players.get(usize::from(p.by))?.champion, p), &|t, at| w.lit(&g.replay, g.me, t, at));
        self.own.drill = Drill::new(&g.replay, g.me, list.unwrap_or_else(|| g.list.clone()));
        // (the sounds of those that come)
        let players = g.replay.meta().map_or(&[][..], |m| &m.players);
        let whose: Vec<(&str, u8)> = g.list.iter().filter_map(|m| m.by).filter_map(|(p, slot)| Some((players.get(usize::from(p))?.champion.as_str(), slot))).collect();
        self.sound.prepare(self.book.iter().filter(|s| whose.iter().any(|w| w.1 == s.slot && w.0.eq_ignore_ascii_case(s.champion))));
        self.farm.attacks.again();
        self.farm.attacks.get(&g.replay);
        (self.clicks, self.said, self.held) = (vec![], None, None);
        self.camera.as_in_game();
        if let Some(d) = &self.own.drill {
            self.sound.until = d.now();
            self.camera.look_at(d.at().map(|v| v as f32));
        }
        self.dirty = true;
    }
    pub(super) fn order_own(&mut self, at: At, first: bool) {
        let Some(d) = self.drill() else { return };
        let t = d.shown();
        d.go(at);
        self.held = Some(now());
        if first {
            self.clicks.push(Click { t, at });
        }
    }
    pub(super) fn go_on_own(&mut self, ms: f64, at: f64) {
        let (Some(d), Some(g), Some(floor)) = (&mut self.own.drill, &self.own.came, &self.floor) else { return };
        let i = d.i;
        let news = d.go_on(&g.replay, ms, &|a, b| floor.open(a, b));
        if let Some(c) = news {
            let good = matches!(c, Came::Out { .. });
            self.said = Some((format!("{}. {}", g.title(d.this()), c.words(d.this())), good, at + WORDS_MS));
        }
        let loud = LOUD[self.setup.sound].0;
        let whose = d.this().by.and_then(|(p, slot)| Some((&g.replay.meta()?.players.get(usize::from(p))?.champion, slot)));
        // (the replay's sounds: of everybody there, and of every ability; without them the trainer's own of this shot, if it is one of those)
        let (all, middle) = (&mut self.farm.attacks, self.camera.at.map(f64::from));
        all.get(&g.replay);
        if let (Some(w), true, true) = (&self.world, loud > 0., d.i == i) {
            let hit = d.this().by.filter(|_| matches!(news, Some(Came::Hit { .. }))).map(|(by, _)| HitAgain { by, then: d.this().hit, at: d.at() });
            let begins = heard_instead(&g.replay, &d.film.replay, w.installed(), d.me, (self.sound.until, d.now()), d.walks(), hit);
            all.put(&d.film.replay, d.now(), &begins, middle, d.me, loud);
        }
        let whose = whose.filter(|(c, _)| !all.has(c));
        let shot = whose.and_then(|(c, slot)| self.book.iter().find(|s| s.slot == slot && s.champion.eq_ignore_ascii_case(c)));
        if let (Some(shot), true, true) = (shot, loud > 0., d.i == i) {
            heard_again(d, shot, self.sound.until, news).iter().for_each(|h| self.sound.play(h, middle, loud));
        }
        self.sound.until = d.now();
        if d.i != i {
            // (elsewhere, at another time)
            self.clicks.clear();
            self.farm.attacks.hush();
            self.world.iter_mut().for_each(World::forget);
        }
        let out = d.all.len() - d.hit();
        self.hud.level.set(&format!("{} of {}", d.i + 1, d.list.len()));
        self.hud.time.set(&clock(d.now(), false));
        self.hud.dodged.set(&format!("{out} dodged"));
        self.hud.row.set("");
        class(&self.hud.hurt, "on", matches!(d.came, Some(Came::Hit { .. })));
        let (me, over) = (d.at(), d.over());
        self.look(me, ms);
        if over {
            self.to(Phase::Over { place: None });
        }
    }
    pub(super) fn draw_own(&mut self) -> bool {
        let (Some(w), Some(d)) = (&mut self.world, &self.own.drill) else { return false };
        let t = d.shown();
        self.clicks.retain(|c| t - c.t < CLICK_MS);
        w.clicked.clone_from(&self.clicks);
        let mut shapes = vec![];
        if let Some(c) = d.came {
            let colour = if matches!(c, Came::Hit { .. }) { [1., 0.35, 0.37, 0.25] } else { [0.24, 0.86, 0.59, 0.15] };
            shapes.extend(d.this().lanes.iter().map(|l| lane(l, colour)));
        }
        if w.plain() {
            let round = |l: &Lane| Some(disc(l.front(t)?, l.half, 0., [1., 0.45, 0.35, 0.45]));
            shapes.extend(d.this().lanes.iter().filter_map(round));
        }
        w.draw_as(&d.film.replay, t, &self.camera, d.me, Colours::of(Some(d.me)), shapes)
    }

    pub(super) fn show_own(&self, line: &dyn Fn(&str) -> HtmlElement) {
        let e = line("Game");
        let list = add(&e, "select", "");
        let _ = list.set_attribute("aria-label", "Game");
        let _ = list.set_attribute("data-of", "game");
        for (i, g) in self.own.games.iter().enumerate() {
            let o = text(&list, "option", "", &g.1);
            let _ = o.set_attribute("value", &i.to_string());
        }
        list.unchecked_ref::<HtmlSelectElement>().set_value(&self.own.chosen.to_string());
    }
    /// Beside the button that begins it.
    pub(super) fn show_own_start(&self, row: &Element) {
        if let Some(why) = &self.own.trouble {
            text(row, "span", "", why);
            return;
        }
        match &self.own.came {
            None => drop(text(row, "span", "", "Loading the game")),
            Some(g) if !g.looked => drop(text(row, "span", "", "This game was read without looking for the shots that hit you. Take another one.")),
            Some(g) if g.list.is_empty() => drop(text(row, "span", "", "No shot hit you in this game that you could have walked out of. Take another one.")),
            Some(g) => {
                if self.own.drill.is_some() {
                    button(row, "start", "Start", "main");
                }
                let n = g.list.len();
                text(row, "span", "ovr-train-foes", &format!("{n} {} hit you though you could have walked out of {}.", if n == 1 { "shot" } else { "shots" }, if n == 1 { "it" } else { "them" }));
            }
        }
    }
    pub(super) fn show_own_result(&self, p: &Element) {
        let (Some(d), Some(g)) = (&self.own.drill, &self.own.came) else { return };
        text(p, "h2", "", &format!("You dodged {} of {}", d.all.len() - d.hit(), d.all.len()));
        if d.all.is_empty() {
            text(p, "p", "", "You ended it before the first shot.");
        }
        let table = add(p, "div", "ovr-train-shots");
        for (m, c) in d.list.iter().zip(&d.all) {
            let e = add(&table, "div", "");
            text(&e, "span", "", &format!("{} {}", clock(m.hit, false), g.title(m)));
            let good = matches!(c, Came::Out { .. });
            text(&e, "b", if good { "good" } else { "bad" }, if good { "dodged" } else { "hit" });
        }
        let row = add(p, "div", "ovr-train-go");
        if d.hit() > 0 {
            button(&row, "missed", "Those that hit again", "main");
        }
        button(&row, "again", "All again", if d.hit() > 0 { "" } else { "main" }).insert_adjacent_html("afterbegin", icons::AGAIN).unwrap_or_default();
        button(&row, "setup", "Change the round", "");
    }
}
fn lane(l: &Lane, colour: [f32; 4]) -> Drawn {
    if (l.to[0] - l.from[0]).hypot(l.to[1] - l.from[1]) < 1. {
        return disc(l.to, l.half, 0., colour);
    }
    Drawn { shape: Shape::Band { from: l.from.map(|v| v as f32), to: l.to.map(|v| v as f32), half: l.half as f32 }, colour, glows: false, lit: 0. }
}

/// Takes this one of the games, and gets it.
pub fn choose(app: &Rc<RefCell<App>>, i: usize) {
    let (url, asked) = {
        let mut a = app.borrow_mut();
        let Some((url, _)) = a.own.games.get(i).cloned() else { return };
        let o = &mut a.own;
        (o.chosen, o.asked, o.came, o.drill, o.trouble) = (i, o.asked + 1, None, None, None);
        let asked = o.asked;
        a.show_panel();
        (url, asked)
    };
    let app = Rc::downgrade(app);
    wasm_bindgen_futures::spawn_local(async move {
        let mut r = Replay::default();
        let still = |app: &std::rc::Weak<RefCell<App>>| app.upgrade().is_some_and(|a| a.borrow().own.asked == asked);
        let got = load::pieces(&url, |b| still(&app) && r.push(b).map_err(|e| log(&e.to_string().into())).is_ok()).await;
        let Some(app) = app.upgrade() else { return };
        let mut a = app.borrow_mut();
        if a.own.asked != asked {
            return;
        }
        match got.and_then(|_| r.finish().map_err(|e| e.to_string())) {
            Ok(()) => a.own.came = Game::new(r),
            Err(e) => log(&e.into()),
        }
        if a.own.came.is_none() {
            a.own.trouble = Some("This game could not be read. Take another one.".into());
        }
        if a.own.on {
            a.lay_out_own(None);
            a.show_panel();
        }
    });
}
