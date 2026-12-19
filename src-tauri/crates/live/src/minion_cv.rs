//! OpenCV operations the minion layer needs beyond image.rs: connected components (labels in
//! OpenCV's order), dilation, and cv2.resize for 8-bit and float images in the modes the Python
//! uses (INTER_LINEAR, INTER_AREA incl. its upscaling rule, INTER_CUBIC, INTER_NEAREST), following
//! OpenCV's coefficient tables and fixed-point rounding.

use super::image::Image;

/// cv2.connectedComponentsWithStats(mask, 8): label 0 is the background; components are numbered
/// in the order OpenCV's block-based labelling (Spaghetti / Grana, 2x2 blocks) first meets them.
pub struct Components {
    pub n: usize,
    /// per pixel, 0 = background
    pub labels: Vec<u32>,
    pub w: usize,
    pub h: usize,
    /// [x, y, w, h, area] per label (index 0 = background, unused)
    pub stats: Vec<[i64; 5]>,
    pub centroids: Vec<(f64, f64)>,
}

impl Components {
    /// numpy's `labels[y0:y1, x0:x1] > 0` as f32 (1.0 / 0.0), row-major.
    pub fn fg_box(&self, x: usize, y: usize, w: usize, h: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(w * h);
        for yy in y..y + h {
            for xx in x..x + w {
                out.push(if self.labels[yy * self.w + xx] > 0 {
                    1.0
                } else {
                    0.0
                });
            }
        }
        out
    }
}

/// Components of the non-zero pixels of a 1-channel mask, 8-connected.
pub fn components(mask: &Image) -> Components {
    assert_eq!(mask.c, 1);
    let (w, h) = (mask.w, mask.h);
    let mut parent: Vec<u32> = Vec::new();
    let mut lab = vec![u32::MAX; w * h];
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    // first pass: provisional labels in raster order with union-find
    for y in 0..h {
        for x in 0..w {
            if mask.data[y * w + x] == 0 {
                continue;
            }
            let mut best = u32::MAX;
            let mut nb = [u32::MAX; 4];
            let mut k = 0;
            if y > 0 {
                for dx in [-1i64, 0, 1] {
                    let xx = x as i64 + dx;
                    if xx >= 0 && (xx as usize) < w {
                        let l = lab[(y - 1) * w + xx as usize];
                        if l != u32::MAX {
                            nb[k] = l;
                            k += 1;
                        }
                    }
                }
            }
            if x > 0 {
                let l = lab[y * w + x - 1];
                if l != u32::MAX {
                    nb[k] = l;
                    k += 1;
                }
            }
            for &l in &nb[..k] {
                let r = find(&mut parent, l);
                best = best.min(r);
            }
            if best == u32::MAX {
                let l = parent.len() as u32;
                parent.push(l);
                lab[y * w + x] = l;
            } else {
                for &l in &nb[..k] {
                    let r = find(&mut parent, l);
                    if r != best {
                        parent[r as usize] = best;
                    }
                }
                lab[y * w + x] = best;
            }
        }
    }
    // each root's first 2x2 block in block-raster order decides the final number (OpenCV's order)
    let mut key: Vec<(usize, usize)> = vec![(usize::MAX, usize::MAX); parent.len()];
    for y in 0..h {
        for x in 0..w {
            let l = lab[y * w + x];
            if l == u32::MAX {
                continue;
            }
            let r = find(&mut parent, l) as usize;
            let k = (y / 2, x / 2);
            if k < key[r] {
                key[r] = k;
            }
        }
    }
    let mut roots: Vec<usize> = (0..parent.len())
        .filter(|&i| parent[i] as usize == i)
        .collect();
    roots.sort_by_key(|&r| key[r]);
    let mut final_of = vec![0u32; parent.len()];
    for (i, &r) in roots.iter().enumerate() {
        final_of[r] = i as u32 + 1;
    }
    let n = roots.len() + 1;
    let mut labels = vec![0u32; w * h];
    let mut stats = vec![[i64::MAX, i64::MAX, i64::MIN, i64::MIN, 0]; n];
    let mut sums = vec![(0f64, 0f64); n];
    for y in 0..h {
        for x in 0..w {
            let l = lab[y * w + x];
            if l == u32::MAX {
                continue;
            }
            let f = final_of[find(&mut parent, l) as usize];
            labels[y * w + x] = f;
            let s = &mut stats[f as usize];
            s[0] = s[0].min(x as i64);
            s[1] = s[1].min(y as i64);
            s[2] = s[2].max(x as i64);
            s[3] = s[3].max(y as i64);
            s[4] += 1;
            sums[f as usize].0 += x as f64;
            sums[f as usize].1 += y as f64;
        }
    }
    let mut centroids = vec![(0.0, 0.0); n];
    for i in 1..n {
        let s = stats[i];
        stats[i] = [s[0], s[1], s[2] - s[0] + 1, s[3] - s[1] + 1, s[4]];
        centroids[i] = (sums[i].0 / s[4] as f64, sums[i].1 / s[4] as f64);
    }
    stats[0] = [
        0,
        0,
        w as i64,
        h as i64,
        (w * h) as i64 - labels.iter().filter(|&&l| l > 0).count() as i64,
    ];
    Components {
        n,
        labels,
        w,
        h,
        stats,
        centroids,
    }
}

