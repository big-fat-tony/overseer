//! The live overlay's champion logic (tools/live/livecore.py and the champion part of live.py's
//! Analyzer): the lane from the sidecar, levels, ranges, rings, who is who, ring states and
//! warnings, key-ability rows, and the segments / spans the stream re-sends while they're open.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{json, Value};

use super::abilities::{
    ability_state, key_state, knowledge_at, py_round, py_round_int, AbilityData, AbilityOut,
    KeyState, Know, LevelSource,
};
use super::camera::Camera;
use super::hb::{bar_team, enemy_crop, enemy_score, Team};
use super::image::Image;
use super::pan::{Pan, StunLabel};

pub const HITBOX: f64 = 65.0;
pub const DEFAULT_RANGE: i64 = 550;
/// attack ranges the prototype used; Data Dragon fills in every other champion
pub const PROTO_RANGE: [(&str, i64); 7] = [
    ("Ashe", 600),
    ("Xerath", 525),
    ("Caitlyn", 650),
    ("Thresh", 450),
    ("Twitch", 550),
    ("Lux", 550),
    ("Janna", 500),
];
/// cumulative XP at which each level starts
pub const XP_LEVELS: [f64; 18] = [
    0.0, 280.0, 660.0, 1140.0, 1720.0, 2400.0, 3180.0, 4060.0, 5040.0, 6120.0, 7300.0, 8580.0,
    9960.0, 11440.0, 13020.0, 14700.0, 16480.0, 18360.0,
];
/// a typical bot laner's level by game second, without a stored timeline
pub const TYPICAL_LEVEL: [(f64, i64); 18] = [
    (0.0, 1),
    (105.0, 2),
    (150.0, 3),
    (230.0, 4),
    (300.0, 5),
    (390.0, 6),
    (480.0, 7),
    (570.0, 8),
    (660.0, 9),
    (750.0, 10),
    (840.0, 11),
    (930.0, 12),
    (1020.0, 13),
    (1110.0, 14),
    (1200.0, 15),
    (1320.0, 16),
    (1440.0, 17),
    (1560.0, 18),
];
/// key-ability casts the video shows by a cue on the player (the STUNNED label)
pub const STUN_CUES: [(&str, &str); 1] = [("Thresh", "Q")];
pub const STUNNERS: [&str; 24] = [
    "Thresh",
    "Leona",
    "Nautilus",
    "Morgana",
    "Lux",
    "Blitzcrank",
    "Pyke",
    "Rell",
    "Alistar",
    "Braum",
    "Rakan",
    "Annie",
    "Brand",
    "Zyra",
    "Taric",
    "Maokai",
    "Poppy",
    "Sona",
    "Seraphine",
    "Swain",
    "Neeko",
    "Nami",
    "Bard",
    "Karma",
];
pub const Q_WINDUP_S: f64 = 0.5;
pub const Q_SPEED: f64 = 1900.0;
/// a stun-derived throw this close to a detected cast of that ability is the same throw (hooks.py)
pub const STUN_MATCH_S: f64 = 1.5;
/// shortest time a warning is shown (convert.py)
pub const MIN_FLAG_S: f64 = 0.75;
pub const DDRAGON_FALLBACK: &str = "16.24.1";

pub fn flag_color(kind: &str) -> &'static str {
    match kind {
        "window" | "free_hit" => "#1e8cff",
        "good_triangle" => "#3ce13c",
        "stepped_in" | "danger" => "#ff8c00",
        "hook_range" => "#ff3cdc",
        "your_turn" => "#30a46c",
        "their_turn" | "spacing_1v2" => "#e5484d",
        "spacing_alone" | "spacing_sup_away" => "#ff8c00",
        _ => "#ffffff",
    }
}

/// convert.py LEGEND
pub fn legend() -> Value {
    json!([
        {"state": "window", "color": "#1e8cff", "text": "Blue: you hit it, it can't hit you"},
        {"state": "triangle", "color": "#3ce13c", "text": "Green: you + support both reach it"},
        {"state": "danger", "color": "#ff8c00", "text": "Orange: you're hit and can't hit back / 2 reach you"},
        {"state": "hook", "color": "#ff3cdc", "text": "Magenta: in hook range with hook up"},
    ])
}

// --- the game: sidecar, champions, levels -----------------------------------------------------

pub fn sidecar_path(recording: &Path) -> PathBuf {
    recording.with_extension("game.json")
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lane {
    pub player: String,
    pub position: String,
    pub support: Option<String>,
    pub enemy_adc: Option<String>,
    pub enemy_sup: Option<String>,
    pub game_start_s: f64,
}

/// The bot lane from a recording's `.game.json`. A support player gets the ally ADC as partner.
pub fn lane_of(side: &Value) -> Lane {
    let me = side["champion"].as_str().unwrap_or_default().to_string();
    let pos = side["position"]
        .as_str()
        .filter(|p| !p.is_empty())
        .unwrap_or("BOTTOM")
        .to_string();
    let at = |team: &str, p: &str| {
        side[team].as_array().and_then(|xs| {
            xs.iter()
                .find(|x| x["position"].as_str() == Some(p))
                .and_then(|x| x["champion"].as_str().map(String::from))
        })
    };
    let partner = if pos == "UTILITY" {
        "BOTTOM"
    } else {
        "UTILITY"
    };
    let gs = side["gameStartS"]
        .as_f64()
        .filter(|v| *v != 0.0)
        .unwrap_or(0.0);
    Lane {
        support: at("allies", partner),
        enemy_adc: at("enemies", "BOTTOM"),
        enemy_sup: at("enemies", "UTILITY"),
        player: me,
        position: pos,
        game_start_s: gs,
    }
}

/// live.py's `started_ms`: the sidecar's startedAt (to the microsecond) + the game start, in ms.
pub fn started_ms(side: &Value, lane: &Lane) -> Option<f64> {
    let s = side["startedAt"].as_str()?;
    let t = chrono::DateTime::parse_from_rfc3339(s).ok()?;
    let micros = t.timestamp() as f64 * 1e6 + (t.timestamp_subsec_nanos() / 1000) as f64;
    Some(micros / 1000.0 + lane.game_start_s * 1000.0)
}

pub fn level_from_xp(xp: f64) -> i64 {
    XP_LEVELS
        .iter()
        .rposition(|&need| xp >= need)
        .map_or(1, |i| i as i64 + 1)
}

/// Champion levels by game second: Overseer's match-stats.db (per-minute XP, interpolated) when
/// the game is there, else a typical curve. `source` says which.
#[derive(Clone, Debug, Default)]
pub struct Levels {
    /// champ -> [(t s, xp, level)]
    pub per: HashMap<String, Vec<(f64, f64, i64)>>,
    pub game_id: Option<i64>,
}

impl Levels {
    pub fn new(per: HashMap<String, Vec<(f64, f64, i64)>>) -> Self {
        Self { per, game_id: None }
    }

    pub fn source(&self) -> &'static str {
        if self.per.is_empty() {
            "typical"
        } else {
            "timeline"
        }
    }

    /// Read-only. The game is the one starting nearest the recording (within 10 minutes).
    pub fn from_db(db: &Path, lane: &Lane, started_at_ms: Option<f64>) -> Self {
        let Some(started) = started_at_ms else {
            return Self::default();
        };
        if !db.is_file() {
            return Self::default();
        }
        Self::read_db(db, lane, started).unwrap_or_default()
    }

    fn read_db(db: &Path, lane: &Lane, started: f64) -> rusqlite::Result<Self> {
        use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
        let con = Connection::open_with_flags(
            db,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let game: Option<i64> = con
            .query_row(
                "SELECT game_id FROM games WHERE abs(played_at - ?1) < 600000 ORDER BY abs(played_at - ?1) LIMIT 1",
                params![started],
                |r| r.get(0),
            )
            .optional()?;
        let Some(game) = game else {
            return Ok(Self::default());
        };
        let (opp, duo) = if lane.position == "UTILITY" {
            (&lane.enemy_sup, &lane.enemy_adc)
        } else {
            (&lane.enemy_adc, &lane.enemy_sup)
        };
        let slots: HashMap<&str, Option<&String>> = [
            ("me", Some(&lane.player)),
            ("opp", opp.as_ref()),
            ("allyDuo", lane.support.as_ref()),
            ("enemyDuo", duo.as_ref()),
        ]
        .into_iter()
        .collect();
        let mut per: HashMap<String, Vec<(f64, f64, i64)>> = HashMap::new();
        let mut st = con.prepare(
            "SELECT slot, t_ms, xp, level FROM frames WHERE game_id = ?1 ORDER BY slot, minute",
        )?;
        let rows = st.query_map(params![game], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, f64>(1)?,
                r.get::<_, f64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        for row in rows {
            let (slot, t_ms, xp, lvl) = row?;
            if let Some(Some(champ)) = slots.get(slot.as_str()) {
                if !champ.is_empty() {
                    per.entry((*champ).clone())
                        .or_default()
                        .push((t_ms / 1000.0, xp, lvl));
                }
            }
        }
        Ok(Self {
            per,
            game_id: Some(game),
        })
    }
}

impl LevelSource for Levels {
    fn level(&self, champ: &str, t: f64) -> i64 {
        let Some(rows) = self.per.get(champ).filter(|r| !r.is_empty()) else {
            if t < 0.0 {
                return 1;
            }
            return TYPICAL_LEVEL
                .iter()
                .rev()
                .find(|(t0, _)| t >= *t0)
                .map_or(1, |x| x.1);
        };
        if t <= rows[0].0 {
            return rows[0].2;
        }
        for w in rows.windows(2) {
            let ((t0, x0, l0), (t1, x1, l1)) = (w[0], w[1]);
            if t0 <= t && t < t1 {
                let xp = x0 + (x1 - x0) * (t - t0) / (t1 - t0);
                return level_from_xp(xp).max(l0).min(l1);
            }
        }
        rows[rows.len() - 1].2
    }
}

// --- Data Dragon (public static data, cached a day) ---------------------------------------------

/// (version, champion id -> full data) from championFull.json in `cache`, fetched when older than a
/// day; offline it uses an older cache, or none.
pub fn ddragon(cache: &Path) -> (String, serde_json::Map<String, Value>) {
    let path = cache.join("championFull.json");
    let fresh = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| m.elapsed().ok())
        .is_some_and(|age| age.as_secs() < 86400);
    if !fresh {
        if let Err(e) = fetch_ddragon(&path) {
            log::info!("Data Dragon unreachable: {e:#}");
        }
    }
    let data: Option<Value> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    match data {
        Some(d) => (
            d["_version"]
                .as_str()
                .unwrap_or(DDRAGON_FALLBACK)
                .to_string(),
            d["data"].as_object().cloned().unwrap_or_default(),
        ),
        None => (DDRAGON_FALLBACK.to_string(), Default::default()),
    }
}

fn fetch_ddragon(path: &Path) -> Result<()> {
    const DD: &str = "https://ddragon.leagueoflegends.com";
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()?;
    let versions: Vec<String> = client
        .get(format!("{DD}/api/versions.json"))
        .send()?
        .error_for_status()?
        .json()?;
    let ver = versions.first().context("no Data Dragon version")?;
    let mut data: Value = client
        .get(format!("{DD}/cdn/{ver}/data/en_US/championFull.json"))
        .send()?
        .error_for_status()?
        .json()?;
    data["_version"] = Value::String(ver.clone());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_vec(&data)?)?;
    Ok(())
}

