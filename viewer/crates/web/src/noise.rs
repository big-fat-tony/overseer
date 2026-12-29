//! The replay's sounds: attacks and abilities of the champions, their deaths and their way home, and the turrets, from files that came with the pack or a
//! little later. Without them it is silent.
use crate::ears::{Ears, Piece, Sounding, USUAL};
use crate::gold::Gold;
use crate::{load, log};
use ovr_league::bank::{bank_file, Bank, Layer};
use ovr_league::ears::{chosen, ears, first, kept, Fresh, Matters};
use ovr_motion::heard::{Heard, DEATH, HOME, RECALL};
use ovr_player::format::{Team, PLAYERS};
use ovr_player::Replay;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{AudioBuffer, OfflineAudioContext};

/// More at once is only noise, and what matters least goes first. (A guess.)
const MOST: usize = 24;
/// Faster than this it is silent.
pub const FASTEST: f64 = 2.;
/// So long between two pictures is a gap and not playing.
pub const GAP_MS: f64 = 1000.;
/// What is unpacked has so many samples a second: half the memory, and what is lost is above 12 kHz.
const RATE: f32 = 24_000.;
/// Whether it is on and how loud, if the user chose that.
const KEPT: &str = "overseer.viewer.sound";
const FLASH: &str = "flash";
/// What sounds the same for everybody: the turrets, the way home.
const SHARED: &str = "shared";
/// In that file: whom one follows dies.
const OWN_DEATH: &str = "own-death";

