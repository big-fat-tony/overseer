//! What the video overlay shows, worked out from Riot's match data: the lane's players and
//! their rune pages (for `overlay.html`), gold per minute, and which item purchases become
//! notices during the game.

use serde_json::{json, Value};
use std::collections::HashMap;

/// How long an item notice stays up, seconds.
pub const NOTICE_SECS: f64 = 3.5;
/// Gap kept between two notices that would overlap, seconds.
const NOTICE_GAP: f64 = 0.3;

/// Data Dragon's static data for the game's patch.
pub struct Static {
    pub version: String,
    /// champion key (numeric id) -> (display name, image file)
    pub champions: HashMap<i64, (String, String)>,
    /// rune or tree id -> (name, icon path under cdn/img)
    pub runes: HashMap<i64, (String, String)>,
    /// item id -> item.json entry
    pub items: HashMap<i64, Value>,
}

const DD: &str = "https://ddragon.leagueoflegends.com";

impl Static {
    pub fn from_json(version: &str, champion: &Value, runes: &Value, items: &Value) -> Self {
        let mut s = Static {
            version: version.to_string(),
            champions: HashMap::new(),
            runes: HashMap::new(),
            items: HashMap::new(),
        };
        for c in champion["data"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
        {
            if let (Some(key), Some(name), Some(img)) = (
                c["key"].as_str().and_then(|k| k.parse().ok()),
                c["name"].as_str(),
                c["image"]["full"].as_str(),
            ) {
                s.champions.insert(key, (name.to_string(), img.to_string()));
            }
        }
        for tree in runes.as_array().into_iter().flatten() {
            put_rune(&mut s.runes, tree);
            for slot in tree["slots"].as_array().into_iter().flatten() {
                for r in slot["runes"].as_array().into_iter().flatten() {
                    put_rune(&mut s.runes, r);
                }
            }
        }
        for (id, it) in items["data"].as_object().into_iter().flatten() {
            if let Ok(id) = id.parse() {
                s.items.insert(id, it.clone());
            }
        }
        s
    }

    fn champion(&self, id: i64) -> Value {
        match self.champions.get(&id) {
            Some((name, img)) => json!({
                "name": name,
                "icon": format!("{DD}/cdn/{}/img/champion/{img}", self.version),
                "splash": format!("{DD}/cdn/img/champion/splash/{}_0.jpg", img.trim_end_matches(".png")),
            }),
            None => json!({ "name": format!("#{id}"), "icon": null, "splash": null }),
        }
    }

    fn rune(&self, id: i64) -> Value {
        match self.runes.get(&id) {
            Some((name, icon)) => json!({ "name": name, "icon": format!("{DD}/cdn/img/{icon}") }),
            None => Value::Null,
        }
    }

    pub fn item(&self, id: i64) -> Value {
        match self.items.get(&id) {
            Some(it) => json!({
                "id": id,
                "name": it["name"],
                "icon": format!("{DD}/cdn/{}/img/item/{id}.png", self.version),
            }),
            None => json!({ "id": id, "name": format!("item {id}"), "icon": null }),
        }
    }

    /// A finished item worth a notice: nothing builds out of it, it costs at least 2000 gold,
    /// and it is no consumable, trinket or pair of boots.
    pub fn is_completed(&self, id: i64) -> bool {
        let Some(it) = self.items.get(&id) else {
            return false;
        };
        let builds_into = it["into"].as_array().is_some_and(|a| !a.is_empty());
        let cost = it["gold"]["total"].as_i64().unwrap_or(0);
        let tags: Vec<&str> = it["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let special = it.get("requiredAlly").is_some() || it.get("requiredChampion").is_some();
        !builds_into
            && cost >= 2000
            && !special
            && !tags
                .iter()
                .any(|t| matches!(*t, "Consumable" | "Trinket" | "Boots"))
    }
}

fn put_rune(map: &mut HashMap<i64, (String, String)>, r: &Value) {
    if let (Some(id), Some(name), Some(icon)) =
        (r["id"].as_i64(), r["name"].as_str(), r["icon"].as_str())
    {
        map.insert(id, (name.to_string(), icon.to_string()));
    }
}

/// Data Dragon's version for a game version: "16.24.846.9498" -> the newest "16.24.x".
pub fn dd_version(game_version: &str, versions: &[String]) -> Option<String> {
    let mut parts = game_version.split('.');
    let prefix = format!("{}.{}.", parts.next()?, parts.next()?);
    versions
        .iter()
        .find(|v| v.starts_with(&prefix))
        .or(versions.first())
        .cloned()
}

/// The players of one lane, by match participant id.
#[derive(Debug, Clone, PartialEq)]
pub struct Lane {
    pub me: i64,
    pub opp: Option<i64>,
    /// Bot lane only: the other player of the duo on each side.
    pub duo: Option<i64>,
    pub opp_duo: Option<i64>,
    pub position: String,
}

impl Lane {
    pub fn pids(&self) -> Vec<i64> {
        [Some(self.me), self.opp, self.duo, self.opp_duo]
            .into_iter()
            .flatten()
            .collect()
    }
}

/// Find the recording player (by champion) and their lane in the match.
pub fn lane(m: &Value, my_champion: i64) -> Option<Lane> {
    let ps = m["participants"].as_array()?;
    let me = ps
        .iter()
        .find(|p| p["championId"].as_i64() == Some(my_champion))?;
    let team = me["teamId"].as_i64()?;
    let pos = me["teamPosition"].as_str().unwrap_or("").to_string();
    let pid = |p: &Value| p["participantId"].as_i64();
    let find = |same_team: bool, position: &str| {
        ps.iter()
            .find(|p| {
                (p["teamId"].as_i64() == Some(team)) == same_team
                    && p["teamPosition"].as_str() == Some(position)
                    && !position.is_empty()
            })
            .and_then(pid)
    };
    let partner = match pos.as_str() {
        "BOTTOM" => Some("UTILITY"),
        "UTILITY" => Some("BOTTOM"),
        _ => None,
    };
    Some(Lane {
        me: pid(me)?,
        opp: find(false, &pos),
        duo: partner.and_then(|p| find(true, p)),
        opp_duo: partner.and_then(|p| find(false, p)),
        position: pos,
    })
}

/// One item notice: game time in seconds, who, which item.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub t: f64,
    pub pid: i64,
    pub item: i64,
}

/// Completed items bought by the lane's players, in order, spaced so none overlap. A purchase
/// undone right after (ITEM_UNDO) does not count.
pub fn notices(timeline: &Value, lane: &Lane, is_completed: impl Fn(i64) -> bool) -> Vec<Notice> {
    let pids = lane.pids();
    let events: Vec<&Value> = timeline["frames"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|f| f["events"].as_array().into_iter().flatten())
        .collect();
    let mut out: Vec<Notice> = Vec::new();
    for (i, e) in events.iter().enumerate() {
        let (Some(pid), Some(item), Some(ts)) = (
            e["participantId"].as_i64(),
            e["itemId"].as_i64(),
            e["timestamp"].as_f64(),
        ) else {
            continue;
        };
        if e["type"].as_str() != Some("ITEM_PURCHASED")
            || !pids.contains(&pid)
            || !is_completed(item)
        {
            continue;
        }
        let undone = events[i + 1..]
            .iter()
            .take_while(|u| u["timestamp"].as_f64().unwrap_or(0.0) <= ts + 30_000.0)
            .any(|u| {
                u["type"].as_str() == Some("ITEM_UNDO")
                    && u["participantId"].as_i64() == Some(pid)
                    && u["beforeId"].as_i64() == Some(item)
            });
        if undone {
            continue;
        }
        let mut t = ts / 1000.0;
        if let Some(prev) = out.last() {
            t = t.max(prev.t + NOTICE_SECS + NOTICE_GAP);
        }
        out.push(Notice { t, pid, item });
    }
    out
}

/// Per minute for one player: total gold, CS (lane and jungle) and XP, with the frame's time.
fn frames_of(timeline: &Value, pid: i64) -> Vec<Value> {
    timeline["frames"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let p = &f["participantFrames"][pid.to_string()];
            Some(json!({
                "t": f["timestamp"].as_f64()? / 1000.0,
                "gold": p["totalGold"].as_i64()?,
                "cs": p["minionsKilled"].as_i64().unwrap_or(0) + p["jungleMinionsKilled"].as_i64().unwrap_or(0),
                "xp": p["xp"].as_i64().unwrap_or(0),
            }))
        })
        .collect()
}

