//! Steadies the minion layer's output for drawing. The layer reports each minion it reads on a
//! step (15 Hz), and a bar that is hard to read (nearly empty, behind a champion) drops out of a
//! step now and then. Drawn as is, minions blink. This keeps a minion's track:
//! - a new minion shows once it has been read on two steps (a one-step misread never shows);
//! - a minion missed for up to `GRACE_S` keeps its last bar;
//! - the shown fill is smoothed;
//! - "hit now" comes on at once and goes off only after two steps without it.
//! - when the layer loses a bar and starts a new track on it (a new id next to where a track
//!   just went), the new id takes over the old track, so the minion keeps its id and stays up.
//!
//! Deaths (units with `since`) pass through and end the track.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

/// how long a missed minion keeps its last bar (s)
pub const GRACE_S: f64 = 0.4;
/// steps a new minion must be read on before it shows
const SHOW_AFTER: u32 = 2;
/// steps without "hit now" before the flag goes off
const HITNOW_OFF_AFTER: u32 = 2;
/// weight of a new reading in the shown fill
const FILL_NEW: f64 = 0.6;
/// a new id this close (|dx| + |dy| of the bar's corner, analysis px) to a track not read on
/// this step continues that track
const REID_PX: f64 = 40.0;

struct Track {
    unit: Value,
    fill: f64,
    seen: u32,
    last_t: f64,
    hitnow: bool,
    no_hitnow: u32,
}

#[derive(Default)]
pub struct MinionSmoother {
    tracks: HashMap<String, Track>,
    /// the layer's id -> the track (display id) it continues
    alias: HashMap<String, String>,
}