fn find_champ<'a>(champ: &str, champions: &'a serde_json::Map<String, Value>) -> Option<&'a Value> {
    champions
        .values()
        .find(|c| c["name"].as_str() == Some(champ) || c["id"].as_str() == Some(champ))
}

/// Attack range per champion: Data Dragon's `stats.attackrange`, else the prototype's, else 550.
pub fn ranges_for(
    champs: &[Option<String>],
    champions: &serde_json::Map<String, Value>,
) -> HashMap<String, i64> {
    let mut out = HashMap::new();
    for ch in champs.iter().flatten().filter(|c| !c.is_empty()) {
        let dd = find_champ(ch, champions)
            .and_then(|c| c["stats"]["attackrange"].as_f64())
            .filter(|r| *r != 0.0);
        let r = dd.map(|r| r as i64).unwrap_or_else(|| {
            PROTO_RANGE
                .iter()
                .find(|(n, _)| n == ch)
                .map_or(DEFAULT_RANGE, |x| x.1)
        });
        out.insert(ch.clone(), r);
    }
    out
}

/// The champion's resource ("Mana", "Energy", "" ...), None when Data Dragon doesn't know it.
/// The laners' mana costs (spacing.rs's mana-size spell split), for those that use mana.
pub fn mana_costs(
    champs: &[Option<String>],
    champions: &serde_json::Map<String, Value>,
) -> HashMap<String, crate::spacing::ManaCost> {
    champs
        .iter()
        .flatten()
        .filter_map(|c| {
            let m = crate::spacing::ManaCost::from_ddragon(find_champ(c, champions)?)?;
            Some((c.clone(), m))
        })
        .collect()
}

pub fn resource_of(champ: &str, champions: &serde_json::Map<String, Value>) -> Option<String> {
    find_champ(champ, champions).map(|c| c["partype"].as_str().unwrap_or_default().to_string())
}

/// {Q: "ThreshQ.png", ...} from Data Dragon.
pub fn spell_icons(
    champ: &str,
    champions: &serde_json::Map<String, Value>,
) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(spells) = find_champ(champ, champions).and_then(|c| c["spells"].as_array()) {
        for (k, sp) in ["Q", "W", "E", "R"].iter().zip(spells) {
            if let Some(f) = sp["image"]["full"].as_str() {
                out.insert(k.to_string(), f.to_string());
            }
        }
    }
    out
}

// --- rings -------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Ring {
    pub cx: f64,
    pub cy: f64,
    pub rx: f64,
    pub ry: f64,
    pub rot: f64,
}

/// The ground circle of `rng` units around `feet` (analysed px) as an ellipse in source px.
pub fn ring(cam: &Camera, feet: (f64, f64), rng: f64, scale: f64) -> Ring {
    let pts: Vec<(f64, f64)> = cam
        .circle(feet.0, feet.1, rng, 72)
        .into_iter()
        .map(|(x, y)| (x as f64 * scale, y as f64 * scale))
        .collect();
    let (cx, cy, rx, ry, rot) = ellipse_of(&pts);
    Ring {
        cx: py_round(cx, 1),
        cy: py_round(cy, 1),
        rx: py_round(rx, 1),
        ry: py_round(ry, 1),
        rot: py_round(rot, 4),
    }
}

/// convert.py `ellipse_of`: centre, semi-axes and rotation of the conic through `points` (the
/// least-squares conic: the smallest right singular vector of the design matrix).
pub fn ellipse_of(points: &[(f64, f64)]) -> (f64, f64, f64, f64, f64) {
    let n = points.len() as f64;
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    let mut sc = points
        .iter()
        .map(|p| (p.0 - mx).abs().max((p.1 - my).abs()))
        .fold(0.0, f64::max);
    if sc == 0.0 {
        sc = 1.0;
    }
    // normal matrix M^T M; its eigenvector of the smallest eigenvalue is M's last right singular vector
    let mut mtm = [[0.0f64; 6]; 6];
    for p in points {
        let (x, y) = ((p.0 - mx) / sc, (p.1 - my) / sc);
        let row = [x * x, x * y, y * y, x, y, 1.0];
        for i in 0..6 {
            for j in 0..6 {
                mtm[i][j] += row[i] * row[j];
            }
        }
    }
    let (vals, vecs) = jacobi_eigen(mtm);
    let k = (0..6)
        .min_by(|&a, &b| vals[a].total_cmp(&vals[b]))
        .unwrap_or(0);
    let v: Vec<f64> = (0..6).map(|i| vecs[i][k]).collect();
    let (a, b, c, d, e, f) = (v[0], v[1], v[2], v[3], v[4], v[5]);
    let den = b * b - 4.0 * a * c;
    let cx = (2.0 * c * d - b * e) / den;
    let cy = (2.0 * a * e - b * d) / den;
    let fc = a * cx * cx + b * cx * cy + c * cy * cy + d * cx + e * cy + f;
    // eigh of [[a, b/2], [b/2, c]], eigenvalues ascending
    let (q11, q12, q22) = (a, b / 2.0, c);
    let tr = q11 + q22;
    let disc = ((q11 - q22) * (q11 - q22) / 4.0 + q12 * q12).sqrt();
    let w = [tr / 2.0 - disc, tr / 2.0 + disc];
    let vec_for = |l: f64| -> (f64, f64) {
        let (x, y) = if q12.abs() > 1e-300 {
            (q12, l - q11)
        } else if (l - q11).abs() <= (l - q22).abs() {
            (1.0, 0.0)
        } else {
            (0.0, 1.0)
        };
        let nrm = x.hypot(y);
        (x / nrm, y / nrm)
    };
    let axes = [(-fc / w[0]).sqrt(), (-fc / w[1]).sqrt()];
    let i = if axes[1] > axes[0] { 1 } else { 0 };
    let (rx, ry) = (axes[i], axes[1 - i]);
    let ev = vec_for(w[i]);
    let mut rot = ev.1.atan2(ev.0);
    if rot > std::f64::consts::FRAC_PI_2 {
        rot -= std::f64::consts::PI;
    } else if rot < -std::f64::consts::FRAC_PI_2 {
        rot += std::f64::consts::PI;
    }
    (cx * sc + mx, cy * sc + my, rx * sc, ry * sc, rot)
}

