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
