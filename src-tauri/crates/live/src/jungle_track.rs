//! Where the unseen enemy jungler is, and the gank risk for the player, from the minimap alone
//! (overseer-training coach/jgtrack*.py; the model is assets/jgtrack_live.json, from coach/jgtrack_export.py).
//!
//! Each game second:
//! - a movement filter over a 48x48 map grid, learned from decoded games: where junglers step
//!   in one second (per game phase), weighed by "we did not see him" where our champions and
//!   turrets see (bushes and the usual ward spots learned too); a sighting resets it;
//! - gradient-boosted trees on the filter's mass near the player and the lane state (the
//!   player's place, support, own jungler, when the enemy laners were last seen) give the
//!   chance he is within 3000 units of the player. Held 4 s, over the model's threshold
//!   (set to warn as long as the old reach circle did), it warns.
//!
//! Tested against the decoded replays (coach/jgtrack_eval.py): at the reach circle's warning
//! time it warned 161 of 243 ganks vs 147 on video-only inputs (gank AUC 0.78 vs 0.60).
//! Positions here are map units in the world frame; features use the player's team as blue
//! (red games reflected across the anti-diagonal, so bot lane stays bot lane).

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use serde::Deserialize;

use super::minimap::MmDet;

const OFFS: usize = 25;
/// the model's grid cell (48 over the 14870-unit map)
pub const CELL_UNITS: f64 = 14870.0 / 48.0;
const VIS_CHAMP: f64 = 1300.0;
const VIS_TURRET: f64 = 1350.0;
const FOUNTAIN: [(f64, f64); 2] = [(394.0, 461.0), (14340.0, 14391.0)];
const BLUE_TURRETS: [(f64, f64); 11] = [
    (981.0, 10441.0),
    (1512.0, 6699.0),
    (1169.0, 4287.0),
    (5846.0, 6396.0),
    (5048.0, 4812.0),
    (3651.0, 3696.0),
    (10504.0, 1029.0),
    (6919.0, 1483.0),
    (4281.0, 1253.0),
    (1748.0, 2270.0),
    (2177.0, 1807.0),
];
const BOT_LANE: [(f64, f64); 3] = [(3000.0, 1200.0), (13600.0, 1200.0), (13600.0, 11800.0)];
const OUR_BOT_T1: (f64, f64) = (10504.0, 1029.0);
const MIN_CONF: f64 = 0.7;
const CONFIRM_S: f64 = 1.0;
const CONFIRM_UNITS: f64 = 1500.0;
const HOLD_ALLY_S: f64 = 3.0;
const HEAT_CELLS: usize = 40;
/// icon reads of each team before our side is decided
const TEAM_VOTES: usize = 100;
/// game seconds between reads of the players log
const LOG_POLL_S: i64 = 5;

#[derive(Deserialize)]
struct TreeJson {
    f: Vec<i64>,
    thr: Vec<f64>,
    l: Vec<usize>,
    r: Vec<usize>,
    leaf: Vec<u8>,
    v: Vec<f64>,
    miss_left: Vec<u8>,
}

#[derive(Deserialize)]
struct HmmJson {
    t: Vec<Vec<Vec<Vec<f64>>>>,
    pd_in: Vec<Vec<f64>>,
    pd_out: Vec<Vec<f64>>,
    recall: f64,
}

#[derive(Deserialize)]
struct LevelJson {
    #[serde(default)]
    threshold: Option<f64>,
}

#[derive(Deserialize)]
struct TestJson {
    x: Vec<Vec<f64>>,
    p: Vec<f64>,
}

#[derive(Deserialize)]
struct ModelJson {
    n: usize,
    size: f64,
    features: Vec<String>,
    baseline: f64,
    trees: Vec<TreeJson>,
    threshold: f64,
    hold_s: usize,
    /// named warning levels ("fewer", "more"): their thresholds and what they did on the decoded games
    #[serde(default)]
    levels: std::collections::BTreeMap<String, LevelJson>,
    hmm: HmmJson,
    walk: Vec<Vec<f64>>,
    prior: Vec<Vec<Vec<f64>>>,
    test: TestJson,
}

/// The exported model: tree ensemble, movement filter tables, walkable mask, per-minute prior.
pub struct TrackModel {
    pub n: usize,
    pub size: f64,
    pub features: Vec<String>,
    baseline: f64,
    trees: Vec<TreeJson>,
    pub threshold: f64,
    pub hold_s: usize,
    levels: Vec<(String, f64)>,
    /// [phase][iy][ix][offset], the jungler's own-side frame
    trans: Vec<f64>,
    pd_in: Vec<f64>,
    pd_out: Vec<f64>,
    recall: f64,
    walk: Vec<f64>,
    /// [minute][iy][ix], own-side frame
    prior: Vec<f64>,
    test: TestJson,
}

fn flat2(v: &[Vec<f64>]) -> Vec<f64> {
    v.iter().flatten().copied().collect()
}

impl TrackModel {
    pub fn load(path: &Path) -> Result<Self> {
        let s =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let m: ModelJson =
            serde_json::from_str(&s).with_context(|| format!("parsing {}", path.display()))?;
        let n = m.n;
        let trans: Vec<f64> = m
            .hmm
            .t
            .iter()
            .flatten()
            .flatten()
            .flatten()
            .copied()
            .collect();
        anyhow::ensure!(trans.len() == 4 * n * n * OFFS, "movement table size");
        let prior: Vec<f64> = m.prior.iter().flat_map(|g| flat2(g)).collect();
        Ok(Self {
            n,
            size: m.size,
            features: m.features,
            baseline: m.baseline,
            trees: m.trees,
            threshold: m.threshold,
            hold_s: m.hold_s.max(1),
            levels: m
                .levels
                .iter()
                .filter_map(|(k, v)| v.threshold.map(|t| (k.clone(), t)))
                .collect(),
            trans,
            pd_in: flat2(&m.hmm.pd_in),
            pd_out: flat2(&m.hmm.pd_out),
            recall: m.hmm.recall,
            walk: flat2(&m.walk),
            prior,
            test: m.test,
        })
    }

