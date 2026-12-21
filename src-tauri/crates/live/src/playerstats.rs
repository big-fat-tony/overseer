//! The player's attack stats from the HUD and whether one auto kills a minion now (port of
//! tools/live/playerstats.py, hudstats.read_number and tools/own_attacks: own_attack.py, stats.py,
//! itemrec.py). Data: own_attacks' attack_model.json and Data Dragon files, and the JSON templates
//! tools/live/export_rust_assets.py writes.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::image::Image;
use super::minion_cv::{components, resize_f32, resize_u8, Interp};

/// 1440p HUD band the decoder cuts out at full resolution (x, y, w, h)
pub const HUD_BAND: (usize, usize, usize, usize) = (640, 1288, 992, 144);
/// the stats panel's AD cell (1440p)
pub const AD_CELL: (usize, usize, usize, usize) = (650, 1302, 710, 1324);
pub const BOOTS: [i64; 9] = [1001, 3006, 3009, 3020, 3047, 3111, 3117, 3158, 2422];

/// playerstats.py's constants.
#[derive(Clone, Debug)]
pub struct StatsSettings {
    pub wave_every_s: f64,
    pub first_wave_s: f64,
    pub travel_s: f64,
    pub default_as: f64,
    pub step_units: f64,
    pub item_min_score: f32,
    pub digit_min_score: f64,
}

impl Default for StatsSettings {
    fn default() -> Self {
        Self {
            wave_every_s: 30.0,
            first_wave_s: 30.0,
            travel_s: 35.0,
            default_as: 0.7,
            step_units: 200.0,
            item_min_score: 0.55,
            digit_min_score: 0.8,
        }
    }
}

/// Python's round(x, n) (correctly rounded, ties to even on the exact value).
pub fn round_to(x: f64, n: usize) -> f64 {
    format!("{x:.n$}").parse().unwrap_or(x)
}

/// Python's round(x) -> int.
pub fn round_int(x: f64) -> i64 {
    x.round_ties_even() as i64
}

#[derive(Clone, Debug, Deserialize)]
pub struct ChampModel {
    pub windup_fraction: f64,
    pub attack_range: f64,
    pub missile_speed: f64,
    #[serde(default)]
    pub q_bonus_as: Vec<f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct DdStats {
    attackdamage: f64,
    attackspeed: f64,
    attackspeedperlevel: f64,
}

/// Player stats as own_attacks computes them.
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub ad: f64,
    pub attack_speed: f64,
    pub crit: f64,
    pub items: Vec<i64>,
    pub source: &'static str,
    pub level: Option<u32>,
    pub panel_ad: Option<i64>,
}

/// own_attacks' data: attack model, item stats, champion base stats, HUD templates.
pub struct OwnAttacks {
    pub champions: HashMap<String, ChampModel>,
    max_hp: HashMap<String, (f64, f64)>,
    items: HashMap<i64, (f64, f64, f64)>,
    base: HashMap<String, DdStats>,
    icon_ids: Vec<i64>,
    icon_feats: Vec<Vec<f32>>,
    level_x: Vec<Vec<f32>>,
    level_y: Vec<i64>,
    digits: Vec<(String, Vec<f32>)>,
}

#[derive(Deserialize)]
struct ModelFile {
    champions: HashMap<String, ChampModel>,
    minions: MinionsFile,
}
#[derive(Deserialize)]
struct MinionsFile {
    max_hp: HashMap<String, (f64, f64)>,
}
#[derive(Deserialize)]
struct Feats {
    ids: Vec<i64>,
    #[serde(rename = "F")]
    f: Vec<Vec<f32>>,
}
#[derive(Deserialize)]
struct Knn {
    #[serde(rename = "X")]
    x: Vec<Vec<f32>>,
    y: Vec<i64>,
}
#[derive(Deserialize)]
struct Digits {
    labels: Vec<String>,
    masks: Vec<Vec<f32>>,
}

fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T> {
    let b = std::fs::read(p).with_context(|| format!("reading {}", p.display()))?;
    serde_json::from_slice(&b).with_context(|| format!("parsing {}", p.display()))
}

