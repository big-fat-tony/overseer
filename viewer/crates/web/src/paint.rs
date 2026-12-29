//! The map on the canvas.
use crate::dom::{document, now};
use crate::pictures::Pictures;
use ovr_map::RiftMap;
use ovr_player::format::*;
use ovr_player::{Camera, ChampionNow, Colours, Replay, UnitNow};
use std::cell::Cell;
use std::f64::consts::{PI, TAU};
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CanvasRenderingContext2d as Ctx, CanvasWindingRule, HtmlCanvasElement, Path2d};

pub mod small;
use small::{Dark, Small};

pub const BLUE: &str = "#4aa3ff";
pub const RED: &str = "#ff5a5f";
const NEUTRAL: &str = "#e0b050";
const INK: &str = "#0a0d11";
const TEXT: &str = "#ece9e1";
const FONT: &str = "Barlow, 'Segoe UI', system-ui, sans-serif";
/// How long a cast's letter and a ping stay.
const CAST_MS: Ms = 700;
pub const PING_MS: Ms = 2500;

pub fn team_colour(c: Colours, t: Team) -> &'static str {
    match c.shown(t) {
        Team::Blue => BLUE,
        Team::Red => RED,
        Team::Neutral => NEUTRAL,
    }
}
/// The player the coach speaks to is on the side that is shown red: nobody is followed, and the replay's own player is on the red side.
pub fn coach_is_red(r: &Replay, follow: Option<u8>, colours: Colours) -> bool {
    r.spoken_to(follow).is_some_and(|p| colours.shown(player_team(p)) == Team::Red)
}
/// "Ours" and "theirs" of the coach as what is shown blue and red.
pub fn by_side(t: Tone, red: bool) -> Tone {
    match t {
        Tone::Ours if red => Tone::Theirs,
        Tone::Theirs if red => Tone::Ours,
        t => t,
    }
}
pub fn player_team(p: u8) -> Team {
    if p < 5 {
        Team::Blue
    } else {
        Team::Red
    }
}

/// Whose eyes the map is seen with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sight {
    #[default]
    All,
    Team(Team),
}
impl Sight {
    /// None: everything is shown.
    pub fn team(self) -> Option<Team> {
        if let Sight::Team(t) = self { Some(t) } else { None }
    }
}

pub struct Ground {
    water: Path2d,
    brush: Path2d,
    walls: Path2d,
    /// The whole map drawn once, for the far view.
    far: HtmlCanvasElement,
}
/// A canvas nobody sees any more gives its pixels back now: the browser would keep them, megabytes each, until it next tidies up.
fn give_back(c: &HtmlCanvasElement) {
    c.set_width(0);
    c.set_height(0);
}
impl Drop for Ground {
    fn drop(&mut self) {
        give_back(&self.far);
    }
}
impl Drop for Painter {
    fn drop(&mut self) {
        give_back(&self.canvas);
    }
}
const FAR_PIXELS: f64 = 2048.;
const LOW: f64 = -120.;
const HIGH: f64 = 14_870.;
impl Ground {
    pub fn new(m: &RiftMap) -> Result<Ground, JsValue> {
        let path = |outlines: &[Vec<Point>]| -> Result<Path2d, JsValue> {
            let p = Path2d::new()?;
            for o in outlines {
                for (i, q) in o.iter().enumerate() {
                    let (x, y) = (q[0] as f64, q[1] as f64);
                    if i == 0 {
                        p.move_to(x, y)
                    } else {
                        p.line_to(x, y)
                    }
                }
                p.close_path();
            }
            Ok(p)
        };
        let far: HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
        far.set_width(FAR_PIXELS as u32);
        far.set_height(FAR_PIXELS as u32);
        let g = Ground { water: path(&m.water)?, brush: path(&m.brush)?, walls: path(&m.walls)?, far };
        let c = context(&g.far)?;
        let s = FAR_PIXELS / (HIGH - LOW);
        c.set_transform(s, 0., 0., -s, -LOW * s, HIGH * s)?;
        g.shapes(&c, 1. / s);
        Ok(g)
    }
    /// In map units; `px`: size of a pixel in them.
    fn shapes(&self, c: &Ctx, px: f64) {
        let odd = CanvasWindingRule::Evenodd;
        c.set_fill_style_str("#28332f");
        c.fill_rect(LOW, LOW, HIGH - LOW, HIGH - LOW);
        c.set_fill_style_str("#1f4654");
        c.fill_with_path_2d_and_winding(&self.water, odd);
        c.set_fill_style_str("#3d6b3f");
        c.fill_with_path_2d_and_winding(&self.brush, odd);
        c.set_fill_style_str("#12171a");
        c.fill_with_path_2d_and_winding(&self.walls, odd);
        c.set_stroke_style_str("#4c5a57");
        c.set_line_width((1.25 * px).max(6.));
        c.stroke_with_path(&self.walls);
    }
}
pub fn context(c: &HtmlCanvasElement) -> Result<Ctx, JsValue> {
    Ok(c.get_context("2d")?.ok_or("this browser has no 2D canvas")?.unchecked_into())
}

