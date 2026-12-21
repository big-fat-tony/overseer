//! The bot lane wave from the video alone (overseer-training coach/waves/live_waves.py, the model is
//! assets/waves_live.json from coach/waves/train_live.py): where each side's minions are, who is
//! pushing and whether a wave is crashing into a tower.
//!
//! Twice a second, from the 1440p frame:
//! - minimap dots: red (enemy) / blue (ally) blobs that differ from the minimap's background (the
//!   per-pixel median of crops kept every 2 s over the last 120 s, refreshed every 30 s), sized to a
//!   number of minions, near the bot lane path; cells that held a dot in over a quarter of the last
//!   240 samples are structures; dots inside the camera rectangle are left to the screen;
//! - screen bars: minion health bars (a coloured fill, the dark empty part, a dark frame, no mana
//!   bar under it), put on the map through the camera rectangle's centre.
//!
//! Each game second: lane histograms, both fronts (the 2nd most advanced minion), the minions near
//! them, the rule state with the outer towers, and the same a few seconds back, into gradient-boosted
//! trees (one ensemble per state). Checked against the decoded replays of his 24 games (leave one
//! game out, see the model's `source`).
//!
//! Our side comes from the minimap: the base drawn in ally blue is ours.
//! Out: spans {id, t0, t1, text, color} in recording seconds, one per run of a state.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::image::{median_u8, Image};

/// The minimap in a 1440p frame, and the screen above the HUD the bars are read in.
pub const MM: (usize, usize, usize, usize) = (2000, 880, 560, 560);
pub const PLAY: (usize, usize, usize, usize) = (0, 0, 2560, 1265);
/// tools/minimap/calib.json (what live_waves.py was trained with): world -> crop px.
const CAL: (f64, f64, f64, f64) = (
    0.03433114030841702,
    28.6567898864066,
    -0.03424681268500362,
    534.1115589806948,
);
const BOX_W: i64 = 138;
const BOX_H: i64 = 76;
const MM_S: i64 = 560;
/// a rectangle edge this close to the crop's side is the map border clipping it
const EDGE: i64 = 40;
const DOT_AREA: f64 = 40.0;
const BG_EVERY_S: f64 = 2.0;
const BG_KEEP_S: f64 = 120.0;
const BG_REFRESH_S: f64 = 30.0;
const BG_MIN: usize = 20;
const STATIC_N: usize = 240;
const STATIC_SHARE: f64 = 0.25;
const STATIC_MIN: usize = 40;
const CRASH_TOL: f64 = 1100.0;
pub const SAMPLE_HZ: f64 = 2.0;
/// the shown state: the mean of the last this many seconds' probabilities (train_live.py's SMOOTH)
pub const SMOOTH_S: i64 = 3;
/// a side's base colour this many pixels ahead of the other's decides our team
const SIDE_MARGIN: i64 = 150;

const BOT: [(f64, f64); 9] = [
    (1550.0, 1660.0),
    (4281.0, 1253.0),
    (6919.0, 1483.0),
    (10504.0, 1029.0),
    (12800.0, 1900.0),
    (13866.0, 4505.0),
    (13327.0, 8226.0),
    (13624.0, 10572.0),
    (13150.0, 13100.0),
];
const BLUE_OUTER: (f64, f64) = (10504.0, 1029.0);
const RED_OUTER: (f64, f64) = (13866.0, 4505.0);

pub const STATES: [&str; 6] = [
    "crash_enemy",
    "crash_own",
    "push_ally",
    "push_enemy",
    "even",
    "walking",
];

fn lane_len() -> f64 {
    BOT.windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .sum()
}

/// lane.py's project: (s in 0..1 along the bot lane from the blue nexus, distance from the path)
pub fn project(x: f64, z: f64) -> (f64, f64) {
    let len = lane_len();
    let mut acc = 0.0;
    let mut best: Option<(f64, f64)> = None;
    for w in BOT.windows(2) {
        let ((ax, az), (bx, bz)) = (w[0], w[1]);
        let l = (bx - ax).hypot(bz - az);
        let u = (((x - ax) * (bx - ax) + (z - az) * (bz - az)) / (l * l)).clamp(0.0, 1.0);
        let (px, pz) = (ax + u * (bx - ax), az + u * (bz - az));
        let d = (x - px).hypot(z - pz);
        if best.is_none_or(|b| d < b.1) {
            best = Some(((acc + u * l) / len, d));
        }
        acc += l;
    }
    best.unwrap_or((0.0, f64::INFINITY))
}

/// Python's round(): halves to even.
fn round_even(x: f64) -> f64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 && r % 2.0 != 0.0 {
        r - x.signum()
    } else {
        r
    }
}

/// round(x, n) for the stored features
fn round_to(x: f64, n: i32) -> f64 {
    let k = 10f64.powi(n);
    round_even(x * k) / k
}

fn to_world(px: f64, py: f64) -> (f64, f64) {
    ((px - CAL.1) / CAL.0, (py - CAL.3) / CAL.2)
}

fn to_px(x: f64, z: f64) -> (f64, f64) {
    (CAL.0 * x + CAL.1, CAL.2 * z + CAL.3)
}

