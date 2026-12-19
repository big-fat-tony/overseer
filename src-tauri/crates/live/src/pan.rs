//! The camera-pan estimate of live.py (`small_grey` + `cv2.phaseCorrelate` with a Hanning window)
//! and the STUNNED-label template match (`cv2.matchTemplate`, TM_CCOEFF_NORMED), as OpenCV does them.

use std::path::Path;
use std::sync::Arc;

use anyhow::{anyhow, Context, Result};
use rustfft::{num_complex::Complex64, Fft, FftPlanner};

use super::camera::Camera;
use super::image::Image;
use super::livecore::pan_delta;

/// A grey float image (row-major).
#[derive(Clone, Debug)]
pub struct Grey {
    pub w: usize,
    pub h: usize,
    pub data: Vec<f32>,
}

/// live.py `small_grey`: the middle of the screen (no HUD), shrunk by ~4 at 1440p, grey, float.
/// Returns the image and the shrink factor k.
pub fn small_grey(f: &Image) -> (Grey, usize) {
    let (h, w) = (f.h as f64, f.w as f64);
    let c = f.crop(
        (w * 0.18) as i64,
        (h * 0.11) as i64,
        (w * 0.76) as i64,
        (h * 0.80) as i64,
    );
    let k = ((4.0 * h / 1440.0).round_ties_even() as usize).max(1);
    let g = grey_cv(&resize_linear_cv(&c, c.w / k, c.h / k));
    (
        Grey {
            w: g.w,
            h: g.h,
            data: g.data.iter().map(|&v| v as f32).collect(),
        },
        k,
    )
}

/// cv2.cvtColor(BGR2GRAY) on 8 bits as OpenCV 5 (the venv's 5.1) does it: 15-bit weights
/// (B 3735, G 19235, R 9798) rounded. OpenCV 4's were 14-bit (1868, 9617, 4899), as `Image::grey`.
pub fn grey_cv(img: &Image) -> Image {
    assert_eq!(img.c, 3);
    let data = img
        .data
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| {
            ((p[0] as u32 * 3735 + p[1] as u32 * 19235 + p[2] as u32 * 9798 + (1 << 14)) >> 15)
                as u8
        })
        .collect();
    Image::from_vec(img.w, img.h, 1, data)
}

/// cv2.resize(INTER_LINEAR) on 8 bits bit for bit as OpenCV's SSE build does it: float32 source
/// positions, 11-bit weights each rounded, an exact horizontal pass, and the vector vertical pass
/// (`(S >> 4) * beta >> 16` per row, summed, `+ 2 >> 2`) with the scalar tail `(sum + 2^21) >> 22`
/// only for rows shorter than one vector.
pub fn resize_linear_cv(src: &Image, w: usize, h: usize) -> Image {
    if w == src.w && h == src.h {
        return src.clone();
    }
    let taps = |sn: usize, dn: usize| -> Vec<(usize, usize, i32, i32)> {
        let scale = 1.0 / (dn as f64 / sn as f64);
        (0..dn)
            .map(|d| {
                let f = ((d as f64 + 0.5) * scale - 0.5) as f32;
                let mut i = f.floor() as i64;
                let mut fr = f - i as f32;
                if i < 0 {
                    i = 0;
                    fr = 0.0;
                }
                let (i0, i1) = if i as usize >= sn - 1 {
                    fr = 0.0;
                    (sn - 1, sn - 1)
                } else {
                    (i as usize, i as usize + 1)
                };
                let c0 = ((1.0 - fr) * 2048.0).round_ties_even() as i32;
                let c1 = (fr * 2048.0).round_ties_even() as i32;
                (i0, i1, c0, c1)
            })
            .collect()
    };
    let xs = taps(src.w, w);
    let ys = taps(src.h, h);
    let c = src.c;
    let n = w * c;
    let hrow = |y: usize| -> Vec<i32> {
        let r = src.row(y);
        let mut o = vec![0i32; n];
        for (x, &(i0, i1, a0, a1)) in xs.iter().enumerate() {
            for k in 0..c {
                o[x * c + k] = r[i0 * c + k] as i32 * a0 + r[i1 * c + k] as i32 * a1;
            }
        }
        o
    };
    let vec_end = n - n % 16;
    let mut out = vec![0u8; n * h];
    for (y, &(j0, j1, b0, b1)) in ys.iter().enumerate() {
        let (s0, s1) = (hrow(j0), hrow(j1));
        let o = &mut out[y * n..(y + 1) * n];
        for i in 0..n {
            let v = if i < vec_end || n >= 16 {
                // rows of 16+ values: the last vector overlaps the one before, so all are vector-made
                let x0 = (s0[i] >> 4) as i16 as i32;
                let x1 = (s1[i] >> 4) as i16 as i32;
                (((x0 * b0) >> 16) + ((x1 * b1) >> 16) + 2) >> 2
            } else {
                (s0[i] * b0 + s1[i] * b1 + (1 << 21)) >> 22
            };
            o[i] = v.clamp(0, 255) as u8;
        }
    }
    Image::from_vec(w, h, c, out)
}

