//! The cast detectors' per-sample features around a caster (tools/vision/src/castdet/ringfeat.py):
//! `ring_feats` (bright, saturated, changed pixels by hue in distance rings, and the best radial
//! streak) and `blob_feats` (missile-colour blobs that changed). Same numbers as the numpy/OpenCV code.

use super::image::Image;

pub const RINGS: [f64; 6] = [0.0, 150.0, 320.0, 520.0, 760.0, 1100.0];
pub const HBINS: usize = 12;
pub const SECT: usize = 24;
pub const NFEAT: usize = (RINGS.len() - 1) * (HBINS + 1) + (RINGS.len() - 2) + HBINS + 2;
pub const BLOB_RINGS: [f64; 6] = [0.0, 200.0, 400.0, 650.0, 900.0, 1200.0];
pub const NBLOB: usize = 2 * (BLOB_RINGS.len() - 1) + 4;

/// numpy's `frame[y0:y1:step, x0:x1:step]`, with the pixel coordinates it came from.
struct Sub {
    img: Image,
    x0: usize,
    y0: usize,
    step: usize,
}

fn subsample(frame: &Image, x0: usize, x1: usize, y0: usize, y1: usize, step: usize) -> Sub {
    let w = (x1 - x0).div_ceil(step);
    let h = (y1 - y0).div_ceil(step);
    let c = frame.c;
    let mut data = Vec::with_capacity(w * h * c);
    for j in 0..h {
        let row = frame.row(y0 + j * step);
        for i in 0..w {
            let x = x0 + i * step;
            data.extend_from_slice(&row[x * c..x * c + c]);
        }
    }
    Sub {
        img: Image::from_vec(w, h, c, data),
        x0,
        y0,
        step,
    }
}

/// The window `[c - r, c + r)` on one axis, as `int(max(0, c - r))`, `int(min(n, c + r))`.
fn span(c: f64, r: f64, n: usize) -> (usize, usize) {
    let lo = (c - r).max(0.0) as i64;
    let hi = (c + r).min(n as f64) as i64;
    (lo.max(0) as usize, hi.max(0) as usize)
}

/// |a - b| summed over the channels, per pixel (int16 in numpy).
fn diff_sum(a: &Image, b: &Image, i: usize) -> i32 {
    let (pa, pb) = (&a.data[i * 3..i * 3 + 3], &b.data[i * 3..i * 3 + 3]);
    (0..3).map(|k| (pa[k] as i32 - pb[k] as i32).abs()).sum()
}

/// numpy's float `a % b` (the sign of b).
fn py_mod(a: f64, b: f64) -> f64 {
    let m = a % b;
    if m != 0.0 && (m < 0.0) != (b < 0.0) {
        m + b
    } else {
        m
    }
}

