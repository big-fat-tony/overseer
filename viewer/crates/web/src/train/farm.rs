//! Last hitting while somebody harasses (`ovr_train::farm`): its picture, its orders and the words around it.
use super::*;
use crate::helpers::{ranges, Switches};
use crate::noise::Noise;
use crate::paint::Painter;
use crate::world::farm::{Over, Target};
use ovr_league::bank::bank_file;
use ovr_motion::heard::{self, Heard, DEATH};
use ovr_player::format::{UnitKind, Who};
use ovr_train::farm::{coins, Event, Farm, HIT_COST, WAVES};
use ovr_train::farm_film::{self, Film};
use ovr_train::fight::{FOE, ME, Order};
use ovr_train::manner::{RANKS, Style};
use ovr_train::heard::heard_farm;
use ovr_train::lane::harasses;
use ovr_train::setup::volume;
use ovr_train::{turret, xp};
use wasm_bindgen_futures::{JsFuture, spawn_local};

pub const ABOUT: &str = "Two waves meet in the bottom lane. Get the last hits while one enemy harasses you.";

pub struct LastHit {
    pub round: Option<Farm>,
    film: Film,
    /// Bars and numbers over the picture.
    painter: Painter,
    helpers: Switches,
    /// Something for `painter` has come.
    came: Rc<Cell<bool>>,
    /// Hits and gold; levels, deaths and what the turrets did: what the replay knows of.
    told: ([usize; 2], (usize, usize, u64)),
    pub(super) attacks: Attacks,
}
/// So long after the first time it asks again for sounds that did not come, then twice as long each time.
const ASK_AGAIN_MS: f64 = 15_000.;
/// The replay's sounds: here of the attacks, as those of the shots are the trainer's own; in a round from a real game (`own`) of everything.
pub(super) struct Attacks {
    noise: Noise,
    volume: f64,
    /// Where the files are.
    from: Option<String>,
    /// The page's `sounds(names)`: gets those of these champions, a promise of the files that are there.
    bring: Option<js_sys::Function>,
    /// Asks for them then; far away: it waits for an answer, or has all.
    ask: f64,
    /// And if that is in vain, again so much later.
    wait: f64,
    came: Rc<RefCell<Option<Vec<String>>>>,
}
impl Attacks {
    fn new(options: &JsValue) -> Attacks {
        let game = option(options, "volume").and_then(|v| v.as_f64());
        let from = option(options, "assets").and_then(|v| v.as_string()).map(|u| u.trim_end_matches('/').to_string());
        Attacks {
            noise: Noise::new(game),
            volume: volume(game),
            from,
            bring: option(options, "sounds").and_then(|f| f.dyn_into().ok()),
            ask: 0.,
            wait: ASK_AGAIN_MS,
            came: Rc::default(),
        }
    }
    /// Another round.
    pub(super) fn again(&mut self) {
        self.noise.stop();
        (self.ask, self.wait) = (0., ASK_AGAIN_MS);
    }
    /// All goes silent at once.
    pub(super) fn hush(&mut self) {
        self.noise.stop();
    }
    /// Whether everything this champion does can be heard.
    pub(super) fn has(&self, champion: &str) -> bool {
        self.noise.has(champion)
    }
    /// Asks for the files and takes those that came, now and then again while some are missing. What cannot be had stays silent.
    pub(super) fn get(&mut self, r: &Replay) {
        let Some(from) = &self.from else { return };
        // (in a round of last hitting only two of the ten are there)
        let wanted = || Noise::wanted(r).into_iter().filter(|n| !n.is_empty());
        if now() >= self.ask {
            self.ask = f64::INFINITY;
            let names: js_sys::Array = wanted().map(JsValue::from).collect();
            let answer = self.bring.as_ref().and_then(|f| f.call1(&JsValue::NULL, &names).ok()?.dyn_into::<js_sys::Promise>().ok());
            if let Some(p) = answer {
                let came = Rc::downgrade(&self.came);
                spawn_local(async move {
                    match (JsFuture::from(p).await, came.upgrade()) {
                        (Ok(v), Some(came)) => *came.borrow_mut() = Some(js_sys::Array::from(&v).iter().filter_map(|f| f.as_string()).collect()),
                        (Err(e), Some(came)) => {
                            log(&e);
                            *came.borrow_mut() = Some(vec![]);
                        }
                        _ => {}
                    }
                });
            }
        }
        if let Some(files) = self.came.take() {
            let wanted: Vec<String> = wanted().collect();
            if !wanted.iter().all(|n| files.contains(&bank_file(n))) {
                self.ask = now() + self.wait;
                self.wait *= 2.;
            }
            self.noise.get(from, &wanted, &files);
        }
    }
    /// What began after `since`. `chosen`: of `LOUD`.
    fn play(&mut self, r: &Replay, w: &World, (since, t): (f64, f64), middle: At, chosen: f64) {
        self.get(r);
        if chosen > 0. {
            let mut all = heard::heard(r, w.installed(), None, since, t);
            all.retain(|h| h.spell.contains("attack") || h.spell == DEATH || h.spell.starts_with("turret"));
            self.put(r, t, &all, middle, ME as u8, chosen);
        }
    }
    /// These begin. `me`: who the player is.
    pub(super) fn put(&mut self, r: &Replay, t: f64, all: &[Heard], middle: At, me: u8, chosen: f64) {
        self.noise.loud = chosen * self.volume;
        self.noise.play(r, t, all, middle, Some(me), now());
    }
}
impl LastHit {
    pub fn new(stage: &Element, options: &JsValue) -> Result<LastHit, JsValue> {
        let icons = option(options, "icons").and_then(|v| v.as_string());
        let came = Rc::new(Cell::new(false));
        let canvas = add(stage, "canvas", "ovr-over");
        stage.insert_before(&canvas, stage.first_child().as_ref())?;
        let painter = Painter::new(canvas.unchecked_into(), icons.unwrap_or(crate::DDRAGON.into()), false, came.clone())?;
        Ok(LastHit { round: None, film: Film::default(), painter, helpers: Switches::none(), came, told: Default::default(), attacks: Attacks::new(options) })
    }
    /// The replay gets what is new.
    fn tell(&mut self, r: &mut Replay) {
        let Some(g) = &self.round else { return };
        let laners = || std::iter::once(&g.fight.me).chain(&g.fight.foe);
        let last = g.fight.hits.last().map_or(0, |h| h.t as usize);
        let tables = (laners().map(|l| l.levels.len()).sum(), laners().map(|l| l.deaths.len()).sum(), turret::news(&g.fight.turrets));
        let new = ([last + g.fight.hits.len(), g.paid.len()], tables);
        if new.1 != self.told.1 {
            r.take(Section::Tables(farm_film::tables(g)));
        }
        if new.0 != self.told.0 {
            r.take(Section::Shown(farm_film::shown(g)));
        }
        self.told = new;
        r.take(Section::Segment(self.film.segment(g)));
    }
}

