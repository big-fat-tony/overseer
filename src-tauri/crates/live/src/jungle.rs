//! Jungle layer (tools/live/jungle.py): the enemy jungler's last sighting on the minimap, and a
//! conservative "could be near" — from the last confirmed sighting he can have walked at most
//! `reach_speed` x the time since; the warning is on while that reach circle comes within
//! `near_units` of the player and the sighting is younger than `max_age_s`.
//!
//! Spans out: {id, t0, t1, champion, pos [x, y] (source px), seen_t, r0, grow, warn, color, text?};
//! a changed span is re-sent under its id.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::jungle_track::Tracker;
use super::minimap::{Calib, MmDet, CROP};

/// first id of the heat spans (one a second: {id, t0, t1, kind: "heat", cells: [[x, y, w]]}, source
/// px, w = 1..100 relative to the likeliest cell)
const HEAT_ID0: u64 = 1_000_000_000;

/// jungle.py's constants.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct JungleSettings {
    pub reach_speed: f64,
    pub near_units: f64,
    pub max_age_s: f64,
    pub show_s: f64,
    pub start_r: f64,
    pub seen_near: f64,
    pub min_conf: f64,
    pub confirm_s: f64,
    pub confirm_units: f64,
    pub update_s: f64,
}

impl Default for JungleSettings {
    fn default() -> Self {
        Self {
            reach_speed: 330.0,
            near_units: 3000.0,
            max_age_s: 15.0,
            show_s: 45.0,
            start_r: 300.0,
            seen_near: 3500.0,
            min_conf: 0.7,
            confirm_s: 0.5,
            confirm_units: 1500.0,
            update_s: 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Seen,
    Could,
    Near,
    /// the movement model's warning while his last sighting is too old to show (pos = likeliest cell)
    Maybe,
}

impl Kind {
    fn color(self) -> &'static str {
        match self {
            Kind::Seen => "#ffc828",
            Kind::Could => "#ff8c00",
            Kind::Near => "#ff3c3c",
            Kind::Maybe => "#ff8c00",
        }
    }
}

/// One overlay span.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Span {
    pub id: u64,
    pub t0: f64,
    pub t1: f64,
    pub champion: String,
    pub pos: [i64; 2],
    pub seen_t: f64,
    pub r0: f64,
    pub grow: f64,
    pub warn: bool,
    /// pos is the model's likeliest cell, not a sighting
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub guess: bool,
    pub color: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip)]
    kind: Option<Kind>,
    #[serde(skip)]
    dirty: bool,
}

pub struct JungleWatch {
    pub jungler: String,
    pub player: String,
    pub cal: Calib,
    /// source px per 1440p px
    pub k: f64,
    pub settings: JungleSettings,
    seen: Option<(f64, f64, f64)>,
    cand: Option<(f64, f64, f64)>,
    me: Option<(f64, f64, f64)>,
    cur: Option<Span>,
    done: Vec<Span>,
    nid: u64,
    pub warn_s: f64,
    pub total_s: f64,
    last_t: Option<f64>,
    /// the movement model + gank-risk trees (jungle_track.rs); None: the reach circle alone
    track: Option<Tracker>,
    heat: Vec<Value>,
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round_ties_even() / 100.0
}

impl JungleWatch {
    /// JungleWatch(jungler, player, cal, src_scale): Data Dragon ids.
    pub fn new(
        jungler: &str,
        player: &str,
        cal: Calib,
        src_scale: f64,
        settings: JungleSettings,
    ) -> Self {
        Self {
            jungler: jungler.to_string(),
            player: player.to_string(),
            cal,
            k: src_scale,
            settings,
            seen: None,
            cand: None,
            me: None,
            cur: None,
            done: Vec::new(),
            nid: 0,
            warn_s: 0.0,
            total_s: 0.0,
            last_t: None,
            track: None,
            heat: Vec::new(),
        }
    }

    /// The movement model takes over the warning (and the reach circle gives way to its heat map).
    pub fn with_track(mut self, track: Tracker) -> Self {
        self.track = Some(track);
        self
    }

