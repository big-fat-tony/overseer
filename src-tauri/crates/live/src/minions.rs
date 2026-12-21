//! Enemy minions per bar track (port of tools/live/minions.py as live.py uses it): the type kNN on
//! body crops with one vote per track, ally caster missiles and where they land, and which bar dies
//! next. Sizes are at 1440p, scaled by s = analysis height / 1440.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

use super::image::Image;
use super::minion_cv::{components, resize_u8, Interp};

pub const TYPES: [&str; 3] = ["melee", "caster", "siege"];

/// The thresholds of minions.py, in one place so tuned values drop in.
#[derive(Clone, Debug)]
pub struct MinionSettings {
    pub vote_min: usize,
    pub crop_every_s: f64,
    /// minion body centre below its bar (1440p)
    pub body_dy: f64,
    pub horizon_s: f64,
    pub second_within_s: f64,
    pub trend_s: f64,
    /// ally caster missile damage by the attacker's wave spawn second
    pub caster_dmg: Vec<(f64, f64)>,
    pub knn_k: usize,
}

impl Default for MinionSettings {
    fn default() -> Self {
        Self {
            vote_min: 3,
            crop_every_s: 0.2,
            body_dy: 45.0,
            horizon_s: 3.0,
            second_within_s: 0.35,
            trend_s: 1.5,
            caster_dmg: vec![
                (30.0, 20.5),
                (120.0, 22.5),
                (210.0, 23.5),
                (300.0, 25.0),
                (390.0, 26.5),
                (480.0, 30.0),
                (900.0, 36.0),
                (1500.0, 45.0),
            ],
            knn_k: 7,
        }
    }
}

// --- type -----------------------------------------------------------------------------------------

/// typeclf.feat on a 56x56 BGR body crop.
pub fn type_feat(im: &Image) -> Vec<f32> {
    let hsv = im.hsv();
    let n = (im.w * im.h) as f64;
    let mut hist = [0f32; 72];
    let (mut mag, mut gold, mut red) = (0usize, 0usize, 0usize);
    for p in hsv.data.as_chunks::<3>().0 {
        let (h, s, v) = (p[0] as i32, p[1] as i32, p[2] as i32);
        hist[(h as usize / 10).min(17) * 4 + s as usize / 64] += 1.0;
        if h > 140 && h < 170 && s > 120 && v > 150 {
            mag += 1;
        }
        if h > 10 && h < 30 && s > 90 && v > 90 {
            gold += 1;
        }
        if !(8..=170).contains(&h) && s > 120 && v > 80 {
            red += 1;
        }
    }
    let sum: f32 = hist.iter().sum();
    let den = sum + 1e-6;
    let mut out: Vec<f32> = hist.iter().map(|&h| (h / den) * 3.0).collect();
    out.push((mag as f64 / n * 20.0) as f32);
    out.push((gold as f64 / n * 10.0) as f32);
    out.push((red as f64 / n * 5.0) as f32);
    let small = resize_u8(&im.grey(), 8, 8, Interp::Linear, None);
    out.extend(small.data.iter().map(|&v| (v as f64 / 255.0 * 0.5) as f32));
    out
}

/// The 56x56 body crop under a bar [x, y, w, h, cw] (analysis px), or None near the edges / HUD.
pub fn body_crop(img: &Image, bar: &[f64; 5], s: f64) -> Option<Image> {
    let (x, y, cw) = (bar[0], bar[1], bar[4]);
    let x0 = (x - 20.0 * s) as i64;
    let x1 = (x + cw + 20.0 * s) as i64;
    let y0 = (y + 6.0 * s) as i64;
    let y1 = (y + 120.0 * s) as i64;
    if x0 < 0 || y0 < 0 || x1 > img.w as i64 || (y1 as f64) > (img.h as f64).min(1260.0 * s) {
        return None;
    }
    let c = img.crop(x0, y0, x1, y1);
    if c.is_empty() {
        return None;
    }
    Some(resize_u8(&c, 56, 56, Interp::Area, None))
}

#[derive(Deserialize)]
struct KnnFile {
    #[serde(rename = "X")]
    x: Vec<Vec<f32>>,
    y: Vec<usize>,
}

/// The type kNN (crates/live/assets/minion_types.json, from minion_types.npz).
pub struct TypeModel {
    x: Vec<Vec<f32>>,
    y: Vec<usize>,
    k: usize,
}

impl TypeModel {
    pub fn load(path: &Path, k: usize) -> Result<Self> {
        let f: KnnFile = serde_json::from_slice(
            &std::fs::read(path).with_context(|| format!("{}", path.display()))?,
        )?;
        Ok(Self { x: f.x, y: f.y, k })
    }

