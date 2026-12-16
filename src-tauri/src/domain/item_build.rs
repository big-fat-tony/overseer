use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::domain::summoner_spells::SpellPlan;

/// A named group of items, shown as one row in the client's "Recommended" shop tab.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ItemBlock {
    pub title: String,
    /// Data Dragon item ids, e.g. "3031" for Infinity Edge.
    pub items: Vec<String>,
}

/// An item build for one or more champions, optionally limited to a role.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ItemBuild {
    pub id: String,
    pub name: String,
    pub champions: Vec<String>,
    /// `None` means the build applies in any role.
    pub role: Option<String>,
    pub blocks: Vec<ItemBlock>,
    /// Older saved builds have no skill order.
    #[serde(default)]
    pub skill_order: Option<SkillOrder>,
    #[serde(default)]
    pub summoner_spells: Option<SpellPlan>,
}

/// Which basic ability to level first. The client has no skill-order field, so this is
/// shown as the title of the first group in the shop's Recommended tab.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SkillOrder {
    /// Max order of the basic abilities, e.g. ["W", "Q", "E"].
    pub max: Vec<String>,
    /// Abilities taken at levels 1-3, e.g. ["Q", "W", "E"]. May be empty.
    #[serde(default)]
    pub start: Vec<String>,
}

/// Free starting trinket; the skill-order group needs one item or the client hides it.
const SKILL_ORDER_CARRIER_ITEM: &str = "3340";

impl SkillOrder {
    pub fn title(&self) -> Option<String> {
        if self.max.is_empty() {
            return None;
        }
        let mut title = format!("Skills: max {}", self.max.join(" > "));
        if !self.start.is_empty() {
            title.push_str(&format!(" · start {}", self.start.join(" ")));
        }
        Some(title)
    }
}

/// Item sets Overseer writes get a recognisable, still UUID-shaped uid, one per champion,
/// so re-applying replaces Overseer's own set and never touches sets the player made.
const UID_PREFIX: &str = "00000000-0000-4000-8000-";

pub fn managed_uid(champion_id: i32) -> String {
    format!("{UID_PREFIX}{:012}", champion_id)
}

pub fn is_managed_uid(uid: &str) -> bool {
    uid.starts_with(UID_PREFIX)
}

impl ItemBuild {
    /// The item set in the shape the League client's `/lol-item-sets` endpoint uses.
    pub fn to_client_item_set(&self, champion_id: i32) -> Value {
        let block = |title: &str, items: &[String]| {
            json!({
                "type": title,
                "hideIfSummonerSpell": "",
                "showIfSummonerSpell": "",
                "items": items.iter().map(|id| json!({ "id": id, "count": 1 })).collect::<Vec<_>>(),
            })
        };

        let skills = self
            .skill_order
            .as_ref()
            .and_then(SkillOrder::title)
            .map(|t| block(&t, &[SKILL_ORDER_CARRIER_ITEM.to_string()]));

        let blocks: Vec<Value> = skills
            .into_iter()
            .chain(
                self.blocks
                    .iter()
                    .filter(|b| !b.items.is_empty())
                    .map(|b| block(&b.title, &b.items)),
            )
            .collect();

        json!({
            "uid": managed_uid(champion_id),
            "title": format!("Overseer: {}", self.name),
            "type": "custom",
            "map": "any",
            "mode": "any",
            "associatedMaps": [11],
            "associatedChampions": [champion_id],
            "blocks": blocks,
            "preferredItemSlots": [],
            "sortrank": 0,
            "startedFrom": "blank",
        })
    }
}

/// Returns the client's item-set document with Overseer's set for `champion_id`
/// replaced by `build` and moved to the front, so the shop selects it by default
/// (sets share sortrank 0, and the client keeps their order). Every other set is
/// kept as it was, in its order.
pub fn merge_into_client_sets(current: &Value, build: &ItemBuild, champion_id: i32) -> Value {
    let mut doc = if current.is_object() {
        current.clone()
    } else {
        json!({})
    };

    let uid = managed_uid(champion_id);
    let mut sets: Vec<Value> = doc
        .get("itemSets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.get("uid").and_then(|u| u.as_str()) != Some(uid.as_str()))
        .collect();

    sets.insert(0, build.to_client_item_set(champion_id));
    doc["itemSets"] = Value::Array(sets);
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build() -> ItemBuild {
        ItemBuild {
            id: "b1".into(),
            name: "Ashe".into(),
            champions: vec!["Ashe".into()],
            role: Some("bottom".into()),
            blocks: vec![
                ItemBlock {
                    title: "Core".into(),
                    items: vec!["1086".into(), "3006".into()],
                },
                ItemBlock {
                    title: "Empty".into(),
                    items: vec![],
                },
            ],
            skill_order: None,
            summoner_spells: None,
        }
    }

    #[test]
    fn skill_order_becomes_the_first_group() {
        let mut b = build();
        b.skill_order = Some(SkillOrder {
            max: vec!["W".into(), "Q".into(), "E".into()],
            start: vec!["Q".into(), "W".into(), "E".into()],
        });
        let set = b.to_client_item_set(22);
        let blocks = set["blocks"].as_array().unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["type"], "Skills: max W > Q > E · start Q W E");
        assert_eq!(blocks[0]["items"], json!([{ "id": "3340", "count": 1 }]));
        assert_eq!(blocks[1]["type"], "Core");
    }

    #[test]
    fn empty_skill_order_adds_no_group_and_old_builds_still_load() {
        let mut b = build();
        b.skill_order = Some(SkillOrder {
            max: vec![],
            start: vec![],
        });
        assert_eq!(
            b.to_client_item_set(22)["blocks"].as_array().unwrap().len(),
            1
        );

        let old: ItemBuild = serde_json::from_value(json!({
            "id": "x", "name": "Old", "champions": ["Ashe"], "role": null, "blocks": []
        }))
        .unwrap();
        assert!(old.skill_order.is_none());
    }

    #[test]
    fn keeps_player_sets_and_puts_overseer_set_first() {
        let current = json!({
            "accountId": 42,
            "timestamp": 1,
            "itemSets": [
                { "uid": "player-made", "title": "Mine" },
                { "uid": managed_uid(22), "title": "Overseer: old Ashe" },
                { "uid": managed_uid(804), "title": "Overseer: Yunara" },
            ]
        });

        let out = merge_into_client_sets(&current, &build(), 22);
        let sets = out["itemSets"].as_array().unwrap();
        let uids: Vec<&str> = sets.iter().map(|s| s["uid"].as_str().unwrap()).collect();

        assert_eq!(out["accountId"], 42);
        assert_eq!(
            uids,
            vec![
                managed_uid(22).as_str(),
                "player-made",
                managed_uid(804).as_str()
            ]
        );
        assert_eq!(sets[0]["title"], "Overseer: Ashe");
        assert_eq!(sets[0]["associatedChampions"], json!([22]));
    }

    #[test]
    fn drops_empty_blocks_and_formats_items() {
        let set = build().to_client_item_set(22);
        let blocks = set["blocks"].as_array().unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["type"], "Core");
        assert_eq!(
            blocks[0]["items"],
            json!([{ "id": "1086", "count": 1 }, { "id": "3006", "count": 1 }])
        );
    }

    #[test]
    fn handles_missing_item_sets() {
        let out = merge_into_client_sets(&json!({ "accountId": 1 }), &build(), 22);
        assert_eq!(out["itemSets"].as_array().unwrap().len(), 1);
        assert!(is_managed_uid(out["itemSets"][0]["uid"].as_str().unwrap()));
    }
}