/// Eigen decomposition of a symmetric 6x6 matrix (cyclic Jacobi): (values, vectors as columns).
fn jacobi_eigen(mut a: [[f64; 6]; 6]) -> ([f64; 6], [[f64; 6]; 6]) {
    let mut v = [[0.0; 6]; 6];
    for (i, r) in v.iter_mut().enumerate() {
        r[i] = 1.0;
    }
    for _ in 0..100 {
        let off: f64 = (0..6)
            .flat_map(|i| (0..6).filter(move |&j| j != i).map(move |j| (i, j)))
            .map(|(i, j)| a[i][j] * a[i][j])
            .sum();
        if off < 1e-30 {
            break;
        }
        for p in 0..5 {
            for q in p + 1..6 {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..6 {
                    let (akp, akq) = (a[k][p], a[k][q]);
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for k in 0..6 {
                    let (apk, aqk) = (a[p][k], a[q][k]);
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
                for row in v.iter_mut() {
                    let (vkp, vkq) = (row[p], row[q]);
                    row[p] = c * vkp - s * vkq;
                    row[q] = s * vkp + c * vkq;
                }
            }
        }
    }
    ([a[0][0], a[1][1], a[2][2], a[3][3], a[4][4], a[5][5]], v)
}

// --- who is who ---------------------------------------------------------------------------------

/// A detected champion as the logic sees it (live.py's det dicts).
#[derive(Clone, Debug, PartialEq)]
pub struct Champ {
    /// track id, -1 without one
    pub id: i64,
    pub team: Team,
    /// analysed-frame px, x0 y0 x1 y1 (float32 as the detector gives them)
    pub bbox: [f32; 4],
    pub feet: (f32, f32),
    /// ground position (units)
    pub ground: [f64; 2],
    pub name: String,
    pub sure: bool,
    pub range: i64,
    /// ground velocity (units/s)
    pub vel: Option<[f64; 2]>,
}

fn dist(a: &[f64; 2], b: &[f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Names detected champions from the lane: the player = the yellow bar; the ally nearest the
/// player = the support; the two enemies nearest the player = the enemy laners, told apart by
/// votes kept per track (a colour cue or a mana bar), else unsure ('?').
#[derive(Clone, Debug, Default)]
pub struct Naming {
    pub lane: Option<Lane>,
    pub res: HashMap<String, Option<String>>,
    pub votes: HashMap<i64, HashMap<String, f64>>,
}

impl Naming {
    pub fn new(lane: Lane, resources: HashMap<String, Option<String>>) -> Self {
        Self {
            lane: Some(lane),
            res: resources,
            votes: HashMap::new(),
        }
    }

    pub fn vote(&mut self, tid: i64, name: &str, w: f64) {
        *self
            .votes
            .entry(tid)
            .or_default()
            .entry(name.to_string())
            .or_insert(0.0) += w;
    }

    pub fn cue_votes(&mut self, tid: i64, colour_score: Option<f64>, has_mana: Option<bool>) {
        let lane = self.lane.clone().expect("lane");
        let (Some(a), Some(s)) = (lane.enemy_adc.clone(), lane.enemy_sup.clone()) else {
            // set comparisons with a missing laner never match; mana needs both resources
            return;
        };
        let pair = (a == "Caitlyn" && s == "Thresh") || (a == "Thresh" && s == "Caitlyn");
        if let (true, Some(cs)) = (pair, colour_score) {
            self.vote(tid, if cs > 0.01 { "Thresh" } else { "Caitlyn" }, 1.0);
        }
        let ra = self.res.get(&a).cloned().flatten();
        let rs = self.res.get(&s).cloned().flatten();
        if let (Some(hm), Some(ra), Some(rs)) = (has_mana, ra, rs) {
            if (ra == "Mana") != (rs == "Mana") {
                let mana_one = if ra == "Mana" { a.clone() } else { s.clone() };
                let other = if mana_one == a { s } else { a };
                self.vote(tid, if hm { &mana_one } else { &other }, 0.5);
            }
        }
    }

    fn score(&self, d: &Champ, n: &str) -> f64 {
        if d.id < 0 {
            return 0.0;
        }
        self.votes
            .get(&d.id)
            .and_then(|v| v.get(n))
            .copied()
            .unwrap_or(0.0)
    }

    /// Sets `name` and `sure` on each detection.
    pub fn name(&self, dets: &mut [Champ]) {
        let lane = self.lane.as_ref().expect("lane");
        let me = dets.iter().position(|d| d.team == Team::Me);
        let me_g = me.map(|i| dets[i].ground);
        for d in dets.iter_mut() {
            d.sure = true;
            d.name = match d.team {
                Team::Me => lane.player.clone(),
                Team::Ally => "Ally".into(),
                Team::Enemy => "Enemy".into(),
            };
        }
        let key = |d: &Champ| me_g.map_or(0.0, |g| dist(&d.ground, &g));
        if let Some(sup) = lane.support.as_ref().filter(|s| !s.is_empty()) {
            let mut near: Option<(usize, f64)> = None;
            for (i, d) in dets
                .iter()
                .enumerate()
                .filter(|(_, d)| d.team == Team::Ally)
            {
                let k = key(d);
                if near.is_none_or(|(_, b)| k < b) {
                    near = Some((i, k));
                }
            }
            if let Some((i, _)) = near {
                dets[i].name = sup.clone();
            }
        }
        let mut en: Vec<usize> = (0..dets.len())
            .filter(|&i| dets[i].team == Team::Enemy)
            .collect();
        if me_g.is_some() {
            // stable, as Python's sort
            en.sort_by(|&x, &y| key(&dets[x]).total_cmp(&key(&dets[y])));
        }
        en.truncate(2);
        let (Some(a), Some(s)) = (lane.enemy_adc.as_ref(), lane.enemy_sup.as_ref()) else {
            return;
        };
        if a.is_empty() || s.is_empty() || en.is_empty() {
            return;
        }

        let sure = if en.len() == 2 {
            let (d0, d1) = (&dets[en[0]], &dets[en[1]]);
            let keep = self.score(d0, a) + self.score(d1, s);
            let swap = self.score(d0, s) + self.score(d1, a);
            let (first, second) = if keep >= swap { (a, s) } else { (s, a) };
            dets[en[0]].name = first.clone();
            dets[en[1]].name = second.clone();
            (keep - swap).abs() >= 2.0
        } else {
            let d = &dets[en[0]];
            let (sa, ss) = (self.score(d, a), self.score(d, s));
            dets[en[0]].name = if sa >= ss { a.clone() } else { s.clone() };
            (sa - ss).abs() >= 2.0
        };
        for &i in &en {
            dets[i].sure = sure;
        }
    }
}

// --- relations and warnings ---------------------------------------------------------------------

/// A warning for one frame: `type` and `text`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Flag {
    #[serde(rename = "type")]
    pub kind: String,
    pub text: String,
}

fn flag(kind: &str, text: String) -> Flag {
    Flag {
        kind: kind.into(),
        text,
    }
}

/// Ring states and warnings for one frame (the prototype's rules). Returns (state by name, flags).
pub fn relations(
    dets: &[Champ],
    lane: &Lane,
    ab_states: &[(String, Vec<KeyState>)],
    prev_inrange: &mut HashMap<String, bool>,
) -> (HashMap<String, String>, Vec<Flag>) {
    let mut by: HashMap<&str, &Champ> = HashMap::new();
    for d in dets {
        by.insert(d.name.as_str(), d);
    }
    let get = |n: &Option<String>| n.as_deref().and_then(|n| by.get(n).copied());
    let p = by.get(lane.player.as_str()).copied();
    let sup = get(&lane.support);
    let theirs: Vec<&Champ> = [&lane.enemy_adc, &lane.enemy_sup]
        .into_iter()
        .filter_map(get)
        .collect();
    let gd = |x: &Champ, y: &Champ| dist(&x.ground, &y.ground);
    let reaches = |x: &Champ, y: &Champ| gd(x, y) <= x.range as f64 + HITBOX;
    let mut state: HashMap<String, String> = HashMap::new();
    let mut flags = Vec::new();
    let Some(p) = p else {
        prev_inrange.clear();
        return (state, flags);
    };
    let abil = |name: &str| -> &[KeyState] {
        ab_states
            .iter()
            .find(|(c, _)| c == name)
            .map_or(&[], |(_, v)| v.as_slice())
    };
    let hit_me: Vec<&Champ> = theirs.iter().copied().filter(|e| reaches(e, p)).collect();
    let i_hit = theirs.iter().any(|e| reaches(p, e));
    for e in &theirs {
        if reaches(p, e) && !reaches(e, p) {
            state.insert(e.name.clone(), "window".into());
        }
        if let Some(s) = sup {
            if reaches(p, e) && reaches(s, e) {
                state.insert(e.name.clone(), "triangle".into());
            }
        }
    }
    if hit_me.len() >= 2 || (!hit_me.is_empty() && !i_hit) {
        state.insert(p.name.clone(), "danger".into());
        let names: Vec<&str> = hit_me.iter().map(|e| e.name.as_str()).collect();
        flags.push(flag(
            "danger",
            format!(
                "In range of {}{}",
                names.join(" + "),
                if i_hit { "" } else { ", can't hit back" }
            ),
        ));
    }
    for e in &theirs {
        for k in abil(&e.name) {
            if k.status == "up" && gd(p, e) <= k.range {
                if state.get(&p.name).map(String::as_str) != Some("danger") {
                    state.insert(p.name.clone(), "hook".into());
                }
                flags.push(flag(
                    "hook_range",
                    format!("In {} {} range with {} up", e.name, k.key, k.key),
                ));
            }
        }
    }
    let in_danger = state.get(&p.name).map(String::as_str) == Some("danger");
    for e in &theirs {
        let st = state.get(&e.name).cloned();
        if st.as_deref() == Some("window") {
            let down: Vec<&str> = abil(&e.name)
                .iter()
                .filter(|k| k.status == "cooldown")
                .map(|k| k.key.as_str())
                .collect();
            let tail = if down.is_empty() {
                String::new()
            } else {
                format!(" ({} down)", down.join("/"))
            };
            flags.push(flag("free_hit", format!("Free autos on {}{tail}", e.name)));
        }
        if st.as_deref() == Some("triangle") {
            let sname = sup.map(|s| s.name.as_str()).unwrap_or_default();
            flags.push(flag(
                "good_triangle",
                format!("{} + {} both reach {}", p.name, sname, e.name),
            ));
        }
        let rel = [e.ground[0] - p.ground[0], e.ground[1] - p.ground[1]];
        let nrm = rel[0].hypot(rel[1]) + 1e-6;
        let u = [rel[0] / nrm, rel[1] / nrm];
        if let Some(v) = e.vel {
            let away = v[0] * u[0] + v[1] * u[1];
            if !in_danger
                && away > 120.0
                && p.range > e.range
                && gd(p, e) <= p.range as f64 + HITBOX + 250.0
            {
                flags.push(flag(
                    "window",
                    format!("{} walking away, you outrange: step in + auto", e.name),
                ));
            }
        }
        let inr = reaches(e, p);
        let was = prev_inrange.get(&e.name).copied().unwrap_or(false);
        if inr && !was {
            if let Some(v) = p.vel {
                if v[0] * u[0] + v[1] * u[1] > 80.0 {
                    flags.push(flag(
                        "stepped_in",
                        format!("You stepped into {}'s range", e.name),
                    ));
                }
            }
        }
        prev_inrange.insert(e.name.clone(), inr);
    }
    (state, flags)
}

// --- key abilities ------------------------------------------------------------------------------

struct KeyAb {
    champ: String,
    ab: super::abilities::KeyAbilityData,
    casts: Vec<f64>,
}

/// Key-ability cooldowns of the enemy laners from this session's start (a seek starts over).
pub struct Abilities {
    pub lane: Lane,
    pub data: std::sync::Arc<AbilityData>,
    /// champ -> key -> game seconds
    seen: Vec<(String, BTreeMap<String, Vec<f64>>)>,
    keyabs: Vec<KeyAb>,
}

impl Abilities {
    pub fn new(lane: &Lane, data: std::sync::Arc<AbilityData>) -> Self {
        let mut seen = Vec::new();
        let mut keyabs = Vec::new();
        for champ in [&lane.enemy_adc, &lane.enemy_sup].into_iter().flatten() {
            if champ.is_empty() {
                continue;
            }
            seen.push((champ.clone(), BTreeMap::new()));
            for ab in data.key_abilities.get(champ).into_iter().flatten() {
                keyabs.push(KeyAb {
                    champ: champ.clone(),
                    ab: ab.clone(),
                    casts: Vec::new(),
                });
            }
        }
        Self {
            lane: lane.clone(),
            data,
            seen,
            keyabs,
        }
    }

    pub fn add_cast(&mut self, champ: &str, key: &str, game_s: f64) {
        let Some((_, seen)) = self.seen.iter_mut().find(|(c, _)| c == champ) else {
            return;
        };
        let v = seen.entry(key.to_string()).or_default();
        v.push(game_s);
        v.sort_by(f64::total_cmp);
        for ka in self
            .keyabs
            .iter_mut()
            .filter(|k| k.champ == champ && k.ab.key == key)
        {
            ka.casts.push(game_s);
            ka.casts.sort_by(f64::total_cmp);
        }
    }

    /// (key-ability states per champion with key abilities, knowledge per enemy laner)
    #[allow(clippy::type_complexity)]
    pub fn states(
        &self,
        levels: &dyn LevelSource,
        game_t: f64,
    ) -> (Vec<(String, Vec<KeyState>)>, HashMap<String, Know>) {
        let know: HashMap<String, Know> = self
            .seen
            .iter()
            .map(|(c, s)| (c.clone(), knowledge_at(levels, c, s, game_t)))
            .collect();
        let mut out: Vec<(String, Vec<KeyState>)> = Vec::new();
        for ka in &self.keyabs {
            let st = key_state(
                &self.data,
                levels,
                &ka.champ,
                &ka.ab,
                &ka.casts,
                &know[&ka.champ],
                game_t,
            );
            match out.iter_mut().find(|(c, _)| *c == ka.champ) {
                Some((_, v)) => v.push(st),
                None => out.push((ka.champ.clone(), vec![st])),
            }
        }
        (out, know)
    }

    /// One champion's Q W E R at recording second `t_rec`, as the overlay format's abilities.
    pub fn row_abilities(
        &self,
        levels: &dyn LevelSource,
        champ: &str,
        sts: &[KeyState],
        know: Option<&Know>,
        t_rec: f64,
        icons: Option<&HashMap<String, String>>,
    ) -> (i64, Vec<AbilityOut>) {
        let level = sts.first().map_or_else(
            || levels.level(champ, t_rec - self.lane.game_start_s),
            |s| s.level,
        );
        let mut abil = Vec::new();
        for key in ["Q", "W", "E", "R"] {
            let st = sts.iter().find(|s| s.key == key);
            let mut a = ability_state(&self.data, st, key, champ, level, know);
            a.icon = icons
                .and_then(|i| i.get(key))
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| format!("{}{key}.png", champ.replace(' ', "")));
            if let Some(st) = st {
                if a.state == "cooldown" {
                    if let (Some(last), Some(cd)) = (st.last_cast_t, st.cd) {
                        a.ready_at = Some(py_round(self.lane.game_start_s + last + cd, 2));
                    }
                }
            }
            abil.push(a);
        }
        (level, abil)
    }
}

/// The enemy laner a STUNNED label on the player is pinned on, or None when it's ambiguous.
pub fn stun_source(lane: &Lane) -> Option<String> {
    let both: Vec<&String> = [&lane.enemy_adc, &lane.enemy_sup]
        .into_iter()
        .flatten()
        .collect();
    let cue = |c: &str| STUN_CUES.iter().any(|(n, _)| *n == c);
    let src: Vec<&String> = both.iter().copied().filter(|c| cue(c)).collect();
    let others = both
        .iter()
        .filter(|c| !c.is_empty() && !cue(c) && STUNNERS.contains(&c.as_str()))
        .count();
    (src.len() == 1 && others == 0).then(|| src[0].clone())
}

pub fn stun_key(champ: &str) -> Option<&'static str> {
    STUN_CUES.iter().find(|(n, _)| *n == champ).map(|x| x.1)
}

/// Groups STUNNED frames into hook hits; each gives the throw's game second.
#[derive(Clone, Debug)]
pub struct StunCasts {
    pub gap: f64,
    /// [first t, last t]
    run: Option<(f64, f64)>,
}

impl Default for StunCasts {
    fn default() -> Self {
        Self {
            gap: 1.0,
            run: None,
        }
    }
}

impl StunCasts {
    /// t: game second. Returns a throw time when a run starts.
    pub fn feed(&mut self, t: f64, stunned: bool, dist: Option<f64>) -> Option<f64> {
        if !stunned {
            if self.run.is_some_and(|r| t - r.1 > self.gap) {
                self.run = None;
            }
            return None;
        }
        if let Some(r) = self.run.as_mut() {
            if t - r.1 <= self.gap {
                r.1 = t;
                return None;
            }
        }
        self.run = Some((t, t));
        Some(py_round(t - Q_WINDUP_S - dist.unwrap_or(0.0) / Q_SPEED, 2))
    }
}

// --- output: segments and spans with ids, re-sent while open ------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Segment {
    pub champion: String,
    pub seq: i64,
    pub t0: f64,
    pub t1: f64,
    pub level: i64,
    pub abilities: Vec<AbilityOut>,
    #[serde(skip)]
    sig: String,
}

