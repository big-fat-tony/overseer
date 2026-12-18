use crate::application::features::auto_pick_ban::ban_pick_request::BanPickRequest;
use crate::application::features::auto_pick_ban::champion_preferences::ChampionPreferences;
use crate::domain::champ_select::ban_preferences::BanPreferences;
use crate::domain::champ_select::decision::{choose, no_decision, Decision};
use crate::domain::ports::{BanStrategy, PickingStrategy};
use async_trait::async_trait;
use log::{info, warn};
use std::sync::Arc;

/// Bans for the champion the player is going to play first, then the role's bans. Never a
/// champion of the player's own pool for the role: it is the fallback if the planned pick is
/// taken, and banning it would do the enemy's snipe for them.
pub struct PriorityBanStrategy {
    prefs: Arc<BanPreferences>,
    picks: Arc<dyn PickingStrategy>,
    pool: Arc<ChampionPreferences>,
}

impl PriorityBanStrategy {
    pub fn new(
        prefs: Arc<BanPreferences>,
        picks: Arc<dyn PickingStrategy>,
        pool: Arc<ChampionPreferences>,
    ) -> Self {
        Self { prefs, picks, pool }
    }

    /// The hovered champion, or else the one the pick strategy would pick now.
    async fn planned_pick(&self, request: &BanPickRequest) -> Option<i32> {
        if let Some(my) = request.my_pick {
            return Some(my);
        }
        let d = self.picks.decide(request).await;
        d.has_choice().then(|| d.champion_id())
    }
}

#[async_trait]
impl BanStrategy for PriorityBanStrategy {
    async fn decide(&self, request: &BanPickRequest) -> Decision {
        info!("[PriorityBanStrategy] Deciding ban from {:?}", request);

        let planned = self.planned_pick(request).await;
        let mut candidates = match planned {
            Some(p) => self.prefs.get_for_pick(&request.role, p).await,
            None => Vec::new(),
        };
        for cid in self.prefs.get_for_role(&request.role).await {
            if !candidates.contains(&cid) {
                candidates.push(cid);
            }
        }

        info!(
            "[PriorityBanStrategy] Role={}, PlannedPick={:?}, Candidates={:?}",
            request.role, planned, candidates
        );

        let pool = self.pool.get_for_role(&request.role).await;
        for cid in candidates {
            if Some(cid) == planned {
                info!("[PriorityBanStrategy] Skipping {cid} (our own pick)");
                continue;
            }

            if pool.contains(&cid) {
                info!("[PriorityBanStrategy] Skipping {cid} (in our pool)");
                continue;
            }

            if request.banned.contains(&cid) {
                info!("[PriorityBanStrategy] Skipping {cid} (already banned)");
                continue;
            }

            if request.intended_picks.contains(&cid) {
                info!("[PriorityBanStrategy] Skipping {cid} (ally using)");
                continue;
            }

            info!("[PriorityBanStrategy] ✔ Decided to ban champion_id={cid}");
            return choose(cid);
        }

        warn!(
            "[PriorityBanStrategy] ⚠ No valid ban target found for role={}",
            request.role
        );

        no_decision()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::features::auto_pick_ban::champion_preferences::ChampionPreferences;
    use crate::application::features::auto_pick_ban::draft_pick_strategy::{
        DraftPickStrategy, PickConditions,
    };
    use crate::domain::champ_select::traits::Traits;
    use crate::domain::ports::ChampionTraitsPort;

    struct NoTraits;

    #[async_trait]
    impl ChampionTraitsPort for NoTraits {
        async fn traits(&self, _: i32) -> Traits {
            Traits::default()
        }
    }

    const ASHE: i32 = 22;
    const YUNARA: i32 = 804;
    const MF: i32 = 21;
    const KALISTA: i32 = 429;
    const DRAVEN: i32 = 119;

    fn request(my_pick: Option<i32>, banned: Vec<i32>) -> BanPickRequest {
        with_ally_hovers(my_pick, banned, vec![])
    }

    fn with_ally_hovers(
        my_pick: Option<i32>,
        banned: Vec<i32>,
        ally_hovers: Vec<i32>,
    ) -> BanPickRequest {
        BanPickRequest {
            role: "bottom".into(),
            banned,
            my_team: vec![],
            their_team: vec![],
            intended_picks: my_pick.into_iter().chain(ally_hovers).collect(),
            queue_id: 420,
            my_pick,
            pickable: None,
            allies: vec![],
            ..Default::default()
        }
    }

    async fn strategy() -> PriorityBanStrategy {
        let picks = Arc::new(ChampionPreferences::new());
        picks.set_for_role("bottom", vec![ASHE, YUNARA]).await;
        let bans = Arc::new(BanPreferences::new());
        bans.set_for_role("bottom", vec![MF, KALISTA]).await;
        bans.set_for_pick("bottom", YUNARA, vec![DRAVEN]).await;
        let strategy = DraftPickStrategy::new(
            picks.clone(),
            Arc::new(PickConditions::new()),
            Arc::new(NoTraits),
        );
        PriorityBanStrategy::new(bans, Arc::new(strategy), picks)
    }

    #[tokio::test]
    async fn hovered_pick_bans_come_first() {
        let d = strategy()
            .await
            .decide(&request(Some(YUNARA), vec![]))
            .await;
        assert_eq!(d.champion_id(), DRAVEN);
    }

    #[tokio::test]
    async fn pick_without_its_own_bans_uses_role_bans() {
        let d = strategy().await.decide(&request(Some(ASHE), vec![])).await;
        assert_eq!(d.champion_id(), MF);
    }

    #[tokio::test]
    async fn never_bans_a_champion_from_our_pool() {
        // MF in the pool: playing Ashe, the role's MF ban is skipped for Kalista
        let s = strategy().await;
        s.pool.set_for_role("bottom", vec![MF, ASHE, YUNARA]).await;
        let d = s.decide(&request(Some(ASHE), vec![])).await;
        assert_eq!(d.champion_id(), KALISTA);
    }

    #[tokio::test]
    async fn without_a_hover_the_planned_pick_decides() {
        // Ashe is banned, so the pick strategy would take Yunara.
        let d = strategy().await.decide(&request(None, vec![ASHE])).await;
        assert_eq!(d.champion_id(), DRAVEN);
    }

    #[tokio::test]
    async fn falls_back_to_role_bans_when_pick_bans_are_taken() {
        let d = strategy()
            .await
            .decide(&request(Some(YUNARA), vec![DRAVEN]))
            .await;
        assert_eq!(d.champion_id(), MF);
    }

    #[tokio::test]
    async fn never_bans_our_own_pick() {
        let d = strategy().await.decide(&request(Some(MF), vec![])).await;
        assert_eq!(d.champion_id(), KALISTA);
    }

    #[tokio::test]
    async fn skips_a_ban_an_ally_is_hovering() {
        // Yunara's own ban (Draven) is hovered by a teammate: fall back to the role bans.
        let d = strategy()
            .await
            .decide(&with_ally_hovers(Some(YUNARA), vec![], vec![DRAVEN]))
            .await;
        assert_eq!(d.champion_id(), MF);
    }

    #[tokio::test]
    async fn no_ban_when_allies_hover_every_candidate() {
        let d = strategy()
            .await
            .decide(&with_ally_hovers(
                Some(YUNARA),
                vec![],
                vec![DRAVEN, MF, KALISTA],
            ))
            .await;
        assert!(!d.has_choice());
    }
}