    /// The warning threshold of a named level ("fewer": as many ganks as the reach circle with fewer
    /// warnings, the default; "more": the circle's warned time, more ganks), if the model has it.
    pub fn level(&self, name: &str) -> Option<f64> {
        self.levels.iter().find(|(k, _)| k == name).map(|(_, t)| *t)
    }

    /// P(near): the ensemble's raw score through the logistic.
    pub fn predict(&self, x: &[f64]) -> f64 {
        let mut raw = self.baseline;
        for tr in &self.trees {
            let mut i = 0;
            while tr.leaf[i] == 0 {
                let v = x[tr.f[i] as usize];
                let left = if v.is_nan() {
                    tr.miss_left[i] == 1
                } else {
                    v <= tr.thr[i]
                };
                i = if left { tr.l[i] } else { tr.r[i] };
            }
            raw += tr.v[i];
        }
        1.0 / (1.0 + (-raw).exp())
    }

    /// The largest difference from the exporter's own predictions on its test rows.
    pub fn self_test(&self) -> f64 {
        self.test
            .x
            .iter()
            .zip(&self.test.p)
            .map(|(x, p)| (self.predict(x) - p).abs())
            .fold(0.0, f64::max)
    }

    fn cell(&self) -> f64 {
        self.size / self.n as f64
    }
}

/// Who plays what (Data Dragon ids); enemy roles may be unknown.
#[derive(Clone, Debug, Default)]
pub struct Roles {
    pub me: String,
    pub support: Option<String>,
    pub my_jungler: Option<String>,
    pub jungler: String,
    pub enemy_adc: Option<String>,
    pub enemy_support: Option<String>,
    pub enemy_mid: Option<String>,
    pub enemy_top: Option<String>,
}

/// One second's result.
#[derive(Clone, Debug)]
pub struct TrackOut {
    /// game second
    pub t: f64,
    pub risk: f64,
    pub held: f64,
    pub warn: bool,
    /// the likeliest cells: world x, y and weight (1 = the most likely)
    pub heat: Vec<(f64, f64, f64)>,
    /// the feature row (the model's order), for checking against the Python
    pub x: Vec<f64>,
    /// he is dead (players log)
    pub dead: bool,
    /// the player, our frame (as if blue: bot lane's middle is x + y = 15000)
    pub me: Pt,
    /// walking distance (units) from the player to our jungler on the walkable mask; None: not on the minimap
    pub my_jg_walk: Option<f64>,
    /// seconds since the enemy jungler was last confirmed on the minimap (999: never)
    pub sage: f64,
}

type Pt = (f64, f64);

fn hyp(a: Pt, b: Pt) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let u = (((p.0 - a.0) * abx + (p.1 - a.1) * aby) / (abx * abx + aby * aby)).clamp(0.0, 1.0);
    (p.0 - a.0 - u * abx).hypot(p.1 - a.1 - u * aby)
}

fn lane_dist(p: Pt) -> f64 {
    seg_dist(p, BOT_LANE[0], BOT_LANE[1]).min(seg_dist(p, BOT_LANE[1], BOT_LANE[2]))
}

fn phase(t: f64) -> usize {
    if t < 210.0 {
        0
    } else if t < 480.0 {
        1
    } else if t < 840.0 {
        2
    } else {
        3
    }
}

pub struct Tracker {
    m: Arc<TrackModel>,
    roles: Roles,
    game_start: f64,
    team: Option<i32>,
    /// which side of the map our and their icons are on: (sum, count) of x + y - size
    side_ally: (f64, usize),
    side_enemy: (f64, usize),
    /// world frame, n*n
    belief: Option<Vec<f64>>,
    last_tick: Option<i64>,
    ally: HashMap<String, (f64, Pt)>,
    cand: HashMap<String, (f64, Pt)>,
    sighted: HashMap<String, (f64, Pt)>,
    /// the jungler's last sighting (game s, our frame) and his velocity then
    ls: Option<(f64, Pt)>,
    ls_v: Pt,
    seen_bot: VecDeque<i64>,
    lastp: HashMap<String, (f64, Pt)>,
    risks: VecDeque<(i64, f64)>,
    threshold: f64,
    /// when he was dead (game s, from the in-game players log): the filter waits at his fountain
    deaths: Vec<(f64, f64)>,
    /// the players log, polled every LOG_POLL_S game seconds for new deaths
    log: Option<PlayersLog>,
    pub out: Option<TrackOut>,
}

impl Tracker {
    pub fn new(m: Arc<TrackModel>, roles: Roles, game_start: f64) -> Self {
        Self {
            roles,
            game_start,
            team: None,
            side_ally: (0.0, 0),
            side_enemy: (0.0, 0),
            belief: None,
            last_tick: None,
            ally: HashMap::new(),
            cand: HashMap::new(),
            sighted: HashMap::new(),
            ls: None,
            ls_v: (0.0, 0.0),
            seen_bot: VecDeque::new(),
            lastp: HashMap::new(),
            risks: VecDeque::new(),
            threshold: m.threshold,
            deaths: Vec::new(),
            log: None,
            out: None,
            m,
        }
    }

