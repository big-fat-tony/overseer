use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use async_trait::async_trait;
use log::info;
use serde::Deserialize;

use crate::domain::champ_select::traits::{classify, Traits};
use crate::domain::ports::{ChampionResolverPort, ChampionTraitsPort, DataDragonApiPort};

#[derive(Debug, Deserialize)]
struct ChampionJsonData {
    #[serde(rename = "key")]
    key: String,
    name: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    stats: Option<ChampionStats>,
}

#[derive(Debug, Deserialize)]
struct ChampionStats {
    #[serde(default)]
    attackrange: f64,
}

/// Champion (name, id) pairs, cached after the first lookup.
type ChampionList = Vec<(String, i32)>;

pub struct DataDragonChampionResolver {
    api: Arc<dyn DataDragonApiPort>,
    version: Arc<RwLock<Option<String>>>,
    name_to_id: Arc<RwLock<HashMap<String, i32>>>,
    id_to_name: Arc<RwLock<HashMap<i32, String>>>,
    champions_cache: Arc<RwLock<Option<ChampionList>>>,
    /// Champion id -> Data Dragon tags, filled with the champion list.
    tags: Arc<RwLock<HashMap<i32, Vec<String>>>>,
    /// Champion id -> base attack range, filled with the champion list.
    ranges: Arc<RwLock<HashMap<i32, u32>>>,
}

impl Clone for DataDragonChampionResolver {
    fn clone(&self) -> Self {
        Self {
            api: Arc::clone(&self.api),
            version: Arc::clone(&self.version),
            name_to_id: Arc::clone(&self.name_to_id),
            id_to_name: Arc::clone(&self.id_to_name),
            champions_cache: Arc::clone(&self.champions_cache),
            tags: Arc::clone(&self.tags),
            ranges: Arc::clone(&self.ranges),
        }
    }
}

impl DataDragonChampionResolver {
    pub fn new(api: Arc<dyn DataDragonApiPort>) -> Self {
        Self {
            api,
            version: Arc::new(RwLock::new(None)),
            name_to_id: Arc::new(RwLock::new(HashMap::new())),
            id_to_name: Arc::new(RwLock::new(HashMap::new())),
            champions_cache: Arc::new(RwLock::new(None)),
            tags: Arc::new(RwLock::new(HashMap::new())),
            ranges: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    async fn ensure_version(&self) -> String {
        {
            let guard = self.version.read().await;
            if let Some(v) = &*guard {
                return v.clone();
            }
        }

        let versions = self.api.get_versions().await.unwrap_or_else(|e| {
            info!("⚠️ Failed to fetch versions: {}", e);
            vec!["latest".into()]
        });

        let version = versions.first().cloned().unwrap_or_else(|| "latest".into());

        let mut guard = self.version.write().await;
        *guard = Some(version.clone());

        version
    }

    pub(crate) async fn fetch_champions_once(&self) -> Vec<(String, i32)> {
        {
            let guard = self.champions_cache.read().await;
            if let Some(data) = &*guard {
                return data.clone();
            }
        }

        let version = self.ensure_version().await;

        let json = match self.api.get_champions_json(&version).await {
            Ok(v) => v,
            Err(e) => {
                info!("⚠️ Failed to fetch champions.json: {}", e);
                return vec![];
            }
        };

        let mut output = Vec::new();
        let mut tags = HashMap::new();
        let mut ranges = HashMap::new();

        let Some(map) = json.get("data").and_then(|v| v.as_object()) else {
            info!("⚠️ champions.json missing `data` field");
            return output;
        };

        for champ_info in map.values() {
            let parsed: ChampionJsonData = match serde_json::from_value(champ_info.clone()) {
                Ok(v) => v,
                Err(e) => {
                    info!("⚠️ Failed to parse champion entry: {}", e);
                    continue;
                }
            };

            let id = match parsed.key.parse::<i32>() {
                Ok(v) => v,
                Err(e) => {
                    info!("⚠️ Invalid champion key {}: {}", parsed.key, e);
                    continue;
                }
            };

            if let Some(r) = parsed.stats.as_ref().map(|s| s.attackrange.round() as u32) {
                ranges.insert(id, r);
            }
            tags.insert(id, parsed.tags);
            output.push((parsed.name, id));
        }
        *self.tags.write().await = tags;
        *self.ranges.write().await = ranges;

        let mut guard = self.champions_cache.write().await;
        *guard = Some(output.clone());

        output
    }
}

#[async_trait]
impl ChampionResolverPort for DataDragonChampionResolver {
    async fn refresh_cache(&self) {
        let champs = self.fetch_champions_once().await;

        let mut n2i = self.name_to_id.write().await;
        let mut i2n = self.id_to_name.write().await;

        n2i.clear();
        i2n.clear();

        for (name, id) in champs {
            n2i.insert(name.to_lowercase(), id);
            i2n.insert(id, name);
        }
    }

    async fn resolve_id(&self, name: &str) -> Option<i32> {
        {
            let guard = self.name_to_id.read().await;
            if !guard.is_empty() {
                return guard.get(&name.to_lowercase()).cloned();
            }
        }

        self.refresh_cache().await;

        let guard = self.name_to_id.read().await;
        guard.get(&name.to_lowercase()).cloned()
    }

    async fn resolve_name(&self, champ_id: i32) -> Option<String> {
        {
            let guard = self.id_to_name.read().await;
            if !guard.is_empty() {
                return guard.get(&champ_id).cloned();
            }
        }

        self.refresh_cache().await;

        let guard = self.id_to_name.read().await;
        guard.get(&champ_id).cloned()
    }
}

#[async_trait]
impl ChampionTraitsPort for DataDragonChampionResolver {
    async fn traits(&self, champ_id: i32) -> Traits {
        if self.tags.read().await.is_empty() {
            self.fetch_champions_once().await;
        }
        let tags = self
            .tags
            .read()
            .await
            .get(&champ_id)
            .cloned()
            .unwrap_or_default();
        let name = self.resolve_name(champ_id).await.unwrap_or_default();
        let mut t = classify(&name, &tags);
        t.attack_range = self
            .ranges
            .read()
            .await
            .get(&champ_id)
            .copied()
            .unwrap_or(0);
        t
    }
}