/// Ability-row segments per champion, open while the row stays the same.
#[derive(Clone, Debug)]
pub struct Segments {
    dt: f64,
    segs: HashMap<(String, i64), Segment>,
    open: HashMap<String, i64>,
    seq: HashMap<String, i64>,
    pending: HashMap<String, f64>,
    dirty: Vec<(String, i64)>,
}

impl Segments {
    pub fn new(fps: f64) -> Self {
        Self {
            dt: 1.0 / fps,
            segs: HashMap::new(),
            open: HashMap::new(),
            seq: HashMap::new(),
            pending: HashMap::new(),
            dirty: Vec::new(),
        }
    }

    fn mark(&mut self, k: (String, i64)) {
        if !self.dirty.contains(&k) {
            self.dirty.push(k);
        }
    }

    pub fn feed(&mut self, champ: &str, t: f64, level: i64, abilities: Vec<AbilityOut>) {
        let sig = serde_json::to_string(&(level, &abilities)).unwrap_or_default();
        let start = t.min(self.pending.remove(champ).unwrap_or(t));
        let cur = self.open.get(champ).map(|&s| (champ.to_string(), s));
        if let Some(k) = cur.clone() {
            let seg = self.segs.get_mut(&k).expect("open segment");
            if seg.sig == sig && t - seg.t1 <= 0.5 {
                seg.t1 = py_round(t + self.dt, 3);
                self.mark(k);
                return;
            }
            seg.t1 = py_round(seg.t0.max(start), 3);
            self.mark(k);
        }
        let n = self.seq.entry(champ.to_string()).or_insert(0);
        *n += 1;
        let k = (champ.to_string(), *n);
        self.segs.insert(
            k.clone(),
            Segment {
                champion: champ.to_string(),
                seq: *n,
                t0: py_round(start, 3),
                t1: py_round(t + self.dt, 3),
                level,
                abilities,
                sig,
            },
        );
        self.open.insert(champ.to_string(), k.1);
        self.mark(k);
    }

    /// A cast seen late (a hook found by its stun): the next segment starts at the throw.
    pub fn backdate(&mut self, champ: &str, t0: f64) {
        self.pending.insert(champ.to_string(), t0);
    }

    pub fn dirty(&self) -> bool {
        !self.dirty.is_empty()
    }

    pub fn flush(&mut self) -> Vec<Segment> {
        let out = self
            .dirty
            .iter()
            .filter_map(|k| self.segs.get(k).cloned())
            .collect();
        let open: Vec<(String, i64)> = self.open.iter().map(|(c, s)| (c.clone(), *s)).collect();
        self.segs.retain(|k, _| open.contains(k));
        self.dirty.clear();
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Span {
    pub id: i64,
    pub t0: f64,
    pub t1: f64,
    #[serde(skip)]
    last: f64,
    #[serde(rename = "type")]
    pub kind: String,
    pub text: String,
    pub color: String,
}

/// Warnings as spans (one per run of the same text, gaps under 0.25 s bridged, held at least
/// MIN_FLAG_S), with ids so an open span can be re-sent longer.
#[derive(Clone, Debug)]
pub struct Spans {
    dt: f64,
    spans: HashMap<i64, Span>,
    open: HashMap<String, i64>,
    n: i64,
    dirty: Vec<i64>,
}

impl Spans {
    pub fn new(fps: f64) -> Self {
        Self {
            dt: 1.0 / fps,
            spans: HashMap::new(),
            open: HashMap::new(),
            n: 0,
            dirty: Vec::new(),
        }
    }

    pub fn feed(&mut self, t: f64, flags: &[Flag]) {
        for fl in flags {
            let cur = self.open.get(&fl.text).copied();
            let id = match cur
                .and_then(|id| self.spans.get_mut(&id))
                .filter(|s| t - s.last <= 0.25)
            {
                Some(s) => {
                    s.last = t;
                    s.t1 = py_round(s.t1.max(t + self.dt), 3);
                    s.id
                }
                None => {
                    if let Some(old) = cur {
                        if !self.dirty.contains(&old) {
                            self.spans.remove(&old);
                        }
                    }
                    self.n += 1;
                    self.spans.insert(
                        self.n,
                        Span {
                            id: self.n,
                            t0: py_round(t, 3),
                            t1: py_round(t + MIN_FLAG_S, 3),
                            last: t,
                            kind: fl.kind.clone(),
                            text: fl.text.clone(),
                            color: flag_color(&fl.kind).into(),
                        },
                    );
                    self.open.insert(fl.text.clone(), self.n);
                    self.n
                }
            };
            if !self.dirty.contains(&id) {
                self.dirty.push(id);
            }
        }
    }

    pub fn dirty(&self) -> bool {
        !self.dirty.is_empty()
    }

    pub fn flush(&mut self) -> Vec<Span> {
        let out = self
            .dirty
            .iter()
            .filter_map(|id| self.spans.get(id).cloned())
            .collect();
        let open: Vec<i64> = self.open.values().copied().collect();
        self.spans.retain(|id, _| open.contains(id));
        self.dirty.clear();
        out
    }
}

/// The first line of a session: the overlay's fixed parts (as in an overlay file). `tool` is the
/// producer's name (live.py said "tools/live/live.py").
#[allow(clippy::too_many_arguments)]
pub fn header(
    recording: &Path,
    src_w: usize,
    src_h: usize,
    fps: f64,
    lane: &Lane,
    ddragon_version: &str,
    levels: &Levels,
    device: &str,
    start: f64,
    tool: &str,
) -> Value {
    let s = src_h as f64 / 1440.0;
    json!({
        "type": "hello", "version": 1, "source": {"w": src_w, "h": src_h},
        "recording": recording.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        "start": start,
        "time": {"base": "recording_s", "fps": fps},
        "producer": {"tool": tool, "device": device, "levels": levels.source()},
        "ddragon": {"version": ddragon_version}, "style": {"ui_scale": py_round(s, 3)},
        "legend": legend(),
        "flag_anchor": {"x": py_round_int(760.0 * s), "y": py_round_int(240.0 * s), "line": py_round_int(48.0 * s)},
        "lane": {"player": lane.player, "support": lane.support, "enemy_adc": lane.enemy_adc, "enemy_sup": lane.enemy_sup},
        "jungle": null, "waves": null,
    })
}

/// Ground velocity (units/s) from a track's last positions [(frame, x, z)], at least 5: the
/// least-squares slope (np.polyfit degree 1).
pub fn velocity(hist: &VecDeque<(i64, f64, f64)>, fps: f64) -> Option<[f64; 2]> {
    if hist.len() < 5 {
        return None;
    }
    let n = hist.len() as f64;
    let ts: Vec<f64> = hist.iter().map(|h| h.0 as f64 / fps).collect();
    let tm = ts.iter().sum::<f64>() / n;
    let slope = |vals: &dyn Fn(usize) -> f64| {
        let vm = (0..hist.len()).map(vals).sum::<f64>() / n;
        let (mut num, mut den) = (0.0, 0.0);
        for (i, t) in ts.iter().enumerate() {
            num += (t - tm) * (vals(i) - vm);
            den += (t - tm) * (t - tm);
        }
        num / den
    };
    Some([slope(&|i| hist[i].1), slope(&|i| hist[i].2)])
}

/// Screen shift d (px) of the world around the centre -> ground shift (units).
pub fn pan_delta(cam: &Camera, w: f64, h: f64, d: [f64; 2]) -> [f64; 2] {
    let (gx0, gz0) = cam.to_ground(w / 2.0, h / 2.0);
    let (gx1, gz1) = cam.to_ground(w / 2.0 + d[0], h / 2.0 + d[1]);
    [gx1 - gx0, gz1 - gz0]
}

pub fn dist_units(a: &[f64; 2], b: &[f64; 2]) -> f64 {
    dist(a, b)
}

// --- the champion part of live.py's Analyzer ----------------------------------------------------

/// One overlay unit (a champion) as the stream sends it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Unit {
    pub id: i64,
    pub name: String,
    pub team: Team,
    pub feet: [i64; 2],
    #[serde(rename = "box")]
    pub bbox: [i64; 4],
    pub range: i64,
    pub ring: Ring,
    pub state: Option<String>,
    pub label: String,
}

/// A cast record (Analyzer.casts) and its overlay span (`casts` in chunks).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Cast {
    pub champion: String,
    pub key: String,
    #[serde(rename = "gameS")]
    pub game_s: f64,
    pub t: f64,
    pub source: String,
    pub conf: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CastSpan {
    pub id: i64,
    pub t0: f64,
    pub t1: f64,
    pub champion: String,
    pub key: String,
    pub source: String,
    pub conf: Option<f64>,
}

/// A tracked detector box: frame px, the detector's class (self / ally / enemy), the track id (-1 none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tracked {
    pub xyxy: [f32; 4],
    pub cls: usize,
    pub id: i64,
}