/// Connected components of a mask (4 or 8 neighbours): (area, x0, y0, w, h, cx, cy) each.
fn blobs(
    mask: &[bool],
    w: usize,
    h: usize,
    eight: bool,
) -> Vec<(usize, i64, i64, i64, i64, f64, f64)> {
    let mut seen = vec![false; w * h];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..w * h {
        if !mask[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut n, mut sx, mut sy) = (0usize, 0f64, 0f64);
        let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
        while let Some(i) = stack.pop() {
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            n += 1;
            sx += x as f64;
            sy += y as f64;
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    if (dx == 0 && dy == 0) || (!eight && dx != 0 && dy != 0) {
                        continue;
                    }
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let j = ny as usize * w + nx as usize;
                    if mask[j] && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        out.push((
            n,
            x0,
            y0,
            x1 - x0 + 1,
            y1 - y0 + 1,
            sx / n as f64,
            sy / n as f64,
        ));
    }
    out
}

fn bgr(img: &Image, x: usize, y: usize) -> (i32, i32, i32) {
    let p = img.px(x, y);
    (p[0] as i32, p[1] as i32, p[2] as i32)
}

/// Minion health bars on the 1440p screen: {ally, enemy} as (x, y, fill).
pub fn screen_bars(v: &Image) -> [Vec<(i64, i64, f64)>; 2] {
    let (w, h) = (v.w, v.h.min(1265));
    let mut out: [Vec<(i64, i64, f64)>; 2] = [Vec::new(), Vec::new()];
    let maxc = |x: usize, y: usize| {
        let p = v.px(x, y);
        p[0].max(p[1]).max(p[2]) as i32
    };
    for (si, out_side) in out.iter_mut().enumerate() {
        // 0 = ally (blue), 1 = enemy (red)
        let is = |x: usize, y: usize| {
            let (b, g, r) = bgr(v, x, y);
            if si == 1 {
                r > 120 && r - g > 50 && r - b > 40 && g < 130
            } else {
                b > 120 && b - r > 50 && g > 80 && b - g > 10 && b - g < 75
            }
        };
        let mut m = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                m[y * w + x] = is(x, y);
            }
        }
        for (a, x, y, bw, bh, _, _) in blobs(&m, w, h, false) {
            if !(2..=6).contains(&bh)
                || !(1..=90).contains(&bw)
                || (a as f64) < 0.6 * (bw * bh) as f64
            {
                continue;
            }
            if x < 4 || x + 100 >= w as i64 {
                continue;
            }
            if (x < 440 && y < 190) || (x + bw > 2000 && y > 680) || (x > 1950 && y < 110) {
                continue;
            }
            let ym = (y + bh / 2) as usize;
            let xu = x as usize;
            if m[ym * w + xu - 3] {
                continue;
            }
            let dark: Vec<bool> = (0..100).map(|k| maxc(xu + k, ym) < 85).collect();
            let col: Vec<bool> = (0..100).map(|k| m[ym * w + xu + k]).collect();
            let (mut cw, mut k, mut miss, mut seen_dark) = (0i64, 0usize, 0, false);
            while k < 100 {
                if col[k] && !seen_dark {
                    cw = k as i64 + 1;
                    miss = 0;
                } else if dark[k] {
                    seen_dark = seen_dark || k as i64 >= bw;
                    cw = k as i64 + 1;
                    miss = 0;
                } else if col[k] && seen_dark {
                    break;
                } else {
                    miss += 1;
                    if miss > 6 {
                        break;
                    }
                }
                k += 1;
            }
            let lim = cw.clamp(0, 72) as usize;
            let ok = (0..lim).filter(|&k| col[k] || dark[k]).count() as f64 / lim.max(1) as f64;
            if cw < 64 || bw > 80 || lim == 0 || ok < 0.9 {
                continue;
            }
            let cw = bw.max(cw.min(72));
            if bw < cw - 4 {
                let (y0, y1) = ((y - 1).max(0) as usize, (y + bh + 1).min(h as i64) as usize);
                let (x0, x1) = ((x + bw + 2) as usize, (x + cw - 1) as usize);
                let (mut n, mut d) = (0, 0);
                for yy in y0..y1 {
                    for xx in x0..x1 {
                        n += 1;
                        d += (maxc(xx, yy) < 85) as i32;
                    }
                }
                if n == 0 || (d as f64) / (n as f64) < 0.7 {
                    continue;
                }
            }
            if (bw as f64) / (cw as f64) < 0.1 {
                continue;
            }
            // the container's dark frame just above and below
            let frame_ok = |y0: i64, y1: i64| -> bool {
                let (y0, y1) = (y0.max(0) as usize, y1.min(h as i64).max(0) as usize);
                if y1 <= y0 {
                    return false;
                }
                let cols = (x..x + cw)
                    .filter(|&xx| (y0..y1).any(|yy| maxc(xx as usize, yy) < 90))
                    .count();
                cols as f64 / cw as f64 >= 0.75
            };
            if !frame_ok(y - 2, y) || !frame_ok(y + bh, y + bh + 2) {
                continue;
            }
            // a coloured bar 3-9 px above or below is a champion's HP / mana pair
            let coloured = |y0: i64, y1: i64| -> bool {
                let (y0, y1) = (y0.max(0) as usize, y1.min(h as i64).max(0) as usize);
                (y0..y1).any(|yy| {
                    let n = (x..x + cw)
                        .filter(|&xx| {
                            let p = v.px(xx as usize, yy);
                            let (mx, mn) = (
                                p[0].max(p[1]).max(p[2]) as i32,
                                p[0].min(p[1]).min(p[2]) as i32,
                            );
                            mx - mn > 70 && mx > 120
                        })
                        .count();
                    n as f64 / cw as f64 > 0.5
                })
            };
            if coloured(y - 9, y - 3) || coloured(y + bh + 3, y + bh + 9) {
                continue;
            }
            out_side.push((x, y, round_to(bw as f64 / cw as f64, 2)));
        }
    }
    out
}

