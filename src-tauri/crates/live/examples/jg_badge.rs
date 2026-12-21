//! Replay minimap detections (examples/mm_dump.rs output) through the jungle tracker and the lane badge
//! (jungle_badge.rs), one line a game second: {t, held, warn, eta, badge, text}. For checking the badge
//! against overseer-training's coach/jgcover_badge.py.
//!
//!     jg_badge <model.json> <dets.jsonl> <out.jsonl> <me> <support> <my_jungler> <jungler>
//!              <enemy_adc> <enemy_sup> <enemy_mid> <enemy_top>
use std::io::{BufRead, Write};
use std::sync::Arc;

use overseer_live::jungle_badge::{BadgeSettings, LaneBadge};
use overseer_live::jungle_track::{Roles, TrackModel, Tracker};
use overseer_live::minimap::MmDet;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    anyhow::ensure!(a.len() == 12, "usage: see the file header");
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
    let (ours, theirs) = (a[6].clone(), a[7].clone());
    let mut tr = Tracker::new(m, roles, 0.0);
    let mut lb = LaneBadge::new(BadgeSettings::default());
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
                let b = lb.step(o, None);
                writeln!(
                    out,
                    "{}",
                    serde_json::json!({"t": o.t, "held": o.held, "warn": o.warn, "sage": o.sage,
                        "eta": o.my_jg_walk.map(|d| d / lb.settings.speed), "me": [o.me.0, o.me.1],
                        "badge": b.as_ref().map(|b| b.kind.name()),
                        "text": b.as_ref().map(|b| b.text(&ours, &theirs))})
                )?;
            }
        }
    }
    Ok(())
}
