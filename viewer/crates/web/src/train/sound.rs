//! The game's own sounds and its cursor, if the pack has them (`ovr_league`).
use crate::dom::*;
use crate::{load, option};
use ovr_league::cursor::{side, Picture};
use ovr_league::sounds::{unpack, Kind};
use ovr_league::{listed, sounds_file, CURSOR, FLASH, LIST};
use ovr_train::book::Shot;
use ovr_train::heard::Heard;
use ovr_train::setup::volume;
use ovr_train::At;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use wasm_bindgen::{prelude::*, Clamped, JsCast};
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{AudioBuffer, AudioContext, AudioContextState, Blob, HtmlElement, ImageData, Url};

/// Those of one shot; empty: there are none, or they are still on their way.
type Takes = Vec<(Kind, AudioBuffer)>;

/// So often it looks whether the pack has come.
const LOOK_AGAIN_MS: i32 = 10_000;
/// After a click it sounds within this time, or not at all.
const WAKES_MS: i32 = 500;

pub struct Sound {
    pack: Rc<Pack>,
    /// See `setup::volume`.
    volume: f64,
    came: Rc<Cell<bool>>,
    /// The moment of the round until which all was heard.
    pub until: f64,
}
#[derive(Default)]
struct Pack {
    /// Where it is.
    from: String,
    /// What it has for the trainer. Until its list is here, and if there is none: nothing.
    has: RefCell<HashSet<String>>,
    /// It was asked at least once.
    looked: Cell<bool>,
    /// A sample was asked for, and the browser did not let it sound.
    asleep: Cell<bool>,
    /// Those of the shots of the round, for when the list comes.
    wanted: RefCell<Vec<String>>,
    /// Made with the first sound: a page that is silent needs none.
    ears: RefCell<Option<AudioContext>>,
    had: RefCell<HashMap<String, Takes>>,
    /// The address of the cursor's picture.
    cursor: RefCell<Option<String>>,
}
impl Pack {
    fn sounds(&self) -> bool {
        self.has.borrow().iter().any(|f| f != CURSOR)
    }
    /// Gets those that are there, each once.
    fn get(self: &Rc<Self>) {
        for k in self.wanted.take() {
            if !self.has.borrow().contains(&k) || self.had.borrow().contains_key(&k) {
                continue;
            }
            if self.ears.borrow().is_none() {
                *self.ears.borrow_mut() = AudioContext::new().ok();
            }
            let Some(ears) = self.ears.borrow().clone() else { return };
            self.had.borrow_mut().insert(k.clone(), vec![]);
            let me = self.clone();
            spawn_local(async move {
                let Some(all) = me.file(&k).await.and_then(|b| unpack(&b)) else { return };
                let made = |(k, w): (Kind, ovr_league::sounds::Wave)| {
                    let b = ears.create_buffer(1, w.samples.len() as u32, w.rate as f32).ok()?;
                    b.copy_to_channel(&w.samples, 0).ok()?;
                    Some((k, b))
                };
                me.had.borrow_mut().insert(k, all.into_iter().filter_map(made).collect());
            });
        }
    }
    async fn file(&self, name: &str) -> Option<Vec<u8>> {
        load::fetch(&format!("{}/{name}", self.from)).await.ok()
    }
}
async fn pause(ms: i32) {
    let wait = js_sys::Promise::new(&mut |done, _| drop(window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms)));
    let _ = JsFuture::from(wait).await;
}
/// Where in the pack they are; None: those of Flash.
fn key(s: Option<&Shot>) -> String {
    s.map_or(FLASH.into(), |s| sounds_file(s.champion, &s.spell, &s.missile))
}
impl Sound {
    /// `came`: is set when there is something new to say about them: see `some` and `trouble`.
    pub fn new(options: &JsValue, stage: &HtmlElement, came: Rc<Cell<bool>>) -> Sound {
        let from = option(options, "assets").and_then(|v| v.as_string()).map(|u| u.trim_end_matches('/').to_string());
        let number = |name: &str| option(options, name).and_then(|v| v.as_f64());
        let there = from.is_some();
        let pack = Rc::new(Pack { from: from.unwrap_or_default(), ..Default::default() });
        if there {
            let (pack, came, stage, wide) = (pack.clone(), came.clone(), stage.clone(), side(number("cursor").unwrap_or(0.5)));
            spawn_local(async move {
                // (after an update the pack comes a few minutes later than the app, its sounds perhaps later still)
                let mut cursor = false;
                loop {
                    if let Some(list) = pack.file(LIST).await {
                        *pack.has.borrow_mut() = listed(&list).into_iter().collect();
                    }
                    let first = !pack.looked.replace(true);
                    if pack.sounds() {
                        pack.get();
                    }
                    if first || pack.sounds() {
                        came.set(true);
                    }
                    if !cursor && pack.has.borrow().contains(CURSOR) {
                        cursor = true;
                        if let Some(p) = pack.file(CURSOR).await.and_then(|b| Picture::unpack(&b)) {
                            match put_cursor(&stage, &p.sized(wide)).await {
                                Ok(url) => *pack.cursor.borrow_mut() = Some(url),
                                Err(e) => log(&e),
                            }
                        }
                    }
                    if pack.sounds() {
                        return;
                    }
                    pause(LOOK_AGAIN_MS).await;
                    // (the trainer is closed)
                    if Rc::strong_count(&pack) == 1 {
                        return;
                    }
                }
            });
        }
        Sound { pack, volume: volume(number("volume")), came, until: 0. }
    }
    /// The pack has sounds.
    pub fn some(&self) -> bool {
        self.pack.sounds()
    }
    /// Why there is nothing to hear, if there should be.
    pub fn trouble(&self) -> Option<&'static str> {
        let p = &self.pack;
        if p.looked.get() && !p.sounds() {
            return Some("Not downloaded yet. They come with the League models.");
        }
        p.asleep.get().then_some("Your computer does not let the trainer sound yet. Pick a volume again.")
    }
    /// Gets those of these shots and of Flash.
    pub fn prepare<'a>(&mut self, shots: impl Iterator<Item = &'a Shot>) {
        *self.pack.wanted.borrow_mut() = shots.filter(|s| !s.made_up).map(Some).chain([None]).map(key).collect();
        if self.some() {
            self.pack.get();
        }
    }
    /// A browser only lets it sound after a click.
    pub fn wake(&self) {
        self.pack.ears.borrow().iter().for_each(|e| drop(e.resume()));
    }
    /// All goes silent at once.
    pub fn hush(&self) {
        self.pack.ears.borrow().iter().for_each(|e| drop(e.suspend()));
    }
    /// One sound to hear how loud that is: that of Flash.
    pub fn sample(&self, loud: f64) {
        self.wake();
        if let Some(ears) = self.pack.ears.borrow().clone() {
            let (pack, came) = (self.pack.clone(), self.came.clone());
            spawn_local(async move {
                pause(WAKES_MS).await;
                let asleep = ears.state() == AudioContextState::Suspended;
                if pack.asleep.replace(asleep) != asleep {
                    came.set(true);
                }
            });
        }
        self.play(&Heard { kind: Kind::Cast, shot: None, at: [0.; 2] }, [0.; 2], loud);
    }
    /// `middle`: of the picture. `loud`: of `LOUD`.
    pub fn play(&self, h: &Heard, middle: At, loud: f64) {
        let (near, side) = h.ears(middle);
        let (gain, Some(ears)) = (near * loud * self.volume, &*self.pack.ears.borrow()) else { return };
        let had = self.pack.had.borrow();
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
}
impl Drop for Sound {
    fn drop(&mut self) {
        self.pack.ears.take().iter().for_each(|e| drop(e.close()));
        self.pack.cursor.take().iter().for_each(|u| drop(Url::revoke_object_url(u)));
    }
}
/// The pointer over the ground looks as in the game, and is as large on the screen. Gives the address of its picture.
async fn put_cursor(stage: &HtmlElement, p: &Picture) -> Result<String, JsValue> {
    let c: web_sys::HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
    c.set_width(p.wide as u32);
    c.set_height(p.high as u32);
    let ink: web_sys::CanvasRenderingContext2d = c.get_context("2d")?.ok_or("no canvas")?.unchecked_into();
    ink.put_image_data(&ImageData::new_with_u8_clamped_array(Clamped(&p.rgba), p.wide as u32)?, 0., 0.)?;
    // (its pixels are the screen's, whatever the page is scaled by)
    let k = window().device_pixel_ratio();
    let [x, y] = p.tip().map(|v| (v as f64 / k).round());
    // (an address that only this page can make, and nobody else can use)
    let made = js_sys::Promise::new(&mut |done, failed| {
        if let Err(e) = c.to_blob(&done) {
            let _ = failed.call1(&JsValue::NULL, &e);
        }
    });
    let url = Url::create_object_url_with_blob(&JsFuture::from(made).await?.dyn_into::<Blob>()?)?;
    stage.style().set_property("--ovr-cursor", &format!("image-set(url({url}) {k}x) {x} {y}, crosshair"))?;
    Ok(url)
}
