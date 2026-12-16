use crate::domain::ports::DataDragonApiPort;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::OnceCell;

#[derive(Debug, Clone, Serialize)]
pub struct CatalogItem {
    pub id: String,
    pub name: String,
    pub gold: i64,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemCatalogData {
    /// The Data Dragon patch the items (and their icons) come from.
    pub version: String,
    pub items: Vec<CatalogItem>,
    /// Finished items (legendaries: nothing builds out of them), every id, so ids from a match
    /// timeline can be looked up.
    pub finished: Vec<CatalogItem>,
}

/// Summoner's Rift shop items from the latest Data Dragon patch, fetched once per run.
pub struct ItemCatalog {
    api: Arc<dyn DataDragonApiPort>,
    cache: OnceCell<ItemCatalogData>,
}

impl ItemCatalog {
    pub fn new(api: Arc<dyn DataDragonApiPort>) -> Self {
        Self {
            api,
            cache: OnceCell::new(),
        }
    }

    pub async fn get(&self) -> anyhow::Result<ItemCatalogData> {
        self.cache
            .get_or_try_init(|| async {
                let version = self
                    .api
                    .get_versions()
                    .await?
                    .into_iter()
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("Data Dragon returned no versions"))?;
                let json = self.api.get_items_json(&version).await?;
                Ok(ItemCatalogData {
                    items: summoners_rift_items(&json),
                    finished: finished_items(&json),
                    version,
                })
            })
            .await
            .cloned()
    }
}

fn rift_shop_items(item_json: &Value) -> Vec<(CatalogItem, &Value)> {
    let Some(data) = item_json.get("data").and_then(Value::as_object) else {
        return vec![];
    };

    data.iter()
        .filter(|(id, it)| {
            // Longer ids are Arena / mode-specific copies of normal items.
            id.len() <= 4
                && it.pointer("/maps/11").and_then(Value::as_bool) == Some(true)
                && it.pointer("/gold/purchasable").and_then(Value::as_bool) == Some(true)
                && it.get("inStore").and_then(Value::as_bool) != Some(false)
                && it.get("requiredChampion").is_none()
                && it.get("requiredAlly").is_none()
        })
        .map(|(id, it)| {
            let item = CatalogItem {
                id: id.clone(),
                name: it
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .to_string(),
                gold: it
                    .pointer("/gold/total")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
                tags: it
                    .get("tags")
                    .and_then(Value::as_array)
                    .map(|t| {
                        t.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default(),
            };
            (item, it)
        })
        .collect()
}

/// Legendary items: nothing builds out of them, and they are built from components (or cost
/// as much as one). Boots, consumables and trinkets are left out.
pub fn finished_items(item_json: &Value) -> Vec<CatalogItem> {
    let mut items: Vec<CatalogItem> = rift_shop_items(item_json)
        .into_iter()
        .filter(|(item, it)| {
            let builds_into = it
                .get("into")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty());
            let depth = it.get("depth").and_then(Value::as_i64).unwrap_or(1);
            !builds_into
                && (depth >= 3 || item.gold >= 2000)
                && !item
                    .tags
                    .iter()
                    .any(|t| matches!(t.as_str(), "Boots" | "Consumable" | "Trinket"))
        })
        .map(|(item, _)| item)
        .collect();
    items.sort_by(|a, b| a.id.cmp(&b.id));
    items
}

/// Items a player can buy on Summoner's Rift, one entry per name, sorted by name.
pub fn summoners_rift_items(item_json: &Value) -> Vec<CatalogItem> {
    let mut items: Vec<CatalogItem> = rift_shop_items(item_json)
        .into_iter()
        .map(|(item, _)| item)
        .collect();

    items.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    let mut seen = HashSet::new();
    items.retain(|i| seen.insert(i.name.clone()));
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_only_buyable_rift_items() {
        let data = json!({ "data": {
            "3031": { "name": "Infinity Edge", "maps": {"11": true}, "gold": {"total": 3500, "purchasable": true}, "tags": ["CriticalStrike"] },
            "223031": { "name": "Infinity Edge", "maps": {"11": false}, "gold": {"total": 3500, "purchasable": true} },
            "3599": { "name": "Kalista's Black Spear", "maps": {"11": true}, "gold": {"total": 0, "purchasable": true}, "requiredChampion": "Kalista" },
            "2033": { "name": "Corrupting Potion", "maps": {"11": true}, "gold": {"total": 500, "purchasable": false} },
            "1105": { "name": "Mosstomper Seedling", "maps": {"11": true}, "gold": {"total": 450, "purchasable": true} },
            "1103": { "name": "Mosstomper Seedling", "maps": {"11": true}, "gold": {"total": 450, "purchasable": true} }
        }});

        let items = summoners_rift_items(&data);
        let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["3031", "1103"]);
        assert_eq!(items[0].gold, 3500);
    }

    #[test]
    fn finished_items_are_legendaries_only() {
        let rift = |gold: i64, extra: Value| {
            let mut it = json!({ "name": "x", "maps": {"11": true}, "gold": {"total": gold, "purchasable": true}, "tags": [] });
            for (k, v) in extra.as_object().unwrap() {
                it[k] = v.clone();
            }
            it
        };
        let data = json!({ "data": {
            "6672": rift(3000, json!({ "depth": 3 })),
            "3031": rift(3450, json!({})),
            "1038": rift(1300, json!({ "into": ["3031"] })),
            "3006": rift(1000, json!({ "depth": 2, "tags": ["Boots"], "into": ["3172"] })),
            "3172": rift(1500, json!({ "depth": 3, "tags": ["Boots"] })),
            "2055": rift(75, json!({ "tags": ["Consumable"] })),
            "1055": rift(450, json!({}))
        }});
        let ids: Vec<String> = finished_items(&data).into_iter().map(|i| i.id).collect();
        assert_eq!(ids, vec!["3031", "6672"]);
    }
}