impl MinionSmoother {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.tracks.clear();
        self.alias.clear();
    }

    /// The track a reading of the layer's id `raw` continues (its own when new and unmatched).
    fn track_id(&mut self, raw: &str, bar: (f64, f64), seen_now: &HashSet<String>) -> String {
        if let Some(d) = self.alias.get(raw) {
            if self.tracks.contains_key(d) {
                return d.clone();
            }
        }
        if self.tracks.contains_key(raw) {
            return raw.to_string();
        }
        let near = self
            .tracks
            .iter()
            .filter(|(id, _)| !seen_now.contains(*id))
            .map(|(id, tr)| {
                let b = &tr.unit["bar"];
                let d = (b[0].as_f64().unwrap_or(1e9) - bar.0).abs()
                    + (b[1].as_f64().unwrap_or(1e9) - bar.1).abs();
                (d, id.clone())
            })
            .filter(|(d, _)| *d < REID_PX)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let id = near.map(|(_, id)| id).unwrap_or_else(|| raw.to_string());
        self.alias.insert(raw.to_string(), id.clone());
        id
    }

    /// The minion units to draw for a step at `t`, from what the layer read on it.
    pub fn step(&mut self, t: f64, units: Vec<Value>) -> Vec<Value> {
        let mut out = Vec::new();
        let mut seen_now = HashSet::new();
        for mut u in units {
            let raw = u["id"].as_str().unwrap_or_default().to_string();
            if u.get("since").is_some() {
                let id = self.alias.remove(&raw).unwrap_or(raw.clone());
                self.tracks.remove(&id);
                u["id"] = json!(id);
                out.push(u);
                continue;
            }
            let bar = (
                u["bar"][0].as_f64().unwrap_or(0.0),
                u["bar"][1].as_f64().unwrap_or(0.0),
            );
            let id = self.track_id(&raw, bar, &seen_now);
            u["id"] = json!(id);
            seen_now.insert(id.clone());
            let raw_fill = u["fill"].as_f64().unwrap_or(0.0);
            let raw_hit = u["state"] == "hitnow";
            let tr = self.tracks.entry(id).or_insert(Track {
                unit: Value::Null,
                fill: raw_fill,
                seen: 0,
                last_t: t,
                hitnow: false,
                no_hitnow: 0,
            });
            tr.seen += 1;
            tr.last_t = t;
            if tr.seen > 1 {
                tr.fill = FILL_NEW * raw_fill + (1.0 - FILL_NEW) * tr.fill;
            }
            if raw_hit {
                tr.hitnow = true;
                tr.no_hitnow = 0;
            } else if tr.hitnow {
                tr.no_hitnow += 1;
                if tr.no_hitnow >= HITNOW_OFF_AFTER {
                    tr.hitnow = false;
                }
            }
            let mut shown = u;
            shown["fill"] = json!((tr.fill * 1000.0).round() / 1000.0);
            shown["state"] = if tr.hitnow {
                json!("hitnow")
            } else {
                Value::Null
            };
            tr.unit = shown;
            if tr.seen >= SHOW_AFTER {
                out.push(tr.unit.clone());
            }
        }
        self.tracks.retain(|id, tr| {
            if seen_now.contains(id) {
                return true;
            }
            let keep = t - tr.last_t <= GRACE_S;
            if keep && tr.seen >= SHOW_AFTER {
                out.push(tr.unit.clone());
            }
            keep
        });
        let tracks = &self.tracks;
        self.alias.retain(|_, d| tracks.contains_key(d));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: &str, fill: f64, hit: bool) -> Value {
        json!({"id": id, "kind": "minion", "bar": [0, 0, 10, 2], "fill": fill, "state": if hit { json!("hitnow") } else { Value::Null }})
    }

    fn ids(v: &[Value]) -> Vec<&str> {
        let mut v: Vec<&str> = v.iter().map(|u| u["id"].as_str().unwrap()).collect();
        v.sort();
        v
    }

    #[test]
    fn a_one_step_misread_never_shows() {
        let mut s = MinionSmoother::new();
        assert!(s.step(0.0, vec![m("m1", 0.03, false)]).is_empty());
        assert!(s.step(0.066, vec![]).is_empty());
    }

    #[test]
    fn a_missed_minion_keeps_its_bar_for_the_grace_period() {
        let mut s = MinionSmoother::new();
        s.step(0.0, vec![m("m1", 0.5, false)]);
        assert_eq!(ids(&s.step(0.066, vec![m("m1", 0.5, false)])), ["m1"]);
        assert_eq!(ids(&s.step(0.133, vec![])), ["m1"]);
        assert_eq!(ids(&s.step(0.4, vec![])), ["m1"]);
        assert!(s.step(0.5, vec![]).is_empty());
    }

    #[test]
    fn hit_now_goes_off_only_after_two_steps_without_it() {
        let mut s = MinionSmoother::new();
        s.step(0.0, vec![m("m1", 0.1, false)]);
        assert_eq!(
            s.step(0.066, vec![m("m1", 0.1, true)])[0]["state"],
            "hitnow"
        );
        assert_eq!(
            s.step(0.133, vec![m("m1", 0.1, false)])[0]["state"],
            "hitnow"
        );
        assert!(s.step(0.2, vec![m("m1", 0.1, false)])[0]["state"].is_null());
    }

    #[test]
    fn a_new_id_next_to_a_lost_track_continues_it() {
        let mut s = MinionSmoother::new();
        let at = |id: &str, x: i64| json!({"id": id, "kind": "minion", "bar": [x, 100, x + 60, 104], "fill": 0.5, "state": null});
        s.step(0.0, vec![at("m1", 500), at("m2", 800)]);
        s.step(0.066, vec![at("m1", 502), at("m2", 800)]);
        // the layer loses m1 and starts m9 just beside it
        let out = s.step(0.133, vec![at("m9", 510), at("m2", 801)]);
        assert_eq!(ids(&out), ["m1", "m2"]);
        let out = s.step(0.2, vec![at("m9", 512), at("m2", 801)]);
        assert_eq!(ids(&out), ["m1", "m2"]);
        // far from any lost track: a minion of its own (not shown before its second read)
        assert_eq!(
            ids(&s.step(0.266, vec![at("m9", 514), at("m2", 801), at("m7", 1200)])),
            ["m1", "m2"]
        );
    }

    #[test]
    fn the_fill_is_smoothed_and_a_death_ends_the_track() {
        let mut s = MinionSmoother::new();
        s.step(0.0, vec![m("m1", 1.0, false)]);
        let f = s.step(0.066, vec![m("m1", 0.0, false)])[0]["fill"]
            .as_f64()
            .unwrap();
        assert!((f - 0.4).abs() < 1e-9, "{f}");
        let mut death = m("m1", 0.0, false);
        death["since"] = json!(0.0);
        assert_eq!(s.step(0.133, vec![death]).len(), 1);
        assert!(s.step(0.2, vec![]).is_empty());
    }
}
