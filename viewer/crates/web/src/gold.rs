//! What a last hit of one's own sounds like: the replay plays it for whom one follows, and the trainer can play it too. It is one of the game's files,
//! so only a private pack has it; without it nothing is heard.
use crate::ears::{Ears, Piece};
use crate::load;
use ovr_league::ears::Matters;
use ovr_league::sounds::{unpack, Wave};
use ovr_league::{listed, GOLD, LIST};
use web_sys::{AudioBuffer, OfflineAudioContext};

/// Nobody has said yet that it is the right one. `false`: it is never heard.
const ON: bool = true;

/// Some that sound a little different; one of them is heard.
pub struct Gold(Vec<AudioBuffer>);
impl Gold {
    /// None: it is off, or the pack has none, or not yet. `assets`: where the pack is.
    pub async fn get(assets: &str) -> Option<Gold> {
        if !ON || !listed(&load::fetch(&format!("{assets}/{LIST}")).await.ok()?).iter().any(|n| n == GOLD) {
            return None;
        }
        let audio = |w: Wave| {
            let by = OfflineAudioContext::new_with_number_of_channels_and_length_and_sample_rate(1, 1, w.rate as f32).ok()?;
            let audio = by.create_buffer(1, w.samples.len() as u32, w.rate as f32).ok()?;
            audio.copy_to_channel(&w.samples, 0).ok()?;
            Some(audio)
        };
        let all: Vec<_> = unpack(&load::fetch(&format!("{assets}/{GOLD}")).await.ok()?)?.into_iter().filter_map(|x| audio(x.1)).collect();
        (!all.is_empty()).then_some(Gold(all))
    }
    /// `loud`: 0 to 1, as the other sounds. From no side: it is for the one who listens.
    pub fn play(&self, ears: &Ears, loud: f64) {
        let one = &self.0[(js_sys::Math::random() * self.0.len() as f64) as usize % self.0.len()];
        ears.play(&[Piece(one, 1., 0.)], loud, 0., Matters(2, 1.));
    }
}
