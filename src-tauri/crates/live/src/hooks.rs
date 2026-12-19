//! Hooks layer: enemy skillshot casts seen on video by the trained cast detectors (tools/live/hooks.py).
//!
//! A detector is one model per champion and ability in the castdet folder: `<champion>_<key>.onnx`
//! with `<champion>_<key>.json` beside it (thresholds, timing, feature list, missile hue band), both
//! written by tools/vision/src/castdet/export_onnx.py; a new pair is all a new champion needs. Per
//! 15 Hz sample: ring + blob features around the caster (castfeat.rs) -> the model scores the centre
//! of a +-4 sample window -> smoothed -> a run above the threshold is one cast at peak - peak_at + shift.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use ort::session::Session;
use serde::{Deserialize, Serialize};

use super::castfeat;
use super::image::Image;
use super::onnx;

pub const RATE_HZ: f64 = 15.0;
pub const MERGE_S: f64 = 2.0;
pub const STUN_MATCH_S: f64 = 1.5;

/// A detector's settings (the JSON beside its model).
#[derive(Clone, Debug, Deserialize)]
pub struct CastMeta {
    pub thr: f64,
    #[serde(default)]
    pub shift: f64,
    pub peak_at: f64,
    pub smooth: usize,
    pub offs: Vec<i32>,
    pub feats: Vec<String>,
    pub dim: usize,
    pub band: Option<[u8; 2]>,
}

/// A finished cast: the time it was thrown (recording s), the peak smoothed probability, samples in the run.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Cast {
    pub t: f64,
    pub peak: f64,
    pub n: usize,
}

struct Run {
    last: f64,
    peak: f64,
    peak_t: f64,
    n: usize,
}

/// Smoothed probabilities in, casts out when a run is over (hooks.CastEvents).
pub struct CastEvents {
    pub thr: f64,
    pub peak_at: f64,
    pub shift: f64,
    smooth: usize,
    buf: VecDeque<f64>,
    run: Option<Run>,
}

impl CastEvents {
    pub fn new(thr: f64, peak_at: f64, shift: f64, smooth: usize) -> Self {
        Self {
            thr,
            peak_at,
            shift,
            smooth: smooth.max(1),
            buf: VecDeque::new(),
            run: None,
        }
    }

    pub fn feed(&mut self, t: f64, p: f64) -> Option<Cast> {
        if self.buf.len() == self.smooth {
            self.buf.pop_front();
        }
        self.buf.push_back(p);
        let ps = self.buf.iter().sum::<f64>() / self.smooth as f64;
        let mut out = None;
        if ps >= self.thr {
            match &mut self.run {
                Some(r) if t - r.last <= MERGE_S => {
                    r.last = t;
                    r.n += 1;
                    if ps > r.peak {
                        r.peak = ps;
                        r.peak_t = t;
                    }
                }
                _ => {
                    out = self.close();
                    self.run = Some(Run {
                        last: t,
                        peak: ps,
                        peak_t: t,
                        n: 1,
                    });
                }
            }
        } else if self.run.as_ref().is_some_and(|r| t - r.last > MERGE_S) {
            out = self.close();
        }
        out
    }

    fn close(&mut self) -> Option<Cast> {
        let r = self.run.take()?;
        Some(Cast {
            t: round_to(r.peak_t - self.peak_at + self.shift, 2),
            peak: round_to(r.peak, 3),
            n: r.n,
        })
    }

    /// End of a session: the open run, if any.
    pub fn flush(&mut self) -> Option<Cast> {
        self.close()
    }

    /// Start over (a seek).
    pub fn reset(&mut self) {
        self.buf.clear();
        self.run = None;
    }
}

/// One champion's ability (hooks.CastDetector).
pub struct CastDetector {
    pub champion: String,
    pub key: String,
    pub meta: CastMeta,
    session: Session,
    half: usize,
    pub events: CastEvents,
    /// (t, features or None) of the last 2 * half + 1 samples
    pub rows: VecDeque<(f64, Option<Vec<f32>>)>,
}

