//! 8-bit BGR images and the few OpenCV operations the live overlay needs, written to give the same
//! numbers as OpenCV (cv2) so the Rust pipeline matches the Python one it replaces.

/// A packed 8-bit image, `c` channels per pixel (3 = BGR, 1 = grey), rows top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub c: usize,
    pub data: Vec<u8>,
}

impl Image {
    pub fn new(w: usize, h: usize, c: usize) -> Self {
        Self {
            w,
            h,
            c,
            data: vec![0; w * h * c],
        }
    }

    pub fn filled(w: usize, h: usize, c: usize, v: u8) -> Self {
        Self {
            w,
            h,
            c,
            data: vec![v; w * h * c],
        }
    }

    pub fn from_vec(w: usize, h: usize, c: usize, data: Vec<u8>) -> Self {
        assert_eq!(data.len(), w * h * c, "image data size");
        Self { w, h, c, data }
    }

    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    #[inline]
    pub fn px(&self, x: usize, y: usize) -> &[u8] {
        let i = (y * self.w + x) * self.c;
        &self.data[i..i + self.c]
    }

    #[inline]
    pub fn at(&self, x: usize, y: usize, ch: usize) -> u8 {
        self.data[(y * self.w + x) * self.c + ch]
    }

    pub fn row(&self, y: usize) -> &[u8] {
        let n = self.w * self.c;
        &self.data[y * n..(y + 1) * n]
    }

    /// numpy's `img[y0:y1, x0:x1]`: bounds clamped to the image (an empty image when nothing is left).
    /// Negative starts are clamped to 0, as `max(0, ..)` does in the Python.
    pub fn crop(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> Image {
        let cl = |v: i64, hi: usize| v.clamp(0, hi as i64) as usize;
        let (x0, x1) = (cl(x0, self.w), cl(x1, self.w));
        let (y0, y1) = (cl(y0, self.h), cl(y1, self.h));
        if x1 <= x0 || y1 <= y0 {
            return Image::new(0, 0, self.c);
        }
        let (w, h) = (x1 - x0, y1 - y0);
        let mut data = Vec::with_capacity(w * h * self.c);
        for y in y0..y1 {
            let i = (y * self.w + x0) * self.c;
            data.extend_from_slice(&self.data[i..i + w * self.c]);
        }
        Image::from_vec(w, h, self.c, data)
    }

    /// Copies `src` into this image with its top-left at (x, y) (clipped).
    pub fn paste(&mut self, src: &Image, x: usize, y: usize) {
        assert_eq!(src.c, self.c);
        let w = src.w.min(self.w.saturating_sub(x));
        for r in 0..src.h.min(self.h.saturating_sub(y)) {
            let d = ((y + r) * self.w + x) * self.c;
            let s = r * src.w * src.c;
            self.data[d..d + w * self.c].copy_from_slice(&src.data[s..s + w * self.c]);
        }
    }

    /// cv2.cvtColor(BGR2GRAY) on 8 bits: (B*1868 + G*9617 + R*4899 + 8192) >> 14.
    pub fn grey(&self) -> Image {
        assert_eq!(self.c, 3);
        let data = self
            .data
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| {
                ((p[0] as u32 * 1868 + p[1] as u32 * 9617 + p[2] as u32 * 4899 + 8192) >> 14) as u8
            })
            .collect();
        Image::from_vec(self.w, self.h, 1, data)
    }

    /// cv2.cvtColor(BGR2HSV) on 8 bits (H 0..180), OpenCV's fixed-point tables exactly.
    pub fn hsv(&self) -> Image {
        assert_eq!(self.c, 3);
        let t = hsv_tables();
        let mut out = Vec::with_capacity(self.data.len());
        for p in self.data.as_chunks::<3>().0 {
            out.extend_from_slice(&hsv_px(t, p[0], p[1], p[2]));
        }
        Image::from_vec(self.w, self.h, 3, out)
    }

