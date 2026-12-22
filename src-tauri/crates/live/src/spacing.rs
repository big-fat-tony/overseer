//! Triangle state in the 2v2 lane, from the screen (overseer-training coach/spacing.py, the replay
//! detector, and coach/video_spacing.py, its video form). The WTL triangle: in a 2v2 lane he and
//! his support stand so that at most one enemy can hit him while both of them can hit his target
//! ("one ... can hit me, but we have two that can hit my target").
//!
//! Each analysed frame, from the named laners' ground positions (camera.rs) and ranges:
//! - an enemy *threatens* him when he is within its auto reach (range + hitbox) plus one step, or
//!   within the range of one of its key abilities that is up (abilities.rs);
//! - his support threatens an enemy the same way (auto + step, or a key ability that is up);
//! - `good`: at most one enemy threatens him and both he (auto + step) and his support reach his
//!   target; `one_v_two`: both enemies threaten him and his support reaches neither; `alone`: one
//!   does and his support reaches neither; `sup_away`: his support is over 1800 units away.
//!   A support off screen counts as out of reach (the screen is ~2900 units wide).
//!
//! Key abilities: abilities.rs's tracked ones (6 supports) where it has them; else the 39 supports'
//! threat spells (assets/support_threats.json, Data Dragon ranges and cooldowns), assumed up until a
//! cast is seen. A cast is seen as a drop in the champion's mana bar (bars.rs) that holds at the next
//! read: it puts the longest threat spell on cooldown (rank from game time, flip_switch.rank_at).
//! On the replay this found 58% of enemy supports' on-screen casts, half the drops being casts, and
//! took the video triangle from 61.6% to 71.1% agreement (74.6% with every on-screen cast known).
//!
//! Scored against the replay over his 24 games, the video form agrees with the replay on 70% of
//! engaged lane samples. Out: a warning flag once `one_v_two`, `alone` or `sup_away` has held for
//! `hold_s` (the replay detector's shortest moment, 0.7 s).

use std::collections::HashMap;

use serde_json::Value;

use super::abilities::KeyState;
use super::livecore::{Champ, Lane, HITBOX};

const SUPPORT_THREATS: &str = include_str!("../assets/support_threats.json");

/// a drop in the mana fraction this big, holding at the next read, is a cast
pub const MANA_DROP: f32 = 0.03;
/// reads further apart than this don't make a drop
pub const MANA_GAP_S: f64 = 0.5;

pub fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// A threat spell: slot, range (units), cooldown per rank (s).
#[derive(Clone, Debug, PartialEq)]
pub struct Threat {
    pub key: String,
    pub range: f64,
    pub cooldowns: Vec<f64>,
}

/// support_threats.json by normalised champion name.
pub fn threats() -> HashMap<String, Vec<Threat>> {
    let v: Value = serde_json::from_str(SUPPORT_THREATS).unwrap_or(Value::Null);
    let mut out = HashMap::new();
    if let Some(m) = v["threats"].as_object() {
        for (champ, rows) in m {
            let ts: Vec<Threat> = rows
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| {
                    Some(Threat {
                        key: r["key"].as_str()?.to_string(),
                        range: r["range"].as_f64()?,
                        cooldowns: r["cooldowns"]
                            .as_array()?
                            .iter()
                            .filter_map(Value::as_f64)
                            .collect(),
                    })
                })
                .filter(|t| t.range > 0.0 && t.range <= 1500.0 && !t.cooldowns.is_empty())
                .collect();
            out.insert(norm(champ), ts);
        }
    }
    out
}

/// Ability rank from game time (coach flip_switch.rank_at: basics max around level 9-13, ults at
/// 6/11/16).
pub fn rank_at(key: &str, t: f64) -> usize {
    let m = t / 60.0;
    if key == "R" {
        if m < 15.0 {
            1
        } else if m < 24.0 {
            2
        } else {
            3
        }
    } else {
        (1.0 + ((m - 2.0) / 3.0).floor()).clamp(1.0, 5.0) as usize
    }
}

/// drops read this share of cost / max mana at the median (coach/mana_split.py, all 25 games)
pub const MANA_SCALE: f64 = 0.91;

