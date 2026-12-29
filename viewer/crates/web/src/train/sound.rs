//! The game's own sounds and its cursor, if the pack has them (`ovr_league`).
use crate::cursor::{over_ground, Drawn};
use crate::dom::*;
use crate::ears::{Ears, Piece};
use crate::gold::Gold;
use crate::load::pause;
use crate::{load, option};
use ovr_league::ears::{ears, Matters};
use ovr_league::sounds::{unpack, Kind};
use ovr_league::{listed, sounds_file, CURSOR, ENEMY, FLASH, LIST};
use ovr_train::book::Shot;
use ovr_train::heard::Heard;
use ovr_train::setup::volume;
use ovr_train::silent::{why_silent, Sounds};
use ovr_train::At;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{AudioBuffer, HtmlElement};

/// Those of one shot; empty: there are none, or they are still on their way.
type Takes = Vec<(Kind, AudioBuffer)>;

/// So often it looks whether the pack has come.
const LOOK_AGAIN_MS: i32 = 10_000;

/// So long after a click it has to be awake.
const AWAKE_MS: i32 = 1000;
/// A sample that takes longer to come is not heard any more.
const SAMPLE_MS: f64 = 5000.;

pub struct Sound {
    pack: Rc<Pack>,
    /// See `setup::volume`.
    volume: f64,
    /// The moment of the round until which all was heard.
    pub until: f64,
}
#[derive(Default)]
struct Pack {
    /// Where it is.
    from: String,
    /// What it has for the trainer. Until its list is here, and if there is none: nothing.
    has: RefCell<HashSet<String>>,
    /// Whether it has sounds; None: not known yet.
    there: Cell<Option<bool>>,
    /// Some of the last ones could not be read.
    unread: Cell<bool>,
    /// It may be heard now.
    on: Cell<bool>,
    /// And the browser does not let it.
    asleep: Cell<bool>,
    /// So loud a sample is to be heard, if it is here by this time.
    sample: Cell<Option<(f64, f64)>>,
    /// Is set when there is something new to say of the sounds.
    news: Rc<Cell<bool>>,
    /// Those of the shots of the round, for when the list comes.
    wanted: RefCell<Vec<String>>,
    /// Made with the first click or the first sound.
    ears: RefCell<Option<Rc<Ears>>>,
    had: RefCell<HashMap<String, Takes>>,
    cursor: RefCell<Option<Drawn>>,
    /// That of a last hit.
    coin: RefCell<Option<Gold>>,
    /// So many of them began, for tests.
    coins: Cell<u32>,
}
impl Pack {
    fn sounds(&self) -> bool {
        self.has.borrow().iter().any(|f| f != CURSOR && f != ENEMY)
    }
    fn ears(&self) -> Option<Rc<Ears>> {
        let mut e = self.ears.borrow_mut();
        if e.is_none() {
            *e = Ears::new(usize::MAX).map(Rc::new);
        }
        e.clone()
    }
    /// Gets those that are there, each once.
    fn get(self: &Rc<Self>) {
        for k in self.wanted.take() {
            if !self.has.borrow().contains(&k) || self.had.borrow().contains_key(&k) {
                continue;
            }
            let Some(ears) = self.ears() else { return };
            self.had.borrow_mut().insert(k.clone(), vec![]);
            let me = self.clone();
            spawn_local(async move {
                let made = |(k, w): (Kind, ovr_league::sounds::Wave)| {
                    let b = ears.context().create_buffer(1, w.samples.len() as u32, w.rate as f32).ok()?;
                    b.copy_to_channel(&w.samples, 0).ok()?;
                    Some((k, b))
                };
                let all = |b: Vec<u8>| unpack(&b)?.into_iter().map(made).collect::<Option<Takes>>();
                match me.file(&k).await.and_then(|b| all(b).ok_or_else(|| format!("{k} is no file of sounds, or not whole"))) {
                    Ok(all) => {
                        me.had.borrow_mut().insert(k, all);
                        me.play_sample();
                    }
                    Err(e) => {
                        log(&e.into());
                        // (the next round tries again)
                        me.had.borrow_mut().remove(&k);
                        me.unread.set(true);
                        me.news.set(true);
                    }
                }
            });
        }
    }
    /// If one is asked for and here.
    fn play_sample(&self) {
        if self.had.borrow().get(FLASH).is_some_and(|all| !all.is_empty()) {
            if let Some((gain, _)) = self.sample.take().filter(|s| now() < s.1) {
                self.play(FLASH, Kind::Cast, gain, 0., 1.);
            }
        }
    }
    /// `near`: how loud for being this far away; `gain`: with it.
    fn play(&self, of: &str, kind: Kind, gain: f64, side: f64, near: f64) {
        let had = self.had.borrow();
        let (Some(all), Some(e)) = (had.get(of), &*self.ears.borrow()) else { return };
        let of: Vec<&AudioBuffer> = all.iter().filter(|t| t.0 == kind).map(|t| &t.1).collect();
        if of.is_empty() {
            return;
        }
        let one = of[(js_sys::Math::random() * of.len() as f64) as usize % of.len()];
        e.play(&[Piece(one, 1., 0.)], gain, side, Matters(0, near));
    }
    fn wake(self: &Rc<Self>) {
        self.on.set(true);
        let Some(e) = self.ears() else { return };
        e.wake();
        let me = self.clone();
        spawn_local(async move {
            if !e.awake() {
                pause(AWAKE_MS).await;
            }
            let asleep = me.on.get() && !e.awake();
            if me.asleep.replace(asleep) != asleep {
                me.news.set(true);
                if asleep {
                    log(&"The browser keeps the trainer's sound asleep after a click".into());
                }
            }
        });
    }
    async fn file(&self, name: &str) -> Result<Vec<u8>, String> {
        load::fetch(&format!("{}/{name}", self.from)).await
    }
}
/// Once for all rounds. As with the cursor: it can come a few minutes later.
async fn get_coin(pack: Weak<Pack>) {
    let Some(from) = pack.upgrade().map(|p| p.from.clone()) else { return };
    for _ in 0..crate::CURSOR_TIMES {
        let coin = Gold::get(&from).await;
        // (the trainer is closed)
        let Some(pack) = pack.upgrade() else { return };
        if coin.is_some() {
            pack.coin.replace(coin);
            return;
        }
        drop(pack);
        pause(crate::CURSOR_AGAIN_MS).await;
    }
}
/// Where in the pack they are; None: those of Flash.
fn key(s: Option<&Shot>) -> String {
    s.map_or(FLASH.into(), |s| sounds_file(s.champion, &s.spell, &s.missile))
}
impl Sound {
    /// `news`: is set when there is something new to say of the sounds.
    pub fn new(options: &JsValue, stage: &HtmlElement, news: Rc<Cell<bool>>) -> Sound {
        let from = option(options, "assets").and_then(|v| v.as_string()).map(|u| u.trim_end_matches('/').to_string());
        let number = |name: &str| option(options, name).and_then(|v| v.as_f64());
        let there = Cell::new(from.is_none().then_some(false));
        let pack = Rc::new(Pack { from: from.unwrap_or_default(), there, news, ..Default::default() });
        if pack.there.get().is_none() {
            spawn_local(get_coin(Rc::downgrade(&pack)));
            let (pack, stage, scale) = (pack.clone(), stage.clone(), number("cursor"));
            spawn_local(async move {
                let mut cursor = false;
                // (after an update the pack comes a few minutes later than the app, and an older one has the cursor alone)
                loop {
                    if let Ok(list) = pack.file(LIST).await {
                        *pack.has.borrow_mut() = listed(&list).into_iter().collect();
                    }
                    let there = pack.sounds();
                    if pack.there.replace(Some(there)) != Some(there) {
                        pack.news.set(true);
                    }
                    if there {
                        pack.get();
                    }
                    if !cursor && pack.has.borrow().contains(CURSOR) {
                        cursor = true;
                        let made = over_ground(&stage, &pack.from, scale).await;
                        *pack.cursor.borrow_mut() = made;
                    }
                    if there {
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
        Sound { pack, volume: volume(number("volume")), until: 0. }
    }
    /// Why nothing is heard, in a sentence, or nothing. `chosen`: of `LOUD`.
    pub fn why_silent(&self, chosen: f64) -> &'static str {
        let p = &self.pack;
        why_silent(Sounds { there: p.there.get(), unread: p.unread.get(), asleep: p.asleep.get() }, chosen)
    }
    /// Gets those of these shots and of Flash.
    pub fn prepare<'a>(&mut self, shots: impl Iterator<Item = &'a Shot>) {
        *self.pack.wanted.borrow_mut() = shots.filter(|s| !s.made_up).map(Some).chain([None]).map(key).collect();
        self.pack.unread.set(false);
        if self.pack.sounds() {
            self.pack.get();
        }
    }
    /// A browser only lets it sound after a click, so this belongs into one, also if the sounds are still on their way.
    pub fn wake(&self) {
        self.pack.wake();
    }
    /// All goes silent at once.
    pub fn hush(&self) {
        self.pack.on.set(false);
        self.pack.ears.borrow().iter().for_each(|e| e.hush());
    }
    /// One sound to hear how loud `chosen` is: that of Flash. In a click, as `wake`.
    pub fn sample(&self, chosen: f64) {
        self.pack.sample.set((chosen > 0.).then(|| (chosen * self.volume, now() + SAMPLE_MS)));
        if chosen <= 0. {
            return;
        }
        self.wake();
        self.pack.play_sample();
        self.pack.wanted.borrow_mut().push(FLASH.into());
        if self.pack.sounds() {
            self.pack.unread.set(false);
            self.pack.get();
        }
    }
    /// `middle`: of the picture. `chosen`: of `LOUD`.
    pub fn play(&self, h: &Heard, middle: At, chosen: f64) {
        let (near, side) = ears(h.at, middle);
        self.pack.play(&key(h.shot), h.kind, near * chosen * self.volume, side, near);
    }
    /// So many last hits. `chosen`: of `LOUD`.
    pub fn coins(&self, n: usize, chosen: f64) {
        let loud = (chosen * self.volume).min(1.);
        let ears = self.pack.ears.borrow();
        let (Some(coin), Some(e)) = (&*self.pack.coin.borrow(), ears.as_ref().filter(|e| e.awake() && loud > 0.)) else { return };
        for _ in 0..n {
            coin.play(e, loud);
            self.pack.coins.set(self.pack.coins.get() + 1);
        }
    }
    /// How many coins began, for tests.
    pub fn coins_began(&self) -> u32 {
        self.pack.coins.get()
    }
}
impl Drop for Sound {
    fn drop(&mut self) {
        self.pack.ears.take();
        self.pack.cursor.take();
    }
}
