//! Picks from the role's champion pool, support first.
//!
//! Every champion we know about has a rating: a base, plus an offset for each kind of support
//! ("pillar": engage, enchanter, other), plus offsets for supports a guide names. Our support's
//! pillar decides most of the pick. The enemy bot lane and team comp only nudge the rating,
//! within `ADJUST_CAP`. The pool is a filter: the best-rated free champion in it is picked, and
//! the pool's order breaks ties.
//!
//! When we don't know what our support plays (or only by a guess we aren't sure of), the pick
//! goes to the champion whose worst case is best: one that works with everything.

use crate::application::features::auto_pick_ban::ban_pick_request::BanPickRequest;
use crate::application::features::auto_pick_ban::champion_preferences::ChampionPreferences;
use crate::application::features::auto_pick_ban::support_intel::Source;
use crate::domain::champ_select::decision::{choose, no_decision, Decision};
use crate::domain::champ_select::pillar::{listed, Pillar};
use crate::domain::ports::{ChampionResolverPort, ChampionTraitsPort, PickingStrategy};
use log::{info, warn};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::RwLock;

/// The rating of a pillar a champion has no tier for (a little below C).
pub const UNRATED: f64 = 1500.0;
/// The most the enemy bot lane and team comp can move a rating, either way: two thirds of a
/// tier (150), so they decide between neighbouring tiers but never jump two.
pub const ADJUST_CAP: f64 = 100.0;
/// A guess from the support's recent games counts as known from this share on.
pub const CONFIDENT: f64 = 0.75;
/// While unsure, pillars the support plays at least this share of the time are considered.
pub const PLAUSIBLE: f64 = 0.2;

/// One champion's rating, as the knowledge file and the settings give it. Names are as the
/// client spells them.
#[derive(Debug, Default, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rating {
    pub base: f64,
    /// "engage" / "enchanter" / "other" -> offset from base. A missing pillar is `UNRATED`.
    pub pillars: HashMap<String, f64>,
    /// Our support's champion -> offset from base, replacing the pillar's when a guide names
    /// that support.
    pub supports: HashMap<String, f64>,
    /// Enemy marksman or support -> points (lane matchups).
    pub vs: HashMap<String, f64>,
    /// Points per enemy champion that dives the backline.
    pub enemy_dive: f64,
    /// Points per enemy tank.
    pub enemy_tanks: f64,
    /// Where the numbers come from (wiki page or transcript names).
    pub sources: Vec<String>,
}

impl Rating {
    /// The rating with a support of this pillar.
    pub fn with(&self, pillar: Pillar) -> f64 {
        match self.pillars.get(pillar.name()) {
            Some(offset) => self.base + offset,
            None => UNRATED,
        }
    }
}

/// role -> champion name -> rating.
pub type ConditionNames = HashMap<String, HashMap<String, Rating>>;

#[derive(Deserialize)]
struct Knowledge {
    champions: HashMap<String, Rating>,
}

/// The built-in ratings for bottom, from `pick_knowledge.json` (built from docs/wtl-wiki).
pub fn default_conditions() -> ConditionNames {
    let knowledge: Knowledge = serde_json::from_str(include_str!("pick_knowledge.json"))
        .expect("pick_knowledge.json is valid");
    HashMap::from([("bottom".to_string(), knowledge.champions)])
}

/// `Rating` with the named champions turned into ids.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Scoring {
    pub rating: Rating,
    pub supports: HashMap<i32, f64>,
    pub vs: HashMap<i32, f64>,
}

impl Scoring {
    /// The rating with our support known: the named support's, else the pillar's.
    pub fn with_support(&self, pillar: Pillar, champion: Option<i32>) -> f64 {
        champion
            .and_then(|c| self.supports.get(&c))
            .map(|offset| self.rating.base + offset)
            .unwrap_or_else(|| self.rating.with(pillar))
    }
}

/// What we know of our support's pillar when deciding.
#[derive(Debug, Clone, PartialEq)]
pub enum SupportRead {
    /// Their hover or lock, the player's override, chat, or a confident guess.
    Sure {
        pillar: Pillar,
        /// Their champion when it's their hover or lock: a guide may name it.
        champion: Option<i32>,
    },
    /// A guess from their recent games that isn't sure enough: pillar -> share.
    Odds(Vec<(Pillar, f64)>),
    Unknown,
}