/// A champion's mana from Data Dragon: base, growth per level, and Q/W/E/R costs per rank.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManaCost {
    pub mp: f64,
    pub per_level: f64,
    pub costs: Vec<Vec<f64>>,
}

impl ManaCost {
    /// From a championFull.json entry; None unless the champion uses mana.
    pub fn from_ddragon(c: &Value) -> Option<Self> {
        if c["partype"].as_str() != Some("Mana") {
            return None;
        }
        let costs: Vec<Vec<f64>> = c["spells"]
            .as_array()?
            .iter()
            .map(|s| {
                s["cost"]
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_f64).collect())
                    .unwrap_or_default()
            })
            .collect();
        (costs.len() == 4).then(|| Self {
            mp: c["stats"]["mp"].as_f64().unwrap_or(0.0),
            per_level: c["stats"]["mpperlevel"].as_f64().unwrap_or(0.0),
            costs,
        })
    }

    /// Max mana at game second `t`, the level a support has then (mana_split.level_at; the
    /// replays carry no levels): 1 + 0.62 a minute.
    pub fn max_at(&self, t: f64) -> f64 {
        let lv = (1.0 + t / 60.0 * 0.62).floor().clamp(1.0, 18.0);
        self.mp + self.per_level * (lv - 1.0) * (0.7025 + 0.0175 * (lv - 1.0))
    }

    /// The slot whose cost / max mana is nearest a drop of `size` (a share of the bar) at `t`.
    pub fn slot_of(&self, t: f64, size: f32) -> Option<&'static str> {
        let mx = self.max_at(t);
        ["Q", "W", "E", "R"]
            .into_iter()
            .zip(&self.costs)
            .filter_map(|(k, c)| {
                let cost = *c.get(rank_at(k, t).min(c.len()).checked_sub(1)?)?;
                (cost > 0.0).then(|| (k, (MANA_SCALE * cost / mx - size as f64).abs()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k)
    }
}

/// Mana reads per champion, and the casts they show (game second, drop size).
#[derive(Default, Debug)]
pub struct ManaCasts {
    reads: HashMap<String, Vec<(f64, f32)>>,
    casts: HashMap<String, Vec<(f64, f32)>>,
}

impl ManaCasts {
    /// A champion's mana fraction read at game second `t`, in time order.
    pub fn see(&mut self, champ: &str, mp: f32, t: f64) {
        let r = self.reads.entry(champ.to_string()).or_default();
        r.push((t, mp));
        if r.len() > 3 {
            r.remove(0);
        }
        if let [(t0, m0), (t1, m1), (t2, m2)] = r[..] {
            if t1 - t0 <= MANA_GAP_S
                && t2 - t1 <= MANA_GAP_S
                && m1 - m0 <= -MANA_DROP
                && m2 - m0 <= -MANA_DROP
            {
                let c = self.casts.entry(champ.to_string()).or_default();
                if c.last().map(|x| x.0) != Some(t1) {
                    c.push((t1, m0 - m1.min(m2)));
                }
            }
        }
    }

    /// the last cast seen at or before `t`
    pub fn last(&self, champ: &str, t: f64) -> Option<f64> {
        self.last_where(champ, t, |_, _| true)
    }

    /// the last cast at or before `t` that `keep(t, size)` accepts
    pub fn last_where(&self, champ: &str, t: f64, keep: impl Fn(f64, f32) -> bool) -> Option<f64> {
        self.casts.get(champ).and_then(|c| {
            c.iter()
                .rev()
                .find(|&&(x, size)| x <= t && keep(x, size))
                .map(|x| x.0)
        })
    }
}

/// Key-ability reach per champion: abilities.rs's tracked states where it has the champion, else
/// the threat table with the longest spell down after a mana-drop cast (one whose size says it
/// was that spell, when the champion's mana costs are known).
pub struct Spells<'a> {
    pub ab: &'a [(String, Vec<KeyState>)],
    pub table: &'a HashMap<String, Vec<Threat>>,
    pub mana: &'a ManaCasts,
    pub costs: &'a HashMap<String, ManaCost>,
    pub t: f64,
}

