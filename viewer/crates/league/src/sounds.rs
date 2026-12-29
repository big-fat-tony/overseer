//! The sounds of one skill shot, as the page gets them in one piece.
use crate::le32;

/// When it is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The windup begins.
    Cast,
    /// It leaves, and flies.
    Flight,
    /// It goes off where it was thrown.
    Land,
    /// Somebody was hit.
    Hit,
    /// The windup is over, of what the replay has nothing flying for.
    Release,
}
impl Kind {
    /// (Files have the place in this list: a new one goes to the end.)
    pub const ALL: [Kind; 5] = [Kind::Cast, Kind::Flight, Kind::Land, Kind::Hit, Kind::Release];
}

/// Audio of one channel: the trainer says itself from which side it comes. -1 to 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wave {
    /// Samples a second.
    pub rate: u32,
    pub samples: Vec<f32>,
}

/// Of each kind some that sound a little different. (A kind, the rate, how many samples, those with 16 bits each, and so on.)
pub fn pack(all: &[(Kind, Wave)]) -> Vec<u8> {
    let mut out = vec![];
    for (k, w) in all {
        out.push(*k as u8);
        out.extend(w.rate.to_le_bytes());
        out.extend((w.samples.len() as u32).to_le_bytes());
        out.extend(w.samples.iter().flat_map(|s| ((s.clamp(-1., 1.) * 32_767.).round() as i16).to_le_bytes()));
    }
    out
}
/// None: that is not such a piece.
pub fn unpack(mut b: &[u8]) -> Option<Vec<(Kind, Wave)>> {
    let mut all = vec![];
    while !b.is_empty() {
        let kind = *Kind::ALL.get(usize::from(b[0]))?;
        let (rate, long) = (le32(b, 1)?, le32(b, 5)? as usize);
        let (one, rest) = b[9..].split_at_checked(long.checked_mul(2)?)?;
        let samples = one.as_chunks::<2>().0.iter().map(|s| f32::from(i16::from_le_bytes(*s)) / 32_767.).collect();
        all.push((kind, Wave { rate, samples }));
        b = rest;
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn they_arrive_as_they_were_sent() {
        let wave = |v: &[f32]| Wave { rate: 44_100, samples: v.to_vec() };
        let all = [(Kind::Cast, wave(&[0., 1., -1.])), (Kind::Hit, wave(&[])), (Kind::Flight, wave(&[1.; 300]))];
        let b = pack(&all);
        assert_eq!(unpack(&b).unwrap(), all);
        assert_eq!(unpack(&[]), Some(vec![]));
        assert_eq!((unpack(&b[..b.len() - 1]), unpack(&[9; 20]), unpack(&[0; 5])), (None, None, None));
        assert_eq!(unpack(&pack(&[(Kind::Hit, wave(&[3.]))])).unwrap()[0].1.samples, [1.], "too loud is as loud as it goes");
    }
}
