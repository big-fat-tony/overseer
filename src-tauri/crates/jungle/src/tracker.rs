//! The enemy jungler's camps, as a particle filter over his possible games.
//!
//! Each particle is one story of what he has done: which camps he cleared and when (so when each
//! respawns), what he is doing now (walking to a target, clearing a camp, in a lane, recalling) and his
//! camp and lane CS. Between observations every story plays on by the patch priors (first spawns,
//! respawns, clear times, and how junglers pick their next camp / gank / recall). Observations weight
//! the stories and the unlikely ones are dropped:
//! - a sighting on the minimap (`Seen`): his position now; stories that put him far away lose weight,
//!   and every story then continues from where he was seen;
//! - a minimap read without him (`Unseen`, with the allies' icons): stories that put him next to an ally,
//!   where he would have shown, lose weight;
//! - his CS on the Tab scoreboard (`Scoreboard`): his CS can't be below it, and it matches his CS now or
//!   when last seen (the client's copy of an enemy's CS updates only while he is visible);
//! - a camp seen up or dead (`Camp`); his death (`Died`).
//!
//! The output (`Estimate`) keeps the whole distribution: per camp the chance it's up and the respawn
//! time when it's down, where he is (by place) and his next target (camps, ganks per lane, base), each
//! with its probability, so callers can show one best guess or several.
//!
//! Times are game seconds; positions map units (0..~14870, blue fountain bottom left).

use std::collections::HashMap;

use serde::Serialize;

use super::priors::{CampDef, Priors};

pub type P2 = (f64, f64);

const FOUNTAIN: [P2; 2] = [(394.0, 461.0), (14340.0, 14391.0)];
/// where a gank / lane visit happens (the lane's river end, where junglers enter it)
const LANES: [(&str, P2); 3] = [
    ("lane_top", (2300.0, 12400.0)),
    ("lane_mid", (7400.0, 7400.0)),
    ("lane_bot", (12400.0, 2300.0)),
];
const WALK_SPEED: f64 = 385.0;
const RECALL_S: f64 = 8.0;
const SHOP_S: f64 = 10.0;
/// a sighting's own error (detector + timing)
const SEEN_SIGMA: f64 = 1500.0;
/// an enemy this close to an ally's icon shows on the minimap
const ALLY_SIGHT: f64 = 1100.0;
const NEAR_CAMP: f64 = 600.0;
/// sightings closer together than this weigh the stories once (a burst of reads is one piece of news)
const SEEN_EVERY_S: f64 = 2.0;
const INVADE: f64 = 0.35;
/// how far back his route goes
const ROUTE_S: f64 = 120.0;
/// Tab reads closer together than this are one press
const TAB_EVERY_S: f64 = 5.0;
/// an ally icon this close to a camp is at it...
const ALLY_AT_CAMP: f64 = 650.0;
/// ...and takes it at this rate (a clear takes ~10 s)
const ALLY_TAKE_PER_S: f64 = 0.08;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Camp(usize),
    Lane(usize),
    Base,
}

#[derive(Debug, Clone, Copy)]
enum Act {
    Walk {
        from: P2,
        to: Target,
        t0: f64,
        t1: f64,
    },
    Clear {
        camp: usize,
        t0: f64,
        t1: f64,
    },
    Lane {
        lane: usize,
        t1: f64,
    },
    /// recall (at `at` until t0 + RECALL_S), then shopping at the fountain until t1
    Base {
        at: P2,
        t0: f64,
        t1: f64,
    },
    Dead {
        t1: f64,
    },
}

#[derive(Debug, Clone)]
struct Particle {
    up_at: Vec<f64>,
    /// when he cleared each camp last (NaN: never)
    cleared_at: Vec<f64>,
    act: Act,
    /// the last thing he did, as a relative label index (for the move priors)
    last: Target,
    camp_cs: f64,
    lane_cs: f64,
    /// camps cleared so far
    clears: u32,
    /// his CS when he was last seen
    cs_seen: f64,
    left_base: f64,
    w: f64,
}

impl Particle {
    /// his CS at `t`: a camp being cleared gives its CS monster by monster (here: in step with the clear)
    fn cs_at(&self, t: f64, camp_cs: &[f64]) -> f64 {
        let part = match self.act {
            Act::Clear { camp, t0, t1 } if t > t0 && t1 > t0 => {
                camp_cs[camp] * ((t - t0) / (t1 - t0)).min(1.0)
            }
            _ => 0.0,
        };
        self.camp_cs + self.lane_cs + part
    }
}

/// What the tracker is told.
#[derive(Debug, Clone)]
pub enum Obs {
    /// the enemy jungler on the minimap
    Seen { t: f64, x: f64, y: f64 },
    /// a minimap read without him; `allies` = ally icons in it (map units)
    Unseen { t: f64, allies: Vec<P2> },
    /// ally icons on the minimap while he is on it too (an ally standing at a camp is taking it)
    Allies { t: f64, allies: Vec<P2> },
    /// his CS on the Tab scoreboard
    Scoreboard { t: f64, cs: u32 },
    /// his monster CS, exact (from the game's replay): monster CS / 4 = camps he has taken
    JungleCs { t: f64, cs: u32 },
    /// his lane-minion CS so far, exact (replay) or counted while he was in sight: he only gets lane
    /// CS from our minions, and they give us sight around them, so every one is seen. The rest of his
    /// scoreboard CS is camps.
    LaneCs { t: f64, cs: u32 },
    /// CS he gained while in our sight, at (x, y): in a lane corridor it's lane minions, at a camp
    /// (a ward in his jungle) it's that camp, taken now
    VisibleCs { t: f64, gained: u32, x: f64, y: f64 },
    /// a camp seen up (`alive`) or cleared
    Camp { t: f64, camp: String, alive: bool },
    /// he died; back at his fountain at `respawn`
    Died { t: f64, respawn: f64 },
}

