//! Last-hit brackets, live (port of tools/live/lasthits.py): enemy minion health bars tracked per
//! frame, gold popups and the HUD CS counter, what happened when each bar went away, and the
//! "Hit now" / "Dies next" / "Minion types" marks. Also `MinionLayer`, live.py's minion_job: the
//! HUD reads (panel AD, level, items) and the step, on the minion worker.
//!
//! Sizes are at 1440p and scaled by s = height / 1440.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::image::Image;
use super::minion_cv::{components, dilate, resize_f32, resize_u8, Interp};
use super::minions::{self as mn, MinionSettings, MinionState, TypeModel};
use super::playerstats::{
    self as ps, round_int, round_to, OwnAttacks, PlayerStats, Stats, StatsSettings, AD_CELL,
    HUD_BAND,
};

/// lasthits.py's constants, in one place so tuned values drop in.
#[derive(Clone, Debug)]
pub struct LastHitSettings {
    pub death_hold_s: f64,
    /// wait this long after a bar goes for its popup and counter tick
    pub decide_after_s: f64,
    pub pop_window_s: f64,
    pub low_fill: f64,
    /// source px at 1440p
    pub near_player_px: f64,
    /// HUD CS counter (1440p)
    pub cs_box: (f64, f64, f64, f64),
    pub pop_min_score: f32,
    pub bar_max_miss: usize,
    pub popup_back: usize,
}

impl Default for LastHitSettings {
    fn default() -> Self {
        Self {
            death_hold_s: 1.0,
            decide_after_s: 0.3,
            pop_window_s: 0.6,
            low_fill: 0.35,
            near_player_px: 900.0,
            cs_box: (2370.0, 8.0, 2426.0, 34.0),
            pop_min_score: 0.72,
            bar_max_miss: 2,
            popup_back: 2,
        }
    }
}

pub fn minion_kind(value: i64) -> Option<&'static str> {
    match value {
        13..=15 => Some("caster"),
        19..=22 => Some("melee"),
        40..=100 => Some("siege"),
        _ => None,
    }
}

/// Python's int() of a float (towards zero).
#[inline]
fn pint(v: f64) -> i64 {
    v as i64
}

// --- bars ---------------------------------------------------------------------------------------

/// A bar: [x, y, fill_px, h, container_px].
pub type Bar = [i64; 5];

/// Enemy minion bars (red fill + dark empty part) in the analysis frame.
pub fn minion_bars(img: &Image, s: f64) -> Vec<Bar> {
    let w_img = img.w;
    let rows = (pint(1265.0 * s) as usize).min(img.h);
    let mut m = Image::new(w_img, rows, 1);
    for y in 0..rows {
        let r = img.row(y);
        for x in 0..w_img {
            let (b, g, rr) = (r[x * 3], r[x * 3 + 1], r[x * 3 + 2]);
            if rr >= 81 && g <= 119 && rr.saturating_sub(g) > 40 && rr.saturating_sub(b) > 40 {
                m.data[y * w_img + x] = 1;
            }
        }
    }
    let c = components(&m);
    let hmin = round_int(2.0 * s).max(1);
    let hmax = round_int(6.0 * s).max(2);
    let (cmin, cmax, span) = (64.0 * s, 80.0 * s, pint(100.0 * s));
    let dark = |x: usize, y: usize| {
        let p = img.px(x, y);
        p[0].max(p[1]).max(p[2]) < 85
    };
    let mut out: Vec<Bar> = Vec::new();
    for &[x, y, w, h, a] in &c.stats[1..c.n] {
        let (xf, yf, wf, hf) = (x as f64, y as f64, w as f64, h as f64);
        let keep = h >= hmin
            && h <= hmax
            && w >= 1
            && wf <= 90.0 * s
            && a as f64 >= 0.6 * wf * hf
            && x >= 4
            && x + span < w_img as i64
            && !(xf < 440.0 * s && yf < 190.0 * s)
            && !(((x + w) as f64) > 2000.0 * s && yf > 680.0 * s)
            && !(xf > 1950.0 * s && yf < 110.0 * s);
        if !keep {
            continue;
        }
        let ym = (y + h / 2) as usize;
        if m.data[ym * w_img + (x - 3) as usize] != 0 {
            continue;
        }
        let ok: Vec<bool> = (0..span as usize)
            .map(|k| {
                let xx = x as usize + k;
                m.data[ym * w_img + xx] != 0 || dark(xx, ym)
            })
            .collect();
        let (mut cw, mut miss) = (0i64, 0i64);
        for (k, &o) in ok.iter().enumerate() {
            if o {
                cw = k as i64 + 1;
                miss = 0;
            } else {
                miss += 1;
                if miss as f64 > 6.0 * s {
                    break;
                }
            }
        }
        if !(cmin <= cw as f64 && cw as f64 <= cmax) || w > cw {
            continue;
        }
        let okn = ok[..cw as usize].iter().filter(|&&o| o).count() as f64;
        if okn / (cw as f64) < 0.9 {
            continue;
        }
        if (w as f64) < cw as f64 - 4.0 * s {
            let (y0, y1) = ((y - 1).max(0), (y + h + 1).min(rows as i64));
            let (x0, x1) = (x + w + 2, (x + cw - 1).min(w_img as i64));
            if y1 > y0 && x1 > x0 {
                let mut n = 0usize;
                let mut d = 0usize;
                for yy in y0..y1 {
                    for xx in x0..x1 {
                        n += 1;
                        d += dark(xx as usize, yy as usize) as usize;
                    }
                }
                if (d as f64 / n as f64) < 0.7 {
                    continue;
                }
            }
        }
        out.push([x, y, w, h, cw]);
    }
    // champion bars have several segments on one row
    out.iter()
        .filter(|bb| {
            out.iter()
                .filter(|c| (c[1] - bb[1]).abs() <= 1 && ((c[0] - bb[0]).abs() as f64) < 160.0 * s)
                .count()
                < 3
        })
        .copied()
        .collect()
}

