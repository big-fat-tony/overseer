//! Enemy key-ability cooldowns as the player could know them (tools/vision/src/abilities.py:
//! skill orders, SkillKnowledge, KeyAbility) and the overlay's ability states
//! (tools/overlay/convert.py `ability_state`). The data is assets/abilities.json, a copy of tools/vision/src/abilities.json.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// abilities.json as built in; `AbilityData::load` reads a newer file.
const BUILT_IN: &str = include_str!("../assets/abilities.json");

#[derive(Clone, Debug, Deserialize)]
pub struct KeyAbilityData {
    pub key: String,
    #[serde(default)]
    pub name: String,
    pub cooldowns: Vec<f64>,
    pub range: f64,
    #[serde(default)]
    pub assume_learned_early: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkillOrder {
    pub start: Vec<String>,
    pub max: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AbilityData {
    pub key_abilities: HashMap<String, Vec<KeyAbilityData>>,
    #[serde(default)]
    pub skill_orders: HashMap<String, SkillOrder>,
    #[serde(default)]
    pub item_haste: HashMap<String, f64>,
    #[serde(default)]
    pub assume_key_learned_early: bool,
}

impl AbilityData {
    pub fn built_in() -> Self {
        serde_json::from_str(BUILT_IN).expect("abilities.json")
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Ok(serde_json::from_str(&text)?)
    }

    /// ['E','Q','W','Q',...] for levels 1..18 from {"start": [...], "max": [...]}.
    pub fn skill_sequence(order: &SkillOrder, levels: i64) -> Vec<String> {
        let mut ranks: BTreeMap<String, i64> = ["Q", "W", "E", "R"]
            .iter()
            .map(|k| (k.to_string(), 0))
            .collect();
        let mut seq = Vec::new();
        for lvl in 1..=levels {
            let s = if lvl <= 3 {
                order.start[(lvl - 1) as usize].clone()
            } else if [6, 11, 16].contains(&lvl) {
                "R".to_string()
            } else {
                let cap = (lvl + 1) / 2;
                order
                    .max
                    .iter()
                    .find(|k| ranks.get(*k).copied().unwrap_or(0) < cap.min(5))
                    .cloned()
                    .unwrap_or_else(|| order.max[0].clone())
            };
            *ranks.entry(s.clone()).or_insert(0) += 1;
            seq.push(s);
        }
        seq
    }

    /// The rank of `key` at `level` by the champion's usual skill order (None without one).
    pub fn rank_at_level(&self, champ: &str, key: &str, level: i64) -> Option<i64> {
        let order = self.skill_orders.get(champ)?;
        if level < 1 {
            return None;
        }
        let seq = Self::skill_sequence(order, 18);
        Some(
            seq.iter()
                .take(level as usize)
                .filter(|k| *k == key)
                .count() as i64,
        )
    }
}

/// Champion levels by game second (livecore.Levels implements it).
pub trait LevelSource {
    fn level(&self, champ: &str, t: f64) -> i64;
    /// real skill-ups (none live)
    fn real_rank(&self, _champ: &str, _key: &str, _t: f64) -> i64 {
        0
    }
    /// ability haste from items (none live)
    fn haste(&self, _champ: &str, _t: f64) -> f64 {
        0.0
    }
}

/// SkillKnowledge.at(t): what the player can prove about an enemy's skill points.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Know {
    pub level: i64,
    pub points: i64,
    pub points_used_known: i64,
    pub known_learned: Vec<String>,
    pub ruled_out: Vec<String>,
}

pub fn knowledge_at(
    levels: &dyn LevelSource,
    champ: &str,
    seen: &BTreeMap<String, Vec<f64>>,
    t: f64,
) -> Know {
    let lvl = levels.level(champ, t);
    let known: Vec<String> = seen
        .iter()
        .filter(|(_, ts)| ts.iter().any(|&c| c <= t))
        .map(|(k, _)| k.clone())
        .collect();
    let used = known.len() as i64;
    let ruled_out = if used >= lvl {
        ["E", "Q", "R", "W"]
            .iter()
            .filter(|k| !known.iter().any(|n| n == *k))
            .map(|k| k.to_string())
            .collect()
    } else {
        Vec::new()
    };
    Know {
        level: lvl,
        points: lvl,
        points_used_known: used,
        known_learned: known, // BTreeMap keys: already sorted
        ruled_out,
    }
}

/// KeyAbility.state(t): one key ability's cooldown state.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct KeyState {
    pub key: String,
    pub level: i64,
    pub rank_assumed: Option<i64>,
    pub rank_real: i64,
    pub rank_used: Option<i64>,
    pub haste: f64,
    pub last_cast_t: Option<f64>,
    pub knowledge: String,
    pub status: String,
    pub cd: Option<f64>,
    pub remaining: Option<f64>,
    /// the ability's range (Abilities.states adds it)
    pub range: f64,
}