impl Spells<'_> {
    pub fn reach(&self, name: &str) -> f64 {
        if self.ab.iter().any(|(c, _)| c == name) {
            return spell_reach(self.ab, name);
        }
        let Some(ts) = self.table.get(&norm(name)).filter(|ts| !ts.is_empty()) else {
            return 0.0;
        };
        let longest = ts
            .iter()
            .max_by(|a, b| a.range.total_cmp(&b.range))
            .expect("not empty");
        let cost = self.costs.get(name);
        let was_it = |t: f64, size: f32| {
            cost.and_then(|c| c.slot_of(t, size))
                .is_none_or(|k| k == longest.key)
        };
        let down = self.mana.last_where(name, self.t, was_it).is_some_and(|c| {
            let r = rank_at(&longest.key, c).min(longest.cooldowns.len());
            self.t - c < longest.cooldowns[r - 1]
        });
        ts.iter()
            .filter(|k| !(down && std::ptr::eq(*k, longest)))
            .map(|k| k.range + HITBOX)
            .fold(0.0, f64::max)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SpacingSettings {
    /// one step (units) added to auto reach: a laner can walk this far into reach in a moment
    pub step: f64,
    /// his support farther than this is away (walking back, roaming)
    pub sup_away: f64,
    /// a state is flagged once it held this long (game seconds)
    pub hold_s: f64,
    /// an unseen support stays where it was last seen (relative to him) this long
    pub sup_hold_s: f64,
    /// only in the lane phase (game seconds)
    pub from_s: f64,
    pub until_s: f64,
}

impl Default for SpacingSettings {
    fn default() -> Self {
        Self {
            step: 150.0,
            sup_away: 1800.0,
            hold_s: 0.7,
            sup_hold_s: 1.5,
            from_s: 90.0,
            until_s: 840.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Good,
    OneVTwo,
    Alone,
    SupAway,
    Neutral,
}

/// One frame's triangle: the state, the enemies that threaten him and his target.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub state: State,
    pub threats: Vec<String>,
    pub target: Option<String>,
}

fn dist(a: &Champ, b: &Champ) -> f64 {
    (a.ground[0] - b.ground[0]).hypot(a.ground[1] - b.ground[1])
}

/// The longest key-ability reach of `name` among its abilities that are up (0 without one).
fn spell_reach(ab: &[(String, Vec<KeyState>)], name: &str) -> f64 {
    ab.iter()
        .find(|(c, _)| c == name)
        .map(|(_, ks)| {
            ks.iter()
                .filter(|k| k.status == "up" && k.range > 0.0 && k.range <= 1500.0)
                .map(|k| k.range + HITBOX)
                .fold(0.0, f64::max)
        })
        .unwrap_or(0.0)
}

/// This frame's triangle, None when he is not engaged (no enemy laner threatens him and he can't
/// reach one with a step) or is not on screen.
pub fn read(
    dets: &[Champ],
    lane: &Lane,
    spells: &Spells,
    cfg: &SpacingSettings,
    held_sup: Option<&Champ>,
) -> Option<Read> {
    let by = |n: &str| dets.iter().find(|d| d.sure && d.name == n);
    let p = dets.iter().find(|d| d.name == lane.player)?;
    // his support where it is seen, else where it was last seen (relative to him) within the hold;
    // never seen lately: no call (on recordings the detector often misses an on-screen support, and
    // counting it out of reach made most "alone" flags wrong)
    let sup = lane.support.as_deref().and_then(by).or(held_sup)?;
    let sup = Some(sup);
    let theirs: Vec<&Champ> = [&lane.enemy_adc, &lane.enemy_sup]
        .into_iter()
        .filter_map(|n| n.as_deref().and_then(by))
        .collect();
    if theirs.is_empty() {
        return None;
    }
    let auto = |x: &Champ| x.range as f64 + HITBOX;
    let threat = |x: &Champ| (auto(x) + cfg.step).max(spells.reach(&x.name));
    let my_r = auto(p);
    let threats: Vec<&Champ> = theirs
        .iter()
        .copied()
        .filter(|e| dist(e, p) <= threat(e))
        .collect();
    let i_reach = theirs.iter().any(|e| dist(p, e) <= my_r + cfg.step);
    if threats.is_empty() && !i_reach {
        return None;
    }
    let names = |v: &[&Champ]| v.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
    let target = theirs
        .iter()
        .copied()
        .min_by(|a, b| (dist(p, a) - my_r).total_cmp(&(dist(p, b) - my_r)));
    let mk = |state| Read {
        state,
        threats: names(&threats),
        target: target.map(|t| t.name.clone()),
    };
    if let Some(s) = sup {
        if dist(s, p) > cfg.sup_away {
            return Some(mk(State::SupAway));
        }
    }
    let sup_reaches = |e: &Champ| sup.is_some_and(|s| dist(s, e) <= threat(s));
    let sup_any = theirs.iter().any(|e| sup_reaches(e));
    let t = target?;
    let ours = (dist(p, t) <= my_r + cfg.step) as u8 + sup_reaches(t) as u8;
    let state = if threats.len() <= 1 && ours == 2 {
        State::Good
    } else if threats.len() == 2 && !sup_any {
        State::OneVTwo
    } else if !threats.is_empty() && !sup_any {
        State::Alone
    } else {
        State::Neutral
    };
    Some(mk(state))
}

/// A laner on the minimap: lane name, position relative to him (map units = ground units, same
/// axes), attack range.
#[derive(Clone, Debug, PartialEq)]
pub struct MmPlace {
    pub name: String,
    pub rel: [f64; 2],
    pub range: i64,
}

/// Flags a bad triangle once it held `hold_s`.
pub struct Spacing {
    pub cfg: SpacingSettings,
    lane: Lane,
    /// the current state and the game second it started
    run: Option<(State, f64)>,
    table: HashMap<String, Vec<Threat>>,
    pub mana: ManaCasts,
    /// the laners' mana costs (Data Dragon), by champion name; empty: every drop is the threat spell
    pub costs: HashMap<String, ManaCost>,
    /// his support when last seen, its position relative to him, and the game second
    last_sup: Option<(Champ, [f64; 2], f64)>,
}

impl Spacing {
    /// None without a full 2v2 lane (both supports known).
    pub fn new(lane: &Lane) -> Option<Self> {
        Self::with(lane, SpacingSettings::default())
    }

    pub fn with(lane: &Lane, cfg: SpacingSettings) -> Option<Self> {
        lane.support.as_ref()?;
        lane.enemy_adc.as_ref()?;
        lane.enemy_sup.as_ref()?;
        Some(Self {
            cfg,
            lane: lane.clone(),
            run: None,
            table: threats(),
            mana: ManaCasts::default(),
            costs: HashMap::new(),
            last_sup: None,
        })
    }

    /// The warning for game second `t` (type, text), if a bad triangle has held long enough.
    /// Called once per analysed frame, in time order.
    pub fn flag(
        &mut self,
        t: f64,
        dets: &[Champ],
        ab: &[(String, Vec<KeyState>)],
        mm: &[MmPlace],
    ) -> Option<(&'static str, String)> {
        let mm_sup = self
            .lane
            .support
            .as_deref()
            .and_then(|n| mm.iter().find(|m| m.name == n))
            .map(|m| (m.rel, m.range));
        let c = self.cfg;
        let r = if t < c.from_s || t > c.until_s {
            None
        } else {
            let spells = Spells {
                ab,
                table: &self.table,
                mana: &self.mana,
                costs: &self.costs,
                t,
            };
            if std::env::var_os("SPACING_DEBUG").is_some() {
                let who: Vec<String> = dets
                    .iter()
                    .map(|d| {
                        format!(
                            "{}{}@{:.0},{:.0} r{} sp{:.0}",
                            d.name,
                            if d.sure { "" } else { "?" },
                            d.ground[0],
                            d.ground[1],
                            d.range,
                            spells.reach(&d.name)
                        )
                    })
                    .collect();
                let ab_s: Vec<String> = ab
                    .iter()
                    .flat_map(|(c, ks)| {
                        ks.iter()
                            .map(move |k| format!("{c}.{}={}", k.key, k.status))
                    })
                    .collect();
                eprintln!(
                    "SPACING {t:.2} [{}] ab[{}] mm_sup {:?}",
                    who.join("; "),
                    ab_s.join(" "),
                    mm_sup
                );
            }
            let me = dets.iter().find(|d| d.name == self.lane.player);
            let sup = self
                .lane
                .support
                .as_deref()
                .and_then(|n| dets.iter().find(|d| d.sure && d.name == n));
            let held = match (me, sup) {
                (Some(p), Some(s)) => {
                    let rel = [s.ground[0] - p.ground[0], s.ground[1] - p.ground[1]];
                    self.last_sup = Some((s.clone(), rel, t));
                    None
                }
                (Some(p), None) => self
                    .last_sup
                    .as_ref()
                    .filter(|(_, _, t0)| t - t0 <= c.sup_hold_s && t >= *t0)
                    .map(|(s, rel, _)| {
                        let mut s = s.clone();
                        s.ground = [p.ground[0] + rel[0], p.ground[1] + rel[1]];
                        s
                    })
                    // else where the minimap shows it (median ~50 units off on his recordings)
                    .or_else(|| {
                        let (rel, range) = mm_sup?;
                        Some(Champ {
                            id: -1,
                            team: crate::hb::Team::Ally,
                            bbox: [0.0; 4],
                            feet: (0.0, 0.0),
                            ground: [p.ground[0] + rel[0], p.ground[1] + rel[1]],
                            name: self.lane.support.clone()?,
                            sure: true,
                            range,
                            vel: None,
                        })
                    }),
                _ => None,
            };
            // enemy laners the detector missed, where the minimap shows them (it does only while they
            // are in his team's vision; the video version gained 51% -> 64% agreement from this)
            let mut all = dets.to_vec();
            if let Some(p) = me {
                for n in [&self.lane.enemy_adc, &self.lane.enemy_sup]
                    .into_iter()
                    .flatten()
                {
                    if dets.iter().any(|d| d.sure && &d.name == n) {
                        continue;
                    }
                    if let Some(m) = mm.iter().find(|m| &m.name == n) {
                        all.push(Champ {
                            id: -1,
                            team: crate::hb::Team::Enemy,
                            bbox: [0.0; 4],
                            feet: (0.0, 0.0),
                            ground: [p.ground[0] + m.rel[0], p.ground[1] + m.rel[1]],
                            name: n.clone(),
                            sure: true,
                            range: m.range,
                            vel: None,
                        });
                    }
                }
            }
            read(&all, &self.lane, &spells, &c, held.as_ref())
        };
        let Some(r) = r else {
            self.run = None;
            return None;
        };
        let since = match self.run {
            Some((s, t0)) if s == r.state && t >= t0 => t0,
            _ => t,
        };
        self.run = Some((r.state, since));
        if t - since < c.hold_s {
            return None;
        }
        let sup = self.lane.support.clone().unwrap_or_default();
        match r.state {
            State::OneVTwo => Some((
                "spacing_1v2",
                format!(
                    "1v2: {} both reach you, {sup} reaches neither",
                    r.threats.join(" + ")
                ),
            )),
            State::Alone => Some((
                "spacing_alone",
                format!(
                    "Alone: {} reaches you, {sup} can't reach them",
                    r.threats.join(" + ")
                ),
            )),
            State::SupAway if !r.threats.is_empty() => Some((
                "spacing_sup_away",
                format!("{} reaches you, {sup} is far away", r.threats.join(" + ")),
            )),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hb::Team;
    use serde_json::json;

    fn lane() -> Lane {
        crate::livecore::lane_of(
            &json!({"champion": "Ashe", "position": "BOTTOM", "gameStartS": 0.0,
            "allies": [{"champion": "Ashe", "position": "BOTTOM"}, {"champion": "Braum", "position": "UTILITY"}],
            "enemies": [{"champion": "Caitlyn", "position": "BOTTOM"}, {"champion": "Thresh", "position": "UTILITY"}]}),
        )
    }

    fn champ(name: &str, team: Team, x: f64, y: f64, range: i64) -> Champ {
        Champ {
            id: -1,
            team,
            bbox: [0.0; 4],
            feet: (0.0, 0.0),
            ground: [x, y],
            name: name.into(),
            sure: true,
            range,
            vel: None,
        }
    }

    fn cfg() -> SpacingSettings {
        SpacingSettings::default()
    }

    /// read with abilities.rs states `ab` only (no threat table, no mana)
    fn rd(d: &[Champ], ab: &[(String, Vec<KeyState>)]) -> Option<Read> {
        let (table, mana, costs) = (HashMap::new(), ManaCasts::default(), HashMap::new());
        let sp = Spells {
            ab,
            table: &table,
            mana: &mana,
            costs: &costs,
            t: 200.0,
        };
        read(d, &lane(), &sp, &cfg(), None)
    }

    #[test]
    fn the_threat_table_loads_and_mana_drops_put_the_longest_spell_down() {
        let table = threats();
        assert_eq!(table.len(), 39);
        let lux = &table["lux"];
        assert!(lux.iter().any(|t| t.key == "Q" && t.range == 1175.0));
        let costs = HashMap::new();
        let mut mana = ManaCasts::default();
        // a drop that springs back is no cast; one that holds is
        for (t, m) in [(100.0, 0.8), (100.2, 0.7), (100.4, 0.8)] {
            mana.see("Lux", m, t);
        }
        assert_eq!(mana.last("Lux", 101.0), None);
        for (t, m) in [(200.0, 0.8), (200.2, 0.7), (200.4, 0.7)] {
            mana.see("Lux", m, t);
        }
        assert_eq!(mana.last("Lux", 201.0), Some(200.2));
        let sp = |t| {
            Spells {
                ab: &[],
                table: &table,
                mana: &mana,
                costs: &costs,
                t,
            }
            .reach("Lux")
        };
        // Q (1175, Data Dragon) down for its 10 s cooldown: E (1100) is the reach
        assert_eq!(sp(150.0), 1175.0 + HITBOX);
        assert_eq!(sp(205.0), 1100.0 + HITBOX);
        assert_eq!(sp(211.0), 1175.0 + HITBOX);
        // a champion abilities.rs tracks uses its states, not the table
        let ab = vec![("Lux".to_string(), vec![])];
        let sp2 = Spells {
            ab: &ab,
            table: &table,
            mana: &mana,
            costs: &costs,
            t: 150.0,
        };
        assert_eq!(sp2.reach("Lux"), 0.0);
    }

    #[test]
    fn a_drops_size_says_which_spell_it_was() {
        // Data Dragon 16.24.1 Lux: 440 mana + 23.5 a level; Q 50, W 60-80, E 70-110
        let lux = ManaCost::from_ddragon(&serde_json::json!({
            "partype": "Mana", "stats": {"mp": 440.0, "mpperlevel": 23.5},
            "spells": [{"cost": [50, 50, 50, 50, 50]}, {"cost": [60, 65, 70, 75, 80]},
                       {"cost": [70, 80, 90, 100, 110]}, {"cost": [100, 100, 100]}]
        }))
        .unwrap();
        assert!(ManaCost::from_ddragon(&serde_json::json!({"partype": "Energy"})).is_none());
        // minute 2: level 2, 440 + 23.5 * 0.72 = 456.9 max; Q reads 0.91 * 50 / 456.9 = 0.0996
        assert!((lux.max_at(120.0) - 456.92).abs() < 0.01);
        assert_eq!(lux.slot_of(120.0, 0.10), Some("Q"));
        assert_eq!(lux.slot_of(120.0, 0.14), Some("E"));
        assert_eq!(lux.slot_of(120.0, 0.20), Some("R"));
        // a Lux E-sized drop leaves Q (the longest threat spell) up; a Q-sized one puts it down
        let table = threats();
        let costs = HashMap::from([("Lux".to_string(), lux)]);
        let mut mana = ManaCasts::default();
        for (t, m) in [(200.0, 0.8), (200.2, 0.66), (200.4, 0.66)] {
            mana.see("Lux", m, t);
        }
        let sp = |mana: &ManaCasts| {
            Spells {
                ab: &[],
                table: &table,
                mana,
                costs: &costs,
                t: 205.0,
            }
            .reach("Lux")
        };
        assert_eq!(sp(&mana), 1175.0 + HITBOX);
        for (t, m) in [(203.0, 0.66), (203.2, 0.56), (203.4, 0.56)] {
            mana.see("Lux", m, t);
        }
        assert_eq!(sp(&mana), 1100.0 + HITBOX);
    }

    #[test]
    fn good_one_threat_both_reach_the_target() {
        // Ashe at 0, Braum beside her; Caitlyn 700 away (reaches Ashe: 650+65+150), Thresh far
        let d = [
            champ("Ashe", Team::Me, 0.0, 0.0, 600),
            champ("Braum", Team::Ally, 300.0, 0.0, 125),
            champ("Caitlyn", Team::Enemy, 700.0, 0.0, 650),
            champ("Thresh", Team::Enemy, 0.0, 2000.0, 450),
        ];
        let r = rd(&d, &[]).unwrap();
        // Braum: 125+65+150 = 340 >= 400? no -> his support does not reach: alone
        assert_eq!(r.state, State::Alone);
        let mut d2 = d.clone();
        d2[1].ground = [450.0, 0.0];
        assert_eq!(rd(&d2, &[]).unwrap().state, State::Good);
    }

    #[test]
    fn one_v_two_and_spells_count_while_up() {
        let d = [
            champ("Ashe", Team::Me, 0.0, 0.0, 600),
            champ("Braum", Team::Ally, -900.0, 0.0, 125),
            champ("Caitlyn", Team::Enemy, 700.0, 0.0, 650),
            champ("Thresh", Team::Enemy, 900.0, 300.0, 450),
        ];
        // Thresh at ~949: auto 450+65+150 = 665, out of reach without a spell
        assert_eq!(rd(&d, &[]).unwrap().state, State::Alone);
        let q = KeyState {
            key: "Q".into(),
            status: "up".into(),
            range: 1100.0,
            ..Default::default()
        };
        let ab = vec![("Thresh".to_string(), vec![q.clone()])];
        let r = rd(&d, &ab).unwrap();
        assert_eq!(r.state, State::OneVTwo);
        assert_eq!(r.threats, vec!["Caitlyn", "Thresh"]);
        // the hook on cooldown: Thresh does not threaten
        let ab = vec![(
            "Thresh".to_string(),
            vec![KeyState {
                status: "cooldown".into(),
                ..q
            }],
        )];
        assert_eq!(rd(&d, &ab).unwrap().state, State::Alone);
    }

    #[test]
    fn support_far_or_off_screen() {
        let mut d = vec![
            champ("Ashe", Team::Me, 0.0, 0.0, 600),
            champ("Braum", Team::Ally, -2500.0, 0.0, 125),
            champ("Caitlyn", Team::Enemy, 700.0, 0.0, 650),
        ];
        assert_eq!(rd(&d, &[]).unwrap().state, State::SupAway);
        // not seen: no call
        d.remove(1);
        assert_eq!(rd(&d, &[]), None);
    }

    #[test]
    fn flag_only_after_the_state_held() {
        let mut sp = Spacing::new(&lane()).unwrap();
        let d = [
            champ("Ashe", Team::Me, 0.0, 0.0, 600),
            champ("Braum", Team::Ally, -500.0, 0.0, 125),
            champ("Caitlyn", Team::Enemy, 700.0, 0.0, 650),
        ];
        assert_eq!(sp.flag(200.0, &d, &[], &[]), None);
        assert_eq!(sp.flag(200.5, &d, &[], &[]), None);
        // Braum drops out of the detections: held where he was, relative to Ashe
        let (kind, text) = sp
            .flag(200.8, &[d[0].clone(), d[2].clone()], &[], &[])
            .unwrap();
        assert_eq!(kind, "spacing_alone");
        assert!(text.contains("Caitlyn") && text.contains("Braum"));
        // unseen past the hold: no call
        assert_eq!(
            sp.flag(202.5, &[d[0].clone(), d[2].clone()], &[], &[]),
            None
        );
        // the minimap puts Braum 2000 units behind: support away, once it held
        let ac = [d[0].clone(), d[2].clone()];
        let mm = [MmPlace {
            name: "Braum".into(),
            rel: [-2000.0, 0.0],
            range: 125,
        }];
        assert_eq!(sp.flag(203.0, &ac, &[], &mm), None);
        let (kind, _) = sp.flag(203.8, &ac, &[], &mm).unwrap();
        assert_eq!(kind, "spacing_sup_away");
        // out of the lane phase: nothing
        assert_eq!(sp.flag(900.0, &d, &[], &[]), None);
    }

    #[test]
    fn no_spacing_without_a_full_lane() {
        let solo = crate::livecore::lane_of(&json!({"champion": "Ashe", "position": "BOTTOM",
            "allies": [{"champion": "Ashe", "position": "BOTTOM"}], "enemies": []}));
        assert!(Spacing::new(&solo).is_none());
    }
}