impl App {
    /// This game is chosen.
    pub(super) fn farming(&self) -> bool {
        self.setup.farm && !self.own.on
    }
    pub(super) fn lay_out_farm(&mut self) {
        let skin = self.dressed();
        let (Some(w), Some(floor)) = (&mut self.world, &self.floor) else { return };
        w.open_chromas(&self.dress);
        self.book = w.book();
        let floor = floor.clone();
        let mut g = Farm::new(self.setup.farming(&self.book, w.installed(), self.seed), Box::new(move |a, b| floor.open(a, b)));
        self.farm.film = Film::default();
        self.farm.film.go_on(&mut g, 0.);
        self.replay = Replay::default();
        let mut m = farm_film::meta(self.setup.played(), skin, &g);
        m.patch = w.patch().into();
        if !m.patch.is_empty() {
            m.icons = format!("{}.1", ovr_scene::short(&m.patch));
        }
        self.replay.take(Section::Meta(m));
        self.camera.as_in_game();
        self.camera.look_at(g.fight.me.walk.at.map(|v| v as f32));
        self.sound.prepare(g.shots().iter());
        self.sound.until = 0.;
        g.numbers = self.numbers.clone();
        self.farm.round = Some(g);
        self.farm.told = Default::default();
        self.farm.attacks.again();
        self.farm.tell(&mut self.replay);
        w.prepare(&self.replay, ovr_player::Colours::of(Some(0)));
        w.no_fog();
        (self.clicks, self.said, self.held) = (vec![], None, None);
        self.dirty = true;
    }
    /// The enemy the pointer is on.
    fn pointed(&self) -> Option<Who> {
        let (w, g) = (self.world.as_ref()?, self.farm.round.as_ref()?);
        let t = g.shown();
        let minion = |m: &ovr_train::fight::Minion| {
            let (half, high) = if m.kind == UnitKind::Siege { (75., 130.) } else { (55., 100.) };
            Target { id: m.id, at: m.at(t), half, high }
        };
        let foe = g.fight.foe.as_ref().filter(|f| f.lives()).map(|f| Target { id: FOE, at: f.walk.at, half: 70., high: 170. });
        let turret = g.fight.turret(true).map(|x| Target { id: x.id, at: x.at, half: 110., high: 500. });
        w.pointed(&self.camera, self.pointer, g.fight.minions.iter().filter(|m| m.red && m.lives()).map(minion).chain(foe).chain(turret))
    }
    /// A right click attacks or walks; with the button held it only walks after the pointer.
    pub(super) fn order_farm(&mut self, first: bool) {
        let on = if first { self.pointed() } else { None };
        let at = self.under(self.pointer);
        let Some(g) = &mut self.farm.round else { return };
        if let Some(who) = on {
            return g.attack(who);
        }
        let Some(at) = at else { return };
        g.go(at);
        self.held = Some(now());
        if first {
            self.clicks.push(Click { t: g.now(), at });
        }
    }
    pub(super) fn stop_farm(&mut self) {
        self.farm.round.iter_mut().for_each(|g| g.stop());
    }
    /// Attacks who is nearest to the cursor, or walks there and attacks on the way.
    pub(super) fn strike(&mut self) {
        let (at, on) = (self.under(self.pointer), self.pointed());
        let (Some(g), Some(at)) = (&mut self.farm.round, at) else { return };
        // (the game shows no marker of a click that attacks)
        g.strike(at, on);
        self.held = None;
    }
    pub(super) fn go_on_farm(&mut self, ms: f64, at: f64) {
        let f = &mut self.farm;
        let Some(g) = &mut f.round else { return };
        let events = f.film.go_on(g, ms);
        let coins = coins(&events);
        for e in events {
            self.said = match e {
                Event::Hit { by, why } => Some((format!("{by}. {}", why.words()), false, at + WORDS_MS)),
                Event::Missed(why) => Some((why.words().into(), false, at + 1600.)),
                Event::Wave(n) if !g.practice() => Some((format!("Wave {n} of {WAVES}"), true, at + 1600.)),
                Event::FoeDied => Some(("You killed the enemy. They come back in 15 seconds.".into(), true, at + WORDS_MS)),
                _ => continue,
            };
        }
        f.tell(&mut self.replay);
        let Some(g) = &f.round else { return };
        let (h, c) = (&self.hud, &g.count);
        h.level.set(&if g.practice() { format!("Practice, {}", RANKS[g.difficulty() as usize - 1]) } else { format!("Wave {} of {WAVES}", g.wave()) });
        h.time.set(&clock(g.now(), false));
        let me = &g.fight.me;
        h.points.set(&format!("Level {} ({:.0} %), {:.0} gold", me.level, (100. * xp::on_the_way(me.xp)).floor(), c.gold));
        h.dodged.set(&format!("{} of {} last hits", c.last_hits, c.possible()));
        h.row.set(&match c.hits() {
            0 => String::new(),
            1 => "Hit once".into(),
            n => format!("Hit {n} times"),
        });
        class(h.row.element(), "idle", false);
        class(&h.hurt, "on", g.fight.hits.iter().rev().any(|x| x.on == ME && x.by == FOE && g.now() - f64::from(x.t) < HURT_MS));
        let loud = LOUD[self.setup.sound].0;
        self.sound.coins(coins, loud);
        if loud > 0. {
            heard_farm(g, self.sound.until).iter().for_each(|h| self.sound.play(h, self.camera.at.map(f64::from), loud));
        }
        if let Some(w) = &self.world {
            f.attacks.play(&self.replay, w, (self.sound.until, g.now()), self.camera.at.map(f64::from), loud);
        }
        self.sound.until = g.now();
        let (me, over) = (g.me_shown(), g.over());
        self.say(at);
        self.look(me, ms);
        if over {
            self.end();
        }
    }
    pub(super) fn draw_farm(&mut self) -> bool {
        let on = self.pointed().filter(|_| self.phase == Phase::Playing);
        let (Some(w), Some(g)) = (&mut self.world, &self.farm.round) else { return false };
        let t = g.shown();
        let bare: Vec<(u8, u8)> =
            if self.setup.ways { vec![] } else { g.shots().iter().filter(|s| !s.round() && s.area.speed.is_some()).map(|s| (FOE as u8, s.slot)).collect() };
        self.clicks.retain(|c| t - c.t < CLICK_MS);
        w.clicked.clone_from(&self.clicks);
        let mut shapes = vec![];
        for p in &g.past {
            if let Some(h) = p.hit.filter(|h| t - h < HIT_MS) {
                shapes.push(ground(&p.live, 0.3 * (1. - (t - h) / HIT_MS)));
            }
        }
        if w.plain() {
            let round = |u: &ovr_train::farm::Under| Some(disc(u.live.at(t)?, u.live.shot.size(), 0., [1., 0.45, 0.35, 0.45]));
            shapes.extend(g.under.iter().filter_map(round));
        }
        if let Some((at, wide)) = on.and_then(|w| g.fight.whereabouts(w)) {
            shapes.push(ring(at, wide + 20., [1., 0.35, 0.37, 0.8]));
        }
        if self.hands.shows_range() && g.fight.me.lives() {
            // (from the middle to the edge of whom it hits: the game measures from edge to edge, <https://wiki.leagueoflegends.com/en-us/Range>)
            shapes.push(ranges::own(g.me_shown(), g.fight.me.reach(0.), w.pixel_wide(&self.camera)));
        }
        let live = Live { bare: &bare, shapes, book: &self.book };
        let spells = if self.setup.cooldowns { g.spells() } else { vec![] };
        let over = Over { spells: &spells, painter: &mut self.farm.painter, helpers: &self.farm.helpers, floor: self.floor.as_deref() };
        let more = w.draw_farm(&self.replay, t, &self.camera, live, over).unwrap_or_else(|e| {
            log(&e);
            false
        });
        self.farm.came.take() || more
    }

