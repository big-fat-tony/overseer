//! Champion identity (the Mac's champ_id CNN): which champion a detector box shows. Weak on its
//! own, so its logits are masked to the game's roster on the box's side, and each track takes the
//! majority of its frames' answers.
//!
//! Model contract (`<model>.json` beside it): input a BGR crop of the detector box padded 15% of the
//! box width on each side, resized to 128x192 (w x h), float 0..1, NCHW; output logits over `vocab`
//! (Data Dragon ids such as "MissFortune").

use std::collections::HashMap;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use ort::session::Session;

use super::image::Image;
use super::onnx;

const W: usize = 128;
const H: usize = 192;

pub struct Identity {
    pub session: Session,
    pub vocab: Vec<String>,
}

impl Identity {
    pub fn load(path: &Path, prefer: onnx::Prefer, threads: usize) -> Result<Identity> {
        let side = path.with_extension("json");
        let v: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&side)
                .with_context(|| format!("reading {}", side.display()))?,
        )?;
        let vocab: Vec<String> = v["vocab"]
            .as_array()
            .ok_or_else(|| anyhow!("{}: no vocab", side.display()))?
            .iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect();
        let (session, _) = onnx::session(path, prefer, threads)?;
        Ok(Identity { session, vocab })
    }

    /// The logits of each box (frame px, x0 y0 x1 y1).
    pub fn logits(&mut self, frame: &Image, boxes: &[[f32; 4]]) -> Result<Vec<Vec<f32>>> {
        if boxes.is_empty() {
            return Ok(Vec::new());
        }
        let plane = W * H;
        let mut data = vec![0f32; boxes.len() * 3 * plane];
        for (n, b) in boxes.iter().enumerate() {
            let crop = input_crop(frame, b);
            if crop.is_empty() {
                continue;
            }
            let img = crop.resize_area(W, H);
            let o = n * 3 * plane;
            for (i, p) in img.data.as_chunks::<3>().0.iter().enumerate() {
                for c in 0..3 {
                    data[o + c * plane + i] = p[c] as f32 / 255.0;
                }
            }
        }
        let (shape, out) = onnx::run(&mut self.session, [boxes.len(), 3, H, W], data)?;
        let k = *shape.last().unwrap_or(&0) as usize;
        if k != self.vocab.len() {
            return Err(anyhow!(
                "champ_id gave {k} logits for {} names",
                self.vocab.len()
            ));
        }
        Ok(out.chunks(k).map(|c| c.to_vec()).collect())
    }
}

/// The box padded 15% of its width on each side, as the training crops were cut.
pub fn input_crop(frame: &Image, b: &[f32; 4]) -> Image {
    let pad = (0.15 * (b[2] - b[0])) as i64;
    let (x0, y0, x1, y1) = (b[0] as i64, b[1] as i64, b[2] as i64, b[3] as i64);
    frame.crop(x0 - pad, y0 - pad, x1 + pad, y1 + pad)
}

/// The one-stage champion detector (a YOLO with one class per champion) used as identity: each
/// tracked box takes the class scores of the detector anchor that overlaps it most, so its names
/// come from the 112-class model while the ally/enemy detector keeps finding the boxes.
pub struct Namer {
    pub session: Session,
    pub vocab: Vec<String>,
    pub imgsz: usize,
}

/// An anchor only counts when its best class scores above this (the scorer's lowest cutoff).
const NAMER_MIN_SCORE: f32 = 0.05;
/// and when it overlaps the tracked box at least this much.
const NAMER_MIN_IOU: f32 = 0.3;

impl Namer {
    pub fn load(path: &Path, prefer: onnx::Prefer, threads: usize) -> Result<Namer> {
        let (session, _) = onnx::session(path, prefer, threads)?;
        let vocab = super::yolo::class_names(&session, path)?;
        let imgsz = super::yolo::trained_imgsz(path).unwrap_or(1280);
        Ok(Namer {
            session,
            vocab,
            imgsz,
        })
    }

    /// Per box (frame px): the class scores of its best-overlapping anchor, or all -inf (no vote).
    pub fn logits(&mut self, frame: &Image, boxes: &[[f32; 4]]) -> Result<Vec<Vec<f32>>> {
        if boxes.is_empty() {
            return Ok(Vec::new());
        }
        let lb = super::yolo::letterbox_for(frame.w, frame.h, self.imgsz, 32);
        let data = super::yolo::input(frame, &lb);
        let (shape, out) = onnx::run(&mut self.session, [1, 3, lb.h, lb.w], data)?;
        if shape.len() != 3 || shape[1] as usize != 4 + self.vocab.len() {
            return Err(anyhow!(
                "champion names model gave shape {shape:?} for {} names",
                self.vocab.len()
            ));
        }
        Ok(anchor_scores(
            &out,
            shape[2] as usize,
            self.vocab.len(),
            &lb,
            frame.w,
            frame.h,
            boxes,
        ))
    }
}

