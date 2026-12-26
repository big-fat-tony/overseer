//! Adapter between the live analysis' lines and the jungle camp tracker (domain::jungle_camps).
//!
//! The analysis (tools/live/live.py today, the in-process port later) says in its `hello` who the enemy
//! jungler is and how map units land on the video (`jungle_setup`), and sends what the minimap and HUD
//! readers saw in each chunk (`jungle_obs`, see `ObsIn`). This feeds the tracker and adds one "camps"
//! span a second to the chunk's `jungle` list (so the player's live state needs no change):
//!
//! ```text
//! {id, t0, t1, kind: "camps", camps: [{id, pos, text, alpha, his}],
//!  jungler: {champion, pos, place, p} | null, places: [{label, p}], next: [{label, p, pos}],
//!  cs: {camp, lane}, route: [{id, p, pos}], tab_hint: text | null}
//! ```
//!
//! positions in source px (the overlay's frame), times in recording seconds.
//!
//! Tab scoreboard reads come as `tab: [left, right]` jungle-row CS; his is the left one when he's blue.
//!
//! With the game's replay decoded (`jungle_replay` in the hello, from `<recording>.jungle.json`), each
//! time he shows on the minimap the tracker gets his exact monster and lane CS then (what Tab would have
//! said), and the spans carry the missed-Tab moments as `tab_hint` for a few seconds.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::domain::jungle_camps::{Estimate, Obs, Priors, Setup, Tracker};

/// first id of the camp spans (the jungle layer's own spans count up from 1)
const ID0: u64 = 2_000_000_000;
const EVERY_S: f64 = 1.0;

#[derive(Debug, Clone, Deserialize)]
pub struct Cal {
    pub ax: f64,
    pub bx: f64,
    pub ay: f64,
    pub by: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JungleSetup {
    /// the enemy jungler (Data Dragon name)
    pub jungler: String,
    /// his team, 100 / 200, when known (else guessed from the allies' icons at the start)
    pub team: Option<u16>,
    /// minimap crop px -> map units fit (tools/minimap calib.json)
    pub cal: Cal,
    /// the minimap crop's top left in a 1440p frame
    pub crop: [f64; 2],
    /// source px per 1440p px
    pub k: f64,
    #[serde(default)]
    pub patch: Option<String>,
    /// from the decoded replay, when there is one
    #[serde(default)]
    pub replay: Option<ReplayIn>,
}

/// What the decoded replay adds (tools/replay/streams/camps/sidecar.py).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReplayIn {
    /// his monster CS: [game s, CS] at each change
    #[serde(default)]
    pub jungle_cs: Vec<[f64; 2]>,
    /// his lane CS: [game s, CS]
    #[serde(default)]
    pub lane_cs: Vec<[f64; 2]>,
    /// moments he showed and Tab would have told you his clear: {t: game s, text}
    #[serde(default)]
    pub missed_tab: Vec<MissedTab>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MissedTab {
    pub t: f64,
    pub text: String,
}

/// the last value at or before `t` of a [t, v] list sorted by t
fn at_time(list: &[[f64; 2]], t: f64) -> Option<u32> {
    list.iter()
        .take_while(|r| r[0] <= t)
        .last()
        .map(|r| r[1].max(0.0) as u32)
}

/// replay CS goes in at most this often while he's in sight
const REPLAY_CS_EVERY_S: f64 = 3.0;
/// a missed-Tab hint shows this long after the moment
const HINT_S: f64 = 8.0;

/// One reading, as the analysis sends it.
#[derive(Debug, Clone, Deserialize)]
pub struct ObsIn {
    /// recording second
    pub t: f64,
    /// game second
    pub gt: f64,
    /// the enemy jungler on the minimap (map units), if he was there
    #[serde(default)]
    pub j: Option<[f64; 2]>,
    /// ally icons on the minimap (map units); absent: the minimap wasn't read
    #[serde(default)]
    pub a: Option<Vec<[f64; 2]>>,
    /// his CS on the Tab scoreboard, when it was open
    #[serde(default)]
    pub cs: Option<u32>,
    /// camps seen up / cleared
    #[serde(default)]
    pub camps: Vec<CampIn>,
    /// the Tab scoreboard's jungle-row CS, [left panel, right panel] (blue is left)
    #[serde(default)]
    pub tab: Option<[Option<u32>; 2]>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CampIn {
    pub id: String,
    pub alive: bool,
}

#[derive(Default)]
pub struct CampsLive {
    setup: Option<JungleSetup>,
    tracker: Option<Tracker>,
    /// readings held until his team is known
    held: Vec<ObsIn>,
    last_emit: Option<f64>,
    last_replay_cs: f64,
    n: u64,
}

impl CampsLive {
    pub fn new() -> CampsLive {
        CampsLive::default()
    }