/// A track's frame: [t, x, y, w, h, cw, camx, camy].
pub type Frame = [f64; 8];

#[derive(Clone, Debug)]
pub struct Track {
    pub id: usize,
    pub f: Vec<Frame>,
    pub miss: usize,
    pub max_fill: f64,
}

pub fn fill_of(fr: &Frame) -> f64 {
    f64::min(1.0, fr[3] / f64::max(1.0, fr[5] - 4.0))
}

/// Greedy frame-to-frame matching of bars (positions compared after removing the camera pan).
pub struct BarTracker {
    s: f64,
    max_miss: usize,
    pub live: Vec<Track>,
    nid: usize,
}

impl BarTracker {
    pub fn new(s: f64, max_miss: usize) -> Self {
        Self {
            s,
            max_miss,
            live: Vec::new(),
            nid: 0,
        }
    }

    /// -> (indices into `live` of tracks seen this frame, in seen order; tracks that just ended).
    pub fn step(&mut self, t: f64, bars: &[Bar], cam: (f64, f64)) -> (Vec<usize>, Vec<Track>) {
        let mut used = vec![false; bars.len()];
        let mut seen_ids: Vec<usize> = Vec::new();
        let fr = |bb: &Bar| -> Frame {
            [
                t,
                bb[0] as f64,
                bb[1] as f64,
                bb[2] as f64,
                bb[3] as f64,
                bb[4] as f64,
                cam.0,
                cam.1,
            ]
        };
        for tr in &mut self.live {
            let last = *tr.f.last().unwrap();
            let (lx, ly) = (last[1] - last[6] + cam.0, last[2] - last[7] + cam.1);
            let mut best: Option<(f64, usize)> = None;
            for (j, bb) in bars.iter().enumerate() {
                if used[j] {
                    continue;
                }
                let d = (bb[0] as f64 - lx).abs() + (bb[1] as f64 - ly).abs();
                if d < 45.0 * self.s && best.is_none_or(|b| d < b.0) {
                    best = Some((d, j));
                }
            }
            if let Some((_, j)) = best {
                used[j] = true;
                tr.f.push(fr(&bars[j]));
                tr.miss = 0;
                seen_ids.push(tr.id);
            } else {
                tr.miss += 1;
            }
        }
        for (j, bb) in bars.iter().enumerate() {
            if !used[j] {
                self.live.push(Track {
                    id: self.nid,
                    f: vec![fr(bb)],
                    miss: 0,
                    max_fill: 0.0,
                });
                seen_ids.push(self.nid);
                self.nid += 1;
            }
        }
        let max_miss = self.max_miss;
        let ended: Vec<Track> = self
            .live
            .iter()
            .filter(|tr| tr.miss > max_miss)
            .cloned()
            .collect();
        self.live.retain(|tr| tr.miss <= max_miss);
        let mut seen = Vec::with_capacity(seen_ids.len());
        for id in seen_ids {
            if let Some(i) = self.live.iter().position(|tr| tr.id == id) {
                let tr = &mut self.live[i];
                tr.max_fill = tr.max_fill.max(fill_of(tr.f.last().unwrap()));
                seen.push(i);
            }
        }
        (seen, ended)
    }
}

// --- gold popups and the CS counter ---------------------------------------------------------

/// Popup gold (0/1) at the frame's size.
pub fn gold_mask(img: &Image, s: f64, exclude: Option<[f64; 4]>) -> Image {
    let w = img.w;
    let rows = (pint(1250.0 * s) as usize).min(img.h);
    let mut m = Image::new(w, rows, 1);
    for y in 0..rows {
        let r = img.row(y);
        for x in 0..w {
            let (b, g, rr) = (r[x * 3], r[x * 3 + 1], r[x * 3 + 2]);
            if rr > 200 && (151..=234).contains(&g) && b < 110 && rr.saturating_sub(b) > 120 {
                m.data[y * w + x] = 1;
            }
        }
    }
    let mut zero = |y0: i64, y1: i64, x0: i64, x1: i64| {
        let (y0, y1) = (
            y0.clamp(0, rows as i64) as usize,
            y1.clamp(0, rows as i64) as usize,
        );
        let (x0, x1) = (
            x0.clamp(0, w as i64) as usize,
            x1.clamp(0, w as i64) as usize,
        );
        for y in y0..y1 {
            for x in x0..x1 {
                m.data[y * w + x] = 0;
            }
        }
    };
    if let Some(e) = exclude {
        let (x0, y0, x1, y1) = (pint(e[0]), pint(e[1]), pint(e[2]), pint(e[3]));
        zero(
            (y0 - pint(25.0 * s)).max(0),
            (y1 + pint(25.0 * s)).max(0),
            (x0 - pint(60.0 * s)).max(0),
            (x1 + pint(30.0 * s)).max(0),
        );
    }
    let big = i64::MAX / 4;
    zero(0, pint(200.0 * s), 0, pint(1100.0 * s));
    zero(0, pint(120.0 * s), pint(1900.0 * s), big);
    zero(pint(650.0 * s), big, pint(2000.0 * s), big);
    m
}

#[derive(Deserialize)]
struct PopTemplate {
    ch: String,
    glyph: Vec<f32>,
}