fn spacing_for(g: &ChampSetup) -> Option<crate::spacing::Spacing> {
    crate::spacing::Spacing::new(&g.lane).map(|mut s| {
        s.costs = g.mana_costs.clone();
        s
    })
}

/// Fixed per-game inputs of the champion layer.
pub struct ChampSetup {
    pub lane: Lane,
    pub cam: Camera,
    pub levels: Levels,
    pub ranges: HashMap<String, i64>,
    pub resources: HashMap<String, Option<String>>,
    pub icons: HashMap<String, HashMap<String, String>>,
    /// the laners' mana costs (Data Dragon) for the spacing read's mana-size spell split
    pub mana_costs: HashMap<String, crate::spacing::ManaCost>,
    pub fps: f64,
    /// analysed frame size
    pub w: usize,
    pub h: usize,
    pub src_h: usize,
    pub data: std::sync::Arc<AbilityData>,
    /// crates/live/assets/tpl_stunned.png (None: no stun cue)
    pub stun_template: Option<PathBuf>,
}

/// The champion layer of live.py's Analyzer: pan, naming, rings, warnings, ability rows, casts.
/// Per frame: `begin` (pan), `detections` (after the model + tracker), then the engine runs the
/// Identity votes are kept per track and side: a track that changes team starts over.
fn vote_key(id: i64, team: Team) -> i64 {
    id * 2 + i64::from(team == Team::Enemy)
}

/// At most one champion is ours: of several yellow bars, the one nearest the centre of the
/// screen (the camera follows us) stays, the others become allies.
fn one_self(dets: &mut [Champ], w: f32, h: f32) {
    let d = |c: &Champ| ((c.feet.0 - w / 2.0).powi(2) + (c.feet.1 - h / 2.0).powi(2)).sqrt();
    let best = dets
        .iter()
        .enumerate()
        .filter(|(_, c)| c.team == Team::Me)
        .min_by(|a, b| d(a.1).total_cmp(&d(b.1)))
        .map(|(i, _)| i);
    for (i, c) in dets.iter_mut().enumerate() {
        if c.team == Team::Me && Some(i) != best {
            c.team = Team::Ally;
        }
    }
}

/// hooks layer (calling `add_cast` for found casts), then `finish` (stun cue, states, units).
pub struct ChampLayer {
    pub g: ChampSetup,
    /// source px per analysed px
    pub scale: f64,
    /// analysed px per 1440p px
    pub s: f64,
    pub naming: Naming,
    pub tracks: HashMap<i64, VecDeque<(i64, f64, f64)>>,
    pub pan: Pan,
    pub prev_inrange: HashMap<String, bool>,
    pub abilities: Abilities,
    pub segments: Segments,
    pub spans: Spans,
    pub stuns: StunCasts,
    pub stun_label: Option<StunLabel>,
    pub stun_champ: Option<String>,
    pub thresh_pair: bool,
    /// the detector has no "self" class: teams come from the health bars (`bars`), ours being
    /// the one in our colour
    pub self_from_bar: bool,
    /// this frame's champion health bars (set by the engine before `detections`)
    pub bars: Vec<crate::bars::Bar>,
    pub palette: crate::bars::Palette,
    /// each track's team from the last frame its bar showed
    pub track_team: HashMap<i64, Team>,
    /// this frame's champions whose team can't be read (id, box in analysed px)
    pub unknown: Vec<(i64, [f32; 4])>,
    /// display names of our team (us included) and theirs, from the game details
    pub roster: [Vec<String>; 2],
    /// this frame's identity logits per tracked box (empty on frames it doesn't run), and its names
    pub id_logits: Vec<Vec<f32>>,
    pub id_vocab: Vec<String>,
    pub id_votes: crate::identity::Votes,
    /// frame index in this session
    pub i: i64,
    pub casts: Vec<Cast>,
    cast_out: Vec<CastSpan>,
    pub cast_dirty: bool,
    /// whose turn it is in the 2v2 lane (lanes.rs); None without a full lane
    pub turn: Option<crate::lanes::LaneTurn>,
    /// the lane triangle (spacing.rs); None without a full lane
    pub spacing: Option<crate::spacing::Spacing>,
    /// the minimap detector's latest icons and their recording second (engine.rs sets it)
    pub minimap: Option<(f64, Vec<crate::minimap::MmDet>)>,
}

impl ChampLayer {
    pub fn new(g: ChampSetup) -> Self {
        let stun_label = g
            .stun_template
            .as_ref()
            .and_then(|p| match StunLabel::load(p, g.h) {
                Ok(l) => Some(l),
                Err(e) => {
                    log::info!("live overlay: no stun template: {e:#}");
                    None
                }
            });
        let pair = (g.lane.enemy_adc.as_deref(), g.lane.enemy_sup.as_deref());
        let thresh_pair = matches!(
            pair,
            (Some("Caitlyn"), Some("Thresh")) | (Some("Thresh"), Some("Caitlyn"))
        );
        Self {
            scale: g.src_h as f64 / g.h as f64,
            s: g.h as f64 / 1440.0,
            naming: Naming::new(g.lane.clone(), g.resources.clone()),
            tracks: HashMap::new(),
            pan: Pan::new(),
            prev_inrange: HashMap::new(),
            abilities: Abilities::new(&g.lane, g.data.clone()),
            segments: Segments::new(g.fps),
            spans: Spans::new(g.fps),
            stuns: StunCasts::default(),
            stun_label,
            stun_champ: stun_source(&g.lane),
            thresh_pair,
            self_from_bar: false,
            bars: Vec::new(),
            palette: Default::default(),
            track_team: HashMap::new(),
            unknown: Vec::new(),
            roster: Default::default(),
            id_logits: Vec::new(),
            id_vocab: Vec::new(),
            id_votes: Default::default(),
            i: 0,
            casts: Vec::new(),
            cast_out: Vec::new(),
            cast_dirty: false,
            turn: crate::lanes::LaneTurn::new(&g.lane),
            spacing: spacing_for(&g),
            minimap: None,
            g,
        }
    }

    /// A new session (start or seek): everything seen is forgotten. The naming votes are kept, as
    /// live.py keeps its Naming across sessions.
    /// After a jump in the video: tracks (and what hangs off their ids) start over, the rest stays.
    pub fn forget_tracks(&mut self) {
        self.tracks.clear();
        self.track_team.clear();
        self.id_votes = Default::default();
        self.pan = Pan::new();
        self.prev_inrange.clear();
    }

    pub fn reset(&mut self) {
        self.tracks.clear();
        self.track_team.clear();
        self.id_votes = Default::default();
        self.pan = Pan::new();
        self.prev_inrange.clear();
        self.abilities = Abilities::new(&self.g.lane, self.g.data.clone());
        self.segments = Segments::new(self.g.fps);
        self.spans = Spans::new(self.g.fps);
        self.stuns = StunCasts::default();
        self.i = 0;
        self.casts.clear();
        self.cast_out.clear();
        self.cast_dirty = false;
        self.turn = crate::lanes::LaneTurn::new(&self.g.lane);
        self.spacing = spacing_for(&self.g);
    }

    /// The start of a frame: the camera pan. Returns this frame's index.
    pub fn begin(&mut self, f: &Image) -> i64 {
        let i = self.i;
        self.i += 1;
        self.pan.step(f, &self.g.cam);
        i
    }

    /// The tracked detector boxes of frame `i` as named champions with ranges and velocities.
    pub fn detections(&mut self, i: i64, f: &Image, boxes: &[Tracked]) -> Vec<Champ> {
        let mut dets = Vec::with_capacity(boxes.len());
        self.unknown.clear();
        let of_bar = if self.self_from_bar {
            let xy: Vec<[f32; 4]> = boxes.iter().map(|b| b.xyxy).collect();
            crate::bars::assign(&xy, &self.bars, f.h)
        } else {
            Vec::new()
        };
        for (k, b) in boxes.iter().enumerate() {
            let team = if self.self_from_bar {
                // the bar's colour; with the bar off screen the track's last one; else unknown: shown
                // as a neutral box, kept out of everything that needs a team
                match of_bar[k].map(|j| self.palette.team(self.bars[j].fill)) {
                    Some(t) => {
                        if b.id >= 0 {
                            self.track_team.insert(b.id, t);
                        }
                        t
                    }
                    None => match self.track_team.get(&b.id) {
                        Some(&t) if b.id >= 0 => t,
                        _ => {
                            self.unknown.push((b.id, b.xyxy));
                            continue;
                        }
                    },
                }
            } else {
                bar_team(f, &b.xyxy, Team::from_class(b.cls))
            };
            let feet = self.g.cam.feet(&b.xyxy);
            let (gx, gz) = self.g.cam.to_ground(feet.0 as f64, feet.1 as f64);
            if b.id >= 0 {
                let tr = self.tracks.entry(b.id).or_default();
                tr.push_back((i, gx - self.pan.pan[0], gz - self.pan.pan[1]));
                if tr.len() > 8 {
                    tr.pop_front();
                }
                if team == Team::Enemy {
                    let cs = if self.thresh_pair {
                        enemy_crop(f, &b.xyxy).map(|c| enemy_score(&c))
                    } else {
                        None
                    };
                    self.naming.cue_votes(b.id, cs, None);
                }
            }
            if b.id >= 0 {
                if let Some(l) = self.id_logits.get(k) {
                    // our side's five (us included) or theirs
                    let side = &self.roster[usize::from(team == Team::Enemy)];
                    self.id_votes
                        .add(vote_key(b.id, team), l, &self.id_vocab, side);
                }
            }
            dets.push(Champ {
                id: b.id,
                team,
                bbox: b.xyxy,
                feet,
                ground: [gx, gz],
                name: String::new(),
                sure: true,
                range: DEFAULT_RANGE,
                vel: None,
            });
        }
        if self.self_from_bar {
            // an ally box that identity clearly calls our champion is us (whatever the bar colour)
            let me = self.g.lane.player.clone();
            for d in &mut dets {
                if d.team == Team::Ally {
                    if let Some((n, share)) = self.id_votes.answer(vote_key(d.id, d.team)) {
                        if crate::identity::key(&n) == crate::identity::key(&me) && share >= 0.8 {
                            d.team = Team::Me;
                        }
                    }
                }
            }
            one_self(&mut dets, f.w as f32, f.h as f32);
        }
        self.naming.name(&mut dets);
        // identity names every ally and enemy track it has enough frames of, each name once a
        // frame (the most certain track gets it; the others keep their lane names, unsure)
        let mut ans: Vec<(usize, String, f64)> = dets
            .iter()
            .enumerate()
            .filter(|(_, d)| d.team != Team::Me)
            .filter_map(|(i, d)| {
                self.id_votes
                    .answer(vote_key(d.id, d.team))
                    .map(|(n, s)| (i, n, s))
            })
            .collect();
        ans.sort_by(|a, b| b.2.total_cmp(&a.2));
        let mut used: Vec<String> = dets
            .iter()
            .filter(|d| d.team == Team::Me)
            .map(|d| d.name.clone())
            .collect();
        for (i, n, share) in ans {
            if used.contains(&n) {
                dets[i].sure = false;
                continue;
            }
            used.push(n.clone());
            dets[i].name = n;
            dets[i].sure = share >= 0.6;
        }
        for d in &mut dets {
            d.range = self.g.ranges.get(&d.name).copied().unwrap_or(DEFAULT_RANGE);
            d.vel = if d.id >= 0 {
                self.tracks.get(&d.id).and_then(|h| velocity(h, self.g.fps))
            } else {
                None
            };
        }
        dets
    }