    pub(super) fn show_farm(&self, line: &dyn Fn(&str) -> HtmlElement) {
        let s = &self.setup;
        let e = line("Round");
        pick(&e, "survive", &format!("{WAVES} waves, harder and harder"), s.survive);
        pick(&e, "practice", "Endless practice", !s.survive);
        if !s.survive {
            let e = line("Enemy plays like");
            RANKS.iter().zip(1..).for_each(|(name, l)| pick(&e, &format!("step {l}"), name, s.step == l));
        }
        let e = line("You play");
        self.show_me(&e);
        SPEEDS.iter().enumerate().for_each(|(i, x)| pick(&e, &format!("speed {i}"), x.1, s.speed == i));
        let e = line("Enemy");
        pick(&e, "against", "Anyone", s.against.is_none());
        let mut names: Vec<(&str, &str)> = self.book.iter().filter(|x| harasses(x.champion)).map(|x| (x.champion, x.name)).collect();
        names.dedup();
        names.iter().for_each(|(id, name)| pick(&e, &format!("against {id}"), name, s.against.as_deref() == Some(id)));
        let e = line("How they play");
        pick(&e, "typical", "Typical", s.style == Style::Typical);
        pick(&e, "aggressive", "Aggressive", s.style == Style::Aggressive);
        let e = line("Help");
        pick(&e, "cooldowns", "Enemy's cooldowns over their bar", s.cooldowns);
        pick(&e, "ways", "Show where shots will go", s.ways);
        pick(&e, "locked", "Locked camera", s.locked);
    }
    pub(super) fn show_farm_start(&self, row: &Element) {
        let Some(g) = &self.farm.round else { return drop(text(row, "span", "", "Loading the map")) };
        button(row, "start", "Start", "main");
        if let Some(f) = &g.fight.foe {
            text(row, "span", "ovr-train-foes", &format!("Against {}", f.name));
        }
        if self.setup.against.is_none() {
            button(row, "others", "Another", "").insert_adjacent_html("afterbegin", icons::SHUFFLE).unwrap_or_default();
        }
    }
    pub(super) fn show_farm_result(&self, p: &Element) {
        let Some(g) = &self.farm.round else { return };
        let c = &g.count;
        text(p, "h2", "", &format!("{} of {} last hits", c.last_hits, c.possible()));
        if !g.practice() && !g.fight.me.lives() {
            text(p, "p", "bad", &format!("You died in wave {}.", g.wave()));
        }
        let facts = add(p, "div", "ovr-train-facts");
        let fact = |v: String, name: &str| {
            let e = add(&facts, "div", "");
            text(&e, "b", "", &v);
            text(&e, "span", "", name);
        };
        fact(format!("{:.0}", c.gold), "gold");
        fact(c.hits().to_string(), if c.hits() == 1 { "hit taken" } else { "hits taken" });
        fact(format!("{:.0}", c.score()), &format!("gold, less {HIT_COST:.0} for each hit"));
        fact(c.shots_dodged.to_string(), if c.shots_dodged == 1 { "shot dodged" } else { "shots dodged" });
        let worst = c.worst();
        if !worst.is_empty() {
            text(p, "p", "ovr-train-worst", &worst);
        }
        let row = add(p, "div", "ovr-train-go");
        button(&row, "again", "Again", "main").insert_adjacent_html("afterbegin", icons::AGAIN).unwrap_or_default();
        if self.setup.against.is_none() {
            button(&row, "others", "New enemy", "").insert_adjacent_html("afterbegin", icons::SHUFFLE).unwrap_or_default();
        }
        button(&row, "setup", "Change the round", "");
    }
    /// For tests: how the round stands, and where in the picture every enemy is that can be clicked.
    pub(super) fn farm_stats(&self) -> JsValue {
        let (Some(g), Some(w)) = (&self.farm.round, &self.world) else { return JsValue::NULL };
        let n = |v: f64| JsValue::from(v);
        let row = |v: &[f64]| v.iter().copied().map(JsValue::from).collect::<js_sys::Array>();
        let pixel = |at: At| w.pixel(&self.camera, at).unwrap_or([-1.; 2]);
        let minions: js_sys::Array = g
            .fight
            .minions
            .iter()
            .filter(|m| m.lives())
            .map(|m| (m, pixel(m.at(g.shown()))))
            .map(|(m, p)| row(&[m.id.into(), u8::from(m.red).into(), m.hp, p[0], p[1]]))
            .collect();
        let shots: js_sys::Array =
            g.under.iter().filter(|u| u.threat).map(|u| row(&[u.live.begins, u.live.turn(), u.live.beside(g.fight.me.walk.at).0])).collect();
        let (c, me) = (&g.count, pixel(g.fight.me.walk.at));
        let foe = g.fight.foe.as_ref().filter(|f| f.lives()).map_or([-1.; 2], |f| pixel(f.walk.at));
        crate::object(&[
            ("range", self.hands.shows_range().into()),
            ("order", n(match g.fight.me.order { Order::Attack(w) => w.into(), Order::Go(_) => -1., Order::Sweep(_) => -2., Order::Stand => -3. })),
            ("swings", n(g.fight.me.swings.iter().filter(|s| s.stopped.is_none()).count() as f64)),
            ("swingOn", n(g.fight.me.swings.last().map_or(-1., |s| s.on.into()))),
            ("coins", n(self.sound.coins_began().into())),
            ("dodged", n(c.shots_dodged.into())),
            ("t", n(g.now())),
            ("playing", (self.phase == Phase::Playing).into()),
            ("lastHits", n(c.last_hits.into())),
            ("missed", n(c.missed().into())),
            ("hits", n(c.hits().into())),
            ("gold", n(c.gold)),
            ("ad", n(g.fight.me.body.arm.ad)),
            ("reach", n(g.fight.me.reach(48.))),
            ("rests", n(g.fight.me.rests(g.now()))),
            ("hp", n(g.fight.me.hp)),
            ("me", row(&me).into()),
            ("foe", row(&foe).into()),
            ("along", row(&[g.fight.me.walk.at, g.fight.foe.as_ref().map_or([0.; 2], |f| f.walk.at)].map(ovr_train::fight::how_far)).into()),
            ("turrets", g.fight.turrets.iter().map(|t| (t, pixel(t.at))).map(|(t, p)| row(&[t.hp, p[0], p[1], t.target().map_or(-1., f64::from)])).collect::<js_sys::Array>().into()),
            ("levels", row(&std::iter::once(&g.fight.me).chain(&g.fight.foe).flat_map(|l| [f64::from(l.level), l.xp]).collect::<Vec<_>>()).into()),
            ("spells", g.spells().iter().map(|s| row(&[s.slot.into(), s.rank.into(), s.left])).collect::<js_sys::Array>().into()),
            ("minions", minions.into()),
            ("shots", shots.into()),
            ("sounds", row(&self.farm.attacks.noise.stats().map(f64::from)).into()),
        ])
    }
}