/// Popup glyph templates (crates/live/assets/pop_templates.json): (char, 12x18 mask).
pub struct PopTemplates(Vec<(char, Vec<f32>)>);

impl PopTemplates {
    pub fn load(path: &Path) -> Result<Self> {
        let v: Vec<PopTemplate> = serde_json::from_slice(&std::fs::read(path)?)?;
        Ok(Self(
            v.into_iter()
                .filter_map(|t| t.ch.chars().next().map(|c| (c, t.glyph)))
                .collect(),
        ))
    }
}

fn glyphs(p: &Image) -> Vec<Vec<f32>> {
    let mut m = Image::new(p.w, p.h, 1);
    for (i, px) in p.data.as_chunks::<3>().0.iter().enumerate() {
        let (b, g, r) = (px[0] as i16, px[1] as i16, px[2] as i16);
        m.data[i] = (r > 170 && g > 130 && b < 130 && r - b > 90) as u8;
    }
    let cc = components(&m);
    let comps: Vec<[i64; 5]> = (1..cc.n)
        .map(|i| cc.stats[i])
        .filter(|st| st[4] >= 8)
        .collect();
    if comps.is_empty() {
        return vec![];
    }
    let hmax = comps.iter().map(|c| c[3]).max().unwrap() as f64;
    let mut comps: Vec<[i64; 5]> = comps
        .into_iter()
        .filter(|c| c[3] as f64 >= 0.55 * hmax)
        .collect();
    comps.sort_by_key(|c| c[0]);
    comps
        .iter()
        .map(|c| {
            let (x, y, w, h) = (c[0] as usize, c[1] as usize, c[2] as usize, c[3] as usize);
            resize_f32(&cc.fg_box(x, y, w, h), w, h, 12, 18, Interp::Linear)
        })
        .collect()
}

/// '+N' -> N, or None.
pub fn read_popup(patch: &Image, t: &PopTemplates, min_score: f32) -> Option<i64> {
    let mut s = String::new();
    for gl in glyphs(patch) {
        let mut best: (f32, char) = (0.0, '?');
        for (ch, tm) in &t.0 {
            let mad: f32 =
                gl.iter().zip(tm).map(|(a, b)| (a - b).abs()).sum::<f32>() / gl.len() as f32;
            let cand = (1.0 - mad, *ch);
            if cand.0 > best.0 || (cand.0 == best.0 && cand.1 > best.1) {
                best = cand;
            }
        }
        s.push(if best.0 >= min_score { best.1 } else { '?' });
    }
    let rest = s.strip_prefix('+')?;
    let digits: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .take(3)
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

#[derive(Clone, Debug)]
pub struct Popup {
    pub t: f64,
    pub x: f64,
    pub y: f64,
    pub value: i64,
    pub used: bool,
}

/// New gold blobs vs a few frames back -> '+N' popups (analysis px).
pub struct Popups {
    s: f64,
    back: usize,
    hist: Vec<Image>,
    pub found: Vec<Popup>,
    min_score: f32,
}

impl Popups {
    pub fn new(s: f64, back: usize, min_score: f32) -> Self {
        Self {
            s,
            back,
            hist: Vec::new(),
            found: Vec::new(),
            min_score,
        }
    }

    pub fn step(
        &mut self,
        t: f64,
        img: &Image,
        exclude: Option<[f64; 4]>,
        tpl: &PopTemplates,
    ) -> usize {
        let s = self.s;
        let small = resize_u8(img, img.w / 2, img.h / 2, Interp::Nearest, None);
        let hs = s / 2.0;
        let ex = exclude.map(|e| [e[0] / 2.0, e[1] / 2.0, e[2] / 2.0, e[3] / 2.0]);
        let gm = gold_mask(&small, hs, ex);
        self.hist.push(gm.clone());
        if self.hist.len() > self.back + 1 {
            self.hist.remove(0);
        }
        let mut new = 0;
        if self.hist.len() > self.back {
            let base = dilate(&self.hist[0], 7);
            let mut fresh = gm.clone();
            for (f, b) in fresh.data.iter_mut().zip(&base.data) {
                *f &= 1 - *b;
            }
            let nz = fresh.data.iter().filter(|&&v| v != 0).count() as f64;
            if nz >= 15.0 * hs * hs * 4.0 {
                let cc = components(&dilate(&fresh, 5));
                for st in &cc.stats[1..cc.n] {
                    let (x, y, w, h) = (st[0] * 2, st[1] * 2, st[2] * 2, st[3] * 2);
                    let fsum: u64 = {
                        let (ya, yb) = ((y / 2) as usize, (((y + h) / 2) as usize).min(fresh.h));
                        let (xa, xb) = ((x / 2) as usize, (((x + w) / 2) as usize).min(fresh.w));
                        let mut sm = 0u64;
                        for yy in ya..yb {
                            for xx in xa..xb {
                                sm += fresh.data[yy * fresh.w + xx] as u64;
                            }
                        }
                        sm
                    };
                    let (wf, hf) = (w as f64, h as f64);
                    if ((fsum * 4) as f64) < 60.0 * s * s
                        || !((25.0 * s..=140.0 * s).contains(&wf)
                            && (18.0 * s..=60.0 * s).contains(&hf))
                        || wf > 3.0 * hf + 40.0 * s
                    {
                        continue;
                    }
                    let (cx, cy) = (x as f64 + wf / 2.0, y as f64 + hf / 2.0);
                    if self.found.iter().any(|f| {
                        (f.t - t).abs() < 0.5
                            && (f.x - cx).abs() < 25.0 * s
                            && (f.y - cy).abs() < 25.0 * s
                    }) {
                        continue;
                    }
                    let pad = pint(6.0 * s);
                    let mut patch =
                        img.crop((x - pad).max(0), (y - pad).max(0), x + w + pad, y + h + pad);
                    if patch.is_empty() {
                        continue;
                    }
                    if s != 1.0 {
                        let f = 1.0 / s;
                        let (dw, dh) = (
                            (patch.w as f64 * f).round() as usize,
                            (patch.h as f64 * f).round() as usize,
                        );
                        patch = resize_u8(&patch, dw, dh, Interp::Cubic, Some((s, s)));
                    }
                    if let Some(v) = read_popup(&patch, tpl, self.min_score).filter(|&v| v >= 10) {
                        self.found.push(Popup {
                            t,
                            x: cx,
                            y: cy,
                            value: v,
                            used: false,
                        });
                        new += 1;
                    }
                }
            }
        }
        self.found.retain(|f| t - f.t < 3.0);
        new
    }
}

/// Ticks of the HUD CS counter: its digits changed and stayed changed for 2 frames (at 15 fps).
pub struct CsCounter {
    s: f64,
    cur: Option<Vec<bool>>,
    pend: usize,
    pub ticks: Vec<f64>,
    cs_box: (f64, f64, f64, f64),
}

impl CsCounter {
    pub fn new(s: f64, cs_box: (f64, f64, f64, f64)) -> Self {
        Self {
            s,
            cur: None,
            pend: 0,
            ticks: Vec::new(),
            cs_box,
        }
    }

    pub fn step(&mut self, t: f64, img: &Image) -> bool {
        let r = |v: f64| round_int(v * self.s);
        let (x0, y0, x1, y1) = (
            r(self.cs_box.0),
            r(self.cs_box.1),
            r(self.cs_box.2),
            r(self.cs_box.3),
        );
        let a = img.crop(x0, y0, x1, y1);
        let m: Vec<bool> = a
            .data
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| p[2] > 120 && p[1] > 110 && p[2] as i16 - p[0] as i16 > 50)
            .collect();
        let Some(cur) = &self.cur else {
            self.cur = Some(m);
            return false;
        };
        let diff = m.iter().zip(cur).filter(|(a, b)| a != b).count() as f64;
        if diff > 25.0 * self.s * self.s {
            self.pend += 1;
            if self.pend >= 2 {
                self.cur = Some(m);
                self.pend = 0;
                self.ticks.push(t - 1.0 / 15.0);
                if self.ticks.len() > 20 {
                    self.ticks.drain(..self.ticks.len() - 20);
                }
                return true;
            }
        } else {
            self.pend = 0;
        }
        false
    }
}