    pub fn predict(&self, f: &[f32]) -> &'static str {
        let mut d: Vec<(f32, usize)> = self
            .x
            .iter()
            .enumerate()
            .map(|(i, r)| {
                (
                    r.iter().zip(f).map(|(a, b)| (a - b) * (a - b)).sum::<f32>(),
                    i,
                )
            })
            .collect();
        d.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut counts: Vec<(usize, usize)> = Vec::new(); // (class, count) in first-seen order
        for &(_, i) in d.iter().take(self.k) {
            let c = self.y[i];
            match counts.iter_mut().find(|e| e.0 == c) {
                Some(e) => e.1 += 1,
                None => counts.push((c, 1)),
            }
        }
        let best = most_common(&counts).unwrap_or(0);
        TYPES[best.min(2)]
    }
}

/// Counter.most_common(1)[0][0]: the highest count, the first inserted on ties.
fn most_common<T: Copy>(counts: &[(T, usize)]) -> Option<T> {
    let mut best: Option<(T, usize)> = None;
    for &(k, n) in counts {
        if best.is_none_or(|b| n > b.1) {
            best = Some((k, n));
        }
    }
    best.map(|b| b.0)
}

/// One type per track: crops vote until `vote_min` agree, then it's fixed.
#[derive(Clone, Debug)]
pub struct TypeVote {
    votes: Vec<(&'static str, usize)>,
    pub fixed: Option<&'static str>,
    pub last_t: f64,
    vote_min: usize,
}

impl TypeVote {
    pub fn new(vote_min: usize) -> Self {
        Self {
            votes: Vec::new(),
            fixed: None,
            last_t: -1e9,
            vote_min,
        }
    }

    pub fn add(&mut self, kind: &'static str) {
        if self.fixed.is_some() {
            return;
        }
        match self.votes.iter_mut().find(|e| e.0 == kind) {
            Some(e) => e.1 += 1,
            None => self.votes.push((kind, 1)),
        }
        let top = most_common(&self.votes).unwrap();
        let n = self.votes.iter().find(|e| e.0 == top).unwrap().1;
        if n >= self.vote_min {
            self.fixed = Some(top);
        }
    }

    pub fn kind(&self) -> Option<&'static str> {
        self.fixed.or_else(|| most_common(&self.votes))
    }
}

// --- missiles -------------------------------------------------------------------------------------

/// Cyan streak blobs (x, y) in analysis px.
pub fn missile_blobs(img: &Image, s: f64) -> Vec<(f64, f64)> {
    let rows = ((1260.0 * s) as usize).min(img.h);
    let w = img.w;
    let mut m = Image::new(w, rows, 1);
    for y in 0..rows {
        let r = img.row(y);
        for x in 0..w {
            let (b, g, rr) = (r[x * 3], r[x * 3 + 1], r[x * 3 + 2]);
            if b > 200 && g > 150 && b.saturating_sub(rr) > 70 {
                m.data[y * w + x] = 255;
            }
        }
    }
    let zero = |m: &mut Image, y0: f64, y1: Option<f64>, x0: f64, x1: Option<f64>| {
        let (y0, x0) = (y0 as usize, x0 as usize);
        let y1 = y1.map_or(rows, |v| (v as usize).min(rows));
        let x1 = x1.map_or(w, |v| (v as usize).min(w));
        for y in y0.min(y1)..y1 {
            for x in x0.min(x1)..x1 {
                m.data[y * w + x] = 0;
            }
        }
    };
    zero(&mut m, 1150.0 * s, None, 560.0 * s, Some(1800.0 * s));
    zero(&mut m, 680.0 * s, None, 1990.0 * s, None);
    zero(&mut m, 0.0, Some(190.0 * s), 0.0, Some(440.0 * s));
    let c = components(&m);
    let (a0, a1, side) = (6.0 * s * s, 300.0 * s * s, 45.0 * s);
    (1..c.n)
        .filter(|&i| {
            let st = c.stats[i];
            a0 <= st[4] as f64 && st[4] as f64 <= a1 && (st[2].max(st[3]) as f64) <= side
        })
        .map(|i| c.centroids[i])
        .collect()
}

#[derive(Clone, Debug)]
pub struct Missile {
    pub id: usize,
    pub p: Vec<(f64, f64, f64)>,
    pub v: Option<(f64, f64)>,
    pub miss: usize,
}

/// Cyan missiles tracked frame to frame.
pub struct Missiles {
    s: f64,
    pub live: Vec<Missile>,
    nid: usize,
}

impl Missiles {
    pub fn new(s: f64) -> Self {
        Self {
            s,
            live: Vec::new(),
            nid: 0,
        }
    }