/// The camera rectangle's centre on the minimap crop -> world (x, z).
pub fn camera(c: &Image) -> Option<(f64, f64)> {
    let (w, h) = (c.w, c.h);
    let white = |x: usize, y: usize| {
        let p = c.px(x, y);
        let (mn, mx) = (
            p[0].min(p[1]).min(p[2]) as i32,
            p[0].max(p[1]).max(p[2]) as i32,
        );
        mn > 190 && mx - mn < 40
    };
    let wm: Vec<bool> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| white(x, y))
        .collect();
    let rows: Vec<i64> = (0..h)
        .filter(|&y| wm[y * w..(y + 1) * w].iter().filter(|&&b| b).count() >= 50)
        .map(|y| y as i64)
        .collect();
    let mut top = rows
        .iter()
        .copied()
        .find(|&r| rows.iter().any(|&r2| (r2 - r - BOX_H).abs() <= 2));
    // near the map's edge the game clips the rectangle at the border (~22 / ~537 here): the edge
    // to trust is the one away from the border (coach-deaths' mm_cam.py found the old rule put the
    // camera 1000-4000 units off in dives at the edge)
    if top.is_none() {
        if let (Some(&f), Some(&l)) = (rows.first(), rows.last()) {
            if l >= MM_S - EDGE && f < l - 2 {
                top = Some(f);
            } else if f <= EDGE && l > f + 2 {
                top = Some(l - BOX_H);
            } else {
                // one edge line: the rectangle's sides run below it (its top) or above it (its
                // bottom); the clipped side is not drawn, so the extent says which edge it is
                let n = |y0: i64, y1: i64| -> usize {
                    (y0.max(0)..y1.min(h as i64))
                        .map(|y| {
                            wm[y as usize * w..(y as usize + 1) * w]
                                .iter()
                                .filter(|&&b| b)
                                .count()
                        })
                        .sum()
                };
                top = Some(if n(f + 3, f + 20) >= n(f - 19, f - 2) {
                    f
                } else {
                    f - BOX_H
                });
            }
        }
    }
    let top = top?;
    // the rows the rectangle shows (a clipped one is shorter): from its first to its last edge line
    let lo = rows
        .iter()
        .copied()
        .find(|&r| r >= top - 2)
        .unwrap_or(top)
        .max(0);
    let hi = rows
        .iter()
        .copied()
        .rev()
        .find(|&r| r <= top + BOX_H + 2)
        .unwrap_or(top + BOX_H)
        .min(h as i64 - 1);
    let (b0, b1) = (lo as usize, (hi + 1).max(lo + 1) as usize);
    let bh = (b1 - b0) as f64;
    let cols: Vec<i64> = (0..w)
        .filter(|&x| (b0..b1).filter(|&y| wm[y * w + x]).count() as f64 >= 0.7 * bh)
        .map(|x| x as i64)
        .collect();
    let mut left = cols
        .iter()
        .copied()
        .find(|&cc| cols.iter().any(|&c2| (c2 - cc - BOX_W).abs() <= 2));
    if left.is_none() {
        if let (Some(&f), Some(&l)) = (cols.first(), cols.last()) {
            left = Some(if l >= MM_S - EDGE && f < l - 2 {
                f
            } else if f <= EDGE && l > f + 2 {
                l - BOX_W
            } else {
                // one side line: the top / bottom edges run right of it (its left side) or left
                let n = |x0: i64, x1: i64| -> usize {
                    (x0.max(0)..x1.min(w as i64))
                        .map(|x| (b0..b1).filter(|&y| wm[y * w + x as usize]).count())
                        .sum()
                };
                if n(f + 3, f + 20) >= n(f - 19, f - 2) {
                    f
                } else {
                    f - BOX_W
                }
            });
        }
    }
    let left = left?;
    Some(to_world(
        left as f64 + BOX_W as f64 / 2.0,
        top as f64 + BOX_H as f64 / 2.0,
    ))
}

fn red_px(b: i32, g: i32, r: i32) -> bool {
    r > 150 && r - g > 80 && r - b > 60
}

fn blue_px(b: i32, g: i32, r: i32) -> bool {
    b > 160 && b - r > 70 && g > 90 && b - g > 20
}

/// One minimap dot: side (0 ally, 1 enemy), lane s, minions, crop centroid.
#[derive(Clone, Debug)]
struct Dot {
    side: usize,
    s: f64,
    k: i64,
    cx: f64,
    cy: f64,
}

