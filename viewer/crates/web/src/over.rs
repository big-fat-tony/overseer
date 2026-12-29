//! Health bars over the 3D picture, drawn as the game does.
use ovr_player::room::{apart, pairs, Room};
use std::cell::{Cell, RefCell};
use wasm_bindgen::JsValue;
use web_sys::{CanvasRenderingContext2d as Ctx, HtmlImageElement};

pub enum Bar<'a> {
    /// `face`: its portrait, before the level.
    Champion { name: &'a str, face: Option<HtmlImageElement>, level: Option<i32>, mana: Option<(i32, i32)>, shield: i32, control: &'a str, back: Option<String>, recall: Option<f64>, chips: Vec<Chip> },
    Unit { width: f64, height: f64 },
    /// A piece for every hit it takes, and over them how much of its time is left, 0-1; None: it has none, or nobody is told.
    Ward { left: Option<f64> },
    /// Turrets, inhibitors, the nexus: with a golden frame, in thirds.
    Building,
}
/// A spell over a champion's bar.
pub struct Chip {
    pub picture: Option<HtmlImageElement>,
    /// Stands there while there is no picture.
    pub letter: &'static str,
    /// The seconds left; empty: it is ready.
    pub says: String,
    /// How much of the wait is left, 0-1.
    pub part: f64,
}
pub struct Over<'a> {
    /// Where the bar's middle goes, in pixels of the page.
    pub at: [f64; 2],
    pub colour: &'a str,
    /// (now, full); None: not known.
    pub hp: Option<(i32, i32)>,
    /// How much it had a moment ago, if that was more: what it lost shows for a moment.
    pub before: Option<f64>,
    pub bar: Bar<'a>,
}
pub const FONT: &str = "Barlow, 'Segoe UI', system-ui, sans-serif";
const DARK: &str = "#0b1014";
/// A spell is this wide and high, six are as wide as the bar; and what is between two.
const CHIP: f64 = 21.;
const GAP: f64 = 2.;
/// So much higher the name stands for them.
const CHIPS: f64 = CHIP + 2.;
/// A portrait is this wide and high.
const FACE: f64 = 27.;