pub struct Painter {
    pub canvas: HtmlCanvasElement,
    c: Ctx,
    /// One pixel that nobody sees, and whether it is drawn there just now: to find out where words stand, not to show them.
    aside: (Ctx, Cell<bool>),
    pub pictures: Pictures,
    pub ground: Option<Rc<Ground>>,
    /// Address of Data Dragon's files: ".../cdn"
    pub icons: String,
    /// The small map in the corner: faces, dots and pings, no bars or words.
    mini: bool,
    /// The game's pictures for it, if the pack has them.
    pub small: Option<Rc<Small>>,
    size: (f64, f64, f64),
}
/// What a picture of one moment needs.
pub struct View<'a> {
    pub replay: &'a Replay,
    pub t: f64,
    pub camera: &'a Camera,
    pub sight: Sight,
    /// Corners of what the big picture shows, drawn on the small map.
    pub window: Option<[[f64; 2]; 4]>,
    /// Who is followed, or was last: the coach draws for them.
    pub follow: Option<u8>,
    pub colours: Colours,
    /// Of the n-th building, as far as these eyes know: see `platings::Counter::health`.
    pub health: &'a dyn Fn(usize) -> Option<i32>,
    /// What the coach marks is drawn.
    pub marks: bool,
    /// For the small map: what the team doesn't see, where each nexus stands, and how large a pixel of the game's own drawing is here.
    pub dark: Option<&'a Dark>,
    pub nexus: Vec<(Team, [f64; 2])>,
    /// Of each building how many platings it has left, and of how many.
    pub platings: Vec<Option<(usize, usize)>>,
    /// For the small map with one team's eyes: the camps it takes to be there.
    pub camps: Vec<&'a ovr_player::format::Camp>,
    pub pixel: f64,
}
impl View<'_> {
    fn colour(&self, t: Team) -> &'static str {
        team_colour(self.colours, t)
    }
}