    /// cv2.inRange on a 3-channel image: 255 where every channel is within [lo, hi].
    pub fn in_range(&self, lo: [u8; 3], hi: [u8; 3]) -> Image {
        assert_eq!(self.c, 3);
        let data = self
            .data
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| {
                let ok = (0..3).all(|k| p[k] >= lo[k] && p[k] <= hi[k]);
                if ok {
                    255
                } else {
                    0
                }
            })
            .collect();
        Image::from_vec(self.w, self.h, 1, data)
    }

    /// cv2.resize(INTER_LINEAR) to w x h (half-pixel centres, OpenCV's 11-bit weights).
    pub fn resize_linear(&self, w: usize, h: usize) -> Image {
        if w == self.w && h == self.h {
            return self.clone();
        }
        let xs = linear_taps(self.w, w);
        let ys = linear_taps(self.h, h);
        let c = self.c;
        let mut out = vec![0u8; w * h * c];
        // horizontal pass into i32 rows (weights sum to 2048), then vertical (sum 2048 * 2048)
        let mut rows: Vec<Vec<i32>> = vec![Vec::new(); self.h];
        let hrow = |y: usize| -> Vec<i32> {
            let src = self.row(y);
            let mut r = vec![0i32; w * c];
            for (x, &(i0, w0, w1)) in xs.iter().enumerate() {
                let i1 = (i0 + 1).min(self.w - 1);
                for k in 0..c {
                    r[x * c + k] = src[i0 * c + k] as i32 * w0 + src[i1 * c + k] as i32 * w1;
                }
            }
            r
        };
        for (y, &(j0, v0, v1)) in ys.iter().enumerate() {
            let j1 = (j0 + 1).min(self.h - 1);
            if rows[j0].is_empty() {
                rows[j0] = hrow(j0);
            }
            if rows[j1].is_empty() {
                rows[j1] = hrow(j1);
            }
            let (a, b) = (&rows[j0], &rows[j1]);
            let o = &mut out[y * w * c..(y + 1) * w * c];
            for i in 0..w * c {
                // OpenCV: ((a * v0 >> 4) + (b * v1 >> 4) + 2) >> 2 with 11-bit weights on both passes
                let s = ((a[i] * v0) >> 4) + ((b[i] * v1) >> 4);
                o[i] = ((s + (1 << 17)) >> 18).clamp(0, 255) as u8;
            }
        }
        Image::from_vec(w, h, c, out)
    }

    /// cv2.resize(INTER_AREA): box averaging over the source pixels each output pixel covers
    /// (exact area weights; OpenCV's float path, rounded).
    pub fn resize_area(&self, w: usize, h: usize) -> Image {
        if w == self.w && h == self.h {
            return self.clone();
        }
        if w > self.w || h > self.h {
            // OpenCV's INTER_AREA upscales like INTER_LINEAR
            return self.resize_linear(w, h);
        }
        let xt = area_taps(self.w, w);
        let yt = area_taps(self.h, h);
        let c = self.c;
        let mut out = vec![0u8; w * h * c];
        let mut acc = vec![0f64; w * c];
        for (y, ytaps) in yt.iter().enumerate() {
            acc.iter_mut().for_each(|v| *v = 0.0);
            for &(sy, wy) in ytaps {
                let src = self.row(sy);
                for (x, xtaps) in xt.iter().enumerate() {
                    for &(sx, wx) in xtaps {
                        let wgt = wx * wy;
                        for k in 0..c {
                            acc[x * c + k] += src[sx * c + k] as f64 * wgt;
                        }
                    }
                }
            }
            for (i, v) in acc.iter().enumerate() {
                out[y * w * c + i] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
        Image::from_vec(w, h, c, out)
    }

    /// Mean of one channel (numpy `.mean()` on that plane).
    pub fn mean(&self, ch: usize) -> f64 {
        if self.is_empty() {
            return f64::NAN;
        }
        let s: u64 = self
            .data
            .iter()
            .skip(ch)
            .step_by(self.c)
            .map(|&v| v as u64)
            .sum();
        s as f64 / (self.w * self.h) as f64
    }
}

/// (first source index, weight of it, weight of the next), weights in 1/2048, for INTER_LINEAR.
fn linear_taps(src: usize, dst: usize) -> Vec<(usize, i32, i32)> {
    let scale = src as f64 / dst as f64;
    (0..dst)
        .map(|d| {
            let f = (d as f64 + 0.5) * scale - 0.5;
            let mut i = f.floor() as i64;
            let mut frac = f - i as f64;
            if i < 0 {
                i = 0;
                frac = 0.0;
            }
            if i as usize >= src - 1 {
                i = src as i64 - 1;
                frac = 0.0;
            }
            let w1 = (frac * 2048.0).round() as i32;
            (i as usize, 2048 - w1, w1)
        })
        .collect()
}

/// For each output index, the source indices it covers and their area weights (summing to 1).
fn area_taps(src: usize, dst: usize) -> Vec<Vec<(usize, f64)>> {
    let scale = src as f64 / dst as f64;
    (0..dst)
        .map(|d| {
            let (a, b) = (d as f64 * scale, (d as f64 + 1.0) * scale);
            let mut taps = Vec::new();
            let mut s = a.floor() as usize;
            while (s as f64) < b && s < src {
                let lo = a.max(s as f64);
                let hi = b.min(s as f64 + 1.0);
                if hi > lo {
                    taps.push((s, (hi - lo) / scale));
                }
                s += 1;
            }
            taps
        })
        .collect()
}

struct HsvTables {
    sdiv: [i32; 256],
    hdiv: [i32; 256],
}

fn hsv_tables() -> &'static HsvTables {
    use std::sync::OnceLock;
    static T: OnceLock<HsvTables> = OnceLock::new();
    T.get_or_init(|| {
        let mut sdiv = [0i32; 256];
        let mut hdiv = [0i32; 256];
        for i in 1..256 {
            sdiv[i] = ((255 << 12) as f64 / i as f64).round() as i32;
            hdiv[i] = ((180 << 12) as f64 / (6.0 * i as f64)).round() as i32;
        }
        HsvTables { sdiv, hdiv }
    })
}

