//! Runs the live engine on a recording flat out and writes its Warnings flag spans (spacing,
//! lane turns, danger ...), one JSON line each, for checking the flags without the app.
//!
//!     flags_run <recording.mp4> <start s> <until s> <out.jsonl>
use std::io::Write;

use overseer_live::engine::{self, Config, Models, RunOpts};

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    anyhow::ensure!(
        a.len() == 5,
        "usage: flags_run <recording> <start> <until> <out.jsonl>"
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
        if let Some(j) = v["flags"].as_array() {
            for s in j {
                let _ = writeln!(out, "{s}");
            }
        }
    })?;
    Ok(())
}