impl Painter {
    pub fn new(canvas: HtmlCanvasElement, icons: String, mini: bool, dirty: Rc<Cell<bool>>) -> Result<Painter, JsValue> {
        let one: HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
        one.set_width(1);
        one.set_height(1);
        Ok(Painter { c: context(&canvas)?, aside: (context(&one)?, Cell::new(false)), canvas, pictures: Pictures::new(dirty), ground: None, icons, mini, small: None, size: (0., 0., 0.) })
    }
    /// Fits the canvas to its place on the page: Some(width, height) if that changed.
    pub fn fit(&mut self, ratio: f64) -> Option<(f64, f64)> {
        let (w, h) = (self.canvas.client_width() as f64, self.canvas.client_height() as f64);
        if self.size == (w, h, ratio) || w < 1. || h < 1. {
            return None;
        }
        self.size = (w, h, ratio);
        self.canvas.set_width((w * ratio).round() as u32);
        self.canvas.set_height((h * ratio).round() as u32);
        Some((w, h))
    }
    pub fn ctx(&self) -> &Ctx {
        if self.aside.1.get() { &self.aside.0 } else { &self.c }
    }
    /// Nothing of what `f` draws comes on the picture.
    pub fn aside<T>(&self, f: impl FnOnce() -> T) -> T {
        self.aside.1.set(true);
        let x = crate::over::unnoted(f);
        self.aside.1.set(false);
        x
    }
    pub fn champion_icon(&self, m: &Meta, p: u8) -> String {
        match m.players.get(p as usize) {
            Some(x) if !m.icons.is_empty() => format!("{}/{}/img/champion/{}.png", self.icons, m.icons, x.champion),
            _ => String::new(),
        }
    }

    pub fn paint(&self, v: &View) -> Result<(), JsValue> {
        if let Some(m) = &self.small {
            return self.small(v, m);
        }
        let c = &self.c;
        let (w, h, ratio) = self.size;
        c.set_transform(ratio, 0., 0., ratio, 0., 0.)?;
        c.set_global_alpha(1.);
        c.set_fill_style_str(INK);
        c.fill_rect(0., 0., w, h);
        self.ground(v, ratio)?;
        c.set_transform(ratio, 0., 0., ratio, 0., 0.)?;
        c.set_text_align("center");
        c.set_text_baseline("middle");
        let champions = v.replay.champions(v.t);
        self.buildings(v, &champions)?;
        if !self.mini && v.marks {
            self.draws(v)?;
        }
        // small things first, so that nothing important is under them
        let mut units: Vec<UnitNow> = v.replay.units_for(v.sight.team(), v.t).filter(|u| self.on_screen(v.camera.to_screen(u.at), 60.)).collect();
        units.sort_by_key(|u| order(u.unit.kind));
        for u in &units {
            self.unit(v, u)?;
        }
        if !self.mini {
            self.shots(v)?;
        }
        self.champions(v, &champions)?;
        self.over_all(v)
    }
    fn champions(&self, v: &View, champions: &[ChampionNow]) -> Result<(), JsValue> {
        let me = v.follow.or(v.replay.meta().and_then(|m| m.pov));
        let mut l: Vec<&ChampionNow> = champions.iter().filter(|c| visible(v, c)).collect();
        l.sort_by_key(|c| (!c.dead, Some(c.player) == me));
        for x in l.iter().filter(|_| !self.mini) {
            self.casts(v, x)?;
        }
        for x in &l {
            self.champion(v, x)?;
        }
        Ok(())
    }
    /// The times of the camps, the pings, and what the big picture shows.
    fn over_all(&self, v: &View) -> Result<(), JsValue> {
        // when the camps come back
        for (c, next) in v.replay.gone_for(v.sight.team(), v.t as Ms) {
            let (left, colour, size) = ovr_player::small::back(next as f64 - v.t);
            self.words(&left, v.camera.to_screen(c.at.map(f64::from)), if self.mini { size * self.size.0 } else { 12. }, colour)?;
        }
        self.pings(v)?;
        if let Some(w) = v.window.filter(|_| self.small.is_some()) {
            // (the game has a white box there, as wide as the ground at the upper edge of the picture)
            let p = w.map(|p| v.camera.to_screen(p));
            let edge = |i: usize, f: fn(f64, f64) -> f64| p.iter().map(|p| p[i]).reduce(f).unwrap_or(0.);
            let (x, y) = (edge(0, f64::min), edge(1, f64::min));
            self.c.set_stroke_style_str("#ffffff");
            self.c.set_line_width(2. * v.pixel);
            self.c.stroke_rect(x, y, edge(0, f64::max) - x, edge(1, f64::max) - y);
        } else if let Some(w) = v.window {
            self.c.begin_path();
            w.iter().map(|p| v.camera.to_screen(*p)).for_each(|p| self.c.line_to(p[0], p[1]));
            self.c.close_path();
            self.stroke("rgba(236,233,225,0.9)", 1.5);
        }
        Ok(())
    }