/// Ratings per role and champion id, and which pillar each support is.
pub struct PickConditions {
    data: RwLock<Resolved>,
    /// Pick in list order, as if no champion had a rating.
    ignored: AtomicBool,
}

#[derive(Default)]
struct Resolved {
    by_role: HashMap<String, HashMap<i32, Scoring>>,
    support_pillars: HashMap<i32, Pillar>,
    /// The settings named ratings of their own: they're merged over the defaults.
    from_settings: bool,
}

impl Default for PickConditions {
    fn default() -> Self {
        Self::new()
    }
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

    /// Whether Overseer may write in the champ select chat: never while the list order is forced.
    pub fn chat_allowed(&self) -> bool {
        !self.ignored.load(Ordering::SeqCst)
    }

    /// Empty while the ratings are ignored.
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

    pub async fn support_pillar(&self, champion: i32) -> Pillar {
        let g = self.data.read().await;
        g.support_pillars
            .get(&champion)
            .copied()
            .unwrap_or(Pillar::Other)
    }

    /// Ratings from the settings: each champion named there replaces the default one.
    pub async fn resolve_from_names(
        &self,
        names: ConditionNames,
        resolver: Arc<dyn ChampionResolverPort>,
    ) {
        let mut merged = default_conditions();
        for (role, champs) in names {
            // an entry without a base is from the old draft-condition format: keep the default
            let champs = champs.into_iter().filter(|(_, r)| r.base != 0.0);
            merged
                .entry(role.to_lowercase())
                .or_default()
                .extend(champs);
        }
        self.load(merged, &resolver, true).await;
    }

    /// The built-in ratings, unless the settings have named some meanwhile.
    pub async fn use_defaults(&self, resolver: Arc<dyn ChampionResolverPort>) {
        if self.data.read().await.from_settings {
            return;
        }
        self.load(default_conditions(), &resolver, false).await;
    }

