//! The small map with the game's own pictures, where the pack has them.
use super::*;
use ovr_player::small::{building, camp, size, turret, unit, ward, Sign, CHAMPION};
use ovr_scene::small::{SmallMap, GROUND};
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, HtmlImageElement, Url};

/// What lies under the ground's picture: its walls are clear.
const WALLS: &str = "#0b1110";
/// The marks of buildings, as the game tints them.
const BLUE_MARK: &str = "#62c4ea";
const RED_MARK: &str = "#d8444d";
/// And the minions.
const BLUE_DOT: &str = "#1f97dc";
const RED_DOT: &str = "#e23c3c";
/// An inhibitor that is down.
const DOWN: &str = "#5c6468";
/// So thick is the dark over what the team doesn't see, of 255.
pub const DARK: u8 = 125;
/// Grubs this close to each other are one camp and have one mark, in map units.
const ONE_CAMP: f64 = 700.;
/// A monster this close to a camp with its mark belongs to it.
const OF_CAMP: f64 = 1200.;

struct Mark {
    picture: HtmlImageElement,
    size: f32,
    least: f32,
    grey: bool,
}
/// A mark in a colour, as many pixels wide as it is drawn.
type Key = (&'static str, &'static str, u32);
pub struct Small {
    reaches: [f64; 2],
    marks: HashMap<String, Mark>,
    made: RefCell<HashMap<Key, HtmlCanvasElement>>,
}
impl Drop for Small {
    fn drop(&mut self) {
        self.forget();
    }
}
async fn picture(png: &[u8]) -> Result<HtmlImageElement, JsValue> {
    let all = js_sys::Array::of1(&js_sys::Uint8Array::from(png));
    let url = Url::create_object_url_with_blob(&Blob::new_with_u8_array_sequence(&all)?)?;
    let i = HtmlImageElement::new()?;
    i.set_src(&url);
    let came = JsFuture::from(i.decode()).await;
    Url::revoke_object_url(&url)?;
    came.map(|_| i)
}
impl Small {
    pub async fn new(m: SmallMap) -> Result<Small, JsValue> {
        let mut marks = HashMap::new();
        for x in &m.marks {
            marks.insert(x.name.clone(), Mark { picture: picture(&x.png).await?, size: x.size, least: x.least, grey: x.grey });
        }
        if !marks.contains_key(GROUND) {
            return Err("the small map has no ground".into());
        }
        Ok(Small { reaches: m.reaches.map(f64::from), marks, made: RefCell::default() })
    }
    fn forget(&self) {
        self.made.borrow_mut().drain().for_each(|c| give_back(&c.1));
    }
    /// The mark in this colour, made once for this size.
    fn made(&self, name: &'static str, colour: &'static str, m: &Mark, pixels: u32) -> Result<HtmlCanvasElement, JsValue> {
        let key = (name, if m.grey { colour } else { "" }, pixels);
        if let Some(c) = self.made.borrow().get(&key) {
            return Ok(c.clone());
        }
        // (the picture got another size: those of before are not needed)
        if self.made.borrow().len() > 200 {
            self.forget();
        }
        let e: HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
        e.set_width(pixels);
        e.set_height(pixels);
        let (c, w) = (context(&e)?, f64::from(pixels));
        js_sys::Reflect::set(&c, &"imageSmoothingQuality".into(), &"high".into())?;
        let draw = || c.draw_image_with_html_image_element_and_dw_and_dh(&m.picture, 0., 0., w, w);
        draw()?;
        if m.grey {
            c.set_global_composite_operation("multiply")?;
            c.set_fill_style_str(colour);
            c.fill_rect(0., 0., w, w);
            // (and clear again where the picture is)
            c.set_global_composite_operation("destination-in")?;
            draw()?;
        }
        self.made.borrow_mut().insert(key, e.clone());
        Ok(e)
    }
}
/// The dark over what the team doesn't see.
pub struct Dark {
    pub picture: HtmlCanvasElement,
    /// Its south west corner on the map, and how long its sides are.
    pub at: [f64; 2],
    pub side: f64,
}
impl Dark {
    /// `pixels`: RGBA, `wide` in a row. Drawn into the canvas of the one before.
    pub fn new(before: Option<Dark>, pixels: &[u8], wide: usize, (at, side): ([f32; 2], f32)) -> Result<Dark, JsValue> {
        let picture = match before {
            Some(d) => d.picture,
            None => document().create_element("canvas")?.unchecked_into(),
        };
        if picture.width() as usize != wide {
            picture.set_width(wide as u32);
            picture.set_height(wide as u32);
        }
        let i = web_sys::ImageData::new_with_u8_clamped_array(wasm_bindgen::Clamped(pixels), wide as u32)?;
        context(&picture)?.put_image_data(&i, 0., 0.)?;
        Ok(Dark { picture, at: at.map(f64::from), side: side.into() })
    }
}

