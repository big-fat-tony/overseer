//! YOLO (ultralytics, exported by tools/*/export_onnx.py) on a BGR frame: ultralytics' rect
//! letterbox, the model, then its non-max suppression, boxes back in frame pixels.

use anyhow::{anyhow, Result};
use ort::session::Session;

use super::image::Image;
use super::onnx;

/// One detection in frame pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Det {
    pub xyxy: [f32; 4],
    pub conf: f32,
    pub cls: usize,
    /// the team its health bar shows (hb::Team as 0 self, 1 ally, 2 enemy), when it shows one
    pub team: Option<u8>,
}

/// How the frame was put into the model's input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Letterbox {
    /// input size (w, h), multiples of the stride
    pub w: usize,
    pub h: usize,
    /// resized frame size inside it
    pub nw: usize,
    pub nh: usize,
    pub left: usize,
    pub top: usize,
}

/// ultralytics' LetterBox(new_shape=(imgsz, imgsz), auto=True, stride=32) for a w x h frame.
pub fn letterbox_for(w: usize, h: usize, imgsz: usize, stride: usize) -> Letterbox {
    let r = (imgsz as f64 / h as f64).min(imgsz as f64 / w as f64);
    let nw = (w as f64 * r).round() as usize;
    let nh = (h as f64 * r).round() as usize;
    let dw = ((imgsz - nw) % stride) as f64 / 2.0;
    let dh = ((imgsz - nh) % stride) as f64 / 2.0;
    let top = (dh - 0.1).round() as usize;
    let bottom = (dh + 0.1).round() as usize;
    let left = (dw - 0.1).round() as usize;
    let right = (dw + 0.1).round() as usize;
    Letterbox {
        w: nw + left + right,
        h: nh + top + bottom,
        nw,
        nh,
        left,
        top,
    }
}

/// The model input (1, 3, h, w): RGB in 0..1, grey 114 padding.
pub fn input(frame: &Image, lb: &Letterbox) -> Vec<f32> {
    let img = if frame.w == lb.nw && frame.h == lb.nh {
        frame.clone()
    } else {
        frame.resize_linear(lb.nw, lb.nh)
    };
    let plane = lb.w * lb.h;
    let mut out = vec![114.0 / 255.0; 3 * plane];
    for y in 0..lb.nh {
        let row = img.row(y);
        for x in 0..lb.nw {
            let o = (y + lb.top) * lb.w + x + lb.left;
            let p = &row[x * 3..x * 3 + 3];
            out[o] = p[2] as f32 / 255.0;
            out[plane + o] = p[1] as f32 / 255.0;
            out[2 * plane + o] = p[0] as f32 / 255.0;
        }
    }
    out
}

/// NMS settings (ultralytics' predict arguments).
#[derive(Clone, Copy, Debug)]
pub struct Nms {
    pub conf: f32,
    pub iou: f32,
    pub agnostic: bool,
    pub max_det: usize,
}

impl Default for Nms {
    fn default() -> Self {
        Self {
            conf: 0.25,
            iou: 0.7,
            agnostic: false,
            max_det: 300,
        }
    }
}