#[inline]
fn hsv_px(t: &HsvTables, b: u8, g: u8, r: u8) -> [u8; 3] {
    let (b, g, r) = (b as i32, g as i32, r as i32);
    const SHIFT: i32 = 12;
    let v = b.max(g).max(r);
    let vmin = b.min(g).min(r);
    let diff = v - vmin;
    let vr = if v == r { -1 } else { 0 };
    let vg = if v == g { -1 } else { 0 };
    let s = (diff * t.sdiv[v as usize] + (1 << (SHIFT - 1))) >> SHIFT;
    let mut h = (vr & (g - b)) + (!vr & ((vg & (b - r + 2 * diff)) + (!vg & (r - g + 4 * diff))));
    h = (h * t.hdiv[diff as usize] + (1 << (SHIFT - 1))) >> SHIFT;
    if h < 0 {
        h += 180;
    }
    [h as u8, s as u8, v as u8]
}

/// numpy's median of a set of u8 values (the mean of the two middle ones for an even count).
pub fn median_u8(vals: &mut [u8]) -> f64 {
    if vals.is_empty() {
        return f64::NAN;
    }
    vals.sort_unstable();
    let n = vals.len();
    if n % 2 == 1 {
        vals[n / 2] as f64
    } else {
        (vals[n / 2 - 1] as f64 + vals[n / 2] as f64) / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_matches_opencv_on_known_colours() {
        let t = hsv_tables();
        // values from cv2.cvtColor(np.uint8([[[b, g, r]]]), cv2.COLOR_BGR2HSV)
        assert_eq!(hsv_px(t, 0, 0, 255), [0, 255, 255]);
        assert_eq!(hsv_px(t, 0, 255, 0), [60, 255, 255]);
        assert_eq!(hsv_px(t, 255, 0, 0), [120, 255, 255]);
        assert_eq!(hsv_px(t, 40, 200, 220), [27, 209, 220]);
        assert_eq!(hsv_px(t, 0, 0, 0), [0, 0, 0]);
    }

    #[test]
    fn halving_averages_two_by_two() {
        let img = Image::from_vec(2, 2, 1, vec![10, 20, 30, 41]);
        assert_eq!(img.resize_linear(1, 1).data, vec![25]);
        assert_eq!(img.resize_area(1, 1).data, vec![25]);
    }

    #[test]
    fn crops_clamp_like_numpy() {
        let img = Image::from_vec(3, 2, 1, vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(img.crop(-5, 1, 2, 9).data, vec![4, 5]);
        assert!(img.crop(2, 0, 1, 2).is_empty());
    }
}