    /// One line from the analysis -> the line to pass on instead (None: pass it on unchanged).
    pub fn on_line(&mut self, line: &str) -> Option<String> {
        if !(line.contains("jungle_setup")
            || line.contains("jungle_obs")
            || line.contains("\"reset\""))
        {
            return None;
        }
        let mut v: Value = serde_json::from_str(line).ok()?;
        match v.get("type").and_then(Value::as_str) {
            Some("hello") => {
                self.setup = v
                    .get("jungle_setup")
                    .and_then(|s| serde_json::from_value(s.clone()).ok());
                self.restart();
                None
            }
            Some("reset") => {
                self.restart();
                None
            }
            Some("chunk") => {
                let obs: Vec<ObsIn> = v
                    .get("jungle_obs")
                    .and_then(|o| serde_json::from_value(o.clone()).ok())
                    .unwrap_or_default();
                if obs.is_empty() {
                    return None;
                }
                let spans = self.feed(obs);
                if let Some(o) = v.as_object_mut() {
                    o.remove("jungle_obs");
                    if !spans.is_empty() {
                        let list = o.entry("jungle").or_insert_with(|| json!([]));
                        if let Some(a) = list.as_array_mut() {
                            a.extend(spans);
                        }
                    }
                }
                Some(v.to_string())
            }
            _ => None,
        }
    }

    fn restart(&mut self) {
        self.tracker = None;
        self.held.clear();
        self.last_emit = None;
        self.last_replay_cs = f64::NEG_INFINITY;
    }

    /// Feeds readings in order; returns the camp spans due.
    pub fn feed(&mut self, obs: Vec<ObsIn>) -> Vec<Value> {
        let Some(setup) = self.setup.clone() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for o in obs {
            if self.tracker.is_none() {
                let team = setup.team.or_else(|| guess_team(&self.held, &o));
                match team {
                    Some(team) => {
                        let pri = Priors::for_patch(setup.patch.as_deref().unwrap_or(""));
                        self.tracker = Some(Tracker::new(pri, Setup::new(&setup.jungler, team)));
                        for h in std::mem::take(&mut self.held) {
                            self.apply(&h);
                        }
                    }
                    None => {
                        self.held.push(o);
                        continue;
                    }
                }
            }
            self.apply(&o);
            if self.last_emit.is_none_or(|t| o.t - t >= EVERY_S || o.t < t) {
                self.last_emit = Some(o.t);
                let Some(tr) = self.tracker.as_mut() else {
                    continue;
                };
                let est = tr.estimate(o.gt);
                self.n += 1;
                out.push(span(ID0 + self.n, o.t, o.t + EVERY_S * 1.05, &est, &setup));
            }
        }
        out
    }

