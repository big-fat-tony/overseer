//! Minimap detector speed on the live device (the engine's config: GPU first, its CUDA dirs), per input size:
//! the icon YOLO alone and with the portrait CNN, ms per 560x560 crop, over a folder of crops.
//!
//!     cargo run --release --example mm_bench -- <png dir> <icons.onnx> <allies,comma> <enemies,comma> 576,640,768

use std::path::PathBuf;
use std::time::Instant;

use anyhow::Result;
use overseer_live::engine::{default_tools, Config};
use overseer_live::minimap::{MinimapDetector, MinimapModels, MinimapSettings};
use overseer_live::onnx;
use overseer_live::pan::read_png_bgr;

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    anyhow::ensure!(a.len() == 6, "usage: see the file header");
    let cfg = Config::load(&default_tools())?;
    onnx::add_dll_dirs(&cfg.cuda_dirs);
    let split = |s: &str| s.split(',').map(str::to_string).collect::<Vec<_>>();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&a[1])?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    files.sort();
    let imgs: Vec<_> = files
        .iter()
        .map(|f| read_png_bgr(f))
        .collect::<Result<_>>()?;
    let mut models = MinimapModels::in_tools(&default_tools());
    models.icons = PathBuf::from(&a[2]);
    for sz in a[5].split(',') {
        let settings = MinimapSettings {
            imgsz: sz.parse()?,
            ..MinimapSettings::default()
        };
        let mut det = MinimapDetector::load(
            &split(&a[3]),
            &split(&a[4]),
            &models,
            settings,
            cfg.device,
            cfg.threads,
        )?;
        for img in imgs.iter().take(10) {
            det.detect(img)?;
        }
        let (mut tb, mut tall) = (0f64, 0f64);
        for img in &imgs {
            let t0 = Instant::now();
            let boxes = det.boxes(img)?;
            tb += t0.elapsed().as_secs_f64();
            det.classify(img, &boxes)?;
            tall += t0.elapsed().as_secs_f64();
        }
        let n = imgs.len() as f64;
        println!(
            "imgsz {sz}: yolo {:.2} ms, yolo + cnn {:.2} ms per crop ({} crops)",
            tb / n * 1e3,
            tall / n * 1e3,
            imgs.len()
        );
    }
    Ok(())
}
