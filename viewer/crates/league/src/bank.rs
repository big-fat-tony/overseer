//! The sounds of one champion for the replay viewer, in one file: which moment of which spell sounds like what, and the audio, each piece an Ogg file
//! of its own. What sounds at once or a little later stays apart, as the game has it, so that nothing is packed twice.
use crate::{le32, sounds::Kind};

/// Where that of somebody is in a pack; "flash" has no champion.
pub fn bank_file(name: &str) -> String {
    format!("sound/{}.ova", name.to_lowercase())
}

/// One audio of a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    /// Which of `Bank::audio`.
    pub audio: u16,
    /// 1: as loud as it is.
    pub gain: f32,
    /// Milliseconds after the moment.
    pub delay: u16,
}
/// The sounds of one moment of a spell or an attack.
#[derive(Clone, Debug, PartialEq)]
pub struct Sounds {
    /// Lower case, as the replay has it: "jinxbasicattack2".
    pub spell: String,
    pub kind: Kind,
    /// Some that sound a little different; one of them is heard, all its layers at once.
    pub takes: Vec<Vec<Layer>>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bank {
    pub all: Vec<Sounds>,
    pub audio: Vec<Vec<u8>>,
}
const MAGIC: &[u8; 5] = b"ovrs1";

impl Bank {
    pub fn find(&self, spell: &str, kind: Kind) -> Option<&Sounds> {
        self.all.iter().find(|s| s.kind == kind && s.spell.eq_ignore_ascii_case(spell))
    }
    pub fn pack(&self) -> Vec<u8> {
        let mut b = MAGIC.to_vec();
        let number = |b: &mut Vec<u8>, n: usize| b.extend((n as u32).to_le_bytes());
        number(&mut b, self.all.len());
        for s in &self.all {
            b.push(s.kind as u8);
            number(&mut b, s.spell.len());
            b.extend(s.spell.as_bytes());
            number(&mut b, s.takes.len());
            for take in &s.takes {
                number(&mut b, take.len());
                for l in take {
                    b.extend(l.audio.to_le_bytes());
                    b.extend(l.gain.to_le_bytes());
                    b.extend(l.delay.to_le_bytes());
                }
            }
        }
        number(&mut b, self.audio.len());
        for a in &self.audio {
            number(&mut b, a.len());
            b.extend(a);
        }
        b
    }
    /// None: that is no such file, or it was cut off.
    pub fn unpack(b: &[u8]) -> Option<Bank> {
        let mut r = Rest(b.strip_prefix(MAGIC)?);
        let mut bank = Bank::default();
        for _ in 0..r.number()? {
            let kind = *Kind::ALL.get(usize::from(r.take(1)?[0]))?;
            let long = r.number()?;
            let spell = String::from_utf8(r.take(long)?.to_vec()).ok()?;
            let mut takes = vec![];
            for _ in 0..r.number()? {
                let n = r.number()?;
                let layers = r.take(n.checked_mul(8)?)?.as_chunks::<8>().0;
                takes.push(
                    layers
                        .iter()
                        .map(|l| Layer {
                            audio: u16::from_le_bytes([l[0], l[1]]),
                            gain: f32::from_le_bytes([l[2], l[3], l[4], l[5]]),
                            delay: u16::from_le_bytes([l[6], l[7]]),
                        })
                        .collect(),
                );
            }
            bank.all.push(Sounds { spell, kind, takes });
        }
        for _ in 0..r.number()? {
            let long = r.number()?;
            bank.audio.push(r.take(long)?.to_vec());
        }
        let known = |l: &Layer| usize::from(l.audio) < bank.audio.len() && l.gain.is_finite();
        (r.0.is_empty() && bank.all.iter().flat_map(|s| s.takes.iter().flatten()).all(known)).then_some(bank)
    }
}
struct Rest<'a>(&'a [u8]);
impl<'a> Rest<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn number(&mut self) -> Option<usize> {
        le32(self.take(4)?, 0).map(|n| n as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_bank_arrives_as_it_was_sent() {
        let l = |audio, gain, delay| Layer { audio, gain, delay };
        let one = |spell: &str, kind, takes| Sounds { spell: spell.into(), kind, takes };
        let all = vec![one("zapq", Kind::Cast, vec![vec![l(0, 0.5, 0), l(1, 1., 250)], vec![l(1, 2., 0)]]), one("zapattack", Kind::Hit, vec![])];
        let bank = Bank { all, audio: vec![vec![1, 2, 3], vec![]] };
        let b = bank.pack();
        assert_eq!(Bank::unpack(&b), Some(bank.clone()));
        assert_eq!((bank.find("ZapQ", Kind::Cast).map(|s| s.takes.len()), bank.find("zapq", Kind::Hit)), (Some(2), None));
        for cut in 0..b.len() {
            assert_eq!(Bank::unpack(&b[..cut]), None, "cut at {cut}");
        }
        let odd = Bank { all: vec![one("x", Kind::Cast, vec![vec![l(2, 1., 0)]])], audio: vec![vec![]] };
        assert_eq!(Bank::unpack(&odd.pack()), None, "a layer without audio");
        assert_eq!(bank_file("MonkeyKing"), "sound/monkeyking.ova");
    }
}