    /// Warn at this level of the model's (see TrackModel::level); unknown names keep the default.
    pub fn with_level(mut self, name: &str) -> Self {
        if let Some(t) = self.m.level(name) {
            self.threshold = t;
        }
        self
    }

    /// His deaths: (died, back at his fountain), game seconds.
    pub fn with_deaths(mut self, deaths: Vec<(f64, f64)>) -> Self {
        self.deaths = deaths;
        self
    }

    /// Reads his deaths from the players log as it grows.
    pub fn with_log(mut self, mut log: PlayersLog) -> Self {
        log.poll();
        self.deaths = log.deaths();
        log::info!(
            "live overlay: jungle: {} players-log rows, {} deaths of {}",
            log.rows(),
            self.deaths.len(),
            log.champion
        );
        self.log = Some(log);
        self
    }

    fn dead(&self, t: f64) -> bool {
        self.deaths.iter().any(|(a, b)| *a <= t && t < *b)
    }

    /// Our jungler's Data Dragon id, when known.
    pub fn my_jungler(&self) -> Option<&str> {
        self.roles.my_jungler.as_deref()
    }

    pub fn game_start(&self) -> f64 {
        self.game_start
    }

    /// Our team (100 blue, 200 red), from which side of the map our icons are on.
    pub fn team(&self) -> Option<i32> {
        self.team
    }

    pub fn set_team(&mut self, team: i32) {
        self.team = Some(team);
    }

    fn reset(&mut self) {
        self.belief = None;
        self.ally.clear();
        self.cand.clear();
        self.sighted.clear();
        self.ls = None;
        self.ls_v = (0.0, 0.0);
        self.seen_bot.clear();
        self.lastp.clear();
        self.risks.clear();
        self.out = None;
    }

    /// One minimap read at recording second `t_rec`; returns true when a new second was scored.
    pub fn feed(&mut self, t_rec: f64, dets: &[MmDet]) -> bool {
        let gt = t_rec - self.game_start;
        if let Some(last) = self.last_tick {
            if gt < last as f64 - 1.0 || gt > last as f64 + 30.0 {
                self.reset();
                self.last_tick = None;
            }
        }
        let size = self.m.size;
        for d in dets.iter().filter(|d| d.conf >= MIN_CONF) {
            let p = (d.x, d.y);
            let side = p.0 + p.1 - size;
            if d.team == "ally" {
                self.ally.insert(d.champion.clone(), (gt, p));
                self.side_ally.0 += side;
                self.side_ally.1 += 1;
            } else {
                self.side_enemy.0 += side;
                self.side_enemy.1 += 1;
                if let Some((t0, q)) = self.cand.get(&d.champion) {
                    if gt - t0 <= CONFIRM_S && hyp(*q, p) <= CONFIRM_UNITS {
                        self.sighted.insert(d.champion.clone(), (gt, p));
                    }
                }
                self.cand.insert(d.champion.clone(), (gt, p));
            }
        }
        // our team: our icons sit nearer our base than theirs, on average (a sum would be swayed by the
        // side lanes: red's top laner walks up the blue half of the map)
        if self.team.is_none() && self.side_ally.1 >= TEAM_VOTES && self.side_enemy.1 >= TEAM_VOTES
        {
            let mean = |s: (f64, usize)| s.0 / s.1 as f64;
            self.team = Some(if mean(self.side_ally) < mean(self.side_enemy) {
                100
            } else {
                200
            });
        }
        let mut scored = false;
        let to = gt.floor() as i64;
        let from = self.last_tick.map_or(to, |l| l + 1);
        for s in from..=to {
            scored |= self.tick(s);
        }
        if from <= to {
            self.last_tick = Some(to);
        }
        scored
    }

    /// Walking distance (units, world frame) between two points: 8-neighbour Dijkstra over the walkable cells,
    /// from the walkable cell nearest each end (jgcover.py's geodesic, on this model's grid).
    fn walk_dist(&self, a: Pt, b: Pt) -> Option<f64> {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        let n = self.m.n;
        let cell = self.m.cell();
        let ok = |i: usize| self.m.walk[i] > 0.0;
        let nearest = |p: Pt| -> Option<usize> {
            let (iy, ix) = self.ci(p);
            if ok(iy * n + ix) {
                return Some(iy * n + ix);
            }
            (0..n * n).filter(|&i| ok(i)).min_by(|&i, &j| {
                let d = |k: usize| ((k / n) as f64 - iy as f64).hypot((k % n) as f64 - ix as f64);
                d(i).total_cmp(&d(j))
            })
        };
        let (s, g) = (nearest(a)?, nearest(b)?);
        let mut dist = vec![f64::INFINITY; n * n];
        let mut q = BinaryHeap::new();
        dist[s] = 0.0;
        q.push(Reverse((0u64, s)));
        // the heap orders by the distance in micro-cells; the distances themselves stay exact
        while let Some(Reverse((dk, i))) = q.pop() {
            if i == g {
                return Some(dist[g] * cell);
            }
            if dk > (dist[i] * 1e6).round() as u64 {
                continue;
            }
            let d0 = dist[i];
            let (y, x) = ((i / n) as i64, (i % n) as i64);
            for (dy, dx) in [
                (-1, -1),
                (-1, 0),
                (-1, 1),
                (0, -1),
                (0, 1),
                (1, -1),
                (1, 0),
                (1, 1),
            ] {
                let (yy, xx) = (y + dy, x + dx);
                if yy < 0 || xx < 0 || yy >= n as i64 || xx >= n as i64 {
                    continue;
                }
                let j = yy as usize * n + xx as usize;
                if !ok(j) {
                    continue;
                }
                let nd = d0
                    + if dy != 0 && dx != 0 {
                        std::f64::consts::SQRT_2
                    } else {
                        1.0
                    };
                if nd < dist[j] {
                    dist[j] = nd;
                    q.push(Reverse(((nd * 1e6).round() as u64, j)));
                }
            }
        }
        None
    }