/// What a vanished bar was: "last_hit", "support", "missed" or None.
pub fn verdict(
    last_fill: f64,
    max_fill: f64,
    popup: Option<i64>,
    tick: bool,
    near_player: bool,
    killable_fill: Option<f64>,
    low_fill: f64,
) -> Option<&'static str> {
    if let Some(v) = popup {
        if tick {
            if killable_fill.is_some_and(|k| last_fill > k * 1.15)
                && minion_kind(v) != Some("siege")
            {
                return Some("support");
            }
            return Some("last_hit");
        }
    }
    if popup.is_none() && last_fill <= low_fill && max_fill - last_fill >= 0.1 && near_player {
        return Some("missed");
    }
    None
}

#[derive(Clone, Debug)]
struct Death {
    id: usize,
    state: &'static str,
    f: Frame,
    t: f64,
    low_conf: bool,
    kind: Option<&'static str>,
}

/// The loaded data of the minion layers (load once, share across sessions).
pub struct MinionAssets {
    pub oa: OwnAttacks,
    pub types: Option<TypeModel>,
    pub pops: PopTemplates,
}

impl MinionAssets {
    /// `tools`: the repo's tools folder. The type kNN is optional (a missing file leaves types out).
    pub fn load(tools: &Path, set: &MinionSettings) -> Result<Self> {
        let assets = crate::engine::live_dir().join("assets");
        let types = match TypeModel::load(&assets.join("minion_types.json"), set.knn_k) {
            Ok(t) => Some(t),
            Err(e) => {
                log::info!("live overlay: minion types: {e:#}");
                None
            }
        };
        Ok(Self {
            oa: OwnAttacks::load(tools)?,
            types,
            pops: PopTemplates::load(&assets.join("pop_templates.json"))?,
        })
    }
}

/// Last-hit counts for the session's final status line.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct LastHitStats {
    pub last_hit: usize,
    pub support: usize,
    pub missed: usize,
}

/// The minion layers for one session: step() per analysed frame returns minion units.
pub struct LastHits {
    s: f64,
    scale: f64,
    game_start: f64,
    champ: String,
    attack_range: Option<f64>,
    pub set: LastHitSettings,
    pub mset: MinionSettings,
    bars: BarTracker,
    pops: Popups,
    cs: CsCounter,
    missiles: mn::Missiles,
    mem: HashMap<usize, MinionState>,
    pending: Vec<Track>,
    deaths: Vec<Death>,
    pub ad: Option<i64>,
    pub stats: LastHitStats,
}

impl LastHits {
    pub fn new(
        s: f64,
        scale: f64,
        game_start_s: f64,
        champ: &str,
        attack_range: Option<f64>,
        set: LastHitSettings,
        mset: MinionSettings,
    ) -> Self {
        Self {
            s,
            scale,
            game_start: game_start_s,
            champ: champ.to_string(),
            attack_range,
            bars: BarTracker::new(s, set.bar_max_miss),
            pops: Popups::new(s, set.popup_back, set.pop_min_score),
            cs: CsCounter::new(s, set.cs_box),
            missiles: mn::Missiles::new(s),
            set,
            mset,
            mem: HashMap::new(),
            pending: Vec::new(),
            deaths: Vec::new(),
            ad: None,
            stats: LastHitStats::default(),
        }
    }

