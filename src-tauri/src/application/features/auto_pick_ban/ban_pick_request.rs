use crate::application::features::auto_pick_ban::support_intel::Known;
use crate::domain::champ_select::models::ChampSelectSessionPayload;
use crate::domain::ports::LcuApiPort;
use std::collections::HashSet;

/// A teammate's champion, locked or hovered, and the position they were given.
#[derive(Debug, Clone, PartialEq)]
pub struct Ally {
    pub position: String,
    pub champion_id: i32,
}

#[derive(Debug, Clone, Default)]
pub struct BanPickRequest {
    pub role: String,
    pub banned: Vec<i32>,
    pub my_team: Vec<i32>,
    pub their_team: Vec<i32>,
    pub intended_picks: Vec<i32>,
    pub queue_id: i64,
    pub my_pick: Option<i32>,
    /// Champions the player may pick (owned or free this week). `None` when the client
    /// couldn't be asked; then nothing is filtered out.
    pub pickable: Option<HashSet<i32>>,
    /// Teammates other than the player who have a champion locked or hovered, plus guesses for
    /// the others (see `predicted`).
    pub allies: Vec<Ally>,
    /// The positions whose ally in `allies` is a guess from the lobby reveal, not a hover.
    pub predicted: HashSet<String>,
    /// What our support has played lately, as (champion id, games); empty when unknown.
    pub support_history: Vec<(i32, u32)>,
    /// Our support's pillar as the player set it in Overseer or the support said in chat.
    pub support_said: Option<Known>,
}

impl BanPickRequest {
    pub fn from_session(session: &ChampSelectSessionPayload, role: &str) -> Self {
        let mut banned = Vec::new();
        let mut intended = Vec::new();
        let mut my_team_locked = Vec::new();
        let mut their_team_locked = Vec::new();
        let mut my_pick = None;

        let my_team_ids: std::collections::HashSet<i64> =
            session.myTeam.iter().map(|p| p.cellId).collect();
        let enemy_team_ids: std::collections::HashSet<i64> =
            session.theirTeam.iter().map(|p| p.cellId).collect();

        for phase in &session.actions {
            for action in phase {
                if action.championId == 0 {
                    continue;
                }

                match action.action_type.as_str() {
                    "ban" => {
                        if action.completed {
                            banned.push(action.championId as i32);
                        }
                    }

                    "pick" => {
                        if action.actorCellId == session.localPlayerCellId {
                            my_pick = Some(action.championId as i32);
                        }

                        if action.completed {
                            if my_team_ids.contains(&action.actorCellId) {
                                my_team_locked.push(action.championId as i32);
                            } else if enemy_team_ids.contains(&action.actorCellId) {
                                their_team_locked.push(action.championId as i32);
                            }
                        } else if my_team_ids.contains(&action.actorCellId) {
                            // Only teammates' hovers: an enemy hover is no reason to spare it.
                            intended.push(action.championId as i32);
                        }
                    }

                    _ => {}
                }
            }
        }

        // Teammates' declared picks, in case the hover isn't on their pick action yet.
        for p in &session.myTeam {
            let cid = p.championPickIntent as i32;
            if cid != 0 && !intended.contains(&cid) && !my_team_locked.contains(&cid) {
                intended.push(cid);
            }
        }

        let allies = session
            .myTeam
            .iter()
            .filter(|p| p.cellId != session.localPlayerCellId)
            .filter_map(|p| {
                let cid = if p.championId != 0 {
                    p.championId
                } else {
                    p.championPickIntent
                };
                (cid != 0).then(|| Ally {
                    position: p
                        .assignedPosition
                        .clone()
                        .unwrap_or_default()
                        .to_lowercase(),
                    champion_id: cid as i32,
                })
            })
            .collect();

        Self {
            role: role.to_string(),
            banned,
            my_team: my_team_locked,
            their_team: their_team_locked,
            intended_picks: intended,
            queue_id: session.queueId,
            my_pick,
            pickable: None,
            allies,
            predicted: HashSet::new(),
            support_history: Vec::new(),
            support_said: None,
        }
    }

    /// Adds what the player set in Overseer or the support said in chat about their pillar.
    pub fn with_support_said(mut self) -> Self {
        self.support_said = crate::application::features::auto_pick_ban::support_intel::known();
        self
    }

    /// Adds a guessed champion for each teammate who hasn't hovered one, so the pick can plan
    /// around what they will probably play.
    pub fn with_predicted(
        mut self,
        session: &ChampSelectSessionPayload,
        predictor: &dyn crate::domain::ports::AllyPredictionPort,
    ) -> Self {
        let taken: HashSet<i32> = self
            .banned
            .iter()
            .chain(&self.my_team)
            .chain(&self.their_team)
            .chain(&self.intended_picks)
            .copied()
            .collect();
        let predicted = predictor.predict(session, &taken);
        for p in predicted {
            if !self.allies.iter().any(|a| a.position == p.position) {
                log::info!(
                    "[BanPickRequest] Predicting champion {} for our {} (lobby reveal)",
                    p.champion_id,
                    p.position
                );
                self.predicted.insert(p.position.clone());
                self.allies.push(p);
            }
        }
        self.support_history = predictor.support_history(session);
        self
    }