    fn cf(&self, p: Pt) -> Pt {
        if self.team == Some(200) {
            (self.m.size - p.1, self.m.size - p.0)
        } else {
            p
        }
    }

    fn ci(&self, p: Pt) -> (usize, usize) {
        let c = self.m.cell();
        let n = self.m.n as f64;
        (
            (p.1 / c).floor().clamp(0.0, n - 1.0) as usize,
            (p.0 / c).floor().clamp(0.0, n - 1.0) as usize,
        )
    }

    /// A point mass at p blurred as scipy's gaussian_filter(sigma 0.5, mode reflect).
    fn onehot(&self, p: Pt) -> Vec<f64> {
        let n = self.m.n;
        let (iy, ix) = self.ci(p);
        let k = [
            (-8.0f64).exp(),
            (-2.0f64).exp(),
            1.0,
            (-2.0f64).exp(),
            (-8.0f64).exp(),
        ];
        let ks: f64 = k.iter().sum();
        let refl = |i: i64| -> usize {
            let n = n as i64;
            (if i < 0 {
                -i - 1
            } else if i >= n {
                2 * n - i - 1
            } else {
                i
            }) as usize
        };
        let mut b = vec![0.0; n * n];
        for (a, wy) in k.iter().enumerate() {
            for (c, wx) in k.iter().enumerate() {
                let y = refl(iy as i64 + a as i64 - 2);
                let x = refl(ix as i64 + c as i64 - 2);
                b[y * n + x] += wy * wx / (ks * ks);
            }
        }
        let s: f64 = b.iter().sum();
        b.iter_mut().for_each(|v| *v /= s);
        b
    }

    fn init_belief(&self, t: f64, enemy: i32) -> Vec<f64> {
        let n = self.m.n;
        if t < 5.0 {
            let f = FOUNTAIN[if enemy == 100 { 0 } else { 1 }];
            return self.onehot(f);
        }
        let mi = ((t / 60.0) as usize).min(30);
        let mut b = vec![0.0; n * n];
        for iy in 0..n {
            for ix in 0..n {
                let (sy, sx) = if enemy == 100 {
                    (iy, ix)
                } else {
                    (n - 1 - iy, n - 1 - ix)
                };
                b[iy * n + ix] = self.m.prior[mi * n * n + sy * n + sx] * self.m.walk[iy * n + ix];
            }
        }
        let s: f64 = b.iter().sum();
        b.iter_mut().for_each(|v| *v /= s.max(1e-12));
        b
    }

    /// One second of movement (world frame) for the enemy jungler of team `enemy`.
    fn step(&self, b: &[f64], t: f64, enemy: i32) -> Vec<f64> {
        let n = self.m.n;
        let ph = phase(t);
        let mut out = vec![0.0; n * n];
        for iy in 0..n {
            for ix in 0..n {
                let m0 = b[iy * n + ix];
                if m0 == 0.0 {
                    continue;
                }
                let (sy, sx, rev) = if enemy == 100 {
                    (iy, ix, false)
                } else {
                    (n - 1 - iy, n - 1 - ix, true)
                };
                let base = ((ph * n + sy) * n + sx) * OFFS;
                for k in 0..OFFS {
                    let kk = if rev { OFFS - 1 - k } else { k };
                    let (dy, dx) = (k as i64 / 5 - 2, k as i64 % 5 - 2);
                    let (y, x) = (iy as i64 + dy, ix as i64 + dx);
                    if y < 0 || x < 0 || y >= n as i64 || x >= n as i64 {
                        continue;
                    }
                    out[y as usize * n + x as usize] += m0 * self.m.trans[base + kk];
                }
            }
        }
        let r = self.m.recall;
        let total: f64 = b.iter().sum();
        let f = FOUNTAIN[if enemy == 100 { 0 } else { 1 }];
        let (fy, fx) = self.ci(f);
        out.iter_mut().for_each(|v| *v *= 1.0 - r);
        out[fy * n + fx] += r * total;
        out
    }

