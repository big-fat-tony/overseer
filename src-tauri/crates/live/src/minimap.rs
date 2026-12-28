//! Minimap champion detector (tools/minimap/detector.py with its portrait CNN): a YOLO finds the
//! ally / enemy ringed icons on the 560x560 minimap (1440p size), the classifier names each one among
//! the game's ten champions, one icon per champion, greedy on the combined score.
//!
//! Models (tools/minimap/export_onnx.py): the icon YOLO and the portrait CNN, with the CNN's champion
//! list in the JSON beside it. The masked-NCC portrait matcher detector.py falls back to without a CNN
//! is not ported: the CNN is always there.

use std::path::Path;

use anyhow::{anyhow, Context, Result};
use ort::session::Session;
use serde::{Deserialize, Serialize};

use super::image::Image;
use super::onnx;
use super::yolo::{Nms, Yolo};

/// The minimap in a 1440p frame (x, y, w, h).
pub const CROP: (usize, usize, usize, usize) = (2000, 880, 560, 560);

/// tools/minimap/calib.json: world units -> crop px (`px = ax * x + bx`), and the icon size.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct Calib {
    pub ax: f64,
    pub bx: f64,
    pub ay: f64,
    pub by: f64,
    #[serde(default = "default_icon")]
    pub icon: f64,
}

fn default_icon() -> f64 {
    38.0
}

impl Default for Calib {
    /// common.DEFAULT_CAL
    fn default() -> Self {
        Self {
            ax: 0.034307,
            bx: 28.95,
            ay: -0.033403,
            by: 528.78,
            icon: 38.0,
        }
    }
}

impl Calib {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// common.to_world
    pub fn to_world(self, px: f64, py: f64) -> (f64, f64) {
        ((px - self.bx) / self.ax, (py - self.by) / self.ay)
    }
}

/// Thresholds (detector.py's defaults).
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct MinimapSettings {
    pub det_conf: f32,
    pub det_iou: f32,
    pub imgsz: usize,
    pub min_p: f64,
    pub min_conf: f64,
    /// a champion of the other ring's team keeps this share of its probability
    pub other_team: f64,
    /// follow each champion's icon over time: an icon where a champion was heading counts for
    /// it, one far from where it just was counts less, and through a stack it keeps its place
    pub track: bool,
}

/// A champion's icon over the last calls (crop px, px per call).
#[derive(Clone, Copy, Debug)]
struct IconTrack {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    /// calls since it was last seen
    missing: u32,
}

/// An icon this near (crop px) a champion's predicted place is taken to be it.
const TRACK_NEAR: f64 = 10.0;
/// calls a stacked icon keeps the champion hidden under it
const TRACK_HOLD: u32 = 3;

impl Default for MinimapSettings {
    fn default() -> Self {
        Self {
            det_conf: 0.25,
            // 0.6, not detector.py's 0.5: two icons 12-18 px apart overlap their 40 px boxes past 0.5, and NMS kept
            // one (held out per game, < 12 px apart: 67% -> 71% read, precision unchanged)
            det_iou: 0.6,
            imgsz: 576,
            min_p: 0.2,
            min_conf: 0.4,
            other_team: 0.3,
            track: false,
        }
    }
}

/// The portrait CNN that was trained last: `cls_<number of the game it learned from>.onnx`, and those
/// numbers go up with time.
fn portraits(runs: &Path) -> std::path::PathBuf {
    let files = std::fs::read_dir(runs).into_iter().flatten().flatten();
    let number = |name: &str| -> Option<u64> {
        name.strip_prefix("cls_")?
            .strip_suffix(".onnx")?
            .parse()
            .ok()
    };
    let newest = files
        .filter_map(|f| f.file_name().into_string().ok())
        .filter_map(|name| Some((number(&name)?, name)))
        .max();
    runs.join(newest.map_or("cls.onnx".into(), |(_, name)| name))
}

/// The detector's files: the icon YOLO, the portrait CNN (its champion list in the JSON beside it), and
/// tools/minimap/calib.json.
#[derive(Clone, Debug)]
pub struct MinimapModels {
    pub icons: std::path::PathBuf,
    pub portraits: std::path::PathBuf,
    pub calib: std::path::PathBuf,
}

