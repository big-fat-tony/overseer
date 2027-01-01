//! Health bars over the 3D picture, drawn as the game does.
use ovr_player::above::Icon;
use ovr_player::health::{lines, Burst};
use ovr_player::room::{apart, pairs, Room};
use std::cell::{Cell, RefCell};
use wasm_bindgen::JsValue;
use web_sys::{CanvasRenderingContext2d as Ctx, HtmlImageElement};

pub enum Bar<'a> {
    /// `face`: its portrait, before the level.
    Champion { name: &'a str, face: Option<HtmlImageElement>, level: Option<i32>, mana: Option<(i32, i32)>, resource: Resource, shield: i32, control: &'a str, back: Option<String>, recall: Option<f64>, chips: Vec<Chip> },
    /// A minion, a monster, a building. `lines`: where a dark line stands, in health.
    Plain { frame: Frame, lines: Vec<f64> },
    /// A piece for every hit it takes, and over them how much of its time is left, 0-1; None: it has none, or nobody is told.
    /// `sign`: where the sign of one's own hidden ward is, and its radius.
    Ward { left: Option<f64>, sign: Option<[f64; 3]> },
}
/// What is around a bar that isn't a champion's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// Minions and the small ones of a camp.
    Small,
    /// Super minions.
    Medium,
    /// Monsters: golden, as all below.
    Monster,
    Baron,
    Inhibitor,
    /// Turrets and the nexus.
    Turret,
}
/// What a frame measures, all in the interface's own measure (`ovr_player::health::scale`): the health in it, what is beside, above and below that, how far its tip and the points at
/// its sides stand out.
struct Measures {
    health: [f64; 2],
    side: f64,
    above: f64,
    below: f64,
    tip: f64,
    points: f64,
}
impl Frame {
    /// Whether what was just lost waits in it: the game's files have no such piece for minions.
    fn waits(self) -> bool {
        !matches!(self, Frame::Small | Frame::Medium)
    }
    fn measures(self) -> Measures {
        let of = |health, side, above, below, tip, points| Measures { health, side, above, below, tip, points };
        match self {
            Frame::Small => of([60., 4.], 1., 1., 1., 0., 0.),
            Frame::Medium => of([90., 4.], 1., 1., 1., 0., 0.),
            Frame::Monster => of([143., 12.], 4., 7., 5., 5., 0.),
            Frame::Baron => of([168., 13.], 6., 7., 5., 9., 6.),
            Frame::Inhibitor => of([143., 10.], 4., 4., 4., 5., 0.),
            Frame::Turret => of([238., 13.], 8., 7., 5., 9., 8.),
        }
    }
}
/// What a champion pays with, by the colour of its bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resource {
    #[default]
    Mana,
    Energy,
    Fury,
    Heat,
    /// Flow, courage and the like.
    Other,
}
impl Resource {
    /// By the word that League's own data has for it.
    pub fn of(name: &str) -> Resource {
        match name {
            "" | "Mana" => Resource::Mana,
            "Energy" => Resource::Energy,
            "Fury" | "Rage" | "Ferocity" | "Frenzy" | "Blood Well" | "Crimson Rush" => Resource::Fury,
            "Heat" => Resource::Heat,
            _ => Resource::Other,
        }
    }
    fn colour(self) -> &'static str {
        match self {
            Resource::Mana => "#42aade",
            Resource::Energy => "#d6c629",
            Resource::Fury => "#e62d29",
            Resource::Heat => "#d67b2c",
            Resource::Other => "#afb1af",
        }
    }
}
/// A line at every so much health of a bar that holds `full`.
pub fn every(step: f64, full: Option<i32>) -> Vec<f64> {
    let full = f64::from(full.unwrap_or(0));
    (1..).map(|i| f64::from(i) * step).take_while(|l| *l < full - 1.).collect()
}
/// Whose bar it is: one's own champion's, in yellow or in green, one of one's own side, of the other one, of nobody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Own,
    OwnGreen,
    Ally,
    Enemy,
    Neutral,
}
/// The health in a champion's bar from its upper edge to the lower one, each piece this many of eleven rows high.
type Rows = [(f64, &'static str); 5];
impl Side {
    fn rows(self) -> Rows {
        match self {
            Side::Own => [(1., "#efd75a"), (3., "#f3d969"), (2., "#e5c03d"), (2., "#dfb22a"), (3., "#c5a619")],
            Side::OwnGreen => [(1., "#5adb58"), (3., "#67db62"), (2., "#56ac45"), (2., "#469431"), (3., "#378a21")],
            Side::Ally => [(1., "#63c2f7"), (3., "#6cc0f2"), (2., "#3aa6ef"), (2., "#3296da"), (3., "#198ac5")],
            Side::Enemy => [(2., "#d0786e"), (2., "#cb7368"), (2., "#ac392f"), (2., "#a63023"), (3., "#9a261b")],
            Side::Neutral => [(1., "#e8c06a"), (3., "#ecc573"), (2., "#d9a441"), (2., "#c8932f"), (3., "#b07f22")],
        }
    }
    /// Of the plain bars, which are one colour and darker below.
    fn plain(self) -> &'static str {
        match self {
            Side::Own => "#f3d969",
            Side::OwnGreen => "#67db62",
            Side::Ally => "#4fb4f7",
            Side::Enemy => "#dc4b3c",
            Side::Neutral => "#e0b050",
        }
    }
    /// Behind the level.
    fn level(self) -> [&'static str; 2] {
        match self {
            Side::Own => ["#3c3505", "#312a00"],
            Side::Enemy => ["#420703", "#340400"],
            _ => ["#10283a", "#001c2c"],
        }
    }
    /// What was just lost, as pictures of the game show it: of a champion of the other side yellow, of one's own side red; of buildings a darker yellow, and red on what is yellow itself.
    fn lost(self, champion: bool) -> &'static str {
        match self {
            Side::Enemy if champion => "#e8c614",
            _ if champion => "#e60208",
            Side::Neutral => "#ef5100",
            _ => "#ffaa00",
        }
    }
}
/// The interface's own measure at size 1.
pub const UNIT: f64 = 1080. / 1200.;
/// A champion's whole bar, and in it: the level, the health, the mana below it; left, top, width, height.
const WHOLE: [f64; 2] = [136., 29.];
const LEVEL: [f64; 4] = [3., 3., 21., 23.];
const HEALTH: [f64; 4] = [27., 6., 105., 11.];
const MANA: [f64; 4] = [27., 20., 105., 3.];
/// Champions' bars get no smaller than this, else nobody can read the level.
const LEAST: f64 = 0.6;
/// How far the upper edge of the health is over the lower edge of the whole bar, which floats over the head.
pub fn stands(bar: &Bar, k: f64) -> f64 {
    match bar {
        Bar::Champion { .. } => (WHOLE[1] - HEALTH[1]) * UNIT * k.max(LEAST),
        Bar::Plain { frame, .. } => plain_size(bar, k)[1] + { let m = frame.measures(); (m.below + m.tip) * UNIT * k },
        Bar::Ward { .. } => plain_size(bar, k)[1],
    }
}
/// Where a turret's bar whose health belongs to `at` is drawn, see `ovr_player::health::held`; None: nowhere. `high`: of the picture, `panels`: what lies over it.
pub fn held(bar: &Bar, k: f64, [x, y]: [f64; 2], high: f64, panels: &[Room]) -> Option<[f64; 2]> {
    /// What begins no lower lies at the top of the page.
    const TOP: f64 = 20.;
    let Bar::Plain { frame, .. } = bar else { return Some([x, y]) };
    let m = frame.measures();
    let wide = (m.health[0] / 2. + m.side + m.points) * UNIT * k;
    let line = panels.iter().filter(|p| p[1] < TOP && p[3] < high / 6. && p[0] < x + wide && x - wide < p[2]).map(|p| p[3]).reduce(f64::max);
    Some([x, ovr_player::health::held(y, UNIT * k, m.above * UNIT * k, high, line)?])
}
/// A spell over a champion's bar.
pub struct Chip {
    /// Whose, and which: Q W E R D F.
    pub of: (u8, u8),
    /// Its tooltip is open.
    pub open: bool,
    pub picture: Option<HtmlImageElement>,
    /// Stands there while there is no picture.
    pub letter: &'static str,
    /// The seconds left; empty: it is ready.
    pub says: String,
    /// Nothing is known of it.
    pub dim: bool,
    /// How much of the wait is left, 0-1.
    pub part: f64,
}
pub struct Over<'a> {
    /// Where the bar's middle goes, in pixels of the page, and the upper edge of the health: see [`stands`].
    pub at: [f64; 2],
    pub side: Side,
    /// (now, full); None: not known.
    pub hp: Option<(i32, i32)>,
    /// How far the bar still reaches, in health, if that is more: what was just lost, see `Replay::reaches`.
    pub reaches: Option<f64>,
    /// Of that what a building lost at one blow.
    pub burst: Option<Burst>,
    pub bar: Bar<'a>,
}
pub const FONT: &str = "Barlow, 'Segoe UI', system-ui, sans-serif";
const DARK: &str = "#0b1014";
/// A spell is this wide and high, six are as wide as the bar; and what is between two.
const CHIP: f64 = 19.;
const GAP: f64 = 2.;
/// So much higher the name stands for them.
const CHIPS: f64 = CHIP + 2.;
/// A portrait is this wide and high.
const FACE: f64 = 27.;

