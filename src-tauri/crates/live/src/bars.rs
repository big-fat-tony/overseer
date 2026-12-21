//! Champion health bars, found by their shape: a fill 10-13 px tall (at 1440p) with the bar's dark
//! frame above it and the dark level box to its left. Each champion has exactly one, so the bars
//! settle three things the detector can't:
//! - duplicates: two boxes on one bar are one champion;
//! - the team, from the fill colour, without guessing when the bar is off screen;
//! - which champion is ours, in either palette: the player's own bar is yellow in colorblind mode
//!   and green by default (allies blue and enemies red in both). A video uses one of the two, so
//!   once one has been seen clearly the other stops counting.

use super::hb::Team;
use super::image::Image;
use super::yolo::iou;

type Range = ([u8; 3], [u8; 3]);

/// The fill colours (OpenCV HSV) a champion bar can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// our bar in colorblind mode
    Yellow,
    /// our bar in the default palette
    Green,
    Blue,
    Red,
}

const FILLS: [(Fill, &[Range]); 4] = [
    (Fill::Yellow, &[([18, 110, 150], [34, 255, 255])]),
    (Fill::Green, &[([40, 110, 130], [85, 255, 255])]),
    (Fill::Blue, &[([96, 110, 130], [112, 255, 255])]),
    (
        Fill::Red,
        &[
            ([0, 120, 110], [7, 255, 255]),
            ([172, 120, 110], [180, 255, 255]),
        ],
    ),
];

/// A champion health bar in frame px: where its fill starts (the left edge stays put as health
/// drops) and its top row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub fill: Fill,
    pub x: f32,
    pub y: f32,
    /// the centre of the whole bar (level box included), which sits over the champion
    pub cx: f32,
    /// the health fraction: the fill's width over the full bar's (126 px at 1440p, hb.py)
    pub hp: f32,
    /// the mana fraction: the blue part of the resource strip under the fill; None without a blue
    /// strip (energy, fury, no resource) or when the strip is out of the crop
    pub mp: Option<f32>,
}

/// Which colour our own bar has in this video, learnt from the bars seen so far.
#[derive(Clone, Debug, Default)]
pub struct Palette {
    yellow: u32,
    green: u32,
}

/// Bars seen before the palette counts as known.
const PALETTE_AFTER: u32 = 30;

impl Palette {
    pub fn see(&mut self, bars: &[Bar]) {
        for b in bars {
            match b.fill {
                Fill::Yellow => self.yellow += 1,
                Fill::Green => self.green += 1,
                _ => {}
            }
        }
    }

    /// the fill our own bar has, once one of the two has clearly won
    pub fn own(&self) -> Option<Fill> {
        let (y, g) = (self.yellow, self.green);
        if y >= PALETTE_AFTER && y >= 4 * g {
            Some(Fill::Yellow)
        } else if g >= PALETTE_AFTER && g >= 4 * y {
            Some(Fill::Green)
        } else {
            None
        }
    }

    pub fn team(&self, f: Fill) -> Team {
        match (f, self.own()) {
            (Fill::Blue, _) => Team::Ally,
            (Fill::Red, _) => Team::Enemy,
            (f, Some(own)) if f != own => Team::Ally,
            _ => Team::Me,
        }
    }
}

fn inside(p: &[u8], ranges: &[Range]) -> bool {
    ranges
        .iter()
        .any(|(lo, hi)| (0..3).all(|k| p[k] >= lo[k] && p[k] <= hi[k]))
}

/// A connected patch of one fill colour in a crop.
#[derive(Clone, Copy, Debug)]
struct Patch {
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    area: usize,
    last: usize,
}