fn dots(c: &Image, bg: &[u8]) -> Vec<Dot> {
    let (w, h) = (c.w, c.h);
    let mut masks = [vec![false; w * h], vec![false; w * h]];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let p = c.px(x, y);
            let moved: i32 = (0..3)
                .map(|ch| (p[ch] as i32 - bg[i * 3 + ch] as i32).abs())
                .sum();
            if moved <= 90 {
                continue;
            }
            let (b, g, r) = (p[0] as i32, p[1] as i32, p[2] as i32);
            masks[0][i] = blue_px(b, g, r);
            masks[1][i] = red_px(b, g, r);
        }
    }
    let mut out = Vec::new();
    for (side, m) in masks.iter().enumerate() {
        for (a, _x, _y, bw, bh, cx, cy) in blobs(m, w, h, true) {
            if !(14..=400).contains(&a)
                || bw > 30
                || bh > 30
                || (a as f64) / ((bw * bh) as f64) < 0.45
            {
                continue;
            }
            let (wx, wz) = to_world(cx, cy);
            let (s, perp) = project(wx, wz);
            if perp > 1300.0 {
                continue;
            }
            let k = (round_even(a as f64 / DOT_AREA) as i64).max(1);
            out.push(Dot { side, s, k, cx, cy });
        }
    }
    out
}

/// Which team the minimap says we are: Some(true) blue, from the colour of the base corners.
pub fn side_vote(c: &Image) -> i64 {
    let mut score = 0i64;
    for y in 0..c.h {
        for x in 0..c.w {
            let bl = x < 180 && y >= 380;
            let tr = x >= 380 && y < 180;
            if !bl && !tr {
                continue;
            }
            let p = c.px(x, y);
            let (b, g, r) = (p[0] as i32, p[1] as i32, p[2] as i32);
            let (blue, red) = (blue_px(b, g, r), red_px(b, g, r));
            score += match (bl, blue, red) {
                (true, true, _) => 1,
                (true, _, true) => -1,
                (false, true, _) => -1,
                (false, _, true) => 1,
                _ => 0,
            };
        }
    }
    score
}

fn front(pts: &[(f64, i64)], ally: bool) -> Option<f64> {
    let mut flat: Vec<f64> = pts
        .iter()
        .flat_map(|&(p, k)| std::iter::repeat_n(p, k.max(0) as usize))
        .collect();
    if flat.is_empty() {
        return None;
    }
    flat.sort_by(|a, b| a.total_cmp(b));
    if ally {
        flat.reverse();
    }
    Some(if flat.len() > 1 { flat[1] } else { flat[0] })
}

/// (state index, ally front, enemy front, minions near each front)
fn vstate(
    a: &[(f64, i64)],
    e: &[(f64, i64)],
    ot: f64,
    et: f64,
) -> (usize, Option<f64>, Option<f64>, i64, i64) {
    let len = lane_len();
    let (af, ef) = (front(a, true), front(e, false));
    let tr = CRASH_TOL / len;
    let na: i64 = a
        .iter()
        .filter(|(p, _)| af.is_some_and(|f| *p >= f - 1500.0 / len))
        .map(|x| x.1)
        .sum();
    let ne: i64 = e
        .iter()
        .filter(|(p, _)| ef.is_some_and(|f| *p <= f + 1500.0 / len))
        .map(|x| x.1)
        .sum();
    let st = if af.is_some_and(|f| f >= et - tr && ef.is_none_or(|g| g >= f - 300.0 / len)) {
        0
    } else if ef.is_some_and(|g| g <= ot + tr && af.is_none_or(|f| f <= g + 300.0 / len)) {
        1
    } else if af.is_none() || ef.is_none() || ef.unwrap_or(0.0) - af.unwrap_or(0.0) > 1500.0 / len {
        5
    } else if na - ne >= 3 {
        2
    } else if ne - na >= 3 {
        3
    } else {
        4
    };
    (st, af, ef, na, ne)
}

pub const NB: usize = 28;
pub const I_AF: usize = 34;
pub const I_STATE: usize = 42;
const TREND: [usize; 6] = [34, 35, 36, 37, 38, 41];

/// np.histogram over linspace(0.08, 0.92, 15)
fn hist(pts: &[(f64, i64)]) -> [i64; 14] {
    let step = (0.92 - 0.08) / 14.0;
    let edge = |i: usize| {
        if i == 14 {
            0.92
        } else {
            0.08 + i as f64 * step
        }
    };
    let mut h = [0i64; 14];
    for &(p, k) in pts {
        for i in 0..14 {
            let last = i == 13;
            if p >= edge(i) && (p < edge(i + 1) || (last && p <= edge(14))) {
                h[i] += k;
                break;
            }
        }
    }
    h
}

/// live_waves.features: the model's input at second t from the rows at t and before.
pub fn features(base: &BTreeMap<i64, Vec<f64>>, t: i64) -> Option<Vec<f64>> {
    let b = base.get(&t)?;
    let g = |dt: i64| base.get(&(t + dt)).unwrap_or(b);
    let mut x: Vec<f64> = b.clone();
    x.extend(g(-2));
    x.extend(g(-4));
    for &i in &TREND {
        let (a_, c_) = (g(-10)[i], b[i]);
        x.push(if a_ != -1.0 && c_ != -1.0 {
            c_ - a_
        } else {
            0.0
        });
        x.push(g(-5)[i]);
        x.push(g(-10)[i]);
    }
    let wmean = |i: usize, lo: i64, hi: i64| -> f64 {
        let v: Vec<f64> = (t + lo..=t + hi)
            .filter_map(|u| base.get(&u))
            .map(|r| r[i])
            .filter(|&v| v != -1.0)
            .collect();
        if v.is_empty() {
            -1.0
        } else {
            v.iter().sum::<f64>() / v.len() as f64
        }
    };
    for &i in &TREND {
        let (m0, m1) = (wmean(i, -30, -16), wmean(i, -15, 0));
        x.push(m0);
        x.push(m1);
        x.push(if m0 != -1.0 && m1 != -1.0 {
            m1 - m0
        } else {
            0.0
        });
    }
    for (lo, hi) in [(-30i64, -16i64), (-15, 0)] {
        let d: Vec<f64> = (t + lo..=t + hi)
            .filter_map(|u| base.get(&u))
            .map(|r| r[..14].iter().sum::<f64>() - r[14..NB].iter().sum::<f64>())
            .collect();
        x.push(if d.is_empty() {
            0.0
        } else {
            d.iter().sum::<f64>() / d.len() as f64
        });
    }
    x.push((t % 30) as f64);
    x.push(t as f64 / 60.0);
    Some(x)
}

