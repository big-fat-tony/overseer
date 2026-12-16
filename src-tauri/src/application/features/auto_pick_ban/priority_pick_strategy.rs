use crate::application::features::auto_pick_ban::ban_pick_request::BanPickRequest;
use crate::application::features::auto_pick_ban::champion_preferences::ChampionPreferences;
use crate::domain::champ_select::decision::{choose, no_decision, Decision};
use crate::domain::ports::PickingStrategy;
use log::{info, warn};
use std::sync::Arc;

pub struct PriorityPickStrategy {
    prefs: Arc<ChampionPreferences>,
}

impl PriorityPickStrategy {
    pub fn new(prefs: Arc<ChampionPreferences>) -> Self {
        Self { prefs }
    }
}

#[async_trait::async_trait]
impl PickingStrategy for PriorityPickStrategy {
    async fn decide(&self, request: &BanPickRequest) -> Decision {
        info!("[PriorityPickStrategy] Picking from request={:?}", request);

        let role_prefs = self.prefs.get_for_role(&request.role).await;
        info!(
            "[PriorityPickStrategy] Role={}, Prefs={:?}",
            request.role, role_prefs
        );
        info!(
            "[PriorityPickStrategy] Banned={:?}, TheirTeam={:?}, MyTeam={:?}",
            request.banned, request.their_team, request.my_team
        );

        for cid in role_prefs {
            // Match Python: if your current pick equals the target, return it
            if let Some(my) = request.my_pick {
                if my == cid {
                    return choose(cid);
                }
            }

            info!("[PriorityPickStrategy] Checking champion_id={cid}");

            if !request.can_pick(cid) {
                info!("[PriorityPickStrategy] Skipping {cid} (not owned / not pickable)");
                continue;
            }

            if request.banned.contains(&cid) {
                info!("[PriorityPickStrategy] Skipping {cid} (banned)");
                continue;
            }

            if request.their_team.contains(&cid) {
                info!("[PriorityPickStrategy] Skipping {cid} (enemy picked)");
                continue;
            }

            if request.my_team.contains(&cid) {
                info!("[PriorityPickStrategy] Skipping {cid} (ally picked)");
                continue;
            }

            info!("[PriorityPickStrategy] ✔ Decided to pick champion_id={cid}");
            return choose(cid);
        }

        warn!(
            "[PriorityPickStrategy] ⚠ No valid champion found for role={}",
            request.role
        );

        no_decision()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(pickable: Option<Vec<i32>>) -> BanPickRequest {
        BanPickRequest {
            role: "top".into(),
            banned: vec![],
            my_team: vec![],
            their_team: vec![],
            intended_picks: vec![],
            queue_id: 420,
            my_pick: None,
            pickable: pickable.map(|v| v.into_iter().collect()),
        }
    }

    async fn strategy(prefs: Vec<i32>) -> PriorityPickStrategy {
        let p = Arc::new(ChampionPreferences::new());
        p.set_for_role("top", prefs).await;
        PriorityPickStrategy::new(p)
    }

    #[tokio::test]
    async fn skips_champions_the_player_does_not_own() {
        let s = strategy(vec![266, 122, 86]).await;
        let d = s.decide(&request(Some(vec![122, 86]))).await;
        assert_eq!(d.champion_id(), 122);
    }

    #[tokio::test]
    async fn no_decision_when_none_are_owned() {
        let s = strategy(vec![266]).await;
        assert!(!s.decide(&request(Some(vec![122]))).await.has_choice());
    }

    #[tokio::test]
    async fn unknown_pickable_list_filters_nothing() {
        let s = strategy(vec![266, 122]).await;
        assert_eq!(s.decide(&request(None)).await.champion_id(), 266);
    }
}