impl OwnAttacks {
    /// `tools`: the repo's tools folder (own_attacks/ under it); the digits are in the app's assets.
    pub fn load(tools: &Path) -> Result<Self> {
        let oa = tools.join("own_attacks");
        let m: ModelFile = read_json(&oa.join("attack_model.json"))?;
        let item_json: Value = read_json(&oa.join("ddragon").join("item.json"))?;
        let mut items = HashMap::new();
        if let Some(data) = item_json.get("data").and_then(|d| d.as_object()) {
            for (k, v) in data {
                let Ok(id) = k.parse::<i64>() else { continue };
                let st = &v["stats"];
                let g = |n: &str| st.get(n).and_then(|x| x.as_f64()).unwrap_or(0.0);
                items.insert(
                    id,
                    (
                        g("FlatPhysicalDamageMod"),
                        g("PercentAttackSpeedMod"),
                        g("FlatCritChanceMod"),
                    ),
                );
            }
        }
        let mut base = HashMap::new();
        for (f, k) in [("ashe.json", "Ashe"), ("mf.json", "MissFortune")] {
            let v: Value = read_json(&oa.join("ddragon").join(f))?;
            let st = v["data"]
                .as_object()
                .and_then(|d| d.values().next())
                .map(|c| c["stats"].clone())
                .unwrap_or_default();
            base.insert(k.to_string(), serde_json::from_value(st)?);
        }
        let feats: Feats = read_json(&oa.join("ddragon").join("icon_feats.json"))?;
        let lv: Knn = read_json(&oa.join("level_tpl.json"))?;
        let dg: Digits = read_json(
            &crate::engine::live_dir()
                .join("assets")
                .join("stat_digits.json"),
        )?;
        Ok(Self {
            champions: m.champions,
            max_hp: m.minions.max_hp,
            items,
            base,
            icon_ids: feats.ids,
            icon_feats: feats.f,
            level_x: lv.x,
            level_y: lv.y,
            digits: dg.labels.into_iter().zip(dg.masks).collect(),
        })
    }

    pub fn supported(&self, champ: &str) -> bool {
        self.base.contains_key(champ)
    }

    /// own_attack.minion_max_hp: base + inc every 90 s after the 0:30 wave, by the wave's spawn second.
    pub fn minion_max_hp(&self, kind: &str, spawn_t: f64) -> f64 {
        let (b, inc) = self.max_hp.get(kind).copied().unwrap_or((465.0, 35.0));
        b + inc * (((spawn_t - 30.0 + 2.0) / 90.0).floor().max(0.0))
    }

    /// stats.compute_stats with the default runes (+ Legend: Alacrity stacks guessed by game second).
    pub fn player_stats(&self, champ: &str, level: u32, items: &[i64], game_t: f64) -> Stats {
        let s = self.base.get(champ).cloned().unwrap_or_default();
        let (mut iad, mut ias, mut crit) = (0.0, 0.0, 0.0);
        for i in items {
            if let Some(&(a, b, c)) = self.items.get(i) {
                iad += a;
                ias += b;
                crit += c;
            }
        }
        let crit = f64::min(1.0, crit);
        let growth = |g: f64, l: f64| g * (l - 1.0) * (0.7025 + 0.0175 * (l - 1.0));
        let lv = level as f64;
        let base_ad = s.attackdamage + growth(3.0, lv);
        let ad = base_ad + iad + 5.4;
        let alacrity = champ == "MissFortune";
        let stacks = ((game_t - 120.0) / 48.0).clamp(0.0, 10.0);
        let bonus_as = growth(s.attackspeedperlevel / 100.0, lv)
            + ias
            + 0.10
            + if alacrity { 0.03 + 0.015 * stacks } else { 0.0 };
        let asp = f64::min(2.5, s.attackspeed * (1.0 + bonus_as));
        Stats {
            ad,
            attack_speed: asp,
            crit,
            items: items.to_vec(),
            source: "items",
            level: Some(level),
            panel_ad: None,
        }
    }

    /// own_attack.auto_damage (no Ashe Q).
    pub fn auto_damage(&self, champ: &str, st: &Stats, dist_units: f64) -> f64 {
        let mut mit = 1.0;
        if st.items.contains(&2523) {
            mit *= 1.0 + 0.10 * f64::min(1.0, dist_units / 500.0);
        }
        if champ == "Ashe" {
            return st.ad * (1.0 + st.crit) * mit;
        }
        st.ad * mit
    }