/// ultralytics' non_max_suppression on a (1, 4 + nc, anchors) output, then scale_boxes back to the
/// frame (w x h) and clipped.
pub fn postprocess(
    out: &[f32],
    shape: &[i64],
    lb: &Letterbox,
    w: usize,
    h: usize,
    nms: &Nms,
) -> Vec<Det> {
    let (rows, n) = (shape[1] as usize, shape[2] as usize);
    let nc = rows - 4;
    let mut cand: Vec<Det> = Vec::new();
    for a in 0..n {
        let (mut best, mut cls) = (f32::MIN, 0);
        for c in 0..nc {
            let s = out[(4 + c) * n + a];
            if s > best {
                best = s;
                cls = c;
            }
        }
        if best <= nms.conf {
            continue;
        }
        let (cx, cy, bw, bh) = (out[a], out[n + a], out[2 * n + a], out[3 * n + a]);
        cand.push(Det {
            xyxy: [cx - bw / 2.0, cy - bh / 2.0, cx + bw / 2.0, cy + bh / 2.0],
            conf: best,
            cls,
            team: None,
        });
    }
    // torchvision.ops.nms: by score, drop boxes overlapping a kept one by more than iou
    cand.sort_by(|a, b| {
        b.conf
            .partial_cmp(&a.conf)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let max_wh = 7680.0;
    let off = |d: &Det| {
        if nms.agnostic {
            0.0
        } else {
            d.cls as f32 * max_wh
        }
    };
    let mut keep: Vec<Det> = Vec::new();
    'c: for d in cand {
        let o = off(&d);
        let b = [d.xyxy[0] + o, d.xyxy[1] + o, d.xyxy[2] + o, d.xyxy[3] + o];
        for k in &keep {
            let ko = off(k);
            let kb = [
                k.xyxy[0] + ko,
                k.xyxy[1] + ko,
                k.xyxy[2] + ko,
                k.xyxy[3] + ko,
            ];
            if iou(&b, &kb) > nms.iou {
                continue 'c;
            }
        }
        keep.push(d);
        if keep.len() >= nms.max_det {
            break;
        }
    }
    // scale_boxes
    let gain = (lb.h as f32 / h as f32).min(lb.w as f32 / w as f32);
    let padx = ((lb.w as f32 - w as f32 * gain) / 2.0 - 0.1).round();
    let pady = ((lb.h as f32 - h as f32 * gain) / 2.0 - 0.1).round();
    for d in &mut keep {
        let b = &mut d.xyxy;
        b[0] = ((b[0] - padx) / gain).clamp(0.0, w as f32);
        b[2] = ((b[2] - padx) / gain).clamp(0.0, w as f32);
        b[1] = ((b[1] - pady) / gain).clamp(0.0, h as f32);
        b[3] = ((b[3] - pady) / gain).clamp(0.0, h as f32);
    }
    keep
}

pub fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let iw = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let ih = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let inter = iw * ih;
    let ua = (a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - inter;
    if ua <= 0.0 {
        0.0
    } else {
        inter / ua
    }
}

/// A YOLO detector: its session and settings.
pub struct Yolo {
    pub session: Session,
    pub device: onnx::Device,
    pub imgsz: usize,
    pub nms: Nms,
}

/// A detector's class names: the sidecar `<model>.json` ("classes" list) if there is one, else
/// the names ultralytics writes into the ONNX metadata (`{0: 'ally', 1: 'enemy'}`).
pub fn class_names(session: &Session, model: &std::path::Path) -> Result<Vec<String>> {
    let side = model.with_extension("json");
    if side.is_file() {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&side)?)?;
        if let Some(a) = v["classes"].as_array().or(v["names"].as_array()) {
            return Ok(a
                .iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect());
        }
    }
    let names = session.metadata()?.custom("names").ok_or_else(|| {
        anyhow!(
            "{}: no class names (no sidecar, no metadata)",
            model.display()
        )
    })?;
    Ok(parse_names(&names))
}

fn sidecar(model: &std::path::Path) -> Option<serde_json::Value> {
    let s = std::fs::read_to_string(model.with_extension("json")).ok()?;
    serde_json::from_str(&s).ok()
}

/// The input size a detector was trained at: its sidecar's "imgsz", if it has one.
pub fn trained_imgsz(model: &std::path::Path) -> Option<usize> {
    sidecar(model)?["imgsz"].as_u64().map(|n| n as usize)
}

/// The confidence cutoff a detector was scored at: its sidecar's "conf", if it has one.
pub fn scored_conf(model: &std::path::Path) -> Option<f32> {
    sidecar(model)?["conf"].as_f64().map(|c| c as f32)
}

