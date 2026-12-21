//! The wave reader over a recording, for checking the port against overseer-training's
//! coach/waves/live_waves.py (same base rows) and the replay. One JSON line per game second:
//! {t, base, state, p}.
//!
//!     cargo run --release --example waves_check -- <video> <game s of its first frame> <blue|red|auto> \
//!         <out.jsonl> [model.json] [until s]

use std::io::Write;
use std::sync::Arc;

use anyhow::Result;
use overseer_live::decode::{Crop, Decoder, Request};
use overseer_live::waves::{features, WaveLive, WaveModel, MM, PLAY, SAMPLE_HZ, STATES};
use serde_json::json;

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    // one 2560x1440 PNG: print its bars and camera (for comparing with video_waves.py on the same pixels)
    if a.len() == 2 && a[1].ends_with(".png") {
        let img = overseer_live::pan::read_png_bgr(std::path::Path::new(&a[1]))?;
        let play = img.crop(0, 0, 2560, 1265);
        let mm = img.crop(2000, 880, 2560, 1440);
        let b = overseer_live::waves::screen_bars(&play);
        println!(
            "{}",
            json!({"ally": b[0], "enemy": b[1], "cam": overseer_live::waves::camera(&mm)})
        );
        return Ok(());
    }
    anyhow::ensure!(
        a.len() >= 5,
        "usage: waves_check <video> <seg start> <blue|red|auto> <out> [model] [until]"
    );
    let seg: f64 = a[2].parse()?;
    let model = Arc::new(WaveModel::load(std::path::Path::new(
        a.get(5)
            .map(String::as_str)
            .unwrap_or("assets/waves_live.json"),
    ))?);
    eprintln!("model self-test max diff {:.2e}", model.self_test());
    let until: f64 = a
        .get(6)
        .map(|s| s.parse())
        .transpose()?
        .unwrap_or(f64::INFINITY);
    let mut wl = WaveLive::new(model.clone(), 0.0);
    if a[3] != "auto" {
        wl = wl.with_side(a[3] == "blue");
    }
    let crop = |r: (usize, usize, usize, usize)| Crop {
        x: r.0,
        y: r.1,
        w: r.2,
        h: r.3,
        out: (r.2, r.3),
        per_s: 0,
    };
    let dec = Decoder::open(Request {
        path: a[1].clone(),
        start: 0.0,
        fps: SAMPLE_HZ,
        w: 320,
        h: 180,
        crops: vec![crop(MM), crop(PLAY)],
        threads: 4,
    });
    let mut out = std::fs::File::create(&a[4])?;
    while let Some(fr) = dec.get() {
        let fr = fr?;
        let t = seg + fr.t;
        if t > until {
            break;
        }
        if let Some(sec) = wl.feed_game(t, &fr.crops[0], Some(&fr.crops[1])) {
            let x = features(&wl.base, sec).unwrap_or_default();
            let p = if x.len() == model.n_features {
                model.proba(&x)
            } else {
                vec![]
            };
            let st = (0..p.len()).fold(0, |b, i| if p[i] > p[b] { i } else { b });
            writeln!(
                out,
                "{}",
                json!({"t": sec, "base": wl.base[&sec], "state": STATES[st], "p": p, "blue": wl.side()})
            )?;
        }
    }
    Ok(())
}
