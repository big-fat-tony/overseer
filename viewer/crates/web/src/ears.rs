//! What makes sounds in the page, for the dodge trainer and the replay alike.
use crate::log;
use ovr_league::ears::{Matters, Voices};
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use web_sys::{AudioBuffer, AudioBufferSourceNode, AudioContext, AudioContextState};

pub use ovr_league::ears::USUAL;

/// One audio of a sound: how loud, and so many seconds later.
pub struct Piece<'a>(pub &'a AudioBuffer, pub f64, pub f64);

pub struct Ears {
    context: AudioContext,
    voices: RefCell<Voices<Vec<AudioBufferSourceNode>>>,
    began: Cell<u32>,
}
impl Ears {
    /// `most`: so many sounds at once.
    pub fn new(most: usize) -> Option<Ears> {
        Some(Ears { context: AudioContext::new().map_err(|e| log(&e)).ok()?, voices: RefCell::new(Voices::new(most)), began: Cell::default() })
    }
    pub fn context(&self) -> &AudioContext {
        &self.context
    }
    /// A browser only lets it sound after a click.
    pub fn wake(&self) {
        if !self.awake() {
            drop(self.context.resume());
        }
    }
    pub fn awake(&self) -> bool {
        self.context.state() == AudioContextState::Running
    }
    /// All goes silent at once, and goes on from there with `wake`.
    pub fn hush(&self) {
        drop(self.context.suspend());
    }
    /// All that sounds is over at once.
    #[allow(deprecated)] // (`stop` is the same method, listed twice)
    pub fn stop(&self) {
        self.voices.borrow_mut().clear().iter().flatten().for_each(|s| drop(s.stop()));
    }
    /// How many began so far, for tests.
    pub fn began(&self) -> u32 {
        self.began.get()
    }
    /// `gain`: 1 is as loud as the audio. `side`: -1 (left) to 1.
    pub fn play(&self, pieces: &[Piece], gain: f64, side: f64, m: Matters) {
        self.begin(pieces, gain, side, m);
    }
    /// The same; what it gives ends it. None: it did not begin.
    #[allow(deprecated)]
    pub fn begin(&self, pieces: &[Piece], gain: f64, side: f64, m: Matters) -> Option<Sounding> {
        if gain <= 0. || pieces.is_empty() {
            return None;
        }
        let now = self.context.current_time();
        let mut voices = self.voices.borrow_mut();
        let gone = voices.room(now, m)?;
        gone.iter().flatten().for_each(|s| drop(s.stop()));
        let go = || {
            let (volume, pan) = (self.context.create_gain()?, self.context.create_stereo_panner()?);
            volume.gain().set_value(gain as f32);
            pan.pan().set_value(side as f32);
            volume.connect_with_audio_node(&pan)?.connect_with_audio_node(&self.context.destination())?;
            let one = |Piece(audio, loud, later): &Piece| {
                let source = self.context.create_buffer_source()?;
                source.set_buffer(Some(audio));
                if *loud == 1. {
                    source.connect_with_audio_node(&volume)?;
                } else {
                    let own = self.context.create_gain()?;
                    own.gain().set_value(*loud as f32);
                    source.connect_with_audio_node(&own)?.connect_with_audio_node(&volume)?;
                }
                source.start_with_when(if *later > 0. { now + later } else { 0. })?;
                Ok::<_, JsValue>(source)
            };
            pieces.iter().map(one).collect::<Result<Vec<_>, _>>()
        };
        match go() {
            Ok(all) => {
                let long = pieces.iter().map(|p| p.0.duration() + p.2).fold(0., f64::max);
                voices.add(now + long, m, all.clone());
                self.began.set(self.began.get() + 1);
                Some(Sounding(all))
            }
            Err(e) => {
                log(&e);
                None
            }
        }
    }
}
/// One sound that began.
pub struct Sounding(Vec<AudioBufferSourceNode>);
impl Sounding {
    #[allow(deprecated)]
    pub fn stop(&self) {
        self.0.iter().for_each(|s| drop(s.stop()));
    }
}
impl Drop for Ears {
    fn drop(&mut self) {
        drop(self.context.close());
    }
}