/// numpy's float `a // b`, as CPython computes it.
fn py_floordiv(a: f64, b: f64) -> f64 {
    let m = py_mod(a, b);
    let div = (a - m) / b;
    let f = div.floor();
    if div - f > 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// `np.searchsorted(edges, v, side="right") - 1`
fn ring_of(edges: &[f64], v: f64) -> i64 {
    edges.iter().filter(|&&e| e <= v).count() as i64 - 1
}

/// ringfeat.ring_feats(frame, prev, cx, cy, s, step=2)
pub fn ring_feats(frame: &Image, prev: Option<&Image>, cx: f64, cy: f64, s: f64) -> Vec<f32> {
    let step = 2;
    let r_px = RINGS[RINGS.len() - 1] * s;
    let (x0, x1) = span(cx, r_px, frame.w);
    let (y0, y1) = span(cy, r_px, frame.h);
    let nr = RINGS.len() - 1;
    let mut out = vec![0f32; NFEAT];
    if x1 < x0 + 8 || y1 < y0 + 8 {
        return out;
    }
    let a = subsample(frame, x0, x1, y0, y1, step);
    let b = prev.map(|p| subsample(p, x0, x1, y0, y1, step));
    let hsv = a.img.hsv();
    let n = a.img.w * a.img.h;
    let mut m = vec![false; n];
    let mut r = vec![0f64; n];
    let mut hue = vec![0usize; n];
    let mut ang = vec![0usize; n];
    for j in 0..a.img.h {
        for i in 0..a.img.w {
            let k = j * a.img.w + i;
            let (h, sat, v) = (hsv.data[k * 3], hsv.data[k * 3 + 1], hsv.data[k * 3 + 2]);
            let mut on = sat > 110 && v > 150;
            if let Some(b) = &b {
                on &= diff_sum(&a.img, &b.img, k) > 60;
            }
            m[k] = on;
            let (dx, dy) = (
                (a.x0 + i * a.step) as f64 - cx,
                (a.y0 + j * a.step) as f64 - cy,
            );
            r[k] = dx.hypot(dy) / s;
            hue[k] = h as usize * HBINS / 180;
            if !on || r[k] < RINGS[1] {
                continue; // the sector is only needed for far evidence pixels
            }
            let deg = py_mod(dy.atan2(dx) * 180.0 / std::f64::consts::PI, 360.0);
            ang[k] = (py_floordiv(deg * SECT as f64, 360.0) as usize).min(SECT - 1);
        }
    }
    for k in 0..nr {
        let (lo, hi) = (RINGS[k], RINGS[k + 1]);
        let mut area = 0usize;
        let mut cnt = [0usize; HBINS];
        let mut sel = 0usize;
        for p in 0..n {
            if r[p] >= lo && r[p] < hi {
                area += 1;
                if m[p] {
                    cnt[hue[p]] += 1;
                    sel += 1;
                }
            }
        }
        let area = area.max(1) as f64;
        let o = k * (HBINS + 1);
        for (q, c) in cnt.iter().enumerate() {
            out[o + q] = (*c as f64 / area * 100.0).sqrt() as f32;
        }
        out[o + HBINS] = (sel as f64 / area * 100.0).sqrt() as f32;
    }
    let o = nr * (HBINS + 1);
    let far: Vec<usize> = (0..n).filter(|&p| m[p] && r[p] >= RINGS[1]).collect();
    if !far.is_empty() {
        let mut tab = vec![[0f32; 5]; SECT];
        for &p in &far {
            let ri = ring_of(&RINGS, r[p]).clamp(0, nr as i64 - 1) as usize;
            tab[ang[p]][ri] += 1.0;
        }
        let tab3: Vec<[f32; 5]> = (0..SECT)
            .map(|i| {
                let (a, b, c) = (tab[i], tab[(i + SECT - 1) % SECT], tab[(i + 1) % SECT]);
                std::array::from_fn(|q| a[q] + b[q] + c[q])
            })
            .collect();
        let score = |t: &[f32; 5]| {
            let pos = t[1..].iter().filter(|&&v| v > 0.0).count() as f32;
            pos * 1000.0 + t[1..].iter().sum::<f32>()
        };
        let mut best = 0;
        for i in 1..SECT {
            if score(&tab3[i]) > score(&tab3[best]) {
                best = i;
            }
        }
        for q in 0..nr - 1 {
            out[o + q] = tab3[best][q + 1].sqrt();
        }
        let mut cnt = [0usize; HBINS];
        for &p in &far {
            let d = ((ang[p] as i64 - best as i64 + (SECT / 2) as i64).rem_euclid(SECT as i64)
                - (SECT / 2) as i64)
                .abs();
            if d <= 1 {
                cnt[hue[p]] += 1;
            }
        }
        for (q, c) in cnt.iter().enumerate() {
            out[o + nr - 1 + q] = (*c as f64).sqrt() as f32;
        }
        let total: f32 = tab.iter().map(|t| t[1..].iter().sum::<f32>()).sum();
        out[NFEAT - 2] = tab3[best][1..].iter().sum::<f32>() / total.max(1.0);
        out[NFEAT - 1] = tab3[best][1..].iter().filter(|&&v| v > 2.0).count() as f32;
    }
    out
}

/// cv2.morphologyEx(MORPH_CLOSE, 3x3 ones) on a 0/1 mask: dilate then erode, border pixels ignored.
fn close3(m: &[u8], w: usize, h: usize) -> Vec<u8> {
    let pass = |src: &[u8], dilate: bool| -> Vec<u8> {
        let mut out = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut v = if dilate { 0 } else { 1 };
                for yy in y.saturating_sub(1)..(y + 2).min(h) {
                    for xx in x.saturating_sub(1)..(x + 2).min(w) {
                        let s = src[yy * w + xx];
                        v = if dilate { v.max(s) } else { v.min(s) };
                    }
                }
                out[y * w + x] = v;
            }
        }
        out
    };
    pass(&pass(m, true), false)
}

/// One 8-connected component: its pixels (x, y), in raster order of the labels.
struct Comp {
    xs: Vec<f64>,
    ys: Vec<f64>,
}

/// cv2.connectedComponentsWithStats(m, 8) without the background: components in order of their first
/// pixel in raster order.
fn components(m: &[u8], w: usize, h: usize) -> Vec<Comp> {
    let mut lab = vec![usize::MAX; w * h];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..w * h {
        if m[start] == 0 || lab[start] != usize::MAX {
            continue;
        }
        let id = out.len();
        let mut c = Comp {
            xs: Vec::new(),
            ys: Vec::new(),
        };
        lab[start] = id;
        stack.push(start);
        while let Some(p) = stack.pop() {
            let (x, y) = (p % w, p / w);
            c.xs.push(x as f64);
            c.ys.push(y as f64);
            for yy in y.saturating_sub(1)..(y + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    let q = yy * w + xx;
                    if m[q] != 0 && lab[q] == usize::MAX {
                        lab[q] = id;
                        stack.push(q);
                    }
                }
            }
        }
        out.push(c);
    }
    out
}