    /// One analysed frame. `cam`: the camera pan in analysis px; `to_ground`: the camera model;
    /// `stats`: PlayerStats.current(game t) or None.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        assets: &MinionAssets,
        t: f64,
        img: &Image,
        cam: (f64, f64),
        player_feet: Option<(f64, f64)>,
        player_bar: Option<[f64; 4]>,
        ad: Option<i64>,
        stats: Option<Stats>,
        stats_set: &StatsSettings,
        to_ground: &dyn Fn(f64, f64) -> (f64, f64),
    ) -> Vec<Value> {
        if ad.is_some_and(|a| a != 0) {
            self.ad = ad;
        }
        let s = self.s;
        let game_t = t - self.game_start;
        let bars = minion_bars(img, s);
        let (seen, ended) = self.bars.step(t, &bars, cam);
        self.pops.step(t, img, player_bar, &assets.pops);
        self.cs.step(t, img);
        let st = stats.or_else(|| {
            self.ad.map(|a| Stats {
                ad: a as f64,
                attack_speed: stats_set.default_as,
                crit: 0.0,
                items: vec![],
                source: "panel",
                level: None,
                panel_ad: None,
            })
        });
        let kill_fill = st.as_ref().map(|st| {
            st.ad * (1.0 + st.crit)
                / ps::minion_max_hp(&assets.oa, Some("melee"), game_t, stats_set)
        });

        // types, fill history, missiles in flight
        let mut bodies: Vec<(usize, f64, f64)> = Vec::new();
        for &i in &seen {
            let tr = &self.bars.live[i];
            let fr = *tr.f.last().unwrap();
            let m = self
                .mem
                .entry(tr.id)
                .or_insert_with(|| MinionState::new(game_t, &self.mset));
            m.push(t, fill_of(&fr));
            if let Some(types) = &assets.types {
                if m.vote.fixed.is_none() && t - m.vote.last_t >= self.mset.crop_every_s {
                    if let Some(c) = mn::body_crop(img, &[fr[1], fr[2], fr[3], fr[4], fr[5]], s) {
                        m.vote.add(types.predict(&mn::type_feat(&c)));
                        m.vote.last_t = t;
                    }
                }
            }
            bodies.push((tr.id, fr[1] + fr[5] / 2.0, fr[2] + self.mset.body_dy * s));
        }
        let flying = self.missiles.step(t, &mn::missile_blobs(img, s));
        let hits = mn::impacts(&flying, &bodies, t, s);
        let dmg = mn::caster_damage(game_t, &self.mset);

        for tr in ended {
            if tr.f.len() >= 3 {
                self.pending.push(tr);
            }
        }
        let mut still = Vec::new();
        for tr in std::mem::take(&mut self.pending) {
            let last = *tr.f.last().unwrap();
            if t - last[0] < self.set.decide_after_s {
                still.push(tr);
                continue;
            }
            let cx = last[1] + last[5] / 2.0 - last[6] + cam.0;
            let cy = last[2] - last[7] + cam.1;
            let pw = self.set.pop_window_s;
            let pop = self
                .pops
                .found
                .iter_mut()
                .filter(|p| {
                    !p.used
                        && (p.t - last[0]).abs() <= pw
                        && (p.x - cx).abs() < 140.0 * s
                        && -40.0 * s < cy - p.y
                        && cy - p.y < 200.0 * s
                })
                .fold(None::<&mut Popup>, |b, p| match b {
                    Some(b) if (b.t - last[0]).abs() <= (p.t - last[0]).abs() => Some(b),
                    _ => Some(p),
                });
            let tick = self.cs.ticks.iter().any(|k| (k - last[0]).abs() <= pw);
            let near = player_feet
                .is_some_and(|f| (f.0 - cx).hypot(f.1 - cy) < self.set.near_player_px * s);
            let pv = pop.as_ref().map(|p| p.value);
            let v = verdict(
                fill_of(&last),
                tr.max_fill,
                pv,
                tick,
                near,
                kill_fill,
                self.set.low_fill,
            );
            if let Some(p) = pop {
                p.used = true;
            }
            let m = self.mem.remove(&tr.id);
            if let Some(v) = v {
                match v {
                    "last_hit" => self.stats.last_hit += 1,
                    "support" => self.stats.support += 1,
                    _ => self.stats.missed += 1,
                }
                self.deaths.push(Death {
                    id: tr.id,
                    state: v,
                    f: last,
                    t: last[0],
                    low_conf: v != "last_hit",
                    kind: m.and_then(|m| m.vote.kind()),
                });
            }
        }
        self.pending = still;
        let hold = self.set.death_hold_s;
        self.deaths.retain(|d| t - d.t <= hold);

        // dies next and hit now
        let pg = player_feet.map(|f| to_ground(f.0, f.1));
        let mut preds: Vec<(usize, Option<f64>)> = Vec::new();
        let mut info: Vec<(usize, Frame, f64, Option<&'static str>, bool)> = Vec::new();
        let mut dbg: HashMap<usize, Value> = HashMap::new();
        for &i in &seen {
            let tr = &self.bars.live[i];
            let fr = *tr.f.last().unwrap();
            let m = &self.mem[&tr.id];
            let kind = m.vote.kind();
            let fill = fill_of(&fr);
            let max_hp = ps::minion_max_hp(&assets.oa, kind, m.first, stats_set);
            let mut fut: Vec<f64> = hits
                .get(&tr.id)
                .map(|v| v.iter().copied().filter(|&x| x > t).collect())
                .unwrap_or_default();
            fut.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let (pred, _) = mn::predict_death(fill, &fut, &m.hist, t, dmg / max_hp, &self.mset);
            preds.push((tr.id, if tr.f.len() >= 3 { pred } else { None }));
            let mut killable = false;
            if let (Some(st), Some(pg)) = (&st, pg) {
                if tr.f.len() >= 3 && fill > 0.0 {
                    let (bx, by) = (fr[1] + fr[5] / 2.0, fr[2] + self.mset.body_dy * s);
                    let g = to_ground(bx, by);
                    let d = (g.0 - pg.0).hypot(g.1 - pg.1);
                    let incoming: Vec<(f64, f64)> = fut.iter().map(|&x| (x, dmg)).collect();
                    let r = ps::can_kill(
                        &assets.oa,
                        &self.champ,
                        t,
                        fill,
                        kind,
                        m.first,
                        d,
                        st,
                        &incoming,
                        self.attack_range,
                        stats_set,
                    );
                    killable = r.kill;
                    if fill < 0.5 {
                        dbg.insert(
                            tr.id,
                            json!({"d": round_int(d), "dmg": round_int(r.damage), "hp": round_int(r.hp),
                                   "first": r.dies_before.is_some()}),
                        );
                    }
                }
            }
            info.push((tr.id, fr, fill, kind, killable));
        }
        let nxt = mn::rank_next(&preds, t, &self.mset);

        let sc = self.scale;
        let mut units = Vec::new();
        for (id, fr, fill, kind, killable) in info {
            let mut u = unit(
                id,
                &fr,
                fr[1],
                fr[2],
                fill,
                if killable { Some("hitnow") } else { None },
                sc,
            );
            if nxt.contains(&id) {
                let p = preds.iter().find(|p| p.0 == id).and_then(|p| p.1).unwrap();
                u.insert("next".into(), json!(true));
                u.insert("dies_in".into(), json!(round_to(p - t, 2)));
            }
            if let Some(d) = dbg.remove(&id) {
                u.insert("hn".into(), d);
            }
            let fixed = self.mem[&id].vote.fixed.is_some();
            if let Some(k) = kind {
                u.insert("type".into(), json!(k));
                if !fixed {
                    u.insert("type_low_conf".into(), json!(true));
                }
            }
            if killable && !fixed {
                u.insert("low_conf".into(), json!(true));
            }
            units.push(Value::Object(u));
        }
        for d in &self.deaths {
            let fr = d.f;
            let (x, y) = (fr[1] - fr[6] + cam.0, fr[2] - fr[7] + cam.1);
            let mut u = unit(d.id, &fr, x, y, 0.0, Some(d.state), sc);
            u.insert("since".into(), json!(round_to(t - d.t, 2)));
            if d.low_conf {
                u.insert("low_conf".into(), json!(true));
            }
            if let Some(k) = d.kind {
                u.insert("type".into(), json!(k));
            }
            match d.state {
                "last_hit" | "support" => {
                    u.insert("float".into(), json!("+1"));
                }
                "missed" => {
                    u.insert("float".into(), json!("-1"));
                }
                _ => {}
            }
            units.push(Value::Object(u));
        }
        units
    }
}

