//! The game's audio, decoded.
use std::io::Cursor;

use ww2ogg::{CodebookLibrary, WwiseRiffVorbis};

use crate::sounds::Wave;

/// Nothing in a dodge takes longer than this many seconds.
const LONGEST: usize = 6;

impl Wave {
    /// Wwise's kind of Vorbis. Its tables are not in it: the game's are always these.
    pub fn read(wem: &[u8]) -> Option<Wave> {
        let mut ogg = vec![];
        WwiseRiffVorbis::new(Cursor::new(wem), CodebookLibrary::aotuv_codebooks().ok()?).ok()?.generate_ogg(&mut ogg).ok()?;
        Wave::of_ogg(ogg)
    }
    fn of_ogg(ogg: Vec<u8>) -> Option<Wave> {
        let mut r = lewton::inside_ogg::OggStreamReader::new(Cursor::new(ogg)).ok()?;
        let rate = r.ident_hdr.audio_sample_rate;
        let mut samples = vec![];
        while let Some(p) = r.read_dec_packet_generic::<Vec<Vec<f32>>>().ok()? {
            let k = p.len().max(1) as f32;
            samples.extend((0..p.first().map_or(0, Vec::len)).map(|i| p.iter().map(|c| c[i]).sum::<f32>() / k));
            if samples.len() > LONGEST * rate as usize {
                break;
            }
        }
        (!samples.is_empty()).then_some(Wave { rate, samples })
    }
    /// As the game plays it: so many decibels louder, and later.
    pub fn as_played(mut self, gain: f32, delay: u32) -> Wave {
        let k = 10f32.powf(gain / 20.);
        self.samples.iter_mut().for_each(|s| *s *= k);
        let late = self.rate as usize * delay as usize / 1000;
        self.samples.splice(0..0, std::iter::repeat_n(0., late));
        self
    }
    /// Both at once.
    pub fn with(mut self, other: &Wave) -> Wave {
        let k = f64::from(other.rate) / f64::from(self.rate);
        let long = (other.samples.len() as f64 / k) as usize;
        self.samples.resize(self.samples.len().max(long), 0.);
        for (i, s) in self.samples.iter_mut().enumerate().take(long) {
            let (at, part) = ((i as f64 * k) as usize, (i as f64 * k).fract() as f32);
            let of = |n: usize| other.samples.get(n).copied().unwrap_or(0.);
            *s += of(at) * (1. - part) + of(at + 1) * part;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_sound_at_once() {
        let a = Wave { rate: 100, samples: vec![0.5; 4] };
        let b = Wave { rate: 200, samples: vec![0., 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1., 1.] };
        let both = a.with(&b).samples;
        let should = [0.5, 0.7, 0.9, 1.1, 0.8, 1.];
        assert!(both.len() == 6 && both.iter().zip(should).all(|(a, b)| (a - b).abs() < 1e-6), "{both:?}");
    }
    #[test]
    fn it_can_be_quieter_and_later() {
        let w = Wave { rate: 100, samples: vec![1.] }.as_played(-20., 25);
        assert_eq!(w.samples, [0., 0., 0.1]);
    }
    #[test]
    fn what_is_no_audio_is_none() {
        assert_eq!(Wave::read(b"RIFF and then nothing"), None);
        assert_eq!(Wave::read(&[]), None);
    }
}
