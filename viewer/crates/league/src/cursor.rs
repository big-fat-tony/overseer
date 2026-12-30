//! The game's cursor.

/// A picture with four bytes a pixel (red, green, blue, how opaque), from the top left.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub wide: usize,
    pub high: usize,
    pub rgba: Vec<u8>,
}

/// How large the game draws it, in pixels of the screen, at a `CursorScale` of its settings. Measured is 56 at 0.5; that the least is 32 and it grows
/// evenly from there is a guess.
pub fn side(scale: f64) -> usize {
    (32. + 48. * scale.clamp(0., 2.)).round() as usize
}

/// So wide it is drawn into a picture `tall` pixels high: as large beside the champions as it was on the player's screen, which was `screen` high.
/// Never too small to be seen.
pub fn drawn(wide: f64, screen: f64, tall: f64) -> f64 {
    const LEAST: f64 = 12.;
    // (`max` also takes what is no number)
    (wide * tall / screen).min(wide * 4.).max(LEAST)
}
/// What stands where the player's mouse was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Nothing,
    /// Ours, which is always there.
    Plain,
    Game,
}
/// `known`: where the mouse was; `loaded`: the page has the picture of the game's cursor, and it is one.
pub fn pointer(known: bool, loaded: bool) -> Pointer {
    match (known, loaded) {
        (false, _) => Pointer::Nothing,
        (true, false) => Pointer::Plain,
        (true, true) => Pointer::Game,
    }
}