    fn ground(&self, v: &View, ratio: f64) -> Result<(), JsValue> {
        let c = &self.c;
        let s = v.camera.scale();
        let o = v.camera.to_screen([LOW, HIGH]);
        let size = (HIGH - LOW) * s;
        match &self.ground {
            Some(g) if size * ratio <= FAR_PIXELS * 1.1 => c.draw_image_with_html_canvas_element_and_dw_and_dh(&g.far, o[0], o[1], size, size),
            Some(g) => {
                let z = v.camera.to_screen([0., 0.]);
                c.set_transform(s * ratio, 0., 0., -s * ratio, z[0] * ratio, z[1] * ratio)?;
                g.shapes(c, 1. / s);
                Ok(())
            }
            None => {
                let m = v.replay.meta().filter(|m| !m.icons.is_empty());
                if let Some(i) = m.and_then(|m| self.pictures.get(&format!("{}/{}/img/map/map11.png", self.icons, m.icons))) {
                    c.set_global_alpha(0.55);
                    c.draw_image_with_html_image_element_and_dw_and_dh(&i, o[0], o[1], size, size)?;
                    c.set_global_alpha(1.);
                }
                Ok(())
            }
        }
    }
    fn on_screen(&self, p: [f64; 2], edge: f64) -> bool {
        p[0] > -edge && p[1] > -edge && p[0] < self.size.0 + edge && p[1] < self.size.1 + edge
    }

    // ------------------------------------------------------------------------------------ small shapes
    fn circle(&self, p: [f64; 2], r: f64) -> Result<(), JsValue> {
        self.c.begin_path();
        self.c.arc(p[0], p[1], r, 0., TAU)
    }
    fn polygon(&self, p: [f64; 2], r: f64, corners: u32, turn: f64) {
        self.c.begin_path();
        for i in 0..corners {
            let a = turn + TAU * i as f64 / corners as f64;
            self.c.line_to(p[0] + r * a.cos(), p[1] + r * a.sin());
        }
        self.c.close_path();
    }
    fn fill(&self, colour: &str) {
        self.c.set_fill_style_str(colour);
        self.c.fill();
    }
    fn stroke(&self, colour: &str, width: f64) {
        self.c.set_stroke_style_str(colour);
        self.c.set_line_width(width);
        self.c.stroke();
    }
    fn dash(&self, on: f64, off: f64) {
        let _ = self.c.set_line_dash(&js_sys::Array::of2(&on.into(), &off.into()));
    }
    fn solid(&self) {
        let _ = self.c.set_line_dash(&js_sys::Array::new());
    }
    fn words(&self, s: &str, p: [f64; 2], size: f64, colour: &str) -> Result<(), JsValue> {
        let c = &self.c;
        c.set_font(&format!("600 {size}px {FONT}"));
        c.set_line_join("round");
        c.set_stroke_style_str(INK);
        c.set_line_width(3.);
        c.stroke_text(s, p[0], p[1])?;
        c.set_fill_style_str(colour);
        c.fill_text(s, p[0], p[1])
    }
    /// A bar of health; hatched with a question mark if it is not known.
    #[allow(clippy::too_many_arguments)]
    fn bar(&self, p: [f64; 2], w: f64, h: f64, now: Option<i32>, full: Option<i32>, shield: i32, colour: &str) -> Result<(), JsValue> {
        let c = &self.c;
        let (x, y) = (p[0] - w / 2., p[1]);
        c.set_fill_style_str("rgba(10,13,17,0.9)");
        c.fill_rect(x - 1., y - 1., w + 2., h + 2.);
        let (Some(now), Some(full)) = (now, full.filter(|f| *f > 0)) else {
            c.set_fill_style_str("#4a5565");
            let mut i = 0.;
            while i < w {
                c.fill_rect(x + i, y, 2., h);
                i += 4.;
            }
            return if h >= 4. { self.words("?", [p[0], y + h / 2.], 9., TEXT) } else { Ok(()) };
        };
        // a shield that goes over full health squeezes the bar, as in the game
        let all = full.max(now + shield) as f64;
        c.set_fill_style_str(colour);
        c.fill_rect(x, y, w * now.max(0) as f64 / all, h);
        c.set_fill_style_str("#dfe6ee");
        c.fill_rect(x + w * now.max(0) as f64 / all, y, w * shield as f64 / all, h);
        Ok(())
    }