    pub fn step(&mut self, t: f64, blobs: &[(f64, f64)]) -> Vec<Missile> {
        let s = self.s;
        let mut used = vec![false; blobs.len()];
        for m in &mut self.live {
            let (lt, lx, ly) = *m.p.last().unwrap();
            let dt = t - lt;
            let (px, py, rad) = match m.v {
                Some(v) => (lx + v.0 * dt, ly + v.1 * dt, 22.0 * s),
                None => (lx, ly, 60.0 * s),
            };
            let mut best: Option<(f64, usize)> = None;
            for (j, &(bx, by)) in blobs.iter().enumerate() {
                if used[j] {
                    continue;
                }
                let d = (bx - px).hypot(by - py);
                if d < rad && best.is_none_or(|b| d < b.0) {
                    best = Some((d, j));
                }
            }
            if let Some((_, j)) = best {
                used[j] = true;
                m.p.push((t, blobs[j].0, blobs[j].1));
                m.miss = 0;
                if m.p.len() >= 2 {
                    let (t0, x0, y0) = m.p[m.p.len().saturating_sub(4)];
                    let (t1, x1, y1) = *m.p.last().unwrap();
                    if t1 > t0 {
                        m.v = Some(((x1 - x0) / (t1 - t0), (y1 - y0) / (t1 - t0)));
                    }
                }
            } else {
                m.miss += 1;
            }
        }
        for (j, &(bx, by)) in blobs.iter().enumerate() {
            if !used[j] {
                self.live.push(Missile {
                    id: self.nid,
                    p: vec![(t, bx, by)],
                    v: None,
                    miss: 0,
                });
                self.nid += 1;
            }
        }
        self.live.retain(|m| m.miss <= 1);
        self.flying()
    }

    /// Missiles seen at least 3 times, at a caster missile's speed.
    pub fn flying(&self) -> Vec<Missile> {
        let s = self.s;
        self.live
            .iter()
            .filter(|m| {
                if m.p.len() < 3 || m.miss > 0 {
                    return false;
                }
                let Some(v) = m.v else { return false };
                let sp = v.0.hypot(v.1);
                (200.0 * s..=900.0 * s).contains(&sp)
            })
            .cloned()
            .collect()
    }
}

/// {track id: [impact t]}: each missile goes to the body ahead of it on its line.
/// `bodies`: (track id, x, y) in the tracks' order.
pub fn impacts(
    missiles: &[Missile],
    bodies: &[(usize, f64, f64)],
    t: f64,
    s: f64,
) -> HashMap<usize, Vec<f64>> {
    let mut out: HashMap<usize, Vec<f64>> = HashMap::new();
    for m in missiles {
        let (_, x1, y1) = *m.p.last().unwrap();
        let (vx, vy) = m.v.unwrap();
        let sp = vx.hypot(vy);
        let (ux, uy) = (vx / sp, vy / sp);
        let mut best: Option<(f64, usize, f64)> = None;
        for &(tid, bx, by) in bodies {
            let along = (bx - x1) * ux + (by - y1) * uy;
            let perp = (-(bx - x1) * uy + (by - y1) * ux).abs();
            if (-40.0 * s..=700.0 * s).contains(&along) && perp <= 45.0 * s {
                let d = perp + along.abs() * 0.5;
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, tid, along));
                }
            }
        }
        if let Some((_, tid, along)) = best {
            out.entry(tid).or_default().push(t + along.max(0.0) / sp);
        }
    }
    out
}

/// An ally caster missile's damage to a minion around this game second.
pub fn caster_damage(game_t: f64, set: &MinionSettings) -> f64 {
    let tab = &set.caster_dmg;
    let spawn = game_t - 35.0;
    if spawn <= tab[0].0 {
        return tab[0].1;
    }
    for w in tab.windows(2) {
        let ((a, da), (b, db)) = (w[0], w[1]);
        if spawn <= b {
            return da + (db - da) * (spawn - a) / (b - a);
        }
    }
    tab[tab.len() - 1].1
}

// --- dies next ------------------------------------------------------------------------------------

/// Slope of a least-squares line (np.polyfit(x, y, 1)[0]).
pub fn slope(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len() as f64;
    let mx = x.iter().sum::<f64>() / n;
    let my = y.iter().sum::<f64>() / n;
    let mut sxy = 0.0;
    let mut sxx = 0.0;
    for (a, b) in x.iter().zip(y) {
        sxy += (a - mx) * (b - my);
        sxx += (a - mx) * (a - mx);
    }
    if sxx == 0.0 {
        0.0
    } else {
        sxy / sxx
    }
}