#[derive(Deserialize)]
struct Tree {
    f: Vec<i64>,
    thr: Vec<f64>,
    l: Vec<usize>,
    r: Vec<usize>,
    leaf: Vec<u8>,
    v: Vec<f64>,
    miss_left: Vec<u8>,
}

#[derive(Deserialize)]
struct TestRows {
    x: Vec<Vec<f64>>,
    p: Vec<Vec<f64>>,
}

/// The exported trees: per boosting iteration one tree per state, softmax over the sums.
#[derive(Deserialize)]
pub struct WaveModel {
    pub classes: Vec<String>,
    pub n_features: usize,
    baseline: Vec<f64>,
    iterations: Vec<Vec<Tree>>,
    test: TestRows,
}

impl WaveModel {
    pub fn load(path: &Path) -> Result<Self> {
        let s =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let m: Self =
            serde_json::from_str(&s).with_context(|| format!("parsing {}", path.display()))?;
        anyhow::ensure!(m.classes.len() == STATES.len(), "wave model classes");
        Ok(m)
    }

    pub fn proba(&self, x: &[f64]) -> Vec<f64> {
        let mut raw = self.baseline.clone();
        for it in &self.iterations {
            for (c, tr) in it.iter().enumerate() {
                let mut i = 0;
                while tr.leaf[i] == 0 {
                    let v = x[tr.f[i] as usize];
                    let left = if v.is_nan() {
                        tr.miss_left[i] == 1
                    } else {
                        v <= tr.thr[i]
                    };
                    i = if left { tr.l[i] } else { tr.r[i] };
                }
                raw[c] += tr.v[i];
            }
        }
        let m = raw.iter().cloned().fold(f64::MIN, f64::max);
        let e: Vec<f64> = raw.iter().map(|r| (r - m).exp()).collect();
        let s: f64 = e.iter().sum();
        e.iter().map(|v| v / s).collect()
    }

    /// The largest difference from the exporter's own probabilities on its test rows.
    pub fn self_test(&self) -> f64 {
        self.test
            .x
            .iter()
            .zip(&self.test.p)
            .flat_map(|(x, p)| {
                self.proba(x)
                    .into_iter()
                    .zip(p.clone())
                    .map(|(a, b)| (a - b).abs())
            })
            .fold(0.0, f64::max)
    }
}

/// One drawn span (overlay format: waves layer).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct WaveSpan {
    pub id: i64,
    pub t0: f64,
    pub t1: f64,
    pub text: String,
    pub color: String,
}

fn text_of(st: usize, na: i64, ne: i64) -> (String, &'static str) {
    let (t, c) = match st {
        0 => ("Your wave crashing into their tower", "#30a46c"),
        1 => ("Enemy wave crashing into your tower", "#e5484d"),
        2 => ("Your wave pushing", "#30a46c"),
        3 => ("Enemy wave pushing to you", "#e5484d"),
        _ => ("Waves fighting", "#c0c0c0"),
    };
    (format!("{t} ({na} v {ne})"), c)
}

/// The newest smoothed wave state: (game second, index in STATES), for other layers (the lane badge).
pub type WaveNow = std::sync::Arc<std::sync::Mutex<Option<(i64, usize)>>>;

/// The live wave reader for one session.
pub struct WaveLive {
    model: std::sync::Arc<WaveModel>,
    /// recording second of game time 0
    game_start: f64,
    blue: Option<bool>,
    side_score: i64,
    keep: VecDeque<(f64, Image)>,
    bg: Option<Vec<u8>>,
    bg_t: f64,
    hist: VecDeque<HashSet<(usize, i64, i64)>>,
    cells: HashMap<(usize, i64, i64), usize>,
    pub base: BTreeMap<i64, Vec<f64>>,
    counts: BTreeMap<i64, (i64, i64)>,
    probs: BTreeMap<i64, Vec<f64>>,
    spans: Vec<WaveSpan>,
    open: Option<(usize, i64)>,
    next_id: i64,
    dirty: Vec<i64>,
    now: WaveNow,
}

impl WaveLive {
    pub fn new(model: std::sync::Arc<WaveModel>, game_start: f64) -> Self {
        Self {
            model,
            game_start,
            blue: None,
            side_score: 0,
            keep: VecDeque::new(),
            bg: None,
            bg_t: -1e9,
            hist: VecDeque::new(),
            cells: HashMap::new(),
            base: BTreeMap::new(),
            counts: BTreeMap::new(),
            probs: BTreeMap::new(),
            spans: Vec::new(),
            open: None,
            next_id: 1,
            dirty: Vec::new(),
            now: WaveNow::default(),
        }
    }