fn unit(
    tid: usize,
    fr: &Frame,
    x: f64,
    y: f64,
    fill: f64,
    state: Option<&str>,
    sc: f64,
) -> Map<String, Value> {
    let (cw, h) = (fr[5], fr[4]);
    let mut u = Map::new();
    u.insert("id".into(), json!(format!("m{tid}")));
    u.insert("kind".into(), json!("minion"));
    u.insert("team".into(), json!("enemy"));
    u.insert("name".into(), json!("minion"));
    u.insert(
        "bar".into(),
        json!([
            round_int(x * sc),
            round_int(y * sc),
            round_int((x + cw) * sc),
            round_int((y + h) * sc)
        ]),
    );
    u.insert("fill".into(), json!(round_to(fill, 3)));
    u.insert("state".into(), json!(state));
    u
}

/// live.py's minion job: the HUD reads (panel AD every `stats_every_s`, level and items) and the
/// last-hit step, for one session.
pub struct MinionLayer {
    pub lasthits: LastHits,
    pub pstats: PlayerStats,
    pub stats_set: StatsSettings,
    hud1440: Option<Image>,
    game_start: f64,
}

impl MinionLayer {
    /// s = analysis height / 1440, scale = source height / analysis height; `champ`: the player's
    /// Data Dragon id; `attack_range`: Data Dragon's, if known.
    pub fn new(
        assets: &MinionAssets,
        s: f64,
        scale: f64,
        game_start_s: f64,
        champ: &str,
        attack_range: Option<f64>,
    ) -> Self {
        let stats_set = StatsSettings::default();
        Self {
            lasthits: LastHits::new(
                s,
                scale,
                game_start_s,
                champ,
                attack_range,
                LastHitSettings::default(),
                MinionSettings::default(),
            ),
            pstats: PlayerStats::new(champ, &assets.oa, stats_set.clone()),
            stats_set,
            hud1440: None,
            game_start: game_start_s,
        }
    }