impl Obs {
    pub fn t(&self) -> f64 {
        match self {
            Obs::Seen { t, .. }
            | Obs::Unseen { t, .. }
            | Obs::Allies { t, .. }
            | Obs::Scoreboard { t, .. }
            | Obs::JungleCs { t, .. }
            | Obs::LaneCs { t, .. }
            | Obs::VisibleCs { t, .. }
            | Obs::Camp { t, .. }
            | Obs::Died { t, .. } => *t,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Prob {
    pub label: String,
    pub p: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CampEstimate {
    pub id: String,
    pub kind: String,
    pub side: Option<u16>,
    /// the enemy jungler's own camp (or a scuttle)
    pub his: bool,
    pub x: f64,
    pub y: f64,
    /// chance it's up now
    pub p_up: f64,
    /// when down: game second it's up again (weighted median over the stories where it's down)
    pub up_at: Option<f64>,
    /// spread of up_at (weighted 10..90 % range, s)
    pub spread: Option<f64>,
    /// down with a tight timer
    pub known: bool,
    /// how sure the shown state is, 0..1
    pub conf: f64,
    /// what to show: "1:40" (time until up), "up" or "up?"
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Estimate {
    pub t: f64,
    pub camps: Vec<CampEstimate>,
    /// where he is now: a camp id (clearing it or next to it), lane_top/mid/bot, base, jungle, dead
    pub places: Vec<Prob>,
    /// what he does next: a camp id, lane_top/mid/bot (a gank or farming a wave), base
    pub next: Vec<Prob>,
    /// his most likely position (mean of the stories in the most likely place)
    pub pos: Option<P2>,
    pub camp_cs: f64,
    pub lane_cs: f64,
    /// camps he has cleared so far: count -> probability
    pub cleared: Vec<Prob>,
    /// the next camp he takes, whatever he does before it (sums to 1)
    pub next_camp: Vec<Prob>,
    /// camps he probably took in the last 2 minutes, oldest first (p: chance he took it)
    pub route: Vec<Prob>,
    /// effective sample size / particles (low: the stories disagree with what was seen)
    pub ess: f64,
}

#[derive(Debug, Clone)]
pub struct Setup {
    /// the enemy jungler's champion (Data Dragon name), for his clear times
    pub champion: String,
    /// his team: 100 (blue) or 200 (red)
    pub team: u16,
    pub particles: usize,
    pub seed: u64,
}

impl Setup {
    pub fn new(champion: &str, team: u16) -> Setup {
        Setup {
            champion: champion.to_string(),
            team,
            particles: 2000,
            seed: 0x5eed_ca4b,
        }
    }
}

/// xorshift64*: small, fast and deterministic (same seed, same estimates)
#[derive(Debug, Clone)]
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn f(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f()
    }
}

pub struct Tracker {
    pri: Priors,
    setup: Setup,
    camps: Vec<CampDef>,
    /// per camp: relative label (own_red, enemy_gromp, scuttle_top)
    rel: Vec<String>,
    /// how readily he goes from one place to another (`Priors::move_rate`), by `rate_index`: asked for
    /// millions of times, so not looked up by name each time
    rates: Vec<Vec<f64>>,
    respawn: Vec<f64>,
    cs: Vec<f64>,
    clear_s: Vec<f64>,
    clear_s_early: Vec<f64>,
    camp_speed: f64,
    /// per camp: clears per second up by others than him (laners, the other jungler)
    other_rate: Vec<f64>,
    lane_rate: f64,
    lane_visit: f64,
    ps: Vec<Particle>,
    rng: Rng,
    t: f64,
    last_unseen: f64,
    last_seen: f64,
    last_allies: f64,
    /// the last exact monster CS (time, CS)
    last_jcs: (f64, f64),
    /// his lane CS comes from LaneCs (counted in sight), not from the stories
    lane_counted: bool,
    last_tab: f64,
}

fn dist(a: P2, b: P2) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn lerp(a: P2, b: P2, k: f64) -> P2 {
    let k = k.clamp(0.0, 1.0);
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
}

/// mm:ss
pub fn clock(s: f64) -> String {
    let s = s.max(0.0).round() as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The region of a map point: base, a lane, or None (jungle / river).
pub fn region(p: P2) -> Option<&'static str> {
    let (x, y) = p;
    if x + y < 5200.0 || x + y > 24400.0 {
        Some("base")
    } else if x < 2200.0 || y > 12600.0 {
        Some("lane_top")
    } else if y < 2200.0 || x > 12600.0 {
        Some("lane_bot")
    } else if (x - y).abs() < 1100.0 && x + y > 7000.0 && x + y < 22600.0 {
        Some("lane_mid")
    } else {
        None
    }
}

impl Tracker {
    pub fn new(pri: Priors, setup: Setup) -> Tracker {
        let camps = pri.camps.clone();
        let team = setup.team;
        let rel = camps
            .iter()
            .map(|c| match c.side {
                None => c.id.clone(),
                Some(s) if s == team => format!("own_{}", c.kind),
                Some(_) => format!("enemy_{}", c.kind),
            })
            .collect::<Vec<String>>();
        let places: Vec<&str> = rel
            .iter()
            .map(String::as_str)
            .chain(LANES.iter().map(|l| l.0))
            .chain(["base"])
            .collect();
        let rates = places
            .iter()
            .map(|from| places.iter().map(|to| pri.move_rate(from, to)).collect())
            .collect();
        let respawn = camps.iter().map(|c| pri.respawn(&c.kind)).collect();
        let cs = camps.iter().map(|c| pri.cs(&c.kind) as f64).collect();
        let clear_s = camps
            .iter()
            .map(|c| pri.clear_s(&setup.champion, &c.kind))
            .collect();
        let clear_s_early = camps
            .iter()
            .map(|c| pri.clear_s_early(&setup.champion, &c.kind))
            .collect();
        let camp_speed = pri
            .speed
            .straight_line_u_per_s
            .unwrap_or(500.0)
            .clamp(350.0, 700.0);
        let lane_rate = pri.lane.cs_per_s.unwrap_or(0.1).clamp(0.0, 0.6);
        let rate = |k: &str, d: f64| pri.others_per_s.get(k).copied().unwrap_or(d);
        let other_rate = camps
            .iter()
            .map(|c| match c.side {
                None => rate("scuttle", 0.007),
                Some(s) if s == team => rate("camp", 0.0019),
                Some(_) => rate("owner_camp", 0.009) + rate("camp", 0.0019),
            })
            .collect();
        let lane_visit = pri.lane.visit_s.unwrap_or(15.0).clamp(5.0, 40.0);
        let mut tr = Tracker {
            rng: Rng(setup.seed | 1),
            pri,
            setup,
            camps,
            rel,
            rates,
            respawn,
            cs,
            clear_s,
            clear_s_early,
            camp_speed,
            other_rate,
            lane_rate,
            lane_visit,
            ps: Vec::new(),
            t: 0.0,
            last_unseen: f64::NEG_INFINITY,
            last_seen: f64::NEG_INFINITY,
            last_allies: f64::NEG_INFINITY,
            last_jcs: (0.0, 0.0),
            lane_counted: false,
            last_tab: f64::NEG_INFINITY,
        };
        tr.reset();
        tr
    }

    /// Back to the start of the game (all camps waiting for their first spawn, him in his fountain).
    pub fn reset(&mut self) {
        let n = self.setup.particles.max(1);
        let up: Vec<f64> = self
            .camps
            .iter()
            .map(|c| self.pri.first_spawn(&c.kind))
            .collect();
        let home = self.fountain();
        let base = Particle {
            up_at: up,
            cleared_at: vec![f64::NAN; self.camps.len()],
            act: Act::Base {
                at: home,
                t0: -RECALL_S,
                t1: 0.0,
            },
            last: Target::Base,
            camp_cs: 0.0,
            lane_cs: 0.0,
            clears: 0,
            cs_seen: 0.0,
            left_base: 0.0,
            w: 1.0 / n as f64,
        };
        self.ps = vec![base; n];
        self.t = 0.0;
        self.last_unseen = f64::NEG_INFINITY;
        self.last_seen = f64::NEG_INFINITY;
        self.last_allies = f64::NEG_INFINITY;
        self.last_jcs = (0.0, 0.0);
        self.lane_counted = false;
        self.last_tab = f64::NEG_INFINITY;
    }

    pub fn camps(&self) -> &[CampDef] {
        &self.camps
    }

    /// his team (100 blue, 200 red)
    pub fn team(&self) -> u16 {
        self.setup.team
    }

    pub fn time(&self) -> f64 {
        self.t
    }

    fn fountain(&self) -> P2 {
        FOUNTAIN[if self.setup.team == 200 { 1 } else { 0 }]
    }

    fn target_pos(&self, to: Target) -> P2 {
        match to {
            Target::Camp(c) => (self.camps[c].x, self.camps[c].y),
            Target::Lane(l) => LANES[l].1,
            Target::Base => self.fountain(),
        }
    }

    fn label(&self, to: Target) -> String {
        match to {
            Target::Camp(c) => self.camps[c].id.clone(),
            Target::Lane(l) => LANES[l].0.to_string(),
            Target::Base => "base".into(),
        }
    }

    /// Where a target is in `rates`: the camps, the lanes, the base.
    fn rate_index(&self, t: Target) -> usize {
        match t {
            Target::Camp(c) => c,
            Target::Lane(l) => self.camps.len() + l,
            Target::Base => self.camps.len() + LANES.len(),
        }
    }

    fn pos_of(&self, p: &Particle, t: f64) -> P2 {
        match p.act {
            Act::Walk { from, to, t0, t1 } => {
                let k = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
                lerp(from, self.target_pos(to), k)
            }
            Act::Clear { camp, .. } => (self.camps[camp].x, self.camps[camp].y),
            Act::Lane { lane, .. } => LANES[lane].1,
            Act::Base { at, t0, .. } => {
                if t < t0 + RECALL_S {
                    at
                } else {
                    self.fountain()
                }
            }
            Act::Dead { .. } => self.fountain(),
        }
    }

    fn travel(&self, from: P2, to: Target) -> f64 {
        let d = dist(from, self.target_pos(to));
        let v = if matches!(to, Target::Camp(_)) {
            self.camp_speed
        } else {
            WALK_SPEED
        };
        d / v
    }

    /// His options from `from` at `t` (when his current act ends), with their weights.
    fn options(&self, p: &Particle, from: P2, t: f64) -> Vec<(Target, f64)> {
        let rates = &self.rates[self.rate_index(p.last)];
        let mut out = Vec::with_capacity(self.camps.len() + 4);
        let prior = |to: Target| rates[self.rate_index(to)];
        for c in 0..self.camps.len() {
            let to = Target::Camp(c);
            if p.last == to {
                continue;
            }
            let arrive = t + self.travel(from, to);
            let wait = p.up_at[c] - arrive;
            // he waits for a camp about to spawn (the scuttles most of all)
            let patience = if self.camps[c].kind == "scuttle" {
                30.0
            } else {
                12.0
            };
            if wait > patience {
                continue; // not up in time: he wouldn't go there
            }
            let mut w = prior(to) * (-self.travel(from, to) / 60.0).exp();
            if wait > 0.0 {
                w *= (-wait / 6.0).exp();
            }
            if self.rel[c].starts_with("enemy_") {
                // the per-chance rates overstate invades (the other side's camps are up most when his own
                // are too); 0.35 brings camps taken by 3:20 to the replays' 11 % for the enemy blue
                w *= INVADE;
            }
            out.push((to, w));
        }
        let out_for = t - p.left_base;
        for l in 0..LANES.len() {
            let to = Target::Lane(l);
            if p.last == to {
                continue;
            }
            // before his first clear is done, a "lane" is mostly the walk out of base; later the replays'
            // move rates overstate lanes a little (0.5 matches the training junglers' camp up-time)
            let early = if t < 120.0 { 0.2 } else { 0.5 };
            let w = prior(to) * early * (-self.travel(from, to) / 60.0).exp();
            out.push((to, w));
        }
        if p.last != Target::Base {
            // recall grows likelier the longer he's out, and with the gold from his farm
            let hazard = ((out_for - 60.0) / 300.0).clamp(0.5, 1.5);
            out.push((Target::Base, prior(Target::Base) * hazard));
        }
        if out.is_empty() {
            out.push((Target::Base, 1.0));
        }
        out
    }

    fn choose(&mut self, opts: &[(Target, f64)]) -> Target {
        let total: f64 = opts.iter().map(|o| o.1).sum();
        let mut r = self.rng.f() * total;
        for (to, w) in opts {
            if r < *w {
                return *to;
            }
            r -= w;
        }
        opts[opts.len() - 1].0
    }

    /// Starts his next act at `t` from `from`.
    fn next_act(&mut self, i: usize, from: P2, t: f64) {
        let opts = {
            let p = &self.ps[i];
            if p.last == Target::Base && t < 1.0 && !self.pri.starts.is_empty() {
                // the first camp: from the start priors
                self.camps
                    .iter()
                    .enumerate()
                    .map(|(c, _)| {
                        let w = self.pri.start_weight(&self.setup.champion, &self.rel[c]);
                        (Target::Camp(c), w)
                    })
                    .collect()
            } else {
                self.options(p, from, t)
            }
        };
        let to = self.choose(&opts);
        let t1 = t + self.travel(from, to);
        self.ps[i].act = Act::Walk {
            from,
            to,
            t0: t,
            t1,
        };
    }

    fn clear_time(&mut self, c: usize, t: f64) -> f64 {
        let base = if t < 240.0 {
            self.clear_s_early[c]
        } else {
            self.clear_s[c]
        };
        base * self.rng.range(0.8, 1.3)
    }

    /// Plays particle i on to `t`.
    fn step(&mut self, i: usize, t: f64) {
        for _ in 0..64 {
            let act = self.ps[i].act;
            match act {
                Act::Walk { to, t1, .. } if t1 <= t => {
                    let at = self.target_pos(to);
                    match to {
                        Target::Camp(c) => {
                            let start = t1.max(self.ps[i].up_at[c]);
                            if start - t1 > 15.0 {
                                self.ps[i].last = Target::Camp(c);
                                self.next_act(i, at, t1);
                                continue;
                            }
                            let d = self.clear_time(c, start);
                            self.ps[i].act = Act::Clear {
                                camp: c,
                                t0: start,
                                t1: start + d,
                            };
                        }
                        Target::Lane(l) => {
                            let d = self.lane_visit * self.rng.range(0.6, 2.2);
                            self.ps[i].act = Act::Lane {
                                lane: l,
                                t1: t1 + d,
                            };
                        }
                        Target::Base => {
                            self.ps[i].act = Act::Base {
                                at,
                                t0: t1,
                                t1: t1 + RECALL_S + SHOP_S,
                            };
                        }
                    }
                }
                Act::Clear { camp, t1, .. } if t1 <= t => {
                    let p = &mut self.ps[i];
                    p.up_at[camp] = t1 + self.respawn[camp];
                    p.cleared_at[camp] = t1;
                    p.camp_cs += self.cs[camp];
                    p.clears += 1;
                    p.last = Target::Camp(camp);
                    let at = (self.camps[camp].x, self.camps[camp].y);
                    self.next_act(i, at, t1);
                }
                Act::Lane { lane, t1 } if t1 <= t => {
                    let counted = self.lane_counted;
                    let p = &mut self.ps[i];
                    if !counted {
                        // (his lane minions are ours, killed in our sight: once they're counted, not guessed)
                        p.lane_cs += self.lane_rate * self.lane_visit;
                    }
                    p.last = Target::Lane(lane);
                    self.next_act(i, LANES[lane].1, t1);
                }
                Act::Base { t1, at, t0 } if t1 <= t => {
                    let _ = (at, t0);
                    let p = &mut self.ps[i];
                    p.last = Target::Base;
                    p.left_base = t1;
                    let home = self.fountain();
                    self.next_act(i, home, t1);
                }
                Act::Dead { t1 } if t1 <= t => {
                    let p = &mut self.ps[i];
                    p.last = Target::Base;
                    p.left_base = t1;
                    let home = self.fountain();
                    self.next_act(i, home, t1);
                }
                _ => break,
            }
        }
    }

    /// Camps up in (a, b] taken by someone else in story i (laners, the other jungler), at the measured rates.
    fn others(&mut self, i: usize, a: f64, b: f64) {
        for c in 0..self.camps.len() {
            let lam = self.other_rate[c];
            let s = self.ps[i].up_at[c].max(a);
            if lam <= 0.0 || s >= b {
                continue;
            }
            if matches!(self.ps[i].act, Act::Clear { camp, .. } if camp == c) {
                continue;
            }
            let len = b - s;
            if self.rng.f() < 1.0 - (-lam * len).exp() {
                let tc = s + self.rng.f() * len;
                self.ps[i].up_at[c] = tc + self.respawn[c];
            }
        }
    }

    /// Plays every story on to game second `t` (never backwards).
    pub fn advance(&mut self, t: f64) {
        if t <= self.t {
            return;
        }
        let t0 = self.t;
        for i in 0..self.ps.len() {
            self.others(i, t0, t);
            self.step(i, t);
        }
        self.t = t;
    }

    fn normalize(&mut self) -> f64 {
        let s: f64 = self.ps.iter().map(|p| p.w).sum();
        if s > 0.0 && s.is_finite() {
            for p in &mut self.ps {
                p.w /= s;
            }
        } else {
            let n = self.ps.len() as f64;
            for p in &mut self.ps {
                p.w = 1.0 / n;
            }
        }
        s
    }

    fn ess(&self) -> f64 {
        let s2: f64 = self.ps.iter().map(|p| p.w * p.w).sum();
        if s2 > 0.0 {
            1.0 / s2
        } else {
            0.0
        }
    }

    /// Systematic resampling when the weights have collapsed.
    fn resample_if_needed(&mut self) {
        let n = self.ps.len();
        if self.ess() > n as f64 * 0.5 {
            return;
        }
        let u0 = self.rng.f() / n as f64;
        let mut out = Vec::with_capacity(n);
        let mut c = 0.0;
        let mut j = 0;
        for k in 0..n {
            let u = u0 + k as f64 / n as f64;
            while j < n - 1 && c + self.ps[j].w < u {
                c += self.ps[j].w;
                j += 1;
            }
            let mut p = self.ps[j].clone();
            p.w = 1.0 / n as f64;
            out.push(p);
        }
        self.ps = out;
    }

    /// Applies likelihoods (one per particle); when every story is very unlikely, keeps the weights
    /// (the observation is then taken as is by the caller's re-anchoring).
    fn weigh(&mut self, lik: &[f64]) {
        let total: f64 = self.ps.iter().zip(lik).map(|(p, l)| p.w * l).sum();
        if total < 1e-9 {
            return;
        }
        for (p, l) in self.ps.iter_mut().zip(lik) {
            p.w *= l;
        }
        self.normalize();
        self.resample_if_needed();
    }

    pub fn observe(&mut self, o: &Obs) {
        let t = o.t();
        self.advance(t);
        match o {
            Obs::Seen { x, y, .. } => self.seen(t, (*x, *y)),
            Obs::Allies { allies, .. } => self.allies_at_camps(t, allies),
            Obs::Unseen { allies, .. } => {
                self.allies_at_camps(t, allies);
                if t - self.last_unseen < 1.0 || allies.is_empty() {
                    return;
                }
                self.last_unseen = t;
                let lik: Vec<f64> = self
                    .ps
                    .iter()
                    .map(|p| {
                        let at = self.pos_of(p, t);
                        if matches!(p.act, Act::Dead { .. }) {
                            return 1.0;
                        }
                        if allies.iter().any(|a| dist(*a, at) < ALLY_SIGHT) {
                            0.3
                        } else {
                            1.0
                        }
                    })
                    .collect();
                self.weigh(&lik);
            }
            Obs::Scoreboard { cs, .. } => {
                // Tab shows his CS as it is now (checked on the replays: within a couple of CS of the truth
                // even when we hadn't seen him for minutes). Lane CS is ours to count (in sight) or, until
                // counted, each story's guess: the rest is camps, handled as an exact monster CS with
                // that much more slack.
                let lane: f64 = self.ps.iter().map(|p| p.w * p.lane_cs).sum();
                let jungle = (*cs as f64 - lane).max(0.0);
                let slack = if self.lane_counted {
                    1.5
                } else {
                    3.0 + 0.05 * lane
                };
                let lik: Vec<f64> = self
                    .ps
                    .iter()
                    .map(|p| {
                        let d = *cs as f64 - p.cs_at(t, &self.cs);
                        0.003 + (-0.5 * (d / slack).powi(2)).exp()
                    })
                    .collect();
                if t - self.last_tab < TAB_EVERY_S {
                    return; // one Tab press gives several reads of the same number
                }
                self.last_tab = t;
                self.weigh(&lik);
                if self.lane_counted {
                    // his lane CS is known (counted in sight): the rest is camps, exactly
                    self.match_camp_cs(t, (jungle / 4.0).round() * 4.0);
                }
            }
            Obs::JungleCs { cs, .. } => {
                // exact, but a camp counts in as its monsters die: allow a part of one camp
                let cs = *cs as f64;
                let lik: Vec<f64> = self
                    .ps
                    .iter()
                    .map(|p| {
                        let part = match p.act {
                            Act::Clear { camp, t0, t1 } if t > t0 && t1 > t0 => {
                                self.cs[camp] * ((t - t0) / (t1 - t0)).min(1.0)
                            }
                            _ => 0.0,
                        };
                        let d = cs - (p.camp_cs + part);
                        0.003 + (-0.5 * (d / 1.5).powi(2)).exp()
                    })
                    .collect();
                self.weigh(&lik);
                self.match_camp_cs(t, cs);
            }
            Obs::VisibleCs { gained, x, y, .. } => {
                let at = (*x, *y);
                let camp = (0..self.camps.len())
                    .filter(|&c| dist(at, (self.camps[c].x, self.camps[c].y)) < NEAR_CAMP)
                    .min_by(|&a, &b| {
                        let d = |c: usize| dist(at, (self.camps[c].x, self.camps[c].y));
                        d(a).total_cmp(&d(b))
                    });
                match (camp, region(at)) {
                    (Some(c), _) => {
                        // a camp in sight: he took it now, its timer exact, in every story
                        let (respawn, cs) = (self.respawn[c], self.cs[c]);
                        for i in 0..self.ps.len() {
                            let p = &mut self.ps[i];
                            // (NaN: never cleared)
                            let recent = p.cleared_at[c] > t - 30.0;
                            if !recent {
                                p.camp_cs += cs;
                                p.clears += 1;
                            }
                            p.up_at[c] = t + respawn;
                            p.cleared_at[c] = t;
                            p.last = Target::Camp(c);
                            if matches!(p.act, Act::Clear { camp, .. } if camp == c) {
                                self.next_act(i, at, t);
                            }
                        }
                    }
                    (None, Some(r)) if r.starts_with("lane") => {
                        self.lane_counted = true;
                        for p in &mut self.ps {
                            p.lane_cs += *gained as f64;
                        }
                    }
                    _ => {}
                }
            }
            Obs::LaneCs { cs, .. } => {
                self.lane_counted = true;
                for p in &mut self.ps {
                    p.lane_cs = *cs as f64;
                }
            }
            Obs::Camp { camp, alive, .. } => {
                let Some(c) = self.camps.iter().position(|d| &d.id == camp) else {
                    return;
                };
                let respawn = self.respawn[c];
                let lik: Vec<f64> = self
                    .ps
                    .iter()
                    .map(|p| {
                        let up = p.up_at[c] <= t + 3.0;
                        let clearing =
                            matches!(p.act, Act::Clear { camp, t0, .. } if camp == c && t0 <= t);
                        match (alive, up && !clearing) {
                            (true, true) | (false, false) => 1.0,
                            _ => 0.1,
                        }
                    })
                    .collect();
                self.weigh(&lik);
                // what's seen is so: someone (maybe the other jungler) took it, at some point
                for i in 0..self.ps.len() {
                    if *alive {
                        if let Act::Clear { camp, t0, t1 } = self.ps[i].act {
                            if camp == c && t0 <= t {
                                // seen whole: he's only about to start it
                                self.ps[i].act = Act::Clear {
                                    camp,
                                    t0: t + 2.0,
                                    t1: t + 2.0 + (t1 - t0),
                                };
                            }
                        }
                    }
                    let p = &mut self.ps[i];
                    if *alive && p.up_at[c] > t {
                        p.up_at[c] = t;
                    } else if !*alive && p.up_at[c] <= t {
                        let ago = self.rng.range(0.0, respawn * 0.8);
                        self.ps[i].up_at[c] = t - ago + respawn;
                    }
                }
            }
            Obs::Died { respawn, .. } => {
                for p in &mut self.ps {
                    if let Act::Clear { camp, t0, t1 } = p.act {
                        // half a camp is left; it stays down as if cleared (it heals, but it's fought)
                        if t0 < t && t < t1 {
                            p.up_at[camp] = t;
                        }
                    }
                    p.act = Act::Dead { t1: *respawn };
                }
            }
        }
    }

    /// After an exact monster CS: every story that took too few camps takes the missing ones (camps
    /// that were up, his own first, the longest up first, at a time since the last count); one that
    /// took too many gives back its latest. The weighing before keeps the stories that needed no repair.
    fn match_camp_cs(&mut self, t: f64, cs: f64) {
        let (t_prev, cs_prev) = self.last_jcs;
        self.last_jcs = (t, cs);
        let since = if cs > cs_prev { t_prev } else { t - 90.0 };
        let per_camp = self.cs.iter().sum::<f64>() / self.cs.len().max(1) as f64;
        let team = self.setup.team;
        for i in 0..self.ps.len() {
            let (clearing, part) = match self.ps[i].act {
                Act::Clear { camp, t0, t1 } if t > t0 && t1 > t0 => {
                    (Some(camp), self.cs[camp] * ((t - t0) / (t1 - t0)).min(1.0))
                }
                Act::Clear { camp, .. } => (Some(camp), 0.0),
                _ => (None, 0.0),
            };
            let k = ((cs - self.ps[i].camp_cs - part) / per_camp).round() as i64;
            if k > 0 {
                for _ in 0..k {
                    let w: Vec<f64> = (0..self.camps.len())
                        .map(|c| {
                            let p = &self.ps[i];
                            if p.up_at[c] > t - 3.0 || Some(c) == clearing {
                                return 0.0;
                            }
                            let side = match self.camps[c].side {
                                Some(s) if s == team => 1.0,
                                None => 0.6,
                                _ => 0.15,
                            };
                            side * (1.0 + (t - p.up_at[c]).min(120.0) / 60.0)
                        })
                        .collect();
                    let total: f64 = w.iter().sum();
                    if total <= 0.0 {
                        break;
                    }
                    let mut r = self.rng.f() * total;
                    let mut c = 0;
                    while c + 1 < w.len() && r >= w[c] {
                        r -= w[c];
                        c += 1;
                    }
                    let lo = since.max(self.ps[i].up_at[c]).min(t - 3.0);
                    let tc = self.rng.range(lo, t - 2.0);
                    let p = &mut self.ps[i];
                    p.cleared_at[c] = tc;
                    p.up_at[c] = tc + self.respawn[c];
                    p.camp_cs += self.cs[c];
                    p.clears += 1;
                }
            } else if k < 0 {
                for _ in 0..(-k) {
                    let p = &self.ps[i];
                    let latest = (0..self.camps.len())
                        .filter(|&c| !p.cleared_at[c].is_nan() && Some(c) != clearing)
                        .max_by(|&a, &b| p.cleared_at[a].total_cmp(&p.cleared_at[b]));
                    let Some(c) = latest else { break };
                    let p = &mut self.ps[i];
                    p.up_at[c] = p.cleared_at[c].min(t);
                    p.cleared_at[c] = f64::NAN;
                    p.camp_cs = (p.camp_cs - self.cs[c]).max(0.0);
                    p.clears = p.clears.saturating_sub(1);
                }
            }
        }
    }

    /// Allies standing at a camp that's up take it (laners, our jungler invading): in each story where it's
    /// up and he isn't on it, it goes down at ALLY_TAKE_PER_S while they stay.
    fn allies_at_camps(&mut self, t: f64, allies: &[P2]) {
        let dt = (t - self.last_allies).clamp(0.0, 1.0);
        self.last_allies = t;
        if dt <= 0.0 || allies.is_empty() {
            return;
        }
        let p_take = 1.0 - (-ALLY_TAKE_PER_S * dt).exp();
        for c in 0..self.camps.len() {
            let at = (self.camps[c].x, self.camps[c].y);
            if !allies.iter().any(|a| dist(*a, at) < ALLY_AT_CAMP) {
                continue;
            }
            for i in 0..self.ps.len() {
                let p = &self.ps[i];
                let his = matches!(p.act, Act::Clear { camp, .. } if camp == c);
                if p.up_at[c] <= t && !his && self.rng.f() < p_take {
                    self.ps[i].up_at[c] = t + self.respawn[c];
                }
            }
        }
    }

    /// A sighting: weight by how close each story had him, then every story goes on from there.
    fn seen(&mut self, t: f64, at: P2) {
        let near = self
            .camps
            .iter()
            .enumerate()
            .map(|(c, d)| (c, dist(at, (d.x, d.y))))
            .filter(|(_, d)| *d < NEAR_CAMP)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(c, _)| c);
        let lik: Vec<f64> = self
            .ps
            .iter()
            .map(|p| {
                if matches!(p.act, Act::Dead { t1 } if t1 > t + 2.0) {
                    return 1e-4;
                }
                let d = dist(self.pos_of(p, t), at);
                let mut l = (-0.5 * (d / SEEN_SIGMA).powi(2)).exp() + 1e-4;
                if let Some(c) = near {
                    let clearing = matches!(p.act, Act::Clear { camp, .. } if camp == c);
                    if !clearing && p.up_at[c] > t + 20.0 {
                        l *= 0.3; // standing at a camp that's long dead
                    }
                }
                l
            })
            .collect();
        if t - self.last_seen >= SEEN_EVERY_S {
            self.last_seen = t;
            self.weigh(&lik);
        }
        let reg = region(at);
        for i in 0..self.ps.len() {
            // a story that had him mid-clear elsewhere was slow: he's done with that camp by now
            if let Act::Clear { camp, t0, .. } = self.ps[i].act {
                if Some(camp) != near && t0 <= t {
                    let p = &mut self.ps[i];
                    p.up_at[camp] = t + self.respawn[camp];
                    p.cleared_at[camp] = t;
                    p.camp_cs += self.cs[camp];
                    p.clears += 1;
                    p.last = Target::Camp(camp);
                    // (a placeholder: what he does now is picked below, from where he was seen)
                    p.act = Act::Base { at, t0: t, t1: t };
                }
            }
            let act = self.ps[i].act;
            let new = match (near, act) {
                (_, Act::Dead { .. }) => Act::Walk {
                    from: at,
                    to: Target::Base,
                    t0: t,
                    t1: t,
                },
                (Some(c), Act::Clear { camp, .. }) if camp == c => act,
                (Some(c), _) if self.ps[i].up_at[c] <= t + 3.0 => {
                    let d = self.clear_time(c, t);
                    let done = self.rng.range(0.0, 0.7) * d;
                    let t0 = (t - done).max(self.ps[i].up_at[c]);
                    Act::Clear {
                        camp: c,
                        t0,
                        t1: t0 + d,
                    }
                }
                _ => match (reg, act) {
                    (Some(l), Act::Lane { lane, .. }) if LANES[lane].0 == l => act,
                    (Some(l), _) if l.starts_with("lane") => {
                        let lane = LANES.iter().position(|x| x.0 == l).unwrap_or(1);
                        Act::Lane {
                            lane,
                            t1: t + self.lane_visit * self.rng.range(0.4, 1.6),
                        }
                    }
                    (_, Act::Walk { to, .. }) => {
                        let t1 = t + self.travel(at, to);
                        Act::Walk {
                            from: at,
                            to,
                            t0: t,
                            t1,
                        }
                    }
                    _ => {
                        // not walking anywhere in this story: he's off to his next target from here
                        self.ps[i].act = Act::Walk {
                            from: at,
                            to: Target::Base,
                            t0: t,
                            t1: t,
                        };
                        let opts = self.options(&self.ps[i], at, t);
                        let to = self.choose(&opts);
                        Act::Walk {
                            from: at,
                            to,
                            t0: t,
                            t1: t + self.travel(at, to),
                        }
                    }
                },
            };
            let cs = self.ps[i].cs_at(t, &self.cs);
            let p = &mut self.ps[i];
            p.act = new;
            p.cs_seen = cs;
        }
    }

    /// The estimate at `t` (plays the stories on to `t` first).
    pub fn estimate(&mut self, t: f64) -> Estimate {
        self.advance(t);
        let t = self.t;
        let n = self.camps.len();
        let mut camps = Vec::with_capacity(n);
        for c in 0..n {
            let def = &self.camps[c];
            let mut p_up = 0.0;
            let mut down: Vec<(f64, f64)> = Vec::new();
            for p in &self.ps {
                let clearing = matches!(p.act, Act::Clear { camp, t0, .. } if camp == c && t0 <= t);
                if p.up_at[c] <= t && !clearing {
                    p_up += p.w;
                } else {
                    let at = if clearing {
                        match p.act {
                            Act::Clear { t1, .. } => t1 + self.respawn[c],
                            _ => p.up_at[c],
                        }
                    } else {
                        p.up_at[c]
                    };
                    down.push((at, p.w));
                }
            }
            let (up_at, spread) = if down.is_empty() {
                (None, None)
            } else {
                down.sort_by(|a, b| a.0.total_cmp(&b.0));
                let q = |f: f64| {
                    let tot: f64 = down.iter().map(|d| d.1).sum();
                    let mut acc = 0.0;
                    for (v, w) in &down {
                        acc += w;
                        if acc >= f * tot {
                            return *v;
                        }
                    }
                    down[down.len() - 1].0
                };
                (Some(q(0.5)), Some(q(0.9) - q(0.1)))
            };
            let known = p_up < 0.25 && spread.is_some_and(|s| s <= 25.0);
            let (text, conf) = if p_up >= 0.7 {
                ("up".to_string(), p_up)
            } else if known {
                let left = up_at.unwrap_or(t) - t;
                let tight = 1.0 - spread.unwrap_or(0.0) / 50.0;
                (clock(left), ((1.0 - p_up) * tight).clamp(0.0, 1.0))
            } else {
                (
                    "up?".to_string(),
                    (1.0 - (p_up - 0.5).abs() * 2.0).clamp(0.2, 0.6),
                )
            };
            camps.push(CampEstimate {
                id: def.id.clone(),
                kind: def.kind.clone(),
                side: def.side,
                his: def.side.is_none_or(|s| s == self.setup.team),
                x: def.x,
                y: def.y,
                p_up,
                up_at,
                spread,
                known,
                conf,
                text,
            });
        }

        let mut places: HashMap<String, (f64, f64, f64)> = HashMap::new();
        let mut next: HashMap<String, f64> = HashMap::new();
        let mut next_camp: HashMap<usize, f64> = HashMap::new();
        let mut camp_cs = 0.0;
        let mut lane_cs = 0.0;
        let mut cleared: HashMap<usize, f64> = HashMap::new();
        for i in 0..self.ps.len() {
            let p = &self.ps[i];
            let at = self.pos_of(p, t);
            let place = self.place(p, at);
            let e = places.entry(place).or_insert((0.0, 0.0, 0.0));
            e.0 += p.w;
            e.1 += p.w * at.0;
            e.2 += p.w * at.1;
            camp_cs += p.w * p.camp_cs;
            lane_cs += p.w * p.lane_cs;
            let k = p.clears as usize;
            *cleared.entry(k).or_default() += p.w;
            // his next camp (whatever he does first): the walk's camp, else the camps among his options
            // after what he's doing now
            match p.act {
                Act::Walk {
                    to: Target::Camp(c),
                    ..
                } => *next_camp.entry(c).or_default() += p.w,
                _ => {
                    let (from, end) = self.act_end(p);
                    let mut q = p.clone();
                    q.last = match p.act {
                        Act::Clear { camp, t1, .. } => {
                            q.up_at[camp] = t1 + self.respawn[camp];
                            Target::Camp(camp)
                        }
                        Act::Lane { lane, .. } => Target::Lane(lane),
                        Act::Walk { to, .. } => to,
                        _ => {
                            q.left_base = end;
                            Target::Base
                        }
                    };
                    let opts: Vec<(usize, f64)> = self
                        .options(&q, from, end)
                        .into_iter()
                        .filter_map(|(to, w)| match to {
                            Target::Camp(c) => Some((c, w)),
                            _ => None,
                        })
                        .collect();
                    let tot: f64 = opts.iter().map(|o| o.1).sum();
                    if tot > 0.0 {
                        for (c, w) in opts {
                            *next_camp.entry(c).or_default() += p.w * w / tot;
                        }
                    }
                }
            }
            match p.act {
                Act::Walk { to, .. } => *next.entry(self.label(to)).or_default() += p.w,
                _ => {
                    let (from, end) = self.act_end(p);
                    let mut q = p.clone();
                    if let Act::Clear { camp, t1, .. } = p.act {
                        q.last = Target::Camp(camp);
                        q.up_at[camp] = t1 + self.respawn[camp];
                    }
                    if let Act::Lane { lane, .. } = p.act {
                        q.last = Target::Lane(lane);
                    }
                    if matches!(p.act, Act::Base { .. } | Act::Dead { .. }) {
                        q.last = Target::Base;
                        q.left_base = end;
                    }
                    let opts = self.options(&q, from, end);
                    let tot: f64 = opts.iter().map(|o| o.1).sum();
                    for (to, w) in opts {
                        *next.entry(self.label(to)).or_default() += p.w * w / tot;
                    }
                }
            }
        }
        let mut places: Vec<(String, (f64, f64, f64))> = places.into_iter().collect();
        places.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0));
        let pos = places
            .first()
            .filter(|(_, v)| v.0 > 0.0)
            .map(|(_, v)| (v.1 / v.0, v.2 / v.0));
        let places = places
            .into_iter()
            .map(|(label, v)| Prob { label, p: v.0 })
            .collect();
        let mut next: Vec<Prob> = next
            .into_iter()
            .map(|(label, p)| Prob { label, p })
            .collect();
        next.sort_by(|a, b| b.p.total_cmp(&a.p));
        let tot: f64 = next_camp.values().sum();
        let mut next_camp: Vec<Prob> = next_camp
            .into_iter()
            .map(|(c, p)| Prob {
                label: self.camps[c].id.clone(),
                p: p / tot.max(1e-12),
            })
            .collect();
        next_camp.sort_by(|a, b| b.p.total_cmp(&a.p));
        let mut cleared: Vec<(usize, f64)> = cleared.into_iter().collect();
        cleared.sort_by_key(|c| c.0);
        // his route: camps he probably took in the last ROUTE_S, in the order he took them
        let mut route: Vec<(f64, Prob)> = (0..n)
            .filter_map(|c| {
                let (mut p, mut at) = (0.0, 0.0);
                for q in &self.ps {
                    let ct = q.cleared_at[c];
                    if !ct.is_nan() && ct > t - ROUTE_S {
                        p += q.w;
                        at += q.w * ct;
                    }
                }
                (p >= 0.3).then(|| {
                    (
                        at / p,
                        Prob {
                            label: self.camps[c].id.clone(),
                            p,
                        },
                    )
                })
            })
            .collect();
        route.sort_by(|a, b| a.0.total_cmp(&b.0));
        Estimate {
            next_camp,
            route: route.into_iter().map(|(_, p)| p).collect(),
            t,
            camps,
            places,
            next,
            pos,
            camp_cs,
            lane_cs,
            cleared: cleared
                .into_iter()
                .map(|(k, p)| Prob {
                    label: k.to_string(),
                    p,
                })
                .collect(),
            ess: self.ess() / self.ps.len() as f64,
        }
    }

    /// Where and when his current (non-walking) act ends.
    fn act_end(&self, p: &Particle) -> (P2, f64) {
        match p.act {
            Act::Clear { camp, t1, .. } => ((self.camps[camp].x, self.camps[camp].y), t1),
            Act::Lane { lane, t1 } => (LANES[lane].1, t1),
            Act::Base { t1, .. } | Act::Dead { t1 } => (self.fountain(), t1),
            Act::Walk { to, t1, .. } => (self.target_pos(to), t1),
        }
    }

    fn place(&self, p: &Particle, at: P2) -> String {
        match p.act {
            Act::Clear { camp, .. } => return self.camps[camp].id.clone(),
            Act::Dead { .. } => return "dead".into(),
            Act::Base { .. } => return "base".into(),
            Act::Lane { lane, .. } => return LANES[lane].0.into(),
            Act::Walk { .. } => {}
        }
        if let Some((c, d)) = self
            .camps
            .iter()
            .enumerate()
            .map(|(c, d)| (c, dist(at, (d.x, d.y))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            if d < 1000.0 {
                return self.camps[c].id.clone();
            }
        }
        region(at).unwrap_or("jungle").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracker(team: u16) -> Tracker {
        Tracker::new(Priors::for_patch("16.24"), Setup::new("Ekko", team))
    }

    /// Two trackers side by side: each takes its while.
    fn at_once<T: Send>(a: impl FnOnce() -> T + Send, b: impl FnOnce() -> T) -> (T, T) {
        std::thread::scope(|s| {
            let a = s.spawn(a);
            let b = b();
            (a.join().unwrap(), b)
        })
    }

    fn camp<'a>(e: &'a Estimate, id: &str) -> &'a CampEstimate {
        e.camps.iter().find(|c| c.id == id).unwrap()
    }

    fn at(tr: &Tracker, id: &str) -> (f64, f64) {
        let c = tr.camps().iter().find(|c| c.id == id).unwrap();
        (c.x, c.y)
    }

    fn p_of(list: &[Prob], label: &str) -> f64 {
        list.iter()
            .find(|p| p.label == label)
            .map(|p| p.p)
            .unwrap_or(0.0)
    }

    /// Ekko's first clear in one game (blue side), from the decoded replay: (camp, first hit, clear)
    const EKKO: [(&str, f64, f64); 6] = [
        ("b_blue", 57.1, 82.4),
        ("b_gromp", 80.6, 104.8),
        ("b_wolves", 106.7, 127.6),
        ("b_raptors", 131.8, 143.5),
        ("b_red", 145.2, 167.3),
        ("b_krugs", 167.6, 185.7),
    ];

    #[test]
    fn the_kept_rates_are_those_of_the_priors() {
        let tr = tracker(200);
        let all = (0..tr.camps.len())
            .map(|c| (Target::Camp(c), tr.rel[c].as_str()))
            .chain((0..LANES.len()).map(|l| (Target::Lane(l), LANES[l].0)))
            .chain([(Target::Base, "base")]);
        let all: Vec<_> = all.collect();
        for (from, a) in &all {
            for (to, b) in &all {
                let kept = tr.rates[tr.rate_index(*from)][tr.rate_index(*to)];
                assert_eq!(kept, tr.pri.move_rate(a, b), "{a} {b}");
            }
        }
    }

    #[test]
    fn before_the_first_spawn_every_camp_is_a_known_timer() {
        let mut tr = tracker(100);
        let e = tr.estimate(20.0);
        for c in &e.camps {
            assert_eq!(c.p_up, 0.0, "{}", c.id);
            assert!(c.known);
        }
        assert_eq!(camp(&e, "b_blue").text, "0:34");
        assert_eq!(camp(&e, "scuttle_top").text, clock(172.8 - 20.0));
    }

    #[test]
    fn with_no_sightings_his_side_clears_by_the_priors() {
        let mut tr = tracker(100);
        let e = tr.estimate(200.0);
        let his_down = e
            .camps
            .iter()
            .filter(|c| c.side == Some(100))
            .map(|c| 1.0 - c.p_up)
            .sum::<f64>();
        assert!(
            his_down > 3.0,
            "about a full clear of his 6 camps by 3:20 ({his_down:.2})"
        );
        // our camps go to our own jungler (the measured rate); he rarely invades this early
        let invading: f64 = e
            .places
            .iter()
            .filter(|p| p.label.starts_with("r_"))
            .map(|p| p.p)
            .sum();
        assert!(invading < 0.2, "in our jungle at 3:20: {invading:.2}");
        let total: f64 = e.next.iter().map(|p| p.p).sum();
        assert!(
            (total - 1.0).abs() < 1e-6,
            "next is a distribution ({total})"
        );
        let total: f64 = e.places.iter().map(|p| p.p).sum();
        assert!((total - 1.0).abs() < 1e-6);
    }

    #[test]
    fn seeing_him_at_each_camp_of_his_clear_times_their_respawns() {
        let mut tr = tracker(100);
        for (id, a, b) in EKKO {
            let (x, y) = at(&tr, id);
            let mut t = a + 1.0;
            while t < b {
                tr.observe(&Obs::Seen {
                    t,
                    x: x + 150.0,
                    y: y - 100.0,
                });
                t += 2.0;
            }
        }
        let e = tr.estimate(200.0);
        let pri = Priors::for_patch("16.24");
        for (id, _, clear) in EKKO {
            let c = camp(&e, id);
            assert!(c.p_up < 0.1, "{id} p_up {}", c.p_up);
            let truth = clear + pri.respawn(&c.kind);
            let up = c.up_at.unwrap();
            assert!(
                (up - truth).abs() < 20.0,
                "{id}: up at {up:.0}, truth {truth:.0}"
            );
        }
        assert!(e.camp_cs > 20.0, "6 camps = 24 CS ({})", e.camp_cs);
    }

    #[test]
    fn a_sighting_far_from_every_story_reanchors_him() {
        let mut tr = tracker(100);
        // in the enemy's (red) jungle at 1:10: no story has him there
        tr.observe(&Obs::Seen {
            t: 70.0,
            x: 11000.0,
            y: 8400.0,
        });
        let e = tr.estimate(70.5);
        let near = dist(e.pos.unwrap(), (11000.0, 8400.0));
        assert!(near < 1200.0, "best guess {near:.0} from the sighting");
    }

    #[test]
    fn the_scoreboard_cs_is_a_floor_on_what_he_cleared() {
        // 24 CS at 3:20: the stories with fewer than 5 camps done (and the 6th under way) are out
        let five_plus = |tab: bool| {
            let mut tr = tracker(100);
            if tab {
                tr.observe(&Obs::Scoreboard { t: 200.0, cs: 24 });
            }
            let e = tr.estimate(205.0);
            e.cleared
                .iter()
                .filter(|p| p.label.parse::<u32>().unwrap() >= 5)
                .map(|p| p.p)
                .sum::<f64>()
        };
        let (with, without) = at_once(|| five_plus(true), || five_plus(false));
        assert!(
            with > without + 0.2,
            "P(5+ camps) {with:.2} with Tab vs {without:.2}"
        );
        // a low CS while he's never been seen may be the client's stale copy: it shifts the belief
        // toward a short clear, without ruling a full clear out
        let cleared = |tab: bool| {
            let mut tr = tracker(100);
            if tab {
                tr.observe(&Obs::Scoreboard { t: 200.0, cs: 8 });
            }
            let e = tr.estimate(200.0);
            e.cleared
                .iter()
                .map(|p| p.label.parse::<f64>().unwrap() * p.p)
                .sum::<f64>()
        };
        let (with, without) = at_once(|| cleared(true), || cleared(false));
        assert!(
            with < without - 0.3,
            "camps cleared {with:.2} with Tab vs {without:.2}"
        );
    }

    #[test]
    fn allies_in_a_lane_without_him_on_the_minimap_make_a_gank_there_less_likely() {
        let base = |allies: bool| {
            let mut tr = tracker(100);
            let mut t = 186.0;
            while t < 260.0 {
                if allies {
                    tr.observe(&Obs::Unseen {
                        t,
                        allies: vec![(12400.0, 2300.0), (11800.0, 1500.0)],
                    });
                }
                t += 1.0;
            }
            let e = tr.estimate(260.0);
            p_of(&e.places, "lane_bot")
        };
        let (with, without) = at_once(|| base(true), || base(false));
        assert!(
            with < without * 0.7 + 1e-9,
            "bot lane {with:.3} with allies watching vs {without:.3}"
        );
    }

    #[test]
    fn an_ally_standing_at_his_camp_takes_it() {
        let mut tr = tracker(100);
        let at = at(&tr, "b_raptors");
        let before = camp(&tr.estimate(70.0), "b_raptors").p_up;
        let mut t = 70.0;
        while t < 85.0 {
            tr.observe(&Obs::Unseen {
                t,
                allies: vec![(at.0 + 200.0, at.1)],
            });
            t += 0.5;
        }
        let after = camp(&tr.estimate(85.0), "b_raptors").p_up;
        assert!(
            after < 0.4 && after < before - 0.3,
            "raptors up {before:.2} -> {after:.2}"
        );
    }

    #[test]
    fn the_replay_camp_cs_sets_how_many_camps_he_took_and_his_route() {
        let mut tr = tracker(100);
        // seen at his blue at 1:00, then at his red at 2:30 with 4 camps (16 monster CS) taken
        let blue = at(&tr, "b_blue");
        tr.observe(&Obs::Seen {
            t: 60.0,
            x: blue.0,
            y: blue.1,
        });
        let red = at(&tr, "b_red");
        tr.observe(&Obs::Seen {
            t: 150.0,
            x: red.0,
            y: red.1,
        });
        tr.observe(&Obs::JungleCs { t: 150.0, cs: 16 });
        let e = tr.estimate(150.0);
        // 4 done, or 4 and some monsters of the one he's on
        let four: f64 = e
            .cleared
            .iter()
            .filter(|p| p.label == "4" || p.label == "3")
            .map(|p| p.p)
            .sum();
        assert!(four > 0.9, "P(about 4 camps) {four:.2} {:?}", e.cleared);
        assert!(e.route.len() >= 3, "route {:?}", e.route);
        assert_eq!(e.route[0].label, "b_blue", "route {:?}", e.route);
    }

    #[test]
    fn cs_gained_in_sight_is_lane_in_a_lane_and_the_camp_at_a_camp() {
        let mut tr = tracker(100);
        let lane0 = tr.estimate(300.0).lane_cs;
        tr.observe(&Obs::VisibleCs {
            t: 300.0,
            gained: 6,
            x: 7400.0,
            y: 7400.0,
        });
        assert!((tr.estimate(300.0).lane_cs - lane0 - 6.0).abs() < 1e-9);
        let gromp = at(&tr, "b_gromp");
        tr.observe(&Obs::VisibleCs {
            t: 400.0,
            gained: 4,
            x: gromp.0 + 100.0,
            y: gromp.1,
        });
        let e = tr.estimate(401.0);
        let g = camp(&e, "b_gromp");
        assert!(g.p_up < 0.01 && g.known, "gromp {g:?}");
        assert!(
            (e.lane_cs - lane0 - 6.0).abs() < 1e-9,
            "a camp isn't lane CS"
        );
    }

    #[test]
    fn camps_seen_up_or_dead_are_so() {
        let mut tr = tracker(100);
        tr.observe(&Obs::Camp {
            t: 150.0,
            camp: "b_blue".into(),
            alive: true,
        });
        assert!(camp(&tr.estimate(150.0), "b_blue").p_up > 0.99);
        tr.observe(&Obs::Camp {
            t: 160.0,
            camp: "r_gromp".into(),
            alive: false,
        });
        let e = tr.estimate(160.0);
        assert!(camp(&e, "r_gromp").p_up < 0.01);
        assert!(!camp(&e, "r_gromp").his, "the other team's camp");
    }

    #[test]
    fn after_a_death_he_is_dead_then_starts_from_his_fountain() {
        let mut tr = tracker(200);
        tr.observe(&Obs::Died {
            t: 400.0,
            respawn: 420.0,
        });
        assert!(p_of(&tr.estimate(410.0).places, "dead") > 0.99);
        let e = tr.estimate(421.0);
        let pos = e.pos.unwrap();
        assert!(dist(pos, (14340.0, 14391.0)) < 1500.0, "{pos:?}");
    }

    #[test]
    fn the_same_seed_gives_the_same_estimates() {
        let run = || {
            let mut tr = tracker(100);
            tr.observe(&Obs::Seen {
                t: 90.0,
                x: 3300.0,
                y: 8000.0,
            });
            let e = tr.estimate(300.0);
            e.camps.iter().map(|c| c.p_up).collect::<Vec<_>>()
        };
        let (a, b) = at_once(run, run);
        assert_eq!(a, b);
    }

    #[test]
    fn regions() {
        assert_eq!(region((500.0, 500.0)), Some("base"));
        assert_eq!(region((1000.0, 9000.0)), Some("lane_top"));
        assert_eq!(region((9000.0, 1000.0)), Some("lane_bot"));
        assert_eq!(region((7000.0, 7400.0)), Some("lane_mid"));
        assert_eq!(region((3800.0, 6300.0)), None);
        assert_eq!(clock(100.4), "1:40");
    }
}