/// cv2.dilate with a k x k box of ones (anchor at the centre, outside ignored).
pub fn dilate(mask: &Image, k: usize) -> Image {
    assert_eq!(mask.c, 1);
    let (w, h) = (mask.w, mask.h);
    let r = (k / 2) as i64;
    let lo = -r;
    let hi = k as i64 - 1 - r;
    // separable max: rows then columns
    let mut tmp = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut m = 0;
            for d in lo..=hi {
                let xx = x as i64 + d;
                if xx >= 0 && (xx as usize) < w {
                    m = m.max(mask.data[y * w + xx as usize]);
                }
            }
            tmp[y * w + x] = m;
        }
    }
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut m = 0;
            for d in lo..=hi {
                let yy = y as i64 + d;
                if yy >= 0 && (yy as usize) < h {
                    m = m.max(tmp[yy as usize * w + x]);
                }
            }
            out[y * w + x] = m;
        }
    }
    Image::from_vec(w, h, 1, out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interp {
    Nearest,
    Linear,
    Cubic,
    Area,
}

/// One axis's taps: source index of the first tap and the coefficients (2 for linear / area-mode,
/// 4 for cubic, first tap at sx - 1), as cv::resize builds them.
fn taps(ssize: usize, dsize: usize, scale: f64, interp: Interp) -> Vec<(i64, Vec<f32>)> {
    let inv = 1.0 / scale;
    (0..dsize)
        .map(|d| {
            let (mut sx, mut fx): (i64, f32);
            if interp == Interp::Area {
                sx = (d as f64 * scale).floor() as i64;
                fx = ((d + 1) as f64 - (sx + 1) as f64 * inv) as f32;
                fx = if fx <= 0.0 { 0.0 } else { fx - fx.floor() };
            } else {
                let f = ((d as f64 + 0.5) * scale - 0.5) as f32;
                sx = f.floor() as i64;
                fx = f - sx as f32;
            }
            if interp == Interp::Cubic {
                let a = -0.75f32;
                let x = fx;
                let c0 = ((a * (x + 1.0) - 5.0 * a) * (x + 1.0) + 8.0 * a) * (x + 1.0) - 4.0 * a;
                let c1 = ((a + 2.0) * x - (a + 3.0)) * x * x + 1.0;
                let c2 = ((a + 2.0) * (1.0 - x) - (a + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
                let c3 = 1.0 - c0 - c1 - c2;
                (sx - 1, vec![c0, c1, c2, c3])
            } else {
                if sx < 0 {
                    fx = 0.0;
                    sx = 0;
                }
                if sx >= ssize as i64 - 1 {
                    fx = 0.0;
                    sx = ssize as i64 - 1;
                }
                (sx, vec![1.0 - fx, fx])
            }
        })
        .collect()
}

#[inline]
fn clampi(i: i64, n: usize) -> usize {
    i.clamp(0, n as i64 - 1) as usize
}

/// cv2.resize of an 8-bit image to dw x dh; `scale` = (src / dst) per axis when given as fx / fy
/// (cv2.resize(.., None, fx, fy) maps with 1 / fx, not with the rounded size's ratio).
pub fn resize_u8(
    img: &Image,
    dw: usize,
    dh: usize,
    interp: Interp,
    scale: Option<(f64, f64)>,
) -> Image {
    let (sw, sh, c) = (img.w, img.h, img.c);
    let (scx, scy) = scale.unwrap_or((sw as f64 / dw as f64, sh as f64 / dh as f64));
    if interp == Interp::Nearest {
        let mut out = Vec::with_capacity(dw * dh * c);
        for y in 0..dh {
            let sy = ((y as f64 * scy).floor() as usize).min(sh - 1);
            for x in 0..dw {
                let sx = ((x as f64 * scx).floor() as usize).min(sw - 1);
                out.extend_from_slice(img.px(sx, sy));
            }
        }
        return Image::from_vec(dw, dh, c, out);
    }
    if interp == Interp::Area && scx >= 1.0 && scy >= 1.0 {
        let (ix, iy) = (scx.round(), scy.round());
        if (scx - ix).abs() < f64::EPSILON && (scy - iy).abs() < f64::EPSILON {
            // resizeAreaFast: the integer box mean, rounded
            let (kx, ky) = (ix as usize, iy as usize);
            let area = (kx * ky) as u32;
            let mut out = Vec::with_capacity(dw * dh * c);
            for y in 0..dh {
                for x in 0..dw {
                    for ch in 0..c {
                        let mut s = 0u32;
                        for yy in y * ky..(y + 1) * ky {
                            for xx in x * kx..(x + 1) * kx {
                                s += img.at(xx, yy, ch) as u32;
                            }
                        }
                        out.push(((s + area / 2) / area) as u8);
                    }
                }
            }
            return Image::from_vec(dw, dh, c, out);
        }
        return img.resize_area(dw, dh);
    }
    let mode = if interp == Interp::Area {
        Interp::Area
    } else {
        interp
    };
    let xt = taps(sw, dw, scx, mode);
    let yt = taps(sh, dh, scy, mode);
    let q = |v: f32| (v * 2048.0).round() as i32;
    let xq: Vec<(i64, Vec<i32>)> = xt
        .iter()
        .map(|(s, cs)| (*s, cs.iter().map(|&v| q(v)).collect()))
        .collect();
    let yq: Vec<(i64, Vec<i32>)> = yt
        .iter()
        .map(|(s, cs)| (*s, cs.iter().map(|&v| q(v)).collect()))
        .collect();
    let hrow = |y: usize| -> Vec<i32> {
        let mut r = vec![0i32; dw * c];
        for (x, (sx, cs)) in xq.iter().enumerate() {
            for ch in 0..c {
                let mut v = 0i32;
                for (j, &cf) in cs.iter().enumerate() {
                    let xx = clampi(sx + j as i64, sw);
                    v += img.at(xx, y, ch) as i32 * cf;
                }
                r[x * c + ch] = v;
            }
        }
        r
    };
    let mut cache: Vec<Option<Vec<i32>>> = vec![None; sh];
    let mut out = vec![0u8; dw * dh * c];
    for (y, (sy, cs)) in yq.iter().enumerate() {
        let rows: Vec<usize> = (0..cs.len()).map(|j| clampi(sy + j as i64, sh)).collect();
        for &r in &rows {
            if cache[r].is_none() {
                cache[r] = Some(hrow(r));
            }
        }
        let o = &mut out[y * dw * c..(y + 1) * dw * c];
        for (i, ov) in o.iter_mut().enumerate() {
            let v = if cs.len() == 2 {
                // VResizeLinearVec_32s8u: ((b0 >> 4) * beta0 >> 16) + ((b1 >> 4) * beta1 >> 16), + 2 >> 2
                let b0 = cache[rows[0]].as_ref().unwrap()[i] >> 4;
                let b1 = cache[rows[1]].as_ref().unwrap()[i] >> 4;
                (((b0 * cs[0]) >> 16) + ((b1 * cs[1]) >> 16) + 2) >> 2
            } else {
                let mut s = 0i64;
                for (j, &cf) in cs.iter().enumerate() {
                    s += cache[rows[j]].as_ref().unwrap()[i] as i64 * cf as i64;
                }
                ((s + (1 << 21)) >> 22) as i32
            };
            *ov = v.clamp(0, 255) as u8;
        }
    }
    Image::from_vec(dw, dh, c, out)
}

/// cv2.resize of a 1-channel float image (sw x sh, row-major) to dw x dh.
pub fn resize_f32(
    src: &[f32],
    sw: usize,
    sh: usize,
    dw: usize,
    dh: usize,
    interp: Interp,
) -> Vec<f32> {
    let (scx, scy) = (sw as f64 / dw as f64, sh as f64 / dh as f64);
    if interp == Interp::Area && scx >= 1.0 && scy >= 1.0 {
        let xt = area_tab(sw, dw, scx);
        let yt = area_tab(sh, dh, scy);
        let mut out = vec![0f32; dw * dh];
        for (y, ytaps) in yt.iter().enumerate() {
            for (x, xtaps) in xt.iter().enumerate() {
                let mut s = 0f32;
                for &(sy, wy) in ytaps {
                    let mut r = 0f32;
                    for &(sx, wx) in xtaps {
                        r += src[sy * sw + sx] * wx;
                    }
                    s += r * wy;
                }
                out[y * dw + x] = s;
            }
        }
        return out;
    }
    let xt = taps(sw, dw, scx, interp);
    let yt = taps(sh, dh, scy, interp);
    let mut rows: Vec<Option<Vec<f32>>> = vec![None; sh];
    let hrow = |y: usize| -> Vec<f32> {
        xt.iter()
            .map(|(sx, cs)| {
                cs.iter()
                    .enumerate()
                    .map(|(j, &cf)| src[y * sw + clampi(sx + j as i64, sw)] * cf)
                    .sum()
            })
            .collect()
    };
    let mut out = vec![0f32; dw * dh];
    for (y, (sy, cs)) in yt.iter().enumerate() {
        let idx: Vec<usize> = (0..cs.len()).map(|j| clampi(sy + j as i64, sh)).collect();
        for &r in &idx {
            if rows[r].is_none() {
                rows[r] = Some(hrow(r));
            }
        }
        for x in 0..dw {
            let mut v = 0f32;
            for (j, &cf) in cs.iter().enumerate() {
                v += rows[idx[j]].as_ref().unwrap()[x] * cf;
            }
            out[y * dw + x] = v;
        }
    }
    out
}

/// computeResizeAreaTab: (source index, weight) per output index.
fn area_tab(ssize: usize, dsize: usize, scale: f64) -> Vec<Vec<(usize, f32)>> {
    (0..dsize)
        .map(|dx| {
            let fsx1 = dx as f64 * scale;
            let fsx2 = fsx1 + scale;
            let cell = scale.min(ssize as f64 - fsx1);
            let sx2 = (fsx2.floor() as i64).min(ssize as i64 - 1);
            let sx1 = (fsx1.ceil() as i64).min(sx2);
            let mut t = Vec::new();
            if sx1 as f64 - fsx1 > 1e-3 {
                t.push(((sx1 - 1) as usize, ((sx1 as f64 - fsx1) / cell) as f32));
            }
            for sx in sx1..sx2 {
                t.push((sx as usize, (1.0 / cell) as f32));
            }
            if fsx2 - sx2 as f64 > 1e-3 {
                t.push((
                    sx2 as usize,
                    ((fsx2 - sx2 as f64).min(1.0).min(cell) / cell) as f32,
                ));
            }
            t
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_are_numbered_by_first_block() {
        // two blobs: the right one starts a row lower but in the same 2-row block band, further left
        // in block order it comes second (by x) after the one in the first block
        #[rustfmt::skip]
        let m = Image::from_vec(6, 2, 1, vec![
            0, 0, 0, 0, 1, 1,
            1, 0, 0, 0, 0, 0,
        ]);
        let c = components(&m);
        assert_eq!(c.n, 3);
        assert_eq!(c.stats[1], [0, 1, 1, 1, 1]);
        assert_eq!(c.stats[2], [4, 0, 2, 1, 2]);
    }

    #[test]
    fn dilation_grows_a_point_to_a_box() {
        let mut m = Image::new(7, 7, 1);
        m.data[3 * 7 + 3] = 1;
        let d = dilate(&m, 5);
        assert_eq!(d.data.iter().filter(|&&v| v == 1).count(), 25);
    }

    #[test]
    fn float_linear_halving_averages() {
        let v = resize_f32(&[0.0, 1.0, 1.0, 1.0], 2, 2, 1, 1, Interp::Linear);
        assert!((v[0] - 0.75).abs() < 1e-6);
        let a = resize_f32(&[0.0, 1.0, 1.0, 1.0], 2, 2, 1, 1, Interp::Area);
        assert!((a[0] - 0.75).abs() < 1e-6);
    }
}