/// A ward's bar inside its frame: this wide, a line for the time, what is between that and the health, the health. Measured in the game's picture.
const WARD: [f64; 4] = [60., 2., 1., 4.];
/// The same in whole pixels, else the thin lines blur.
fn ward(k: f64) -> [f64; 4] {
    WARD.map(|v| (v * UNIT * k).round().max(1.))
}
/// How wide and high a unit's or a building's bar is, without its frame.
pub fn plain_size(bar: &Bar, k: f64) -> [f64; 2] {
    match *bar {
        Bar::Plain { frame, .. } => {
            let [w, h] = frame.measures().health.map(|v| v * UNIT * k);
            [w.round(), h.round().max(2.)]
        }
        Bar::Ward { left, .. } => {
            let [w, line, gap, h] = ward(k);
            [w, h + if left.is_some() { line + gap } else { 0. }]
        }
        Bar::Champion { .. } => [0.; 2],
    }
}

/// What a picture has on it, for the check whether anything covers anything else (`Viewer::overlaps`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Words,
    /// A plate with words of its own on it.
    Plate,
    /// A health bar, with the name over it.
    Bar,
    /// On the small map, in its pixels: a name as it is wanted and as it is drawn, and a camp's time.
    Small(&'static str),
    /// Whose words were just placed: where they wanted to be, where they are.
    At(u64),
}
thread_local! {
    /// None: nobody checks, which is always but in tests.
    static NOTED: RefCell<Option<Vec<(Kind, Room)>>> = const { RefCell::new(None) };
    /// Only places are looked for just now: what is drawn over and over is left out, as nobody would see it.
    static ASIDE: Cell<bool> = const { Cell::new(false) };
}
pub fn is_aside() -> bool {
    ASIDE.get()
}
/// Notes everything from now on.
pub fn note() {
    NOTED.set(Some(vec![]));
}
pub fn noted() -> Vec<(Kind, Room)> {
    NOTED.take().unwrap_or_default()
}
/// Without noting: what `f` draws is not on the picture.
pub fn unnoted<T>(f: impl FnOnce() -> T) -> T {
    let was = NOTED.take();
    ASIDE.set(true);
    let x = f();
    ASIDE.set(false);
    NOTED.set(was);
    x
}
pub fn mark(what: Kind, room: impl FnOnce() -> Room) {
    NOTED.with_borrow_mut(|n| {
        if let Some(n) = n {
            n.push((what, room()));
        }
    });
}

