//! Picks from the role's champion pool by what the draft shows so far.
//!
//! Each champion in the pool can have weights for a few draft conditions, plus scores against
//! named enemies (lane matchups) and with named supports (synergy). The champion with the highest
//! score is picked, and the pool's order breaks ties.

use crate::application::features::auto_pick_ban::ban_pick_request::BanPickRequest;
use crate::application::features::auto_pick_ban::champion_preferences::ChampionPreferences;
use crate::domain::champ_select::decision::{choose, no_decision, Decision};
use crate::domain::ports::{ChampionResolverPort, ChampionTraitsPort, PickingStrategy};
use log::{info, warn};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::RwLock;

/// What the draft shows so far, as counts.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct DraftSignals {
    /// 1 when our support (locked or hovered) has lockdown to follow up on.
    pub ally_cc_support: f64,
    /// Teammates (locked or hovered) who stand in front.
    pub ally_frontline: f64,
    /// Enemies locked in who get onto the backline.
    pub enemy_dive: f64,
    /// Enemy tanks locked in.
    pub enemy_tanks: f64,
    /// 1 while no enemy marksman is locked in: we'd be picking blind.
    pub blind: f64,
    /// Whether our support engages (true) or pokes and sustains (false); None while unknown.
    pub ally_engage: Option<bool>,
    /// The same for the enemy support.
    pub enemy_engage: Option<bool>,
}

/// The kinds of 2v2 lane, as "ours-theirs": what each support does.
pub const LANES: [&str; 4] = [
    "ranged-ranged",
    "ranged-melee",
    "melee-melee",
    "melee-ranged",
];

impl DraftSignals {
    /// The lane types still possible: one when both supports are known, two when one is,
    /// none when neither is.
    pub fn lanes(&self) -> Vec<String> {
        if self.ally_engage.is_none() && self.enemy_engage.is_none() {
            return Vec::new();
        }
        let sides = |e: Option<bool>| match e {
            Some(true) => vec!["melee"],
            Some(false) => vec!["ranged"],
            None => vec!["ranged", "melee"],
        };
        let mut out = Vec::new();
        for ours in sides(self.ally_engage) {
            for theirs in sides(self.enemy_engage) {
                out.push(format!("{ours}-{theirs}"));
            }
        }
        out
    }
}

/// How much each condition counts for or against one champion. Positive: wants more of it.
#[derive(Debug, Default, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Weights {
    pub ally_cc_support: f64,
    pub ally_frontline: f64,
    pub enemy_dive: f64,
    pub enemy_tanks: f64,
    pub blind: f64,
    /// Enemy champion name -> score when they're locked in (lane matchups).
    pub vs: HashMap<String, f64>,
    /// Our support's champion name -> score when they're locked or hovered (synergy).
    pub with_support: HashMap<String, f64>,
    /// Lane type ("ranged-melee": our ranged support vs their engage support) -> score.
    /// While one support is unknown, the possible lane types' scores are averaged.
    pub lane: HashMap<String, f64>,
}

impl Weights {
    pub fn score(&self, s: &DraftSignals) -> f64 {
        self.ally_cc_support * s.ally_cc_support
            + self.ally_frontline * s.ally_frontline
            + self.enemy_dive * s.enemy_dive
            + self.enemy_tanks * s.enemy_tanks
            + self.blind * s.blind
            + self.lane_score(s)
    }

    fn lane_score(&self, s: &DraftSignals) -> f64 {
        let lanes = s.lanes();
        if lanes.is_empty() {
            return 0.0;
        }
        let sum: f64 = lanes.iter().filter_map(|l| self.lane.get(l)).sum();
        sum / lanes.len() as f64
    }
}

/// `Weights` with the named champions turned into ids.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Scoring {
    pub weights: Weights,
    pub vs: HashMap<i32, f64>,
    pub with_support: HashMap<i32, f64>,
}

impl Scoring {
    /// The weights times the draft signals, plus the matchups and the support synergy.
    pub fn score(&self, s: &DraftSignals, enemies: &[i32], support: Option<i32>) -> f64 {
        let vs: f64 = enemies.iter().filter_map(|e| self.vs.get(e)).sum();
        let with = support
            .and_then(|id| self.with_support.get(&id))
            .copied()
            .unwrap_or(0.0);
        self.weights.score(s) + vs + with
    }
}