/// The bars in the crop `hsv` (top-left at `ox`, `oy` in the frame; `v` is its value channel).
fn bars_in(hsv: &Image, ox: i64, oy: i64, s: f32) -> Vec<Bar> {
    let (w, h) = (hsv.w, hsv.h);
    let px = |x: usize, y: usize| &hsv.data[(y * w + x) * 3..(y * w + x) * 3 + 3];
    let val = |x: usize, y: usize| hsv.data[(y * w + x) * 3 + 2] as u32;
    let mut out = Vec::new();
    let (hmin, hmax) = ((8.0 * s).round() as usize, (16.0 * s).round() as usize);
    let gap = (4.0 * s).round().max(1.0) as usize;
    for (fill, ranges) in FILLS {
        let mut done: Vec<Patch> = Vec::new();
        let mut open: Vec<Patch> = Vec::new();
        for y in 0..h {
            // runs in this row, gaps up to `gap` px bridged (the bar's tick marks)
            let mut runs: Vec<(usize, usize, usize)> = Vec::new();
            let mut x = 0;
            while x < w {
                if !inside(px(x, y), ranges) {
                    x += 1;
                    continue;
                }
                let (start, mut end, mut n) = (x, x + 1, 1);
                let mut k = x + 1;
                while k < w && k <= end + gap {
                    if inside(px(k, y), ranges) {
                        end = k + 1;
                        n += 1;
                    }
                    k += 1;
                }
                if end - start >= 3 {
                    runs.push((start, end, n));
                }
                x = end + gap + 1;
            }
            for (a, b, n) in runs {
                match open
                    .iter_mut()
                    .find(|p| p.last + 1 == y && a < p.x1 && b > p.x0)
                {
                    Some(p) => {
                        p.x0 = p.x0.min(a);
                        p.x1 = p.x1.max(b);
                        p.y1 = y + 1;
                        p.area += n;
                        p.last = y;
                    }
                    None => open.push(Patch {
                        x0: a,
                        x1: b,
                        y0: y,
                        y1: y + 1,
                        area: n,
                        last: y,
                    }),
                }
            }
            let (keep, ended): (Vec<Patch>, Vec<Patch>) =
                open.into_iter().partition(|p| p.last + 1 >= y);
            open = keep;
            done.extend(ended);
        }
        done.extend(open);
        let lvl_w = (22.0 * s).round() as usize;
        for p in done {
            let (pw, ph) = (p.x1 - p.x0, p.y1 - p.y0);
            if ph < hmin || ph > hmax || (p.area as f32) < 0.6 * (pw * ph) as f32 {
                continue;
            }
            // the bar's dark frame just above the fill
            let lvl_x = (28.0 * s).round() as usize;
            if p.y0 < 3 || p.x0 < lvl_x {
                continue;
            }
            let above: u32 = (p.x0..p.x1)
                .map(|x| val(x, p.y0 - 3) + val(x, p.y0 - 2))
                .sum::<u32>()
                / (2 * pw) as u32;
            // the level box to the left: dark, with a light number in it
            let mut lv: Vec<u32> = (p.y0..p.y1)
                .flat_map(|y| (p.x0 - lvl_x..p.x0 - lvl_x + lvl_w).map(move |x| (x, y)))
                .map(|(x, y)| val(x, y))
                .collect();
            lv.sort_unstable();
            let median = lv[lv.len() / 2];
            if above >= 90 || median >= 90 {
                continue;
            }
            let x = (ox + p.x0 as i64) as f32;
            out.push(Bar {
                fill,
                x,
                y: (oy + p.y0 as i64) as f32,
                cx: x + 49.0 * s,
                hp: (pw as f32 / (126.0 * s)).min(1.0),
                mp: mana(hsv, p.x0, p.y0, s),
            });
        }
    }
    out
}

/// The resource strip under a fill whose top-left is (x0, y0) in the crop: the fraction of its
/// 126 px (1440p) that is mana blue, read on its rows 16-18 px below the fill top (coach
/// video_spacing.py's mana_fill: a column counts when most of its rows are blue).
fn mana(hsv: &Image, x0: usize, y0: usize, s: f32) -> Option<f32> {
    let (ya, yb) = (
        y0 + (16.0 * s).round() as usize,
        y0 + (19.0 * s).round() as usize,
    );
    let n = (126.0 * s).round() as usize;
    if yb > hsv.h || x0 + n > hsv.w || yb <= ya {
        return None;
    }
    let blue = |x: usize| {
        let k = (ya..yb)
            .filter(|&y| {
                let p = &hsv.data[(y * hsv.w + x) * 3..(y * hsv.w + x) * 3 + 3];
                (95..=112).contains(&p[0]) && p[1] >= 120 && p[2] >= 150
            })
            .count();
        2 * k > yb - ya
    };
    let cols: Vec<bool> = (x0..x0 + n).map(blue).collect();
    let last = cols.iter().rposition(|&b| b)?;
    if !cols[..3].iter().any(|&b| b) {
        return Some(0.0);
    }
    Some((last + 1) as f32 / n as f32)
}