/// cv2.createHanningWindow((w, h), CV_32F): sqrt of the outer product of two Hann windows.
pub fn hanning(w: usize, h: usize) -> Vec<f32> {
    let c0 = 2.0 * std::f64::consts::PI / (w as f64 - 1.0);
    let c1 = 2.0 * std::f64::consts::PI / (h as f64 - 1.0);
    let wc: Vec<f64> = (0..w)
        .map(|j| 0.5 * (1.0 - (c0 * j as f64).cos()))
        .collect();
    let mut out = Vec::with_capacity(w * h);
    for i in 0..h {
        let wr = 0.5 * (1.0 - (c1 * i as f64).cos());
        out.extend(wc.iter().map(|&c| ((wr * c) as f32).sqrt()));
    }
    out
}

/// cv::getOptimalDFTSize: the smallest 2^a 3^b 5^c >= n.
pub fn optimal_dft_size(n: usize) -> usize {
    let mut m = n.max(1);
    loop {
        let mut r = m;
        for p in [2, 3, 5] {
            while r.is_multiple_of(p) {
                r /= p;
            }
        }
        if r == 1 {
            return m;
        }
        m += 1;
    }
}

/// FFT plans for one padded size, kept between frames.
struct Plans {
    m: usize,
    n: usize,
    row_f: Arc<dyn Fft<f64>>,
    col_f: Arc<dyn Fft<f64>>,
    row_i: Arc<dyn Fft<f64>>,
    col_i: Arc<dyn Fft<f64>>,
}

impl Plans {
    fn new(m: usize, n: usize) -> Self {
        let mut p = FftPlanner::new();
        Self {
            m,
            n,
            row_f: p.plan_fft_forward(n),
            col_f: p.plan_fft_forward(m),
            row_i: p.plan_fft_inverse(n),
            col_i: p.plan_fft_inverse(m),
        }
    }

    fn fft2(&self, a: &mut [Complex64], inverse: bool) {
        let (m, n) = (self.m, self.n);
        let (rf, cf) = if inverse {
            (&self.row_i, &self.col_i)
        } else {
            (&self.row_f, &self.col_f)
        };
        for r in a.chunks_exact_mut(n) {
            rf.process(r);
        }
        let mut col = vec![Complex64::default(); m];
        for x in 0..n {
            for y in 0..m {
                col[y] = a[y * n + x];
            }
            cf.process(&mut col);
            for y in 0..m {
                a[y * n + x] = col[y];
            }
        }
    }
}

/// cv2.phaseCorrelate(a, b, window): ((dx, dy), response) — the shift of b against a.
pub struct PhaseCorrelator {
    plans: Option<Plans>,
}

impl Default for PhaseCorrelator {
    fn default() -> Self {
        Self::new()
    }
}

impl PhaseCorrelator {
    pub fn new() -> Self {
        Self { plans: None }
    }

