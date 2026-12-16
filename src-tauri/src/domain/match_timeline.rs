//! The per-minute side of a game, from `/lol-match-history/v1/game-timelines/{id}`: lane
//! positions read off where players stood early on, and the frames and events that matter for
//! reviewing a lane (yours, your opponent's, and in bot lane both duos).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

use crate::domain::match_stats::SMITE;

/// One minute of one lane player.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    /// me, opp, allyDuo (your bot-lane partner) or enemyDuo.
    pub slot: String,
    pub minute: i64,
    pub t_ms: i64,
    pub gold: i64,
    pub cs: i64,
    pub xp: i64,
    pub level: i64,
    /// Gold in the pocket, not spent yet. Missing on timelines stored before it was recorded.
    #[serde(default)]
    pub current_gold: Option<i64>,
}

/// Something that happened, seen from your side.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameEvent {
    pub t_ms: i64,
    /// kill, death, assist, or an objective: dragon, herald, grubs, baron, atakhan, tower,
    /// inhibitor. For you and your opponent also item_buy, item_sell, item_destroy (detail: item
    /// id), item_undo (detail: "before:after" item ids, 0 for none), level (detail: the new level) and skill (a skill point;
    /// detail: the level-up type when the client gives one, EVOLVE for Kai'Sa-style upgrades).
    pub kind: String,
    /// For kill/death/assist: me or opp (opp: your opponent died without you involved).
    /// For items, levels and skills: me or opp.
    /// For objectives: ally or enemy, the team that took it.
    pub subject: String,
    /// Champions credited: killer plus assists. 1 on a death is a solo death.
    pub participants: i64,
    /// Dragon type or tower lane, when there is one.
    pub detail: Option<String>,
    pub x: i64,
    pub y: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    pub frames: Vec<Frame>,
    pub events: Vec<GameEvent>,
}

/// Participant ids of the lane, as chosen by the match record.
pub struct LaneIds {
    pub me: i64,
    pub opp: Option<i64>,
    pub ally_duo: Option<i64>,
    pub enemy_duo: Option<i64>,
    pub team_of: HashMap<i64, i64>,
}

fn frames(timeline: &Value) -> &[Value] {
    timeline
        .get("frames")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn pframe(frame: &Value, pid: i64) -> Option<&Value> {
    frame.get("participantFrames")?.get(pid.to_string())
}

fn int(v: Option<&Value>, key: &str) -> i64 {
    v.and_then(|v| v.get(key))
        .and_then(Value::as_i64)
        .unwrap_or(0)
}

#[derive(Default, Clone, Copy)]
struct LaneCounts {
    top: i64,
    mid: i64,
    bot: i64,
}

/// Where a player stood from minute 2 to 10, by map region (Summoner's Rift is about 15000 square).
fn lane_counts(timeline: &Value, pid: i64) -> LaneCounts {
    let mut c = LaneCounts::default();
    for f in frames(timeline).iter().skip(2).take(9) {
        let Some(pos) = pframe(f, pid).and_then(|p| p.get("position")) else {
            continue;
        };
        let (x, y) = (int(Some(pos), "x"), int(Some(pos), "y"));
        let in_base = (x < 3000 && y < 3000) || (x > 11800 && y > 11800);
        if in_base {
            continue;
        }
        let d = y - x;
        if d > 4000 {
            c.top += 1;
        } else if d < -4000 {
            c.bot += 1;
        } else if d.abs() < 2500 {
            c.mid += 1;
        }
    }
    c
}

/// Positions from the timeline: the Smite holder is the jungler, the two most often in bot lane
/// are the duo (the one with fewer minions at 10 is the support), and of the other two whoever
/// stood more in top lane than mid is top. Only for 5-player teams with exactly one Smite.
pub fn positions_from_timeline(game: &Value, timeline: &Value) -> HashMap<i64, String> {
    let mut by_team: HashMap<i64, Vec<(i64, bool)>> = HashMap::new();
    for p in game
        .get("participants")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (Some(id), Some(team)) = (
            p.get("participantId").and_then(Value::as_i64),
            p.get("teamId").and_then(Value::as_i64),
        ) else {
            continue;
        };
        let smite = [p.get("spell1Id"), p.get("spell2Id")]
            .iter()
            .any(|s| s.and_then(|v| v.as_i64()) == Some(SMITE));
        by_team.entry(team).or_default().push((id, smite));
    }

    let minions_at_10 = |pid: i64| {
        frames(timeline)
            .get(10)
            .map(|f| int(pframe(f, pid), "minionsKilled"))
            .unwrap_or(0)
    };

    let mut out = HashMap::new();
    for players in by_team.values() {
        let junglers: Vec<i64> = players.iter().filter(|p| p.1).map(|p| p.0).collect();
        if players.len() != 5 || junglers.len() != 1 {
            continue;
        }
        let mut laners: Vec<(i64, LaneCounts)> = players
            .iter()
            .filter(|p| !p.1)
            .map(|p| (p.0, lane_counts(timeline, p.0)))
            .collect();
        laners.sort_by_key(|(_, c)| -c.bot);
        let (duo, solo) = laners.split_at(2);
        if duo[1].1.bot == 0 {
            continue;
        }
        let (carry, support) = if minions_at_10(duo[0].0) >= minions_at_10(duo[1].0) {
            (duo[0].0, duo[1].0)
        } else {
            (duo[1].0, duo[0].0)
        };
        let lean = |c: LaneCounts| c.top - c.mid;
        let (top, mid) = if lean(solo[0].1) >= lean(solo[1].1) {
            (solo[0].0, solo[1].0)
        } else {
            (solo[1].0, solo[0].0)
        };
        out.insert(junglers[0], "JUNGLE".to_string());
        out.insert(carry, "BOTTOM".to_string());
        out.insert(support, "UTILITY".to_string());
        out.insert(top, "TOP".to_string());
        out.insert(mid, "MIDDLE".to_string());
    }
    out
}

