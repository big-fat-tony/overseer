//! Which ground a team sees: worked out from where its eyes are, the walls and the brush. The replay itself says of units when they were seen, not of the ground.
use crate::Ground;

/// Somebody or something that sees: place, how far, and over walls too (farsight).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Watcher {
    pub at: [f32; 2],
    pub range: f32,
    pub over_walls: bool,
}
/// Walls and brush, ready to be asked.
#[derive(Clone, Debug, Default)]
pub struct Cover {
    low: [f32; 2],
    cell: f32,
    /// Squares on a side.
    side: usize,
    wall: Vec<bool>,
    /// Number of the patch of brush; 0: none. Who stands in a patch sees into that one only.
    patch: Vec<u16>,
}
/// How many squares deep the face of a wall is still seen.
const FACE: u32 = 3;
/// So near to somebody in the brush its blades are as open as they get, and so far away they are closed again. Measured in the game's pictures.
const BLADES: [f32; 2] = [200., 300.];

/// How open the brush is at a place because of one who stands in it.
fn open(w: &Watcher, at: [f32; 2]) -> f32 {
    ((BLADES[1] - (at[0] - w.at[0]).hypot(at[1] - w.at[1])) / (BLADES[1] - BLADES[0])).clamp(0., 1.)
}

impl Cover {
    pub fn new(g: &Ground) -> Cover {
        let (w, h) = (g.width as usize, g.height as usize);
        let side = w.max(h);
        if g.cells.len() < w * h || side == 0 {
            return Cover::default();
        }
        let mut c = Cover { low: g.low, cell: g.cell, side, wall: vec![false; side * side], patch: vec![0; side * side] };
        let brush = |i: usize| (i % side < w && i / side < h) && g.cells[i / side * w + i % side] & 2 > 0;
        for i in 0..side * side {
            c.wall[i] = i % side < w && i / side < h && g.cells[i / side * w + i % side] & 1 > 0;
        }
        let mut last = 0;
        for i in 0..side * side {
            if c.patch[i] > 0 || !brush(i) {
                continue;
            }
            last += 1;
            let mut open = vec![i];
            c.patch[i] = last;
            while let Some(i) = open.pop() {
                let (x, y) = (i % side, i / side);
                for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                    let n = ny.wrapping_mul(side).wrapping_add(nx);
                    if nx < side && ny < side && c.patch[n] == 0 && brush(n) {
                        c.patch[n] = last;
                        open.push(n);
                    }
                }
            }
        }
        c
    }
    pub fn side(&self) -> usize {
        self.side
    }
    fn square(&self, at: [f32; 2]) -> Option<usize> {
        let [x, y] = [0, 1].map(|k| (at[k] - self.low[k]) / self.cell);
        (x >= 0. && y >= 0. && (x as usize) < self.side && (y as usize) < self.side).then(|| y as usize * self.side + x as usize)
    }
    /// Is there a wall on the straight way between two places?
    pub fn between(&self, a: [f32; 2], b: [f32; 2]) -> bool {
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        let steps = (long / (self.cell.max(1.) * 0.5)) as usize;
        (1..steps).any(|s| self.square([0, 1].map(|k| a[k] + (b[k] - a[k]) * s as f32 / steps as f32)).is_some_and(|i| self.wall[i]))
    }
    /// 255 where one of them sees, else 0: a square, row by row from the south west.
    pub fn seen(&self, watchers: &[Watcher]) -> Vec<u8> {
        let mut out = vec![0u8; self.side * self.side];
        for w in watchers {
            let Some(own) = self.square(w.at) else { continue };
            let (home, inside_wall) = (self.patch[own], self.wall[own]);
            out[own] = 255;
            // a ray for every square on the rim, with steps of half a square
            let step = self.cell * 0.5;
            let (rays, steps) = ((w.range / self.cell * std::f32::consts::TAU * 1.3) as usize + 8, (w.range / step) as usize);
            for r in 0..rays {
                let (sin, cos) = (r as f32 / rays as f32 * std::f32::consts::TAU).sin_cos();
                let (mut deep, mut out_of_it) = (0, !inside_wall);
                for s in 1..=steps {
                    let d = s as f32 * step;
                    let Some(i) = self.square([w.at[0] + sin * d, w.at[1] + cos * d]) else { break };
                    if self.wall[i] && !w.over_walls {
                        // who stands on a wall (turrets, a leap) sees out of it
                        if out_of_it {
                            deep += 1;
                            if deep > FACE {
                                break;
                            }
                        }
                    } else if deep > 0 {
                        break;
                    } else {
                        out_of_it = true;
                    }
                    if self.patch[i] == 0 || self.patch[i] == home {
                        out[i] = 255;
                    }
                }
            }
        }
        out
    }
    /// How far the brush opens around those who stand in it: 255 beside them, 0 from `BLADES` away and in every other patch. As `seen`.
    pub fn opened(&self, watchers: &[Watcher]) -> Vec<u8> {
        let (side, reach) = (self.side as i32, (BLADES[1] / self.cell.max(1.)) as i32 + 1);
        let mut out = vec![0u8; self.side * self.side];
        for w in watchers {
            let Some(own) = self.square(w.at).filter(|i| self.patch[*i] > 0) else { continue };
            let (home, x0, y0) = (self.patch[own], own as i32 % side, own as i32 / side);
            // (blades lean over the edge of their patch)
            let same = |x: i32, y: i32| (0..side).contains(&x) && (0..side).contains(&y) && self.patch[(y * side + x) as usize] == home;
            let beside = |x: i32, y: i32| (-1..2).any(|b| (-1..2).any(|a| same(x + a, y + b)));
            for y in (y0 - reach).max(0)..(y0 + reach + 1).min(side) {
                for x in (x0 - reach).max(0)..(x0 + reach + 1).min(side) {
                    let i = (y * side + x) as usize;
                    if self.patch[i] != home && (self.patch[i] != 0 || !beside(x, y)) {
                        continue;
                    }
                    let middle = [self.low[0] + (x as f32 + 0.5) * self.cell, self.low[1] + (y as f32 + 0.5) * self.cell];
                    out[i] = out[i].max((open(w, middle) * 255.) as u8);
                }
            }
        }
        out
    }
    /// How deep in the brush this place is: 0 outside, 1 inside, evenly over the edge. `near`: counts only as far as the brush is open around these; None: all of it.
    pub fn deep(&self, at: [f32; 2], near: Option<&[Watcher]>) -> f32 {
        if self.side == 0 {
            return 0.;
        }
        let of = |i: usize| match near {
            _ if self.patch[i] == 0 => 0.,
            None => 1.,
            Some(all) => all.iter().filter(|w| self.square(w.at).is_some_and(|o| self.patch[o] == self.patch[i])).map(|w| open(w, at)).fold(0., f32::max),
        };
        // the four squares whose middles are around it, each as much as it is near
        let from = [0, 1].map(|k| (at[k] - self.low[k]) / self.cell - 0.5);
        let (x, y) = (from[0].floor(), from[1].floor());
        let (a, b) = (from[0] - x, from[1] - y);
        let one = |dx: f32, dy: f32, much: f32| {
            let (x, y) = (x + dx, y + dy);
            let there = x >= 0. && y >= 0. && x < self.side as f32 && y < self.side as f32;
            if there && much > 0. { of(y as usize * self.side + x as usize) * much } else { 0. }
        };
        one(0., 0., (1. - a) * (1. - b)) + one(1., 0., a * (1. - b)) + one(0., 1., (1. - a) * b) + one(1., 1., a * b)
    }
    /// Does this one see that place? What `seen` says of all of them at once.
    pub fn sees(&self, w: &Watcher, at: [f32; 2]) -> bool {
        let (d, long) = ([at[0] - w.at[0], at[1] - w.at[1]], (at[0] - w.at[0]).hypot(at[1] - w.at[1]));
        let (Some(own), Some(there)) = (self.square(w.at), self.square(at)) else { return false };
        if long > w.range || self.patch[there] != 0 && self.patch[there] != self.patch[own] {
            return false;
        }
        if own == there || w.over_walls {
            return true;
        }
        let steps = (long / (self.cell * 0.5)).ceil() as usize;
        let (mut deep, mut out_of_it) = (0, !self.wall[own]);
        for s in 1..=steps {
            let Some(i) = self.square([0, 1].map(|k| w.at[k] + d[k] * s as f32 / steps as f32)) else { return false };
            if self.wall[i] {
                if out_of_it {
                    deep += 1;
                    if deep > FACE {
                        return false;
                    }
                }
            } else if deep > 0 {
                return false;
            } else {
                out_of_it = true;
            }
        }
        true
    }
    /// Is this place seen?
    pub fn at(&self, seen: &[u8], at: [f32; 2]) -> bool {
        self.square(at).and_then(|i| seen.get(i)).is_some_and(|v| *v > 0)
    }
    /// Where the squares lie: their south west corner, and how long all of them are together.
    pub fn place(&self) -> ([f32; 2], f32) {
        (self.low, self.cell * self.side as f32)
    }
    /// What is not seen as a picture (RGBA, the north on top), black and at most `deep` of 255 thick.
    pub fn shade(&self, seen: &[u8], deep: u8) -> Vec<u8> {
        let rows = seen.chunks_exact(self.side.max(1)).rev();
        rows.flatten().flat_map(|v| [0, 0, 0, (u16::from(255 - v) * u16::from(deep) / 255) as u8]).collect()
    }
    /// `seen` as the ground shows it: measured in the game's pictures its light ends two squares further out, and softly over five. Only for the ground:
    /// whom and what a team sees is what `seen` says.
    pub fn shown(&self, seen: &[u8]) -> Vec<u8> {
        let n = self.side;
        if n == 0 {
            return vec![];
        }
        // whole lines at a time, for this is reckoned ten times a second
        let line = |from: &[u8], y: usize, by: isize| -> std::ops::Range<usize> {
            let y = y.saturating_add_signed(by).min(from.len() / n - 1);
            y * n..(y + 1) * n
        };
        // each square with those up to two beside it, the line's ends going on
        let beside = |from: &[u8], f: &dyn Fn(&[u8; 5]) -> u8| -> Vec<u8> {
            let mut to = Vec::with_capacity(from.len());
            let mut l = vec![0; n + 4];
            for row in from.chunks_exact(n) {
                l[2..n + 2].copy_from_slice(row);
                l[..2].fill(row[0]);
                l[n + 2..].fill(row[n - 1]);
                to.extend(l.array_windows::<5>().map(f));
            }
            to
        };
        // a disc of two squares, then the mean of five along and five down
        let [one, two] = [beside(seen, &|w| w[1].max(w[2]).max(w[3])), beside(seen, &|w| w.iter().fold(0, |a, b| a.max(*b)))];
        let mut wide = two;
        for y in 0..n {
            for (from, by) in [(&one[..], -1), (&one, 1), (seen, -2), (seen, 2)] {
                wide[y * n..(y + 1) * n].iter_mut().zip(&from[line(from, y, by)]).for_each(|(a, b)| *a = (*a).max(*b));
            }
        }
        let along = beside(&wide, &|w| (w.iter().map(|v| u16::from(*v)).sum::<u16>() / 5) as u8);
        let mut to = Vec::with_capacity(seen.len());
        let mut sum = vec![0u16; n];
        for y in 0..n {
            sum.fill(0);
            for by in -2..3 {
                sum.iter_mut().zip(&along[line(&along, y, by)]).for_each(|(a, b)| *a += u16::from(*b));
            }
            to.extend(sum.iter().map(|v| (v / 5) as u8));
        }
        to
    }
    /// Without hard steps from square to square.
    pub fn soft(&self, seen: &[u8]) -> Vec<u8> {
        let n = self.side as i32;
        let get = |x: i32, y: i32| seen[(y.clamp(0, n - 1) * n + x.clamp(0, n - 1)) as usize] as u32;
        (0..n * n).map(|i| (-1..2).flat_map(|a| (-1..2).map(move |b| (a, b))).map(|(a, b)| get(i % n + a, i / n + b)).sum::<u32>() / 9).map(|v| v as u8).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 20 x 20 squares of 50; a wall at x 500-549, brush at x 200-249 and y < 500.
    fn cover() -> Cover {
        let cells = (0..400).map(|i| if i % 20 == 10 { 1 } else if i % 20 == 4 && i / 20 < 10 { 2 } else { 0 }).collect();
        Cover::new(&Ground { low: [0.; 2], cell: 50., width: 20, height: 20, heights: vec![0.; 400], cells })
    }
    fn sees(at: [f32; 2], over_walls: bool, what: [f32; 2]) -> bool {
        let (c, w) = (cover(), Watcher { at, range: 600., over_walls });
        let one = c.at(&c.seen(&[w]), what);
        assert_eq!(c.sees(&w, what), one, "asked alone it is the same: {at:?} {what:?}");
        one
    }
    #[test]
    fn brush_opens_only_around_who_stands_in_it() {
        let open = |at, what: [f32; 2]| {
            let (c, w) = (cover(), Watcher { at, range: 600., over_walls: false });
            c.opened(&[w])[c.square(what).unwrap()]
        };
        assert_eq!(open([325., 325.], [225., 325.]), 0, "beside it");
        assert_eq!(open([225., 25.], [225., 125.]), 255);
        assert!((1..255).contains(&open([225., 25.], [225., 275.])), "less and less");
        assert_eq!([open([225., 25.], [225., 175.]), open([225., 25.], [225., 375.])], [255, 0], "as wide as in the game");
    }
    #[test]
    fn what_is_not_seen_is_dark_and_the_north_is_on_top() {
        let c = cover();
        let mut seen = vec![0; 400];
        seen[0] = 255;
        let p = c.shade(&seen, 100);
        assert_eq!((p.len(), &p[..4], &p[19 * 20 * 4..][..8]), (1600, &[0, 0, 0, 100][..], &[0, 0, 0, 0, 0, 0, 0, 100][..]));
        assert_eq!(c.place(), ([0.; 2], 1000.));
    }
    #[test]
    fn how_deep_in_the_brush() {
        let c = cover();
        let along = |y: f32, near: Option<&[Watcher]>| [175., 185., 200., 215., 225.].map(|x| c.deep([x, y], near));
        let all = along(225., None);
        assert!(all[0] == 0. && all[4] == 1. && all.is_sorted_by(|a, b| a < b), "evenly over the edge: {all:?}");
        let w = |at| [Watcher { at, range: 900., over_walls: false }];
        assert_eq!(along(225., Some(&w([225., 225.])))[4], 1.);
        assert_eq!([along(225., Some(&w([325., 225.])))[4], along(25., Some(&w([225., 475.])))[4], along(225., Some(&[]))[4]], [0.; 3], "nobody in it, or too far away");
        let some = along(25., Some(&w([225., 250.])))[4];
        assert!(some > 0.2 && some < 0.8, "{some}");
        assert_eq!([c.deep([-500., 0.], None), c.deep([9e9, 5.], None), Cover::default().deep([1.; 2], None)], [0.; 3]);
    }
    #[test]
    fn the_ground_shows_its_light_a_little_further_out_and_softly() {
        let (c, w) = (cover(), Watcher { at: [325., 525.], range: 100., over_walls: false });
        let seen = c.seen(&[w]);
        let shown = c.shown(&seen);
        // (row 10, from the last square that is seen on to the west)
        let of = |v: &[u8]| (1..=4).rev().map(|x| v[10 * 20 + x]).collect::<Vec<_>>();
        assert_eq!(of(&seen), [255, 0, 0, 0]);
        let o = of(&shown);
        assert!(o[0] > 200 && o.is_sorted_by(|a, b| a > b) && o[2] > 60 && c.shown(&vec![0; 400]) == vec![0; 400] && c.shown(&vec![255; 400]) == vec![255; 400], "{o:?}");
    }
    #[test]
    fn walls_and_brush_hide() {
        assert!(sees([325., 325.], false, [425., 325.]) && !sees([325., 325.], false, [725., 325.]));
        assert!(sees([325., 325.], true, [725., 325.]), "farsight");
        assert!(sees([325., 325.], false, [525., 325.]), "the wall itself");
        assert!(!sees([325., 325.], false, [225., 325.]), "into the brush");
        assert!(sees([225., 125.], false, [225., 325.]) && sees([225., 125.], false, [325., 125.]), "out of the brush, and in the same");
        assert!(sees([325., 325.], false, [125., 325.]), "past the brush");
        assert!(!sees([25., 25.], false, [25., 725.]), "too far");
    }
}