    /// Analyzer.add_cast: a key-ability cast at recording second `t_video`.
    pub fn add_cast(
        &mut self,
        champ: &str,
        key: &str,
        t_video: f64,
        source: &str,
        conf: Option<f64>,
    ) {
        let gs = py_round(t_video - self.g.lane.game_start_s, 2);
        self.abilities.add_cast(champ, key, gs);
        self.segments.backdate(champ, t_video);
        let cid = self.casts.len() as i64 + 1;
        self.casts.push(Cast {
            champion: champ.into(),
            key: key.into(),
            game_s: gs,
            t: py_round(t_video, 2),
            source: source.into(),
            conf,
        });
        self.cast_out.push(CastSpan {
            id: cid,
            t0: py_round(t_video, 2),
            t1: py_round(t_video + 1.5, 2),
            champion: champ.into(),
            key: key.into(),
            source: source.into(),
            conf,
        });
        self.cast_dirty = true;
    }

    pub fn casts_flush(&mut self) -> Vec<CastSpan> {
        self.cast_dirty = false;
        std::mem::take(&mut self.cast_out)
    }

    /// hooks.merge_stun: whether a stun-derived throw is new (no detected cast within 1.5 s).
    pub fn merge_stun(&self, stun_t: f64, champion: &str, key: &str) -> bool {
        !self
            .casts
            .iter()
            .any(|c| c.champion == champion && c.key == key && (c.t - stun_t).abs() < STUN_MATCH_S)
    }

    fn stun_cue(&mut self, f: &Image, dets: &[Champ], game_t: f64) {
        let (Some(label), Some(src_champ)) = (self.stun_label.as_ref(), self.stun_champ.clone())
        else {
            return;
        };
        let Some(me) = dets.iter().find(|d| d.team == Team::Me) else {
            return;
        };
        let stunned = label.stunned(f, &me.bbox);
        let dist = if stunned {
            dets.iter()
                .find(|d| d.name == src_champ)
                .map(|s| dist_units(&me.ground, &s.ground))
        } else {
            None
        };
        if let Some(throw) = self.stuns.feed(game_t, stunned, dist) {
            let key = stun_key(&src_champ).unwrap_or("Q");
            let tv = throw + self.g.lane.game_start_s;
            if self.merge_stun(tv, &src_champ, key) {
                self.add_cast(&src_champ, key, tv, "stun", None);
            }
        }
    }

    /// The rest of the frame after the hooks layer: stun cue, ability states, ring states,
    /// warnings and ability rows; returns the champions as overlay units.
    pub fn finish(&mut self, t: f64, f: &Image, dets: &[Champ]) -> Vec<Unit> {
        let game_t = t - self.g.lane.game_start_s;
        self.stun_cue(f, dets, game_t);
        let (ab_states, know) = self.abilities.states(&self.g.levels, game_t);
        let (state, mut flags) = relations(dets, &self.g.lane, &ab_states, &mut self.prev_inrange);
        if let Some(turn) = self.turn.as_mut() {
            // each named laner's bar this frame, then whose turn it is (lanes.rs)
            let xy: Vec<[f32; 4]> = dets.iter().map(|d| d.bbox).collect();
            let of = crate::bars::assign(&xy, &self.bars, f.h);
            for (d, j) in dets.iter().zip(of) {
                if let Some(j) = j.filter(|_| d.sure) {
                    turn.see(&d.name, self.bars[j].hp as f64, game_t);
                }
            }
            if let Some(c) = turn.call(game_t, &self.g.levels) {
                let (kind, text) = crate::lanes::flag_text(c);
                flags.push(flag(kind, text));
            }
        }
        if let Some(sp) = self.spacing.as_mut() {
            // each named champion's mana bar this frame: drops are casts (spacing.rs)
            let xy: Vec<[f32; 4]> = dets.iter().map(|d| d.bbox).collect();
            let of = crate::bars::assign(&xy, &self.bars, f.h);
            for (d, j) in dets.iter().zip(of) {
                if let Some(mp) = j.filter(|_| d.sure).and_then(|j| self.bars[j].mp) {
                    sp.mana.see(&d.name, mp, game_t);
                }
            }
            // his support and the enemy laners from the minimap (map units are ground units, same
            // axes), when fresh
            let lane = &self.g.lane;
            let mut mm: Vec<crate::spacing::MmPlace> = Vec::new();
            if let Some((_, icons)) = self
                .minimap
                .as_ref()
                .filter(|(tm, _)| (t - tm).abs() <= 0.5)
            {
                let n = crate::spacing::norm;
                let at = |c: &str| {
                    icons
                        .iter()
                        .find(|m| n(&m.champion) == n(c))
                        .map(|m| [m.x, m.y])
                };
                if let Some(me) = at(&lane.player) {
                    for c in [&lane.support, &lane.enemy_adc, &lane.enemy_sup]
                        .into_iter()
                        .flatten()
                    {
                        if let Some(p) = at(c) {
                            mm.push(crate::spacing::MmPlace {
                                name: c.clone(),
                                rel: [p[0] - me[0], p[1] - me[1]],
                                range: self.g.ranges.get(c).copied().unwrap_or(DEFAULT_RANGE),
                            });
                        }
                    }
                }
            }
            if let Some((kind, text)) = sp.flag(game_t, dets, &ab_states, &mm) {
                flags.push(flag(kind, text));
            }
        }
        self.spans.feed(t, &flags);
        for (champ, sts) in &ab_states {
            let (level, abil) = self.abilities.row_abilities(
                &self.g.levels,
                champ,
                sts,
                know.get(champ),
                t,
                self.g.icons.get(champ),
            );
            self.segments.feed(champ, t, level, abil);
        }
        let sc = self.scale as f32;
        dets.iter()
            .map(|d| {
                let r = |v: f32| (v * sc).round_ties_even() as i64;
                Unit {
                    id: d.id,
                    name: d.name.clone(),
                    team: d.team,
                    feet: [r(d.feet.0), r(d.feet.1)],
                    bbox: [r(d.bbox[0]), r(d.bbox[1]), r(d.bbox[2]), r(d.bbox[3])],
                    range: d.range,
                    ring: ring(
                        &self.g.cam,
                        (d.feet.0 as f64, d.feet.1 as f64),
                        self.g.cam.ring_radius(d.range as f64),
                        self.scale,
                    ),
                    state: state.get(&d.name).cloned(),
                    label: format!("{}{} {}", d.name, if d.sure { "" } else { "?" }, d.range),
                }
            })
            .collect()
    }

    /// This frame's champions of unknown team as overlay units: grey, "?", no range ring.
    pub fn unknown_units(&self) -> Vec<Value> {
        let r = |v: f32| (v * self.scale as f32).round_ties_even() as i64;
        self.unknown
            .iter()
            .map(|(id, b)| {
                serde_json::json!({
                    "id": id, "name": format!("?#{id}"), "team": "unknown", "label": "?",
                    "box": [r(b[0]), r(b[1]), r(b[2]), r(b[3])],
                    "feet": [r((b[0] + b[2]) / 2.0), r(b[3])],
                })
            })
            .collect()
    }

    /// Whether a chunk has something besides frames to send.
    pub fn dirty(&self) -> bool {
        self.segments.dirty() || self.spans.dirty() || self.cast_dirty
    }
}