/// role -> champion name -> weights, as settings give them.
pub type ConditionNames = HashMap<String, HashMap<String, Weights>>;

/// Lane type scores, in `LANES` order: ranged-ranged, ranged-melee, melee-melee, melee-ranged.
fn lanes(values: [f64; 4]) -> HashMap<String, f64> {
    LANES
        .iter()
        .zip(values)
        .filter(|(_, v)| *v != 0.0)
        .map(|(l, v)| (l.to_string(), v))
        .collect()
}

fn scores(tiers: &[(f64, &[&str])]) -> HashMap<String, f64> {
    tiers
        .iter()
        .flat_map(|(score, names)| names.iter().map(move |n| (n.to_string(), *score)))
        .collect()
}

/// Used until the settings name conditions of their own. Matchups and synergy are from Bot
/// Lane Academy's Miss Fortune lane tier list and Yunara support tier list.
pub fn default_conditions() -> ConditionNames {
    let mf = Weights {
        // Wants a CC support and frontline to ult behind; hates dive and tanks.
        ally_cc_support: 2.0,
        ally_frontline: 1.0,
        enemy_dive: -2.0,
        enemy_tanks: -1.0,
        // A short trader: best where the lane is poke and short trades (a ranged support,
        // above all into an engage support). Behind an engage support her CC weight counts.
        lane: lanes([1.0, 2.0, 0.0, 0.0]),
        // A counter-pick: hard into ult cancellers and all-ins, easy into short range.
        vs: scores(&[
            (
                -3.0,
                &[
                    "Ashe",
                    "Draven",
                    "Kalista",
                    "Tristana",
                    "Yasuo",
                    "Seraphine",
                ],
            ),
            (
                -1.0,
                &["Corki", "Zeri", "Sivir", "Samira", "Kog'Maw", "Varus"],
            ),
            (
                1.0,
                &[
                    "Caitlyn", "Aphelios", "Lucian", "Yunara", "Jinx", "Kai'Sa", "Jhin", "Senna",
                ],
            ),
            (2.0, &["Ezreal", "Xayah", "Vayne", "Smolder", "Twitch"]),
        ]),
        ..Default::default()
    };
    let ashe = Weights {
        // Safe blind pick; best with an enchanter and a frontline.
        ally_cc_support: 1.0,
        ally_frontline: 0.5,
        blind: 1.0,
        // Wins extended trades and all-ins: best behind an engage support.
        lane: lanes([0.0, -1.0, 1.0, 1.0]),
        with_support: scores(&[(1.0, &["Lulu", "Milio"])]),
        ..Default::default()
    };
    let yunara = Weights {
        // On-hit with long trades: the pick into tanks. Lives or dies by her support.
        enemy_tanks: 2.0,
        // Long fights with Q stacks: wants engage lanes, not poke lanes.
        lane: lanes([-1.0, -1.0, 2.0, 1.0]),
        with_support: scores(&[
            (2.0, &["Braum", "Lulu"]),
            (
                1.0,
                &[
                    "Blitzcrank",
                    "Nautilus",
                    "Rell",
                    "Renata Glasc",
                    "Nami",
                    "Zilean",
                    "Rakan",
                    "Leona",
                    "Milio",
                    "Pyke",
                ],
            ),
            (
                -1.0,
                &["Alistar", "Morgana", "Neeko", "Poppy", "Yuumi", "Pantheon"],
            ),
            (
                -2.0,
                &[
                    "Bard",
                    "Lux",
                    "Swain",
                    "Tahm Kench",
                    "Vel'Koz",
                    "Zyra",
                    "Brand",
                    "Xerath",
                    "Senna",
                ],
            ),
        ]),
        ..Default::default()
    };
    let bottom = HashMap::from([
        ("Miss Fortune".to_string(), mf),
        ("Ashe".to_string(), ashe),
        ("Yunara".to_string(), yunara),
    ]);
    HashMap::from([("bottom".to_string(), bottom)])
}

/// Conditions per role and champion id.
pub struct PickConditions {
    data: RwLock<Resolved>,
    /// Pick in list order, as if no champion had conditions.
    ignored: AtomicBool,
}

#[derive(Default)]
struct Resolved {
    by_role: HashMap<String, HashMap<i32, Scoring>>,
    /// The settings named conditions: the defaults no longer apply.
    from_settings: bool,
}