    /// The handle other layers read the newest state from.
    pub fn now(&self) -> WaveNow {
        self.now.clone()
    }

    /// For tests and the trainer's check: a known side.
    pub fn with_side(mut self, blue: bool) -> Self {
        self.blue = Some(blue);
        self
    }

    /// Our side once the minimap has shown it: Some(true) blue.
    pub fn side(&self) -> Option<bool> {
        self.blue
    }

    fn ax(&self, s: f64) -> f64 {
        if self.blue == Some(false) {
            1.0 - s
        } else {
            s
        }
    }

    fn towers(&self) -> (f64, f64) {
        let (own, en) = if self.blue == Some(false) {
            (RED_OUTER, BLUE_OUTER)
        } else {
            (BLUE_OUTER, RED_OUTER)
        };
        (
            self.ax(project(own.0, own.1).0),
            self.ax(project(en.0, en.1).0),
        )
    }

    /// One sample at game second t: the 560x560 minimap crop and the 2560x1265 screen (both 1440p).
    /// Returns the game second whose base row it made, if any.
    pub fn feed_game(&mut self, t: f64, crop: &Image, play: Option<&Image>) -> Option<i64> {
        if self.blue.is_none() {
            self.side_score += side_vote(crop);
            if self.side_score.abs() >= SIDE_MARGIN {
                self.blue = Some(self.side_score > 0);
            }
        }
        if self
            .keep
            .back()
            .is_none_or(|(t0, _)| t - t0 >= BG_EVERY_S - 1e-6)
        {
            self.keep.push_back((t, crop.clone()));
            while self.keep.front().is_some_and(|(t0, _)| t - t0 > BG_KEEP_S) {
                self.keep.pop_front();
            }
        }
        if self.keep.len() >= BG_MIN && t - self.bg_t >= BG_REFRESH_S {
            let n = crop.w * crop.h * 3;
            let mut bg = vec![0u8; n];
            let mut vals = Vec::with_capacity(self.keep.len());
            for (i, px) in bg.iter_mut().enumerate() {
                vals.clear();
                vals.extend(self.keep.iter().map(|(_, c)| c.data[i]));
                *px = median_u8(&mut vals) as u8;
            }
            self.bg = Some(bg);
            self.bg_t = t;
        }
        let ds = dots(crop, self.bg.as_ref()?);
        let cell = |d: &Dot| {
            (
                d.side,
                round_even(d.cx / 2.0) as i64,
                round_even(d.cy / 2.0) as i64,
            )
        };
        let cells: HashSet<(usize, i64, i64)> = ds.iter().map(cell).collect();
        let nh = self.hist.len();
        let is_static = |k: &(usize, i64, i64)| {
            nh >= STATIC_MIN && (*self.cells.get(k).unwrap_or(&0) as f64) > STATIC_SHARE * nh as f64
        };
        let stat: HashSet<(usize, i64, i64)> =
            cells.iter().filter(|k| is_static(k)).copied().collect();
        for k in &cells {
            *self.cells.entry(*k).or_default() += 1;
        }
        self.hist.push_back(cells);
        if self.hist.len() > STATIC_N {
            if let Some(old) = self.hist.pop_front() {
                for k in old {
                    if let Some(c) = self.cells.get_mut(&k) {
                        *c -= 1;
                    }
                }
            }
        }
        let sec = t.floor() as i64;
        if self.base.contains_key(&sec) || self.blue.is_none() {
            return None;
        }
        let cam = camera(crop);
        let cpx = cam.map(|(x, z)| to_px(x, z));
        let mut pts: [Vec<(f64, i64)>; 2] = [Vec::new(), Vec::new()];
        for d in &ds {
            if stat.contains(&cell(d)) {
                continue;
            }
            if cpx.is_some_and(|(px, py)| (d.cx - px).abs() < 69.0 && (d.cy - py).abs() < 38.0) {
                continue;
            }
            let p = self.ax(d.s);
            if 0.08 < p && p < 0.92 {
                pts[d.side].push((p, d.k));
            }
        }
        let bars = play.map(screen_bars).unwrap_or_default();
        if let Some((cx, cz)) = cam {
            let (ux, uz) = (BOX_W as f64 * 29.13 / 2560.0, BOX_H as f64 * 29.13 / 1440.0);
            for side in 0..2 {
                for &(bx, by, _) in &bars[side] {
                    let (s, perp) = project(
                        cx + (bx as f64 + 35.0 - 1280.0) * ux,
                        cz - (by as f64 + 60.0 - 720.0) * uz,
                    );
                    let p = self.ax(s);
                    if perp < 1300.0 && 0.08 < p && p < 0.92 {
                        pts[side].push((p, 1));
                    }
                }
            }
        }
        for v in pts.iter_mut() {
            v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        }
        let (ot, et) = self.towers();
        let (st, af, ef, na, ne) = vstate(&pts[0], &pts[1], ot, et);
        let len = lane_len();
        let fill = |s: usize| {
            if bars[s].is_empty() {
                -1.0
            } else {
                round_to(
                    bars[s].iter().map(|b| b.2).sum::<f64>() / bars[s].len() as f64,
                    3,
                )
            }
        };
        let mut f: Vec<f64> = hist(&pts[0])
            .iter()
            .chain(hist(&pts[1]).iter())
            .map(|&v| v as f64)
            .collect();
        f.extend([bars[0].len() as f64, bars[1].len() as f64, fill(0), fill(1)]);
        let cs = cam.map(|(x, z)| project(x, z));
        f.push(cs.map_or(-1.0, |(s, _)| round_to(self.ax(s), 5)));
        f.push(cs.map_or(-1.0, |(_, p)| round_to(p.min(5000.0), 1)));
        f.push(af.map_or(-1.0, |v| round_to(v, 5)));
        f.push(ef.map_or(-1.0, |v| round_to(v, 5)));
        f.extend([na as f64, ne as f64, (na - ne) as f64]);
        f.push(af.map_or(-1.0, |v| round_to((et - v) * len, 1)));
        f.push(ef.map_or(-1.0, |v| round_to((v - ot) * len, 1)));
        f.push(match (af, ef) {
            (Some(a), Some(e)) => round_to((e - a) * len, 1),
            _ => -1.0,
        });
        f.push(st as f64);
        self.base.insert(sec, f);
        self.counts.insert(sec, (na, ne));
        Some(sec)
    }