    pub fn correlate(&mut self, a: &Grey, b: &Grey, window: &[f32]) -> ((f64, f64), f64) {
        let (h, w) = (a.h, a.w);
        let (m, n) = (optimal_dft_size(h), optimal_dft_size(w));
        if self.plans.as_ref().is_none_or(|p| p.m != m || p.n != n) {
            self.plans = Some(Plans::new(m, n));
        }
        let plans = self.plans.as_ref().expect("plans");
        let pad = |g: &Grey| {
            let mut out = vec![Complex64::default(); m * n];
            for y in 0..h {
                for x in 0..w {
                    // the window is applied in float32, as OpenCV multiplies CV_32F mats
                    out[y * n + x].re = (g.data[y * w + x] * window[y * w + x]) as f64;
                }
            }
            out
        };
        let mut fa = pad(a);
        let mut fb = pad(b);
        plans.fft2(&mut fa, false);
        plans.fft2(&mut fb, false);
        // P = A conj(B); C = P / |P| (OpenCV's divSpectrums by the magnitude, + FLT_EPSILON)
        let eps = f32::EPSILON as f64;
        for (x, y) in fa.iter_mut().zip(fb.iter()) {
            let p = *x * y.conj();
            let mag = p.norm();
            *x = p * (mag / (mag * mag + eps));
        }
        plans.fft2(&mut fa, true);
        let c: Vec<f64> = fa.iter().map(|v| v.re).collect();
        let c = fft_shift(&c, n, m);
        // peak (first maximum in row-major order, as minMaxLoc)
        let mut peak = 0;
        for (i, v) in c.iter().enumerate() {
            if *v > c[peak] {
                peak = i;
            }
        }
        let (px, py) = ((peak % n) as i64, (peak / n) as i64);
        let (tx, ty, resp) = weighted_centroid(&c, n, m, px, py);
        let response = resp / (m * n) as f64;
        ((n as f64 / 2.0 - tx, m as f64 / 2.0 - ty), response)
    }
}

/// fftShift as the venv's OpenCV (5.1) does it: a roll by half the size on each axis (numpy's
/// fftshift), right for odd sizes too (OpenCV 4 swapped xMid x yMid quadrants and left the last
/// row/column of odd sizes in place).
fn fft_shift(c: &[f64], n: usize, m: usize) -> Vec<f64> {
    let (xm, ym) = (n / 2, m / 2);
    let mut out = vec![0.0; c.len()];
    for y in 0..m {
        for x in 0..n {
            out[((y + ym) % m) * n + (x + xm) % n] = c[y * n + x];
        }
    }
    out
}

/// OpenCV's weightedCentroid over a 5x5 box: (x, y, sum of intensities).
fn weighted_centroid(c: &[f64], n: usize, m: usize, px: i64, py: i64) -> (f64, f64, f64) {
    let minr = (py - 2).max(0);
    let maxr = (py + 2).min(m as i64 - 1);
    let minc = (px - 2).max(0);
    let maxc = (px + 2).min(n as i64 - 1);
    let (mut cx, mut cy, mut sum) = (0.0, 0.0, 0.0);
    for y in minr..=maxr {
        for x in minc..=maxc {
            // the correlation surface is CV_32F in OpenCV
            let v = c[y as usize * n + x as usize] as f32 as f64;
            cx += x as f64 * v;
            cy += y as f64 * v;
            sum += v;
        }
    }
    let resp = sum;
    let sum = sum + f64::EPSILON;
    (cx / sum, cy / sum, resp)
}

/// live.py's pan state: the last small grey frame, its window, the accumulated ground pan (units)
/// and screen pan (px).
pub struct Pan {
    prev: Option<Grey>,
    win: Option<(usize, usize, Vec<f32>)>,
    pc: PhaseCorrelator,
    pub pan: [f64; 2],
    pub cam_px: [f64; 2],
    /// minimum response for a shift to count, and the largest shift (bigger: a camera snap)
    pub min_response: f64,
    pub max_shift: f64,
}

impl Default for Pan {
    fn default() -> Self {
        Self::new()
    }
}

impl Pan {
    pub fn new() -> Self {
        Self {
            prev: None,
            win: None,
            pc: PhaseCorrelator::new(),
            pan: [0.0; 2],
            cam_px: [0.0; 2],
            min_response: 0.03,
            max_shift: 60.0,
        }
    }