    /// own_attack.can_kill_now.
    #[allow(clippy::too_many_arguments)]
    pub fn can_kill_now(
        &self,
        champ: &str,
        t_now: f64,
        target_hp: f64,
        dist_units: f64,
        st: &Stats,
        incoming: &[(f64, f64)],
        attack_range: Option<f64>,
    ) -> KillCheck {
        let c = &self.champions[champ];
        let rng = attack_range.unwrap_or(c.attack_range);
        let land = t_now
            + c.windup_fraction / st.attack_speed
            + (dist_units - 48.0).max(0.0) / c.missile_speed;
        let mut hp = target_hp;
        let mut dies_before = None;
        let mut inc = incoming.to_vec();
        inc.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for (t, d) in inc {
            if t >= land {
                break;
            }
            hp -= d;
            if hp <= 0.0 {
                dies_before = Some(t);
                break;
            }
        }
        let dmg = self.auto_damage(champ, st, dist_units);
        let kill =
            dies_before.is_none() && hp > 0.0 && dmg >= hp && dist_units <= rng + 65.0 + 48.0;
        KillCheck {
            kill,
            land_t: land,
            hp_at_land: hp,
            damage: dmg,
            dies_before,
            hp: target_hp,
        }
    }

    /// itemrec.items on a 2560x1440 frame (only the HUD band need be filled): the six slots.
    pub fn items(&self, img: &Image, min_score: f32) -> Vec<Option<i64>> {
        (0..6)
            .map(|i| {
                let (r, c) = (i / 3, i % 3);
                let x = (1470.0 + 53.3 * c as f64).round_ties_even() as i64;
                let y = (1293.0 + 51.5 * r as f64).round_ties_even() as i64;
                let s = img.crop(x, y, x + 44, y + 44);
                let n = s.data.len() as f64;
                let mean = s.data.iter().map(|&v| v as f64).sum::<f64>() / n;
                let var = s
                    .data
                    .iter()
                    .map(|&v| (v as f64 - mean).powi(2))
                    .sum::<f64>()
                    / n;
                if mean < 25.0 || var.sqrt() < 12.0 {
                    return None;
                }
                let v = icon_feat(&s);
                let (mut bj, mut bs) = (0usize, f32::MIN);
                for (j, f) in self.icon_feats.iter().enumerate() {
                    let sc: f32 = f.iter().zip(&v).map(|(a, b)| a * b).sum();
                    if sc > bs {
                        bs = sc;
                        bj = j;
                    }
                }
                (bs >= min_score).then(|| self.icon_ids[bj])
            })
            .collect()
    }

    /// itemrec.level: nearest neighbour on the badge digits.
    pub fn level(&self, img: &Image) -> Option<i64> {
        let c = img.crop(900, 1393, 932, 1427);
        if c.w != 32 || c.h != 34 || self.level_x.is_empty() {
            return None;
        }
        let g: Vec<f32> = c
            .data
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| {
                if p[0].min(p[1]).min(p[2]) > 170 {
                    1.0
                } else {
                    0.0
                }
            })
            .collect();
        let f = resize_f32(&g, 32, 34, 16, 17, Interp::Area);
        let mut best = (f32::MAX, 0usize);
        for (i, x) in self.level_x.iter().enumerate() {
            let d: f32 = x.iter().zip(&f).map(|(a, b)| (a - b) * (a - b)).sum();
            if d < best.0 {
                best = (d, i);
            }
        }
        Some(self.level_y[best.1])
    }

    /// hudstats.read_number: the integer in a stat cell (1440p), or None when a glyph isn't sure.
    pub fn read_number(&self, cell: &Image, s: f64, min_score: f64) -> Option<i64> {
        if self.digits.is_empty() || cell.is_empty() {
            return None;
        }
        let mut m = Image::new(cell.w, cell.h, 1);
        for (i, p) in cell.data.as_chunks::<3>().0.iter().enumerate() {
            m.data[i] = (p[0].max(p[1]).max(p[2]) > 150) as u8;
        }
        let cc = components(&m);
        let mut comps: Vec<[i64; 5]> = (1..cc.n)
            .map(|i| cc.stats[i])
            .filter(|st| st[3] as f64 >= 11.0 * s && st[4] as f64 >= 20.0 * s * s)
            .collect();
        comps.sort_by_key(|c| c[0]);
        if comps.is_empty() || comps.len() > 4 {
            return None;
        }
        let mut out = String::new();
        for c in comps {
            let g = cc.fg_box(c[0] as usize, c[1] as usize, c[2] as usize, c[3] as usize);
            let g = resize_f32(&g, c[2] as usize, c[3] as usize, 12, 18, Interp::Area);
            let mut best: Option<(f64, &str)> = None;
            for (lab, t) in &self.digits {
                let mad: f64 = g
                    .iter()
                    .zip(t)
                    .map(|(a, b)| (a - b).abs() as f64)
                    .sum::<f64>()
                    / g.len() as f64;
                let sc = 1.0 - mad;
                if best.is_none_or(|b| (sc, lab.as_str()) > b) {
                    best = Some((sc, lab));
                }
            }
            let (sc, ch) = best?;
            if sc < min_score {
                return None;
            }
            out.push_str(ch);
        }
        out.parse().ok()
    }
}

