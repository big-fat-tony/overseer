//! The game's own sounds and its cursor, if the pack has them (`ovr_league`).
use crate::dom::*;
use crate::{load, option};
use ovr_league::cursor::{side, Picture};
use ovr_league::sounds::{unpack, Kind};
use ovr_league::{sounds_file, CURSOR, FLASH};
use ovr_train::book::Shot;
use ovr_train::heard::Heard;
use ovr_train::At;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::{prelude::*, Clamped, JsCast};
use web_sys::{AudioBuffer, AudioContext, HtmlElement, ImageData};

/// As loud as this if the game's settings are not known.
const USUAL: f64 = 0.3;
/// Those of one shot; empty: there are none, or they are still on their way.
type Takes = Vec<(Kind, AudioBuffer)>;

pub struct Sound {
    /// Where the pack is.
    from: Option<String>,
    /// How loud the game is.
    game: f64,
    /// How large its settings say the cursor is.
    scale: f64,
    /// Made with the first shots: a page that is silent needs none.
    ears: Option<AudioContext>,
    had: Rc<RefCell<HashMap<String, Takes>>>,
    /// The moment of the round until which all was heard.
    pub until: f64,
}
/// Where in the pack they are; None: those of Flash.
fn key(s: Option<&Shot>) -> String {
    s.map_or(FLASH.into(), |s| sounds_file(s.champion, &s.spell, &s.missile))
}
impl Sound {
    pub fn new(options: &JsValue) -> Sound {
        let from = option(options, "assets").and_then(|v| v.as_string()).map(|u| u.trim_end_matches('/').to_string());
        let game = option(options, "volume").and_then(|v| v.as_f64()).unwrap_or(USUAL);
        let scale = option(options, "cursor").and_then(|v| v.as_f64()).unwrap_or(0.5);
        Sound { from, game, scale, ears: None, had: Rc::default(), until: 0. }
    }
    pub fn some(&self) -> bool {
        self.from.is_some()
    }
    /// Gets those of these shots and of Flash, each once.
    pub fn prepare<'a>(&mut self, shots: impl Iterator<Item = &'a Shot>) {
        let Some(from) = &self.from else { return };
        if self.ears.is_none() {
            self.ears = AudioContext::new().ok();
        }
        let Some(ears) = &self.ears else { return };
        for s in shots.filter(|s| !s.made_up).map(Some).chain([None]) {
            let k = key(s);
            if self.had.borrow().contains_key(&k) {
                continue;
            }
            self.had.borrow_mut().insert(k.clone(), vec![]);
            let (url, had, ears) = (format!("{from}/{k}"), self.had.clone(), ears.clone());
            wasm_bindgen_futures::spawn_local(async move {
                // (a champion without any is no trouble)
                let Some(all) = load::fetch(&url).await.ok().and_then(|b| unpack(&b)) else { return };
                let made = |(k, w): (Kind, ovr_league::sounds::Wave)| {
                    let b = ears.create_buffer(1, w.samples.len() as u32, w.rate as f32).ok()?;
                    b.copy_to_channel(&w.samples, 0).ok()?;
                    Some((k, b))
                };
                had.borrow_mut().insert(k, all.into_iter().filter_map(made).collect());
            });
        }
    }
    /// A browser only lets it sound after a click.
    pub fn wake(&self) {
        self.ears.iter().for_each(|e| drop(e.resume()));
    }
    /// All goes silent at once.
    pub fn hush(&self) {
        self.ears.iter().for_each(|e| drop(e.suspend()));
    }
    /// `middle`: of the picture. `loud`: next to the game's own settings.
    pub fn play(&self, h: &Heard, middle: At, loud: f64) {
        let (near, side) = h.ears(middle);
        let (gain, Some(ears)) = (near * loud * self.game, &self.ears) else { return };
        let had = self.had.borrow();
        let Some(all) = had.get(&key(h.shot)) else { return };
        let of: Vec<&AudioBuffer> = all.iter().filter(|t| t.0 == h.kind).map(|t| &t.1).collect();
        if of.is_empty() || gain <= 0. {
            return;
        }
        let one = of[(js_sys::Math::random() * of.len() as f64) as usize % of.len()];
        let go = || {
            let (source, volume, pan) = (ears.create_buffer_source()?, ears.create_gain()?, ears.create_stereo_panner()?);
            source.set_buffer(Some(one));
            volume.gain().set_value(gain as f32);
            pan.pan().set_value(side as f32);
            source.connect_with_audio_node(&volume)?.connect_with_audio_node(&pan)?.connect_with_audio_node(&ears.destination())?;
            source.start()
        };
        let gone: Result<(), JsValue> = go();
        gone.unwrap_or_else(|e| log(&e));
    }
    /// The pointer over the ground looks as in the game, and is as large on the screen.
    pub fn cursor(&self, stage: &HtmlElement) {
        let Some(url) = self.from.as_ref().map(|f| format!("{f}/{CURSOR}")) else { return };
        let (stage, wide) = (stage.clone(), side(self.scale));
        wasm_bindgen_futures::spawn_local(async move {
            let Some(p) = load::fetch(&url).await.ok().and_then(|b| Picture::unpack(&b)) else { return };
            if let Err(e) = put_cursor(&stage, &p.sized(wide)) {
                log(&e);
            }
        });
    }
}
impl Drop for Sound {
    fn drop(&mut self) {
        self.ears.take().iter().for_each(|e| drop(e.close()));
    }
}
fn put_cursor(stage: &HtmlElement, p: &Picture) -> Result<(), JsValue> {
    let c: web_sys::HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
    c.set_width(p.wide as u32);
    c.set_height(p.high as u32);
    let ink: web_sys::CanvasRenderingContext2d = c.get_context("2d")?.ok_or("no canvas")?.unchecked_into();
    ink.put_image_data(&ImageData::new_with_u8_clamped_array(Clamped(&p.rgba), p.wide as u32)?, 0., 0.)?;
    // (its pixels are the screen's, whatever the page is scaled by)
    let k = window().device_pixel_ratio();
    let [x, y] = p.tip().map(|v| (v as f64 / k).round());
    let words = format!("image-set(url({}) {k}x) {x} {y}, crosshair", c.to_data_url()?);
    stage.style().set_property("--ovr-cursor", &words)
}