    /// The start of `Analyzer.frame`: updates `pan` / `cam_px` from frame `f` (w x h analysed px).
    /// Returns the raw (dx, dy) and response when there was a previous frame.
    pub fn step(&mut self, f: &Image, cam: &Camera) -> Option<((f64, f64), f64)> {
        let (g, k) = small_grey(f);
        if self
            .win
            .as_ref()
            .is_none_or(|(w, h, _)| *w != g.w || *h != g.h)
        {
            self.win = Some((g.w, g.h, hanning(g.w, g.h)));
        }
        let mut out = None;
        if let Some(prev) = self.prev.as_ref().filter(|p| p.w == g.w && p.h == g.h) {
            let win = &self.win.as_ref().expect("window").2;
            let ((dx, dy), resp) = self.pc.correlate(prev, &g, win);
            if resp > self.min_response && dx.hypot(dy) < self.max_shift {
                let d = [dx * k as f64, dy * k as f64];
                let gd = pan_delta(cam, f.w as f64, f.h as f64, d);
                self.pan[0] += gd[0];
                self.pan[1] += gd[1];
                self.cam_px[0] += d[0];
                self.cam_px[1] += d[1];
            }
            out = Some(((dx, dy), resp));
        }
        self.prev = Some(g);
        out
    }
}

/// cv2.matchTemplate(img, tpl, TM_CCOEFF_NORMED).max() on grey images; None when the image is
/// not bigger than the template.
pub fn match_max(img: &Image, tpl: &Image) -> Option<f64> {
    if img.h <= tpl.h || img.w <= tpl.w {
        return None;
    }
    let (tw, th) = (tpl.w, tpl.h);
    let tn = (tw * th) as f64;
    let tmean = tpl.data.iter().map(|&v| v as f64).sum::<f64>() / tn;
    let t: Vec<f64> = tpl.data.iter().map(|&v| v as f64 - tmean).collect();
    let tnorm2: f64 = t.iter().map(|v| v * v).sum();
    let templ_norm = tnorm2.sqrt();
    let mut best = f64::MIN;
    for y in 0..=img.h - th {
        for x in 0..=img.w - tw {
            let (mut s, mut s2, mut cross) = (0.0, 0.0, 0.0);
            for j in 0..th {
                let row = &img.data[(y + j) * img.w + x..(y + j) * img.w + x + tw];
                let trow = &t[j * tw..(j + 1) * tw];
                for (a, b) in row.iter().zip(trow) {
                    let a = *a as f64;
                    s += a;
                    s2 += a * a;
                    cross += a * b;
                }
            }
            let wnd_mean2 = s * s / tn;
            let tt = (s2 - wnd_mean2).max(0.0).sqrt() * templ_norm;
            let num = if cross.abs() < tt {
                cross / tt
            } else if cross.abs() < tt * 1.125 {
                cross.signum()
            } else {
                0.0
            };
            best = best.max(num);
        }
    }
    Some(best)
}

/// Reads an 8-bit PNG as BGR (grey and alpha are expanded / dropped).
pub fn read_png_bgr(path: &Path) -> Result<Image> {
    let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf)?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => return Err(anyhow!("unsupported PNG colour type {other:?}")),
    };
    let mut data = Vec::with_capacity(w * h * 3);
    for p in buf[..w * h * ch].chunks_exact(ch) {
        match ch {
            1 | 2 => data.extend_from_slice(&[p[0], p[0], p[0]]),
            _ => data.extend_from_slice(&[p[2], p[1], p[0]]),
        }
    }
    Ok(Image::from_vec(w, h, 3, data))
}

/// The STUNNED label over the player (live.py `stun_cue`'s image part).
pub struct StunLabel {
    pub tpl: Image,
    pub s: f64,
    /// match score above which the label is there
    pub threshold: f64,
}

impl StunLabel {
    /// Loads tools/live/assets/tpl_stunned.png (1440p) scaled for an analysed height `h`.
    pub fn load(path: &Path, h: usize) -> Result<Self> {
        let s = h as f64 / 1440.0;
        let tpl = grey_cv(&read_png_bgr(path)?);
        let w = ((tpl.w as f64 * s).round_ties_even() as usize).max(8);
        let th = ((tpl.h as f64 * s).round_ties_even() as usize).max(4);
        Ok(Self {
            tpl: tpl.resize_area(w, th),
            s,
            threshold: 0.7,
        })
    }