/// When the bar empties at its slope over the last `trend_s`, or None.
pub fn trend_death(hist: &VecDeque<(f64, f64)>, t: f64, set: &MinionSettings) -> Option<f64> {
    let pts: Vec<(f64, f64)> = hist
        .iter()
        .copied()
        .filter(|p| p.0 >= t - set.trend_s)
        .collect();
    if pts.len() < 4 || pts[pts.len() - 1].0 - pts[0].0 < set.trend_s / 2.0 {
        return None;
    }
    let ts: Vec<f64> = pts.iter().map(|p| p.0 - pts[0].0).collect();
    let fl: Vec<f64> = pts.iter().map(|p| p.1).collect();
    let sl = slope(&ts, &fl);
    let f = fl[fl.len() - 1];
    if sl < -0.02 && f / -sl < set.horizon_s {
        Some(t + f / -sl)
    } else {
        None
    }
}

/// A bar's predicted death: the impact that empties it, else the trend.
pub fn predict_death(
    fill: f64,
    hits: &[f64],
    hist: &VecDeque<(f64, f64)>,
    t: f64,
    drop: f64,
    set: &MinionSettings,
) -> (Option<f64>, Option<&'static str>) {
    if drop > 0.0 {
        let need = ((fill / drop - 1e-6).ceil() as i64).max(1) as usize;
        if hits.len() >= need {
            return (Some(hits[need - 1]), Some("missiles"));
        }
    }
    match trend_death(hist, t, set) {
        Some(tr) => (Some(tr), Some("trend")),
        None => (None, None),
    }
}

/// Track ids to mark grey: the earliest predicted death within the horizon and a second close to it.
pub fn rank_next(preds: &[(usize, Option<f64>)], t: f64, set: &MinionSettings) -> Vec<usize> {
    let mut c: Vec<(f64, usize)> = preds
        .iter()
        .filter_map(|&(tid, p)| {
            p.filter(|&p| t <= p && p <= t + set.horizon_s)
                .map(|p| (p, tid))
        })
        .collect();
    c.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));
    if c.is_empty() {
        return vec![];
    }
    let mut out = vec![c[0].1];
    if c.len() > 1 && c[1].0 - c[0].0 < set.second_within_s {
        out.push(c[1].1);
    }
    out
}

/// Per-track memory: fill history, type vote, first-seen game second.
#[derive(Clone, Debug)]
pub struct MinionState {
    pub first: f64,
    pub hist: VecDeque<(f64, f64)>,
    pub vote: TypeVote,
}

impl MinionState {
    pub fn new(first_game_t: f64, set: &MinionSettings) -> Self {
        Self {
            first: first_game_t,
            hist: VecDeque::with_capacity(40),
            vote: TypeVote::new(set.vote_min),
        }
    }

    pub fn push(&mut self, t: f64, fill: f64) {
        if self.hist.len() == 40 {
            self.hist.pop_front();
        }
        self.hist.push_back((t, fill));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn votes_fix_after_three() {
        let mut v = TypeVote::new(3);
        v.add("melee");
        v.add("caster");
        assert_eq!(v.kind(), Some("melee"));
        v.add("caster");
        v.add("caster");
        assert_eq!(v.fixed, Some("caster"));
        v.add("melee");
        assert_eq!(v.kind(), Some("caster"));
    }

    #[test]
    fn caster_damage_interpolates() {
        let s = MinionSettings::default();
        assert_eq!(caster_damage(0.0, &s), 20.5);
        assert!((caster_damage(35.0 + 75.0, &s) - 21.5).abs() < 1e-9);
        assert_eq!(caster_damage(5000.0, &s), 45.0);
    }

    #[test]
    fn missiles_empty_a_bar_before_the_trend() {
        let s = MinionSettings::default();
        let hist: VecDeque<(f64, f64)> = VecDeque::new();
        let (p, why) = predict_death(0.2, &[10.5, 10.9], &hist, 10.0, 0.1, &s);
        assert_eq!((p, why), (Some(10.9), Some("missiles")));
        let next = rank_next(&[(1, Some(10.9)), (2, Some(11.1)), (3, None)], 10.0, &s);
        assert_eq!(next, vec![1, 2]);
    }

    #[test]
    fn a_falling_bar_dies_at_its_trend() {
        let s = MinionSettings::default();
        let hist: VecDeque<(f64, f64)> = (0..10)
            .map(|i| (i as f64 * 0.15, 0.5 - 0.3 * i as f64 * 0.15))
            .collect();
        let t = 9.0 * 0.15;
        let d = trend_death(&hist, t, &s).unwrap();
        assert!((d - (t + (0.5 - 0.3 * t) / 0.3)).abs() < 1e-6);
    }
}