    /// Asks the client which champions the player can pick right now.
    pub async fn with_pickable(mut self, api: &dyn LcuApiPort) -> Self {
        self.pickable = match api.get("/lol-champ-select/v1/pickable-champion-ids").await {
            Ok(v) => serde_json::from_value::<Vec<i32>>(v)
                .ok()
                .map(|ids| ids.into_iter().collect()),
            Err(e) => {
                log::warn!("[BanPickRequest] Could not read pickable champions: {e}");
                None
            }
        };
        self
    }

    pub fn can_pick(&self, champion_id: i32) -> bool {
        self.pickable
            .as_ref()
            .is_none_or(|ids| ids.contains(&champion_id))
    }

    /// Owned, not banned, and not locked by anyone.
    pub fn is_free(&self, champion_id: i32) -> bool {
        self.can_pick(champion_id)
            && !self.banned.contains(&champion_id)
            && !self.their_team.contains(&champion_id)
            && !self.my_team.contains(&champion_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ME: i64 = 2;
    const ALLY: i64 = 1;
    const ENEMY: i64 = 7;

    fn pick(id: i64, actor: i64, champ: i64, completed: bool) -> serde_json::Value {
        json!({ "id": id, "actorCellId": actor, "championId": champ,
                "completed": completed, "isInProgress": false, "type": "pick" })
    }

    fn session(actions: Vec<serde_json::Value>, ally_intent: i64) -> ChampSelectSessionPayload {
        serde_json::from_value(json!({
            "actions": [actions],
            "myTeam": [
                { "cellId": ALLY, "championId": 0, "assignedPosition": "jungle",
                  "championPickIntent": ally_intent },
                { "cellId": ME, "championId": 0, "assignedPosition": "bottom" }
            ],
            "theirTeam": [ { "cellId": ENEMY, "championId": 0 } ],
            "localPlayerCellId": ME,
            "queueId": 420,
            "timer": { "phase": "BAN_PICK" }
        }))
        .unwrap()
    }

    #[test]
    fn ally_hover_on_pick_action_is_intended() {
        let s = session(vec![pick(1, ALLY, 64, false)], 0);
        assert_eq!(
            BanPickRequest::from_session(&s, "bottom").intended_picks,
            vec![64]
        );
    }

    #[test]
    fn ally_declared_intent_is_intended() {
        let s = session(vec![pick(1, ALLY, 0, false)], 64);
        assert_eq!(
            BanPickRequest::from_session(&s, "bottom").intended_picks,
            vec![64]
        );
    }

    #[test]
    fn intent_and_action_hover_are_not_duplicated() {
        let s = session(vec![pick(1, ALLY, 64, false)], 64);
        assert_eq!(
            BanPickRequest::from_session(&s, "bottom").intended_picks,
            vec![64]
        );
    }

    #[test]
    fn enemy_hover_is_not_intended() {
        let s = session(vec![pick(1, ENEMY, 64, false)], 0);
        assert!(BanPickRequest::from_session(&s, "bottom")
            .intended_picks
            .is_empty());
    }

    #[test]
    fn locked_ally_pick_is_not_intended() {
        let s = session(vec![pick(1, ALLY, 64, true)], 64);
        let r = BanPickRequest::from_session(&s, "bottom");
        assert!(r.intended_picks.is_empty());
        assert_eq!(r.my_team, vec![64]);
    }

    #[test]
    fn allies_carry_position_and_their_locked_or_hovered_champion() {
        let s = session(vec![pick(1, ALLY, 0, false)], 89);
        assert_eq!(
            BanPickRequest::from_session(&s, "bottom").allies,
            vec![Ally {
                position: "jungle".into(),
                champion_id: 89
            }]
        );
    }

    #[test]
    fn allies_without_a_champion_and_the_player_are_left_out() {
        let s = session(vec![], 0);
        assert!(BanPickRequest::from_session(&s, "bottom").allies.is_empty());
    }

    struct Guess(Vec<Ally>);
    impl crate::domain::ports::AllyPredictionPort for Guess {
        fn predict(&self, _: &ChampSelectSessionPayload, taken: &HashSet<i32>) -> Vec<Ally> {
            self.0
                .iter()
                .filter(|a| !taken.contains(&a.champion_id))
                .cloned()
                .collect()
        }
    }

    #[test]
    fn a_guess_fills_in_a_teammate_without_a_hover_only() {
        let guess = Guess(vec![
            Ally {
                position: "jungle".into(),
                champion_id: 64,
            },
            Ally {
                position: "utility".into(),
                champion_id: 89,
            },
        ]);
        // the jungler hovers Amumu: that beats the guess
        let s = session(vec![], 32);
        let r = BanPickRequest::from_session(&s, "bottom").with_predicted(&s, &guess);
        assert_eq!(
            r.allies,
            vec![
                Ally {
                    position: "jungle".into(),
                    champion_id: 32
                },
                Ally {
                    position: "utility".into(),
                    champion_id: 89
                },
            ]
        );
    }

    #[test]
    fn own_hover_is_my_pick() {
        let s = session(vec![pick(2, ME, 21, false)], 0);
        let r = BanPickRequest::from_session(&s, "bottom");
        assert_eq!(r.my_pick, Some(21));
        assert_eq!(r.intended_picks, vec![21]);
    }
}