/// itemrec._icon_feat on a 44x44 slot.
fn icon_feat(im: &Image) -> Vec<f32> {
    let big = resize_u8(im, 64, 64, Interp::Area, None);
    let m = (64 * 6 / 44) as i64;
    let inner = big.crop(m, m, 64 - m, 64 - m);
    let c = resize_u8(&inner, 24, 24, Interp::Area, None);
    let v: Vec<f32> = c.data.iter().map(|&x| x as f32).collect();
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    let v: Vec<f32> = v.iter().map(|x| x - mean).collect();
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter().map(|x| x / (norm + 1e-6)).collect()
}

/// own_attack.can_kill_now's answer (+ the minion's HP now).
#[derive(Clone, Debug, PartialEq)]
pub struct KillCheck {
    pub kill: bool,
    pub land_t: f64,
    pub hp_at_land: f64,
    pub damage: f64,
    pub dies_before: Option<f64>,
    pub hp: f64,
}

/// The spawn time of the wave a minion first seen at this game second most likely belongs to.
pub fn spawn_estimate(first_seen_game_t: f64, set: &StatsSettings) -> f64 {
    let k = ((first_seen_game_t - set.travel_s - set.first_wave_s) / set.wave_every_s)
        .floor()
        .max(0.0);
    set.first_wave_s + set.wave_every_s * k
}

/// playerstats.minion_max_hp (unknown types count as melee).
pub fn minion_max_hp(
    oa: &OwnAttacks,
    kind: Option<&str>,
    first_seen_game_t: f64,
    set: &StatsSettings,
) -> f64 {
    let k = kind
        .filter(|k| matches!(*k, "melee" | "caster" | "siege"))
        .unwrap_or("melee");
    oa.minion_max_hp(k, spawn_estimate(first_seen_game_t, set))
}

/// playerstats.can_kill: one auto started at t kills this minion (HP = fill x max HP).
#[allow(clippy::too_many_arguments)]
pub fn can_kill(
    oa: &OwnAttacks,
    champ: &str,
    t: f64,
    fill: f64,
    kind: Option<&str>,
    first_seen_game_t: f64,
    dist_units: f64,
    st: &Stats,
    incoming: &[(f64, f64)],
    attack_range: Option<f64>,
    set: &StatsSettings,
) -> KillCheck {
    let hp = fill * minion_max_hp(oa, kind, first_seen_game_t, set);
    let c = if oa.champions.contains_key(champ) {
        champ
    } else {
        "Ashe"
    };
    let rng = attack_range.unwrap_or(oa.champions[c].attack_range) + set.step_units;
    let mut r = oa.can_kill_now(c, t, hp, dist_units, st, incoming, Some(rng));
    r.hp = hp;
    r
}

/// Level and items read from the HUD now and then, settled by votes; stats from them.
pub struct PlayerStats {
    pub champ: String,
    supported: bool,
    levels: VecDeque<u32>,
    pub level: Option<u32>,
    item_reads: VecDeque<Vec<i64>>,
    pub items: Option<Vec<i64>>,
    boots: Option<i64>,
    pub panel_ad: Option<i64>,
    pub set: StatsSettings,
}

impl PlayerStats {
    pub fn new(champ: &str, oa: &OwnAttacks, set: StatsSettings) -> Self {
        Self {
            champ: champ.to_string(),
            supported: oa.supported(champ),
            levels: VecDeque::new(),
            level: None,
            item_reads: VecDeque::new(),
            items: None,
            boots: None,
            panel_ad: None,
            set,
        }
    }

    /// A 2560x1440 frame with the HUD band filled.
    pub fn feed_hud(&mut self, oa: &OwnAttacks, hud: &Image) {
        if let Some(lv) = oa.level(hud).filter(|&l| l > 0) {
            self.feed_level(lv as u32);
        }
        let it: Vec<i64> = oa
            .items(hud, self.set.item_min_score)
            .into_iter()
            .flatten()
            .collect();
        self.feed_items(it);
    }

    pub fn feed_level(&mut self, lv: u32) {
        if self.levels.len() == 3 {
            self.levels.pop_front();
        }
        self.levels.push_back(lv);
        let mut counts: Vec<(u32, usize)> = Vec::new();
        for &l in &self.levels {
            match counts.iter_mut().find(|e| e.0 == l) {
                Some(e) => e.1 += 1,
                None => counts.push((l, 1)),
            }
        }
        let (top, n) = counts
            .iter()
            .fold((0, 0), |b, &e| if e.1 > b.1 { e } else { b });
        match self.level {
            None => self.level = Some(top),
            Some(cur) if (top > cur && n >= 2) || (top < cur && n >= 3) => self.level = Some(top),
            _ => {}
        }
    }