    /// Replaces the ratings with `names`.
    pub async fn load(
        &self,
        names: ConditionNames,
        resolver: &Arc<dyn ChampionResolverPort>,
        from_settings: bool,
    ) {
        let by_role = Self::resolve(names, resolver).await;
        let mut support_pillars = HashMap::new();
        for (name, pillar) in listed() {
            if let Some(id) = resolver.resolve_id(name).await {
                support_pillars.insert(id, pillar);
            }
        }
        let mut g = self.data.write().await;
        if g.from_settings && !from_settings {
            return; // the settings came in meanwhile
        }
        *g = Resolved {
            by_role,
            support_pillars,
            from_settings,
        };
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
                None => info!("Unknown champion in pick ratings: {name}"),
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
            for (name, rating) in champs {
                match resolver.resolve_id(&name).await {
                    Some(id) => {
                        let vs = Self::resolve_names(&rating.vs, resolver).await;
                        let supports = Self::resolve_names(&rating.supports, resolver).await;
                        by_id.insert(
                            id,
                            Scoring {
                                rating,
                                supports,
                                vs,
                            },
                        );
                    }
                    None => info!("Unknown champion in pick ratings: {name}"),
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

/// What the enemy team brings, for the adjustments.
#[derive(Debug, Default, Clone)]
struct Enemies {
    /// Locked enemy marksmen and supports: the bot lane, as far as it can be told.
    lane: Vec<i32>,
    dive: f64,
    tanks: f64,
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

    async fn enemies(&self, req: &BanPickRequest) -> Enemies {
        let mut e = Enemies::default();
        for &enemy in &req.their_team {
            let t = self.traits.traits(enemy).await;
            if t.marksman || t.support {
                e.lane.push(enemy);
            }
            if t.dive {
                e.dive += 1.0;
            }
            if t.tank {
                e.tanks += 1.0;
            }
        }
        e
    }

    /// Our support's pillar, from the most to the least certain source: the player's override,
    /// their hover or lock, their chat, their recent games.
    pub async fn support_read(&self, req: &BanPickRequest) -> SupportRead {
        if req.role.eq_ignore_ascii_case("utility") || req.role.eq_ignore_ascii_case("support") {
            return SupportRead::Unknown;
        }
        if let Some(k) = req.support_said.filter(|k| k.source == Source::Manual) {
            return SupportRead::Sure {
                pillar: k.pillar,
                champion: None,
            };
        }
        let hovered = req
            .allies
            .iter()
            .find(|a| {
                a.position == "utility" && a.champion_id > 0 && !req.predicted.contains("utility")
            })
            .map(|a| a.champion_id);
        if let Some(champion) = hovered {
            return SupportRead::Sure {
                pillar: self.conditions.support_pillar(champion).await,
                champion: Some(champion),
            };
        }
        if let Some(k) = req.support_said {
            return SupportRead::Sure {
                pillar: k.pillar,
                champion: None,
            };
        }
        let total: u32 = req.support_history.iter().map(|(_, g)| g).sum();
        if total == 0 {
            return SupportRead::Unknown;
        }
        let mut shares: HashMap<Pillar, f64> = HashMap::new();
        for &(champion, games) in &req.support_history {
            let p = self.conditions.support_pillar(champion).await;
            *shares.entry(p).or_default() += games as f64 / total as f64;
        }
        let mut odds: Vec<(Pillar, f64)> = shares.into_iter().collect();
        odds.sort_by(|a, b| b.1.total_cmp(&a.1));
        match odds.first() {
            Some(&(pillar, share)) if share >= CONFIDENT => SupportRead::Sure {
                pillar,
                champion: None,
            },
            _ => SupportRead::Odds(odds),
        }
    }
}

/// The adjustment for the enemy bot lane and comp, capped.
fn adjustment(s: &Scoring, e: &Enemies) -> f64 {
    let vs: f64 = e.lane.iter().filter_map(|id| s.vs.get(id)).sum();
    let comp = s.rating.enemy_dive * e.dive + s.rating.enemy_tanks * e.tanks;
    (vs + comp).clamp(-ADJUST_CAP, ADJUST_CAP)
}

/// (primary, tie-break): the rating with our support; while unsure, the worst rating over the
/// pillars they may play, then the average.
fn score(s: &Scoring, read: &SupportRead, e: &Enemies) -> (f64, f64) {
    let adjust = adjustment(s, e);
    match read {
        SupportRead::Sure { pillar, champion } => {
            let r = s.with_support(*pillar, *champion) + adjust;
            (r, r)
        }
        SupportRead::Odds(odds) => {
            let plausible: Vec<_> = odds.iter().filter(|(_, p)| *p >= PLAUSIBLE).collect();
            let worst = plausible
                .iter()
                .map(|(pillar, _)| s.rating.with(*pillar))
                .fold(f64::INFINITY, f64::min);
            let mean: f64 = odds
                .iter()
                .map(|(pillar, p)| s.rating.with(*pillar) * p)
                .sum();
            (worst + adjust, mean + adjust)
        }
        SupportRead::Unknown => {
            let ratings = Pillar::ALL.map(|p| s.rating.with(p));
            let worst = ratings.iter().copied().fold(f64::INFINITY, f64::min);
            let mean = ratings.iter().sum::<f64>() / 3.0;
            (worst + adjust, mean + adjust)
        }
    }
}

/// Why a pool champion can't be picked right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Unavailable {
    Banned,
    /// Locked by someone (either team).
    Taken,
    /// Not owned, nor free this week.
    NotOwned,
}

/// One pool champion as the pick sees it now.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub champion_id: i32,
    pub unavailable: Option<Unavailable>,
    /// The rating with our support: their pillar's (or named support's), or while unsure the
    /// worst over the pillars they may play.
    pub rating: f64,
    /// The enemy bot lane and comp, capped.
    pub adjust: f64,
    /// rating + adjust: what the pick compares.
    pub score: f64,
    /// Breaks ties: the same as score when the support is known, else the average.
    pub tie_break: f64,
}

/// The pick as it stands: every pool champion, in pool order, and the one that would be picked.
#[derive(Debug, Clone, PartialEq)]
pub struct Evaluation {
    pub read: SupportRead,
    pub candidates: Vec<Candidate>,
    pub pick: Option<i32>,
    /// The ratings are ignored: the pick goes by pool order.
    pub ignored: bool,
}

impl DraftPickStrategy {
    /// Scores every champion in the role's pool for the draft as `req` shows it.
    pub async fn evaluate(&self, req: &BanPickRequest) -> Evaluation {
        let pool = self.prefs.get_for_role(&req.role).await;
        let conditions = self.conditions.get_for_role(&req.role).await;
        let read = self.support_read(req).await;
        let enemies = self.enemies(req).await;
        let unrated = Scoring::default();

        let mut candidates = Vec::new();
        let mut best: Option<(i32, (f64, f64))> = None;
        for cid in pool {
            let unavailable = if req.banned.contains(&cid) {
                Some(Unavailable::Banned)
            } else if req.their_team.contains(&cid) || req.my_team.contains(&cid) {
                Some(Unavailable::Taken)
            } else if !req.can_pick(cid) {
                Some(Unavailable::NotOwned)
            } else {
                None
            };
            let s = conditions.get(&cid).unwrap_or(&unrated);
            let (sc, adjust) = if conditions.is_empty() {
                ((0.0, 0.0), 0.0) // ignored: list order
            } else {
                (score(s, &read, &enemies), adjustment(s, &enemies))
            };
            candidates.push(Candidate {
                champion_id: cid,
                unavailable,
                rating: sc.0 - adjust,
                adjust,
                score: sc.0,
                tie_break: sc.1,
            });
            if unavailable.is_some() {
                continue;
            }
            // Strictly higher only: on a tie the earlier champion in the pool stays.
            if best.is_none_or(|(_, b)| sc.0 > b.0 || (sc.0 == b.0 && sc.1 > b.1)) {
                best = Some((cid, sc));
            }
        }
        Evaluation {
            read,
            candidates,
            pick: best.map(|(cid, _)| cid),
            ignored: conditions.is_empty(),
        }
    }
}

#[async_trait::async_trait]
impl PickingStrategy for DraftPickStrategy {
    async fn decide(&self, req: &BanPickRequest) -> Decision {
        let e = self.evaluate(req).await;
        for c in &e.candidates {
            info!(
                "[DraftPickStrategy] champion_id={} score={:.0} (rating {:.0}, adjust {:.0}, tie-break {:.0}){}",
                c.champion_id,
                c.score,
                c.rating,
                c.adjust,
                c.tie_break,
                c.unavailable.map(|u| format!(" {u:?}")).unwrap_or_default()
            );
        }
        let Some(cid) = e.pick else {
            warn!("[DraftPickStrategy] No free champion for role={}", req.role);
            return no_decision();
        };
        info!(
            "[DraftPickStrategy] support={:?} -> champion_id={cid}",
            e.read
        );
        choose(cid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::features::auto_pick_ban::ban_pick_request::Ally;
    use crate::application::features::auto_pick_ban::support_intel::Known;
    use crate::domain::champ_select::traits::Traits;

    const MF: i32 = 21;
    const ASHE: i32 = 22;
    const YUNARA: i32 = 804;
    const TRIST: i32 = 18;

    const LEONA: i32 = 89;
    const LULU: i32 = 117;
    const BRAUM: i32 = 201;
    const LUX: i32 = 99;
    const ZED: i32 = 238;
    const CAMILLE: i32 = 164;
    const ORNN: i32 = 516;
    const DRAVEN: i32 = 119;
    const EZREAL: i32 = 81;

    const NAMES: &[(&str, i32)] = &[
        ("Miss Fortune", MF),
        ("Ashe", ASHE),
        ("Yunara", YUNARA),
        ("Tristana", TRIST),
        ("Leona", LEONA),
        ("Lulu", LULU),
        ("Braum", BRAUM),
        ("Lux", LUX),
        ("Draven", DRAVEN),
        ("Ezreal", EZREAL),
    ];

    struct FakeResolver;

    #[async_trait::async_trait]
    impl ChampionResolverPort for FakeResolver {
        async fn refresh_cache(&self) {}
        async fn resolve_id(&self, name: &str) -> Option<i32> {
            NAMES.iter().find(|(n, _)| *n == name).map(|(_, id)| *id)
        }
        async fn resolve_name(&self, id: i32) -> Option<String> {
            NAMES
                .iter()
                .find(|(_, i)| *i == id)
                .map(|(n, _)| n.to_string())
        }
    }

    struct FakeTraits;

    #[async_trait::async_trait]
    impl ChampionTraitsPort for FakeTraits {
        async fn traits(&self, id: i32) -> Traits {
            match id {
                ZED | CAMILLE => Traits {
                    dive: true,
                    ..Default::default()
                },
                ORNN => Traits {
                    tank: true,
                    frontline: true,
                    ..Default::default()
                },
                DRAVEN | EZREAL => Traits {
                    marksman: true,
                    ..Default::default()
                },
                LEONA | LULU | BRAUM | LUX => Traits {
                    support: true,
                    ..Default::default()
                },
                _ => Traits::default(),
            }
        }
    }

    fn rating(base: f64, engage: f64, enchanter: f64, other: f64) -> Rating {
        Rating {
            base,
            pillars: HashMap::from([
                ("engage".to_string(), engage - base),
                ("enchanter".to_string(), enchanter - base),
                ("other".to_string(), other - base),
            ]),
            ..Default::default()
        }
    }

    /// The proposal's examples: MF S with engage, unrated otherwise; Ashe C/S/A; Yunara A/S/F
    /// with Braum S by name; Tristana A/B/B.
    fn knowledge() -> ConditionNames {
        let mut mf = Rating {
            base: 1700.0,
            pillars: HashMap::from([("engage".to_string(), 300.0)]),
            enemy_dive: -30.0,
            ..Default::default()
        };
        mf.vs.insert("Draven".into(), -90.0);
        mf.vs.insert("Ezreal".into(), 60.0);
        let mut yunara = rating(1700.0, 1850.0, 2000.0, 1250.0);
        yunara.supports.insert("Braum".into(), 300.0);
        yunara.enemy_tanks = 30.0;
        HashMap::from([(
            "bottom".to_string(),
            HashMap::from([
                ("Miss Fortune".to_string(), mf),
                ("Ashe".to_string(), rating(1800.0, 1550.0, 2000.0, 1850.0)),
                ("Yunara".to_string(), yunara),
                (
                    "Tristana".to_string(),
                    rating(1750.0, 1850.0, 1700.0, 1700.0),
                ),
            ]),
        )])
    }

    async fn strategy(pool: Vec<i32>) -> DraftPickStrategy {
        let prefs = Arc::new(ChampionPreferences::new());
        prefs.set_for_role("bottom", pool).await;
        let conds = Arc::new(PickConditions::new());
        let resolver: Arc<dyn ChampionResolverPort> = Arc::new(FakeResolver);
        conds.load(knowledge(), &resolver, false).await;
        DraftPickStrategy::new(prefs, conds, Arc::new(FakeTraits))
    }

    fn ally(position: &str, champion_id: i32) -> Ally {
        Ally {
            position: position.into(),
            champion_id,
        }
    }

    fn request(allies: Vec<Ally>, their_team: Vec<i32>) -> BanPickRequest {
        BanPickRequest {
            role: "bottom".into(),
            their_team,
            allies,
            queue_id: 420,
            ..Default::default()
        }
    }

    async fn pick(pool: Vec<i32>, r: BanPickRequest) -> i32 {
        strategy(pool).await.decide(&r).await.champion_id()
    }

    #[tokio::test]
    async fn an_engage_support_outweighs_enemy_dive() {
        // today's logic picked Ashe here: two divers outvoted Leona
        let r = request(vec![ally("utility", LEONA)], vec![ZED, CAMILLE]);
        assert_eq!(pick(vec![MF, ASHE], r).await, MF);
    }

    #[tokio::test]
    async fn an_enchanter_goes_ashe() {
        let r = request(vec![ally("utility", LULU)], vec![]);
        assert_eq!(pick(vec![MF, ASHE], r).await, ASHE);
    }

    #[tokio::test]
    async fn a_mage_goes_ashe() {
        let r = request(vec![ally("utility", LUX)], vec![]);
        assert_eq!(pick(vec![MF, ASHE], r).await, ASHE);
    }

    #[tokio::test]
    async fn the_pool_filters_the_best_rated() {
        let r = request(vec![ally("utility", LEONA)], vec![]);
        assert_eq!(pick(vec![MF, ASHE, TRIST], r.clone()).await, MF);
        assert_eq!(pick(vec![ASHE, TRIST], r).await, TRIST);
    }

    #[tokio::test]
    async fn an_unknown_support_goes_to_the_best_worst_case() {
        assert_eq!(pick(vec![MF, ASHE], request(vec![], vec![])).await, ASHE);
    }

    #[tokio::test]
    async fn an_unsure_guess_is_treated_as_unknown() {
        // 60% engage, 40% enchanter: not sure enough to pick MF
        let mut r = request(vec![], vec![]);
        r.support_history = vec![(LEONA, 6), (LULU, 4)];
        assert_eq!(pick(vec![MF, ASHE], r).await, ASHE);
    }

    #[tokio::test]
    async fn a_sure_guess_counts_as_known() {
        let mut r = request(vec![], vec![]);
        r.support_history = vec![(LEONA, 9), (LULU, 1)];
        assert_eq!(pick(vec![MF, ASHE], r).await, MF);
    }

    #[tokio::test]
    async fn a_predicted_support_is_not_their_hover() {
        let mut r = request(vec![ally("utility", LEONA)], vec![]);
        r.predicted.insert("utility".into());
        assert_eq!(pick(vec![MF, ASHE], r).await, ASHE);
    }

    #[tokio::test]
    async fn the_players_override_beats_the_hover() {
        let mut r = request(vec![ally("utility", LEONA)], vec![]);
        r.support_said = Some(Known {
            pillar: Pillar::Enchanter,
            source: Source::Manual,
        });
        assert_eq!(pick(vec![MF, ASHE], r).await, ASHE);
    }

    #[tokio::test]
    async fn chat_counts_when_there_is_no_hover() {
        let said = Some(Known {
            pillar: Pillar::Engage,
            source: Source::Chat,
        });
        let mut r = request(vec![], vec![]);
        r.support_said = said;
        assert_eq!(pick(vec![MF, ASHE], r).await, MF);
        // their hover is newer information than what they typed
        let mut r = request(vec![ally("utility", LULU)], vec![]);
        r.support_said = said;
        assert_eq!(pick(vec![MF, ASHE], r).await, ASHE);
    }

    #[tokio::test]
    async fn a_named_support_beats_its_pillar() {
        let s = strategy(vec![YUNARA, ASHE]).await;
        let c = s.conditions.get_for_role("bottom").await;
        assert_eq!(
            c[&YUNARA].with_support(Pillar::Enchanter, Some(BRAUM)),
            2000.0
        );
        assert_eq!(
            c[&YUNARA].with_support(Pillar::Enchanter, Some(LULU)),
            2000.0
        );
        assert_eq!(c[&YUNARA].with_support(Pillar::Other, Some(LUX)), 1250.0);
    }

    #[tokio::test]
    async fn adjustments_are_capped() {
        // Draven -90 and two divers -60: capped at -100, MF still beats Ashe's C with Leona
        let r = request(vec![ally("utility", LEONA)], vec![DRAVEN, ZED, CAMILLE]);
        assert_eq!(pick(vec![MF, ASHE], r).await, MF);
        let s = strategy(vec![MF]).await;
        let c = s.conditions.get_for_role("bottom").await;
        let e = s
            .enemies(&request(vec![], vec![DRAVEN, ZED, CAMILLE]))
            .await;
        assert_eq!(adjustment(&c[&MF], &e), -ADJUST_CAP);
    }

    #[tokio::test]
    async fn matchups_count_only_the_enemy_bot_lane() {
        let s = strategy(vec![MF]).await;
        let e = s.enemies(&request(vec![], vec![ZED, EZREAL, ORNN])).await;
        assert_eq!(e.lane, vec![EZREAL]);
        assert_eq!(e.dive, 1.0);
        assert_eq!(e.tanks, 1.0);
    }

    #[tokio::test]
    async fn ignored_ratings_pick_in_list_order() {
        let s = strategy(vec![MF, ASHE]).await;
        s.conditions.set_ignored(true);
        let r = request(vec![ally("utility", LULU)], vec![]);
        assert_eq!(s.decide(&r).await.champion_id(), MF);
    }

    #[tokio::test]
    async fn unrated_champions_rate_unrated_everywhere() {
        let r = request(vec![ally("utility", LULU)], vec![]);
        // 999 has no rating: 1500 against MF's unrated 1500, pool order decides
        assert_eq!(pick(vec![999, MF], r).await, 999);
    }

    #[tokio::test]
    async fn the_support_themselves_reads_unknown() {
        let s = strategy(vec![MF]).await;
        let mut r = request(vec![ally("utility", LEONA)], vec![]);
        r.role = "utility".into();
        assert_eq!(s.support_read(&r).await, SupportRead::Unknown);
    }

    #[tokio::test]
    async fn nothing_free_is_no_decision() {
        let mut r = request(vec![], vec![]);
        r.banned = vec![MF, ASHE];
        assert!(!strategy(vec![MF, ASHE]).await.decide(&r).await.has_choice());
    }

    #[tokio::test]
    async fn settings_replace_single_champions() {
        let c = PickConditions::new();
        let mine: ConditionNames = HashMap::from([(
            "bottom".to_string(),
            HashMap::from([("Ashe".to_string(), rating(1000.0, 1000.0, 1000.0, 1000.0))]),
        )]);
        c.resolve_from_names(mine, Arc::new(FakeResolver)).await;
        c.use_defaults(Arc::new(FakeResolver)).await;
        let bottom = c.get_for_role("bottom").await;
        assert_eq!(bottom[&ASHE].rating.base, 1000.0);
    }

    #[tokio::test]
    async fn the_bundled_ratings_pick_as_proposed() {
        let prefs = Arc::new(ChampionPreferences::new());
        prefs.set_for_role("bottom", vec![MF, ASHE]).await;
        let conds = Arc::new(PickConditions::new());
        conds.use_defaults(Arc::new(FakeResolver)).await;
        let s = DraftPickStrategy::new(prefs, conds, Arc::new(FakeTraits));
        let pick = |r: BanPickRequest| {
            let s = &s;
            async move { s.decide(&r).await.champion_id() }
        };
        // engage: MF, even into two divers; enchanter and mages: Ashe; unknown: Ashe
        let leona = request(vec![ally("utility", LEONA)], vec![ZED, CAMILLE]);
        assert_eq!(pick(leona).await, MF);
        assert_eq!(
            pick(request(vec![ally("utility", LULU)], vec![])).await,
            ASHE
        );
        assert_eq!(
            pick(request(vec![ally("utility", LUX)], vec![])).await,
            ASHE
        );
        assert_eq!(pick(request(vec![], vec![])).await, ASHE);
    }

    #[tokio::test]
    async fn evaluate_lists_the_whole_pool_and_marks_who_cant_be_picked() {
        let prefs = Arc::new(ChampionPreferences::new());
        prefs.set_for_role("bottom", vec![MF, ASHE]).await;
        let conds = Arc::new(PickConditions::new());
        conds.use_defaults(Arc::new(FakeResolver)).await;
        let s = DraftPickStrategy::new(prefs, conds, Arc::new(FakeTraits));
        let mut r = request(vec![ally("utility", LEONA)], vec![]);
        r.banned = vec![MF];
        let e = s.evaluate(&r).await;
        let ids: Vec<i32> = e.candidates.iter().map(|c| c.champion_id).collect();
        assert_eq!(ids, vec![MF, ASHE]);
        assert_eq!(e.candidates[0].unavailable, Some(Unavailable::Banned));
        assert!(e.candidates[0].score > e.candidates[1].score); // still scored
        assert_eq!(e.pick, Some(ASHE));
        let ashe = &e.candidates[1];
        assert_eq!(ashe.score, ashe.rating + ashe.adjust);
    }

    #[test]
    fn the_bundled_knowledge_parses() {
        let d = default_conditions();
        assert!(d.contains_key("bottom"));
    }

    #[test]
    fn a_missing_pillar_is_unrated() {
        assert_eq!(Rating::default().with(Pillar::Engage), UNRATED);
    }
}
