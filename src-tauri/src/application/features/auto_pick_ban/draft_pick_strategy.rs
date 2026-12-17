//! Picks from the role's champion pool by what the draft shows so far.
//!
//! Each champion in the pool can have weights for a few draft conditions; the champion with the
//! highest score is picked, and the pool's order breaks ties. With nothing known about the draft
//! every score is 0, so it picks just as the plain priority list does.

use crate::application::features::auto_pick_ban::ban_pick_request::BanPickRequest;
use crate::application::features::auto_pick_ban::champion_preferences::ChampionPreferences;
use crate::domain::champ_select::decision::{choose, no_decision, Decision};
use crate::domain::ports::{ChampionResolverPort, ChampionTraitsPort, PickingStrategy};
use log::{info, warn};
use serde::Deserialize;
use std::collections::HashMap;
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
}

/// How much each condition counts for or against one champion. Positive: wants more of it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Weights {
    pub ally_cc_support: f64,
    pub ally_frontline: f64,
    pub enemy_dive: f64,
    pub enemy_tanks: f64,
}

impl Weights {
    pub fn score(&self, s: &DraftSignals) -> f64 {
        self.ally_cc_support * s.ally_cc_support
            + self.ally_frontline * s.ally_frontline
            + self.enemy_dive * s.enemy_dive
            + self.enemy_tanks * s.enemy_tanks
    }
}

/// role -> champion name -> weights, as settings give them.
pub type ConditionNames = HashMap<String, HashMap<String, Weights>>;

/// Used until the settings name conditions of their own.
pub fn default_conditions() -> ConditionNames {
    let w = |ally_cc_support, ally_frontline, enemy_dive, enemy_tanks| Weights {
        ally_cc_support,
        ally_frontline,
        enemy_dive,
        enemy_tanks,
    };
    let bottom = HashMap::from([
        // Wants a CC support and frontline to ult behind; hates dive and tanks.
        ("Miss Fortune".to_string(), w(2.0, 1.0, -2.0, -1.0)),
        // Range and slows hold off dive; likes an engage to follow.
        ("Ashe".to_string(), w(1.0, 0.0, 0.0, 0.0)),
        // Long trades and on-hit: the pick into tanks.
        ("Yunara".to_string(), w(0.0, 0.0, 0.0, 2.0)),
    ]);
    HashMap::from([("bottom".to_string(), bottom)])
}

/// Conditions per role and champion id.
pub struct PickConditions {
    data: RwLock<Resolved>,
}

#[derive(Default)]
struct Resolved {
    by_role: HashMap<String, HashMap<i32, Weights>>,
    /// The settings named conditions: the defaults no longer apply.
    from_settings: bool,
}

impl PickConditions {
    pub fn new() -> Self {
        Self {
            data: RwLock::new(Resolved::default()),
        }
    }

    pub async fn get_for_role(&self, role: &str) -> HashMap<i32, Weights> {
        let g = self.data.read().await;
        g.by_role
            .get(&role.to_lowercase())
            .cloned()
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub async fn set(&self, role: &str, champ: i32, w: Weights) {
        self.data
            .write()
            .await
            .by_role
            .entry(role.to_lowercase())
            .or_default()
            .insert(champ, w);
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

    async fn resolve(
        names: ConditionNames,
        resolver: &Arc<dyn ChampionResolverPort>,
    ) -> HashMap<String, HashMap<i32, Weights>> {
        let mut resolved: HashMap<String, HashMap<i32, Weights>> = HashMap::new();
        for (role, champs) in names {
            let mut by_id = HashMap::new();
            for (name, w) in champs {
                match resolver.resolve_id(&name).await {
                    Some(id) => {
                        by_id.insert(id, w);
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
        let mut s = DraftSignals::default();
        for ally in &req.allies {
            let t = self.traits.traits(ally.champion_id).await;
            if t.frontline {
                s.ally_frontline += 1.0;
            }
            if ally.position == "utility" && t.cc && req.role.to_lowercase() != "utility" {
                s.ally_cc_support = 1.0;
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
        }
        s
    }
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
        let conditions = self.conditions.get_for_role(&req.role).await;

        let mut best: Option<(i32, f64)> = None;
        for cid in free {
            let score = conditions
                .get(&cid)
                .map(|w| w.score(&signals))
                .unwrap_or(0.0);
            info!("[DraftPickStrategy] champion_id={cid} score={score}");
            // Strictly higher only: on a tie the earlier champion in the pool stays.
            if best.is_none_or(|(_, b)| score > b) {
                best = Some((cid, score));
            }
        }

        let (cid, score) = best.expect("free is not empty");
        info!("[DraftPickStrategy] ✔ {signals:?} -> champion_id={cid} (score {score})");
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

    struct FakeTraits;

    #[async_trait::async_trait]
    impl ChampionTraitsPort for FakeTraits {
        async fn traits(&self, id: i32) -> Traits {
            let t = |cc, dive, frontline, tank| Traits {
                cc,
                dive,
                frontline,
                tank,
            };
            match id {
                LEONA => t(true, false, true, true),
                SION | ORNN => t(true, false, true, true),
                MALPHITE => t(true, true, true, true),
                ZED => t(false, true, false, false),
                CAMILLE => t(false, true, true, false),
                _ => Traits::default(),
            }
        }
    }

    async fn strategy() -> DraftPickStrategy {
        let prefs = Arc::new(ChampionPreferences::new());
        prefs.set_for_role("bottom", vec![MF, ASHE, YUNARA]).await;
        let conds = Arc::new(PickConditions::new());
        let d = default_conditions();
        for (name, id) in [("Miss Fortune", MF), ("Ashe", ASHE), ("Yunara", YUNARA)] {
            conds.set("bottom", id, d["bottom"][name]).await;
        }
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
    async fn empty_draft_picks_the_first_in_the_pool() {
        assert_eq!(pick(request(vec![], vec![], vec![])).await, MF);
    }

    #[tokio::test]
    async fn cc_support_and_frontline_keep_miss_fortune() {
        let r = request(
            vec![ally("utility", LEONA), ally("top", SION)],
            vec![ZED],
            vec![],
        );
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
        assert_eq!(bottom[&YUNARA].enemy_tanks, 2.0);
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