impl MinimapModels {
    /// tools/minimap's files as live.py loads them (jungle.default_weights)
    pub fn in_tools(tools: &Path) -> Self {
        let mm = tools.join("minimap");
        Self {
            // icons_stack22: fine-tuned on 22 more games' stacked icons (overseer-training coach/jgcover_stacktrain.py;
            // held out per game: all champions' recall 86.0% -> 88.6%, precision 98.3% -> 98.3%). Rollback: drop
            // that line and icons_all (the 2-game model) is used again.
            icons: [
                mm.join("runs/icons_stack22/weights/best.onnx"),
                mm.join("runs/icons_all/weights/best.onnx"),
            ]
            .into_iter()
            .find(|p| p.exists())
            .unwrap_or_else(|| mm.join("runs/icons_all/weights/best.onnx")),
            portraits: portraits(&mm.join("runs")),
            calib: mm.join("calib.json"),
        }
    }
}

/// One named icon: map units (x, y), crop px (px, py), the combined confidence and its parts.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MmDet {
    pub champion: String,
    pub team: &'static str,
    pub x: f64,
    pub y: f64,
    pub px: f64,
    pub py: f64,
    pub conf: f64,
    pub det: f64,
    pub cls: f64,
}

/// An icon box from the YOLO: centre (crop px), class (0 ally, 1 enemy), confidence.
pub type IconBox = (f64, f64, usize, f64);

#[derive(Deserialize)]
struct ClsMeta {
    size: usize,
    pad_value: u8,
    mean: f32,
    std: f32,
    names: Vec<String>,
}

pub struct MinimapDetector {
    pub cal: Calib,
    pub allies: Vec<String>,
    pub enemies: Vec<String>,
    pub settings: MinimapSettings,
    yolo: Yolo,
    cnn: Session,
    meta: ClsMeta,
    /// the game's champions' rows in the CNN's output (allies then enemies)
    cand: Vec<usize>,
    tracks: std::collections::HashMap<String, IconTrack>,
}

impl MinimapDetector {
    /// detector.MinimapDetector(allies, enemies, weights, cls_weights): Data Dragon ids.
    pub fn load(
        allies: &[String],
        enemies: &[String],
        models: &MinimapModels,
        settings: MinimapSettings,
        prefer: onnx::Prefer,
        threads: usize,
    ) -> Result<Self> {
        let (det_model, cls_model, calib) = (&models.icons, &models.portraits, &models.calib);
        let meta_path = cls_model.with_extension("json");
        let meta: ClsMeta = serde_json::from_str(
            &std::fs::read_to_string(&meta_path)
                .with_context(|| format!("reading {}", meta_path.display()))?,
        )?;
        let mut cand = Vec::new();
        for c in allies.iter().chain(enemies) {
            let i = meta
                .names
                .iter()
                .position(|n| n == c)
                .ok_or_else(|| anyhow!("the portrait classifier doesn't know {c}"))?;
            cand.push(i);
        }
        let (session, device) = onnx::session(det_model, prefer, threads)?;
        let yolo = Yolo {
            session,
            device,
            imgsz: settings.imgsz,
            nms: Nms {
                conf: settings.det_conf,
                iou: settings.det_iou,
                agnostic: false,
                max_det: 300,
            },
        };
        let (cnn, _) = onnx::session(cls_model, prefer, threads)?;
        Ok(Self {
            cal: Calib::load(calib),
            allies: allies.to_vec(),
            enemies: enemies.to_vec(),
            settings,
            yolo,
            cnn,
            meta,
            cand,
            tracks: Default::default(),
        })
    }

    /// The minimap of a 1440p frame, or the image itself when it is already the crop.
    pub fn crop(frame: &Image) -> Image {
        if frame.h >= 1440 {
            let (x, y, w, h) = CROP;
            frame.crop(x as i64, y as i64, (x + w) as i64, (y + h) as i64)
        } else {
            frame.clone()
        }
    }

    /// The YOLO's icon boxes (centre, class, confidence), best first.
    pub fn boxes(&mut self, img: &Image) -> Result<Vec<IconBox>> {
        Ok(self
            .yolo
            .detect(img)?
            .into_iter()
            .map(|d| {
                let b = d.xyxy;
                (
                    ((b[0] + b[2]) / 2.0) as f64,
                    ((b[1] + b[3]) / 2.0) as f64,
                    d.cls,
                    d.conf as f64,
                )
            })
            .collect())
    }

