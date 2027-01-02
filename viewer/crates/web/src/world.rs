//! The 3D picture: draws a moment with the bars over it. Models and map come from a pack of files where the page has one; whatever it lacks, or
//! everything without one, is `ovr_own`.
use crate::dom::*;
use ovr_motion::eye::Camera3;
use crate::helpers::{self, Desk, Ground, Now, Paper, Switches};
use ovr_player::calm::{busy, Rank};
use ovr_player::places::Places;
use ovr_player::room::Room;
use crate::paint::small::{Dark, DARK};
use crate::load::{self, ahead, mark, Came, Pack};
use crate::over::{self, Bar, Float, Frame, Over, Resource, Side};
use crate::panel::Whose;
use crate::paint::{by_side, coach_is_red, player_team, team_colour, Painter, Sight, PING_MS};
use ovr_player::format::*;
use ovr_motion::thing_look;
use ovr_player::{floats, ChampionNow, Colours, Replay};
use ovr_render::{Options, Renderer, Target};
use ovr_scene::sight::Cover;
use ovr_scene::stage::{Drawn, Eye, Shape as Solid, Stage};
use ovr_own::figures::{self, Building as Own};
use ovr_scene::land::{Afar, Land, THINGS};
use ovr_scene::{Index, Thing, Timings};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlCanvasElement;

mod chromas;
pub mod farm;
pub mod live;

/// So long a number stays over a head.
const GOLD_MS: Ms = floats::GOLD.long();
const HIT_MS: Ms = if floats::HIT.long() > floats::CRIT.long() { floats::HIT.long() } else { floats::CRIT.long() };
const LEVEL_MS: Ms = 2200;
/// The spells over the bar of that champion.
pub type Chips<'a> = dyn Fn(&Painter, u8) -> Vec<over::Chip> + 'a;
/// Whose gold and damage are written over the heads.
pub struct Numbers<'a> {
    pub gold: Whose,
    pub damage: Whose,
    /// Who is meant by "own".
    pub me: Option<u8>,
    /// See `helpers::Now`.
    pub kept: Option<Team>,
    pub colours: Colours,
    pub helpers: &'a Switches,
    /// What lies fixed over the picture.
    pub panels: &'a [Room],
    /// Where one can walk; None: not here yet.
    pub floor: Option<&'a ovr_map::Floor>,
    /// What each player's champion pays with.
    pub resource: &'a dyn Fn(u8) -> Resource,
    /// The spells over a champion's bar, if they are not what the replay's viewer knows of them.
    pub chips: Option<&'a Chips<'a>>,
}
/// So long taking over what has arrived may take in one picture, in ms; the last step can go beyond.
const TEND_MS: f64 = 3.;
/// Bytes that go to the graphics card with a frame while somebody watches: models, and pictures with what they leave.
const UPLOAD: usize = 2 << 20;
/// With so many bytes waiting the card has enough to do for the next frames.
const ENOUGH: usize = 4 * UPLOAD;
/// So long the picture of a viewer that was closed is kept for the next one.
const PARKED_MS: i32 = 180_000;
/// So high over the ground a building has its bar while its model is not there.
const BUILDING_UP: f32 = 500.;
/// What the names of our own models begin with.
const OWN: &str = "own/";

fn own_building(b: &Building) -> Option<String> {
    let kind = match b.kind {
        BuildingKind::Fountain | BuildingKind::Core => return None,
        BuildingKind::Crystal => Own::Inhibitor,
        // (the replay names the towers of the nexus so)
        _ => Own::Turret,
    };
    Some(figures::building(kind, b.team == Team::Red))
}
/// A building where the replay says one stands, looking to the enemy's side.
fn own_thing(b: &Building, r: &Renderer) -> Option<Thing> {
    let [x, z] = b.at.map(f32::from);
    let turn = std::f32::consts::FRAC_PI_4 + if b.team == Team::Red { std::f32::consts::PI } else { 0. };
    Some(Thing { model: own_building(b)?, name: String::new(), at: [x, r.ground(x, z), z], turn, scale: 1. })
}

/// For which patch, and the numbers or why there are none.
type OfPatch = (String, Result<Timings, String>);
pub struct World {
    pub canvas: HtmlCanvasElement,
    pub renderer: Renderer,
    pub index: Rc<Index>,
    timings: Timings,
    /// Those of the installed game; `timings` are those of the replay's patch, if it is another.
    installed: Timings,
    /// `timings` are not those of the installed game.
    another: bool,
    /// The patch whose numbers are on their way, and what came.
    patch: Option<String>,
    numbers: Rc<RefCell<Option<OfPatch>>>,
    pub cover: Cover,
    /// What a team knows of the turrets.
    pub platings: ovr_motion::platings::Counter,
    crystals: ovr_motion::crystals::Memory,
    eyes: ovr_motion::Eyes,
    /// What the ground's darkness was last worked out for: tenth of a second, team, how much of the game was there.
    dark: Option<(i64, Team, bool, Ms)>,
    /// The same for the small map.
    small: Option<Dark>,
    camps: ovr_motion::camps::Camps,
    /// The map's buildings: they stand, shoot and fall as `ovr_motion` says.
    things: Vec<Thing>,
    /// None: everything is our own.
    pack: Option<Pack>,
    /// The pack's version as the page told it: its timings and looks are read once.
    version: Option<String>,
    only_webgl: bool,
    /// The champions' models of this game and of the one before: only they are kept, else memory grows with every game.
    games: [Vec<String>; 2],
    /// No picture was made yet.
    fresh: bool,
    /// The map is our own: its buildings stand where the replay says.
    own_map: bool,
    /// Files the pack could not give, and what stands in for each; None: nothing does.
    own: HashMap<String, Option<String>>,
    pub sparks: crate::sparks::Sparks,
    /// The player's own that the next picture shows, and only that one.
    pub clicked: Vec<ovr_motion::clicks::Click>,
    failed: HashSet<String>,
    chromas: chromas::List,
    /// Files that could not be had, for the user.
    pub lost: Vec<String>,
    pub stage: Stage,
    /// Milliseconds of the last picture: deciding who does what, making it.
    pub ms: [f64; 2],
    /// Pairs of champions whose bars and words cover each other.
    pub covered: std::cell::Cell<u32>,
    /// What the champions' names, bars and spells took in the last picture.
    pub champions: RefCell<Vec<ovr_player::room::Room>>,
    /// The spells over the champions' bars in the last picture, in pixels of the canvas.
    pub icons: RefCell<Vec<ovr_player::above::Icon>>,
    /// Which of them has its tooltip open.
    pub open: std::cell::Cell<Option<(u8, u8)>>,
    /// The health bars of units in the last picture: left, top, width, height.
    unit_bars: RefCell<HashMap<Who, [f64; 4]>>,
    /// Where the words over the picture are.
    places: Places,
    steps: helpers::Steps,
    /// Something was still missing in the last picture.
    loading: bool,
}