/// ultralytics' metadata names, `{0: 'self', 1: 'ally'}`, in index order.
pub fn parse_names(s: &str) -> Vec<String> {
    let mut v: Vec<(usize, String)> = s
        .trim_matches(|c| c == '{' || c == '}')
        .split(',')
        .filter_map(|kv| {
            let (k, n) = kv.split_once(':')?;
            let n = n.trim().trim_matches(|c| c == '\'' || c == '"');
            Some((k.trim().parse().ok()?, n.to_string()))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, n)| n).collect()
}

impl Yolo {
    pub fn detect(&mut self, frame: &Image) -> Result<Vec<Det>> {
        if frame.is_empty() {
            return Err(anyhow!("empty frame"));
        }
        let lb = letterbox_for(frame.w, frame.h, self.imgsz, 32);
        let data = input(frame, &lb);
        let (shape, out) = onnx::run(&mut self.session, [1, 3, lb.h, lb.w], data)?;
        if shape.len() != 3 {
            return Err(anyhow!("unexpected YOLO output shape {shape:?}"));
        }
        Ok(postprocess(&out, &shape, &lb, frame.w, frame.h, &self.nms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_names_parse_in_index_order() {
        assert_eq!(parse_names("{1: 'enemy', 0: 'ally'}"), ["ally", "enemy"]);
        assert_eq!(
            parse_names("{0: 'self', 1: 'ally', 2: 'enemy'}"),
            ["self", "ally", "enemy"]
        );
    }

    #[test]
    fn a_1080p_frame_letterboxes_to_960_by_544() {
        let lb = letterbox_for(1920, 1080, 960, 32);
        assert_eq!(
            (lb.w, lb.h, lb.nw, lb.nh, lb.left, lb.top),
            (960, 544, 960, 540, 0, 2)
        );
    }

    #[test]
    fn nms_keeps_the_best_of_overlapping_boxes() {
        // two anchors, one class: (cx, cy, w, h, score)
        let n = 3;
        let mut out = vec![0f32; 5 * n];
        let set = |out: &mut Vec<f32>, a: usize, v: [f32; 5]| {
            for (r, x) in v.iter().enumerate() {
                out[r * n + a] = *x;
            }
        };
        set(&mut out, 0, [100.0, 100.0, 50.0, 50.0, 0.9]);
        set(&mut out, 1, [102.0, 101.0, 50.0, 50.0, 0.8]);
        set(&mut out, 2, [300.0, 300.0, 50.0, 50.0, 0.2]);
        let lb = letterbox_for(960, 544, 960, 32);
        let d = postprocess(
            &out,
            &[1, 5, n as i64],
            &lb,
            960,
            544,
            &Nms {
                conf: 0.35,
                ..Nms::default()
            },
        );
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].conf, 0.9);
    }
}

#[cfg(test)]
mod gpu_tests {
    use super::*;
    use std::path::Path;

    /// Needs the exported model and a GPU: `cargo test --lib live::yolo::gpu_tests -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_champion_model_runs_on_the_gpu() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        onnx::add_dll_dirs(&[
            std::path::PathBuf::from(
                r"C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA\v13.5\bin\x64",
            ),
            root.join("tools/live/.venv/Lib/site-packages/torch/lib"),
        ]);
        // OVERSEER_CHAMP_MODEL=<onnx> to time another detector
        let model = std::env::var_os("OVERSEER_CHAMP_MODEL")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| root.join("tools/vision/models/champs_y11n.onnx"));
        let (session, device) = onnx::session(&model, onnx::Prefer::Cuda, 2).unwrap();
        println!("device {device:?}");
        let mut y = Yolo {
            session,
            device,
            imgsz: trained_imgsz(&model).unwrap_or(960),
            nms: Nms {
                conf: 0.35,
                agnostic: true,
                ..Nms::default()
            },
        };
        let frame = Image::filled(1920, 1080, 3, 60);
        let t = std::time::Instant::now();
        for _ in 0..20 {
            y.detect(&frame).unwrap();
        }
        println!(
            "{:.1} ms per frame",
            t.elapsed().as_secs_f64() * 1000.0 / 20.0
        );
    }
}
