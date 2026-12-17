use crate::domain::item_build::{merge_into_client_sets, ItemBuild};
use crate::domain::ports::LcuApiPort;
use crate::domain::summoner_spells::arrange;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tauri::Wry;
use tauri_plugin_store::Store;

const STORE_KEY: &str = "item_builds";

pub struct ItemBuildManager {
    store: Arc<Store<Wry>>,
    /// What was last written to the client, so repeated champ-select events don't re-write it.
    last_applied: Mutex<Option<String>>,
    /// The spell pair last chosen per game. Spells are only set again when this changes,
    /// so a manual change in champ select isn't undone on the next update.
    last_spells: Mutex<Option<(i64, [i32; 2])>>,
}

/// What the spell logic needs from a champ select session.
pub struct SpellContext {
    pub game_id: i64,
    pub enemy_names: Vec<String>,
    /// Teammates' champions, locked or hovered.
    pub ally_names: Vec<String>,
    pub current: [i32; 2],
}

impl ItemBuildManager {
    pub fn new(store: Arc<Store<Wry>>) -> Self {
        Self {
            store,
            last_applied: Mutex::new(None),
            last_spells: Mutex::new(None),
        }
    }

    pub fn list(&self) -> Vec<ItemBuild> {
        self.store
            .get(STORE_KEY)
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect()
    }

    fn save_all(&self, builds: Vec<ItemBuild>) -> Result<(), String> {
        let json = serde_json::to_value(builds).map_err(|e| e.to_string())?;
        self.store.set(STORE_KEY, json);
        Ok(())
    }

    pub fn save(&self, build: ItemBuild) -> Result<(), String> {
        let mut builds = self.list();
        match builds.iter_mut().find(|b| b.id == build.id) {
            Some(existing) => *existing = build,
            None => builds.push(build),
        }
        self.save_all(builds)
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        let builds = self.list().into_iter().filter(|b| b.id != id).collect();
        self.save_all(builds)
    }

    /// A build for this champion in this role wins; otherwise one with no role set.
    pub fn find_best(&self, champion: &str, role: &str) -> Option<ItemBuild> {
        let for_champ: Vec<ItemBuild> = self
            .list()
            .into_iter()
            .filter(|b| b.champions.iter().any(|c| c == champion))
            .collect();

        for_champ
            .iter()
            .find(|b| {
                b.role
                    .as_deref()
                    .map(|r| r.eq_ignore_ascii_case(role))
                    .unwrap_or(false)
            })
            .or_else(|| for_champ.iter().find(|b| b.role.is_none()))
            .cloned()
    }

    pub async fn apply_for_champion(
        &self,
        champion: &str,
        champion_id: i32,
        role: &str,
        api: &dyn LcuApiPort,
    ) {
        let Some(build) = self.find_best(champion, role) else {
            log::info!("ItemSets: no item build for {champion} ({role})");
            return;
        };

        let key = format!(
            "{champion_id}|{}",
            serde_json::to_string(&build).unwrap_or_default()
        );
        if self.last_applied.lock().unwrap().as_deref() == Some(key.as_str()) {
            return;
        }

        match Self::write_to_client(&build, champion_id, api).await {
            Ok(()) => {
                log::info!("ItemSets: applied '{}' for {champion} ({role})", build.name);
                *self.last_applied.lock().unwrap() = Some(key);
            }
            Err(e) => log::error!("ItemSets: could not apply '{}': {e}", build.name),
        }
    }

    pub async fn apply_spells(
        &self,
        champion: &str,
        role: &str,
        ctx: SpellContext,
        api: &dyn LcuApiPort,
    ) {
        let Some(plan) = self
            .find_best(champion, role)
            .and_then(|b| b.summoner_spells)
        else {
            return;
        };
        let Some(wanted) = plan.decide(&ctx.enemy_names, &ctx.ally_names) else {
            log::warn!("ItemSets: summoner spells for {champion} are not a valid pair");
            return;
        };

        {
            let mut last = self.last_spells.lock().unwrap();
            if *last == Some((ctx.game_id, wanted)) {
                return;
            }
            *last = Some((ctx.game_id, wanted));
        }

        let slots = arrange(wanted, ctx.current);
        if slots == ctx.current {
            return;
        }

        let body = serde_json::json!({ "spell1Id": slots[0], "spell2Id": slots[1] });
        match api
            .patch("/lol-champ-select/v1/session/my-selection", Some(&body))
            .await
        {
            Ok(_) => log::info!(
                "ItemSets: summoner spells {:?} for {champion} vs {:?} with {:?}",
                slots,
                ctx.enemy_names,
                ctx.ally_names
            ),
            Err(e) => {
                log::error!("ItemSets: could not set summoner spells: {e}");
                // Let the next session update try again.
                *self.last_spells.lock().unwrap() = None;
            }
        }
    }

    async fn write_to_client(
        build: &ItemBuild,
        champion_id: i32,
        api: &dyn LcuApiPort,
    ) -> anyhow::Result<()> {
        let summoner = api.get("/lol-summoner/v1/current-summoner").await?;
        let summoner_id = summoner
            .get("summonerId")
            .and_then(Value::as_u64)
            .ok_or_else(|| anyhow::anyhow!("current summoner has no summonerId"))?;

        let path = format!("/lol-item-sets/v1/item-sets/{summoner_id}/sets");
        let current = api.get(&path).await?;
        let updated = merge_into_client_sets(&current, build, champion_id);
        api.put(&path, Some(&updated)).await?;
        Ok(())
    }
}
