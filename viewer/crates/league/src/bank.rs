//! Wwise sound banks: which audio an event plays (the bank of events), and the audio (the bank of audio).
//!
//! What a container holds changes its place with every version of the format. So it is not read by its place: it is the longest list of a count and so
//! many numbers that are all things of this bank. How loud one is stands behind the number of the container it is in, so that is looked for, too.
use std::collections::HashMap;

use crate::le32;

/// The number of an event by its name.
pub fn id(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5, |h: u32, b| h.wrapping_mul(0x0100_0193) ^ u32::from(b.to_ascii_lowercase()))
}
fn sections(b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let long = le32(b, at + 4)? as usize;
        let s = (&b[at..at + 4], b.get(at + 8..at + 8 + long)?);
        at += 8 + long;
        Some(s)
    })
}

// The kinds of things in a bank.
const SOUND: u8 = 2;
const ACTION: u8 = 3;
const EVENT: u8 = 4;
/// One of its children each time.
const RANDOM: u8 = 5;
/// The one that fits the game's state.
const SWITCH: u8 = 6;
/// All at once.
const BLEND: u8 = 9;
/// Only gives those in it what they share.
const SHARED: u8 = 7;
const NODES: [u8; 5] = [SOUND, RANDOM, SWITCH, SHARED, BLEND];
/// What can be told of one (its volume, and what is added to that, both in decibels) and of an action (the milliseconds it waits).
const VOLUME: u8 = 0;
const GAIN: u8 = 6;
const DELAY: u8 = 15;

/// One audio of an event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub audio: u32,
    /// How much louder the game plays it than it is, in decibels.
    pub gain: f32,
    /// Milliseconds.
    pub delay: u32,
}
/// A list of properties: their count, the name of each, then what each is.
fn property(b: &[u8], at: usize, name: u8) -> Option<u32> {
    let n = usize::from(*b.get(at)?);
    let i = b.get(at + 1..at + 1 + n)?.iter().position(|x| *x == name)?;
    le32(b, at + 1 + n + 4 * i)
}