pub fn words(c: &Ctx, s: &str, x: f64, y: f64, size: f64, colour: &str) -> Result<(), JsValue> {
    if is_aside() {
        return Ok(());
    }
    c.set_font(&format!("700 {size}px {FONT}"));
    mark(Kind::Words, || {
        let w = c.measure_text(s).map_or(0., |m| m.width());
        let left = if c.text_align() == "left" { x } else { x - w / 2. };
        [left, y - 0.5 * size, left + w, y + 0.5 * size]
    });
    c.set_stroke_style_str("rgba(0,0,0,0.85)");
    c.set_line_width(3.);
    c.stroke_text(s, x, y)?;
    c.set_fill_style_str(colour);
    c.fill_text(s, x, y)
}
pub fn line(c: &Ctx, a: [f64; 2], b: [f64; 2], colour: &str, width: f64) {
    if is_aside() {
        return;
    }
    c.begin_path();
    c.move_to(a[0], a[1]);
    c.line_to(b[0], b[1]);
    c.set_stroke_style_str(colour);
    c.set_line_width(width);
    c.stroke();
}
/// A line of light: `strengths` from its start to its end, its colour without how strong it is ("255,255,255").
pub fn beam(c: &Ctx, [a, b]: [[f64; 2]; 2], colour: &str, strengths: &[f64], width: f64) -> Result<(), JsValue> {
    if is_aside() {
        return Ok(());
    }
    // (a soft edge: a wide faint line under a narrow one)
    for (wide, much) in [(width * 2.5, 0.15), (width, 0.35)] {
        let g = c.create_linear_gradient(a[0], a[1], b[0], b[1]);
        for (i, s) in strengths.iter().enumerate() {
            g.add_color_stop((i as f32 / (strengths.len() - 1).max(1) as f32).min(1.), &format!("rgba({colour},{:.3})", s * much))?;
        }
        c.begin_path();
        c.move_to(a[0], a[1]);
        c.line_to(b[0], b[1]);
        c.set_stroke_style_canvas_gradient(&g);
        c.set_line_width(wide);
        c.stroke();
    }
    Ok(())
}
pub fn ring(c: &Ctx, at: [f64; 2], r: f64, colour: &str, width: f64) -> Result<(), JsValue> {
    c.begin_path();
    c.arc(at[0], at[1], r, 0., std::f64::consts::TAU)?;
    c.set_stroke_style_str(colour);
    c.set_line_width(width);
    c.stroke();
    Ok(())
}
/// A number that rises and fades.
pub struct Float {
    /// What makes it this one and no other: kind, when, who, whom, how much.
    pub id: (&'static str, u32, u32, u32, i64),
    /// So much further up it will go.
    pub rise: f64,
    pub at: [f64; 2],
    pub text: String,
    pub colour: &'static str,
    pub size: f64,
    pub alpha: f64,
    /// A coin stands beside it.
    pub coin: bool,
}
/// The sign over one's own hidden ward: a dim disc with a ring near its edge and a light in the middle.
fn own(c: &Ctx, at: [f64; 2], r: f64) -> Result<(), JsValue> {
    let disc = |r: f64, colour: &str| -> Result<(), JsValue> {
        c.begin_path();
        c.arc(at[0], at[1], r, 0., std::f64::consts::TAU)?;
        c.set_fill_style_str(colour);
        c.fill();
        Ok(())
    };
    disc(r, "rgba(190,195,120,0.3)")?;
    disc(r * 0.42, "rgba(180,195,100,0.35)")?;
    disc(r * 0.27, "rgba(190,205,105,0.7)")?;
    ring(c, at, r * 0.8, "rgba(205,212,140,0.4)", r * 0.2)
}
/// A coin of that size, its middle there.
pub fn coin(c: &Ctx, x: f64, y: f64, size: f64) -> Result<(), JsValue> {
    c.begin_path();
    c.arc(x, y, size * 0.42, 0., std::f64::consts::TAU)?;
    c.set_fill_style_str("#fdd22e");
    c.fill();
    c.set_stroke_style_str("#463600");
    c.set_line_width(size * 0.12);
    c.stroke();
    Ok(())
}
fn fill(c: &Ctx, colour: &str, x: f64, y: f64, w: f64, h: f64) {
    if is_aside() {
        return;
    }
    c.set_fill_style_str(colour);
    c.fill_rect(x, y, w.max(0.), h);
}
/// One colour over the other in a box, each so many rows high; to whole pixels, else there are seams.
fn rows(c: &Ctx, all: &[(f64, &str)], [x, y, w, h]: [f64; 4]) {
    let sum: f64 = all.iter().map(|r| r.0).sum();
    let mut at = 0.;
    for (high, colour) in all {
        let from = (h * at / sum).round();
        at += high;
        fill(c, colour, x, y + from, w, (h * at / sum).round() - from);
    }
}
const SHIELD: [(f64, &str); 3] = [(4., "#d3d3d3"), (4., "#bdbdbd"), (3., "#9f9f9f")];
/// A plain bar gets darker from above to below.
const SHADE: [(f64, &str); 4] = [(2., "rgba(255,255,255,0.12)"), (1., "rgba(0,0,0,0.12)"), (1., "rgba(0,0,0,0.26)"), (1., "rgba(0,0,0,0.38)")];
/// What a bar is filled with: the health, what was just lost, the shield; a hatch if nothing is known. Returns how much health the whole bar is, 0: not known; and how
/// much of it has lines: what is lost has none.
fn health(c: &Ctx, o: &Over, shield: i32, place: [f64; 4]) -> [f64; 2] {
    let [x, y, w, h] = place;
    fill(c, "rgba(8,8,11,0.89)", x, y, w, h);
    let Some((now, full)) = o.hp.filter(|h| h.1 > 0) else {
        let mut i = 0.;
        while i < w {
            fill(c, "#59636f", x + i, y, 2., h);
            i += 5.;
        }
        return [0.; 2];
    };
    let now = now.max(0);
    let all = full.max(now + shield) as f64;
    let wide = |v: f64| (w * (v / all).min(1.)).round();
    let has = if now > 0 { wide(now as f64).max(1.) } else { 0. };
    let to = has + (wide((now + shield) as f64) - wide(now as f64));
    if let Bar::Champion { .. } = o.bar {
        rows(c, &o.side.rows(), [x, y, has, h]);
    } else {
        fill(c, o.side.plain(), x, y, has, h);
        rows(c, &SHADE, [x, y, has, h]);
    }
    rows(c, &SHIELD, [x + has, y, to - has, h]);
    let waits = !matches!(o.bar, Bar::Plain { frame, .. } if !frame.waits());
    if let Some(b) = o.reaches.filter(|b| waits && *b > (now + shield) as f64) {
        fill(c, o.side.lost(matches!(o.bar, Bar::Champion { .. })), x + to, y, wide(b) - to, h);
        if let Some(b) = o.burst {
            let from = wide(b.from as f64).max(to);
            fill(c, &format!("rgba(250,246,232,{:.2})", b.white), x + from, y, wide(b.to as f64) - from, h);
        }
    }
    [all, (now + shield) as f64]
}
/// A bar's own frame; `place`: of the health in it.
fn frame(c: &Ctx, f: Frame, [x, y, w, h]: [f64; 4], k: f64) {
    let m = f.measures();
    let u = UNIT * k;
    if matches!(f, Frame::Small | Frame::Medium) {
        return fill(c, "#0b0b0e", x - 1., y - 1., w + 2., h + 2.);
    }
    if is_aside() {
        return;
    }
    let [side, above, below] = [m.side, m.above, m.below].map(|v| (v * u).round().max(2.));
    let (left, top, right, low) = (x - side, y - above, x + w + side, y + h + below);
    let mid = x + w / 2.;
    // a point that stands out: at the sides, and the tip below
    let point = |colour: &str, a: [f64; 2], b: [f64; 2], out: [f64; 2]| {
        c.begin_path();
        c.move_to(a[0], a[1]);
        c.line_to(out[0], out[1]);
        c.line_to(b[0], b[1]);
        c.close_path();
        c.set_fill_style_str(colour);
        c.fill();
    };
    let (points, tip) = (m.points * u, m.tip * u);
    for (colour, less) in [("#2c200b", 0.), ("#a58e52", 1.)] {
        if points > 0. {
            let half = (h + above + below) * 0.27 - less;
            let at = (top + low) / 2.;
            point(colour, [left, at - half], [left, at + half], [left - points + less, at]);
            point(colour, [right, at - half], [right, at + half], [right + points - less, at]);
        }
        let half = tip * 1.1 + 1. - less;
        point(colour, [mid - half, low - less], [mid + half, low - less], [mid, low + tip - less]);
    }
    fill(c, "#2c200b", left, top, right - left, low - top);
    fill(c, "#c5b284", left + 1., top + 1., right - left - 2., low - top - 2.);
    // darker at the sides and below
    fill(c, "#735521", left + 1., top + 2., right - left - 2., low - top - 3.);
    fill(c, "#94793a", x - 1., y + h, w + 2., below - 1.);
    if above >= 5. {
        // two lines with a dark one between them
        fill(c, "#2c200b", left + 2., top + 2., right - left - 4., 1.);
        fill(c, "#deca9c", left + 2., top + 3., right - left - 4., above - 4.);
    }
    fill(c, "#000810", x - 1., y - 1., w + 2., h + 2.);
}
/// A box with round corners.
fn round(c: &Ctx, colour: &str, [x, y, w, h]: [f64; 4], r: f64) {
    if is_aside() {
        return;
    }
    c.begin_path();
    let _ = c.round_rect_with_f64(x, y, w, h, r);
    c.set_fill_style_str(colour);
    c.fill();
}
/// The frame of a champion's bar with the box for the level; `x`, `y`: of the whole.
fn champion_frame(c: &Ctx, side: Side, [x, y]: [f64; 2], u: f64) {
    let place = |[l, t, w, h]: [f64; 4], less: f64| [x + (l + less) * u, y + (t + less) * u, (w - 2. * less) * u, (h - 2. * less) * u];
    let (level, body) = ([0., 0., 27., 29.], [23., 2., 113., 25.]);
    for (colour, less) in [("rgba(0,0,0,0.43)", 0.), ("#6e6e69", 1.), ("#434441", 2.), ("#080808", 3.)] {
        round(c, colour, place(level, less), (4. - less).max(1.) * u);
        boxed(c, colour, place(body, less));
    }
    // the line between the health and the mana
    boxed(c, "#3f3b3a", place([26., 18., 107., 1.], 0.));
    let [a, b] = side.level();
    boxed(c, a, place([LEVEL[0], LEVEL[1], LEVEL[2], 8.], 0.));
    boxed(c, b, place([LEVEL[0], LEVEL[1] + 8., LEVEL[2], LEVEL[3] - 8.], 0.));
}
fn boxed(c: &Ctx, colour: &str, [x, y, w, h]: [f64; 4]) {
    fill(c, colour, x, y, w, h);
}
fn room(c: &Ctx, o: &Over, k: f64) -> Option<Room> {
    let Bar::Champion { name, face, control, back, recall, chips, .. } = &o.bar else { return None };
    let [x, y] = o.at.map(f64::round);
    let wide = |s: &str, size: f64| {
        c.set_font(&format!("700 {size}px {FONT}"));
        c.measure_text(s).map_or(0., |m| m.width())
    };
    if let Some(b) = back {
        let w = wide(b, 20. * k) / 2. + 2.;
        return Some([x - w, y - 11. * k, x + w, y + 11. * k]);
    }
    let k = k.max(LEAST);
    let w = [WHOLE[0] * UNIT * k + 2. + if face.is_some() { 2. * FACE * k } else { 0. }, wide(name, 12. * k), wide(control, 13. * k)].into_iter().fold(0., f64::max) / 2.;
    let top = if !control.is_empty() { 34. } else if !name.is_empty() { 18. } else { 6. } + if chips.is_empty() { 0. } else { CHIPS };
    let bottom = if recall.is_some() { 27. } else { 21. };
    Some([x - w, y - top * k, x + w, y + bottom * k])
}
/// The same of a unit's or a building's bar.
fn plain_room(o: &Over, k: f64) -> Option<Room> {
    let [w, h] = plain_size(&o.bar, k);
    let [x, y] = o.at.map(f64::round);
    let [side, above, below] = match o.bar {
        Bar::Plain { frame, .. } => {
            let m = frame.measures();
            [m.side + m.points, m.above, m.below + m.tip].map(|v| (v * UNIT * k).max(1.))
        }
        Bar::Ward { .. } => [1.; 3],
        Bar::Champion { .. } => return None,
    };
    Some([x - w / 2. - side, y - above, x + w / 2. + side, y + h + below])
}
/// Spells beside each other around a place, which go to `icons`: as they are when ready; else dark, the part that is left more so, with the seconds.
fn spells(c: &Ctx, all: &[Chip], [x, y]: [f64; 2], k: f64, icons: &mut Vec<Icon>) -> Result<(), JsValue> {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let (s, step) = (CHIP * k, (CHIP + GAP) * k);
    let mut left = x - (step * all.len() as f64 - GAP * k) / 2.;
    for i in all {
        let (top, mid) = (y - s / 2., [left + s / 2., y]);
        icons.push(Icon { player: i.of.0, slot: i.of.1, at: mid, half: s / 2. });
        fill(c, DARK, left, top, s, s);
        c.set_global_alpha(if i.dim { 0.4 } else { 1. });
        match &i.picture {
            Some(p) => c.draw_image_with_html_image_element_and_dw_and_dh(p, left + 1., top + 1., s - 2., s - 2.)?,
            None if i.says.is_empty() => words(c, i.letter, mid[0], y + 0.5, 13. * k, "#ece9e1")?,
            None => {}
        }
        c.set_global_alpha(1.);
        if !i.says.is_empty() {
            fill(c, "rgba(8,12,16,0.55)", left, top, s, s);
            c.save();
            c.begin_path();
            c.rect(left, top, s, s);
            c.clip();
            c.begin_path();
            c.move_to(mid[0], mid[1]);
            c.arc(mid[0], mid[1], s, -FRAC_PI_2, TAU * i.part.clamp(0., 1.) - FRAC_PI_2)?;
            c.set_fill_style_str("rgba(8,12,16,0.4)");
            c.fill();
            c.restore();
            words(c, &i.says, mid[0], y + 0.5, if i.says.len() > 2 { 9.5 } else { 13. } * k, "#ece9e1")?;
        }
        if i.open && !is_aside() {
            c.set_stroke_style_str("rgba(255,236,180,0.85)");
            c.set_line_width(1.5);
            c.stroke_rect(left, top, s, s);
        }
        left += step;
    }
    Ok(())
}
/// Where the champions' bars stand so that none covers another.
pub struct Stand {
    /// Which of `all` they are, and how far each goes up.
    who: Vec<usize>,
    up: Vec<f64>,
    /// How many pairs would cover each other where they belong.
    before: u32,
    /// With their words, as drawn.
    pub rooms: Vec<Room>,
}
pub fn stand(c: &Ctx, all: &[Over], k: f64) -> Stand {
    let (who, mut rooms): (Vec<usize>, Vec<Room>) = all.iter().enumerate().filter_map(|(i, o)| Some((i, room(c, o, k)?))).unzip();
    let before = pairs(&rooms);
    let up = apart(&rooms);
    rooms.iter_mut().zip(&up).for_each(|(r, u)| (r[1], r[3]) = (r[1] - u, r[3] - u));
    Stand { who, up, before, rooms }
}
/// `k`: size, 1 / [`UNIT`] is the size in the game's files; `stand`: of the same bars. Returns how many pairs of champions' bars and words cover each other: where they belong, and as drawn; and
/// what all bars take. The spells over them go to `icons`.
pub fn paint(c: &Ctx, all: &[Over], k: f64, Stand { who, up, before, mut rooms }: Stand, icons: &mut Vec<Icon>) -> Result<([u32; 2], Vec<Room>), JsValue> {
    c.set_text_align("center");
    c.set_text_baseline("middle");
    // (names and levels belong to their bars)
    let from = NOTED.with_borrow(|n| n.as_ref().map_or(0, Vec::len));
    for (i, o) in all.iter().enumerate() {
        let [x, mut y] = o.at.map(f64::round);
        y -= who.iter().position(|w| *w == i).map_or(0., |n| up[n].round());
        match &o.bar {
            Bar::Plain { frame: f, lines } => {
                let [w, h] = plain_size(&o.bar, k);
                let place = [(x - w / 2.).round(), y, w, h];
                frame(c, *f, place, k);
                let [all, has] = health(c, o, 0, place);
                for l in lines.iter().filter(|l| **l < has) {
                    fill(c, "#000000", (place[0] + w * l / all).round(), y, (2. * UNIT * k).round().max(1.), h);
                }
            }
            Bar::Ward { left, sign } => {
                if let Some([x, y, r]) = *sign {
                    own(c, [x, y], r)?;
                }
                let ([w, line, gap, h], [_, tall]) = (ward(k), plain_size(&o.bar, k));
                let x = (x - w / 2.).round();
                fill(c, DARK, x - 1., y - 1., w + 2., tall + 2.);
                if let Some(l) = left {
                    fill(c, "#e8ebee", x, y, (w * l).ceil(), line);
                }
                let y = y + tall - h;
                let Some((now, full)) = o.hp.filter(|h| h.1 > 0) else {
                    health(c, o, 0, [x, y, w, h]);
                    continue;
                };
                let edge = |i: i32| ((w + gap) * f64::from(i) / f64::from(full)).round();
                for i in 0..now.min(full) {
                    let (from, wide) = (x + edge(i), edge(i + 1) - edge(i) - gap);
                    fill(c, o.side.plain(), from, y, wide, h);
                    fill(c, "rgba(0,0,0,0.3)", from, y + (h / 2.).round(), wide, h - (h / 2.).round());
                }
            }
            Bar::Champion { name, face, level, mana, resource, shield, control, back, recall, chips } => {
                if let Some(b) = back {
                    words(c, b, x, y, 20. * k, "#ece9e1")?;
                    continue;
                }
                let k = k.max(LEAST);
                let u = UNIT * k;
                let whole = [x - WHOLE[0] * u / 2., y - HEALTH[1] * u];
                let place = |p: [f64; 4]| [(whole[0] + p[0] * u).round(), (whole[1] + p[1] * u).round(), (p[2] * u).round(), (p[3] * u).round().max(2.)];
                if let Some(f) = face {
                    let s = FACE * k;
                    let left = whole[0] - s + 1.;
                    fill(c, o.side.plain(), left, whole[1] + u, s, s);
                    c.draw_image_with_html_image_element_and_dw_and_dh(f, left + 2., whole[1] + u + 2., s - 4., s - 4.)?;
                }
                champion_frame(c, o.side, whole, u);
                words(c, &level.map_or("?".into(), |l| l.to_string()), whole[0] + (LEVEL[0] + LEVEL[2] / 2.) * u, whole[1] + (LEVEL[1] + LEVEL[3] / 2.) * u + 0.5, 14. * u, "#ebffff")?;
                let bar = place(HEALTH);
                let [bx, by, w, h] = bar;
                let [all, has] = health(c, o, *shield, bar);
                // a short line every hundred, a long one every thousand; fewer in a long bar
                if all > 0. {
                    for (part, thousand) in lines(all as i32).take_while(|l| l.0 * all < has) {
                        let (wide, high) = if thousand { ((2. * u).round().max(1.), h) } else { (1., (h * 6. / 11.).round()) };
                        fill(c, if thousand { "#000000" } else { "rgba(0,0,0,0.75)" }, (bx + w * part).round(), by, wide, high);
                    }
                }
                let below = place(MANA);
                let [_, my, _, mh] = below;
                match mana {
                    Some((n, f)) if *f > 0 => fill(c, resource.colour(), bx, my, w * (*n).clamp(0, *f) as f64 / *f as f64, mh),
                    Some(_) => {}
                    // not known
                    None => (0..6).for_each(|i| fill(c, "#59636f", bx + w * i as f64 / 6., my, w / 12., mh)),
                }
                let up = if chips.is_empty() { 0. } else { CHIPS * k };
                spells(c, chips, [x, whole[1] - 1. - CHIP * k / 2.], k, icons)?;
                words(c, name, x, y - up - 13. * u, 12. * k, "#ece9e1")?;
                if !control.is_empty() {
                    words(c, control, x, y - up - 13. * u - 15. * k, 13. * k, "#ffd166")?;
                }
                if let Some(d) = recall {
                    let ry = whole[1] + WHOLE[1] * u;
                    fill(c, DARK, bx - 1., ry, w + 2., 5. * k);
                    fill(c, "#8fe3ff", bx, ry + k, w * d.clamp(0., 1.), 3. * k);
                }
            }
        }
    }
    NOTED.with_borrow_mut(|n| n.iter_mut().for_each(|n| n.truncate(from)));
    let now = pairs(&rooms);
    rooms.extend(all.iter().filter_map(|o| plain_room(o, k)));
    rooms.iter().for_each(|r| mark(Kind::Bar, || *r));
    Ok(([before, now], rooms))
}