/// The page data (`window.GAME`) for `overlay.html`.
pub fn page_data(game: &Value, lane: &Lane, notices: &[Notice], st: &Static) -> Value {
    let m = &game["match"];
    let players: Vec<Value> = m["participants"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let styles = &p["perks"]["styles"];
            let picks = |i: usize| -> Vec<i64> {
                styles[i]["selections"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| s["perk"].as_i64())
                    .collect()
            };
            let runes: Vec<Value> = picks(0)
                .into_iter()
                .chain(picks(1))
                .map(|id| st.rune(id))
                .collect();
            let shards = &p["perks"]["statPerks"];
            json!({
                "pid": p["participantId"],
                "team": if p["teamId"].as_i64() == Some(100) { "blue" } else { "red" },
                "position": p["teamPosition"],
                "champion": st.champion(p["championId"].as_i64().unwrap_or(0)),
                "primary": st.rune(styles[0]["style"].as_i64().unwrap_or(0)),
                "secondary": st.rune(styles[1]["style"].as_i64().unwrap_or(0)),
                "runes": runes,
                "shards": [shards["offense"], shards["flex"], shards["defense"]],
                "kda": [p["kills"], p["deaths"], p["assists"]],
                "win": p["win"],
            })
        })
        .collect();
    let tl = &game["timeline"];
    let mut frames = serde_json::Map::new();
    frames.insert("me".into(), json!(frames_of(tl, lane.me)));
    for (k, p) in [
        ("opp", lane.opp),
        ("allyDuo", lane.duo),
        ("enemyDuo", lane.opp_duo),
    ] {
        if let Some(p) = p {
            frames.insert(k.into(), json!(frames_of(tl, p)));
        }
    }
    json!({
        "me": lane.me,
        "opp": lane.opp,
        "duo": lane.duo,
        "oppDuo": lane.opp_duo,
        "position": lane.position,
        "players": players,
        "frames": frames,
        "notices": notices.iter().map(|n| json!({ "t": n.t, "pid": n.pid, "item": st.item(n.item) })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn participant(pid: i64, team: i64, champ: i64, pos: &str) -> Value {
        json!({ "participantId": pid, "teamId": team, "championId": champ, "teamPosition": pos })
    }

    fn game() -> Value {
        json!({ "participants": [
            participant(1, 100, 157, "TOP"), participant(4, 100, 51, "BOTTOM"), participant(5, 100, 99, "UTILITY"),
            participant(6, 200, 11, "TOP"), participant(9, 200, 21, "BOTTOM"), participant(10, 200, 37, "UTILITY"),
        ]})
    }

    #[test]
    fn bot_lane_is_two_against_two() {
        let l = lane(&game(), 21).unwrap();
        assert_eq!(
            l,
            Lane {
                me: 9,
                opp: Some(4),
                duo: Some(10),
                opp_duo: Some(5),
                position: "BOTTOM".into()
            }
        );
        let top = lane(&game(), 11).unwrap();
        assert_eq!((top.opp, top.duo, top.opp_duo), (Some(1), None, None));
        assert!(lane(&game(), 999).is_none());
    }

    #[test]
    fn notices_are_completed_lane_items_spaced_apart() {
        let ev = |t: f64, kind: &str, pid: i64, item: i64| json!({ "type": kind, "timestamp": t * 1000.0, "participantId": pid, "itemId": item, "beforeId": item });
        let tl = json!({ "frames": [
            { "events": [ ev(500.0, "ITEM_PURCHASED", 4, 6676), ev(501.0, "ITEM_PURCHASED", 9, 3031),
                          ev(502.0, "ITEM_PURCHASED", 1, 3078), ev(503.0, "ITEM_PURCHASED", 9, 1055) ] },
            { "events": [ ev(700.0, "ITEM_PURCHASED", 10, 3504), ev(705.0, "ITEM_UNDO", 10, 3504),
                          ev(900.0, "ITEM_PURCHASED", 5, 6617) ] },
        ]});
        let l = lane(&game(), 21).unwrap();
        let big = [6676, 3031, 3078, 3504, 6617];
        let n = notices(&tl, &l, |i| big.contains(&i));
        assert_eq!(
            n,
            vec![
                Notice {
                    t: 500.0,
                    pid: 4,
                    item: 6676
                },
                Notice {
                    t: 500.0 + NOTICE_SECS + NOTICE_GAP,
                    pid: 9,
                    item: 3031
                },
                Notice {
                    t: 900.0,
                    pid: 5,
                    item: 6617
                },
            ],
            "top laner's item, the cheap item and the undone purchase are left out"
        );
    }

    #[test]
    fn completed_items_leave_out_components_boots_and_consumables() {
        let items = json!({ "data": {
            "6676": { "name": "The Collector", "gold": { "total": 3000 }, "tags": ["Damage"] },
            "1038": { "name": "B. F. Sword", "gold": { "total": 1300 }, "into": ["6676"] },
            "3006": { "name": "Berserker's Greaves", "gold": { "total": 1100 }, "tags": ["Boots"] },
            "3158": { "name": "Ionian Boots", "gold": { "total": 2100 }, "tags": ["Boots"] },
            "2140": { "name": "Elixir", "gold": { "total": 2500 }, "tags": ["Consumable"] },
        }});
        let st = Static::from_json("16.24.1", &json!({}), &json!([]), &items);
        assert!(st.is_completed(6676));
        for id in [1038, 3006, 3158, 2140, 42] {
            assert!(!st.is_completed(id), "{id}");
        }
    }

    #[test]
    fn data_dragon_version_follows_the_patch() {
        let v: Vec<String> = ["16.25.1", "16.24.1", "16.23.1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(dd_version("16.24.846.9498", &v).as_deref(), Some("16.24.1"));
        assert_eq!(dd_version("17.1.1", &v).as_deref(), Some("16.25.1"));
    }
}