impl PickConditions {
    pub fn new() -> Self {
        Self {
            data: RwLock::new(Resolved::default()),
            ignored: AtomicBool::new(false),
        }
    }

    pub fn set_ignored(&self, ignored: bool) {
        self.ignored.store(ignored, Ordering::SeqCst);
    }

    /// Empty while the conditions are ignored.
    pub async fn get_for_role(&self, role: &str) -> HashMap<i32, Scoring> {
        if self.ignored.load(Ordering::SeqCst) {
            return HashMap::new();
        }
        let g = self.data.read().await;
        g.by_role
            .get(&role.to_lowercase())
            .cloned()
            .unwrap_or_default()
    }

    /// The conditions the settings name; they replace whatever was there.
    pub async fn resolve_from_names(
        &self,
        names: ConditionNames,
        resolver: Arc<dyn ChampionResolverPort>,
    ) {
        let by_role = Self::resolve(names, &resolver).await;
        *self.data.write().await = Resolved {
            by_role,
            from_settings: true,
        };
    }

    /// The built-in defaults, unless the settings have named conditions meanwhile.
    pub async fn use_defaults(&self, resolver: Arc<dyn ChampionResolverPort>) {
        let by_role = Self::resolve(default_conditions(), &resolver).await;
        let mut g = self.data.write().await;
        if !g.from_settings {
            g.by_role = by_role;
        }
    }

    async fn resolve_names(
        names: &HashMap<String, f64>,
        resolver: &Arc<dyn ChampionResolverPort>,
    ) -> HashMap<i32, f64> {
        let mut out = HashMap::new();
        for (name, score) in names {
            match resolver.resolve_id(name).await {
                Some(id) => {
                    out.insert(id, *score);
                }
                None => info!("Unknown champion in pick conditions: {name}"),
            }
        }
        out
    }

    async fn resolve(
        names: ConditionNames,
        resolver: &Arc<dyn ChampionResolverPort>,
    ) -> HashMap<String, HashMap<i32, Scoring>> {
        let mut resolved: HashMap<String, HashMap<i32, Scoring>> = HashMap::new();
        for (role, champs) in names {
            let mut by_id = HashMap::new();
            for (name, w) in champs {
                match resolver.resolve_id(&name).await {
                    Some(id) => {
                        let vs = Self::resolve_names(&w.vs, resolver).await;
                        let with_support = Self::resolve_names(&w.with_support, resolver).await;
                        by_id.insert(
                            id,
                            Scoring {
                                weights: w,
                                vs,
                                with_support,
                            },
                        );
                    }
                    None => info!("Unknown champion in pick conditions: {name}"),
                }
            }
            resolved.insert(role.to_lowercase(), by_id);
        }
        resolved
    }
}

pub struct DraftPickStrategy {
    prefs: Arc<ChampionPreferences>,
    conditions: Arc<PickConditions>,
    traits: Arc<dyn ChampionTraitsPort>,
}

impl DraftPickStrategy {
    pub fn new(
        prefs: Arc<ChampionPreferences>,
        conditions: Arc<PickConditions>,
        traits: Arc<dyn ChampionTraitsPort>,
    ) -> Self {
        Self {
            prefs,
            conditions,
            traits,
        }
    }

    async fn signals(&self, req: &BanPickRequest) -> DraftSignals {
        let mut s = DraftSignals {
            blind: 1.0,
            ..Default::default()
        };
        let we_support = req.role.eq_ignore_ascii_case("utility");
        for ally in &req.allies {
            let t = self.traits.traits(ally.champion_id).await;
            if t.frontline {
                s.ally_frontline += 1.0;
            }
            if ally.position == "utility" && !we_support && ally.champion_id > 0 {
                if t.cc {
                    s.ally_cc_support = 1.0;
                }
                s.ally_engage = Some(t.engage);
            }
        }
        for &enemy in &req.their_team {
            let t = self.traits.traits(enemy).await;
            if t.dive {
                s.enemy_dive += 1.0;
            }
            if t.tank {
                s.enemy_tanks += 1.0;
            }
            if t.marksman {
                s.blind = 0.0;
            }
            // Enemy positions aren't shown: an engage support decides it, else any support.
            if t.engage {
                s.enemy_engage = Some(true);
            } else if t.support && !t.marksman && s.enemy_engage.is_none() {
                s.enemy_engage = Some(false);
            }
        }
        s
    }
}