pub fn key_state(
    data: &AbilityData,
    levels: &dyn LevelSource,
    champ: &str,
    ab: &KeyAbilityData,
    casts: &[f64],
    know: &Know,
    t: f64,
) -> KeyState {
    let lvl = levels.level(champ, t);
    let key = ab.key.as_str();
    let assumed = data.rank_at_level(champ, key, lvl);
    let real = levels.real_rank(champ, key, t);
    let haste = levels.haste(champ, t);
    let last = casts
        .iter()
        .copied()
        .filter(|&c| c <= t)
        .fold(None, |m: Option<f64>, c| Some(m.map_or(c, |m| m.max(c))));
    let mut rank = assumed;
    let seen = last.is_some();
    let early = ab
        .assume_learned_early
        .unwrap_or(data.assume_key_learned_early);
    let truthy = |r: Option<i64>| r.is_some_and(|r| r != 0);
    if early && !truthy(rank) && lvl >= if key == "R" { 6 } else { 1 } {
        rank = Some(1);
    }
    if seen && !truthy(rank) {
        rank = Some(real.max(1));
    }
    let knowledge = if know.known_learned.iter().any(|k| k == key) {
        rank = Some(rank.unwrap_or(0).max(1));
        "seen"
    } else if know.ruled_out.iter().any(|k| k == key) {
        rank = Some(0);
        "known_not_learned"
    } else if truthy(rank) && !truthy(assumed) {
        "assumed_early"
    } else {
        "usual_order"
    };
    let mut st = KeyState {
        key: key.to_string(),
        level: lvl,
        rank_assumed: assumed,
        rank_real: real,
        rank_used: rank,
        haste,
        last_cast_t: last,
        knowledge: knowledge.to_string(),
        status: String::new(),
        cd: None,
        remaining: None,
        range: ab.range,
    };
    let Some(r) = rank.filter(|&r| r != 0) else {
        st.status = if knowledge == "known_not_learned" {
            "known_not_learned"
        } else {
            "not_learned"
        }
        .into();
        return st;
    };
    let idx = ((r - 1).max(0) as usize).min(ab.cooldowns.len().saturating_sub(1));
    let cd = ab.cooldowns[idx] * 100.0 / (100.0 + haste);
    let rem = last.map(|l| (l + cd - t).max(0.0));
    st.cd = Some(py_round(cd, 2));
    st.remaining = rem.map(|r| py_round(r, 2));
    st.status = if rem.is_some_and(|r| r != 0.0) {
        "cooldown"
    } else {
        "up"
    }
    .into();
    st
}

/// One ability of a row, as the overlay format's states (convert.py `ability_state`), plus the
/// icon and `ready_at` live.py adds.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AbilityOut {
    pub key: String,
    pub tracked: bool,
    pub seen: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cd: Option<Option<f64>>,
    pub state: String,
    pub icon: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ready_at: Option<f64>,
}

pub fn ability_state(
    data: &AbilityData,
    st: Option<&KeyState>,
    key: &str,
    champ: &str,
    level: i64,
    know: Option<&Know>,
) -> AbilityOut {
    let out = |tracked, seen, cd, state: &str| AbilityOut {
        key: key.to_string(),
        tracked,
        seen,
        cd,
        state: state.to_string(),
        icon: String::new(),
        ready_at: None,
    };
    if let Some(st) = st {
        let kn = st.knowledge.as_str();
        let seen = kn == "seen";
        let state = match st.status.as_str() {
            "up" => {
                if seen {
                    "up"
                } else {
                    "assumed_up"
                }
            }
            "cooldown" => "cooldown",
            "assumed_up_actually_cd" => "assumed_up_actually_cd",
            s if s == "known_not_learned" || kn == "known_not_learned" => "known_not_learned",
            _ => "not_learned",
        };
        return out(true, seen, Some(st.cd), state);
    }
    let (learned, ruled) = know.map_or((false, false), |k| {
        (
            k.known_learned.iter().any(|x| x == key),
            k.ruled_out.iter().any(|x| x == key),
        )
    });
    if learned {
        return out(false, true, None, "not_tracked");
    }
    if ruled {
        return out(false, false, None, "known_not_learned");
    }
    let rank = data.rank_at_level(champ, key, level);
    out(
        false,
        false,
        None,
        if rank.is_some_and(|r| r != 0) {
            "not_tracked"
        } else {
            "not_learned"
        },
    )
}

/// Python's round(x, n) (the exact binary value, ties to even).
pub fn py_round(x: f64, n: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    format!("{x:.n$}").parse().unwrap_or(x)
}

/// Python's round(x) to an integer (ties to even).
pub fn py_round_int(x: f64) -> i64 {
    x.round_ties_even() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Typical;
    impl LevelSource for Typical {
        fn level(&self, _: &str, _: f64) -> i64 {
            2
        }
    }

    #[test]
    fn thresh_maxes_q_after_his_e_q_w_start() {
        let d = AbilityData::built_in();
        let seq = AbilityData::skill_sequence(&d.skill_orders["Thresh"], 18);
        assert_eq!(&seq[..6], &["E", "Q", "W", "Q", "Q", "R"]);
        assert_eq!(d.rank_at_level("Thresh", "Q", 5), Some(3));
        assert_eq!(d.rank_at_level("Lux", "Q", 5), None);
    }

    #[test]
    fn rounding_is_pythons() {
        assert_eq!(py_round(2.675, 2), 2.67); // binary value is below the tie
        assert_eq!(py_round_int(82.5), 82);
        assert_eq!(py_round_int(83.5), 84);
        assert_eq!(py_round(0.125, 2), 0.12);
    }

    #[test]
    fn a_seen_cast_puts_it_on_cooldown() {
        let d = AbilityData::built_in();
        let ab = &d.key_abilities["Thresh"][0];
        let mut seen = BTreeMap::new();
        seen.insert("Q".to_string(), vec![48.0]);
        let know = knowledge_at(&Typical, "Thresh", &seen, 50.0);
        let st = key_state(&d, &Typical, "Thresh", ab, &[48.0], &know, 50.0);
        assert_eq!((st.status.as_str(), st.remaining), ("cooldown", Some(17.0)));
        let a = ability_state(&d, Some(&st), "Q", "Thresh", 2, Some(&know));
        assert_eq!((a.state.as_str(), a.seen), ("cooldown", true));
    }
}