    // ------------------------------------------------------------------------------------ things on the map
    fn buildings(&self, v: &View, champions: &[ChampionNow]) -> Result<(), JsValue> {
        let s = v.camera.scale();
        for (n, b) in v.replay.buildings(v.t as Ms).enumerate() {
            let x = b.building;
            let p = v.camera.to_screen(x.at.map(f64::from));
            if x.kind == BuildingKind::Fountain || !self.on_screen(p, 80.) {
                continue;
            }
            let colour = v.colour(x.team);
            let r = (95. * s).max(if self.mini { 3.5 } else { 5.5 });
            if !b.standing {
                self.c.set_global_alpha(0.45);
                self.polygon(p, r * 0.7, 4, PI / 4.);
                self.stroke(colour, 1.);
                self.c.set_global_alpha(1.);
                continue;
            }
            if x.kind == BuildingKind::Crystal {
                self.polygon(p, r, 4, 0.);
            } else {
                self.polygon(p, r, 6, PI / 6.);
            }
            self.fill("#1f2630");
            self.stroke(colour, 2.);
            if x.kind != BuildingKind::Crystal {
                self.circle(p, r * 0.35)?;
                self.fill(colour);
                if s > 0.07 {
                    self.bar([p[0], p[1] - r - 8.], (220. * s).clamp(24., 70.), 4., (v.health)(n), x.hp_max, 0, colour)?;
                }
                let aim = v.replay.shot_at(&b, champions, v.sight.team(), v.t as Ms);
                if let Some(q) = aim.map(|c| v.camera.to_screen(c.at)) {
                    self.c.begin_path();
                    self.c.move_to(p[0], p[1]);
                    self.c.line_to(q[0], q[1]);
                    self.stroke("rgba(255,120,90,0.8)", 1.5);
                }
            }
        }
        Ok(())
    }
    fn unit(&self, v: &View, u: &UnitNow) -> Result<(), JsValue> {
        use UnitKind::*;
        let s = v.camera.scale();
        let p = v.camera.to_screen(u.at);
        let colour = v.colour(u.unit.team);
        let size = |units: f64, least: f64| (units * s).max(least);
        let r = match u.unit.kind {
            Melee => size(48., 2.4),
            Caster => size(38., 1.9),
            Siege | Super => size(65., 3.4),
            SmallMonster => size(45., 1.8),
            Monster | Scuttle | Grub => size(85., 3.6),
            Dragon | Baron | Herald => size(130., 7.),
            WardTrinket | WardStealth | WardControl | WardFarsight => size(35., 3.),
            Other => size(30., 1.5),
        };
        match u.unit.kind {
            WardTrinket | WardStealth | WardControl | WardFarsight => {
                self.polygon(p, r, 4, 0.);
                self.fill(match u.unit.kind {
                    WardControl => "#ff6fb5",
                    WardFarsight => "#7fd8ff",
                    _ => "#f2d45c",
                });
                self.stroke(colour, 1.5);
                return Ok(());
            }
            Siege | Super => self.polygon(p, r * 1.15, 4, PI / 4.),
            Dragon | Baron | Herald => self.polygon(p, r, 8, PI / 8.),
            _ => self.circle(p, r)?,
        }
        self.fill(colour);
        self.stroke(INK, 1.);
        let letter = match u.unit.kind {
            Dragon => "D",
            Baron => "B",
            Herald => "H",
            _ => "",
        };
        if !letter.is_empty() {
            self.c.set_font(&format!("700 {}px {FONT}", (r * 1.2).max(9.)));
            self.c.set_fill_style_str(INK);
            self.c.fill_text(letter, p[0], p[1] + 0.5)?;
        }
        let hurt = u.hp.is_none() || u.hp != u.hp_max;
        if u.unit.kind == Other {
            if s > 0.2 {
                if let Some(n) = &u.unit.name {
                    self.words(&nice(n), [p[0], p[1] + r + 9.], 10., "#9ba3ae")?;
                }
            }
        } else if u.hp != Some(0) && (!letter.is_empty() || s > 0.1 && (hurt || s > 0.2)) {
            let w = if letter.is_empty() { (130. * s).clamp(12., 44.) } else { (300. * s).clamp(26., 90.) };
            self.bar([p[0], p[1] - r - 6.], w, 2.5, u.hp, u.hp_max, 0, colour)?;
        }
        Ok(())
    }
    fn shots(&self, v: &View) -> Result<(), JsValue> {
        let s = v.camera.scale();
        for x in v.replay.shots(v.t) {
            let p = v.camera.to_screen(x.at);
            // (one from the dark would show where they stand)
            let from = v.replay.champions(v.t).into_iter().find(|c| c.player == x.shot.by);
            if !self.on_screen(p, 20.) || from.is_some_and(|c| !visible(v, &c)) {
                continue;
            }
            let own = x.shot.slot < SLOT_OTHER;
            let (a, b) = (x.shot.from, x.shot.to);
            let (dx, dy) = ((b[0] - a[0]) as f64, -((b[1] as f64) - a[1] as f64));
            let l = dx.hypot(dy).max(1.);
            // a short tail shows where it comes from, never longer than its way so far
            let q = v.camera.to_screen(a.map(f64::from));
            let tail = (if own { 170. } else { 80. } * s).max(5.).min((p[0] - q[0]).hypot(p[1] - q[1]));
            self.c.begin_path();
            self.c.move_to(p[0] - dx / l * tail, p[1] - dy / l * tail);
            self.c.line_to(p[0], p[1]);
            self.c.set_line_cap("round");
            self.stroke(if v.colours.shown(player_team(x.shot.by)) == Team::Blue { "#a9d3ff" } else { "#ffb3b0" }, (if own { 45. } else { 18. } * s).max(1.5));
            self.c.set_line_cap("butt");
        }
        Ok(())
    }
    fn casts(&self, v: &View, x: &ChampionNow) -> Result<(), JsValue> {
        for k in v.replay.casts(v.t, CAST_MS).filter(|k| k.by == x.player && !k.stopped) {
            let Some(aim) = k.aim else { continue };
            let (a, b) = (v.camera.to_screen(x.at), v.camera.to_screen(aim.map(f64::from)));
            self.c.set_global_alpha(0.5 * (1. - (v.t - k.t as f64) / CAST_MS as f64).clamp(0., 1.));
            self.c.begin_path();
            self.c.move_to(a[0], a[1]);
            self.c.line_to(b[0], b[1]);
            self.dash(4., 4.);
            self.stroke(TEXT, 1.);
            self.solid();
            self.c.set_global_alpha(1.);
        }
        Ok(())
    }
    pub fn radius(camera: &Camera) -> f64 {
        (75. * camera.scale()).clamp(12., 34.)
    }
    fn champion(&self, v: &View, x: &ChampionNow) -> Result<(), JsValue> {
        let c = &self.c;
        let p = v.camera.to_screen(x.at);
        let r = match &self.small {
            Some(_) => self.head(v),
            None if self.mini => self.size.0 * 0.042,
            None => Self::radius(v.camera),
        };
        if self.mini && x.dead || !self.on_screen(p, 80.) {
            return Ok(());
        }
        let Some(m) = v.replay.meta() else { return Ok(()) };
        let you = v.colours.you(m.pov) == Some(x.player);
        let colour = if you { v.colours.own() } else { v.colour(player_team(x.player)) };
        c.set_global_alpha(if x.dead { 0.4 } else { 1. });
        self.circle(p, r)?;
        self.fill("#1f2630");
        match self.pictures.get(&self.champion_icon(m, x.player)) {
            Some(i) => {
                c.save();
                self.circle(p, r)?;
                c.clip();
                // (the picture's own black edge stays outside)
                let k = r * 1.12;
                c.draw_image_with_html_image_element_and_dw_and_dh(&i, p[0] - k, p[1] - k, 2. * k, 2. * k)?;
                c.restore();
            }
            None => {
                let short: String = m.players.get(x.player as usize).map(|p| p.name.chars().take(3).collect()).unwrap_or_default();
                self.words(&short, p, r * 0.8, TEXT)?;
            }
        }
        self.circle(p, r)?;
        if x.unsure {
            self.dash(4., 3.);
        }
        self.stroke(colour, if self.small.is_some() { 2. * v.pixel } else if v.camera.follow == Some(x.player) { 3.5 } else { 2.5 });
        self.solid();
        if self.mini {
            return Ok(());
        }
        if x.dead {
            c.set_global_alpha(1.);
            let left = x.back.map_or("dead".into(), |b| format!("{}", ((b as f64 - v.t) / 1000.).ceil().max(0.)));
            return self.words(&left, p, r * 0.95, TEXT);
        }
        let w = (r * 2.6).max(30.);
        self.bar([p[0], p[1] - r - 11.], w, 5., x.hp, x.hp_max, x.shield.unwrap_or(0), colour)?;
        if x.mana_max.is_some_and(|m| m > 0) {
            self.bar([p[0], p[1] - r - 4.5], w, 2., x.mana, x.mana_max, 0, "#7f9cff")?;
        }
        let badge = [p[0] + r * 0.78, p[1] + r * 0.78];
        self.circle(badge, 7.)?;
        self.fill(INK);
        self.stroke(colour, 1.);
        c.set_font(&format!("700 9px {FONT}"));
        c.set_fill_style_str(TEXT);
        c.fill_text(&x.level.map_or("?".into(), |l| l.to_string()), badge[0], badge[1] + 0.5)?;
        if let Some((done, teleport)) = x.recall {
            c.begin_path();
            c.arc(p[0], p[1], r + 4., -PI / 2., -PI / 2. + TAU * done.clamp(0., 1.))?;
            self.stroke(if teleport { "#c08bff" } else { "#8fe3ff" }, 3.);
        }
        if let Some(k) = v.replay.casts(v.t, CAST_MS).filter(|k| k.by == x.player && k.slot < SLOT_OTHER).last() {
            let q = [p[0] - r * 0.85, p[1] + r * 0.85];
            self.circle(q, 8.)?;
            self.fill(if k.stopped { "#4a5565" } else { "#c8aa6e" });
            c.set_font(&format!("700 11px {FONT}"));
            c.set_fill_style_str("#16120a");
            c.fill_text(SLOTS[k.slot as usize], q[0], q[1] + 0.5)?;
        }
        if !x.control.is_empty() {
            self.words(&x.control.join(", "), [p[0], p[1] - r - 20.], 11., "#ffd166")?;
        } else if v.camera.scale() > 0.16 {
            self.words(&m.players[x.player as usize].name, [p[0], p[1] + r + 11.], 11., TEXT)?;
        }
        Ok(())
    }
    fn pings(&self, v: &View) -> Result<(), JsValue> {
        for g in v.replay.pings_for(v.sight.team(), v.t, PING_MS) {
            let p = v.camera.to_screen(g.at.map(f64::from));
            let k = (v.t - g.t as f64) / PING_MS as f64;
            self.c.set_global_alpha((1. - k).clamp(0., 1.));
            self.circle(p, 6. + 10. * (k * 3. % 1.))?;
            self.stroke(v.colour(player_team(g.by)), 2.);
            if let (Some(kind), false) = (&g.kind, self.mini) {
                self.words(kind, [p[0], p[1] - 14.], 11., TEXT)?;
            }
            self.c.set_global_alpha(1.);
        }
        Ok(())
    }
    /// What the coach draws.
    fn draws(&self, v: &View) -> Result<(), JsValue> {
        let s = v.camera.scale();
        let red = coach_is_red(v.replay, v.follow, v.colours);
        for d in v.replay.draws(v.follow, v.t as Ms) {
            let (line, fill) = match by_side(d.tone, red) {
                Tone::Go => ("#3ddc97", "rgba(61,220,151,0.14)"),
                Tone::Danger => ("#ffb347", "rgba(255,179,71,0.2)"),
                Tone::Ours => (BLUE, "rgba(74,163,255,0.12)"),
                Tone::Theirs => (RED, "rgba(255,90,95,0.12)"),
                Tone::Assumed => ("#c9a5ff", "rgba(201,165,255,0.12)"),
                Tone::Plain => ("#c8aa6e", "rgba(200,170,110,0.12)"),
            };
            match d.shape {
                Shape::Ring { at, r } => {
                    let p = v.camera.to_screen(at.map(f64::from));
                    let r = (r as f64 * s).max(7.);
                    self.circle(p, r)?;
                    self.fill(fill);
                    if d.tone == Tone::Assumed {
                        self.dash(5., 4.);
                    }
                    self.stroke(line, 2.);
                    self.solid();
                    if !d.text.is_empty() {
                        self.words(&d.text, [p[0], p[1] + r + 9.], 12., line)?;
                    }
                }
                Shape::Line { from, to, half } => {
                    let (a, b) = (v.camera.to_screen(from.map(f64::from)), v.camera.to_screen(to.map(f64::from)));
                    self.c.begin_path();
                    self.c.move_to(a[0], a[1]);
                    self.c.line_to(b[0], b[1]);
                    if half > 0 {
                        self.stroke(fill, (2. * half as f64 * s).max(3.));
                    }
                    self.stroke(line, 1.5);
                }
                Shape::Say => {}
            }
        }
        Ok(())
    }
    /// Milliseconds for one picture, `n` times in a row without waiting for the screen.
    pub fn measure(&self, v: &View, n: u32) -> Result<f64, JsValue> {
        let a = now();
        for _ in 0..n {
            self.paint(v)?;
        }
        // (reading one pixel makes the browser finish what it only noted down)
        Ok((now() - a) / n as f64)
    }
}
pub const SLOTS: [&str; 6] = ["Q", "W", "E", "R", "D", "F"];
/// Champions the chosen team does not see are not there; its own always are.
pub fn visible(v: &View, c: &ChampionNow) -> bool {
    v.replay.seen_by(v.sight.team(), c, v.t as Ms)
}
fn order(k: UnitKind) -> u8 {
    use UnitKind::*;
    match k {
        Other => 0,
        WardTrinket | WardStealth | WardControl | WardFarsight => 1,
        SmallMonster | Melee | Caster => 2,
        Siege | Super | Monster | Scuttle | Grub => 3,
        Dragon | Baron | Herald => 4,
    }
}
/// "SRU_Plant_Vision" -> "Plant Vision", "CaitlynTrap" -> "Caitlyn Trap"
pub fn nice(name: &str) -> String {
    let n = name.trim_start_matches("SRU_").trim_start_matches("Sru_").replace('_', " ");
    let mut out = String::new();
    let mut low = false;
    for c in n.chars() {
        if c.is_uppercase() && low {
            out.push(' ');
        }
        low = c.is_lowercase();
        out.push(c);
    }
    out
}