    fn tick(&mut self, s: i64) -> bool {
        if s % LOG_POLL_S == 0 {
            if let Some(log) = &mut self.log {
                if log.poll() {
                    self.deaths = log.deaths();
                }
            }
        }
        let Some(team) = self.team else {
            return false;
        };
        let t = s as f64;
        let enemy = 300 - team;
        let n = self.m.n;
        let cell = self.m.cell();
        let size = self.m.size;
        let now = |m: &HashMap<String, (f64, Pt)>, name: &str| -> Option<Pt> {
            m.get(name)
                .filter(|(t0, _)| *t0 > t - 1.0 && *t0 <= t)
                .map(|x| x.1)
        };
        let held = |m: &HashMap<String, (f64, Pt)>, name: &str| -> Option<Pt> {
            m.get(name)
                .filter(|(t0, _)| t - *t0 <= HOLD_ALLY_S && *t0 <= t + 1.0)
                .map(|x| x.1)
        };
        // the enemy laners' last sightings
        let roles = self.roles.clone();
        for name in [
            &roles.enemy_adc,
            &roles.enemy_support,
            &roles.enemy_mid,
            &roles.enemy_top,
        ]
        .into_iter()
        .flatten()
        {
            if let Some(p) = now(&self.sighted, name) {
                self.lastp.insert(name.clone(), (t, self.cf(p)));
            }
        }
        let jpos = now(&self.sighted, &roles.jungler);
        if let Some(p) = jpos {
            let c = self.cf(p);
            self.ls_v = match self.ls {
                Some((t0, q)) if t - t0 <= 2.0 => (
                    (c.0 - q.0) / (t - t0).max(1.0),
                    (c.1 - q.1) / (t - t0).max(1.0),
                ),
                _ => (0.0, 0.0),
            };
            self.ls = Some((t, c));
            if c.0 - c.1 > 0.0 {
                self.seen_bot.push_back(s);
            }
        }
        while self.seen_bot.front().is_some_and(|x| s - x > 60) {
            self.seen_bot.pop_front();
        }
        // the movement filter
        let allies: Vec<Pt> = self
            .ally
            .keys()
            .filter_map(|k| held(&self.ally, k))
            .collect();
        let b = match (jpos, self.belief.take()) {
            _ if self.dead(t) => self.onehot(FOUNTAIN[if enemy == 100 { 0 } else { 1 }]),
            (Some(p), _) => self.onehot(p),
            (None, None) => self.init_belief(t, enemy),
            (None, Some(b)) => {
                let pred = self.step(&b, t, enemy);
                let mut b = pred.clone();
                let turrets: Vec<Pt> = BLUE_TURRETS
                    .iter()
                    .map(|&(x, y)| {
                        if team == 100 {
                            (x, y)
                        } else {
                            (size - x, size - y)
                        }
                    })
                    .collect();
                for iy in 0..n {
                    for ix in 0..n {
                        let c = ((ix as f64 + 0.5) * cell, (iy as f64 + 0.5) * cell);
                        let ins = allies.iter().any(|a| hyp(*a, c) <= VIS_CHAMP)
                            || turrets.iter().any(|q| hyp(*q, c) <= VIS_TURRET);
                        let (py, px) = if team == 100 {
                            (iy, ix)
                        } else {
                            (n - 1 - iy, n - 1 - ix)
                        };
                        let lik = if ins {
                            1.0 - self.m.pd_in[py * n + px].clamp(0.0, 0.98)
                        } else {
                            1.0 - self.m.pd_out[py * n + px].clamp(0.0, 0.9)
                        };
                        b[iy * n + ix] *= lik;
                    }
                }
                let s2: f64 = b.iter().sum();
                if s2 > 1e-15 {
                    b.iter_mut().for_each(|v| *v /= s2);
                    b
                } else {
                    let s0: f64 = pred.iter().sum::<f64>().max(1e-300);
                    pred.into_iter().map(|v| v / s0).collect()
                }
            }
        };
        self.belief = Some(b);
        let Some(me) = held(&self.ally, &roles.me) else {
            self.out = None;
            return false;
        };
        let a = self.cf(me);
        let bw = self.belief.as_ref().expect("set above");
        // our frame: the belief and the walkable mask reflected for red
        let canon = |v: &[f64], iy: usize, ix: usize| -> f64 {
            if team == 200 {
                v[(n - 1 - ix) * n + (n - 1 - iy)]
            } else {
                v[iy * n + ix]
            }
        };
        let bs: f64 = bw.iter().sum::<f64>().max(1e-300);
        let ws: f64 = self.m.walk.iter().sum::<f64>().max(1.0);
        let (mut h3000, mut h2000, mut h1200, mut hexp, mut hbot, mut hmax) =
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0f64);
        for iy in 0..n {
            for ix in 0..n {
                let q = 0.995 * canon(bw, iy, ix) / bs + 0.005 * canon(&self.m.walk, iy, ix) / ws;
                let (cx, cy) = ((ix as f64 + 0.5) * cell, (iy as f64 + 0.5) * cell);
                let da = hyp((cx, cy), a);
                if da <= 3000.0 {
                    h3000 += q;
                }
                if da <= 2000.0 {
                    h2000 += q;
                }
                if da <= 1200.0 {
                    h1200 += q;
                }
                hexp += q * da;
                if cx - cy > 2500.0 && cx + cy > 9000.0 && cx + cy < 20000.0 {
                    hbot += q;
                }
                hmax = hmax.max(q);
            }
        }
        let (sage, d_ls, slack, live_warn, head) = match self.ls {
            Some((t0, q)) => {
                let sage = t - t0;
                let d = hyp(q, a);
                let slack = d - (300.0 + 330.0 * sage);
                let v = self.ls_v;
                let sp = v.0.hypot(v.1);
                let head = (v.0 * (a.0 - q.0) + v.1 * (a.1 - q.1)) / (sp * d.max(1.0) + 1e-6);
                (
                    sage.min(999.0),
                    d,
                    slack,
                    f64::from(u8::from(sage <= 15.0 && slack < 3000.0)),
                    head,
                )
            }
            None => (999.0, 99999.0, 99999.0, 0.0, 0.0),
        };
        let dist_to = |name: &Option<String>| -> Option<Pt> {
            name.as_ref()
                .and_then(|x| held(&self.ally, x))
                .map(|p| self.cf(p))
        };
        let sup = dist_to(&roles.support);
        let mj = dist_to(&roles.my_jungler);
        let lp = |name: &Option<String>| -> (f64, f64) {
            match name.as_ref().and_then(|x| self.lastp.get(x)) {
                Some((t0, q)) => (t - t0, hyp(*q, a)),
                None => (999.0, 99999.0),
            }
        };
        let n_near = self
            .sighted
            .iter()
            .filter(|(_, (t0, p))| *t0 > t - 1.0 && *t0 <= t && hyp(self.cf(*p), a) < 2500.0)
            .count();
        let ot1 = OUR_BOT_T1;
        let et1 = (size - 981.0, size - 10441.0);
        let mut f: HashMap<&str, f64> = HashMap::new();
        f.insert("t", t);
        f.insert("sage", sage);
        f.insert("d_ls", d_ls);
        f.insert("slack", slack);
        f.insert("live_warn", live_warn);
        f.insert("h3000", h3000);
        f.insert("h2000", h2000);
        f.insert("h1200", h1200);
        f.insert("h_exp_d", hexp);
        f.insert("h_botriver", hbot);
        f.insert("h_max", hmax);
        f.insert("ax", a.0);
        f.insert("ay", a.1);
        f.insert("a_lane", lane_dist(a));
        f.insert("a_prog", a.0 - a.1);
        f.insert("a_t1", hyp(a, ot1));
        f.insert("a_et1", hyp(a, et1));
        f.insert(
            "inlane",
            f64::from(u8::from(lane_dist(a) < 1800.0 && a.0 - a.1 > 3000.0)),
        );
        f.insert("d_sup", sup.map_or(99999.0, |p| hyp(p, a)));
        f.insert("d_myjg", mj.map_or(99999.0, |p| hyp(p, a)));
        f.insert("myjg_x", mj.map_or(-1.0, |p| p.0));
        f.insert("myjg_y", mj.map_or(-1.0, |p| p.1));
        for (age_k, d_k, r) in [
            ("eadc_age", "eadc_d", &roles.enemy_adc),
            ("esup_age", "esup_d", &roles.enemy_support),
            ("emid_age", "emid_d", &roles.enemy_mid),
            ("etop_age", "etop_d", &roles.enemy_top),
        ] {
            let (age, d) = lp(r);
            f.insert(age_k, age);
            f.insert(d_k, d);
        }
        f.insert("n_en_near", n_near as f64);
        f.insert("ls_vx", self.ls_v.0);
        f.insert("ls_vy", self.ls_v.1);
        f.insert("ls_speed", self.ls_v.0.hypot(self.ls_v.1));
        f.insert("ls_head", head);
        f.insert("seen_bot60", self.seen_bot.len() as f64);
        let x: Vec<f64> = self
            .m
            .features
            .iter()
            .map(|k| f.get(k.as_str()).copied().unwrap_or(f64::NAN))
            .collect();
        let risk = self.m.predict(&x);
        let feats = x;
        self.risks.push_back((s, risk));
        let hold = self.m.hold_s as i64;
        while self.risks.front().is_some_and(|(t0, _)| s - t0 >= hold) {
            self.risks.pop_front();
        }
        let held_risk = self.risks.iter().map(|x| x.1).fold(0.0, f64::max);
        // the likeliest cells, world frame
        let mut cells: Vec<(usize, f64)> = bw.iter().copied().enumerate().collect();
        cells.sort_by(|p, q| q.1.total_cmp(&p.1));
        let top = cells.first().map_or(0.0, |c| c.1).max(1e-12);
        let heat = cells
            .iter()
            .take(HEAT_CELLS)
            .filter(|c| c.1 >= 0.02 * top)
            .map(|&(i, v)| {
                (
                    ((i % n) as f64 + 0.5) * cell,
                    ((i / n) as f64 + 0.5) * cell,
                    v / top,
                )
            })
            .collect();
        let my_jg_walk = roles
            .my_jungler
            .as_ref()
            .and_then(|x| held(&self.ally, x))
            .and_then(|p| self.walk_dist(me, p));
        self.out = Some(TrackOut {
            t,
            risk,
            held: held_risk,
            warn: held_risk >= self.threshold,
            heat,
            x: feats,
            dead: self.dead(t),
            me: a,
            my_jg_walk,
            sage,
        });
        true
    }
}

