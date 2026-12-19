//! Full-screen game UI over the picture: the Tab scoreboard and the shop. Both are panels with
//! long, perfectly straight horizontal borders, which the game world never has: on the
//! recordings checked (MF and Ashe games, 70 frames each across the game), gameplay's longest
//! straight horizontal edge is about 0.22 of the width, an item or spell tooltip's 0.37, the
//! scoreboard's 0.59 and the shop's 0.54 (140 panel frames from three games, all 0.45 or more).

use super::image::Image;

/// a straight horizontal edge this long (share of the width) means a panel is up (tooltips stay below)
const PANEL_RUN: f64 = 0.42;
/// grey-level step that counts as an edge
const EDGE: i32 = 14;

/// Whether the scoreboard or the shop covers the picture (a BGR frame).
pub fn panel_up(img: &Image) -> bool {
    longest_edge_run(img) >= PANEL_RUN
}

/// The longest straight horizontal edge between 8 % and 75 % of the height (above the HUD), as
/// a share of the width. An edge pixel is a grey step of at least `EDGE` to the row below, or
/// from the row below to the one under it (borders are often 2 px soft).
pub fn longest_edge_run(img: &Image) -> f64 {
    let (w, h) = (img.w, img.h);
    if w == 0 || h < 4 || img.c < 3 {
        return 0.0;
    }
    let grey = |y: usize| -> Vec<i32> {
        img.row(y)
            .chunks_exact(img.c)
            .map(|p| (p[0] as i32 + p[1] as i32 + p[2] as i32) / 3)
            .collect()
    };
    let (y0, y1) = (h * 8 / 100, (h * 75 / 100).min(h - 3));
    let (mut a, mut b, mut c) = (grey(y0), grey(y0 + 1), grey(y0 + 2));
    let mut best = 0usize;
    for _y in y0..y1 {
        let mut run = 0usize;
        for x in 0..w {
            if (a[x] - b[x]).abs() > EDGE || (b[x] - c[x]).abs() > EDGE {
                run += 1;
                best = best.max(run);
            } else {
                run = 0;
            }
        }
        a = std::mem::take(&mut b);
        b = std::mem::take(&mut c);
        c = grey((_y + 3).min(h - 1));
    }
    best as f64 / w as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_border_is_found_and_texture_is_not() {
        let (w, h) = (200, 100);
        let mut img = Image::filled(w, h, 3, 60);
        // noisy "terrain": short edges only
        for y in 0..h {
            for x in 0..w {
                let mut k = ((x / 4) as u64) << 32 | (y / 4) as u64;
                k ^= k >> 33;
                k = k.wrapping_mul(0xff51_afd7_ed55_8ccd);
                k ^= k >> 33;
                let v = 40 + (k % 50) as u8;
                img.data[(y * w + x) * 3..][..3].fill(v);
            }
        }
        assert!(!panel_up(&img), "{}", longest_edge_run(&img));
        // a dark panel 120 px wide with a bright top border
        for y in 30..60 {
            for x in 40..160 {
                let v = if y == 30 { 200 } else { 15 };
                img.data[(y * w + x) * 3..][..3].fill(v);
            }
        }
        assert!(panel_up(&img), "{}", longest_edge_run(&img));
    }
}

/// Hard negatives for the minion detector: the minion layer's bar finds on frames where a
/// full-screen panel is up (every one is false: scoreboard rows, shop entries), cropped with the
/// space below a bar where a minion's body would be, as PNGs plus an index.
/// `OVERSEER_HARDNEG="<recording>|<t,t,...>|<out dir>" cargo test -p overseer-live --release --lib ui::hardneg -- --ignored --nocapture`
#[cfg(test)]
mod hardneg {
    use super::*;
    use crate::decode::{Decoder, Request};
    use crate::lasthits::minion_bars;
    use std::io::Write;

    fn save_png(img: &Image, path: &std::path::Path) {
        let f = std::fs::File::create(path).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), img.w as u32, img.h as u32);
        e.set_color(png::ColorType::Rgb);
        let rgb: Vec<u8> = img
            .data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0]])
            .collect();
        e.write_header().unwrap().write_image_data(&rgb).unwrap();
    }

    #[test]
    #[ignore]
    fn dump() {
        let spec = std::env::var("OVERSEER_HARDNEG").expect("OVERSEER_HARDNEG");
        let p: Vec<&str> = spec.split('|').collect();
        let out = std::path::Path::new(p[2]);
        std::fs::create_dir_all(out).unwrap();
        let mut index = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(out.join("index.jsonl"))
            .unwrap();
        let stem = std::path::Path::new(p[0])
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .replace(' ', "_");
        // "scan:<step s>" reads the whole video at one frame per step and keeps panel frames only
        let scan: Option<f64> = p[1].strip_prefix("scan:").map(|x| x.parse().unwrap());
        let req = |start: f64, fps: f64| Request {
            path: p[0].into(),
            start,
            fps,
            w: 1920,
            h: 1080,
            crops: vec![],
            threads: 2,
        };
        let frames: Box<dyn Iterator<Item = crate::decode::Frame>> = match scan {
            Some(step) => {
                let dec = Decoder::open(req(0.0, 1.0 / step));
                Box::new(std::iter::from_fn(move || dec.get().and_then(|r| r.ok())))
            }
            None => {
                let ts: Vec<f64> = p[1].split(',').map(|x| x.parse().unwrap()).collect();
                Box::new(ts.into_iter().filter_map(move |t| {
                    let dec = Decoder::open(req(t, 30.0));
                    dec.get().and_then(|r| r.ok())
                }))
            }
        };
        for fr in frames {
            let t = (fr.t * 10.0).round() / 10.0;
            let up = panel_up(&fr.img);
            if scan.is_some() && !up {
                continue;
            }
            let bars = minion_bars(&fr.img, 1080.0 / 1440.0);
            println!(
                "t {t}: panel {up} ({:.2}), {} bars",
                longest_edge_run(&fr.img),
                bars.len()
            );
            save_png(&fr.img, &out.join(format!("{stem}_{t}_frame.png")));
            for (k, b) in bars.iter().enumerate() {
                let (x, y, h, cw) = (b[0], b[1], b[3], b[4]);
                let (x0, y0, x1, y1) = (x - 12, y - 12, x + cw + 12, y + h + 60);
                let name = format!("{stem}_{t}_{k}.png");
                save_png(&fr.img.crop(x0, y0, x1, y1), &out.join(&name));
                let rec = serde_json::json!({"file": name, "video": p[0], "t": t, "bar": b, "crop_xyxy_1080p": [x0, y0, x1, y1], "panel_up": up, "label": if up { "not_minion" } else { "unlabelled" }});
                writeln!(index, "{rec}").unwrap();
            }
        }
    }
}