    fn apply(&mut self, o: &ObsIn) {
        let Some(tr) = self.tracker.as_mut() else {
            return;
        };
        if o.gt < tr.time() - 0.01 {
            return; // older than what's been played: a straggler
        }
        if let Some([x, y]) = o.j {
            tr.observe(&Obs::Seen { t: o.gt, x, y });
            if let Some(a) = &o.a {
                tr.observe(&Obs::Allies {
                    t: o.gt,
                    allies: a.iter().map(|p| (p[0], p[1])).collect(),
                });
            }
        } else if let Some(a) = &o.a {
            tr.observe(&Obs::Unseen {
                t: o.gt,
                allies: a.iter().map(|p| (p[0], p[1])).collect(),
            });
        }
        if let Some(cs) = o.cs {
            tr.observe(&Obs::Scoreboard { t: o.gt, cs });
        }
        let his_panel = if tr.team() == 100 { 0 } else { 1 };
        if let Some(cs) = o.tab.and_then(|p| p[his_panel]) {
            tr.observe(&Obs::Scoreboard { t: o.gt, cs });
        }
        let replay = self.setup.as_ref().and_then(|s| s.replay.as_ref());
        if let (Some(r), Some(_)) = (replay, o.j) {
            if o.gt - self.last_replay_cs >= REPLAY_CS_EVERY_S || o.gt < self.last_replay_cs {
                self.last_replay_cs = o.gt;
                if let Some(cs) = at_time(&r.lane_cs, o.gt) {
                    tr.observe(&Obs::LaneCs { t: o.gt, cs });
                }
                if let Some(cs) = at_time(&r.jungle_cs, o.gt) {
                    tr.observe(&Obs::JungleCs { t: o.gt, cs });
                }
            }
        }
        for c in &o.camps {
            tr.observe(&Obs::Camp {
                t: o.gt,
                camp: c.id.clone(),
                alive: c.alive,
            });
        }
        tr.advance(o.gt);
    }
}

/// His team from where the allies' icons start: allies in the red half -> he is blue (100).
/// None until a reading near the start has ally icons (or 90 s have gone by: then blue).
fn guess_team(held: &[ObsIn], o: &ObsIn) -> Option<u16> {
    for r in held.iter().chain(std::iter::once(o)) {
        if let Some(a) = r.a.as_ref().filter(|a| !a.is_empty()) {
            let s: f64 = a.iter().map(|p| p[0] + p[1]).sum::<f64>() / a.len() as f64;
            return Some(if s > 14800.0 { 100 } else { 200 });
        }
    }
    (o.gt > 90.0).then_some(100)
}

/// map units -> source px on the video's minimap
fn to_src(s: &JungleSetup, x: f64, y: f64) -> [f64; 2] {
    let px = (s.cal.ax * x + s.cal.bx + s.crop[0]) * s.k;
    let py = (s.cal.ay * y + s.cal.by + s.crop[1]) * s.k;
    [px.round(), py.round()]
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn span(id: u64, t0: f64, t1: f64, e: &Estimate, s: &JungleSetup) -> Value {
    let pos_of = |label: &str| {
        e.camps
            .iter()
            .find(|c| c.id == label)
            .map(|c| (c.x, c.y))
            .or(match label {
                "lane_top" => Some((2300.0, 12400.0)),
                "lane_mid" => Some((7400.0, 7400.0)),
                "lane_bot" => Some((12400.0, 2300.0)),
                _ => None,
            })
    };
    let camps: Vec<Value> = e
        .camps
        .iter()
        .filter(|c| c.his)
        .map(|c| {
            json!({"id": c.id, "pos": to_src(s, c.x, c.y), "text": c.text, "alpha": r2(c.conf.clamp(0.15, 1.0)),
                   "up": r2(c.p_up), "known": c.known})
        })
        .collect();
    let jungler = e.places.first().zip(e.pos).map(|(p, (x, y))| {
        json!({"champion": s.jungler, "pos": to_src(s, x, y), "place": p.label, "p": r2(p.p)})
    });
    let next: Vec<Value> = e
        .next
        .iter()
        .take(4)
        .map(|n| {
            json!({"label": n.label, "p": r2(n.p), "pos": pos_of(&n.label).map(|(x, y)| to_src(s, x, y))})
        })
        .collect();
    let places: Vec<Value> = e
        .places
        .iter()
        .take(4)
        .map(|p| json!({"label": p.label, "p": r2(p.p)}))
        .collect();
    let route: Vec<Value> = e
        .route
        .iter()
        .map(|r| json!({"id": r.label, "p": r2(r.p), "pos": pos_of(&r.label).map(|(x, y)| to_src(s, x, y))}))
        .collect();
    let tab_hint = s.replay.as_ref().and_then(|r| {
        r.missed_tab
            .iter()
            .find(|m| e.t >= m.t && e.t < m.t + HINT_S)
            .map(|m| m.text.clone())
    });
    json!({
        "id": id, "t0": r2(t0), "t1": r2(t1), "kind": "camps", "gt": r2(e.t),
        "camps": camps, "jungler": jungler, "places": places, "next": next,
        "cs": {"camp": r2(e.camp_cs), "lane": r2(e.lane_cs)}, "route": route, "tab_hint": tab_hint,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello() -> String {
        json!({"type": "hello", "jungle_setup": {"jungler": "Ekko", "team": null,
            "cal": {"ax": 0.0343, "bx": 28.95, "ay": -0.0334, "by": 528.78}, "crop": [2000, 880], "k": 0.75}})
        .to_string()
    }

    #[test]
    fn with_the_replay_his_cs_goes_in_when_he_shows_and_missed_tabs_become_hints() {
        let mut a = CampsLive::new();
        let mut h: Value = serde_json::from_str(&hello()).unwrap();
        h["jungle_setup"]["team"] = json!(100);
        h["jungle_setup"]["replay"] = json!({"jungle_cs": [[82.0, 4.0], [105.0, 8.0], [128.0, 12.0]],
            "lane_cs": [], "missed_tab": [{"t": 133.0, "text": "Ekko showed at 2:13: Tab would have shown 12 CS"}]});
        a.on_line(&h.to_string());
        let obs: Vec<Value> = (0..20)
            .map(|i| {
                let gt = 130.0 + i as f64 * 0.5;
                json!({"t": gt + 76.5, "gt": gt, "j": [7000.0, 5000.0], "a": []})
            })
            .collect();
        let line = json!({"type": "chunk", "jungle_obs": obs}).to_string();
        let out: Value = serde_json::from_str(&a.on_line(&line).unwrap()).unwrap();
        let spans = out["jungle"].as_array().unwrap();
        let first = &spans[0];
        assert!(
            (first["cs"]["camp"].as_f64().unwrap() - 12.0).abs() < 2.5,
            "{}",
            first["cs"]
        );
        assert!(spans
            .iter()
            .any(|s| s["tab_hint"].as_str().is_some_and(|t| t.contains("2:13"))));
        assert!(spans.last().unwrap()["route"].is_array());
    }

    #[test]
    fn a_tab_read_uses_his_panel() {
        let mut a = CampsLive::new();
        let mut h: Value = serde_json::from_str(&hello()).unwrap();
        h["jungle_setup"]["team"] = json!(100);
        a.on_line(&h.to_string());
        // he's blue: the left panel's 24 (six camps by 3:20), not our jungler's 4
        let line = json!({"type": "chunk", "jungle_obs": [{"t": 276.5, "gt": 200.0, "a": [], "tab": [24, 4]}]});
        let out: Value = serde_json::from_str(&a.on_line(&line.to_string()).unwrap()).unwrap();
        let camp = out["jungle"][0]["cs"]["camp"].as_f64().unwrap();
        assert!(camp > 16.0, "camp CS {camp}");
    }

    #[test]
    fn lines_without_jungle_data_pass_unchanged() {
        let mut a = CampsLive::new();
        assert!(a
            .on_line(r#"{"type":"status","state":"analysing"}"#)
            .is_none());
        assert!(a
            .on_line(r#"{"type":"chunk","session":1,"frames":[]}"#)
            .is_none());
    }

    #[test]
    fn chunks_get_camp_spans_once_a_second_and_lose_the_readings() {
        let mut a = CampsLive::new();
        assert!(a.on_line(&hello()).is_none());
        // allies start in the red fountain: the enemy jungler is blue
        let obs: Vec<Value> = (0..30)
            .map(|i| {
                let gt = 10.0 + i as f64 * 0.2;
                json!({"t": gt + 76.5, "gt": gt, "a": [[14100.0, 14150.0]]})
            })
            .collect();
        let line = json!({"type": "chunk", "session": 1, "frames": [], "jungle": [{"id": 1, "t0": 1, "t1": 2}],
                          "jungle_obs": obs})
        .to_string();
        let out: Value = serde_json::from_str(&a.on_line(&line).expect("rewritten")).unwrap();
        assert!(out.get("jungle_obs").is_none());
        let j = out["jungle"].as_array().unwrap();
        assert_eq!(j[0]["id"], 1, "the jungle layer's own span stays first");
        let camps: Vec<&Value> = j.iter().filter(|s| s["kind"] == "camps").collect();
        assert!(
            (5..=7).contains(&camps.len()),
            "{} spans for 6 s",
            camps.len()
        );
        let c = &camps[0];
        assert_eq!(
            c["camps"].as_array().unwrap().len(),
            8,
            "his 6 camps and the 2 scuttles"
        );
        assert!(
            c["camps"][0]["id"].as_str().unwrap().starts_with('b')
                || c["camps"][0]["id"].as_str().unwrap().starts_with('s')
        );
        // the minimap is the bottom right of a 2560x1440 frame (0.75 of it at 1080p)
        let p = c["camps"][0]["pos"].as_array().unwrap();
        let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
        assert!(
            x > 2000.0 * 0.75 && x < 2560.0 * 0.75 && y > 880.0 * 0.75 && y < 1440.0 * 0.75,
            "{x},{y}"
        );
        // before the first spawn every camp is a known timer
        assert!(
            c["camps"][0]["text"].as_str().unwrap().contains(':'),
            "{}",
            c["camps"][0]["text"]
        );
    }

    #[test]
    fn a_reset_starts_the_tracker_over() {
        let mut a = CampsLive::new();
        a.on_line(&hello());
        a.feed(vec![ObsIn {
            t: 100.0,
            gt: 20.0,
            j: None,
            a: Some(vec![[500.0, 500.0]]),
            cs: None,
            camps: vec![],
            tab: None,
        }]);
        assert!(a.tracker.is_some());
        a.on_line(r#"{"type":"reset","session":2,"start":300}"#);
        assert!(a.tracker.is_none());
    }

    #[test]
    fn the_team_is_guessed_from_the_allies_or_defaults_after_90_s() {
        let o = |gt: f64, a: Option<Vec<[f64; 2]>>| ObsIn {
            t: gt,
            gt,
            j: None,
            a,
            cs: None,
            camps: vec![],
            tab: None,
        };
        assert_eq!(
            guess_team(&[], &o(5.0, Some(vec![[400.0, 500.0]]))),
            Some(200)
        );
        assert_eq!(
            guess_team(&[], &o(5.0, Some(vec![[14000.0, 14000.0]]))),
            Some(100)
        );
        assert_eq!(guess_team(&[], &o(5.0, Some(vec![]))), None);
        assert_eq!(guess_team(&[], &o(95.0, None)), Some(100));
    }
}