    /// A sample at recording second t; the state of each new second goes into the spans.
    pub fn feed(&mut self, t_rec: f64, crop: &Image, play: Option<&Image>) {
        let t = t_rec - self.game_start;
        let Some(sec) = self.feed_game(t, crop, play) else {
            return;
        };
        let Some(x) = features(&self.base, sec) else {
            return;
        };
        if x.len() != self.model.n_features {
            return;
        }
        self.probs.insert(sec, self.model.proba(&x));
        let mut p = vec![0.0; STATES.len()];
        for q in self.probs.range(sec - SMOOTH_S + 1..=sec).map(|(_, q)| q) {
            p.iter_mut().zip(q).for_each(|(a, b)| *a += b);
        }
        let st = (0..p.len()).fold(0, |b, i| if p[i] > p[b] { i } else { b });
        *self.now.lock().unwrap_or_else(|e| e.into_inner()) = Some((sec, st));
        let (na, ne) = self.counts.get(&sec).copied().unwrap_or((0, 0));
        let at = |s: i64| s as f64 + self.game_start;
        match self.open {
            Some((cur, last)) if cur == st && sec - last <= 2 => {
                if let Some(sp) = self.spans.last_mut() {
                    sp.t1 = at(sec + 1);
                    self.dirty.push(sp.id);
                }
                self.open = Some((st, sec));
            }
            _ if st == 5 => self.open = None,
            _ => {
                let (text, color) = text_of(st, na, ne);
                let id = self.next_id;
                self.next_id += 1;
                self.spans.push(WaveSpan {
                    id,
                    t0: at(sec),
                    t1: at(sec + 1),
                    text,
                    color: color.into(),
                });
                self.dirty.push(id);
                self.open = Some((st, sec));
            }
        }
        // keep what features look back on (30 s) and a little more
        while self
            .base
            .first_key_value()
            .is_some_and(|(k, _)| *k < sec - 40)
        {
            self.base.pop_first();
            self.counts.pop_first();
        }
        while self
            .probs
            .first_key_value()
            .is_some_and(|(k, _)| *k < sec - 40)
        {
            self.probs.pop_first();
        }
    }

    pub fn dirty(&self) -> bool {
        !self.dirty.is_empty()
    }