/// The lane's frames and the events worth reviewing.
pub fn extract(timeline: &Value, ids: &LaneIds) -> Timeline {
    let slots: Vec<(&str, i64)> = [
        ("me", Some(ids.me)),
        ("opp", ids.opp),
        ("allyDuo", ids.ally_duo),
        ("enemyDuo", ids.enemy_duo),
    ]
    .into_iter()
    .filter_map(|(s, id)| Some((s, id?)))
    .collect();

    let mut out = Timeline::default();
    for (minute, f) in frames(timeline).iter().enumerate() {
        let t_ms = int(Some(f), "timestamp");
        for (slot, pid) in &slots {
            let Some(pf) = pframe(f, *pid) else { continue };
            out.frames.push(Frame {
                slot: slot.to_string(),
                minute: minute as i64,
                t_ms,
                gold: int(Some(pf), "totalGold"),
                cs: int(Some(pf), "minionsKilled") + int(Some(pf), "jungleMinionsKilled"),
                xp: int(Some(pf), "xp"),
                level: int(Some(pf), "level"),
                current_gold: pf.get("currentGold").and_then(Value::as_i64),
            });
        }

        for e in f
            .get("events")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(ev) = event(e, ids) {
                out.events.push(ev);
            }
        }
    }
    out
}

fn event(e: &Value, ids: &LaneIds) -> Option<GameEvent> {
    let s = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("");
    let killer = int(Some(e), "killerId");
    let victim = int(Some(e), "victimId");
    let assists: Vec<i64> = e
        .get("assistingParticipantIds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .collect();
    let my_team = ids.team_of.get(&ids.me).copied();
    let pos = e.get("position");
    let make = |kind: &str, subject: &str, detail: Option<String>| GameEvent {
        t_ms: int(Some(e), "timestamp"),
        kind: kind.to_string(),
        subject: subject.to_string(),
        participants: if killer > 0 {
            1 + assists.len() as i64
        } else {
            assists.len() as i64
        },
        detail,
        x: int(pos, "x"),
        y: int(pos, "y"),
    };
    let side = |team: Option<i64>| {
        if team.is_some() && team == my_team {
            "ally"
        } else {
            "enemy"
        }
    };
    let lane_player = || {
        let pid = int(Some(e), "participantId");
        if pid == ids.me {
            Some("me")
        } else if Some(pid) == ids.opp && pid > 0 {
            Some("opp")
        } else {
            None
        }
    };
    let id_text = |keys: &[&str]| {
        keys.iter()
            .map(|k| int(Some(e), k))
            .find(|v| *v > 0)
            .map(|v| v.to_string())
    };

    match s("type") {
        t @ ("ITEM_PURCHASED" | "ITEM_SOLD" | "ITEM_DESTROYED" | "ITEM_UNDO") => {
            let who = lane_player()?;
            let kind = match t {
                "ITEM_PURCHASED" => "item_buy",
                "ITEM_SOLD" => "item_sell",
                "ITEM_DESTROYED" => "item_destroy",
                _ => "item_undo",
            };
            // An undo is "before:after": undoing a purchase takes `before` back out of the
            // inventory, undoing a sale puts `after` back in.
            let detail = if t == "ITEM_UNDO" {
                let before = id_text(&["beforeId", "itemId"]).unwrap_or_else(|| "0".into());
                let after = id_text(&["afterId"]).unwrap_or_else(|| "0".into());
                Some(format!("{before}:{after}"))
            } else {
                id_text(&["itemId"])
            };
            Some(make(kind, who, detail))
        }
        "LEVEL_UP" => {
            let who = lane_player()?;
            Some(make("level", who, id_text(&["level"])))
        }
        "SKILL_LEVEL_UP" => {
            let who = lane_player()?;
            let kind = s("levelUpType");
            Some(make(
                "skill",
                who,
                (!kind.is_empty()).then(|| kind.to_string()),
            ))
        }
        "CHAMPION_KILL" => {
            if victim == ids.me {
                Some(make("death", "me", None))
            } else if killer == ids.me {
                Some(make("kill", "me", None))
            } else if assists.contains(&ids.me) {
                Some(make("assist", "me", None))
            } else if Some(victim) == ids.opp {
                Some(make("death", "opp", None))
            } else {
                None
            }
        }
        "ELITE_MONSTER_KILL" => {
            let kind = match s("monsterType") {
                "DRAGON" => "dragon",
                "RIFTHERALD" => "herald",
                "HORDE" => "grubs",
                "BARON_NASHOR" => "baron",
                "ATAKHAN" => "atakhan",
                _ => return None,
            };
            let sub = s("monsterSubType");
            let detail = (!sub.is_empty()).then(|| sub.to_string());
            Some(make(kind, side(ids.team_of.get(&killer).copied()), detail))
        }
        "BUILDING_KILL" => {
            let kind = match s("buildingType") {
                "TOWER_BUILDING" => "tower",
                "INHIBITOR_BUILDING" => "inhibitor",
                _ => return None,
            };
            // teamId is the team that lost the building.
            let lost = e.get("teamId").and_then(Value::as_i64).filter(|t| *t > 0);
            let taker = match lost {
                Some(t) if Some(t) == my_team => "enemy",
                Some(_) => "ally",
                None => side(ids.team_of.get(&killer).copied()),
            };
            let lane = s("laneType");
            let detail = (!lane.is_empty()).then(|| lane.to_string());
            Some(make(kind, taker, detail))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pf(pid: i64, x: i64, y: i64, minions: i64) -> (String, Value) {
        (
            pid.to_string(),
            json!({ "participantId": pid, "position": { "x": x, "y": y }, "minionsKilled": minions,
                    "jungleMinionsKilled": 0, "totalGold": 500 + minions * 20, "xp": 100, "level": 1 }),
        )
    }

    /// Team 100: 1 top, 2 jungle (smite), 3 mid, 4 adc, 5 support. Team 200 mirrors at 6..10.
    fn fixture() -> (Value, Value) {
        let spells = |id: i64| if id == 2 || id == 7 { [11, 4] } else { [4, 14] };
        let participants: Vec<Value> = (1..=10)
            .map(|id| {
                json!({ "participantId": id, "teamId": if id <= 5 { 100 } else { 200 },
                              "spell1Id": spells(id)[0], "spell2Id": spells(id)[1] })
            })
            .collect();
        let game = json!({ "participants": participants });
        let frame = |m: i64| {
            let pfs: serde_json::Map<String, Value> = [
                pf(1, 1500, 9000, m * 6),
                pf(2, 4000, 7000, 0),
                pf(3, 7000, 7300, m * 7),
                pf(4, 10000, 1500, m * 8),
                pf(5, 9500, 1800, m),
                pf(6, 2000, 12000, m * 6),
                pf(7, 9000, 11000, 0),
                pf(8, 7600, 7400, m * 7),
                pf(9, 13000, 5000, m * 8),
                pf(10, 12500, 5500, m),
            ]
            .into_iter()
            .collect();
            json!({ "timestamp": m * 60000, "participantFrames": pfs, "events": [] })
        };
        let mut frames: Vec<Value> = (0..=12).map(frame).collect();
        frames[5]["events"] = json!([
            { "type": "CHAMPION_KILL", "timestamp": 300500, "killerId": 9, "victimId": 4,
              "assistingParticipantIds": [7], "position": { "x": 10000, "y": 1500 } },
            { "type": "CHAMPION_KILL", "timestamp": 310000, "killerId": 5, "victimId": 9,
              "assistingParticipantIds": [4], "position": { "x": 10000, "y": 1500 } },
            { "type": "ELITE_MONSTER_KILL", "timestamp": 320000, "killerId": 7, "monsterType": "DRAGON",
              "monsterSubType": "FIRE_DRAGON", "assistingParticipantIds": [], "position": { "x": 9800, "y": 4400 } },
            { "type": "BUILDING_KILL", "timestamp": 330000, "killerId": 0, "teamId": 200, "buildingType": "TOWER_BUILDING",
              "laneType": "BOT_LANE", "assistingParticipantIds": [], "position": { "x": 13800, "y": 4200 } },
            { "type": "CHAMPION_KILL", "timestamp": 340000, "killerId": 1, "victimId": 6,
              "assistingParticipantIds": [], "position": { "x": 2000, "y": 12000 } },
            { "type": "ITEM_PURCHASED", "timestamp": 341000, "participantId": 4, "itemId": 6672 },
            { "type": "ITEM_PURCHASED", "timestamp": 341500, "participantId": 3, "itemId": 3020 },
            { "type": "ITEM_UNDO", "timestamp": 342000, "participantId": 9, "beforeId": 3031, "afterId": 0 },
            { "type": "SKILL_LEVEL_UP", "timestamp": 343000, "participantId": 4, "skillSlot": 4, "levelUpType": "NORMAL" },
            { "type": "LEVEL_UP", "timestamp": 343000, "participantId": 9, "level": 6 }
        ]);
        (game, json!({ "frames": frames }))
    }

    #[test]
    fn lanes_from_where_players_stood() {
        let (game, tl) = fixture();
        let p = positions_from_timeline(&game, &tl);
        let expect = [
            (1, "TOP"),
            (2, "JUNGLE"),
            (3, "MIDDLE"),
            (4, "BOTTOM"),
            (5, "UTILITY"),
            (6, "TOP"),
            (7, "JUNGLE"),
            (8, "MIDDLE"),
            (9, "BOTTOM"),
            (10, "UTILITY"),
        ];
        for (id, pos) in expect {
            assert_eq!(
                p.get(&id).map(String::as_str),
                Some(pos),
                "participant {id}"
            );
        }
    }

    #[test]
    fn no_lanes_without_exactly_one_smite() {
        let (mut game, tl) = fixture();
        game["participants"][1]["spell1Id"] = json!(4);
        let p = positions_from_timeline(&game, &tl);
        assert!(!p.contains_key(&1));
        assert_eq!(p.get(&6).map(String::as_str), Some("TOP"));
    }

    #[test]
    fn extracts_lane_frames_and_my_events() {
        let (_, tl) = fixture();
        let team_of = (1..=10)
            .map(|id| (id, if id <= 5 { 100 } else { 200 }))
            .collect();
        let ids = LaneIds {
            me: 4,
            opp: Some(9),
            ally_duo: Some(5),
            enemy_duo: Some(10),
            team_of,
        };
        let t = extract(&tl, &ids);
        assert_eq!(t.frames.len(), 13 * 4);
        let me10 = t
            .frames
            .iter()
            .find(|f| f.slot == "me" && f.minute == 10)
            .unwrap();
        assert_eq!((me10.cs, me10.t_ms), (80, 600000));

        let kinds: Vec<(&str, &str, i64)> = t
            .events
            .iter()
            .map(|e| (e.kind.as_str(), e.subject.as_str(), e.participants))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("death", "me", 2),
                ("assist", "me", 2),
                ("dragon", "enemy", 1),
                ("tower", "ally", 0),
                ("item_buy", "me", 0),
                ("item_undo", "opp", 0),
                ("skill", "me", 0),
                ("level", "opp", 0),
            ]
        );
        assert_eq!(t.events[2].detail.as_deref(), Some("FIRE_DRAGON"));
        let details: Vec<Option<&str>> =
            t.events[4..].iter().map(|e| e.detail.as_deref()).collect();
        assert_eq!(
            details,
            vec![Some("6672"), Some("3031:0"), Some("NORMAL"), Some("6")]
        );
        assert_eq!(me10.current_gold, None);
    }
}