/// Of a place's two numbers: less is on the blue side.
const MIDDLE: f32 = 14_850.;
impl World {
    /// Err if there is no graphics card. If nothing can be read at the pack's address it is done without.
    pub async fn new(canvas: HtmlCanvasElement, pack: Option<Pack>, version: Option<String>, only_webgl: bool) -> Result<World, String> {
        // all at the same time, and the files first: the graphics card may keep the page busy
        let files = pack.clone().map(|p| (ahead(p.clone().get::<Index>("index")), ahead(p.clone().timings()), ahead(p.land())));
        if let Some(p) = pack.clone() {
            // (older packs don't have it: then the buildings come after the map)
            spawn_local(async move {
                if let Ok(t) = p.clone().get(THINGS).await {
                    p.set_things(t);
                }
            });
        }
        let size = (canvas.width().max(1), canvas.height().max(1));
        mark("asked", "card");
        let card = Renderer::new(Target::Canvas(canvas.clone()), size, Options { only_webgl, ..Default::default() });
        let card = ahead(async { card.await.inspect(|_| mark("taken", "card")) });
        let (mut lost, mut timings, mut land) = (vec![], Timings::default(), None);
        let mut there = None;
        if let (Some(p), Some((index, t, l))) = (pack, files) {
            match index.await {
                Ok(i) => {
                    p.set_index(Rc::new(i));
                    let (t, why) = t.await;
                    timings = t;
                    lost.extend(why);
                    land = l.await.map_err(|e| lost.push(e)).ok();
                    there = Some(p);
                }
                // (no list of what it has: no pack)
                Err(e) => lost.push(e),
            }
        }
        timings.characters.sort_by(|a, b| a.name.cmp(&b.name));
        let renderer = card.await?;
        let index = there.as_ref().map_or_else(Rc::default, Pack::index);
        let mut w = World { sparks: crate::sparks::Sparks::new(there.as_ref().map(Pack::address)), clicked: vec![], canvas, renderer, index, installed: timings.clone(), timings, another: false, patch: None, numbers: Rc::default(), own_map: land.is_none(), own: HashMap::new(), cover: Cover::default(), eyes: Default::default(), dark: None, small: None, platings: Default::default(), crystals: Default::default(), camps: Default::default(), things: vec![], unit_bars: RefCell::default(), places: Places::default(), steps: Default::default(), loading: false, pack: there, version, only_webgl, games: Default::default(), fresh: true, failed: HashSet::new(), chromas: Rc::default(), lost, stage: Stage::default(), ms: [0.; 2], covered: Default::default(), champions: RefCell::default(), icons: RefCell::default(), open: Default::default() };
        let (land, file) = match land {
            Some((x, file)) => (x.land, Some((file, [x.vertices, x.indices]))),
            None => (Land { terrain: ovr_own::rift::terrain(), finer: vec![] }, None),
        };
        w.things = land.terrain.things.clone();
        w.cover = Cover::new(&land.terrain.ground);
        match file {
            Some((file, at)) => w.renderer.set_land_from(land, at.clone().map(|a| a.len()), &|what, from, to| file.copy(at[what].start + from, to)),
            None => w.renderer.set_land(land),
        }
        mark("taken", "ground");
        w.renderer.show_things(|_| false);
        Ok(w)
    }
    /// The models of this game. Those of others go when there are many.
    pub fn prepare(&mut self, r: &Replay, colours: Colours) {
        // (who is on which side changes with the game)
        self.own.clear();
        if self.own_map {
            self.things = r.tables().map_or(vec![], |t| t.buildings.iter().filter_map(|b| own_thing(b, &self.renderer)).collect());
        }
        let Some(p) = &self.pack else { return };
        if let Some(m) = r.meta() {
            if self.installed.are_of(&m.patch) {
                // (asked so, for those without areas are of the installed patch too)
                if std::mem::take(&mut self.another) {
                    (self.timings, self.patch) = (self.installed.clone(), None);
                }
            } else if !self.timings.are_of(&m.patch) && self.patch.as_ref() != Some(&m.patch) {
                self.another = true;
                // until its own have arrived, and if there are none: better no areas than those of another patch (`helpers::told` says so)
                (self.timings, self.patch) = (self.installed.without_areas(), Some(m.patch.clone()));
                let (to, patch, p) = (self.numbers.clone(), m.patch.clone(), p.clone());
                spawn_local(async move {
                    let t = p.timings_of(&patch).await;
                    *to.borrow_mut() = Some((patch, t));
                });
            }
        }
        let mine = of_game(p, r, colours);
        // (the same game may be prepared twice)
        if !mine.is_empty() && mine != self.games[0] {
            let before = std::mem::replace(&mut self.games[0], mine);
            self.games[1] = before;
            let games = &self.games;
            let keep = |n: &str| !chromas::worn(n) || games.iter().flatten().any(|m| m == n);
            self.renderer.keep_models(keep);
            p.keep(keep);
        }
    }
    /// Takes over what has arrived, asks for more. True while something is still missing.
    fn tend(&mut self, camera: &Camera3) -> bool {
        let waiting = self.renderer.stats().waiting > 0;
        let Some(p) = &self.pack else { return waiting };
        // (of another game, if the user has opened one meanwhile)
        if let Some((patch, t)) = self.numbers.take().filter(|x| self.patch.as_ref() == Some(&x.0)) {
            self.patch = None;
            match t {
                Ok(t) => self.timings = t.as_tall_as(&self.installed),
                Err(e) => self.lost.push(format!("{}: {e}", ovr_scene::timings_of(&patch))),
            }
        }
        let (began, mut sent) = (now(), 0);
        let mut later = vec![];
        while let Some((rank, name, x)) = p.next() {
            // (what the card cannot take yet stays packed, outside of WebAssembly)
            if matches!(&x, Ok(x) if x.is_finer(&name)) && self.renderer.waiting() > ENOUGH {
                later.push((rank, name, x));
                continue;
            }
            // the first picture has everybody who is there by then; later ones go on moving
            let hurry = self.fresh && rank < load::VIEW;
            match x {
                Ok(x @ (Came::Packed(_) | Came::Begun(_))) => {
                    let x = x.unpack(&name, || hurry || now() - began < TEND_MS);
                    p.back((rank, name, x));
                }
                // (a model goes to the card in one piece: only where there is time left)
                Ok(x @ Came::Model(_)) if !hurry && now() - began > TEND_MS / 3. => {
                    p.back((rank, name, Ok(x)));
                    break;
                }
                Ok(Came::Model(m)) => {
                    let bytes = m.vertices.len() + m.indices.len();
                    if !hurry && sent > 0 && sent + bytes > UPLOAD / 2 {
                        p.back((rank, name, Ok(Came::Model(m))));
                        break;
                    }
                    sent += bytes;
                    self.renderer.add_model(&name, *m);
                    mark("taken", &name);
                }
                Ok(Came::Finer(n, t)) => {
                    self.renderer.add_finer(n, t);
                    mark("taken", &name);
                }
                Err(e) => {
                    mark("failed", &name);
                    self.lost.push(format!("{name}: {e}"));
                    // a skin that cannot be had: the champion's usual one instead
                    if self.index.champions.iter().any(|c| c.1 != 0 && c.2 == name) {
                        Rc::make_mut(&mut self.index).without(|m| m == name);
                        p.set_index(self.index.clone());
                    }
                    self.failed.insert(name);
                }
            }
            if !hurry && now() - began > TEND_MS {
                break;
            }
        }
        later.into_iter().for_each(|x| p.back(x));
        if !self.fresh {
            self.renderer.upload_at_most(UPLOAD.saturating_sub(sent).max(UPLOAD / 8));
        }
        let lacking = self.renderer.lacking(camera.at);
        p.want_finer(&lacking, !camera.far_away());
        p.send();
        waiting || p.busy() || self.patch.is_some()
    }
    pub fn timings(&self) -> &Timings {
        &self.timings
    }
    pub fn eye(&self, c: &Camera3) -> Eye {
        // the ground around the middle, so that a step in it doesn't jerk the picture
        let around = [[0., 0.], [500., 0.], [-500., 0.], [0., 500.], [0., -500.]];
        let h = around.iter().map(|d| self.renderer.ground(c.at[0] + d[0], c.at[1] + d[1])).sum::<f32>() / around.len() as f32;
        c.eye(h)
    }
    /// True if there is more to come and the picture should be made again.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, r: &Replay, t: f64, camera: &Camera3, along: Along, sight: Sight, numbers: &Numbers, painter: &Painter, size: (f64, f64, f64)) -> Result<bool, JsValue> {
        let began = now();
        let more = self.tend(camera);
        if std::mem::replace(&mut self.loading, more) || more {
            self.places.arriving(t);
        }
        // (the models first)
        let more = self.sparks.tend(&mut self.renderer, r, more, numbers.helpers.on("effects")) || more;
        self.darken(r, t, sight, numbers.me);
        self.time_units(r, t);
        let mut places = std::mem::take(&mut self.places);
        places.panels(t, numbers.panels);
        // (while files arrive bodies and bars still get their size: then it is not worth looking back)
        let reach = self.reach(camera, size);
        let steps = places.steps(t, [size.0, size.1], |s| more || self.quiet(r, s, camera, along, sight.team(), numbers, reach));
        self.places = places;
        helpers::desk::measure_anew();
        for s in steps {
            self.step(r, s, t, camera, along, sight, numbers, painter, size, reach)?;
        }
        let (renderer, own) = (&self.renderer, &self.own);
        let view = sight.team();
        let eye = self.eye(camera);
        let px = pixel_size(&eye, size.1);
        let (eyes, cover) = (&self.eyes, &self.cover);
        let lit = |team: Team, t: f64, at: [f64; 2]| eyes.lit(r, cover, team, t, at);
        let land = helpers::Land { open: &|a, b| numbers.floor.is_none_or(|f| f.open(a, b)), lit: &lit };
        let step = self.steps.at(r, &self.timings, numbers.me, numbers.helpers, t, &land);
        let labels = self.steps.labels(r, &self.timings, numbers.me, numbers.helpers, t, &land);
        let at = Now { replay: r, t, me: numbers.me, kept: numbers.kept, colours: numbers.colours, on: numbers.helpers, px, timings: &self.timings, cover: &self.cover, lit: &lit, step };
        let how = ovr_motion::Options {
            timings: &self.timings,
            index: &self.index,
            model: &|m| renderer.model(m).or_else(|| renderer.model(own.get(m)?.as_deref()?)),
            things: &self.things,
            ground: &|x, z| renderer.ground(x, z),
            view,
            follow: None,
            colours: numbers.colours,
            bare: &helpers::taken(&at),
            lit: &|t, at| view.is_some_and(|v| lit(v, t, at)),
        };
        let mut stage = ovr_motion::stage_with(r, t, &how, numbers.helpers.areas(), numbers.helpers.on(helpers::HIT_RINGS));
        // (the team whose eyes these are)
        let ours = view.or(numbers.me.map(player_team));
        ovr_motion::wards::rings(r, t, ours, &mut stage);
        ovr_motion::platings::broken(r, t, &|n| self.platings.health(r, cover, view, n, t), &mut stage);
        let champions = r.champions(t);
        let busy = numbers.me.map_or(0., |me| busy(&champions, me));
        if eye.distance < 7000. {
            let broke = |n: usize| self.platings.broke(r, cover, view, n, t, ovr_motion::breaks::LONG);
            self.sparks.add(&self.renderer, r, t, &how, numbers.me, busy, &broke, &mut stage);
        }
        self.sparks.clicks(&self.renderer, &std::mem::take(&mut self.clicked), t, &mut stage);
        // (after the splinters: what is only remembered does not burst)
        let more = self.crystals.remembered(r, t, &how, cover, &mut stage) || more;
        let mut ground = Ground::default();
        let draws = numbers.me.filter(|_| numbers.helpers.on(helpers::MARKS)).into_iter().flat_map(|me| r.draws(Some(me), t as Ms));
        ground.at(Rank::Danger).extend(draws.filter_map(|d| coach_shape(d, coach_is_red(r, numbers.me, numbers.colours))));
        helpers::shapes(&at, &mut ground);
        let lens = self.renderer.view(&eye);
        let there = |[x, y]: [f32; 2]| {
            let p = lens.pixel([x, self.renderer.ground(x, y), y].into());
            p.is_some_and(|p| (0. ..size.0 * size.2).contains(&(p[0] as f64)) && (0. ..size.1 * size.2).contains(&(p[1] as f64)))
        };
        stage.shapes.extend(ground.settle(busy, there));
        if let Some(p) = &self.pack {
            want_actors(p, &stage, camera);
            // (before the game is there nobody knows whose it is, and so in which colours)
            if r.meta().is_some() {
                want_things(p, &self.things, numbers.colours, camera);
            }
        }
        self.stand_in(numbers.colours, r, t, &mut stage);
        if let Some(ours) = ours {
            ovr_motion::brush::see_through(&mut stage.actors, &self.cover, ours, |id| ovr_motion::brush::left(r, ours, id, t), || {
                ovr_motion::brush::opens(r, &self.cover, ours, t, ovr_motion::watchers(r, &self.cover, ours, t))
            });
        }
        let decided = now();
        self.renderer.draw(&stage, &eye);
        self.stage = stage;
        let desk = self.overlay(r, t, &eye, &champions, sight, numbers, painter, size, (&labels, step), camera.follow, busy)?;
        desk.draw(painter.ctx(), &mut self.places, t)?;
        if std::mem::take(&mut self.fresh) {
            mark("taken", "first picture");
            self.pack.iter().for_each(Pack::no_longer_idle);
        }
        self.ms = [decided - began, now() - decided];
        // (what was taken over last may still wait for the graphics card: while the game stands still nobody else asks for another picture)
        Ok(more || self.renderer.stats().waiting > 0)
    }
    /// The camera as it was at `t`, a little before `now`.
    fn camera_at(camera: &Camera3, along: Along, t: f64, now: f64) -> Camera3 {
        let mut camera = camera.clone();
        if let Some((a, b)) = along(t).zip(along(now)) {
            (0..2).for_each(|i| camera.at[i] += (a[i] - b[i]) as f32);
        }
        camera
    }
    /// So far from the middle of the picture something can be of which a bar or a number is in it.
    fn reach(&self, camera: &Camera3, (w, h, ratio): (f64, f64, f64)) -> f64 {
        /// Bars and numbers stand higher than what they belong to, and are drawn a little beyond the edge too.
        const MORE: f64 = 900.;
        let eye = self.eye(camera);
        let far = |p: [f64; 2]| {
            let at = self.renderer.unproject(&eye, p.map(|v| (v * ratio) as f32))?;
            Some(f64::from((at[0] - camera.at[0]).hypot(at[2] - camera.at[1])))
        };
        // (an edge that looks past the ground: everything)
        [[0., 0.], [w, 0.], [w, h], [0., h]].into_iter().map(|p| far(p).unwrap_or(f64::INFINITY)).fold(0., f64::max) + MORE
    }
    /// Is no number that rises in the picture at `t`?
    #[allow(clippy::too_many_arguments)]
    fn quiet(&self, r: &Replay, t: f64, camera: &Camera3, along: Along, team: Option<Team>, n: &Numbers, reach: f64) -> bool {
        let champions = r.champions(t);
        let middle = along(t).unwrap_or(camera.at.map(f64::from));
        let near = |at: Option<[f64; 2]>| at.is_some_and(|at| (at[0] - middle[0]).hypot(at[1] - middle[1]) < reach);
        let of = |p: Who| r.whereabouts(p, t);
        let hits = match n.damage {
            Whose::Nobody => None,
            Whose::Own => n.me.map(Some),
            Whose::All => Some(None),
        };
        let who = match n.gold {
            Whose::Nobody => 0..0,
            Whose::Own => n.me.map_or(0..0, |p| p..p + 1),
            Whose::All => 0..PLAYERS as u8,
        };
        !hits.into_iter().any(|me| r.numbers(t, HIT_MS, team, me, |_| true).any(|h| near(of(h.to))))
            && !(n.helpers.on(helpers::LEVELS) && r.levels(&champions, t, LEVEL_MS, |_| true).iter().any(|l| near(of(l.0.into()))))
            && !who.into_iter().any(|p| r.gold_for(team, p, t, GOLD_MS).iter().any(|g| near(r.paid_at(team, g).or_else(|| of(p.into())))))
    }
    /// Decides at `t` where the words stand, for the pictures after it: `now`. Nothing of it stays on the picture.
    #[allow(clippy::too_many_arguments)]
    fn step(&mut self, r: &Replay, t: f64, now: f64, camera: &Camera3, along: Along, sight: Sight, numbers: &Numbers, painter: &Painter, size: (f64, f64, f64), reach: f64) -> Result<(), JsValue> {
        let champions = r.champions(t);
        let camera = Self::camera_at(camera, along, t, now);
        let eye = self.eye(&camera);
        let view = sight.team();
        let mut stage = {
            let (renderer, own) = (&self.renderer, &self.own);
            let how = ovr_motion::Options {
                timings: &self.timings,
                index: &self.index,
                model: &|m| renderer.model(m).or_else(|| renderer.model(own.get(m)?.as_deref()?)),
                things: &self.things,
                ground: &|x, z| renderer.ground(x, z),
                view,
                follow: None,
                colours: numbers.colours,
                bare: &[],
                lit: &|t, at| view.is_some_and(|v| self.eyes.lit(r, &self.cover, v, t, at)),
            };
            // (nobody sees them: what they do is not worked out)
            ovr_motion::bodies(r, t, &how, &|at| (at[0] - camera.at[0] as f64).hypot(at[1] - camera.at[1] as f64) < reach)
        };
        self.stand_in(numbers.colours, r, t, &mut stage);
        self.stage = stage;
        let busy = numbers.me.map_or(0., |me| busy(&champions, me));
        let (eyes, cover) = (&self.eyes, &self.cover);
        let lit = |team: Team, t: f64, at: [f64; 2]| eyes.lit(r, cover, team, t, at);
        let land = helpers::Land { open: &|a, b| numbers.floor.is_none_or(|f| f.open(a, b)), lit: &lit };
        let step = self.steps.at(r, &self.timings, numbers.me, numbers.helpers, t, &land);
        let labels = self.steps.labels(r, &self.timings, numbers.me, numbers.helpers, t, &land);
        let desk = painter.aside(|| self.overlay(r, t, &eye, &champions, sight, numbers, painter, size, (&labels, step), camera.follow, busy))?;
        desk.step(&mut self.places, t);
        Ok(())
    }
    /// Bars, numbers and words over the picture. What the desk has is not drawn yet.
    #[allow(clippy::too_many_arguments)]
    fn overlay(&self, r: &Replay, t: f64, eye: &Eye, champions: &[ChampionNow], sight: Sight, numbers: &Numbers, painter: &Painter, size: (f64, f64, f64), (labels, step): (&[helpers::under::Label], Step), follow: Option<u8>, busy: f64) -> Result<Desk, JsValue> {
        let desk = Desk::new([size.0, size.1], numbers.panels, busy);
        painter.ctx().set_transform(size.2, 0., 0., size.2, 0., 0.)?;
        painter.ctx().clear_rect(0., 0., size.0, size.1);
        let lens = self.renderer.view(eye);
        // (how large things are drawn, and where a place is in the picture)
        let k = (size.1 / 1080.).max(1.) * (2600. / eye.distance as f64).clamp(0.6, 1.);
        let px = pixel_size(eye, size.1);
        let pixel = |at: [f64; 2], up: f32| {
            let [x, z] = at.map(|v| v as f32);
            let p = lens.pixel([x, self.renderer.ground(x, z) + up, z].into())?.map(|v| v as f64 / size.2);
            (p[0] > -60. && p[1] > -60. && p[0] < size.0 + 60. && p[1] < size.1 + 60.).then_some(p)
        };
        self.bars(r, t, sight, eye, champions, painter, size, &desk, numbers, labels, follow)?;
        self.numbers(r, t, eye, champions, painter, size, sight.team(), numbers, &desk);
        if eye.distance < 7000. {
            let paper = Paper {
                ctx: painter.ctx(),
                k,
                pixel: &pixel,
                bar: &|id| self.unit_bars.borrow().get(&id).copied(),
                desk: &desk,
            };
            let lit = |team: Team, t: f64, at: [f64; 2]| self.eyes.lit(r, &self.cover, team, t, at);
            helpers::write(&Now { replay: r, t, me: numbers.me, kept: numbers.kept, colours: numbers.colours, on: numbers.helpers, px, timings: &self.timings, cover: &self.cover, lit: &lit, step }, &paper)?;
        }
        Ok(desk)
    }
    /// Whoever the files say nothing about gets numbers of our own.
    fn time_units(&mut self, r: &Replay, t: f64) {
        let mut add = |name: String| {
            if let (false, Err(i)) = (name.is_empty(), self.timings.characters.binary_search_by(|c| c.name.cmp(&name))) {
                self.timings.characters.insert(i, figures::timing(&name));
            }
        };
        if self.pack.is_none() {
            add("turret".into());
            r.meta().iter().flat_map(|m| &m.players).for_each(|p| add(p.champion.to_lowercase()));
            r.units(t).for_each(|u| add(ovr_motion::unit_name(u.unit)));
        }
    }
    /// Gives those whose model cannot be had one of our own.
    fn stand_in(&mut self, colours: Colours, r: &Replay, t: f64, stage: &mut Stage) {
        for a in &mut stage.actors {
            // (a pack made before there were each side's own bodies in the colour of the other)
            if let Some(like) = Some(&a.model).filter(|m| self.failed.contains(*m)).and_then(|m| ovr_motion::in_its_place(m)) {
                self.pack.iter().for_each(|p| p.want(&like, load::SOON));
                a.model = like;
            }
            let lost = self.pack.is_none() || self.failed.contains(&a.model);
            if !lost && !a.model.starts_with(OWN) || self.renderer.has_model(&a.model) {
                continue;
            }
            let own = if a.model.starts_with(OWN) {
                Some(a.model.clone())
            } else if a.id < PLAYERS as u32 {
                r.meta().and_then(|m| m.players.get(a.id as usize)).map(|p| figures::champion(&p.champion, colours.shown(player_team(a.id as u8)) == Team::Red))
            } else if let Some(u) = r.unit_body(a.id, t).map(|b| b.u) {
                figures::unit(&ovr_motion::unit_look(u, colours), (u.team != Team::Neutral).then_some(colours.shown(u.team) == Team::Red))
            } else {
                let b = r.tables().and_then(|t| t.buildings.iter().find(|b| b.id == a.id));
                b.and_then(own_building).map(|m| thing_look(&m, colours).into_owned())
            };
            if let Some(name) = &own {
                if !self.renderer.has_model(name) {
                    if let Some(m) = figures::model(name) {
                        self.renderer.add_model(name, m);
                    }
                }
            }
            let file = std::mem::replace(&mut a.model, own.clone().unwrap_or_default());
            if !file.starts_with(OWN) {
                self.own.insert(file, own);
            }
        }
        // nothing to draw: nobody should see it (what a spell leaves behind to work with)
        stage.actors.retain(|a| !a.model.is_empty());
    }
    /// Another game comes: the darkness has to be worked out again.
    pub fn forget(&mut self) {
        self.dark = Some((-1, Team::Neutral, false, 0));
        self.eyes.forget();
        self.platings.forget();
        self.crystals.forget();
        self.camps.forget();
        self.places.clear();
    }
    /// While time stands the words are where they were going.
    pub fn paused(&mut self, yes: bool) {
        self.places.paused = yes;
    }
    /// A jump, or somebody else is followed: the words find their places anew.
    pub fn jumped(&mut self) {
        self.places.clear();
    }
    /// The ground that the chosen team doesn't see gets dark, and the brush opens around its own and the enemies it sees; reckoned ten times
    /// a second. With both teams' eyes nothing is dark, and the brush opens for the team of `me`.
    fn darken(&mut self, r: &Replay, t: f64, sight: Sight, me: Option<u8>) {
        let chosen = sight.team();
        let now = chosen.or(me.map(player_team)).map(|team| ((t / 100.).floor() as i64, team, chosen.is_some(), r.loaded()));
        if now == self.dark || self.cover.side() == 0 {
            return;
        }
        self.dark = now;
        let Some((_, team, ..)) = now else {
            self.small = None;
            return self.renderer.set_vision(None, None, None);
        };
        // (as it is when that tenth begins: a jump into the middle of it has to show the same as playing up to there)
        let t = (t / 100.).floor() * 100.;
        let watchers = ovr_motion::watchers(r, &self.cover, team, t);
        let sharp = chosen.map(|_| self.cover.seen(&watchers));
        let seen = sharp.as_ref().map(|s| self.cover.soft(s));
        let shown = sharp.as_ref().map(|s| self.cover.shown(s));
        // (the same for the small map)
        let before = self.small.take();
        self.small = seen.as_ref().and_then(|s| Dark::new(before, &self.cover.shade(s, DARK), self.cover.side(), self.cover.place()).ok());
        let opens = ovr_motion::brush::opens(r, &self.cover, team, t, watchers);
        self.renderer.set_vision(seen.as_deref(), shown.as_deref(), Some(&self.cover.soft(&self.cover.opened(&opens))));
    }
    /// What the chosen team doesn't see, for the small map.
    pub fn dark(&self) -> Option<&Dark> {
        self.small.as_ref()
    }
    /// Of each building of the replay how many platings it has left, and of how many, as far as `team` can know.
    pub fn platings(&self, r: &Replay, team: Option<Team>, t: f64) -> Vec<Option<(usize, usize)>> {
        let all = r.buildings(t.max(0.) as Ms).count();
        (0..all).map(|n| self.platings.left(r, &self.timings, &self.cover, team, n, t)).collect()
    }
    /// The camps that `team` takes to be there.
    pub fn camps<'a>(&self, r: &'a Replay, team: Team, t: f64) -> Vec<&'a ovr_player::format::Camp> {
        self.camps.there(r, &self.cover, team, t)
    }
    /// Where each nexus stands.
    pub fn nexus(&self) -> Vec<(Team, [f64; 2])> {
        let of = |t: &Thing| (if t.at[0] + t.at[2] < MIDDLE { Team::Blue } else { Team::Red }, [t.at[0], t.at[2]].map(f64::from));
        self.things.iter().filter(|t| t.model.contains("/nexus")).map(of).collect()
    }
    #[allow(clippy::too_many_arguments)]
    fn bars(&self, r: &Replay, t: f64, sight: Sight, eye: &Eye, champions: &[ChampionNow], painter: &Painter, (w, h, ratio): (f64, f64, f64), desk: &Desk, &Numbers { me, helpers: on, panels, colours, resource, chips: own_chips, .. }: &Numbers, labels: &[helpers::under::Label], follow: Option<u8>) -> Result<(), JsValue> {
        let c = painter.ctx();
        let Some(m) = r.meta() else { return Ok(()) };
        // the bars keep their size when the camera comes nearer, as in the game; from far away they get smaller
        let far = (2600. / eye.distance as f64).clamp(0.45, 1.);
        let k = (h / 1080.).max(1.) * far;
        // the bars themselves as big as in the game
        let size = ovr_player::health::scale([w, h], ratio) / over::UNIT * far;
        let view = self.renderer.view(eye);
        // `tall`: of the bar, in pixels; `lifted`: a ward's bar stands at its place over the ground and no higher (its `healthBarFullParallax`)
        let place = |id: u32, tall: f64, lifted: bool| -> Option<[f64; 2]> {
            let a = self.stage.actors.iter().find(|a| a.id == id)?;
            let p = self.renderer.bar(a).unwrap_or([a.at[0], self.renderer.ground(a.at[0], a.at[1]) + 100., a.at[1]]);
            let mut p = view.pixel(p.into())?.map(|x| x as f64 / ratio);
            p[1] -= if lifted { self.renderer.bar_lift(a) as f64 * h * far } else { 0. } + tall;
            (p[0] > -80. && p[1] > -40. && p[0] < w + 80. && p[1] < h + 40.).then_some(p)
        };
        let aloft = |id: u32| {
            let a = self.stage.actors.iter().find(|a| a.id == id && a.lift > 0.)?;
            let p = self.renderer.bar(a)?;
            let [here, below] = [p, [p[0], p[1] - a.lift, p[2]]].map(|p| view.pixel(p.into()));
            Some((below?[1] - here?[1]) as f64 / ratio)
        };
        let aloft = |id: u32| aloft(id).unwrap_or(0.);
        let control: Vec<String> = champions
            .iter()
            .map(|c| {
                let mut v: Vec<_> = c.control.iter().map(|x| x.to_string()).collect();
                v.sort();
                v.dedup();
                v.join(", ")
            })
            .collect();
        let mut list: Vec<Over> = vec![];
        let mut unit_bars = self.unit_bars.borrow_mut();
        unit_bars.clear();
        if eye.distance < 7000. {
            for u in r.units(t) {
                use UnitKind::*;
                let plain = |frame, step| Bar::Plain { frame, lines: if step > 0. { over::every(step, u.hp_max) } else { vec![] } };
                // (a line at so much health, where the game's data names it)
                let buff = || u.unit.name.as_ref().is_some_and(|n| ["blue", "red"].iter().any(|b| n.to_lowercase().trim_start_matches("sru_").starts_with(b)));
                let bar = match u.unit.kind {
                    Melee | Caster | Siege | SmallMonster => plain(Frame::Small, 0.),
                    Super => plain(Frame::Medium, 0.),
                    Scuttle => plain(Frame::Monster, 500.),
                    Monster if !buff() => plain(Frame::Monster, 0.),
                    Monster | Dragon | Herald | Grub => plain(Frame::Monster, 1000.),
                    Baron => plain(Frame::Baron, 1000.),
                    WardTrinket | WardStealth | WardControl | WardFarsight => {
                        // (whether the game tells the other team how long it stands is not known)
                        let ours = sight.team().or(me.map(player_team)).is_none_or(|x| x == u.unit.team);
                        // (where it is in the picture, and a place as far beside it as it is large)
                        let sign = || {
                            use ovr_motion::wards::{signed, SIGN};
                            let [x, z] = (ours && signed(u.unit, me, t)).then(|| u.at.map(|v| v as f32))?;
                            let at = |east: f32| view.pixel([x + east, self.renderer.ground(x, z) + SIGN[0], z].into()).map(|p| p.map(|v| v as f64 / ratio));
                            let (a, b) = (at(0.)?, at(SIGN[1])?);
                            Some([a[0], a[1], (b[0] - a[0]).hypot(b[1] - a[1])])
                        };
                        Bar::Ward { left: r.ward_left(u.unit, t).filter(|_| ours), sign: sign() }
                    }
                    _ => continue,
                };
                // (what just died has no bar, as in the game)
                let [width, height] = over::plain_size(&bar, size);
                if let Some(at) = place(u.unit.id, over::stands(&bar, size), !matches!(bar, Bar::Ward { .. })).filter(|_| u.hp != Some(0)) {
                    unit_bars.insert(u.unit.id, [at[0].round() - width / 2., at[1].round(), width, height]);
                    list.push(Over { at, aloft: 0., side: side(colours, u.unit.team), hp: u.hp.zip(u.hp_max), reaches: r.reaches(u.unit.id, t, sight.team()), burst: None, bar });
                }
            }
            // (an inhibitor and a nexus have one while they can be attacked, as in the game)
            let has_bar = |b: &ovr_player::BuildingNow| match b.building.kind {
                BuildingKind::Fountain => false,
                BuildingKind::Crystal | BuildingKind::Core => r.is_open(b.building.id, t as Ms),
                _ => true,
            };
            for (n, b) in r.structures(t as Ms).enumerate().filter(|(_, b)| b.standing && b.building.hp_max.is_some() && has_bar(b)) {
                // (the tip of its bar points at the height the game's data has for it: as in three recorded frames with turrets)
                let [x, z] = b.building.at.map(f32::from);
                let bar = self.stage.actors.iter().find(|a| a.id == b.building.id).and_then(|a| self.renderer.bar(a));
                if let Some(p) = view.pixel(bar.unwrap_or([x, self.renderer.ground(x, z) + BUILDING_UP, z]).into()) {
                    let mut at = p.map(|v| v as f64 / ratio);
                    use BuildingKind::*;
                    // where a plating ends; without them what stands at the inhibitors and the nexus heals up to the next third
                    let platings = self.platings.left(r, &self.timings, &self.cover, sight.team(), n, t).and_then(|_| ovr_motion::platings::of(&self.timings, b.building.kind));
                    let lines = match b.building.kind {
                        _ if platings.is_some() => platings.map_or(vec![], |p| p.lines.iter().map(|l| f64::from(*l)).collect()),
                        Inhibitor | Nexus => over::every(b.building.hp_max.unwrap_or(0) as f64 / 3., b.building.hp_max),
                        _ => vec![],
                    };
                    // of an enemy's what the team saw last; what it loses out of their sight is not told
                    let hp = self.platings.health(r, &self.cover, sight.team(), n, t);
                    let told = (hp == b.hp).then_some(b.building.id);
                    let reaches = told.and_then(|id| r.reaches(id, t, sight.team()));
                    let burst = told.and_then(|id| r.burst(id, t, sight.team(), b.building.hp_max?));
                    let bar = Bar::Plain { frame: if b.building.kind == Crystal { Frame::Inhibitor } else { Frame::Turret }, lines };
                    at[1] -= over::stands(&bar, size);
                    if !matches!(b.building.kind, Crystal | Core) {
                        let Some(there) = over::held(&bar, size, at, h, panels) else { continue };
                        at = there;
                    }
                    list.push(Over { at, aloft: 0., side: side(colours, b.building.team), hp: hp.zip(b.building.hp_max), reaches, burst, bar });
                }
            }
        }
        let fights = helpers::above::fights(r, on, me, t as Ms);
        for (x, control) in champions.iter().zip(&control) {
            // from far away only the bars: with words they would be pushed far from their champions
            let words = eye.distance < 7000.;
            let back = x.dead.then(|| x.back.map_or("-".into(), |b| ((b as f64 - t) / 1000.).ceil().max(0.).to_string()));
            // a figure of our own is shared by many, and from far away nobody is recognised
            let own = self.stage.actors.iter().any(|a| a.id == x.player as u32 && a.model.starts_with(OWN));
            let face = if own || !words { painter.pictures.get(&painter.champion_icon(m, x.player)) } else { None };
            // (the one that is followed has them in the panel)
            let chips = if let Some(chips) = own_chips.filter(|_| words && !x.dead) { chips(painter, x.player) } else { fights.filter(|f| words && !x.dead && follow != Some(x.player) && helpers::above::shown(on, f.0, x.player)).map_or(vec![], |f| helpers::above::chips(r, m, painter, self.open.get(), f, x.player, t as Ms)) };
            let bar = Bar::Champion { face, name: if words { &m.players[x.player as usize].name } else { "" }, level: x.level, mana: x.mana.zip(x.mana_max), resource: resource(x.player), shield: x.shield.unwrap_or(0), control: if words { control } else { "" }, back, recall: x.recall.map(|r| r.0), chips };
            let Some(at) = place(x.player as u32, over::stands(&bar, size), true) else { continue };
            if follow == Some(x.player) && !x.dead && words {
                // (in steps, so that what stands beside it does not move with every little change)
                let [x, y] = at;
                let step = |v: f64, up: bool| if up { (v / 8.).ceil() * 8. } else { (v / 8.).floor() * 8. };
                let s = size;
                desk.follow([step(x - 70. * s, false), step(y - 35. * s, false), step(x + 70. * s, true), step(y + 28. * s, true)]);
            }
            list.push(Over { at, aloft: aloft(x.player as u32), side: if colours.you(m.pov) != Some(x.player) { side(colours, player_team(x.player)) } else if colours.is_green() { Side::OwnGreen } else { Side::Own }, hp: x.hp.zip(x.hp_max), reaches: r.reaches(x.player as Who, t, sight.team()), burst: None, bar });
        }
        // the nearer ones over the farther ones, also in the air
        list.sort_by(|a, b| matches!(a.bar, Bar::Champion { .. }).cmp(&matches!(b.bar, Bar::Champion { .. })).then((a.at[1] + a.aloft).total_cmp(&(b.at[1] + b.aloft))));
        let stand = over::stand(c, &list, size);
        // under all bars, and nowhere on those of champions
        if eye.distance < 7000. {
            let at = |p: u8| {
                let [x, z] = champions.iter().find(|c| c.player == p)?.at.map(|v| v as f32);
                view.pixel([x, self.renderer.ground(x, z), z].into()).map(|p| p.map(|v| v as f64 / ratio))
            };
            desk.take(helpers::under::draw(c, k, [w, h], panels, &stand, labels, at)?);
        }
        // whom a tower shoots at
        let ms = t as Ms;
        let lift = |p: Who| self.stage.actors.iter().find(|a| a.id == p).map_or(0., |a| a.lift);
        for b in r.buildings(t as Ms).filter(|b| b.standing) {
            let Some(x) = r.shot_at(&b, champions, sight.team(), ms) else { continue };
            let [bx, bz] = b.building.at.map(f32::from);
            let [cx, cz] = x.at.map(|v| v as f32);
            let ends = [[bx, self.renderer.ground(bx, bz) + 480., bz], [cx, self.renderer.ground(cx, cz) + 90. + lift(x.player.into()), cz]].map(|p| view.pixel(p.into()).map(|p| p.map(|v| v as f64 / ratio)));
            if let [Some(a), Some(b)] = ends {
                let strengths = ovr_motion::aims::strengths((bx - cx).hypot(bz - cz).into(), t);
                over::beam(c, [a, b], "255,95,45", &strengths, 1.6 * k)?;
            }
        }
        for g in r.pings_for(sight.team(), t, PING_MS) {
            let [x, z] = g.at.map(f32::from);
            let Some(p) = view.pixel([x, self.renderer.ground(x, z), z].into()).map(|p| p.map(|v| v as f64 / ratio)) else { continue };
            let past = ((t - g.t as f64) / PING_MS as f64).clamp(0., 1.);
            c.set_global_alpha(1. - past);
            over::ring(c, p, (10. + 22. * (past * 3. % 1.)) * k, team_colour(colours, player_team(g.by)), 2.5 * k)?;
            c.set_global_alpha(1.);
            // a kind without a name yet: the ring says it all
            if let Some(kind) = &g.kind {
                desk.of((g.t, g.by)).say(c, Rank::Number, kind, [p[0], p[1] - 40. * k], 14. * k, "#ece9e1", 1. - past);
            }
        }
        if !over::is_aside() {
            self.champions.replace(stand.clone());
        }
        let mut icons = vec![];
        let (covered, rooms) = over::paint(c, &list, size, stand, &mut icons)?;
        if !over::is_aside() {
            self.icons.replace(icons);
        }
        self.covered.set(covered);
        desk.take(rooms);
        for d in me.filter(|_| on.on(helpers::MARKS)).into_iter().flat_map(|me| r.draws(Some(me), t as Ms)).filter(|d| !d.text.is_empty()) {
            let at = match d.shape {
                Shape::Ring { at, r } => [at[0] as f32, at[1] as f32 - r as f32 - 60.],
                _ => continue,
            };
            if let Some(p) = view.pixel([at[0], self.renderer.ground(at[0], at[1]), at[1]].into()) {
                desk.say(c, Rank::Danger, d.text.clone(), p.map(|v| v as f64 / ratio), 15. * k.max(0.7), "#f3ead2", 1.);
            }
        }
        Ok(())
    }
    /// Gold, damage and new levels over the heads.
    #[allow(clippy::too_many_arguments)]
    fn numbers(&self, r: &Replay, t: f64, eye: &Eye, champions: &[ChampionNow], painter: &Painter, (w, h, ratio): (f64, f64, f64), team: Option<Team>, n: &Numbers, desk: &Desk) {
        if eye.distance > 7000. {
            return;
        }
        let k = (h / 1080.).max(1.) * (2600. / eye.distance as f64).clamp(0.6, 1.);
        let view = self.renderer.view(eye);
        let pixel = |at: [f64; 2], up: f32| -> Option<[f64; 2]> {
            let [x, z] = at.map(|v| v as f32);
            let p = view.pixel([x, self.renderer.ground(x, z) + up, z].into())?.map(|v| v as f64 / ratio);
            (p[0] > -60. && p[1] > -60. && p[0] < w + 60. && p[1] < h + 60.).then_some(p)
        };
        let of = |p: Who| champions.iter().find(|c| c.player as Who == p);
        // (who is thrown into the air takes along what floats over them)
        let lift = |p: Who| self.stage.actors.iter().find(|a| a.id == p).map_or(0., |a| a.lift);
        let mut list: Vec<Float> = vec![];

        let mine = |p: Who| n.me.map(Who::from) == Some(p);
        let of_whom = match n.damage {
            Whose::Nobody => None,
            Whose::Own => n.me.map(Some),
            Whose::All => Some(None),
        };
        let hits = of_whom.into_iter().flat_map(|me| r.numbers(t, HIT_MS, team, me, |w| self.stage.actors.iter().any(|a| a.id == w)));
        for hit in hits {
            let at = if (hit.to as usize) < PLAYERS { of(hit.to).map(|c| (c.at, 190. + lift(hit.to))) } else { r.whereabouts(hit.to, t).map(|p| (p, 110.)) };
            let Some(p) = at.and_then(|(p, up)| pixel(p, up)) else { continue };
            let taken = n.damage == Whose::All || mine(hit.to);
            let way = match (hit.crit, taken) {
                (false, false) => floats::HIT,
                (false, true) => floats::TAKEN,
                (true, false) => floats::CRIT,
                (true, true) => floats::CRIT_TAKEN,
            };
            let Some(f) = way.at(t - hit.t as f64) else { continue };
            // to the right and to the left in turn; which one depends on nothing but the hit
            let side = if (hit.t / 7 + hit.amount) % 2 == 0 { k } else { -k };
            let colour = match hit.kind {
                Hurt::Physical => "#ff8c34",
                Hurt::Magic => "#00b0f0",
                Hurt::True => "#ffffff",
            };
            let at = [p[0] + side * f.aside, p[1] - k * f.up];
            list.push(Float { id: ("hit", hit.t, hit.by, hit.to, hit.amount as i64), rise: f.rise * k, at, text: hit.amount.to_string(), colour, size: f.size * k, alpha: f.alpha, coin: false });
        }
        // (whom the team doesn't see is not there)
        let levels = if n.helpers.on(helpers::LEVELS) { r.levels(champions, t, LEVEL_MS, |w| self.stage.actors.iter().any(|a| a.id == w)) } else { vec![] };
        for (who, since, level) in levels {
            if let Some(p) = of(who.into()).and_then(|c| pixel(c.at, 330. + lift(who.into()))) {
                let (up, alpha) = risen((t - since as f64) / LEVEL_MS as f64);
                list.push(Float { id: ("level", since, who.into(), 0, level.into()), rise: (44. - up) * k, at: [p[0], p[1] - (40. + up) * k], text: format!("Level {level}"), colour: "#8fe3ff", size: 17. * k, alpha, coin: false });
            }
        }
        let who = match n.gold {
            Whose::Nobody => 0..0,
            Whose::Own => n.me.map_or(0..0, |p| p..p + 1),
            Whose::All => 0..PLAYERS as u8,
        };
        for p in who {
            // (those before them too: one that is over must not pull down the next)
            let all = r.gold_for(team, p, t, GOLD_MS + 400);
            for (i, g) in all.iter().enumerate().filter(|(_, g)| t - (g.t as f64) < GOLD_MS as f64) {
                // (from where the numbers of the damage begin)
                let up = if (g.on as usize) < PLAYERS { 190. } else { 110. };
                // (paid for something without a place, or out of sight: over the one who gets it)
                let Some(at) = r.paid_at(team, g).or_else(|| of(p as Who).map(|c| c.at)).and_then(|at| pixel(at, up)) else { continue };
                let Some(f) = floats::GOLD.at(t - g.t as f64) else { continue };
                let below = all[..i].iter().filter(|x| x.on == g.on && g.t - x.t < 400).count() as f64;
                let gold = (g.tenths as f64 / 10.).round();
                if gold != 0. {
                    let own = n.me == Some(p);
                    let at = [at[0], at[1] - (f.up - f.size * below) * k];
                    let text = format!("{}{gold}", if gold > 0. { "+" } else { "" });
                    let size = if own { f.size } else { f.size * 0.8 } * k;
                    list.push(Float { id: ("gold", g.t, p.into(), g.on, g.tenths.into()), rise: f.rise * k, at, text, colour: if own { "#fdd22e" } else { "#cfae5a" }, size, alpha: f.alpha, coin: true });
                }
            }
        }
        for f in list {
            desk.float(painter.ctx(), f);
        }
    }
    /// The building at a place on the canvas, by its number in the tables.
    pub fn building_at(&self, r: &Replay, t: f64, c: &Camera3, p: [f64; 2], ratio: f64) -> Option<usize> {
        let eye = self.eye(c);
        let view = self.renderer.view(&eye);
        let wide = 170. * 1080. / eye.distance as f64;
        r.buildings(t as Ms).enumerate().filter(|(_, b)| b.building.kind != BuildingKind::Fountain).find_map(|(i, b)| {
            let [x, z] = b.building.at.map(f32::from);
            let low = self.renderer.ground(x, z);
            let high = if b.building.kind == BuildingKind::Crystal { 260. } else { 560. };
            let at = |up: f32| view.pixel([x, low + up, z].into()).map(|p| p.map(|v| v as f64 / ratio));
            let (a, b) = (at(0.)?, at(high)?);
            // how far the pointer is from the line between its foot and its head
            let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let s = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1.)).clamp(0., 1.);
            ((q[0] - s * d[0]).hypot(q[1] - s * d[1]) < wide.max(6.)).then_some(i)
        })
    }
}
/// Where the camera goes along, at any time; None: it goes along with nobody.
pub type Along<'a> = &'a dyn Fn(f64) -> Option<[f64; 2]>;
/// Where to step to, as `helpers::Now` has it.
type Step = Option<([f64; 2], Option<[f64; 2]>)>;
/// How much of the ground a pixel is, in a picture so high.
fn pixel_size(eye: &Eye, high: f64) -> f64 {
    2. * eye.distance as f64 * (eye.fov as f64 / 2.).tan() / high.max(1.)
}
/// Asks for the models of whoever is on the stage, the nearest first.
fn want_actors(p: &Pack, stage: &Stage, camera: &Camera3) {
    for a in stage.actors.iter().filter(|a| !a.model.starts_with(OWN)) {
        let d = (a.at[0] - camera.at[0]).hypot(a.at[1] - camera.at[1]);
        let rank = if d < load::VIEW {
            d
        } else if a.id < PLAYERS as u32 {
            load::CHAMPION
        } else {
            load::SOON
        };
        p.want(&a.model, rank);
    }
}
/// Asks for the models of the buildings in view.
fn want_things(p: &Pack, things: &[Thing], colours: Colours, camera: &Camera3) {
    for t in things.iter().filter(|t| !t.model.starts_with(OWN)) {
        let d = (t.at[0] - camera.at[0]).hypot(t.at[2] - camera.at[1]);
        p.want(&thing_look(&t.model, colours), if d < load::VIEW { d } else { load::LATER });
    }
}
/// The champions of a game and the minions, asked for; gives the champions' models.
fn of_game(p: &Pack, r: &Replay, colours: Colours) -> Vec<String> {
    let index = p.index();
    let players = r.meta().map_or(&[][..], |m| &m.players);
    let list: Vec<String> = players.iter().filter_map(|x| Some(index.champion(&x.champion, x.skin.unwrap_or(0) as u32)?.to_string())).collect();
    list.iter().for_each(|m| p.want(m, load::CHAMPION));
    for kind in ["melee", "caster", "siege"] {
        for team in ["blue", "red"] {
            index.unit(&format!("{kind}_{team}")).into_iter().for_each(|m| p.want(&ovr_motion::minion_look(m, colours), load::SOON));
        }
    }
    list
}
/// Before there is a picture: asks for what will be in it.
pub fn look_ahead(p: &Pack, r: &Replay, t: f64, camera: &Camera3, colours: Colours) {
    let index = p.index();
    if r.meta().is_none() || index.champions.is_empty() {
        return;
    }
    of_game(p, r, colours);
    let how = ovr_motion::Options { timings: &Timings::default(), index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours, bare: &[], lit: &|_, _| false };
    want_actors(p, &ovr_motion::stage(r, t, &how), camera);
    want_things(p, &p.things(), colours, camera);
    p.send();
}