impl CastDetector {
    pub fn load(
        champion: &str,
        key: &str,
        model: &Path,
        prefer: onnx::Prefer,
        threads: usize,
    ) -> Result<Self> {
        let meta_path = model.with_extension("json");
        let meta: CastMeta = serde_json::from_str(
            &std::fs::read_to_string(&meta_path)
                .with_context(|| format!("reading {}", meta_path.display()))?,
        )
        .with_context(|| format!("parsing {}", meta_path.display()))?;
        let (session, _) = onnx::session(model, prefer, threads)?;
        let half = meta.offs.len() / 2;
        let events = CastEvents::new(meta.thr, meta.peak_at, meta.shift, meta.smooth);
        Ok(Self {
            champion: champion.to_string(),
            key: key.to_string(),
            meta,
            session,
            half,
            events,
            rows: VecDeque::new(),
        })
    }

    /// Whether `features` can run (blob features need the hue band).
    pub fn usable(&self) -> bool {
        self.meta.band.is_some() || !self.meta.feats.iter().any(|f| f == "blob")
    }

    /// The sample's features: the caster's body centre is 90 px (1440p) above his feet.
    pub fn features(
        &self,
        frame: &Image,
        prev: Option<&Image>,
        feet: (f64, f64),
        s: f64,
    ) -> Vec<f32> {
        features_with(&self.meta, frame, prev, feet, s)
    }

    /// A sample's features (None: no caster); scores the sample `half` back once its window is full.
    pub fn push(&mut self, t: f64, f: Option<Vec<f32>>) -> Result<Option<Cast>> {
        let k = 2 * self.half + 1;
        if self.rows.len() == k {
            self.rows.pop_front();
        }
        self.rows.push_back((t, f));
        if self.rows.len() < k {
            return Ok(None);
        }
        let (tc, has) = (self.rows[self.half].0, self.rows[self.half].1.is_some());
        let p = if has { self.score()? } else { 0.0 };
        Ok(self.events.feed(tc, p))
    }

    /// The model's probability for the centre of the current window.
    fn score(&mut self) -> Result<f64> {
        let (k, d) = (self.rows.len(), self.meta.dim);
        let mut feats = vec![0f32; k * d];
        let mut mask = vec![0f32; k];
        for (i, (_, f)) in self.rows.iter().enumerate() {
            if let Some(f) = f {
                if f.len() != d {
                    return Err(anyhow!("{} features, the model wants {d}", f.len()));
                }
                feats[i * d..(i + 1) * d].copy_from_slice(f);
                mask[i] = 1.0;
            }
        }
        let feats = ort::value::Tensor::from_array(([k, d], feats)).map_err(|e| anyhow!("{e}"))?;
        let mask = ort::value::Tensor::from_array(([k], mask)).map_err(|e| anyhow!("{e}"))?;
        let out = self
            .session
            .run(ort::inputs!["feats" => feats, "mask" => mask])
            .map_err(|e| anyhow!("{e}"))?;
        let (_, p) = out[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("{e}"))?;
        Ok(p.first().copied().unwrap_or(0.0) as f64)
    }

    /// Start over (a seek): no window, no open run.
    pub fn reset(&mut self) {
        self.rows.clear();
        self.events.reset();
    }
}

/// The models in `dir`: (champion id lower case, key upper case, model path), sorted.
pub fn available_models(dir: &Path) -> Vec<(String, String, PathBuf)> {
    let mut found = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return found;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("onnx")
            || !p.with_extension("json").is_file()
        {
            continue;
        }
        let Some(stem) = p.file_stem().and_then(|x| x.to_str()) else {
            continue;
        };
        let Some((champ, key)) = stem.rsplit_once('_') else {
            continue;
        };
        found.push((champ.to_lowercase(), key.to_uppercase(), p.clone()));
    }
    found.sort();
    found
}

