//! Replay minimap detections (examples/mm_dump.rs output) through the jungle tracker, one line a
//! game second: {t, risk, held, warn, x}. For checking the port against overseer-training's
//! coach/jgtrack_port_check.py.
//!
//!     jg_replay <model.json> <dets.jsonl> <out.jsonl> <me> <support> <my_jungler> <jungler>
//!               <enemy_adc> <enemy_sup> <enemy_mid> <enemy_top> [deaths.json]
//!
//! deaths.json: [[died, back], ...] game seconds (his deaths, as the engine reads them from the
//! players log).
use std::io::{BufRead, Write};
use std::sync::Arc;

use overseer_live::jungle_track::{Roles, TrackModel, Tracker};
use overseer_live::minimap::MmDet;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    anyhow::ensure!(a.len() == 12 || a.len() == 13, "usage: see the file header");
    let m = Arc::new(TrackModel::load(a[1].as_ref())?);
    eprintln!("self test {:.2e}", m.self_test());
    let s = |i: usize| Some(a[i].clone()).filter(|x| !x.is_empty() && x != "-");
    let roles = Roles {
        me: a[4].clone(),
        support: s(5),
        my_jungler: s(6),
        jungler: a[7].clone(),
        enemy_adc: s(8),
        enemy_support: s(9),
        enemy_mid: s(10),
        enemy_top: s(11),
    };
    let deaths: Vec<(f64, f64)> = match a.get(12) {
        Some(p) => serde_json::from_str(&std::fs::read_to_string(p)?)?,
        None => Vec::new(),
    };
    eprintln!("{} deaths", deaths.len());
    let mut tr = Tracker::new(m, roles, 0.0).with_deaths(deaths);
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[3])?);
    for line in std::io::BufReader::new(std::fs::File::open(&a[2])?).lines() {
        let v: serde_json::Value = serde_json::from_str(&line?)?;
        let t = v["t"].as_f64().unwrap_or(0.0);
        let dets: Vec<MmDet> = v["dets"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|d| MmDet {
                champion: d["c"].as_str().unwrap_or_default().to_string(),
                team: if d["team"] == "ally" { "ally" } else { "enemy" },
                x: d["x"].as_f64().unwrap_or(0.0),
                y: d["y"].as_f64().unwrap_or(0.0),
                px: 0.0,
                py: 0.0,
                conf: d["conf"].as_f64().unwrap_or(0.0),
                det: 0.0,
                cls: 0.0,
            })
            .collect();
        if tr.feed(t, &dets) {
            if let Some(o) = &tr.out {
                let x: Vec<f64> =
                    o.x.iter()
                        .map(|v| if v.is_finite() { *v } else { -1e9 })
                        .collect();
                writeln!(
                    out,
                    "{}",
                    serde_json::json!({"t": o.t, "risk": o.risk, "held": o.held, "warn": o.warn, "x": x, "team": tr.team()})
                )?;
            }
        }
    }
    Ok(())
}