    /// The spans made or extended since the last call.
    pub fn flush(&mut self) -> Vec<WaveSpan> {
        let ids: HashSet<i64> = self.dirty.drain(..).collect();
        let out = self
            .spans
            .iter()
            .filter(|s| ids.contains(&s.id))
            .cloned()
            .collect();
        if self.spans.len() > 2 {
            let keep_from = self.spans.len() - 2;
            self.spans.drain(..keep_from);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_follows_the_bot_lane() {
        let (s0, p0) = project(1550.0, 1660.0);
        assert!(s0.abs() < 1e-9 && p0 < 1e-9);
        let (s1, _) = project(13150.0, 13100.0);
        assert!((s1 - 1.0).abs() < 1e-9);
        let (s, p) = project(10504.0, 1529.0);
        assert!(
            (0.3..0.5).contains(&s) && (p - 500.0).abs() < 60.0,
            "{s} {p}"
        );
    }

    #[test]
    fn rounding_is_pythons() {
        assert_eq!(round_even(2.5), 2.0);
        assert_eq!(round_even(1.5), 2.0);
        assert_eq!(round_even(-2.5), -2.0);
        assert_eq!(round_even(2.4), 2.0);
        assert_eq!(round_to(0.125, 2), 0.12);
    }

    #[test]
    fn fronts_counts_and_states() {
        let len = lane_len();
        let (ot, et) = (0.3, 0.7);
        // waves meeting in the middle, 3 more of ours: our push
        let a = vec![(0.48, 2), (0.5, 4)];
        let e = vec![(0.52, 1), (0.53, 2)];
        let (st, af, ef, na, ne) = vstate(&a, &e, ot, et);
        assert_eq!((STATES[st], na, ne), ("push_ally", 6, 3));
        assert_eq!(af, Some(0.5));
        assert_eq!(ef, Some(0.53)); // the 2nd most advanced of 0.52, 0.53, 0.53
                                    // our front at their tower and nothing of theirs ahead: crashing
        let a = vec![(0.69, 3)];
        assert_eq!(STATES[vstate(&a, &[], ot, et).0], "crash_enemy");
        // only one side seen and away from towers: walking
        assert_eq!(STATES[vstate(&[(0.5, 3)], &[], ot, et).0], "walking");
        let far = 0.5 + 1600.0 / len;
        assert_eq!(
            STATES[vstate(&[(0.5, 3)], &[(far, 3)], ot, et).0],
            "walking"
        );
    }

    #[test]
    fn histogram_matches_numpy_edges() {
        let h = hist(&[(0.08, 1), (0.14, 2), (0.919, 3)]);
        assert_eq!(h[0], 1);
        assert_eq!(h[1], 2);
        assert_eq!(h[13], 3);
    }

    #[test]
    fn a_minimap_dot_away_from_the_background_is_found_and_sized() {
        let mut c = Image::filled(560, 560, 3, 40);
        let bg = c.data.clone();
        // a red blob of 9x9 = 81 px (2 minions) on the bot lane at world (10000, 1100)
        let (px, py) = to_px(10000.0, 1100.0);
        for y in (py as usize - 4)..=(py as usize + 4) {
            for x in (px as usize - 4)..=(px as usize + 4) {
                let i = (y * 560 + x) * 3;
                c.data[i..i + 3].copy_from_slice(&[30, 30, 230]);
            }
        }
        let d = dots(&c, &bg);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].side, d[0].k), (1, 2));
        // on the background itself: nothing
        assert!(dots(&c, &c.data).is_empty());
    }

    #[test]
    fn a_minion_bar_is_read_and_a_champion_pair_is_not() {
        let mut v = Image::filled(2560, 1265, 3, 120);
        let bar = |v: &mut Image, x0: usize, y0: usize, fill: usize, col: [u8; 3]| {
            for y in y0 - 2..y0 + 6 {
                for x in x0..x0 + 72 {
                    let i = (y * 2560 + x) * 3;
                    v.data[i..i + 3].copy_from_slice(&[10, 10, 10]);
                }
            }
            for y in y0..y0 + 4 {
                for x in x0..x0 + fill {
                    let i = (y * 2560 + x) * 3;
                    v.data[i..i + 3].copy_from_slice(&col);
                }
            }
        };
        bar(&mut v, 1000, 600, 50, [60, 60, 200]);
        let b = screen_bars(&v);
        assert_eq!(b[1].len(), 1, "{b:?}");
        assert_eq!(b[0].len(), 0);
        // a second coloured bar 6 px under it: a champion's HP + mana
        bar(&mut v, 1000, 610, 70, [200, 150, 60]);
        let b = screen_bars(&v);
        assert!(b[1].is_empty(), "{b:?}");
    }

    fn rect(c: &mut Image, x0: usize, y0: usize, x1: usize, y1: usize) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                if y == y0 || y == y1 || x == x0 || x == x1 {
                    let i = (y * 560 + x) * 3;
                    c.data[i..i + 3].copy_from_slice(&[255, 255, 255]);
                }
            }
        }
    }

    #[test]
    fn a_camera_box_clipped_at_the_map_edge_keeps_its_real_edges() {
        let centre = |left: f64, top: f64| to_world(left + 69.0, top + 38.0);
        // whole box
        let mut c = Image::filled(560, 560, 3, 40);
        rect(&mut c, 300, 200, 438, 276);
        let (x, z) = camera(&c).unwrap();
        let (ex, ez) = centre(300.0, 200.0);
        assert!((x - ex).abs() < 1.0 && (z - ez).abs() < 1.0);
        // clipped at the right and the bottom (the blue bot turret's corner): the border lines at
        // 537 are not the far edges
        let mut c = Image::filled(560, 560, 3, 40);
        rect(&mut c, 450, 480, 537, 537);
        let (x, z) = camera(&c).unwrap();
        let (ex, ez) = centre(450.0, 480.0);
        assert!(
            (x - ex).abs() < 1.0 && (z - ez).abs() < 1.0,
            "{x} {z} vs {ex} {ez}"
        );
        // clipped on the right with the clipped side not drawn, the left side past 560 - 138:
        // the top and bottom edges run right of it, so it is the left side
        let mut c = Image::filled(560, 560, 3, 40);
        rect(&mut c, 430, 345, 537, 421);
        for y in 345..=421 {
            let i = (y * 560 + 537) * 3;
            c.data[i..i + 3].copy_from_slice(&[40, 40, 40]);
        }
        let (x, _) = camera(&c).unwrap();
        assert!((x - centre(430.0, 345.0).0).abs() < 1.0, "{x}");
        // clipped at the top: the bottom edge is real
        let mut c = Image::filled(560, 560, 3, 40);
        rect(&mut c, 300, 22, 438, 60);
        let (_, z) = camera(&c).unwrap();
        assert!((z - centre(300.0, 60.0 - 76.0).1).abs() < 1.0);
    }

    #[test]
    fn the_base_colours_say_our_side() {
        let mut c = Image::filled(560, 560, 3, 40);
        for y in 400..500 {
            for x in 20..120 {
                let i = (y * 560 + x) * 3;
                c.data[i..i + 3].copy_from_slice(&[230, 140, 40]);
            }
        }
        assert!(side_vote(&c) > 0);
    }
}