/// For each box (frame px), the class scores of the anchor of a (1, 4 + nc, n) YOLO output that
/// overlaps it most (among anchors scoring at least NAMER_MIN_SCORE), else all -inf.
fn anchor_scores(
    out: &[f32],
    n: usize,
    nc: usize,
    lb: &super::yolo::Letterbox,
    w: usize,
    h: usize,
    boxes: &[[f32; 4]],
) -> Vec<Vec<f32>> {
    // the boxes into the letterboxed input's pixels (scale_boxes inverted)
    let gain = (lb.h as f32 / h as f32).min(lb.w as f32 / w as f32);
    let padx = ((lb.w as f32 - w as f32 * gain) / 2.0 - 0.1).round();
    let pady = ((lb.h as f32 - h as f32 * gain) / 2.0 - 0.1).round();
    let inb: Vec<[f32; 4]> = boxes
        .iter()
        .map(|b| {
            [
                b[0] * gain + padx,
                b[1] * gain + pady,
                b[2] * gain + padx,
                b[3] * gain + pady,
            ]
        })
        .collect();
    let mut best: Vec<Option<(f32, f32, usize)>> = vec![None; boxes.len()];
    for a in 0..n {
        let top = (0..nc)
            .map(|c| out[(4 + c) * n + a])
            .fold(f32::MIN, f32::max);
        if top < NAMER_MIN_SCORE {
            continue;
        }
        let (cx, cy, bw, bh) = (out[a], out[n + a], out[2 * n + a], out[3 * n + a]);
        let ab = [cx - bw / 2.0, cy - bh / 2.0, cx + bw / 2.0, cy + bh / 2.0];
        for (k, b) in inb.iter().enumerate() {
            let o = super::yolo::iou(&ab, b);
            if o >= NAMER_MIN_IOU
                && best[k].is_none_or(|(bo, bs, _)| o > bo || (o == bo && top > bs))
            {
                best[k] = Some((o, top, a));
            }
        }
    }
    best.into_iter()
        .map(|b| match b {
            Some((_, _, a)) => (0..nc).map(|c| out[(4 + c) * n + a]).collect(),
            None => vec![f32::NEG_INFINITY; nc],
        })
        .collect()
}

/// Data Dragon id or display name -> a key both spell the same way ("Miss Fortune" = "MissFortune").
pub fn key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Per-track votes among one side's roster.
#[derive(Clone, Debug, Default)]
pub struct Votes {
    /// track id -> display name -> frames it won
    pub by_track: HashMap<i64, HashMap<String, u32>>,
}

/// A track's answer once it has enough frames: the name and its share of the votes.
pub const MIN_VOTES: u32 = 3;

impl Votes {
    /// One frame's logits for track `id`, masked to `candidates` (display names).
    pub fn add(&mut self, id: i64, logits: &[f32], vocab: &[String], candidates: &[String]) {
        let mut best: Option<(f32, &String)> = None;
        for c in candidates {
            let k = key(c);
            if let Some(i) = vocab.iter().position(|v| key(v) == k) {
                // a -inf score is no answer (the box had no anchor of the names model)
                if logits[i].is_finite() && best.is_none_or(|(s, _)| logits[i] > s) {
                    best = Some((logits[i], c));
                }
            }
        }
        if let Some((_, c)) = best {
            *self
                .by_track
                .entry(id)
                .or_default()
                .entry(c.clone())
                .or_insert(0) += 1;
        }
    }

    pub fn answer(&self, id: i64) -> Option<(String, f64)> {
        let v = self.by_track.get(&id)?;
        let total: u32 = v.values().sum();
        if total < MIN_VOTES {
            return None;
        }
        let (name, n) = v.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))?;
        Some((name.clone(), *n as f64 / total as f64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_across_spellings() {
        assert_eq!(key("Miss Fortune"), key("MissFortune"));
        assert_eq!(key("K'Sante"), key("KSante"));
    }

    #[test]
    fn a_track_takes_the_majority_within_its_side() {
        let vocab: Vec<String> = ["Kindred", "Samira", "Thresh"].map(String::from).to_vec();
        let side: Vec<String> = ["Samira", "Kindred"].map(String::from).to_vec();
        let mut v = Votes::default();
        // Thresh scores highest but isn't in the game
        v.add(7, &[1.0, 0.5, 9.0], &vocab, &side);
        assert_eq!(v.answer(7), None);
        v.add(7, &[1.0, 0.5, 9.0], &vocab, &side);
        v.add(7, &[0.0, 2.0, 9.0], &vocab, &side);
        assert_eq!(v.answer(7), Some(("Kindred".into(), 2.0 / 3.0)));
    }
}