/// Our support, locked or hovered, unless we are the support.
fn our_support(req: &BanPickRequest) -> Option<i32> {
    if req.role.eq_ignore_ascii_case("utility") {
        return None;
    }
    req.allies
        .iter()
        .find(|a| a.position == "utility" && a.champion_id > 0)
        .map(|a| a.champion_id)
}

#[async_trait::async_trait]
impl PickingStrategy for DraftPickStrategy {
    async fn decide(&self, req: &BanPickRequest) -> Decision {
        let pool = self.prefs.get_for_role(&req.role).await;
        let free: Vec<i32> = pool.into_iter().filter(|&c| req.is_free(c)).collect();
        if free.is_empty() {
            warn!("[DraftPickStrategy] No free champion for role={}", req.role);
            return no_decision();
        }

        let signals = self.signals(req).await;
        let support = our_support(req);
        let conditions = self.conditions.get_for_role(&req.role).await;

        let mut best: Option<(i32, f64)> = None;
        for cid in free {
            let score = conditions
                .get(&cid)
                .map(|c| c.score(&signals, &req.their_team, support))
                .unwrap_or(0.0);
            info!("[DraftPickStrategy] champion_id={cid} score={score}");
            // Strictly higher only: on a tie the earlier champion in the pool stays.
            if best.is_none_or(|(_, b)| score > b) {
                best = Some((cid, score));
            }
        }

        let (cid, score) = best.expect("free is not empty");
        info!(
            "[DraftPickStrategy] ✔ {signals:?} support={support:?} enemies={:?} -> champion_id={cid} (score {score})",
            req.their_team
        );
        choose(cid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::features::auto_pick_ban::ban_pick_request::Ally;
    use crate::domain::champ_select::traits::Traits;

    const MF: i32 = 21;
    const ASHE: i32 = 22;
    const YUNARA: i32 = 804;

    const LEONA: i32 = 89;
    const SORAKA: i32 = 16;
    const SION: i32 = 14;
    const ZED: i32 = 238;
    const CAMILLE: i32 = 164;
    const MALPHITE: i32 = 54;
    const ORNN: i32 = 516;
    const JINX: i32 = 222;
    const EZREAL: i32 = 81;
    const DRAVEN: i32 = 119;
    const BRAUM: i32 = 201;
    const BRAND: i32 = 63;
    const LULU: i32 = 117;

    struct FakeTraits;

    #[async_trait::async_trait]
    impl ChampionTraitsPort for FakeTraits {
        async fn traits(&self, id: i32) -> Traits {
            let t = |cc, dive, frontline, tank| Traits {
                cc,
                dive,
                frontline,
                tank,
                ..Default::default()
            };
            let engage = Traits {
                support: true,
                engage: true,
                ..t(true, false, true, true)
            };
            match id {
                LEONA | BRAUM => engage,
                SORAKA | LULU => Traits {
                    support: true,
                    ..Default::default()
                },
                SION | ORNN => t(true, false, true, true),
                MALPHITE => t(true, true, true, true),
                ZED => t(false, true, false, false),
                CAMILLE => t(false, true, true, false),
                BRAND => Traits {
                    support: true,
                    ..t(true, false, false, false)
                },
                JINX | EZREAL | DRAVEN => Traits {
                    marksman: true,
                    ..Default::default()
                },
                _ => Traits::default(),
            }
        }
    }

    async fn strategy() -> DraftPickStrategy {
        let prefs = Arc::new(ChampionPreferences::new());
        prefs.set_for_role("bottom", vec![MF, ASHE, YUNARA]).await;
        let conds = Arc::new(PickConditions::new());
        conds.use_defaults(Arc::new(FakeResolver)).await;
        DraftPickStrategy::new(prefs, conds, Arc::new(FakeTraits))
    }

    fn ally(position: &str, champion_id: i32) -> Ally {
        Ally {
            position: position.into(),
            champion_id,
        }
    }

    fn request(allies: Vec<Ally>, their_team: Vec<i32>, banned: Vec<i32>) -> BanPickRequest {
        BanPickRequest {
            role: "bottom".into(),
            banned,
            their_team,
            allies,
            queue_id: 420,
            ..Default::default()
        }
    }

    async fn pick(r: BanPickRequest) -> i32 {
        strategy().await.decide(&r).await.champion_id()
    }

    #[tokio::test]
    async fn empty_draft_picks_the_safe_blind_pick() {
        assert_eq!(pick(request(vec![], vec![], vec![])).await, ASHE);
    }

    #[tokio::test]
    async fn blind_ends_once_an_enemy_marksman_locks_in() {
        let s = strategy().await;
        let sig = s.signals(&request(vec![], vec![ZED], vec![])).await;
        assert_eq!(sig.blind, 1.0);
        let sig = s.signals(&request(vec![], vec![ZED, JINX], vec![])).await;
        assert_eq!(sig.blind, 0.0);
    }

    #[tokio::test]
    async fn miss_fortune_counter_picks_an_easy_lane() {
        assert_eq!(pick(request(vec![], vec![EZREAL], vec![])).await, MF);
    }

    #[tokio::test]
    async fn miss_fortune_stays_out_of_a_hard_lane() {
        // Draven cancels her ult: Ashe and Yunara tie at 0, Ashe is higher in the list.
        assert_eq!(pick(request(vec![], vec![DRAVEN], vec![])).await, ASHE);
    }

    #[tokio::test]
    async fn yunara_scores_by_her_support() {
        let s = strategy().await;
        let yunara = &s.conditions.get_for_role("bottom").await[&YUNARA];
        let sig = DraftSignals::default();
        assert_eq!(yunara.score(&sig, &[], Some(BRAUM)), 2.0);
        assert_eq!(yunara.score(&sig, &[], Some(BRAND)), -2.0);
        assert_eq!(yunara.score(&sig, &[], None), 0.0);
    }

    #[tokio::test]
    async fn lane_types_narrow_as_supports_lock_in() {
        let s = strategy().await;
        assert!(s
            .signals(&request(vec![], vec![], vec![]))
            .await
            .lanes()
            .is_empty());
        let sig = s.signals(&request(vec![], vec![LEONA], vec![])).await;
        assert_eq!(sig.lanes(), vec!["ranged-melee", "melee-melee"]);
        let sig = s
            .signals(&request(vec![ally("utility", SORAKA)], vec![LEONA], vec![]))
            .await;
        assert_eq!(sig.lanes(), vec!["ranged-melee"]);
        let sig = s
            .signals(&request(vec![ally("utility", BRAUM)], vec![SORAKA], vec![]))
            .await;
        assert_eq!(sig.lanes(), vec!["melee-ranged"]);
    }

    #[tokio::test]
    async fn ranged_vs_engage_favours_the_short_trader() {
        let s = strategy().await;
        let c = s.conditions.get_for_role("bottom").await;
        let sig = DraftSignals {
            ally_engage: Some(false),
            enemy_engage: Some(true),
            ..Default::default()
        };
        assert!(c[&MF].score(&sig, &[], None) > c[&ASHE].score(&sig, &[], None));
        // Soraka into Leona: Miss Fortune (Yunara ties, lower in the list).
        let r = request(vec![ally("utility", SORAKA)], vec![LEONA], vec![]);
        assert_eq!(pick(r).await, MF);
    }

    #[tokio::test]
    async fn engage_vs_ranged_favours_the_extended_trader() {
        // Braum into Soraka: stay healthy, then all in behind Braum.
        let r = request(vec![ally("utility", BRAUM)], vec![SORAKA], vec![]);
        assert_eq!(pick(r).await, ASHE);
    }

    #[tokio::test]
    async fn the_support_counts_only_when_we_are_not_it() {
        let mut r = request(vec![ally("utility", BRAUM)], vec![], vec![]);
        assert_eq!(our_support(&r), Some(BRAUM));
        r.role = "utility".into();
        assert_eq!(our_support(&r), None);
    }

    #[tokio::test]
    async fn cc_support_and_frontline_keep_miss_fortune() {
        let r = request(
            vec![ally("utility", LEONA), ally("top", SION)],
            vec![ZED, JINX],
            vec![],
        );
        // Ashe ties with her engage-lane bonus; Miss Fortune is higher in the list.
        assert_eq!(pick(r).await, MF);
    }

    #[tokio::test]
    async fn heavy_dive_without_cc_support_goes_ashe() {
        let r = request(vec![ally("utility", SORAKA)], vec![ZED, CAMILLE], vec![]);
        assert_eq!(pick(r).await, ASHE);
    }

    #[tokio::test]
    async fn enemy_tanks_go_yunara() {
        let r = request(vec![], vec![ORNN, MALPHITE], vec![]);
        assert_eq!(pick(r).await, YUNARA);
    }

    #[tokio::test]
    async fn a_cc_jungler_is_not_a_cc_support() {
        let s = strategy().await;
        let sig = s
            .signals(&request(vec![ally("jungle", LEONA)], vec![], vec![]))
            .await;
        assert_eq!(sig.ally_cc_support, 0.0);
        assert_eq!(sig.ally_frontline, 1.0);
    }

    #[tokio::test]
    async fn the_best_scoring_champion_is_skipped_when_taken() {
        // Tanks favour Yunara, but she's banned; they count against MF, so Ashe.
        let r = request(vec![], vec![ORNN, MALPHITE], vec![YUNARA]);
        assert_eq!(pick(r).await, ASHE);
    }

    #[tokio::test]
    async fn ignored_conditions_pick_in_list_order() {
        let s = strategy().await;
        s.conditions.set_ignored(true);
        let r = request(vec![], vec![ORNN, MALPHITE], vec![]);
        assert_eq!(s.decide(&r).await.champion_id(), MF);
        s.conditions.set_ignored(false);
        assert_eq!(s.decide(&r).await.champion_id(), YUNARA);
    }

    #[tokio::test]
    async fn champion_without_conditions_scores_zero() {
        let w = Weights::default();
        let s = DraftSignals {
            enemy_dive: 3.0,
            ..Default::default()
        };
        assert_eq!(w.score(&s), 0.0);
    }

    #[tokio::test]
    async fn skips_champions_the_player_does_not_own() {
        let r = BanPickRequest {
            pickable: Some([ASHE, YUNARA].into_iter().collect()),
            ..request(vec![], vec![], vec![])
        };
        assert_eq!(pick(r).await, ASHE);
    }

    #[tokio::test]
    async fn nothing_free_is_no_decision() {
        let r = request(vec![], vec![], vec![MF, ASHE, YUNARA]);
        assert!(!strategy().await.decide(&r).await.has_choice());
    }

    struct FakeResolver;

    #[async_trait::async_trait]
    impl ChampionResolverPort for FakeResolver {
        async fn refresh_cache(&self) {}
        async fn resolve_id(&self, name: &str) -> Option<i32> {
            match name {
                "Miss Fortune" => Some(MF),
                "Ashe" => Some(ASHE),
                "Yunara" => Some(YUNARA),
                "Jinx" => Some(JINX),
                "Ezreal" => Some(EZREAL),
                "Draven" => Some(DRAVEN),
                "Braum" => Some(BRAUM),
                "Brand" => Some(BRAND),
                _ => None,
            }
        }
        async fn resolve_name(&self, _: i32) -> Option<String> {
            None
        }
    }

    #[tokio::test]
    async fn defaults_cover_the_bottom_pool() {
        let c = PickConditions::new();
        c.use_defaults(Arc::new(FakeResolver)).await;
        let bottom = c.get_for_role("bottom").await;
        assert_eq!(bottom.len(), 3);
        assert_eq!(bottom[&YUNARA].weights.enemy_tanks, 2.0);
        assert_eq!(bottom[&MF].vs[&DRAVEN], -3.0);
    }

    #[tokio::test]
    async fn defaults_never_replace_conditions_from_settings() {
        let c = PickConditions::new();
        let mine: ConditionNames = HashMap::from([(
            "bottom".to_string(),
            HashMap::from([("Ashe".to_string(), Weights::default())]),
        )]);
        c.resolve_from_names(mine, Arc::new(FakeResolver)).await;
        c.use_defaults(Arc::new(FakeResolver)).await;
        assert_eq!(c.get_for_role("bottom").await.len(), 1);
    }

    #[test]
    fn weights_read_from_settings_with_missing_ones_zero() {
        let w: Weights = serde_json::from_value(serde_json::json!({ "enemyTanks": 2 })).unwrap();
        assert_eq!(
            w,
            Weights {
                enemy_tanks: 2.0,
                ..Default::default()
            }
        );
    }
}
