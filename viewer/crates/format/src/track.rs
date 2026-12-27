//! Rows of numbers over time, stored as differences: most fit in one byte.
use serde::{Deserialize, Serialize};
use std::vec::Vec;

/// A number that keeps its value until the next change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Steps {
    /// milliseconds since the change before (the first: since 0)
    dt: Vec<u32>,
    /// difference to the value before (the first: to 0)
    dv: Vec<i32>,
}

impl Steps {
    /// `rows`: (ms, value), by time. A change that changes nothing is left out; of two at the same time the later one counts.
    pub fn new(rows: impl IntoIterator<Item = (u32, i32)>) -> Steps {
        let mut v: Vec<(u32, i32)> = Vec::new();
        for (t, x) in rows {
            if v.last().is_some_and(|l| l.0 >= t) {
                let at = v.last().unwrap().0;
                v.pop();
                if v.last().is_none_or(|l| l.1 != x) {
                    v.push((at, x));
                }
            } else if v.last().is_none_or(|l| l.1 != x) {
                v.push((t, x));
            }
        }
        let (mut dt, mut dv, mut last) = (Vec::with_capacity(v.len()), Vec::with_capacity(v.len()), (0u32, 0i32));
        for (t, x) in v {
            dt.push(t - last.0);
            dv.push(x.wrapping_sub(last.1));
            last = (t, x);
        }
        Steps { dt, dv }
    }
    pub fn rows(&self) -> Vec<(u32, i32)> {
        let mut last = (0u32, 0i32);
        self.dt
            .iter()
            .zip(&self.dv)
            .map(|(t, x)| {
                last = (last.0.wrapping_add(*t), last.1.wrapping_add(*x));
                last
            })
            .collect()
    }
    pub fn is_empty(&self) -> bool {
        self.dt.is_empty()
    }
}

/// Moments with a number each; unlike in [`Steps`] every one counts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Marks {
    dt: Vec<u32>,
    dv: Vec<i32>,
}
impl Marks {
    /// By time.
    pub fn new(rows: impl IntoIterator<Item = (u32, u32)>) -> Marks {
        let mut m = Marks::default();
        let mut last = (0u32, 0u32);
        for (t, x) in rows {
            m.dt.push(t.wrapping_sub(last.0));
            m.dv.push(x.wrapping_sub(last.1) as i32);
            last = (t, x);
        }
        m
    }
    pub fn rows(&self) -> Vec<(u32, u32)> {
        let mut last = (0u32, 0u32);
        let add = |(t, x): (&u32, &i32)| {
            last = (last.0.wrapping_add(*t), last.1.wrapping_add(*x as u32));
            last
        };
        self.dt.iter().zip(&self.dv).map(add).collect()
    }
    pub fn is_empty(&self) -> bool {
        self.dt.is_empty()
    }
}

/// Places at a fixed pace.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Places {
    /// x and y in turn, each the difference to the step before (the walk goes on: difference of the difference)
    d: Vec<i32>,
}

impl Places {
    pub fn new(p: &[[i16; 2]]) -> Places {
        let (mut d, mut last, mut step) = (Vec::with_capacity(p.len() * 2), [0i32; 2], [0i32; 2]);
        for q in p {
            for k in 0..2 {
                let s = q[k] as i32 - last[k];
                d.push(s - step[k]);
                (last[k], step[k]) = (q[k] as i32, s);
            }
        }
        Places { d }
    }
    pub fn rows(&self) -> Vec<[i16; 2]> {
        let (mut last, mut step) = ([0i32; 2], [0i32; 2]);
        self.d
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| {
                for k in 0..2 {
                    step[k] = step[k].wrapping_add(c[k]);
                    last[k] = last[k].wrapping_add(step[k]);
                }
                [last[0] as i16, last[1] as i16]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_come_back() {
        let v = vec![(0, 580), (90_000, 520), (90_100, -3), (2_000_000, i32::MAX)];
        assert_eq!(Steps::new(v.clone()).rows(), v);
        assert!(Steps::new([]).is_empty() && Steps::new([]).rows().is_empty());
    }
    #[test]
    fn steps_drop_what_says_nothing() {
        assert_eq!(Steps::new([(5, 1), (6, 1), (7, 2), (7, 3), (9, 3)]).rows(), [(5, 1), (7, 3)]);
        // changed and back in the same moment: no change
        assert_eq!(Steps::new([(5, 1), (7, 2), (7, 1), (8, 4)]).rows(), [(5, 1), (8, 4)]);
    }
    #[test]
    fn marks_come_back() {
        let v = [(5, 3), (5, 3), (900, 0x4000_0301), (901, 0xffff_ffff), (2000, 0)];
        assert_eq!(Marks::new(v).rows(), v);
    }
    #[test]
    fn places_come_back() {
        let v = [[604, 612], [640, 612], [676, 611], [14340, 14391], [-120, 32767], [i16::MIN, 0]];
        assert_eq!(Places::new(&v).rows(), v);
    }
}
