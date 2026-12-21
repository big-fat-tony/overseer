//! Runs the live engine on a recording flat out and writes its `jungle` spans (reach circle,
//! warnings, heat) and `waves` spans (as {"waves": span}), one JSON line each, for checking those
//! layers without the app.
//!
//!     live_run <recording.mp4> <start s> <until s> <out.jsonl>
use std::io::Write;

use overseer_live::engine::{self, Config, Models, RunOpts};

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    anyhow::ensure!(
        a.len() == 5,
        "usage: live_run <recording> <start> <until> <out.jsonl>"
    );
    let cfg = Config::load(&engine::default_tools())?;
    let mut models = Models::load(&cfg)?;
    let (_tx, rx) = std::sync::mpsc::channel();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[4])?);
    let opts = RunOpts {
        start: a[2].parse()?,
        until: Some(a[3].parse()?),
        no_control: true,
    };
    engine::run(&cfg, &mut models, a[1].as_ref(), opts, &rx, &mut |v| {
        if v["type"] == "hello" || v["type"] == "error" {
            eprintln!(
                "{}",
                serde_json::to_string(&v)
                    .unwrap_or_default()
                    .chars()
                    .take(300)
                    .collect::<String>()
            );
        }
        if let Some(j) = v["jungle"].as_array() {
            for s in j {
                let _ = writeln!(out, "{s}");
            }
        }
        if let Some(w) = v["waves"].as_array() {
            for s in w {
                let _ = writeln!(out, "{}", serde_json::json!({ "waves": s }));
            }
        }
    })?;
    Ok(())
}