/// wall clock minus game time for the lines of this game: the game's start known, or only the
/// recording's (the loading screen comes between)
pub const KNOWN_START: (f64, f64) = (-10.0, 10.0);
pub const RECORDING_START: (f64, f64) = (-10.0, 180.0);

/// One players-log line (`players-<day>.jsonl`: a scoreboard a second with gameTime, and per
/// player champion, dead, respawn) of the game that started at `start_ms` (epoch ms), for one
/// champion: (game s, dead, respawn s). Lines of other games are told apart by their game time
/// agreeing with their wall clock.
/// `lag`: how far the wall clock may run ahead of the game time, in s: about 0 when the start is
/// known; when only the recording's start is known (a game in progress), up to the loading screen.
fn log_row(
    line: &str,
    champion: &str,
    start_ms: f64,
    len_s: f64,
    lag: (f64, f64),
) -> Option<(f64, bool, f64)> {
    let v = serde_json::from_str::<serde_json::Value>(line).ok()?;
    let (ts, gt) = (v["ts"].as_f64()?, v["payload"]["gameTime"].as_f64()?);
    let wall = (ts - start_ms) / 1000.0;
    if wall < -5.0 || wall > len_s + lag.1 + 60.0 || wall - gt < lag.0 || wall - gt > lag.1 {
        return None;
    }
    let p = v["payload"]["players"]
        .as_array()?
        .iter()
        .find(|p| p["champion"].as_str() == Some(champion))?;
    Some((
        gt,
        p["dead"].as_bool().unwrap_or(false),
        p["respawn"].as_f64().unwrap_or(0.0),
    ))
}