/// The bars over the champion boxes `boxes` (frame px, x0 y0 x1 y1) in `frame`.
pub fn find(frame: &Image, boxes: &[[f32; 4]]) -> Vec<Bar> {
    let s = frame.h as f32 / 1440.0;
    let mut out: Vec<Bar> = Vec::new();
    for b in boxes {
        let (x0, y0) = ((b[0] - 60.0 * s) as i64, (b[1] - 50.0 * s) as i64);
        let (x1, y1) = ((b[2] + 60.0 * s) as i64, (b[1] + 35.0 * s) as i64);
        let crop = frame.crop(x0, y0, x1, y1);
        if crop.is_empty() {
            continue;
        }
        let (ox, oy) = (x0.max(0), y0.max(0));
        for bar in bars_in(&crop.hsv(), ox, oy, s) {
            let same = |o: &Bar| {
                o.fill == bar.fill && (o.x - bar.x).abs() <= 3.0 && (o.y - bar.y).abs() <= 3.0
            };
            if !out.iter().any(same) {
                out.push(bar);
            }
        }
    }
    out
}

/// For each box, the index of its bar: nearest centres first, one box per bar. A bar sits 0-45 px
/// (1440p) above the box top or up to 25 px inside it, centred over the champion.
pub fn assign(boxes: &[[f32; 4]], bars: &[Bar], frame_h: usize) -> Vec<Option<usize>> {
    let s = frame_h as f32 / 1440.0;
    let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
    for (i, b) in boxes.iter().enumerate() {
        let cx = (b[0] + b[2]) / 2.0;
        for (j, bar) in bars.iter().enumerate() {
            let d = (cx - bar.cx).abs();
            if d <= 20.0 * s && bar.y >= b[1] - 45.0 * s && bar.y <= b[1] + 25.0 * s {
                pairs.push((d, i, j));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut of_box = vec![None; boxes.len()];
    let mut taken = vec![false; bars.len()];
    for (_, i, j) in pairs {
        if of_box[i].is_none() && !taken[j] {
            of_box[i] = Some(j);
            taken[j] = true;
        }
    }
    of_box
}

/// Which of `boxes` to keep: every box that got a bar, and a box without one only when it doesn't
/// overlap a kept box much (a second box on a champion that already has its bar).
pub fn keep(boxes: &[[f32; 4]], of_box: &[Option<usize>]) -> Vec<bool> {
    let with: Vec<usize> = (0..boxes.len()).filter(|&i| of_box[i].is_some()).collect();
    (0..boxes.len())
        .map(|i| of_box[i].is_some() || with.iter().all(|&k| iou(&boxes[i], &boxes[k]) <= 0.45))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a 1440p-sized patch of ground with a champion bar drawn on it: frame, level box, fill
    fn scene(fill_bgr: [u8; 3], bar_x: usize, bar_y: usize, fill_w: usize) -> Image {
        let mut im = Image::filled(400, 300, 3, 90);
        let mut rect = |x0: usize, y0: usize, x1: usize, y1: usize, c: [u8; 3]| {
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * 400 + x) * 3;
                    im.data[i..i + 3].copy_from_slice(&c);
                }
            }
        };
        // the dark frame and level box, then the fill
        rect(bar_x - 30, bar_y - 4, bar_x + 130, bar_y + 16, [20, 20, 20]);
        rect(
            bar_x - 22,
            bar_y + 2,
            bar_x - 16,
            bar_y + 9,
            [230, 230, 230],
        );
        rect(bar_x, bar_y, bar_x + fill_w, bar_y + 12, fill_bgr);
        im
    }

    fn found(im: &Image) -> Vec<Bar> {
        bars_in(&im.hsv(), 0, 0, 1.0)
    }

    #[test]
    fn bars_are_found_by_shape_in_every_colour() {
        for (bgr, fill) in [
            ([30, 200, 230], Fill::Yellow),
            ([40, 200, 40], Fill::Green),
            ([230, 140, 40], Fill::Blue),
            ([40, 40, 220], Fill::Red),
        ] {
            let b = found(&scene(bgr, 100, 120, 80));
            assert_eq!(b.len(), 1, "{fill:?}: {b:?}");
            assert_eq!((b[0].fill, b[0].x, b[0].y), (fill, 100.0, 120.0));
            // an almost empty bar still counts
            assert_eq!(found(&scene(bgr, 100, 120, 4)).len(), 1, "{fill:?} low");
        }
    }

    #[test]
    fn the_mana_strip_is_read_under_the_fill() {
        let mut im = scene([40, 40, 220], 100, 120, 80);
        // a mana strip 3 px tall, 16 px under the fill top, 60% full
        for y in 136..139 {
            for x in 100..176 {
                let i = (y * 400 + x) * 3;
                im.data[i..i + 3].copy_from_slice(&[230, 160, 40]);
            }
        }
        let b = found(&im);
        assert_eq!(b.len(), 1);
        assert!(
            (b[0].mp.unwrap() - 76.0 / 126.0).abs() < 0.01,
            "{:?}",
            b[0].mp
        );
        // no strip: no mana
        assert_eq!(found(&scene([40, 40, 220], 100, 120, 80))[0].mp, None);
    }

    #[test]
    fn a_coloured_strip_without_the_frame_is_no_bar() {
        let mut im = Image::filled(400, 300, 3, 90);
        for y in 100..112 {
            for x in 100..180 {
                let i = (y * 400 + x) * 3;
                im.data[i..i + 3].copy_from_slice(&[40, 40, 220]);
            }
        }
        assert!(found(&im).is_empty());
        // a minion's bar: too thin
        let mut im = scene([40, 40, 220], 100, 120, 80);
        for y in 125..132 {
            for x in 100..180 {
                let i = (y * 400 + x) * 3;
                im.data[i..i + 3].copy_from_slice(&[20, 20, 20]);
            }
        }
        assert!(found(&im).is_empty());
    }

    #[test]
    fn our_colour_is_learnt_from_the_video() {
        let bar = |fill| Bar {
            fill,
            x: 0.0,
            y: 0.0,
            cx: 0.0,
            hp: 1.0,
            mp: None,
        };
        let mut p = Palette::default();
        assert_eq!(p.team(Fill::Green), Team::Me);
        assert_eq!(p.team(Fill::Yellow), Team::Me);
        p.see(&vec![bar(Fill::Green); 40]);
        assert_eq!(p.team(Fill::Green), Team::Me);
        // default palette: a yellow patch is never ours
        assert_eq!(p.team(Fill::Yellow), Team::Ally);
        assert_eq!(p.team(Fill::Red), Team::Enemy);
    }

    #[test]
    fn two_boxes_on_one_bar_keep_the_one_under_it() {
        let bars = [Bar {
            fill: Fill::Red,
            x: 1258.0,
            y: 192.0,
            cx: 1307.0,
            hp: 1.0,
            mp: None,
        }];
        // the 3:28 stack: our box (its yellow bar left out here), Nautilus, and a box between
        let boxes = [
            [1236.0, 187.0, 1382.0, 409.0],
            [1210.0, 191.0, 1349.0, 441.0],
        ];
        let of = assign(&boxes, &bars, 1440);
        assert_eq!(of, [Some(0), None]);
        assert_eq!(keep(&boxes, &of), [true, false]);
        // a box well away from the others stays, bar or not
        let far = [[1236.0, 187.0, 1382.0, 409.0], [400.0, 0.0, 520.0, 150.0]];
        assert_eq!(keep(&far, &assign(&far, &bars, 1440)), [true, true]);
    }
}