/// The things of a bank by their number: the kind, and what is in them after the number.
#[derive(Default)]
pub struct Events<'a>(HashMap<u32, (u8, &'a [u8])>);
impl<'a> Events<'a> {
    pub fn read(bank: &'a [u8]) -> Events<'a> {
        let mut all = HashMap::new();
        let Some((_, b)) = sections(bank).find(|s| s.0 == b"HIRC") else { return Events(all) };
        let mut at = 4;
        while let (Some(kind), Some(long)) = (b.get(at), le32(b, at + 1)) {
            let Some(one) = b.get(at + 5..at + 5 + long as usize) else { break };
            if let Some(n) = le32(one, 0) {
                all.insert(n, (*kind, &one[4..]));
            }
            at += 5 + long as usize;
        }
        Events(all)
    }
    /// What an event plays, all of it at once. Each `take` is another one where the game takes one by chance; empty: it plays nothing.
    pub fn plays(&self, name: &str, take: usize) -> Vec<Part> {
        let Some((EVENT, b)) = self.0.get(&id(name)) else { return vec![] };
        // (the count is one byte, in old banks four)
        let old = le32(b, 0).filter(|n| b.len() == 4 + 4 * *n as usize).map(|_| 4);
        let actions = b[old.unwrap_or(1).min(b.len())..].as_chunks::<4>().0.iter().filter_map(|c| le32(c, 0));
        let mut out = vec![];
        for a in actions {
            // (its kind, whose upper byte is 4 for "play", then what it is about)
            if let Some((ACTION, b)) = self.0.get(&a) {
                if let (Some(4), Some(what)) = (b.get(1), le32(b, 2)) {
                    let mut all = vec![];
                    self.of(what, take, 0, &mut all);
                    let delay = property(b, 7, DELAY).filter(|d| *d < 5000).unwrap_or(0);
                    out.extend(all.into_iter().filter_map(|n| Some(Part { audio: le32(self.0.get(&n)?.1, 5)?, gain: self.gain(n), delay })));
                }
            }
        }
        out
    }
    /// How loud a sound is by itself and all it is in.
    fn gain(&self, mut n: u32) -> f32 {
        let mut all = 0.;
        for _ in 0..10 {
            let Some((of, at)) = self.parent(n) else { break };
            let b = self.0[&n].1;
            // (behind the parent's number and one byte)
            let db = |name| property(b, at + 5, name).map(f32::from_bits).filter(|v| v.abs() < 100.).unwrap_or(0.);
            all += db(VOLUME) + db(GAIN);
            n = of;
        }
        all
    }
    /// What something is in, and where that stands.
    fn parent(&self, n: u32) -> Option<(u32, usize)> {
        let (kind, b) = self.0.get(&n)?;
        // (before it, a sound has its own 14 bytes)
        let from = if *kind == SOUND { 14 } else { 0 };
        let has = |p: u32| p != n && self.0.get(&p).is_some_and(|x| x.0 != SOUND && self.children(p, x.1).contains(&n));
        (from..b.len().min(from + 64)).find_map(|at| le32(b, at).filter(|p| has(*p)).map(|p| (p, at)))
    }
    /// The sounds of something.
    fn of(&self, what: u32, take: usize, deep: usize, out: &mut Vec<u32>) {
        let Some((kind, b)) = self.0.get(&what).filter(|_| deep < 10) else { return };
        match *kind {
            SOUND => out.push(what),
            RANDOM => {
                let c = self.children(what, b);
                if !c.is_empty() {
                    self.of(c[take % c.len()], take / c.len(), deep + 1, out);
                }
            }
            SWITCH => {
                let before = out.len();
                for c in self.children(what, b) {
                    self.of(c, take, deep + 1, out);
                    if out.len() > before {
                        break;
                    }
                }
            }
            BLEND => self.children(what, b).into_iter().for_each(|c| self.of(c, take, deep + 1, out)),
            _ => {}
        }
    }
    fn children(&self, own: u32, b: &[u8]) -> Vec<u32> {
        let holds = |n: &u32| *n != own && self.0.get(n).is_some_and(|x| NODES.contains(&x.0));
        let list = |at: usize| {
            let n = le32(b, at).filter(|n| (1..=500).contains(n))? as usize;
            (0..n).map(|i| le32(b, at + 4 + 4 * i).filter(holds)).collect::<Option<Vec<u32>>>()
        };
        (0..b.len()).filter_map(list).max_by_key(|v| v.len()).unwrap_or_default()
    }
}

/// The audio with this number in a bank of audio.
pub fn audio(bank: &[u8], n: u32) -> Option<&[u8]> {
    let list = sections(bank).find(|s| s.0 == b"DIDX")?.1;
    let data = sections(bank).find(|s| s.0 == b"DATA")?.1;
    let one = list.as_chunks::<12>().0.iter().find(|c| le32(*c, 0) == Some(n))?;
    let (from, long) = (le32(one, 4)? as usize, le32(one, 8)? as usize);
    data.get(from..from + long)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub fn section(name: &[u8; 4], b: &[u8]) -> Vec<u8> {
        [&name[..], &(b.len() as u32).to_le_bytes(), b].concat()
    }
    fn words(v: &[u32]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }
    fn thing(kind: u8, n: u32, b: Vec<u8>) -> Vec<u8> {
        [vec![kind], words(&[b.len() as u32 + 4, n]), b].concat()
    }
    /// `Play_sfx_Zap_ZapQ_OnCast` plays sound 71 with one of 72 and 73; `..._OnHit` 71, one byte more than usual before its list.
    pub fn events() -> Vec<u8> {
        let sound = |n: u32, audio: u32| thing(SOUND, n, [vec![1, 0, 4, 0, 0], words(&[audio, 5000]), vec![0; 10], words(&[20]), vec![0, 1, GAIN], words(&[(-6f32).to_bits()]), vec![0; 9]].concat());
        let action = |n: u32, kind: u8, of: u32, delay: u32| thing(ACTION, n, [vec![3, kind], words(&[of]), vec![0, 1, DELAY], words(&[delay]), vec![0; 5]].concat());
        let event = |name: &str, v: &[u32]| thing(EVENT, id(name), [vec![v.len() as u8], words(v)].concat());
        let all = [
            sound(11, 71),
            sound(12, 72),
            sound(13, 73),
            // (what it is in and how loud before the list, weights after it)
            thing(RANDOM, 20, [vec![0; 7], words(&[30]), vec![0, 2, VOLUME, GAIN], words(&[(-1f32).to_bits(), (-2f32).to_bits(), 2, 12, 13]), vec![2, 0], words(&[12, 50_000, 13, 50_000])].concat()),
            thing(BLEND, 30, [vec![0; 3], words(&[0, 2, 11, 20, 0])].concat()),
            thing(SWITCH, 40, [vec![0; 2], words(&[1, 99, 2, 11, 12])].concat()),
            action(50, 4, 30, 120),
            action(51, 1, 13, 0),
            action(52, 4, 40, 0),
            event("Play_sfx_Zap_ZapQ_OnCast", &[50, 51]),
            event("Play_sfx_Zap_ZapQ_OnHit", &[52]),
        ];
        [section(b"BKHD", &[0; 8]), section(b"HIRC", &[words(&[all.len() as u32]), all.concat()].concat())].concat()
    }
    #[test]
    fn names_have_numbers() {
        assert_eq!((id(""), id("a"), id("A")), (0x811c_9dc5, 0x050c_5d7e, 0x050c_5d7e));
    }
    #[test]
    fn an_event_plays_its_audio() {
        let b = events();
        let e = Events::read(&b);
        let cast = "play_sfx_zap_zapq_oncast";
        let audio = |name, t| e.plays(name, t).iter().map(|p| p.audio).collect::<Vec<_>>();
        assert_eq!([0, 1, 2].map(|t| audio(cast, t)), [vec![71, 72], vec![71, 73], vec![71, 72]], "what is stopped is not played");
        assert_eq!(audio("Play_sfx_Zap_ZapQ_OnHit", 0), [71]);
        assert!(e.plays("Play_sfx_Zap_ZapW_OnHit", 0).is_empty());
    }
    #[test]
    fn it_is_as_loud_and_as_late_as_in_the_game() {
        let b = events();
        let v = Events::read(&b).plays("Play_sfx_Zap_ZapQ_OnCast", 0);
        // (71 is not in the one it names, so it stands alone)
        assert_eq!(v, [Part { audio: 71, gain: 0., delay: 120 }, Part { audio: 72, gain: -9., delay: 120 }]);
    }
    #[test]
    fn a_broken_bank_plays_nothing() {
        let b = events();
        for long in 0..b.len() {
            Events::read(&b[..long]).plays("Play_sfx_Zap_ZapQ_OnCast", 0);
            assert_eq!(audio(&b[..long], 1), None);
        }
    }
    #[test]
    fn audio_is_found_by_its_number() {
        let b = [section(b"BKHD", &[0; 8]), section(b"DIDX", &words(&[7, 0, 3, 8, 16, 2])), section(b"DATA", &[&b"one"[..], &[0; 13], b"to"].concat())].concat();
        assert_eq!((audio(&b, 7), audio(&b, 8), audio(&b, 9)), (Some(&b"one"[..]), Some(&b"to"[..]), None));
    }
}