/// Death intervals (died, back at his fountain) from scoreboard rows; a death still running at the
/// last row ends at its respawn timer.
fn deaths_from_rows(rows: &[(f64, bool, f64)]) -> Vec<(f64, f64)> {
    let mut rows = rows.to_vec();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut open = false;
    for (gt, dead, respawn) in rows {
        match (dead, open) {
            (true, false) => {
                open = true;
                out.push((gt, gt + respawn.max(1.0)));
            }
            (true, true) => {
                if let Some(last) = out.last_mut() {
                    last.1 = last.1.max(gt + respawn.max(0.0));
                }
            }
            (false, true) => {
                if let Some(last) = out.last_mut() {
                    last.1 = last.1.min(gt);
                }
                open = false;
            }
            (false, false) => {}
        }
    }
    out
}

/// One champion's deaths from players-log lines, for the game that started at `start_ms`.
pub fn deaths_from_log(
    lines: impl Iterator<Item = String>,
    champion: &str,
    start_ms: f64,
    len_s: f64,
) -> Vec<(f64, f64)> {
    let rows: Vec<_> = lines
        .filter_map(|l| log_row(&l, champion, start_ms, len_s, KNOWN_START))
        .collect();
    deaths_from_rows(&rows)
}

/// The app's players log, read as it grows (the app writes it once a second during a game): a
/// recording reviewed after the game reads it whole at the first poll, a game in progress picks up
/// new deaths within a poll.
#[derive(Clone, Debug)]
pub struct PlayersLog {
    files: Vec<std::path::PathBuf>,
    offsets: Vec<u64>,
    champion: String,
    start_ms: f64,
    len_s: f64,
    lag: (f64, f64),
    rows: Vec<(f64, bool, f64)>,
}

impl PlayersLog {
    pub fn new(
        files: Vec<std::path::PathBuf>,
        champion: &str,
        start_ms: f64,
        len_s: f64,
        lag: (f64, f64),
    ) -> Self {
        Self {
            lag,
            offsets: vec![0; files.len()],
            files,
            champion: champion.to_string(),
            start_ms,
            len_s,
            rows: Vec::new(),
        }
    }

    /// Reads the lines added since the last poll; true when this game got new rows.
    pub fn poll(&mut self) -> bool {
        use std::io::{Read, Seek, SeekFrom};
        let n0 = self.rows.len();
        for (k, path) in self.files.iter().enumerate() {
            let Ok(mut f) = std::fs::File::open(path) else {
                continue;
            };
            let mut buf = Vec::new();
            if f.seek(SeekFrom::Start(self.offsets[k])).is_err() || f.read_to_end(&mut buf).is_err()
            {
                continue;
            }
            // only whole lines: a line being written stays for the next poll
            let Some(end) = buf.iter().rposition(|&b| b == b'\n') else {
                continue;
            };
            self.offsets[k] += end as u64 + 1;
            for l in String::from_utf8_lossy(&buf[..end]).lines() {
                if let Some(r) = log_row(l, &self.champion, self.start_ms, self.len_s, self.lag) {
                    self.rows.push(r);
                }
            }
        }
        self.rows.len() > n0
    }

    pub fn deaths(&self) -> Vec<(f64, f64)> {
        deaths_from_rows(&self.rows)
    }