/// Loads a recording's sidecar (`<name>.game.json`).
pub fn read_sidecar(recording: &Path) -> Result<Value> {
    let p = sidecar_path(recording);
    let text = std::fs::read_to_string(&p).with_context(|| format!("reading {}", p.display()))?;
    Ok(serde_json::from_str(&text)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lane() -> Lane {
        lane_of(
            &json!({"champion": "Ashe", "position": "BOTTOM", "gameStartS": 76.5,
            "allies": [{"champion": "Ashe", "position": "BOTTOM"}, {"champion": "Xerath", "position": "UTILITY"}],
            "enemies": [{"champion": "Caitlyn", "position": "BOTTOM"}, {"champion": "Thresh", "position": "UTILITY"}]}),
        )
    }

    fn unit(name: &str, team: Team, x: f64, rng: i64) -> Champ {
        Champ {
            id: -1,
            team,
            bbox: [0.0; 4],
            feet: (0.0, 0.0),
            ground: [x, 0.0],
            name: name.into(),
            sure: true,
            range: rng,
            vel: None,
        }
    }

    #[test]
    fn lane_from_sidecar() {
        let l = lane();
        assert_eq!(
            (
                l.player.as_str(),
                l.support.as_deref(),
                l.enemy_adc.as_deref(),
                l.enemy_sup.as_deref()
            ),
            ("Ashe", Some("Xerath"), Some("Caitlyn"), Some("Thresh"))
        );
        let sup = lane_of(&json!({"champion": "Xerath", "position": "UTILITY",
            "allies": [{"champion": "Ashe", "position": "BOTTOM"}], "enemies": []}));
        assert_eq!(sup.support.as_deref(), Some("Ashe"));
    }

    #[test]
    fn levels_interpolate_xp_between_minutes() {
        let mut per = HashMap::new();
        per.insert(
            "Thresh".to_string(),
            vec![
                (0.0, 0.0, 1),
                (60.0, 0.0, 1),
                (120.0, 400.0, 2),
                (180.0, 800.0, 3),
            ],
        );
        let lv = Levels::new(per);
        assert_eq!(lv.level("Thresh", 50.0), 1);
        assert_eq!(lv.level("Thresh", 100.0), 1);
        assert_eq!(lv.level("Thresh", 110.0), 2);
        assert_eq!(lv.level("Thresh", 179.0), 3);
        assert_eq!(lv.level("Thresh", 999.0), 3);
        assert_eq!(Levels::default().level("Thresh", 120.0), 2);
    }

    #[test]
    fn levels_from_db() {
        let dir = std::env::temp_dir().join("overseer-live-levels-test");
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("m.db");
        let _ = std::fs::remove_file(&db);
        {
            let con = rusqlite::Connection::open(&db).unwrap();
            con.execute_batch(
                "CREATE TABLE games (game_id INTEGER, played_at INTEGER);
                 CREATE TABLE frames (game_id INTEGER, slot TEXT, minute INTEGER, t_ms INTEGER, xp INTEGER, level INTEGER);
                 INSERT INTO games VALUES (7, 1000000);
                 INSERT INTO frames VALUES (7, 'enemyDuo', 0, 0, 0, 1);
                 INSERT INTO frames VALUES (7, 'enemyDuo', 1, 60000, 100, 1);
                 INSERT INTO frames VALUES (7, 'enemyDuo', 2, 120000, 700, 3);",
            )
            .unwrap();
        }
        let lv = Levels::from_db(&db, &lane(), Some(1_000_000.0 + 120_000.0));
        assert_eq!((lv.source(), lv.game_id), ("timeline", Some(7)));
        assert_eq!(lv.level("Thresh", 150.0), 3);
        assert_eq!(
            Levels::from_db(&db, &lane(), Some(1_000_000.0 + 3_600_000.0)).source(),
            "typical"
        );
    }

    #[test]
    fn ranges_from_ddragon_with_fallbacks() {
        let dd = json!({"Samira": {"id": "Samira", "name": "Samira", "stats": {"attackrange": 500}, "partype": "None"}});
        let dd = dd.as_object().unwrap();
        let r = ranges_for(
            &[
                Some("Samira".into()),
                Some("Ashe".into()),
                Some("Nobody".into()),
            ],
            dd,
        );
        assert_eq!((r["Samira"], r["Ashe"], r["Nobody"]), (500, 600, 550));
        assert_eq!(resource_of("Samira", dd).as_deref(), Some("None"));
    }

    #[test]
    fn ring_is_the_projected_circle() {
        let cam = Camera::new(1920.0, 1080.0, 0.93, 55.0, 35.0);
        let r = ring(&cam, (960.0, 700.0), 600.0, 1440.0 / 1080.0);
        assert!((r.cx - 960.0 * 1440.0 / 1080.0).abs() < 40.0 && r.rx > r.ry && r.ry > 0.0);
    }

    #[test]
    fn an_exact_ellipse_is_recovered() {
        let pts: Vec<(f64, f64)> = (0..72)
            .map(|i| {
                let t = i as f64 * std::f64::consts::TAU / 72.0;
                let (x, y) = (300.0 * t.cos(), 120.0 * t.sin());
                let (c, s) = (0.3f64.cos(), 0.3f64.sin());
                (500.0 + x * c - y * s, 400.0 + x * s + y * c)
            })
            .collect();
        let (cx, cy, rx, ry, rot) = ellipse_of(&pts);
        for (a, b) in [
            (cx, 500.0),
            (cy, 400.0),
            (rx, 300.0),
            (ry, 120.0),
            (rot, 0.3),
        ] {
            assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        }
    }

    #[test]
    fn naming_uses_votes_and_marks_unsure() {
        let res: HashMap<String, Option<String>> = [("Caitlyn", "Mana"), ("Thresh", "Mana")]
            .iter()
            .map(|(a, b)| (a.to_string(), Some(b.to_string())))
            .collect();
        let mut nm = Naming::new(lane(), res);
        let mut me = unit("", Team::Me, 0.0, 0);
        me.id = 1;
        let mut a = unit("", Team::Enemy, 300.0, 0);
        a.id = 2;
        let mut b = unit("", Team::Enemy, 500.0, 0);
        b.id = 3;
        for _ in 0..3 {
            nm.cue_votes(2, Some(0.2), None);
            nm.cue_votes(3, Some(-0.2), None);
        }
        let mut dets = vec![me.clone(), a, b];
        nm.name(&mut dets);
        assert_eq!(
            (
                dets[0].name.as_str(),
                dets[1].name.as_str(),
                dets[2].name.as_str(),
                dets[1].sure
            ),
            ("Ashe", "Thresh", "Caitlyn", true)
        );
        let l2 = Lane {
            enemy_adc: Some("Samira".into()),
            enemy_sup: Some("Nautilus".into()),
            ..lane()
        };
        let res2: HashMap<String, Option<String>> = [("Samira", "None"), ("Nautilus", "Mana")]
            .iter()
            .map(|(a, b)| (a.to_string(), Some(b.to_string())))
            .collect();
        let mut nm2 = Naming::new(l2, res2);
        let mut c = unit("", Team::Enemy, 300.0, 0);
        c.id = 4;
        let mut d2 = vec![me.clone(), c.clone()];
        nm2.name(&mut d2);
        assert!(!d2[1].sure);
        for _ in 0..5 {
            nm2.cue_votes(4, None, Some(false));
        }
        let mut d3 = vec![me, c];
        nm2.name(&mut d3);
        assert_eq!((d3[1].name.as_str(), d3[1].sure), ("Samira", true));
    }

    #[test]
    fn relations_window_and_danger() {
        let l = lane();
        let p = unit("Ashe", Team::Me, 0.0, 600);
        let s = unit("Xerath", Team::Ally, 0.0, 525);
        let cait = unit("Caitlyn", Team::Enemy, 640.0, 650);
        let mut prev = HashMap::new();
        let (state, _) = relations(&[p.clone(), s, cait], &l, &[], &mut prev);
        assert!(!state.contains_key("Ashe") && !state.contains_key("Caitlyn"));
        let far = unit("Caitlyn", Team::Enemy, 700.0, 650);
        let (state, flags) = relations(&[p, far], &l, &[], &mut HashMap::new());
        assert_eq!(state["Ashe"], "danger");
        assert!(flags.iter().any(|f| f.text.contains("can't hit back")));
    }

    #[test]
    fn hook_range_needs_q_up() {
        let l = lane();
        let p = unit("Ashe", Team::Me, 0.0, 600);
        let th = unit("Thresh", Team::Enemy, 900.0, 450);
        let ks = |status: &str| KeyState {
            key: "Q".into(),
            level: 1,
            rank_assumed: None,
            rank_real: 0,
            rank_used: Some(1),
            haste: 0.0,
            last_cast_t: None,
            knowledge: "usual_order".into(),
            status: status.into(),
            cd: None,
            remaining: None,
            range: 1040.0,
        };
        let up = vec![("Thresh".to_string(), vec![ks("up")])];
        let (state, _) = relations(&[p.clone(), th.clone()], &l, &up, &mut HashMap::new());
        assert_eq!(state["Ashe"], "hook");
        let down = vec![("Thresh".to_string(), vec![ks("cooldown")])];
        let (state, _) = relations(&[p, th], &l, &down, &mut HashMap::new());
        assert!(!state.contains_key("Ashe"));
    }

    #[test]
    fn a_seen_hook_starts_the_cooldown() {
        let data = std::sync::Arc::new(AbilityData::built_in());
        let mut ab = Abilities::new(&lane(), data);
        let lv = Levels::default();
        let (sts, _) = ab.states(&lv, 50.0);
        assert_eq!(sts[0].1[0].status, "up");
        ab.add_cast("Thresh", "Q", 48.0);
        let (sts, know) = ab.states(&lv, 50.0);
        let q = &sts[0].1[0];
        assert_eq!(q.status, "cooldown");
        assert!((q.remaining.unwrap() - 17.0).abs() < 0.01);
        let (_, abil) = ab.row_abilities(
            &lv,
            "Thresh",
            &sts[0].1,
            know.get("Thresh"),
            50.0 + 76.5,
            None,
        );
        assert_eq!(abil[0].state, "cooldown");
        assert_eq!(abil[0].ready_at, Some(py_round(76.5 + 48.0 + 19.0, 2)));
    }

    #[test]
    fn stun_runs_give_one_throw() {
        let mut sc = StunCasts::default();
        assert_eq!(
            sc.feed(10.0, true, Some(380.0)),
            Some(py_round(10.0 - 0.5 - 0.2, 2))
        );
        assert_eq!(sc.feed(10.1, true, Some(380.0)), None);
        assert_eq!(sc.feed(10.5, false, None), None);
        assert_eq!(sc.feed(10.8, true, Some(380.0)), None);
        assert_eq!(sc.feed(14.0, false, None), None);
        assert_eq!(sc.feed(20.0, true, Some(0.0)), Some(19.5));
        assert_eq!(stun_source(&lane()).as_deref(), Some("Thresh"));
        assert_eq!(
            stun_source(&Lane {
                enemy_adc: Some("Lux".into()),
                ..lane()
            }),
            None
        );
    }

    fn ab(state: &str) -> Vec<AbilityOut> {
        vec![AbilityOut {
            key: "Q".into(),
            tracked: false,
            seen: false,
            cd: None,
            state: state.into(),
            icon: String::new(),
            ready_at: None,
        }]
    }

    #[test]
    fn segments_extend_and_backdate() {
        let mut sg = Segments::new(30.0);
        sg.feed("Thresh", 1.0, 1, ab("assumed_up"));
        sg.feed("Thresh", 1.033, 1, ab("assumed_up"));
        let out = sg.flush();
        assert!(out.len() == 1 && out[0].seq == 1 && out[0].t1 > 1.05);
        sg.backdate("Thresh", 0.9);
        sg.feed("Thresh", 1.1, 1, ab("cooldown"));
        let out = sg.flush();
        let s2 = out.iter().find(|s| s.seq == 2).unwrap();
        let s1 = out.iter().find(|s| s.seq == 1).unwrap();
        assert_eq!(s2.t0, 0.9);
        assert_eq!(s1.t1, s1.t0);
    }

    #[test]
    fn spans_hold_and_merge() {
        let mut sp = Spans::new(30.0);
        let f = [flag("danger", "x".into())];
        sp.feed(1.0, &f);
        sp.feed(1.1, &f);
        sp.feed(3.0, &f);
        let out = sp.flush();
        assert!(out.len() == 2 && out[0].t1 >= 1.75 && out[1].t0 == 3.0);
        assert_eq!(serde_json::to_value(&out[0]).unwrap()["color"], "#ff8c00");
    }

    #[test]
    fn velocity_is_the_fitted_slope() {
        let h: VecDeque<(i64, f64, f64)> = (0..6)
            .map(|i| (i, 10.0 * i as f64, -3.0 * i as f64))
            .collect();
        let v = velocity(&h, 30.0).unwrap();
        assert!((v[0] - 300.0).abs() < 1e-9 && (v[1] + 90.0).abs() < 1e-9);
        assert!(velocity(&h.iter().take(4).copied().collect(), 30.0).is_none());
    }

    #[test]
    fn the_header_has_the_overlay_parts() {
        let h = header(
            Path::new("C:/x/a.mp4"),
            2560,
            1440,
            30.0,
            &lane(),
            "16.24.1",
            &Levels::default(),
            "cuda",
            12.5,
            "overseer",
        );
        assert_eq!(h["flag_anchor"]["x"], 760);
        assert_eq!(h["producer"]["levels"], "typical");
        assert_eq!(h["lane"]["enemy_sup"], "Thresh");
        assert_eq!(h["recording"], "a.mp4");
    }
}

/// Parity with tools/live (live.py's Analyzer, champion part) on real frames. The fixture is made by
/// the scratchpad script fixture.py (see the F1 report): `OVERSEER_LIVE_FIXTURE=<dir> cargo test --lib
/// live::livecore::parity -- --ignored --nocapture`.
#[cfg(test)]
mod parity {
    use super::*;
    use crate::pan::{small_grey, PhaseCorrelator};

    fn dir() -> PathBuf {
        std::env::var_os("OVERSEER_LIVE_FIXTURE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(
                    r"C:\Users\conta\AppData\Local\Temp\claude\s\261562663579\scratchpad\f1",
                )
            })
    }

    fn repo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
    }

    fn opt_s(v: &Value) -> Option<String> {
        v.as_str().map(String::from)
    }

    #[test]
    #[ignore]
    fn champion_layer_matches_live_py() {
        let fx: Value = serde_json::from_str(
            &std::fs::read_to_string(dir().join("champ_fixture.json")).unwrap(),
        )
        .unwrap();
        let raw = std::fs::read(dir().join("frames.bgr")).unwrap();
        let (w, h) = (
            fx["w"].as_u64().unwrap() as usize,
            fx["h"].as_u64().unwrap() as usize,
        );
        let frames: Vec<Image> = raw
            .chunks_exact(w * h * 3)
            .map(|c| Image::from_vec(w, h, 3, c.to_vec()))
            .collect();
        let l = &fx["lane"];
        let lane = Lane {
            player: l["player"].as_str().unwrap().into(),
            position: l["position"].as_str().unwrap().into(),
            support: opt_s(&l["support"]),
            enemy_adc: opt_s(&l["enemy_adc"]),
            enemy_sup: opt_s(&l["enemy_sup"]),
            game_start_s: l["game_start_s"].as_f64().unwrap(),
        };
        let ranges = fx["ranges"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_i64().unwrap()))
            .collect();
        let resources = fx["resources"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), opt_s(v)))
            .collect();
        let icons = fx["icons"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| {
                let m = v
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(a, b)| (a.clone(), b.as_str().unwrap().to_string()))
                    .collect();
                (k.clone(), m)
            })
            .collect();
        let cam = Camera::load(
            &repo().join("tools/vision/camera_calib.json"),
            w as f64,
            h as f64,
        )
        .unwrap();
        let mut layer = ChampLayer::new(ChampSetup {
            lane,
            cam,
            levels: Levels::default(),
            ranges,
            resources,
            icons,
            mana_costs: HashMap::new(),
            fps: 30.0,
            w,
            h,
            src_h: 1440,
            data: std::sync::Arc::new(AbilityData::built_in()),
            stun_template: Some(crate::engine::live_dir().join("assets/tpl_stunned.png")),
        });
        // the stun template as cv2 made it
        let tpl = &fx["tpl"];
        let ours = &layer.stun_label.as_ref().unwrap().tpl;
        let theirs: Vec<u8> = tpl["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        assert_eq!(
            (ours.w, ours.h),
            (
                tpl["w"].as_u64().unwrap() as usize,
                tpl["h"].as_u64().unwrap() as usize
            )
        );
        let tdiff = ours
            .data
            .iter()
            .zip(&theirs)
            .map(|(a, b)| (*a as i32 - *b as i32).abs())
            .max()
            .unwrap();
        println!("stun template: max pixel difference {tdiff}");

        let start = fx["start"].as_f64().unwrap();
        let (mut worst_pan, mut worst_ring, mut mism) = (0f64, 0f64, 0);
        let mut rows = Vec::new();
        let mut flags = Vec::new();
        for (i, f) in frames.iter().enumerate() {
            let t = start + i as f64 / 30.0;
            let fi = layer.begin(f);
            let tr = &fx["tracked"][i];
            let boxes: Vec<Tracked> = (0..tr["cls"].as_array().unwrap().len())
                .map(|k| {
                    let b = &tr["xyxy"][k];
                    Tracked {
                        xyxy: [0, 1, 2, 3].map(|j| b[j].as_f64().unwrap() as f32),
                        cls: tr["cls"][k].as_u64().unwrap() as usize,
                        id: tr["ids"][k].as_i64().unwrap(),
                    }
                })
                .collect();
            let dets = layer.detections(fi, f, &boxes);
            let units = layer.finish(t, f, &dets);
            rows.extend(layer.segments.flush());
            flags.extend(layer.spans.flush());
            let pp = &fx["pans"][i];
            for k in 0..2 {
                worst_pan =
                    worst_pan.max((layer.pan.cam_px[k] - pp["cam_px"][k].as_f64().unwrap()).abs());
            }
            let py = fx["frames"][i]["units"].as_array().unwrap();
            assert_eq!(units.len(), py.len(), "frame {i}");
            for (u, p) in units.iter().zip(py) {
                let uj = serde_json::to_value(u).unwrap();
                for k in [
                    "id", "name", "team", "feet", "box", "range", "state", "label",
                ] {
                    if uj[k] != p[k] {
                        mism += 1;
                        println!("frame {i} {k}: ours {} live.py {}", uj[k], p[k]);
                    }
                }
                for k in ["cx", "cy", "rx", "ry"] {
                    worst_ring = worst_ring.max(
                        (uj["ring"][k].as_f64().unwrap() - p["ring"][k].as_f64().unwrap()).abs(),
                    );
                }
            }
        }
        println!("frames {}, cam_px worst {worst_pan:.4} px, ring worst {worst_ring:.3} px, unit field mismatches {mism}", frames.len());
        let ours_rows = serde_json::to_value(&rows).unwrap();
        let ours_flags = serde_json::to_value(&flags).unwrap();
        let rows_same = ours_rows == fx["rows"];
        println!(
            "rows {} same {rows_same}; flags {} same {}",
            rows.len(),
            flags.len(),
            ours_flags == fx["flags"]
        );
        if !rows_same {
            println!("ours {}\nlive.py {}", ours_rows[0], fx["rows"][0]);
        }

        // raw phase correlation and the per-box pieces
        let mut pc = PhaseCorrelator::new();
        let mut worst_pc = (0f64, 0f64);
        let mut win = None;
        for (i, p) in fx["pc"].as_array().unwrap().iter().enumerate() {
            let (a, _) = small_grey(&frames[i]);
            let (b, _) = small_grey(&frames[i + 1]);
            let win = win.get_or_insert_with(|| crate::pan::hanning(b.w, b.h));
            let ((dx, dy), r) = pc.correlate(&a, &b, win);
            if i < 12 {
                println!(
                    "pc {i}: ours ({dx:.3}, {dy:.3}) {r:.4}  live.py ({:.3}, {:.3}) {:.4}",
                    p["dx"].as_f64().unwrap(),
                    p["dy"].as_f64().unwrap(),
                    p["resp"].as_f64().unwrap()
                );
            }
            worst_pc.0 = worst_pc.0.max(
                (dx - p["dx"].as_f64().unwrap())
                    .abs()
                    .max((dy - p["dy"].as_f64().unwrap()).abs()),
            );
            worst_pc.1 = worst_pc.1.max((r - p["resp"].as_f64().unwrap()).abs());
        }
        let g0 = &fx["small_grey0"];
        let (g, k) = small_grey(&frames[0]);
        let gsum: f64 = g.data.iter().map(|&v| v as f64).sum();
        println!(
            "small_grey {}x{} k {k} vs {}x{} k {}; sum {gsum} vs {}",
            g.w, g.h, g0["w"], g0["h"], g0["k"], g0["sum"]
        );
        println!(
            "phaseCorrelate worst shift {:.4} px, response {:.5}",
            worst_pc.0, worst_pc.1
        );
        let (mut team_bad, mut es_worst, mut feet_worst, mut ring_worst) = (0, 0f64, 0f64, 0f64);
        for p in fx["per_box"].as_array().unwrap() {
            let f = &frames[p["frame"].as_u64().unwrap() as usize];
            let b = [0, 1, 2, 3].map(|j| p["box"][j].as_f64().unwrap() as f32);
            let team = bar_team(f, &b, Team::from_class(p["cls"].as_u64().unwrap() as usize));
            if team.as_str() != p["team"].as_str().unwrap() {
                team_bad += 1;
            }
            if let Some(es) = p["enemy_score"].as_f64() {
                es_worst = es_worst.max((enemy_score(&enemy_crop(f, &b).unwrap()) - es).abs());
            }
            let feet = layer.g.cam.feet(&b);
            feet_worst = feet_worst
                .max((feet.0 as f64 - p["feet"][0].as_f64().unwrap()).abs())
                .max((feet.1 as f64 - p["feet"][1].as_f64().unwrap()).abs());
            let r = ring(
                &layer.g.cam,
                (feet.0 as f64, feet.1 as f64),
                layer.g.cam.ring_radius(600.0),
                1440.0 / 1080.0,
            );
            let rj = serde_json::to_value(r).unwrap();
            for k in ["cx", "cy", "rx", "ry", "rot"] {
                ring_worst = ring_worst
                    .max((rj[k].as_f64().unwrap() - p["ring"][k].as_f64().unwrap()).abs());
            }
        }
        println!("boxes {}: bar_team mismatches {team_bad}, enemy_score worst {es_worst:.2e}, feet worst {feet_worst:.2e}, ring worst {ring_worst:.3}", fx["per_box"].as_array().unwrap().len());
        let label = layer.stun_label.as_ref().unwrap();
        let mut stun_worst = 0f64;
        for p in fx["stun"].as_array().unwrap() {
            let f = &frames[p["frame"].as_u64().unwrap() as usize];
            let b = [0, 1].map(|j| p["box"][j].as_f64().unwrap() as i64);
            let s = label.s;
            let band = f.crop(
                0.max(b[0] - (60.0 * s) as i64),
                0.max(b[1] - (50.0 * s) as i64),
                b[0] + (260.0 * s) as i64,
                0.max(b[1] + (5.0 * s) as i64),
            );
            let m = crate::pan::match_max(&crate::pan::grey_cv(&band), &label.tpl).unwrap();
            stun_worst = stun_worst.max((m - p["max"].as_f64().unwrap()).abs());
        }
        println!(
            "stun match worst {stun_worst:.4} over {}",
            fx["stun"].as_array().unwrap().len()
        );
        assert!(
            worst_pc.0 < 0.05
                && worst_pan < 0.5
                && worst_ring < 0.15
                && team_bad == 0
                && mism == 0
                && rows_same
        );
    }
}