    pub fn feed_items(&mut self, mut items: Vec<i64>) {
        if let Some(&b) = items.iter().find(|i| BOOTS.contains(i)) {
            self.boots = Some(b);
        } else if let Some(b) = self.boots {
            items.push(b);
        }
        items.sort();
        if self.item_reads.len() == 2 {
            self.item_reads.pop_front();
        }
        self.item_reads.push_back(items.clone());
        if self.items.is_none()
            || (self.item_reads.len() == 2 && self.item_reads[0] == self.item_reads[1])
        {
            self.items = Some(items);
        }
    }

    pub fn feed_panel(&mut self, ad: Option<i64>) {
        if let Some(a) = ad.filter(|a| (20..=600).contains(a)) {
            self.panel_ad = Some(a);
        }
    }

    pub fn current(&self, oa: &OwnAttacks, game_t: f64) -> Option<Stats> {
        let level = self.level.filter(|_| self.supported);
        let mut s = if let Some(level) = level {
            oa.player_stats(
                &self.champ,
                level,
                self.items.as_deref().unwrap_or(&[]),
                game_t,
            )
        } else {
            let p = self.panel_ad?;
            Stats {
                ad: p as f64,
                attack_speed: self.set.default_as,
                crit: 0.0,
                items: self.items.clone().unwrap_or_default(),
                source: "panel",
                level: None,
                panel_ad: None,
            }
        };
        s.level = self.level;
        s.panel_ad = self.panel_ad;
        Some(s)
    }
}

/// The Player stats layer's line (`player` in the overlay frame).
pub fn stats_readout(s: Option<&Stats>) -> Option<Value> {
    let s = s?;
    let mut m = Map::new();
    m.insert("ad".into(), json!(round_to(s.ad, 1)));
    m.insert("as".into(), json!(round_to(s.attack_speed, 3)));
    m.insert("crit".into(), json!(round_to(s.crit, 2)));
    m.insert("level".into(), json!(s.level));
    m.insert("source".into(), json!(s.source));
    if let Some(p) = s.panel_ad.filter(|&p| p != 0) {
        m.insert("panel_ad".into(), json!(p));
    }
    Some(Value::Object(m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tools() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("tools")
    }

    #[test]
    fn python_rounding() {
        assert_eq!(round_int(4.5), 4);
        assert_eq!(round_int(1.5), 2);
        assert_eq!(round_to(0.125, 2), 0.12);
        assert_eq!(round_to(78.25, 1), 78.2);
    }

    #[test]
    fn levels_only_go_up_on_two_reads() {
        let Ok(oa) = OwnAttacks::load(&tools()) else {
            return;
        };
        let mut p = PlayerStats::new("Ashe", &oa, StatsSettings::default());
        p.feed_level(3);
        assert_eq!(p.level, Some(3));
        p.feed_level(4);
        assert_eq!(p.level, Some(3));
        p.feed_level(4);
        assert_eq!(p.level, Some(4));
        p.feed_level(2);
        assert_eq!(p.level, Some(4));
    }

    #[test]
    fn ashe_level_one_and_minion_hp_match_own_attacks() {
        let Ok(oa) = OwnAttacks::load(&tools()) else {
            return;
        };
        // python: stats.compute_stats('Ashe', 1, [], ...) -> ad 59 + 5.4
        let s = oa.player_stats("Ashe", 1, &[], 60.0);
        assert!((s.ad - 64.4).abs() < 1e-9);
        assert_eq!(oa.minion_max_hp("melee", 30.0), 465.0);
        assert_eq!(oa.minion_max_hp("caster", 30.0 + 90.0), 293.0);
        let set = StatsSettings::default();
        assert_eq!(spawn_estimate(100.0, &set), 60.0);
        assert_eq!(spawn_estimate(130.0, &set), 90.0);
        let st = Stats { ad: 300.0, ..s };
        let k = can_kill(
            &oa,
            "Ashe",
            0.0,
            0.5,
            Some("caster"),
            100.0,
            300.0,
            &st,
            &[],
            None,
            &set,
        );
        assert!(k.kill);
        let far = can_kill(
            &oa,
            "Ashe",
            0.0,
            0.5,
            Some("caster"),
            100.0,
            1000.0,
            &st,
            &[],
            None,
            &set,
        );
        assert!(!far.kill);
    }
}