/// ringfeat.blob_feats(frame, prev, cx, cy, s, band, step=2)
pub fn blob_feats(
    frame: &Image,
    prev: Option<&Image>,
    cx: f64,
    cy: f64,
    s: f64,
    band: (u8, u8),
) -> Vec<f32> {
    let step = 2usize;
    let r_px = BLOB_RINGS[BLOB_RINGS.len() - 1] * s;
    let (x0, x1) = span(cx, r_px, frame.w);
    let (y0, y1) = span(cy, r_px, frame.h);
    let mut out = vec![0f32; NBLOB];
    if x1 < x0 + 8 || y1 < y0 + 8 {
        return out;
    }
    let a = subsample(frame, x0, x1, y0, y1, step);
    let b = prev.map(|p| subsample(p, x0, x1, y0, y1, step));
    let (w, h) = (a.img.w, a.img.h);
    let hsv = a.img.hsv();
    let mut m = vec![0u8; w * h];
    for k in 0..w * h {
        let (hh, ss, vv) = (hsv.data[k * 3], hsv.data[k * 3 + 1], hsv.data[k * 3 + 2]);
        let mut on = hh >= band.0 && hh <= band.1 && ss >= 120 && vv >= 150;
        if let Some(b) = &b {
            on &= diff_sum(&a.img, &b.img, k) > 50;
        }
        m[k] = on as u8;
    }
    let m = close3(&m, w, h);
    let (pcx, pcy) = (
        (cx - x0 as f64) / step as f64,
        (cy - y0 as f64) / step as f64,
    );
    let nr = BLOB_RINGS.len() - 1;
    let (mut far, mut far_area, mut far_rad) = (0f64, 0f64, 0f64);
    let st = step as f64;
    for c in components(&m, w, h) {
        let n = c.xs.len() as f64;
        let area = n * st * st / (s * s);
        if area < 60.0 {
            continue;
        }
        let (mx, my) = (c.xs.iter().sum::<f64>() / n, c.ys.iter().sum::<f64>() / n);
        let d = (mx - pcx).hypot(my - pcy) * st / s;
        let k = ring_of(&BLOB_RINGS, d);
        if k < 0 || k as usize >= nr {
            continue;
        }
        let k = k as usize;
        out[2 * k] = out[2 * k].max((area.sqrt() / 10.0) as f32);
        out[2 * k + 1] += 1.0;
        if d > far && area > 150.0 {
            let rad = if c.xs.len() > 4 {
                // np.cov (ddof 1) and np.linalg.eigh of the 2x2 covariance
                let (mut sxx, mut syy, mut sxy) = (0f64, 0f64, 0f64);
                for (x, y) in c.xs.iter().zip(&c.ys) {
                    let (dx, dy) = (x - mx, y - my);
                    sxx += dx * dx;
                    syy += dy * dy;
                    sxy += dx * dy;
                }
                let (sxx, syy, sxy) = (sxx / (n - 1.0), syy / (n - 1.0), sxy / (n - 1.0));
                let tr = (sxx + syy) / 2.0;
                let disc = (((sxx - syy) / 2.0).powi(2) + sxy * sxy).sqrt();
                let (ev0, ev1) = (tr - disc, tr + disc);
                let ax = if sxy.abs() > 1e-12 {
                    let v = (ev1 - syy, sxy);
                    let l = v.0.hypot(v.1);
                    (v.0 / l, v.1 / l)
                } else if sxx >= syy {
                    (1.0, 0.0)
                } else {
                    (0.0, 1.0)
                };
                let rv = (mx - pcx, my - pcy);
                (ax.0 * rv.0 + ax.1 * rv.1).abs() / (rv.0.hypot(rv.1) + 1e-6)
                    * (1.0 - ev0 / (ev1 + 1e-6))
            } else {
                0.0
            };
            far = d;
            far_area = area;
            far_rad = rad;
        }
    }
    let cnt: f32 = (0..nr).map(|k| out[2 * k + 1]).sum();
    out[2 * nr] = (far / 1000.0) as f32;
    out[2 * nr + 1] = (far_area.sqrt() / 10.0) as f32;
    out[2 * nr + 2] = far_rad as f32;
    out[2 * nr + 3] = cnt.min(10.0) / 10.0;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_sizes_match_ringfeat() {
        assert_eq!(NFEAT, 83);
        assert_eq!(NBLOB, 14);
    }

    #[test]
    fn a_still_frame_has_no_evidence() {
        let f = Image::filled(400, 300, 3, 200);
        assert!(ring_feats(&f, Some(&f), 200.0, 150.0, 0.75)
            .iter()
            .all(|&v| v == 0.0));
        assert!(blob_feats(&f, Some(&f), 200.0, 150.0, 0.75, (72, 93))
            .iter()
            .all(|&v| v == 0.0));
    }

    #[test]
    fn closing_joins_a_one_pixel_gap_and_components_are_8_connected() {
        let (w, h) = (6, 3);
        let mut m = vec![0u8; w * h];
        for x in [0, 1, 3, 4] {
            m[w + x] = 1;
        }
        let c = close3(&m, w, h);
        assert_eq!(c[w + 2], 1);
        let mut d = vec![0u8; 9];
        d[0] = 1;
        d[4] = 1;
        assert_eq!(components(&d, 3, 3).len(), 1);
    }
}