/// A detector's features from its settings alone (so a worker thread can make them without the
/// detector).
pub fn features_with(
    meta: &CastMeta,
    frame: &Image,
    prev: Option<&Image>,
    feet: (f64, f64),
    s: f64,
) -> Vec<f32> {
    let (cx, cy) = (feet.0, feet.1 - 90.0 * s);
    let mut out = Vec::with_capacity(meta.dim);
    for name in &meta.feats {
        match name.as_str() {
            "ring2" => out.extend(castfeat::ring_feats(frame, prev, cx, cy, s)),
            "blob" => {
                let b = meta.band.unwrap_or([0, 0]);
                out.extend(castfeat::blob_feats(frame, prev, cx, cy, s, (b[0], b[1])))
            }
            _ => {}
        }
    }
    out
}

/// Detectors for the lane enemies that have a model. `champ_id`: display name -> Data Dragon id.
pub fn detectors_for(
    enemies: &[Option<&str>],
    champ_id: impl Fn(&str) -> String,
    dir: &Path,
    prefer: onnx::Prefer,
    threads: usize,
) -> Vec<CastDetector> {
    let models = available_models(dir);
    let mut out = Vec::new();
    for name in enemies.iter().flatten() {
        let cid = champ_id(name).to_lowercase();
        for (c, key, path) in &models {
            if *c == cid {
                match CastDetector::load(name, key, path, prefer, threads) {
                    Ok(d) => out.push(d),
                    Err(e) => log::warn!("cast detector {}: {e:#}", path.display()),
                }
            }
        }
    }
    out
}

/// A cast already found (the overlay's `casts` list entries).
pub struct KnownCast<'a> {
    pub champion: &'a str,
    pub key: &'a str,
    pub t: f64,
}

/// Whether a stun-derived throw at `stun_t` is new (no detected cast of that ability within 1.5 s).
pub fn merge_stun<'a>(
    casts: impl IntoIterator<Item = KnownCast<'a>>,
    stun_t: f64,
    champion: &str,
    key: &str,
) -> bool {
    !casts
        .into_iter()
        .any(|c| c.champion == champion && c.key == key && (c.t - stun_t).abs() < STUN_MATCH_S)
}

/// Python's round(x, n) for the values the overlay prints.
pub fn round_to(x: f64, n: i32) -> f64 {
    let k = 10f64.powi(n);
    (x * k).round_ties_even() / k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_above_threshold_is_one_cast_at_its_peak() {
        let mut ev = CastEvents::new(0.5, 0.8, -0.1, 3);
        let mut casts = Vec::new();
        let ps = [0.0, 0.9, 0.9, 0.9, 0.95, 0.2, 0.0, 0.0, 0.0];
        for (i, p) in ps.iter().enumerate() {
            casts.extend(ev.feed(10.0 + i as f64 / 15.0, *p));
        }
        assert!(casts.is_empty(), "still open within MERGE_S");
        assert!(ev.feed(13.0, 0.0).is_some());
        assert!(ev.flush().is_none());
    }

    #[test]
    fn stun_hooks_merge_with_a_detected_cast_nearby() {
        let c = || {
            [KnownCast {
                champion: "Thresh",
                key: "Q",
                t: 100.0,
            }]
        };
        assert!(!merge_stun(c(), 101.0, "Thresh", "Q"));
        assert!(merge_stun(c(), 102.0, "Thresh", "Q"));
        assert!(merge_stun(c(), 100.0, "Thresh", "W"));
    }
}

/// Parity with the Python cast detector on the Ashe recording (Thresh Q; reference from scratchpad
/// f3/dump_py.py). `cargo test --lib live::hooks::parity -- --ignored --nocapture`
#[cfg(test)]
mod parity {
    use super::*;
    use crate::minimap::parity::{dump_dir, frames, gpu, root};
    use std::collections::HashMap;

