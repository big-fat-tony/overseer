//! The minimap detector over a folder of minimap crops (560x560 PNGs, one per `step` seconds), for
//! measuring the jungle layer on video alone against the replay. One JSON line per crop:
//! {t, dets: [{c, team, x, y, conf}]} with x, y in map units.
//!
//!     OVERSEER_TOOLS_DIR=<tools> cargo run --release --example mm_dump -- \
//!         <png dir> <allies,comma> <enemies,comma> <out.jsonl> <t of the first crop> <step s>

use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result};
use overseer_live::engine::default_tools;
use overseer_live::minimap::{MinimapDetector, MinimapModels, MinimapSettings};
use overseer_live::onnx::Prefer;
use overseer_live::pan::read_png_bgr;
use serde_json::json;

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    anyhow::ensure!(
        a.len() == 7,
        "usage: mm_dump <dir> <allies> <enemies> <out> <t0> <step>"
    );
    let dir = PathBuf::from(&a[1]);
    let split = |s: &str| s.split(',').map(str::to_string).collect::<Vec<_>>();
    let (allies, enemies) = (split(&a[2]), split(&a[3]));
    let (t0, step): (f64, f64) = (a[5].parse()?, a[6].parse()?);
    let models = MinimapModels::in_tools(&default_tools());
    let mut det = MinimapDetector::load(
        &allies,
        &enemies,
        &models,
        MinimapSettings::default(),
        Prefer::Cpu,
        4,
    )?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    files.sort();
    let mut out = std::fs::File::create(&a[4])?;
    for (i, f) in files.iter().enumerate() {
        let img = read_png_bgr(f).with_context(|| format!("reading {}", f.display()))?;
        let dets: Vec<_> = det
            .detect(&img)?
            .iter()
            .map(|d| json!({"c": d.champion, "team": d.team, "x": d.x, "y": d.y, "conf": d.conf}))
            .collect();
        writeln!(out, "{}", json!({"t": t0 + i as f64 * step, "dets": dets}))?;
    }
    Ok(())
}