/// The sounds of one file, unpacked.
struct Ready {
    bank: Bank,
    audio: Vec<Option<AudioBuffer>>,
}
#[derive(Default)]
struct Files {
    /// By champion, lower case. None: on its way, or it could not be read.
    ready: RefCell<HashMap<String, Option<Ready>>>,
    /// Pieces of audio this browser could not read.
    unread: Cell<u32>,
}
pub struct Noise {
    ears: Option<Ears>,
    /// Those that end at a moment of the game.
    lasting: Vec<(f64, Sounding)>,
    /// By whom, on whom, and its audio.
    fresh: Fresh<(u32, Option<u32>, u16)>,
    files: Rc<Files>,
    /// Of a last hit.
    pub gold: Option<Gold>,
    pub on: bool,
    /// 0 to 1.
    pub loud: f64,
    /// Something else is heard now, as the game's video.
    quiet: bool,
    /// With whose eyes it was heard last.
    eyes: Option<Team>,
    /// The game asked for its files, and none of them is here.
    none: bool,
    /// When the browser was asked last to let it sound.
    asked: f64,
    /// Since when it should be heard and the browser does not let it.
    waits: Option<f64>,
    /// The user clicked or pressed a key. Before that every browser keeps it asleep, and that is no fault.
    clicked: bool,
    /// Since when it is asleep although they did.
    refused: Option<f64>,
    /// That is in the log.
    told: bool,
    /// Why it does not start as loud as the game, until the user chooses.
    why: &'static str,
}
impl Noise {
    /// `game`: how loud the user's game is. It only says how loud this starts; a muted game does not silence it.
    pub fn new(game: Option<f64>) -> Noise {
        let said = storage().and_then(|s| s.get_item(KEPT).ok()?).unwrap_or_default();
        let (on, loud) = chosen(&said);
        let (loud, why) = loud.map_or_else(|| first(game), |v| (v.clamp(0., 1.), ""));
        Noise {
            ears: None,
            lasting: vec![],
            fresh: Fresh::default(),
            files: Default::default(),
            gold: None,
            on,
            loud,
            quiet: false,
            eyes: None,
            none: false,
            asked: f64::MIN,
            waits: None,
            clicked: false,
            refused: None,
            told: false,
            why,
        }
    }
    /// The user clicked or pressed a key. A browser only lets it sound after that, so it is made and woken now, also if the sounds are still on their way.
    /// `real`: by the user, not made by a program, which wakes nothing.
    pub fn touched(&mut self, real: bool) {
        if !self.on {
            return;
        }
        self.clicked |= real;
        if self.ears.is_none() {
            self.ears = Ears::new(MOST);
        }
        self.ears.iter().for_each(Ears::wake);
    }
    /// It should be heard, and the browser keeps it asleep.
    pub fn asleep(&self, now: f64) -> bool {
        self.waits.is_some_and(|t| now - t > GAP_MS)
    }
    /// What there is to say beside the slider, or nothing.
    pub fn note(&self, now: f64) -> &'static str {
        match () {
            _ if !self.on => "",
            _ if self.none => "The sounds aren't here yet.",
            _ if self.files.ready.borrow().is_empty() => "",
            _ if self.asleep(now) => "The sound is still asleep. Click once to wake it.",
            _ => self.why,
        }
    }
    pub fn turn(&mut self) {
        self.on = !self.on;
        // (whoever turns it on wants to hear something)
        if self.on && self.loud <= 0. {
            self.loud = USUAL;
        }
        self.changed();
    }
    pub fn set_loud(&mut self, v: f64) {
        self.loud = v.clamp(0., 1.);
        self.on = self.loud > 0.;
        self.changed();
    }
    fn changed(&mut self) {
        self.why = "";
        if let Some(s) = storage() {
            let _ = s.set_item(KEPT, &kept(self.on, self.loud));
        }
        if !self.on {
            self.stop();
        }
        self.asked = f64::MIN;
    }
    pub fn set_quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
        if quiet {
            self.stop();
        }
    }
    pub fn audible(&self) -> bool {
        self.on && !self.quiet && self.ears.is_some()
    }
    /// Whether these are not the ones of the last time.
    pub fn other_eyes(&mut self, eyes: Option<Team>) -> bool {
        std::mem::replace(&mut self.eyes, eyes) != eyes
    }
    /// All that sounds is over at once.
    pub fn stop(&mut self) {
        (self.waits, self.refused) = (None, None);
        self.lasting.clear();
        self.fresh = Fresh::default();
        self.ears.iter().for_each(Ears::stop);
    }
    /// Another game.
    pub fn forget(&mut self) {
        self.stop();
        self.files = Default::default();
        self.none = false;
    }
    /// Whether the sounds of this champion can be heard now.
    pub fn has(&self, champion: &str) -> bool {
        self.files.ready.borrow().get(&champion.to_lowercase()).is_some_and(Option::is_some)
    }
    /// The files a game asks for.
    pub fn wanted(r: &Replay) -> Vec<String> {
        let all = r.meta().map_or(&[][..], |m| &m.players);
        if all.is_empty() {
            return vec![];
        }
        let mut names: Vec<String> = all.iter().map(|p| p.champion.to_lowercase()).chain([FLASH, SHARED].map(String::from)).collect();
        names.sort();
        names.dedup();
        names
    }
    /// Loads those of `names` that are among the files that are there, each once.
    pub fn get(&mut self, from: &str, names: &[String], there: &[String]) {
        self.none = !names.iter().any(|n| there.contains(&bank_file(n)));
        for name in names.iter().filter(|n| there.contains(&bank_file(n))) {
            if self.files.ready.borrow().contains_key(name) {
                continue;
            }
            if self.ears.is_none() {
                self.ears = Ears::new(MOST);
            }
            self.files.ready.borrow_mut().insert(name.clone(), None);
            let (url, name, files) = (format!("{from}/{}", bank_file(name)), name.clone(), Rc::downgrade(&self.files));
            spawn_local(async move {
                match read(&url, &files).await {
                    Ok(one) => {
                        if let Some(f) = files.upgrade() {
                            f.ready.borrow_mut().insert(name, Some(one));
                        }
                    }
                    // (it only stays silent)
                    Err(e) => log(&e.into()),
                }
            });
        }
    }
    /// `t`: of the game. `middle`: of the picture. `last`: who is followed.
    pub fn play(&mut self, r: &Replay, t: f64, all: &[Heard], middle: [f64; 2], last: Option<u8>, now: f64) {
        self.lasting.retain(|(until, s)| {
            if *until <= t {
                s.stop();
            }
            *until > t
        });
        let Some(e) = &self.ears else { return };
        if !e.awake() {
            // (what began before the first click is not made up for)
            if now - self.asked > GAP_MS {
                self.asked = now;
                e.wake();
            }
            self.waits.get_or_insert(now);
            if self.clicked && now - *self.refused.get_or_insert(now) > GAP_MS && !self.told {
                self.told = true;
                log(&"The browser keeps the replay's sound asleep after a click".into());
            }
            return;
        }
        (self.waits, self.refused) = (None, None);
        let ready = self.files.ready.borrow();
        for h in all {
            let (near, side) = ears(h.at, middle);
            if near <= 0. {
                continue;
            }
            let own = || Some(r.meta()?.players.get(h.by as usize)?.champion.to_lowercase());
            let followed = last.map(u32::from).is_some_and(|p| h.by == p || h.on == Some(p));
            let name = match &*h.spell {
                ovr_motion::heard::FLASH => Some(FLASH.to_string()),
                RECALL | HOME => Some(SHARED.to_string()),
                _ if h.by >= PLAYERS as u32 => Some(SHARED.to_string()),
                _ => own(),
            };
            let m = match () {
                _ if followed => 2,
                _ if h.spell.contains("attack") => 0,
                _ => 1,
            };
            let mut one = |file: &str, spell: &str| {
                let f = ready.get(file)?.as_ref()?;
                let s = f.bank.find(spell, h.kind).filter(|s| !s.takes.is_empty())?;
                let what = s.takes.iter().flatten().map(|l| l.audio).min()?;
                if !self.fresh.first(h.t, (h.by, h.on, what)) {
                    return None;
                }
                let take = &s.takes[(js_sys::Math::random() * s.takes.len() as f64) as usize % s.takes.len()];
                let piece = |l: &Layer| Some(Piece(f.audio.get(usize::from(l.audio))?.as_ref()?, l.gain.into(), f64::from(l.delay) / 1000.));
                let pieces: Vec<Piece> = take.iter().filter_map(piece).collect();
                let began = e.begin(&pieces, near * self.loud, side, Matters(m, near))?;
                self.lasting.extend(h.until.map(|u| (u, began)));
                Some(())
            };
            name.and_then(|n| one(&n, &h.spell));
            if followed && h.spell == DEATH {
                one(SHARED, OWN_DEATH);
            }
        }
    }
    /// Whom one follows made a last hit.
    pub fn play_gold(&self) {
        if let (Some(g), Some(e)) = (&self.gold, self.ears.as_ref().filter(|e| e.awake())) {
            g.play(e, self.loud);
        }
    }
    /// For tests: how many champions are ready, how many pieces of audio, how many of those this browser could not read, how many sounds began.
    pub fn stats(&self) -> [u32; 4] {
        let ready = self.files.ready.borrow();
        let all = || ready.values().flatten();
        [all().count() as u32, all().map(|f| f.audio.len() as u32).sum(), self.files.unread.get(), self.ears.as_ref().map_or(0, Ears::began)]
    }
}
/// Gets one file and unpacks it. The browser does that beside the picture.
async fn read(url: &str, files: &Weak<Files>) -> Result<Ready, String> {
    let mut bank = Bank::unpack(&load::fetch(url).await?).ok_or_else(|| format!("{url} is no file of sounds, or not whole"))?;
    let by = OfflineAudioContext::new_with_number_of_channels_and_length_and_sample_rate(1, 1, RATE).map_err(|_| "no sound here")?;
    let mut audio = vec![];
    for piece in std::mem::take(&mut bank.audio) {
        let of = js_sys::Uint8Array::from(&piece[..]).buffer();
        let made = match by.decode_audio_data(&of) {
            Ok(p) => JsFuture::from(p).await.ok().and_then(|b| b.dyn_into().ok()),
            Err(_) => None,
        };
        // (another game was opened meanwhile)
        let f = files.upgrade().ok_or("no longer wanted")?;
        if made.is_none() {
            f.unread.set(f.unread.get() + 1);
        }
        audio.push(made);
    }
    Ok(Ready { bank, audio })
}
fn storage() -> Option<web_sys::Storage> {
    crate::dom::window().local_storage().ok()?
}