/// A ward's bar inside its frame: this wide, a line for the time, what is between that and the health, the health. Measured in the game's picture.
const WARD: [f64; 4] = [60., 2., 1., 4.];
/// The same in whole pixels, else the thin lines blur.
fn ward(k: f64) -> [f64; 4] {
    WARD.map(|v| (v * k).round().max(1.))
}
/// How wide and high a unit's or a building's bar is, without its frame.
pub fn plain_size(bar: &Bar, k: f64) -> [f64; 2] {
    match *bar {
        Bar::Unit { width, height } => [width * k, (height * k).max(2.)],
        Bar::Ward { left } => {
            let [w, line, gap, h] = ward(k);
            [w, h + if left.is_some() { line + gap } else { 0. }]
        }
        Bar::Building => [236. * k, 13. * k],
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
}
fn fill(c: &Ctx, colour: &str, x: f64, y: f64, w: f64, h: f64) {
    if is_aside() {
        return;
    }
    c.set_fill_style_str(colour);
    c.fill_rect(x, y, w.max(0.), h);
}
/// The filled part, with the shield after it; a hatch if nothing is known.
fn health(c: &Ctx, o: &Over, shield: i32, x: f64, y: f64, w: f64, h: f64) -> f64 {
    fill(c, "rgba(8,12,16,0.92)", x, y, w, h);
    let Some((now, full)) = o.hp.filter(|h| h.1 > 0) else {
        let mut i = 0.;
        while i < w {
            fill(c, "#59636f", x + i, y, 2., h);
            i += 5.;
        }
        return 0.;
    };
    let all = full.max(now + shield) as f64;
    if let Some(b) = o.before.filter(|b| *b > now as f64) {
        fill(c, "#f2d9c0", x, y, w * (b / all).min(1.), h);
    }
    fill(c, o.colour, x, y, w * now.max(0) as f64 / all, h);
    // lighter above, as a rounded bar would be
    fill(c, "rgba(255,255,255,0.18)", x, y, w * now.max(0) as f64 / all, h * 0.4);
    fill(c, "#d9dfe6", x + w * now.max(0) as f64 / all, y, w * shield as f64 / all, h);
    all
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
    let k = k.max(0.6);
    let w = [131. * k + 4. + if face.is_some() { 2. * FACE * k } else { 0. }, wide(name, 12. * k), wide(control, 13. * k)].into_iter().fold(0., f64::max) / 2.;
    let top = if !control.is_empty() { 33. } else if !name.is_empty() { 17. } else { 3. } + if chips.is_empty() { 0. } else { CHIPS };
    let bottom = if recall.is_some() { 24. } else { 19. };
    Some([x - w, y - top * k, x + w, y + bottom * k])
}
/// The same of a unit's or a building's bar.
fn plain_room(o: &Over, k: f64) -> Option<Room> {
    let edge = match o.bar {
        Bar::Unit { .. } | Bar::Ward { .. } => 1.,
        Bar::Building => 3.,
        Bar::Champion { .. } => return None,
    };
    let [w, h] = plain_size(&o.bar, k);
    let [x, y] = o.at.map(f64::round);
    Some([x - w / 2. - edge, y - edge, x + w / 2. + edge, y + h + edge])
}
/// Spells beside each other around a place: as they are when ready; else dark, the part that is left more so, with the seconds.
fn spells(c: &Ctx, all: &[Chip], [x, y]: [f64; 2], k: f64) -> Result<(), JsValue> {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let (s, step) = (CHIP * k, (CHIP + GAP) * k);
    let mut left = x - (step * all.len() as f64 - GAP * k) / 2.;
    for i in all {
        let (top, mid) = (y - s / 2., [left + s / 2., y]);
        fill(c, DARK, left, top, s, s);
        match &i.picture {
            Some(p) => c.draw_image_with_html_image_element_and_dw_and_dh(p, left + 1., top + 1., s - 2., s - 2.)?,
            None if i.says.is_empty() => words(c, i.letter, mid[0], y + 0.5, 13. * k, "#ece9e1")?,
            None => {}
        }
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
            words(c, &i.says, mid[0], y + 0.5, if i.says.len() > 2 { 11. } else { 13. } * k, "#ece9e1")?;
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
/// `k`: size, 1 for a picture 1080 pixels high; `stand`: of the same bars. Returns how many pairs of champions' bars and words cover each other: where they belong, and as drawn; and
/// what all bars take.
pub fn paint(c: &Ctx, all: &[Over], k: f64, Stand { who, up, before, mut rooms }: Stand) -> Result<([u32; 2], Vec<Room>), JsValue> {
    c.set_text_align("center");
    c.set_text_baseline("middle");
    // (names and levels belong to their bars)
    let from = NOTED.with_borrow(|n| n.as_ref().map_or(0, Vec::len));
    for (i, o) in all.iter().enumerate() {
        let [x, mut y] = o.at.map(f64::round);
        y -= who.iter().position(|w| *w == i).map_or(0., |n| up[n].round());
        match &o.bar {
            Bar::Unit { width, height } => {
                let (w, h) = (width * k, (height * k).max(2.));
                fill(c, DARK, x - w / 2. - 1., y - 1., w + 2., h + 2.);
                health(c, o, 0, x - w / 2., y, w, h);
            }
            Bar::Ward { left } => {
                let ([w, line, gap, h], [_, tall]) = (ward(k), plain_size(&o.bar, k));
                let x = (x - w / 2.).round();
                fill(c, DARK, x - 1., y - 1., w + 2., tall + 2.);
                if let Some(l) = left {
                    fill(c, "#e8ebee", x, y, (w * l).ceil(), line);
                }
                let y = y + tall - h;
                let Some((now, full)) = o.hp.filter(|h| h.1 > 0) else {
                    health(c, o, 0, x, y, w, h);
                    continue;
                };
                let edge = |i: i32| ((w + gap) * f64::from(i) / f64::from(full)).round();
                for i in 0..now.min(full) {
                    let (from, wide) = (x + edge(i), edge(i + 1) - edge(i) - gap);
                    fill(c, o.colour, from, y, wide, h);
                    fill(c, "rgba(0,0,0,0.3)", from, y + (h / 2.).round(), wide, h - (h / 2.).round());
                }
            }
            Bar::Building => {
                let (w, h) = (236. * k, 13. * k);
                let left = x - w / 2.;
                fill(c, "#8a7440", left - 3., y - 3., w + 6., h + 6.);
                fill(c, DARK, left - 1., y - 1., w + 2., h + 2.);
                health(c, o, 0, left, y, w, h);
                (1..3).for_each(|i| fill(c, DARK, left + w * i as f64 / 3. - 1., y, 2., h));
            }
            Bar::Champion { name, face, level, mana, shield, control, back, recall, chips } => {
                if let Some(b) = back {
                    words(c, b, x, y, 20. * k, "#ece9e1")?;
                    continue;
                }
                let k = k.max(0.6);
                let (w, h, box_w) = (108. * k, 11. * k, 23. * k);
                let left = x - (w + box_w) / 2.;
                fill(c, DARK, left - 1.5, y - 1.5, box_w + w + 4., h + 6. * k + 3.);
                if let Some(f) = face {
                    let s = FACE * k;
                    fill(c, o.colour, left - 1.5 - s, y - 5. * k, s, s);
                    c.draw_image_with_html_image_element_and_dw_and_dh(f, left + 0.5 - s, y - 5. * k + 2., s - 4., s - 4.)?;
                }
                words(c, &level.map_or("?".into(), |l| l.to_string()), left + box_w / 2., y + (h + 5. * k) / 2. + 0.5, 13. * k, "#ece9e1")?;
                let bx = left + box_w;
                let all = health(c, o, *shield, bx, y, w, h);
                // a line every hundred, a stronger one every thousand
                if all > 0. {
                    let mut n = 100;
                    while (n as f64) < all {
                        let thousand = n % 1000 == 0;
                        fill(c, "rgba(0,0,0,0.75)", bx + w * n as f64 / all - 0.5, y, if thousand { 2. } else { 1. }, if thousand { h } else { h * 0.55 });
                        n += 100;
                    }
                }
                let my = y + h + 1.5 * k;
                match mana {
                    Some((n, f)) if *f > 0 => {
                        fill(c, "rgba(8,12,16,0.92)", bx, my, w, 3.5 * k);
                        fill(c, "#6fb4f2", bx, my, w * (*n).clamp(0, *f) as f64 / *f as f64, 3.5 * k);
                    }
                    Some(_) => fill(c, "#2a323c", bx, my, w, 3.5 * k),
                    // not known
                    None => (0..6).for_each(|i| fill(c, "#59636f", bx + w * i as f64 / 6., my, w / 12., 3.5 * k)),
                }
                let up = if chips.is_empty() { 0. } else { CHIPS * k };
                spells(c, chips, [x, y - 3. - CHIP * k / 2.], k)?;
                words(c, name, x, y - up - 10. * k, 12. * k, "#ece9e1")?;
                if !control.is_empty() {
                    words(c, control, x, y - up - 25. * k, 13. * k, "#ffd166")?;
                }
                if let Some(d) = recall {
                    fill(c, DARK, bx - 1., my + 6. * k, w + 2., 5. * k);
                    fill(c, "#8fe3ff", bx, my + 7. * k, w * d.clamp(0., 1.), 3. * k);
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