    /// classifier.crop_at + to_tensor for each icon: (N, 3, S, S) BGR, normalised.
    fn crops(&self, img: &Image, dets: &[IconBox]) -> Vec<f32> {
        let s = self.meta.size;
        let h = (s / 2) as i64;
        let plane = s * s;
        let pad = (self.meta.pad_value as f32 / 255.0 - self.meta.mean) / self.meta.std;
        let mut out = vec![pad; dets.len() * 3 * plane];
        for (j, &(cx, cy, _, _)) in dets.iter().enumerate() {
            let (x0, y0) = (
                cx.round_ties_even() as i64 - h,
                cy.round_ties_even() as i64 - h,
            );
            let base = j * 3 * plane;
            for v in 0..s {
                let y = y0 + v as i64;
                if y < 0 || y >= img.h as i64 {
                    continue;
                }
                for u in 0..s {
                    let x = x0 + u as i64;
                    if x < 0 || x >= img.w as i64 {
                        continue;
                    }
                    let p = img.px(x as usize, y as usize);
                    for ch in 0..3 {
                        out[base + ch * plane + v * s + u] =
                            (p[ch] as f32 / 255.0 - self.meta.mean) / self.meta.std;
                    }
                }
            }
        }
        out
    }

    /// detector.classify: champions for the icons, one icon per champion.
    pub fn classify(&mut self, img: &Image, dets: &[IconBox]) -> Result<Vec<MmDet>> {
        if dets.is_empty() {
            return Ok(Vec::new());
        }
        let s = self.meta.size;
        let data = self.crops(img, dets);
        let (_, logits) = onnx::run(&mut self.cnn, [dets.len(), 3, s, s], data)?;
        let nall = self.meta.names.len();
        let na = self.allies.len();
        let names: Vec<&String> = self.allies.iter().chain(&self.enemies).collect();
        let st = self.settings;
        // (combined, p, det index, champion)
        let mut pairs: Vec<(f64, f64, usize, &String)> = Vec::new();
        for (j, &(_, _, k, cf)) in dets.iter().enumerate() {
            let row = &logits[j * nall..(j + 1) * nall];
            let l: Vec<f64> = self.cand.iter().map(|&i| row[i] as f64).collect();
            let mx = l.iter().cloned().fold(f64::MIN, f64::max);
            let e: Vec<f64> = l.iter().map(|v| (v - mx).exp()).collect();
            let sum: f64 = e.iter().sum();
            for (q, c) in names.iter().enumerate() {
                let same = (q < na) == (k == 0);
                let p = e[q] / sum * if same { 1.0 } else { st.other_team };
                if p >= st.min_p {
                    pairs.push((p * (0.5 + 0.5 * cf), p, j, c));
                }
            }
        }
        if st.track {
            for pr in &mut pairs {
                let Some(tr) = self.tracks.get(pr.3.as_str()) else {
                    continue;
                };
                if tr.missing > TRACK_HOLD {
                    continue;
                }
                let k = (tr.missing + 1) as f64;
                let (px, py) = (tr.x + tr.vx * k, tr.y + tr.vy * k);
                let d = (dets[pr.2].0 - px).hypot(dets[pr.2].1 - py);
                if d <= TRACK_NEAR {
                    pr.0 *= 1.0 + 0.5 * (1.0 - d / TRACK_NEAR);
                } else if tr.missing == 0 && d > 4.0 * TRACK_NEAR {
                    pr.0 *= 0.6;
                }
            }
        }
        // sort(reverse=True) on the tuples
        pairs.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
                .then(b.2.cmp(&a.2))
                .then(b.3.cmp(a.3))
        });
        let (mut used_d, mut used_c) = (Vec::new(), Vec::new());
        let mut out = Vec::new();
        for (comb, p, j, c) in pairs.into_iter().filter(|q| q.0 >= st.min_conf) {
            if used_d.contains(&j) || used_c.contains(&c) {
                continue;
            }
            used_d.push(j);
            used_c.push(c);
            let (cx, cy, k, cf) = dets[j];
            let (x, y) = self.cal.to_world(cx, cy);
            out.push(MmDet {
                champion: c.clone(),
                team: if k == 0 { "ally" } else { "enemy" },
                x: x.round_ties_even(),
                y: y.round_ties_even(),
                px: round_to(cx, 1),
                py: round_to(cy, 1),
                conf: round_to(comb, 3),
                det: round_to(cf, 3),
                cls: round_to(p, 3),
            });
        }
        if st.track {
            self.follow(dets, &used_d, &mut out);
        }
        Ok(out)
    }

    /// Moves the icon tracks on with this call's champions, and puts back a champion whose icon
    /// was just stacked under another's (its own detection lost in the stack).
    fn follow(&mut self, dets: &[IconBox], used: &[usize], out: &mut Vec<MmDet>) {
        let seen: Vec<String> = out.iter().map(|d| d.champion.clone()).collect();
        for d in out.iter() {
            let tr = self.tracks.entry(d.champion.clone()).or_insert(IconTrack {
                x: d.px,
                y: d.py,
                vx: 0.0,
                vy: 0.0,
                missing: 0,
            });
            let k = (tr.missing + 1) as f64;
            if tr.missing <= TRACK_HOLD {
                tr.vx = 0.5 * tr.vx + 0.5 * (d.px - tr.x) / k;
                tr.vy = 0.5 * tr.vy + 0.5 * (d.py - tr.y) / k;
            } else {
                (tr.vx, tr.vy) = (0.0, 0.0);
            }
            (tr.x, tr.y, tr.missing) = (d.px, d.py, 0);
        }
        let na = self.allies.len();
        let names: Vec<String> = self.allies.iter().chain(&self.enemies).cloned().collect();
        for (q, c) in names.iter().enumerate() {
            if seen.contains(c) {
                continue;
            }
            let Some(tr) = self.tracks.get_mut(c) else {
                continue;
            };
            tr.missing += 1;
            if tr.missing > TRACK_HOLD {
                continue;
            }
            let (px, py) = (tr.x + tr.vx, tr.y + tr.vy);
            // stacked: a used icon sits where it was heading
            let under = used
                .iter()
                .any(|&j| (dets[j].0 - px).hypot(dets[j].1 - py) <= TRACK_NEAR);
            if !under {
                continue;
            }
            (tr.x, tr.y) = (px, py);
            let (x, y) = self.cal.to_world(px, py);
            out.push(MmDet {
                champion: c.clone(),
                team: if q < na { "ally" } else { "enemy" },
                x: x.round_ties_even(),
                y: y.round_ties_even(),
                px: round_to(px, 1),
                py: round_to(py, 1),
                conf: 0.0,
                det: 0.0,
                cls: 0.0,
            });
        }
    }

    /// detector.detect: a 1440p frame or its minimap crop -> the named icons.
    pub fn detect(&mut self, frame: &Image) -> Result<Vec<MmDet>> {
        let img = Self::crop(frame);
        let boxes = self.boxes(&img)?;
        self.classify(&img, &boxes)
    }
}