impl Picture {
    /// A TGA with 32 bits a pixel, plain or packed. None: it is something else.
    pub fn of_tga(b: &[u8]) -> Option<Picture> {
        let (kind, long) = (*b.get(2)?, usize::from(*b.first()?));
        let two = |at: usize| Some(usize::from(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?)));
        let (wide, high) = (two(12)?, two(14)?);
        if b[1] != 0 || *b.get(16)? != 32 || !(1..=512).contains(&wide) || !(1..=512).contains(&high) {
            return None;
        }
        let mut data = b.get(18 + long..)?;
        let mut take = |n: usize| {
            let (a, rest) = data.split_at_checked(n)?;
            data = rest;
            Some(a)
        };
        let all = wide * high * 4;
        let mut v = Vec::with_capacity(all);
        match kind {
            2 => v.extend(take(all)?),
            10 => {
                while v.len() < all {
                    let head = take(1)?[0];
                    let n = usize::from(head & 127) + 1;
                    if head > 127 {
                        v.extend(take(4)?.repeat(n));
                    } else {
                        v.extend(take(4 * n)?);
                    }
                }
                v.truncate(all);
            }
            _ => return None,
        }
        v.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
        // (from the bottom up unless it says otherwise)
        if b[17] & 0x20 == 0 {
            v = v.chunks(wide * 4).rev().flatten().copied().collect();
        }
        Some(Picture { wide, high, rgba: v })
    }
    /// As wide as that, each pixel the average of the ground it covers.
    pub fn sized(&self, wide: usize) -> Picture {
        let k = self.wide as f64 / wide.max(1) as f64;
        let high = ((self.high as f64 / k).round() as usize).max(1);
        // (the pixels one new one covers, and how much of each)
        let covers = |i: usize, most: usize| {
            let (a, b) = (i as f64 * k, ((i + 1) as f64 * k).min(most as f64));
            (a as usize..(b.ceil() as usize).min(most)).map(move |j| (j, (b.min(j as f64 + 1.) - a.max(j as f64)).max(0.)))
        };
        let mut rgba = Vec::with_capacity(wide * high * 4);
        for y in 0..high {
            for x in 0..wide {
                let (mut sum, mut all) = ([0.; 4], 0.);
                for (j, dy) in covers(y, self.high) {
                    for (i, dx) in covers(x, self.wide) {
                        let p = &self.rgba[(j * self.wide + i) * 4..][..4];
                        let a = f64::from(p[3]) * dx * dy;
                        (0..3).for_each(|c| sum[c] += f64::from(p[c]) * a);
                        sum[3] += a;
                        all += dx * dy;
                    }
                }
                rgba.extend([0, 1, 2].map(|c| (sum[c] / sum[3].max(1e-9)).round() as u8));
                rgba.push((sum[3] / f64::max(all, 1e-9)).round() as u8);
            }
        }
        Picture { wide, high, rgba }
    }
    /// Its tip: the first pixel from the top left that is mostly there, along the diagonals.
    pub fn tip(&self) -> [usize; 2] {
        let there = |x: usize, y: usize| x < self.wide && y < self.high && self.rgba[(y * self.wide + x) * 4 + 3] > 127;
        let all = (0..self.wide + self.high).flat_map(|d| (0..=d).map(move |x| [x, d - x]));
        all.into_iter().find(|p| there(p[0], p[1])).unwrap_or_default()
    }

    /// For the page: how wide it is, then the pixels.
    pub fn pack(&self) -> Vec<u8> {
        [&(self.wide as u32).to_le_bytes()[..], &self.rgba].concat()
    }
    pub fn unpack(b: &[u8]) -> Option<Picture> {
        let wide = crate::le32(b, 0)? as usize;
        let rgba = &b[4..];
        let high = (rgba.len() / 4).checked_div(wide).filter(|h| *h > 0 && h * wide * 4 == rgba.len())?;
        Some(Picture { wide, high, rgba: rgba.to_vec() })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub fn tga(kind: u8, wide: u8, high: u8, down: bool, data: &[u8]) -> Vec<u8> {
        [&[0, 0, kind, 0, 0, 0, 0, 0, 0, 0, 0, 0, wide, 0, high, 0, 32, if down { 0x28 } else { 8 }][..], data].concat()
    }
    #[test]
    fn pictures_are_read_from_the_top() {
        // blue above red
        let (blue, red) = ([255, 0, 0, 255], [0, 0, 255, 128]);
        let should = Picture { wide: 1, high: 2, rgba: vec![0, 0, 255, 255, 255, 0, 0, 128] };
        assert_eq!(Picture::of_tga(&tga(2, 1, 2, true, &[blue, red].concat())), Some(should.clone()));
        assert_eq!(Picture::of_tga(&tga(2, 1, 2, false, &[red, blue].concat())), Some(should.clone()));
        assert_eq!(Picture::of_tga(&tga(10, 1, 2, true, &[&[1][..], &blue, &red].concat())), Some(should.clone()));
        let same = Picture::of_tga(&tga(10, 3, 1, true, &[&[130][..], &blue].concat())).unwrap();
        assert_eq!(same.rgba, [0, 0, 255, 255].repeat(3));
        assert_eq!(Picture::unpack(&should.pack()), Some(should));
    }
    #[test]
    fn what_is_no_picture_is_none() {
        let b = tga(2, 2, 2, true, &[0; 16]);
        assert!(Picture::of_tga(&b).is_some() && (0..b.len()).all(|n| Picture::of_tga(&b[..n]).is_none()));
        assert_eq!((Picture::unpack(&[3, 0, 0, 0, 1, 2]), Picture::unpack(&[0; 8]), Picture::unpack(&[])), (None, None, None));
    }
    #[test]
    fn smaller_it_looks_the_same() {
        // what is not there has no colour to give
        let p = Picture { wide: 2, high: 2, rgba: [[200, 100, 0, 255], [9, 9, 9, 0], [200, 100, 0, 255], [9, 9, 9, 0]].concat() };
        assert_eq!(p.sized(1), Picture { wide: 1, high: 1, rgba: vec![200, 100, 0, 128] });
        assert_eq!(p.sized(2), Picture { wide: 2, high: 2, rgba: [[200, 100, 0, 255], [0, 0, 0, 0], [200, 100, 0, 255], [0, 0, 0, 0]].concat() });
        let even = Picture { wide: 128, high: 128, rgba: [10, 20, 30, 255].repeat(128 * 128) };
        assert_eq!(even.sized(56), Picture { wide: 56, high: 56, rgba: [10, 20, 30, 255].repeat(56 * 56) });
    }
    #[test]
    fn drawn_it_is_as_large_as_it_was_on_the_screen() {
        assert_eq!([1440., 720., 2160.].map(|tall| drawn(56., 1440., tall)), [56., 28., 84.]);
    }
    #[test]
    fn it_is_never_too_small_to_be_seen() {
        for screen in [0., 1., 1080., 14_400_000., f64::NAN, f64::INFINITY] {
            for tall in [0., 300., 1440.] {
                let wide = drawn(side(0.) as f64, screen, tall);
                assert!((12. ..=128.).contains(&wide), "{wide} at {screen}, {tall}");
            }
        }
    }
    #[test]
    fn there_is_a_pointer_wherever_the_mouse_is_known() {
        assert_eq!([true, false].map(|loaded| pointer(true, loaded)), [Pointer::Game, Pointer::Plain]);
        assert_eq!([true, false].map(|loaded| pointer(false, loaded)), [Pointer::Nothing; 2]);
    }
    #[test]
    fn it_points_with_its_tip() {
        let mut p = Picture { wide: 4, high: 4, rgba: vec![0; 64] };
        assert_eq!(p.tip(), [0, 0]);
        p.rgba[(2 * 4 + 1) * 4 + 3] = 255;
        p.rgba[(3 * 4 + 1) * 4 + 3] = 255;
        assert_eq!(p.tip(), [1, 2]);
    }
    #[test]
    fn it_is_as_large_as_in_the_game() {
        assert_eq!([side(0.5), side(0.), side(1.)], [56, 32, 80]);
    }
}
