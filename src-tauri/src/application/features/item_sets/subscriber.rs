use crate::application::features::rune_picker::request::RunePickRequest;
use crate::domain::events::{EventType, LeagueEvent};
use crate::domain::item_build_manager::{ItemBuildManager, SpellContext};
use crate::domain::ports::{ChampionResolverPort, LcuApiPort, LeagueEventSubscriber};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;
use tokio::task;

/// Writes the matching item build into the client once the player has a champion in champ select.
pub struct ItemSetsSubscriber {
    api: Arc<dyn LcuApiPort>,
    builds: Arc<ItemBuildManager>,
    resolver: Arc<dyn ChampionResolverPort>,
}

impl ItemSetsSubscriber {
    pub fn new(
        api: Arc<dyn LcuApiPort>,
        builds: Arc<ItemBuildManager>,
        resolver: Arc<dyn ChampionResolverPort>,
    ) -> Arc<Self> {
        Arc::new(Self {
            api,
            builds,
            resolver,
        })
    }
}

impl LeagueEventSubscriber for ItemSetsSubscriber {
    fn on_event(&self, event: &LeagueEvent) {
        if event.event_type != EventType::ChampSelectSession {
            return;
        }

        let session = event.data.clone();
        let phase = session
            .get("timer")
            .and_then(|v| v.get("phase"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if phase == "PLANNING" {
            return;
        }

        let api = self.api.clone();
        let builds = self.builds.clone();
        let resolver = self.resolver.clone();

        task::spawn(async move {
            let Some(req) = RunePickRequest::from_session(&session, resolver.as_ref()).await else {
                return;
            };
            builds
                .apply_for_champion(&req.champion_name, req.champion_id, &req.role, api.as_ref())
                .await;

            let mut enemy_names = Vec::new();
            for id in enemy_champion_ids(&session) {
                if let Some(name) = resolver.resolve_name(id).await {
                    enemy_names.push(name);
                }
            }

            let ctx = SpellContext {
                game_id: session.get("gameId").and_then(Value::as_i64).unwrap_or(0),
                enemy_names,
                current: local_spells(&session),
            };
            builds
                .apply_spells(&req.champion_name, &req.role, ctx, api.as_ref())
                .await;
        });
    }
}

/// Enemy champions that are locked in (hovers aren't shown to the other team anyway).
fn enemy_champion_ids(session: &Value) -> Vec<i32> {
    let their_team = session.get("theirTeam").and_then(Value::as_array);
    let enemy_cells: HashSet<i64> = their_team
        .into_iter()
        .flatten()
        .filter_map(|p| p.get("cellId").and_then(Value::as_i64))
        .collect();

    let from_team = their_team
        .into_iter()
        .flatten()
        .filter_map(|p| p.get("championId").and_then(Value::as_i64));

    let from_actions = session
        .get("actions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_array)
        .flatten()
        .filter(|a| {
            a.get("type").and_then(Value::as_str) == Some("pick")
                && a.get("completed").and_then(Value::as_bool) == Some(true)
                && a.get("actorCellId")
                    .and_then(Value::as_i64)
                    .is_some_and(|c| enemy_cells.contains(&c))
        })
        .filter_map(|a| a.get("championId").and_then(Value::as_i64));

    let mut ids: Vec<i32> = from_team
        .chain(from_actions)
        .filter(|&id| id > 0)
        .map(|id| id as i32)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn local_spells(session: &Value) -> [i32; 2] {
    let cell = session.get("localPlayerCellId").and_then(Value::as_i64);
    let me = session
        .get("myTeam")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|p| p.get("cellId").and_then(Value::as_i64) == cell);
    let spell = |k: &str| {
        me.and_then(|p| p.get(k))
            .and_then(Value::as_i64)
            .unwrap_or(0) as i32
    };
    [spell("spell1Id"), spell("spell2Id")]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_enemy_locks_and_own_spells() {
        let session = json!({
            "gameId": 7,
            "localPlayerCellId": 2,
            "myTeam": [
                { "cellId": 1, "championId": 0, "spell1Id": 14, "spell2Id": 4 },
                { "cellId": 2, "championId": 804, "spell1Id": 7, "spell2Id": 4 }
            ],
            "theirTeam": [
                { "cellId": 5, "championId": 89 },
                { "cellId": 6, "championId": 0 },
                { "cellId": 7, "championId": 0 }
            ],
            "actions": [[
                { "actorCellId": 6, "championId": 238, "completed": true, "type": "pick" },
                { "actorCellId": 7, "championId": 84, "completed": false, "type": "pick" },
                { "actorCellId": 6, "championId": 157, "completed": true, "type": "ban" },
                { "actorCellId": 1, "championId": 22, "completed": true, "type": "pick" }
            ]]
        });

        assert_eq!(enemy_champion_ids(&session), vec![89, 238]);
        assert_eq!(local_spells(&session), [7, 4]);
    }
}