fn round_to(x: f64, n: i32) -> f64 {
    let k = 10f64.powi(n);
    (x * k).round_ties_even() / k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_and_crop_pixels_round_trip_with_the_calibration() {
        let c = Calib::default();
        let (x, y) = c.to_world(c.ax * 7000.0 + c.bx, c.ay * 3000.0 + c.by);
        assert!((x - 7000.0).abs() < 1e-6 && (y - 3000.0).abs() < 1e-6);
    }

    #[test]
    fn the_portraits_trained_last_are_taken() {
        let dir = std::env::temp_dir().join(format!("overseer-portraits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(portraits(&dir), dir.join("cls.onnx"), "none there");
        for name in [
            "cls_1000000001.onnx",
            "cls_1000000002.onnx",
            "cls_1000000002.json",
            "cls_1000000003.pt",
            "cls_old.onnx",
        ] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        assert_eq!(portraits(&dir), dir.join("cls_1000000002.onnx"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// Parity with the Python detector and JungleWatch on the Ashe recording (reference from
/// scratchpad f3/dump_py.py). `cargo test --lib live::minimap::parity -- --ignored --nocapture`
#[cfg(test)]
pub(crate) mod parity {
    use super::*;
    use crate::jungle::{JungleSettings, JungleWatch};
    use std::io::Read;
    use std::path::PathBuf;

    pub(crate) const REC: &str = r"A:\Videos\league_recordings\2026-12-18_17-03 Ashe.mp4";

    pub(crate) fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
    }

    pub(crate) fn dump_dir() -> PathBuf {
        std::env::var_os("F3_PARITY_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(
                    r"C:\Users\conta\AppData\Local\Temp\claude\s\261562663579\scratchpad\f3",
                )
            })
    }

    pub(crate) fn gpu() {
        onnx::add_dll_dirs(&[
            PathBuf::from(r"C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA\v13.5\bin\x64"),
            root().join("tools/live/.venv/Lib/site-packages/torch/lib"),
        ]);
    }

    /// The frames ffmpeg gives for `vf` (the same command the Python reference used).
    pub(crate) fn frames(
        vf: &str,
        w: usize,
        h: usize,
        start: f64,
        secs: f64,
        mut each: impl FnMut(usize, Image),
    ) {
        let mut p = std::process::Command::new("ffmpeg")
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
                "-t",
                &format!("{secs:.3}"),
                "-vf",
                vf,
                "-pix_fmt",
                "bgr24",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("ffmpeg");
        let mut out = p.stdout.take().unwrap();
        let mut i = 0;
        loop {
            let mut buf = vec![0u8; w * h * 3];
            if out.read_exact(&mut buf).is_err() {
                break;
            }
            each(i, Image::from_vec(w, h, 3, buf));
            i += 1;
        }
        let _ = p.wait();
    }

    #[test]
    #[ignore]
    fn minimap_and_jungle_match_python() {
        gpu();
        let refd: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dump_dir().join("minimap.json")).unwrap(),
        )
        .unwrap();
        let names = |k: &str| -> Vec<String> {
            refd[k]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect()
        };
        let mut det = MinimapDetector::load(
            &names("allies"),
            &names("enemies"),
            &MinimapModels::in_tools(&root().join("tools")),
            MinimapSettings::default(),
            onnx::Prefer::Cuda,
            2,
        )
        .unwrap();
        println!("device {:?}", det.yolo.device);
        let mut watch = JungleWatch::new(
            refd["jungler"].as_str().unwrap(),
            refd["me"].as_str().unwrap(),
            det.cal,
            1.0,
            JungleSettings::default(),
        );
        let rows = refd["rows"].as_array().unwrap();
        let start = rows[0]["t"].as_f64().unwrap();
        let (mut n, mut same_boxes, mut same_names, mut worst_px, mut nd) = (0, 0, 0, 0f64, 0);
        let (mut spans_rs, mut spans_py) = (
            std::collections::BTreeMap::new(),
            std::collections::BTreeMap::new(),
        );
        let mut ms = 0f64;
        frames(
            "fps=5,crop=560:560:2000:880",
            560,
            560,
            start,
            rows.len() as f64 / 5.0,
            |i, img| {
                let Some(r) = rows.get(i) else { return };
                let t = r["t"].as_f64().unwrap();
                let t0 = std::time::Instant::now();
                let boxes = det.boxes(&img).unwrap();
                let dets = det.classify(&img, &boxes).unwrap();
                ms += t0.elapsed().as_secs_f64() * 1000.0;
                n += 1;
                if boxes.len() == r["boxes"].as_array().unwrap().len() {
                    same_boxes += 1;
                }
                let py = r["dets"].as_array().unwrap();
                let mut a: Vec<&str> = dets.iter().map(|d| d.champion.as_str()).collect();
                let mut b: Vec<&str> = py.iter().map(|d| d["champion"].as_str().unwrap()).collect();
                a.sort();
                b.sort();
                if a == b {
                    same_names += 1;
                    for d in &dets {
                        let p = py
                            .iter()
                            .find(|p| p["champion"] == d.champion.as_str())
                            .unwrap();
                        let e = (d.px - p["px"].as_f64().unwrap())
                            .hypot(d.py - p["py"].as_f64().unwrap());
                        worst_px = worst_px.max(e);
                        nd += 1;
                    }
                } else {
                    println!("t {t}: rust {a:?} python {b:?}");
                }
                watch.feed(t, &dets);
                for s in watch.flush() {
                    spans_rs.insert(s.id, serde_json::to_value(&s).unwrap());
                }
                for s in r["spans"].as_array().unwrap() {
                    spans_py.insert(s["id"].as_u64().unwrap(), s.clone());
                }
            },
        );
        let same_spans = spans_rs
            .iter()
            .filter(|(k, v)| spans_py.get(k) == Some(v))
            .count();
        println!(
            "crops {n}: same box count {same_boxes}, same champions {same_names}, worst icon offset {worst_px:.2} px over {nd} icons; \
             {:.1} ms per crop; jungle spans rust {} python {}, identical {same_spans}; warn_s {:.2} vs {:.2}",
            ms / n as f64,
            spans_rs.len(),
            spans_py.len(),
            watch.warn_s,
            refd["warn_s"].as_f64().unwrap()
        );
        assert!(n == rows.len());
        assert!(same_names as f64 >= 0.97 * n as f64);
        assert!(worst_px <= 2.0);
    }
}
