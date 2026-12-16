use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::domain::ports::ChampionResolverPort;
use log::info;

/// Ban lists per role, plus optional ban lists per role and planned pick.
pub struct BanPreferences {
    data: RwLock<HashMap<String, Vec<i32>>>,
    /// role -> picked champion id -> bans to try first when playing that champion.
    by_pick: RwLock<HashMap<String, HashMap<i32, Vec<i32>>>>,
}

impl BanPreferences {
    pub fn new() -> Self {
        Self {
            data: RwLock::new(HashMap::new()),
            by_pick: RwLock::new(HashMap::new()),
        }
    }

    pub async fn get_for_role(&self, role: &str) -> Vec<i32> {
        let guard = self.data.read().await;
        guard.get(&role.to_lowercase()).cloned().unwrap_or_default()
    }

    /// Bans set for this pick in this role; empty when none are set.
    pub async fn get_for_pick(&self, role: &str, pick: i32) -> Vec<i32> {
        let guard = self.by_pick.read().await;
        guard
            .get(&role.to_lowercase())
            .and_then(|m| m.get(&pick))
            .cloned()
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub async fn set_for_role(&self, role: &str, ids: Vec<i32>) {
        self.data.write().await.insert(role.to_lowercase(), ids);
    }

    #[cfg(test)]
    pub async fn set_for_pick(&self, role: &str, pick: i32, ids: Vec<i32>) {
        self.by_pick
            .write()
            .await
            .entry(role.to_lowercase())
            .or_default()
            .insert(pick, ids);
    }

    async fn resolve_names(
        names: Vec<String>,
        resolver: &Arc<dyn ChampionResolverPort>,
    ) -> Vec<i32> {
        let mut ids = Vec::new();
        for name in names {
            if let Some(id) = resolver.resolve_id(&name).await {
                ids.push(id);
            } else {
                info!("Unknown champion in ban preferences: {}", name);
            }
        }
        ids
    }

    pub async fn resolve_from_names(
        &self,
        role_to_names: HashMap<String, Vec<String>>,
        resolver: Arc<dyn ChampionResolverPort>,
    ) {
        let mut resolved: HashMap<String, Vec<i32>> = HashMap::new();

        for (role, names) in role_to_names {
            let ids = Self::resolve_names(names, &resolver).await;
            resolved.insert(role.to_lowercase(), ids);
        }

        let mut guard = self.data.write().await;
        *guard = resolved;
    }

    /// `role -> pick name -> ban names`, as the settings page stores it.
    pub async fn resolve_by_pick_from_names(
        &self,
        role_to_picks: HashMap<String, HashMap<String, Vec<String>>>,
        resolver: Arc<dyn ChampionResolverPort>,
    ) {
        let mut resolved: HashMap<String, HashMap<i32, Vec<i32>>> = HashMap::new();

        for (role, picks) in role_to_picks {
            let mut per_pick = HashMap::new();
            for (pick, bans) in picks {
                let Some(pick_id) = resolver.resolve_id(&pick).await else {
                    info!("Unknown pick in ban preferences: {}", pick);
                    continue;
                };
                per_pick.insert(pick_id, Self::resolve_names(bans, &resolver).await);
            }
            resolved.insert(role.to_lowercase(), per_pick);
        }

        let mut guard = self.by_pick.write().await;
        *guard = resolved;
    }
}