thread_local! {
    static PARKED: RefCell<Option<(World, i32)>> = const { RefCell::new(None) };
}
/// Keeps the picture of a viewer that goes away: a page often opens the next game right after, and then all of it is there.
pub fn park(w: World) {
    w.canvas.remove();
    if w.fresh {
        return;
    }
    let end = Closure::once_into_js(|| drop(PARKED.take()));
    let timer = window().set_timeout_with_callback_and_timeout_and_arguments_0(end.unchecked_ref(), PARKED_MS).unwrap_or(0);
    if let Some((_, old)) = PARKED.replace(Some((w, timer))) {
        window().clear_timeout_with_handle(old);
    }
}
/// Lets go of the one that was kept, now: another window shows the replay and needs the graphics card.
pub fn let_go() {
    if let Some((_, timer)) = PARKED.take() {
        window().clear_timeout_with_handle(timer);
    }
}
/// The one that was kept, if it is of the same pack and the graphics card still has it.
pub async fn unpark(address: Option<&str>, version: Option<&str>, only_webgl: bool) -> Option<World> {
    let (mut w, timer) = PARKED.take()?;
    window().clear_timeout_with_handle(timer);
    if w.pack.as_ref().map(Pack::address).as_deref() != address || w.version.as_deref() != version || w.only_webgl != only_webgl || !w.renderer.alive() || context_lost(&w.canvas) {
        return None;
    }
    if let Some(p) = w.pack.clone() {
        // (another pack may lie there by now)
        let mut now = p.get::<Index>("index").await.ok()?;
        // (ours lacks the skins that could not be had)
        now.without(|m| w.failed.contains(m));
        if now != *w.index {
            return None;
        }
    }
    w.forget();
    Some(w)
}
fn context_lost(c: &HtmlCanvasElement) -> bool {
    let Ok(Some(x)) = c.get_context("webgl2") else { return false };
    let lost = js_sys::Reflect::get(&x, &"isContextLost".into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok()?.call0(&x).ok());
    lost.is_some_and(|l| l.is_truthy())
}