fn tint(v: &View, team: Team) -> &'static str {
    if v.colours.shown(team) == Team::Red {
        RED_MARK
    } else {
        BLUE_MARK
    }
}

impl Painter {
    fn mark(&self, v: &View, m: &Small, name: &'static str, at: [f64; 2], colour: &'static str) -> Result<(), JsValue> {
        let Some(x) = m.marks.get(name) else { return Ok(()) };
        let (p, wide) = (v.camera.to_screen(at), size(x.size, x.least, self.size.0, v.pixel));
        let e = m.made(name, colour, x, (wide * self.size.2).round().max(1.) as u32)?;
        self.c.draw_image_with_html_canvas_element_and_dw_and_dh(&e, p[0] - wide / 2., p[1] - wide / 2., wide, wide)
    }
    /// How large a champion is on it.
    pub(super) fn head(&self, v: &View) -> f64 {
        size(CHAMPION[0], CHAMPION[1], self.size.0, v.pixel) / 2.
    }
    pub(super) fn small(&self, v: &View, m: &Small) -> Result<(), JsValue> {
        let (c, (w, h, ratio), s) = (&self.c, self.size, v.camera.scale());
        c.set_transform(ratio, 0., 0., ratio, 0., 0.)?;
        c.set_global_alpha(1.);
        c.set_fill_style_str(WALLS);
        c.fill_rect(0., 0., w, h);
        let o = v.camera.to_screen([0., m.reaches[1]]);
        c.draw_image_with_html_image_element_and_dw_and_dh(&m.marks[GROUND].picture, o[0], o[1], m.reaches[0] * s, m.reaches[1] * s)?;
        if let Some(d) = v.dark {
            let o = v.camera.to_screen([d.at[0], d.at[1] + d.side]);
            c.draw_image_with_html_canvas_element_and_dw_and_dh(&d.picture, o[0], o[1], d.side * s, d.side * s)?;
        }
        c.set_text_align("center");
        c.set_text_baseline("middle");
        for (team, at) in &v.nexus {
            self.mark(v, m, "nexus", *at, tint(v, *team))?;
        }
        for (n, b) in v.replay.buildings(v.t as Ms).enumerate() {
            let x = b.building;
            // (of a turret that fell nothing is left, an inhibitor comes back)
            match building(x.kind) {
                Some(mut mark) if b.standing => {
                    if mark == "turret" {
                        mark = turret(v.platings.get(n).copied().flatten().map(|p| p.0));
                    }
                    self.mark(v, m, mark, x.at.map(f64::from), tint(v, x.team))?
                }
                Some(n) if x.kind == BuildingKind::Crystal => self.mark(v, m, n, x.at.map(f64::from), DOWN)?,
                _ => {}
            }
        }
        let mut units: Vec<UnitNow> = v.replay.units_for(v.sight.team(), v.t).collect();
        units.sort_by_key(|u| order(u.unit.kind));
        let mut grubs: Vec<[f64; 2]> = vec![];
        let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let camps: Vec<(Sign, [f64; 2])> = v.camps.iter().map(|c| (camp(&c.name), c.at.map(f64::from))).collect();
        for (sign, at) in &camps {
            if let Sign::Mark(n) = sign {
                self.mark(v, m, n, *at, v.colour(Team::Neutral))?;
            }
        }
        for u in &units {
            match unit(u.unit.kind, u.unit.name.as_deref()) {
                Sign::Mark(_) if u.unit.kind == UnitKind::Grub && grubs.iter().any(|g| far(*g, u.at) < ONE_CAMP) => {}
                s if u.unit.team == Team::Neutral && camps.iter().any(|c| c.0 == s && far(c.1, u.at) < OF_CAMP) => {}
                Sign::Mark(n) => {
                    if u.unit.kind == UnitKind::Grub {
                        grubs.push(u.at);
                    }
                    let dot = match v.colours.shown(u.unit.team) {
                        Team::Blue => BLUE_DOT,
                        Team::Red => RED_DOT,
                        Team::Neutral => v.colour(Team::Neutral),
                    };
                    self.mark(v, m, n, u.at, dot)?
                }
                Sign::Ours => {
                    let enemy = v.colours.shown(u.unit.team) == Team::Red;
                    let left = v.replay.ward_ends(u.unit, v.t).filter(|_| !enemy);
                    match ward(u.unit.kind, enemy, left) {
                        Some(n) => self.mark(v, m, n, u.at, "")?,
                        None => self.unit(v, u)?,
                    }
                }
                Sign::None => {}
            }
        }
        self.champions(v, &v.replay.champions(v.t))?;
        self.over_all(v)
    }
}