    /// minion_job(t, f, cam, feet, pb, hud): (minion units, the `player` readout when `hud` was given:
    /// Some(None) means "read, nothing known" and the frame's `player` key is dropped).
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        assets: &MinionAssets,
        t: f64,
        img: &Image,
        cam: (f64, f64),
        feet: Option<(f64, f64)>,
        player_bar: Option<[f64; 4]>,
        hud: Option<&Image>,
        to_ground: &dyn Fn(f64, f64) -> (f64, f64),
    ) -> (Vec<Value>, Option<Option<Value>>) {
        let mut player = None;
        if let Some(hud) = hud {
            let (hx, hy, hw, hh) = HUD_BAND;
            let cell = hud.crop(
                (AD_CELL.0 - hx) as i64,
                (AD_CELL.1 - hy) as i64,
                (AD_CELL.2 - hx) as i64,
                (AD_CELL.3 - hy) as i64,
            );
            let ad = assets
                .oa
                .read_number(&cell, 1.0, self.stats_set.digit_min_score);
            self.pstats.feed_panel(ad);
            if let Some(a) = ad.filter(|a| (20..=600).contains(a)) {
                self.lasthits.ad = Some(a);
            }
            let full = self
                .hud1440
                .get_or_insert_with(|| Image::new(2560, 1440, 3));
            let band = hud.crop(0, 0, hw as i64, hh as i64);
            full.paste(&band, hx, hy);
            self.pstats.feed_hud(&assets.oa, full);
            player = Some(ps::stats_readout(
                self.pstats
                    .current(&assets.oa, t - self.game_start)
                    .as_ref(),
            ));
        }
        let st = self.pstats.current(&assets.oa, t - self.game_start);
        let ad = self.lasthits.ad;
        let units = self.lasthits.step(
            assets,
            t,
            img,
            cam,
            feet,
            player_bar,
            ad,
            st,
            &self.stats_set,
            to_ground,
        );
        (units, player)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts() {
        assert_eq!(
            verdict(0.1, 0.9, Some(21), true, true, Some(0.2), 0.35),
            Some("last_hit")
        );
        assert_eq!(
            verdict(0.5, 0.9, Some(21), true, true, Some(0.2), 0.35),
            Some("support")
        );
        assert_eq!(
            verdict(0.5, 0.9, Some(60), true, true, Some(0.2), 0.35),
            Some("last_hit")
        );
        assert_eq!(
            verdict(0.2, 0.9, None, false, true, None, 0.35),
            Some("missed")
        );
        assert_eq!(verdict(0.2, 0.9, None, false, false, None, 0.35), None);
    }

    #[test]
    fn a_drawn_minion_bar_is_found() {
        // 1080p: s = 0.75; a bar 30 px red fill + dark rest, container 55 px, 3 px tall
        let mut img = Image::filled(1920, 1080, 3, 120);
        let (x0, y0) = (800usize, 500usize);
        for y in y0 - 1..y0 + 4 {
            for x in x0 - 1..x0 + 56 {
                let o = (y * 1920 + x) * 3;
                img.data[o..o + 3].copy_from_slice(&[10, 10, 10]);
            }
        }
        for y in y0..y0 + 3 {
            for x in x0..x0 + 30 {
                let o = (y * 1920 + x) * 3;
                img.data[o..o + 3].copy_from_slice(&[20, 30, 200]);
            }
        }
        let bars = minion_bars(&img, 0.75);
        assert_eq!(bars.len(), 1, "{bars:?}");
        assert_eq!(bars[0][0..4], [800, 500, 30, 3]);
        assert!((48..=60).contains(&bars[0][4]));
    }
}

/// Parity with tools/live on real frames: replays a fixture of live.py's minion jobs (inputs and
/// outputs, written by a script that wraps Analyzer.minion_job) on the same frames, decoded by the
/// same ffmpeg graph. `OVERSEER_MINION_FIXTURE=<jsonl> OVERSEER_MINION_START=290 cargo test --lib
/// live::lasthits::parity -- --ignored --nocapture`
#[cfg(test)]
mod parity {
    use super::*;
    use std::io::{BufRead, Read};
    use std::process::{Command, Stdio};

    const REC: &str = r"A:\Videos\league_recordings\2026-12-18_17-03 Ashe.mp4";
    const GAME_START: f64 = 76.5758429890625;

    fn to_ground(u: f64, v: f64) -> (f64, f64) {
        // tools/vision/camera_calib.json at 1920 x 1080
        let (w, h) = (1920.0, 1080.0);
        let th = 56.004f64.to_radians();
        let f = (h / 2.0) / (39.935f64.to_radians() / 2.0).tan();
        let k = 0.8713 * h / 1440.0;
        let d = f / k;
        let a = (u - w / 2.0) / f;
        let b = -(v - h / 2.0) / f;
        let z = b * d / (th.sin() - b * th.cos());
        (a * (d + z * th.cos()), z)
    }