/// Whose colours a team's bars have.
fn side(colours: Colours, team: Team) -> Side {
    match colours.shown(team) {
        Team::Blue => Side::Ally,
        Team::Red => Side::Enemy,
        Team::Neutral => Side::Neutral,
    }
}
/// How far a number has risen, in pixels, and how strong it still is. `age`: 0 to 1.
fn risen(age: f64) -> (f64, f64) {
    (44. * (1. - (1. - age).powi(2)), ((1. - age) / 0.35).min(1.))
}
fn coach_shape(d: &Draw, red: bool) -> Option<Drawn> {
    let c = match by_side(d.tone, red) {
        Tone::Go => [0.24, 0.86, 0.59],
        Tone::Danger => [1., 0.62, 0.2],
        Tone::Ours => [0.29, 0.64, 1.],
        Tone::Theirs => [1., 0.35, 0.37],
        Tone::Assumed => [0.79, 0.65, 1.],
        Tone::Plain => [0.95, 0.85, 0.55],
    };
    let (shape, alpha) = match d.shape {
        Shape::Ring { at, r } => (Solid::Disc { at: at.map(f32::from), radius: r as f32, inner: (1. - 14. / r.max(28) as f32).max(0.5), turn: 0., angle: std::f32::consts::PI }, 0.85),
        Shape::Line { from, to, half } => (Solid::Band { from: from.map(f32::from), to: to.map(f32::from), half: (half as f32).max(8.) }, if half > 0 { 0.35 } else { 0.8 }),
        Shape::Say => return None,
    };
    Some(Drawn { shape, colour: [c[0], c[1], c[2], alpha], glows: false, lit: 0. })
}