    #[test]
    #[ignore]
    fn thresh_q_features_and_casts_match_python() {
        gpu();
        let refd: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dump_dir().join("hooks.json")).unwrap())
                .unwrap();
        let samples = refd["samples"].as_array().unwrap();
        let start = 370.0;
        let model = root().join("tools/vision/out/castdet/thresh_q.onnx");
        let mut det = CastDetector::load("Thresh", "Q", &model, onnx::Prefer::Cuda, 2).unwrap();
        let mut det_py = CastDetector::load("Thresh", "Q", &model, onnx::Prefer::Cpu, 2).unwrap();
        // frame index of every sample time, and which earlier sample is its prev
        let idx = |t: f64| ((t - start) * 30.0).round() as usize;
        let want: HashMap<usize, usize> = samples
            .iter()
            .enumerate()
            .map(|(k, s)| (idx(s["t"].as_f64().unwrap()), k))
            .collect();
        let mut feats: Vec<Option<Vec<f32>>> = vec![None; samples.len()];
        let mut prev: Option<Image> = None;
        let (mut worst, mut worst_rel, mut n, mut ms) = (0f32, 0f32, 0, 0f64);
        frames("fps=30,scale=1920:1080", 1920, 1080, start, 60.0, |i, f| {
            let Some(&k) = want.get(&i) else { return };
            let s = &samples[k];
            if let (Some(py), Some(feet)) = (s["f"].as_array(), s["feet"].as_array()) {
                let feet = (feet[0].as_f64().unwrap(), feet[1].as_f64().unwrap());
                let t0 = std::time::Instant::now();
                let ff = det.features(&f, prev.as_ref(), feet, 0.75);
                ms += t0.elapsed().as_secs_f64() * 1000.0;
                n += 1;
                for (a, b) in ff.iter().zip(py) {
                    let b = b.as_f64().unwrap() as f32;
                    worst = worst.max((a - b).abs());
                    worst_rel = worst_rel.max((a - b).abs() / b.abs().max(1.0));
                }
                feats[k] = Some(ff);
            }
            prev = Some(f);
        });
        // the same presence pattern as Python (skipped samples stay None), Rust features vs Python's
        let (mut casts_rs, mut casts_py) = (Vec::new(), Vec::new());
        for (k, s) in samples.iter().enumerate() {
            let t = s["t"].as_f64().unwrap();
            let pyf: Option<Vec<f32>> = s["f"]
                .as_array()
                .map(|v| v.iter().map(|x| x.as_f64().unwrap() as f32).collect());
            casts_rs.extend(det.push(t, feats[k].clone()).unwrap());
            casts_py.extend(det_py.push(t, pyf).unwrap());
        }
        casts_rs.extend(det.events.flush());
        casts_py.extend(det_py.events.flush());
        let want_casts: Vec<f64> = samples
            .iter()
            .filter_map(|s| s["cast"]["t"].as_f64())
            .collect();
        println!(
            "{n} samples with features ({:.1} ms each): worst |diff| {worst:.4}, worst relative {worst_rel:.4}\n\
             casts python {want_casts:?} (+ flush {})\n  rust features {:?}\n  python features in the rust model {:?}",
            ms / n.max(1) as f64,
            refd["flush"],
            casts_rs.iter().map(|c| (c.t, c.peak)).collect::<Vec<_>>(),
            casts_py.iter().map(|c| (c.t, c.peak)).collect::<Vec<_>>()
        );
        let close = |a: &[Cast]| {
            a.len() == want_casts.len()
                && a.iter()
                    .zip(&want_casts)
                    .all(|(c, w)| (c.t - w).abs() <= 1.0 / RATE_HZ + 1e-6)
        };
        assert!(close(&casts_py), "model parity");
        assert!(close(&casts_rs), "feature parity");
    }
}