    #[test]
    #[ignore]
    fn minion_layer_matches_python() {
        let Ok(fx) = std::env::var("OVERSEER_MINION_FIXTURE") else {
            eprintln!("set OVERSEER_MINION_FIXTURE");
            return;
        };
        let start: f64 = std::env::var("OVERSEER_MINION_START")
            .map(|v| v.parse().unwrap())
            .unwrap_or(290.0);
        let rows: Vec<Value> = std::io::BufReader::new(std::fs::File::open(fx).unwrap())
            .lines()
            .map(|l| serde_json::from_str(&l.unwrap()).unwrap())
            .collect();
        let tools = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("tools");
        let assets = MinionAssets::load(&tools, &MinionSettings::default()).unwrap();
        let mut layer = MinionLayer::new(
            &assets,
            0.75,
            1440.0 / 1080.0,
            GAME_START,
            "Ashe",
            Some(600.0),
        );
        let vf = "fps=30.0,split=3[a][b][c];[a]scale=1920:1080[m];[b]crop=992:144:640:1288,scale=992:144,pad=992:560[hud];[c]crop=560:560:2000:880,scale=560:560,pad=560:560[mm];[hud][mm]hstack=inputs=2,pad=1920:560[band];[m][band]vstack";
        let mut ff = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-threads",
                "2",
                "-ss",
                &format!("{start:.3}"),
                "-i",
                REC,
                "-an",
            ])
            .args([
                "-filter_complex",
                vf,
                "-pix_fmt",
                "bgr24",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = ff.stdout.take().unwrap();
        let (w, h, band) = (1920usize, 1080usize, 560usize);
        let mut buf = vec![0u8; w * (h + band) * 3];
        let (mut n, mut ri) = (0usize, 0usize);
        let (mut frames, mut same_states, mut same_types, mut same_players, mut players) =
            (0, 0, 0, 0, 0);
        let (mut units_py, mut units_rs, mut fill_bad) = (0, 0, 0);
        let mut first_diffs = 0;
        let (mut busy, mut same_json, mut json_diffs) = (0.0, 0usize, 0usize);
        while ri < rows.len() && out.read_exact(&mut buf).is_ok() {
            let t = start + n as f64 / 30.0;
            n += 1;
            let row = &rows[ri];
            if (row["t"].as_f64().unwrap() - t).abs() > 1e-6 {
                continue;
            }
            ri += 1;
            let f = Image::from_vec(w, h, 3, buf[..w * h * 3].to_vec());
            let hud = Image::from_vec(w, band, 3, buf[w * h * 3..].to_vec()).crop(0, 0, 992, 144);
            let p2 = |v: &Value| {
                v.as_array()
                    .map(|a| (a[0].as_f64().unwrap(), a[1].as_f64().unwrap()))
            };
            let cam = p2(&row["cam"]).unwrap();
            let feet = p2(&row["feet"]);
            let pb = row["pb"].as_array().map(|a| {
                let g = |i: usize| a[i].as_f64().unwrap();
                [g(0), g(1), g(2), g(3)]
            });
            let hud_now = row["hud"].as_bool().unwrap();
            let t0 = std::time::Instant::now();
            let (units, player) = layer.run(
                &assets,
                t,
                &f,
                cam,
                feet,
                pb,
                hud_now.then_some(&hud),
                &to_ground,
            );
            busy += t0.elapsed().as_secs_f64();
            frames += 1;
            let mut ja: Vec<String> = row["units"]
                .as_array()
                .unwrap()
                .iter()
                .map(|u| u.to_string())
                .collect();
            let mut jb: Vec<String> = units.iter().map(|u| u.to_string()).collect();
            ja.sort();
            jb.sort();
            if ja == jb {
                same_json += 1;
            } else if json_diffs < 3 {
                json_diffs += 1;
                eprintln!("json t {t:.3}:\n py {ja:?}\n rs {jb:?}");
            }
            let key = |u: &Value| {
                (
                    u["id"].as_str().unwrap().to_string(),
                    u["state"].as_str().map(str::to_string),
                    u.get("next").is_some(),
                )
            };
            let mut a: Vec<_> = row["units"].as_array().unwrap().iter().map(key).collect();
            let mut b: Vec<_> = units.iter().map(key).collect();
            a.sort();
            b.sort();
            units_py += a.len();
            units_rs += b.len();
            if a == b {
                same_states += 1;
            } else if first_diffs < 5 {
                first_diffs += 1;
                eprintln!("t {t:.3}: python {a:?}\n          rust   {b:?}");
            }
            let tkey = |u: &Value| {
                (
                    u["id"].as_str().unwrap().to_string(),
                    u.get("type").and_then(|v| v.as_str()).map(str::to_string),
                )
            };
            let mut ta: Vec<_> = row["units"].as_array().unwrap().iter().map(tkey).collect();
            let mut tb: Vec<_> = units.iter().map(tkey).collect();
            ta.sort();
            tb.sort();
            same_types += (ta == tb) as usize;
            for u in row["units"].as_array().unwrap() {
                if let Some(r) = units.iter().find(|v| v["id"] == u["id"]) {
                    let cw = (u["bar"][2].as_f64().unwrap() - u["bar"][0].as_f64().unwrap())
                        / (1440.0 / 1080.0);
                    let d = (u["fill"].as_f64().unwrap() - r["fill"].as_f64().unwrap()).abs() * cw;
                    fill_bad += (d > 1.0) as usize;
                }
            }
            if hud_now {
                players += 1;
                let pp = row["player"].clone();
                let rp = player.flatten().unwrap_or(Value::Null);
                if pp == rp {
                    same_players += 1;
                } else {
                    eprintln!("t {t:.3}: player python {pp} rust {rp}");
                }
            }
        }
        let _ = ff.kill();
        let _ = ff.wait();
        eprintln!(
            "frames {frames}: states+next identical {same_states} ({:.1} %), types identical {same_types} ({:.1} %), \
             player {same_players}/{players}; units python {units_py} rust {units_rs}; fills off by > 1 px {fill_bad}; \
             last hits python-side see fixture, rust {:?}",
            100.0 * same_states as f64 / frames as f64,
            100.0 * same_types as f64 / frames as f64,
            layer.lasthits.stats
        );
        eprintln!(
            "units JSON identical on {same_json} frames; {:.1} ms per minion step",
            busy * 1000.0 / frames as f64
        );
        assert_eq!(frames, rows.len());
        assert!(same_states as f64 >= 0.98 * frames as f64);
        assert!(same_types as f64 >= 0.98 * frames as f64);
    }
}
