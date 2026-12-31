//! Pictures of effects while they are not on the graphics card: what repeats in them is kept once. Most have wide empty rims, and many are one colour all over.
use ovr_scene::{Pixels, Texture};

/// To the last byte as it was when it is unpacked.
pub struct Packed {
    /// Its `data` has only the halves of blocks that are not as the one before.
    picture: Texture,
    /// One bit for each half of a block, first all that say how solid it is and then all that say its colour: as the one before. Empty: nothing is packed.
    same: Vec<u8>,
}
impl Packed {
    pub fn of(mut t: Texture) -> Packed {
        let (blocks, rest) = t.data.as_chunks::<16>();
        if t.pixels != Pixels::Bc3 || !rest.is_empty() {
            return Packed { picture: t, same: vec![] };
        }
        let mut same = vec![0; blocks.len().div_ceil(4)];
        let mut data = vec![];
        let mut last = None;
        for (i, half) in [0, 8].into_iter().flat_map(|from| blocks.iter().map(move |b| &b[from..from + 8])).enumerate() {
            if last == Some(half) {
                same[i / 8] |= 1 << (i % 8);
            } else {
                data.extend_from_slice(half);
            }
            last = Some(half);
        }
        data.shrink_to_fit();
        t.data = data;
        Packed { picture: t, same }
    }
    pub fn whole(&self) -> Texture {
        let t = &self.picture;
        if self.same.is_empty() {
            return t.clone();
        }
        let blocks: u32 = (0..t.levels).map(|l| (t.width >> l).max(1).div_ceil(4) * (t.height >> l).max(1).div_ceil(4)).sum();
        let mut data = vec![0; blocks as usize * 16];
        let mut halves = t.data.as_chunks::<8>().0.iter();
        let mut last = [0; 8];
        let places = [0, 8].into_iter().flat_map(|from| (0..blocks as usize).map(move |b| b * 16 + from));
        for (i, at) in places.enumerate() {
            if self.same[i / 8] & (1 << (i % 8)) == 0 {
                last = halves.next().copied().unwrap_or_default();
            }
            data[at..at + 8].copy_from_slice(&last);
        }
        Texture { width: t.width, height: t.height, pixels: t.pixels, levels: t.levels, data }
    }
    pub fn bytes(&self) -> usize {
        self.picture.data.len() + self.same.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blocks(n: usize, of: impl Fn(usize) -> [u8; 16]) -> Vec<u8> {
        (0..n).flat_map(of).collect()
    }
    #[test]
    fn a_picture_comes_back_to_the_last_byte() {
        // (16 a side with all its levels: 16 + 4 + 1 + 1 + 1 blocks)
        let of = |pixels, data| Texture { width: 16, height: 16, pixels, levels: 5, data };
        let all_new = |i: usize| std::array::from_fn(|k| (i * 16 + k) as u8);
        let rim = |i: usize| if i % 5 < 3 { [7; 16] } else { all_new(i) };
        let one_colour = |i: usize| std::array::from_fn(|k| if k < 8 { (i * 16 + k) as u8 } else { 9 });
        for data in [blocks(23, all_new), blocks(23, rim), blocks(23, one_colour), blocks(23, |_| [0; 16])] {
            let t = of(Pixels::Bc3, data);
            assert_eq!(Packed::of(t.clone()).whole(), t);
        }
        let plain = of(Pixels::Rgba8, vec![3; 341 * 4]);
        assert_eq!(Packed::of(plain.clone()).whole(), plain);
    }
    #[test]
    fn what_repeats_is_kept_once() {
        let t = |of: &dyn Fn(usize) -> [u8; 16]| Texture { width: 16, height: 16, pixels: Pixels::Bc3, levels: 5, data: blocks(23, of) };
        assert_eq!(Packed::of(t(&|_| [1; 16])).bytes(), 8 + 6);
        assert_eq!(Packed::of(t(&|i| std::array::from_fn(|k| if k < 8 { i as u8 } else { 9 }))).bytes(), 24 * 8 + 6);
    }
}