    pub fn rows(&self) -> usize {
        self.rows.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> TrackModel {
        // 4x4 grid, stand-still movement, no trees: enough for the filter's bookkeeping
        let n = 4;
        let mut trans = vec![0.0; 4 * n * n * OFFS];
        for c in 0..4 * n * n {
            trans[c * OFFS + 12] = 1.0;
        }
        TrackModel {
            n,
            size: 14870.0,
            features: vec!["h3000".into()],
            baseline: 0.0,
            trees: vec![],
            threshold: 0.5,
            hold_s: 4,
            levels: vec![("more".into(), 0.4)],
            trans,
            pd_in: vec![0.9; n * n],
            pd_out: vec![0.0; n * n],
            recall: 0.0,
            walk: vec![1.0; n * n],
            prior: vec![1.0; 31 * n * n],
            test: TestJson {
                x: vec![],
                p: vec![],
            },
        }
    }

    fn det(c: &str, team: &'static str, x: f64, y: f64) -> MmDet {
        MmDet {
            champion: c.into(),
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
    fn deaths_come_from_the_players_log_of_this_game_only() {
        let line = |ts: f64, gt: f64, dead: bool, respawn: f64| {
            format!(
                r#"{{"source":"players","ts":{ts},"payload":{{"gameTime":{gt},"players":[{{"champion":"Lee Sin","dead":{dead},"respawn":{respawn}}}]}}}}"#
            )
        };
        let start = 1_000_000.0;
        let lines = vec![
            line(start - 3_600_000.0, 300.0, true, 20.0), // another game
            line(start + 299_000.0, 299.0, false, 0.0),
            line(start + 300_000.0, 300.0, true, 18.0),
            line(start + 301_000.0, 301.0, true, 17.0),
            line(start + 318_000.0, 318.0, false, 0.0),
        ];
        let d = deaths_from_log(lines.into_iter(), "Lee Sin", start, 1800.0);
        assert_eq!(d, vec![(300.0, 318.0)]);
    }

    #[test]
    fn the_players_log_is_read_as_it_grows() {
        use std::io::Write;
        let line = |gt: f64, dead: bool, respawn: f64| {
            format!(
                r#"{{"source":"players","ts":{},"payload":{{"gameTime":{gt},"players":[{{"champion":"Ekko","dead":{dead},"respawn":{respawn}}}]}}}}"#,
                1000.0 * gt
            )
        };
        let path =
            std::env::temp_dir().join(format!("jgtrack-log-test-{}.jsonl", std::process::id()));
        let mut f = std::fs::File::create(&path).unwrap();
        writeln!(f, "{}", line(99.0, false, 0.0)).unwrap();
        let mut log = PlayersLog::new(vec![path.clone()], "Ekko", 0.0, 1800.0, KNOWN_START);
        assert!(log.poll());
        assert!(log.deaths().is_empty());
        // he dies; half a line is still being written
        writeln!(f, "{}", line(100.0, true, 20.0)).unwrap();
        write!(f, "{{\"source\":\"pla").unwrap();
        f.flush().unwrap();
        assert!(log.poll());
        assert_eq!(log.deaths(), vec![(100.0, 120.0)]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_level_picks_its_threshold() {
        let m = Arc::new(tiny());
        let tr = Tracker::new(m.clone(), Roles::default(), 0.0).with_level("more");
        assert_eq!(tr.threshold, 0.4);
        let tr = Tracker::new(m, Roles::default(), 0.0).with_level("nonsense");
        assert_eq!(tr.threshold, 0.5);
    }

    #[test]
    fn a_tree_ensemble_walks_left_on_threshold_and_missing() {
        let mut m = tiny();
        m.trees.push(TreeJson {
            f: vec![0, 0, 0],
            thr: vec![1.0, 0.0, 0.0],
            l: vec![1, 0, 0],
            r: vec![2, 0, 0],
            leaf: vec![0, 1, 1],
            v: vec![0.0, -1.0, 1.0],
            miss_left: vec![1, 0, 0],
        });
        assert!((m.predict(&[1.0]) - 1.0 / (1.0 + 1f64.exp())).abs() < 1e-12);
        assert!((m.predict(&[2.0]) - 1.0 / (1.0 + (-1f64).exp())).abs() < 1e-12);
        assert!(m.predict(&[f64::NAN]) < 0.5);
    }

    #[test]
    fn walking_distance_goes_around_a_wall() {
        // 4x4 cells of 3717.5 units; the second row is a wall but for its last cell
        let mut m = tiny();
        m.walk = vec![
            1.0, 1.0, 1.0, 1.0, //
            0.0, 0.0, 0.0, 1.0, //
            1.0, 1.0, 1.0, 1.0, //
            1.0, 1.0, 1.0, 1.0,
        ];
        let c = 14870.0 / 4.0;
        let tr = Tracker::new(Arc::new(m), Roles::default(), 0.0);
        let at = |ix: f64, iy: f64| ((ix + 0.5) * c, (iy + 0.5) * c);
        // straight up is 2 cells; around the wall through its gap: 4 straight + 2 diagonal
        let d = tr.walk_dist(at(0.0, 0.0), at(0.0, 2.0)).unwrap();
        assert!(
            (d - (4.0 + 2.0 * std::f64::consts::SQRT_2) * c).abs() < 1.0,
            "{d}"
        );
        assert!((tr.walk_dist(at(0.0, 0.0), at(3.0, 0.0)).unwrap() - 3.0 * c).abs() < 1.0);
        // a point on the wall starts from the nearest walkable cell
        assert!(tr.walk_dist(at(1.0, 1.0), at(1.0, 0.0)).unwrap() < 1.0);
    }

    #[test]
    fn unseen_where_we_look_moves_the_mass_away_and_a_sighting_resets_it() {
        let m = Arc::new(tiny());
        let roles = Roles {
            me: "Ashe".into(),
            jungler: "Ekko".into(),
            ..Default::default()
        };
        let mut tr = Tracker::new(m, roles, 0.0);
        tr.set_team(100);
        // he shows next to us, then is gone while we stand there: the filter leaves our cell
        // (cells are 3717 units: stand on a cell's centre so it is in sight)
        let me = det("Ashe", "ally", 9293.0, 1858.0);
        tr.feed(100.2, &[me.clone(), det("Ekko", "enemy", 9300.0, 1900.0)]);
        tr.feed(100.6, &[me.clone(), det("Ekko", "enemy", 9350.0, 1900.0)]);
        tr.feed(101.0, std::slice::from_ref(&me));
        let near_seen = tr.out.as_ref().unwrap().heat[0];
        tr.feed(102.0, std::slice::from_ref(&me));
        let b = tr.belief.as_ref().unwrap();
        assert!((b.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        let (iy, ix) = tr.ci((9300.0, 1900.0));
        assert!(b[iy * 4 + ix] < 0.5, "we look there and don't see him");
        assert!(near_seen.2 > 0.99);
    }

    #[test]
    fn a_red_player_is_found_from_the_icons_and_lanes_keep_their_names() {
        let m = Arc::new(tiny());
        let roles = Roles {
            me: "Ashe".into(),
            jungler: "Ekko".into(),
            ..Default::default()
        };
        let mut tr = Tracker::new(m, roles, 0.0);
        // our top laner walks up the blue half: the means still say red
        for i in 0..100 {
            tr.feed(
                1.0 + i as f64 * 0.1,
                &[
                    det("Ashe", "ally", 13000.0, 12000.0),
                    det("Garen", "ally", 1500.0, 9000.0),
                    det("Ekko", "enemy", 2000.0, 2000.0),
                ],
            );
        }
        assert_eq!(tr.team(), Some(200));
        // red's bot lane (bottom right in the world) is bot lane in our frame too
        let c = tr.cf((13500.0, 4000.0));
        assert!(lane_dist(c) < 1800.0 && c.0 - c.1 > 3000.0);
    }

    #[test]
    fn the_shipped_trees_match_the_exporter() {
        let p = crate::engine::live_dir().join("assets/jgtrack_live.json");
        let m = TrackModel::load(&p).unwrap();
        assert!(m.self_test() < 1e-4, "max diff {}", m.self_test());
    }
}