    /// The model's current output, when it is fresh (game second within 2 s of t).
    fn model(&self, t: f64) -> Option<&super::jungle_track::TrackOut> {
        let tr = self.track.as_ref()?;
        tr.out
            .as_ref()
            .filter(|o| (t - tr.game_start() - o.t).abs() <= 2.0)
    }

    pub fn to_src(&self, x: f64, y: f64) -> [i64; 2] {
        let px = self.cal.ax * x + self.cal.bx + CROP.0 as f64;
        let py = self.cal.ay * y + self.cal.by + CROP.1 as f64;
        [
            (px * self.k).round_ties_even() as i64,
            (py * self.k).round_ties_even() as i64,
        ]
    }

    pub fn px_per_unit(&self) -> f64 {
        self.cal.ax.abs() * self.k
    }

    /// What he could be now, and the distance from the player to the reach circle.
    pub fn state(&self, t: f64) -> (Option<Kind>, Option<f64>) {
        let st = &self.settings;
        let Some((seen_t, sx, sy)) = self.seen else {
            return (self.model(t).filter(|o| o.warn).map(|_| Kind::Maybe), None);
        };
        let age = t - seen_t;
        let model = self.model(t);
        if age > st.show_s {
            return (model.filter(|o| o.warn).map(|_| Kind::Maybe), None);
        }
        let Some(me) = self.me.filter(|m| t - m.0 <= 5.0) else {
            return (Some(Kind::Seen), None);
        };
        let d = dist((sx, sy), (me.1, me.2));
        if age < 0.6 && d < st.seen_near {
            return (Some(Kind::Near), Some(d));
        }
        if let Some(o) = model {
            return (Some(if o.warn { Kind::Could } else { Kind::Seen }), None);
        }
        let reach = st.start_r + st.reach_speed * age;
        if age <= st.max_age_s && d - reach < st.near_units {
            return (Some(Kind::Could), Some(d - reach));
        }
        (Some(Kind::Seen), Some(d - reach))
    }

    pub fn feed(&mut self, t: f64, dets: &[MmDet]) {
        let st = self.settings;
        if let Some(last) = self.last_t {
            let dt = (t - last).clamp(0.0, 1.0);
            self.total_s += dt;
            if self.cur.as_ref().is_some_and(|c| c.warn) {
                self.warn_s += dt;
            }
        }
        self.last_t = Some(t);
        for d in dets {
            if d.champion == self.jungler && d.team == "enemy" {
                if d.conf < st.min_conf {
                    continue;
                }
                let at = (d.x, d.y);
                let near = |p: Option<(f64, f64, f64)>| {
                    p.is_some_and(|c| {
                        t - c.0 <= st.confirm_s && dist((c.1, c.2), at) <= st.confirm_units
                    })
                };
                if near(self.cand) || near(self.seen) {
                    self.seen = Some((t, d.x, d.y));
                }
                self.cand = Some((t, d.x, d.y));
            } else if d.champion == self.player && d.team == "ally" {
                self.me = Some((t, d.x, d.y));
            }
        }
        let fresh = self.track.as_mut().and_then(|tr| {
            let g0 = tr.game_start();
            tr.feed(t, dets)
                .then(|| tr.out.clone().map(|o| (g0, o)))
                .flatten()
        });
        if let Some((g0, o)) = fresh {
            let t0 = r2(o.t + g0);
            let cells: Vec<[i64; 3]> = o
                .heat
                .iter()
                .map(|&(x, y, w)| {
                    let [px, py] = self.to_src(x, y);
                    [px, py, (w * 100.0).round().max(1.0) as i64]
                })
                .collect();
            let cell = r2(self.px_per_unit() * super::jungle_track::CELL_UNITS);
            self.heat.push(json!({"id": HEAT_ID0 + o.t.max(0.0) as u64, "t0": t0, "t1": r2(t0 + 1.0),
                                  "kind": "heat", "cells": cells, "cell": cell, "risk": r2(o.held), "warn": o.warn}));
        }
        let (kind, _) = self.state(t);
        let Some(kind) = kind else {
            self.close(t);
            return;
        };
        let guess = kind == Kind::Maybe;
        let (seen_t, sx, sy) = if guess {
            let o = self.model(t).expect("Maybe needs the model");
            let (x, y, _) = o.heat.first().copied().unwrap_or((0.0, 0.0, 0.0));
            (t, x, y)
        } else {
            self.seen.expect("a state needs a sighting")
        };
        let ring = if self.track.is_some() { 0.0 } else { 1.0 };
        let moved = self
            .cur
            .as_ref()
            .is_some_and(|c| !guess && c.seen_t != r2(seen_t) && t - c.t0 >= st.update_s);
        if self.cur.as_ref().is_none_or(|c| c.kind != Some(kind)) || moved {
            self.close(t);
            let name = self.jungler.clone();
            let text = match kind {
                Kind::Near => Some(format!("{name} near")),
                Kind::Could => Some(format!("{name} could be near")),
                Kind::Maybe => Some(format!("{name} may be coming")),
                Kind::Seen => None,
            };
            self.nid += 1;
            let ppu = self.px_per_unit();
            self.cur = Some(Span {
                id: self.nid,
                t0: r2(t),
                t1: r2(t + 0.25),
                champion: if guess { String::new() } else { name },
                pos: self.to_src(sx, sy),
                seen_t: r2(seen_t),
                r0: (ring * st.start_r * ppu * 10.0).round_ties_even() / 10.0,
                grow: r2(ring * st.reach_speed * ppu),
                warn: kind != Kind::Seen,
                guess,
                color: kind.color(),
                text,
                kind: Some(kind),
                dirty: true,
            });
        } else if let Some(c) = &mut self.cur {
            c.t1 = r2(t + 0.25);
            c.dirty = true;
        }
    }