    /// Whether the label shows above the player's box (analysed px).
    pub fn stunned(&self, f: &Image, me_box: &[f32; 4]) -> bool {
        let s = self.s;
        let (x0, y0) = (me_box[0] as i64, me_box[1] as i64);
        let band = f.crop(
            0.max(x0 - (60.0 * s) as i64),
            0.max(y0 - (50.0 * s) as i64),
            x0 + (260.0 * s) as i64,
            0.max(y0 + (5.0 * s) as i64),
        );
        if band.is_empty() {
            return false;
        }
        match_max(&grey_cv(&band), &self.tpl).is_some_and(|r| r > self.threshold)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn textured(w: usize, h: usize, dx: f64, dy: f64) -> Grey {
        let data = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f64 - dx, (i / w) as f64 - dy);
                (128.0 + 60.0 * (x * 0.21).sin() * (y * 0.17).cos() + 40.0 * ((x + y) * 0.05).sin())
                    as f32
            })
            .collect();
        Grey { w, h, data }
    }

    #[test]
    fn phase_correlation_matches_opencv() {
        let (w, h) = (120, 90);
        let a = textured(w, h, 0.0, 0.0);
        let b = textured(w, h, 4.0, -3.0);
        let ((dx, dy), resp) = PhaseCorrelator::new().correlate(&a, &b, &hanning(w, h));
        // cv2.phaseCorrelate on the same images (OpenCV 5.1): ((0.38384, -0.28405), 0.82013)
        assert!(
            (dx - 0.38384).abs() < 1e-3 && (dy + 0.28405).abs() < 1e-3,
            "{dx} {dy}"
        );
        assert!((resp - 0.82013).abs() < 1e-3, "{resp}");
    }

    /// `resized0.bgr` is cv2.resize of the first fixture frame's small_grey crop (scratchpad rs.py).
    #[test]
    #[ignore]
    fn resize_matches_opencv_bit_for_bit() {
        let dir = std::env::var_os("OVERSEER_LIVE_FIXTURE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(
                    r"C:\Users\conta\AppData\Local\Temp\claude\s\261562663579\scratchpad\f1",
                )
            });
        let raw = std::fs::read(dir.join("frames.bgr")).unwrap();
        let f = Image::from_vec(1920, 1080, 3, raw[..1920 * 1080 * 3].to_vec());
        let c = f.crop(345, 118, 1459, 864);
        let ours = resize_linear_cv(&c, c.w / 3, c.h / 3);
        let cv = std::fs::read(dir.join("resized0.bgr")).unwrap();
        let diff: Vec<i32> = ours
            .data
            .iter()
            .zip(&cv)
            .map(|(a, b)| *a as i32 - *b as i32)
            .collect();
        let bad = diff.iter().filter(|d| **d != 0).count();
        println!(
            "differing {bad} of {}, max {}",
            diff.len(),
            diff.iter().map(|d| d.abs()).max().unwrap()
        );
        assert_eq!(bad, 0);
        let g = grey_cv(&ours);
        let cvg = std::fs::read(dir.join("grey0.u8")).unwrap();
        let gd: Vec<(usize, u8, u8)> = g
            .data
            .iter()
            .zip(&cvg)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, (a, b))| (i, *a, *b))
            .collect();
        println!(
            "grey differing {} e.g. {:?}",
            gd.len(),
            &gd[..gd.len().min(5)]
        );
        if let Some(&(i, _, _)) = gd.first() {
            println!("bgr {:?}", &ours.data[i * 3..i * 3 + 3]);
        }
    }

    #[test]
    fn dft_sizes_are_235_smooth() {
        assert_eq!(optimal_dft_size(248), 250);
        assert_eq!(optimal_dft_size(371), 375);
        assert_eq!(optimal_dft_size(1), 1);
    }

    #[test]
    fn the_template_is_found_where_it_is() {
        let mut img = Image::filled(40, 20, 1, 10);
        let tpl = Image::from_vec(3, 2, 1, vec![10, 200, 30, 90, 5, 250]);
        img.paste(&tpl, 17, 9);
        assert!((match_max(&img, &tpl).unwrap() - 1.0).abs() < 1e-9);
    }
}