    fn close(&mut self, t: f64) {
        if let Some(mut c) = self.cur.take() {
            c.t1 = r2(c.t1.max(t));
            c.dirty = true;
            self.done.push(c);
        }
    }

    /// Spans changed since the last flush.
    pub fn flush(&mut self) -> Vec<Span> {
        let mut out: Vec<Span> = std::mem::take(&mut self.done)
            .into_iter()
            .filter(|s| s.dirty)
            .collect();
        if let Some(c) = &mut self.cur {
            if c.dirty {
                out.push(c.clone());
                c.dirty = false;
            }
        }
        for s in &mut out {
            s.dirty = false;
        }
        out
    }

    /// Heat spans since the last flush.
    pub fn flush_heat(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.heat)
    }

    pub fn dirty(&self) -> bool {
        !self.done.is_empty() || self.cur.as_ref().is_some_and(|c| c.dirty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn det(champion: &str, team: &'static str, x: f64, y: f64) -> MmDet {
        MmDet {
            champion: champion.into(),
            team,
            x,
            y,
            px: 0.0,
            py: 0.0,
            conf: 0.9,
            det: 0.9,
            cls: 0.9,
        }
    }

    #[test]
    fn a_confirmed_sighting_near_the_player_warns_then_fades_to_could() {
        let mut w = JungleWatch::new(
            "Ekko",
            "Ashe",
            Calib::default(),
            1.0,
            JungleSettings::default(),
        );
        let me = det("Ashe", "ally", 12000.0, 2000.0);
        w.feed(10.0, &[me.clone(), det("Ekko", "enemy", 11000.0, 3000.0)]);
        assert!(w.flush().is_empty(), "one read isn't a sighting");
        w.feed(10.2, &[me.clone(), det("Ekko", "enemy", 11050.0, 3000.0)]);
        let s = w.flush();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].text.as_deref(), Some("Ekko near"));
        w.feed(11.0, &[me]);
        let s = w.flush();
        assert_eq!(
            s.last().unwrap().text.as_deref(),
            Some("Ekko could be near")
        );
        assert!(w.warn_s > 0.0);
    }
}
