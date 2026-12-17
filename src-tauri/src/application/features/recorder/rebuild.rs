//! A recording's game details rebuilt after the fact, from the League client's match history
//! (`/lol-match-history/v1/games/{id}` and its `game-timelines`), for when the recorder could not
//! write them (overseer closed as the game ended).
//!
//! The history is turned into the shape the Live Client API gives during a game (a player list
//! and an event list), so the chapters and the summary come out of the same code as a recorded
//! game's: [`super::chapters::build`] and [`super::game_info::build`].

use std::collections::HashMap;

use serde_json::{json, Value};

/// A game as the Live Client API would have described it.
#[derive(Debug, Clone)]
pub struct LiveShape {
    /// `Name#TAG` of the player the recording belongs to.
    pub active_name: String,
    /// `/liveclientdata/playerlist`, with end-of-game scores.
    pub players: Vec<Value>,
    /// `/liveclientdata/eventdata` events, by time.
    pub events: Vec<Value>,
}

/// When the first minions spawn, in game seconds.
const MINIONS_SPAWN_S: f64 = 30.0;
/// Kills this close together make a multikill.
const MULTIKILL_WINDOW_S: f64 = 10.0;

fn team_name(team_id: i64) -> &'static str {
    if team_id == 200 {
        "CHAOS"
    } else {
        "ORDER"
    }
}

fn dragon_type(sub: &str) -> &str {
    match sub {
        "AIR_DRAGON" => "Air",
        "FIRE_DRAGON" => "Fire",
        "EARTH_DRAGON" => "Earth",
        "WATER_DRAGON" => "Water",
        "CHEMTECH_DRAGON" => "Chemtech",
        "HEXTECH_DRAGON" => "Hextech",
        "ELDER_DRAGON" => "Elder",
        _ => "Elemental",
    }
}

/// The game in Live Client form, for the player on `me_champion` (a champion is picked once a
/// game). `champion_names` maps champion ids to names, `positions` participant ids to positions.
pub fn live_shape(
    game: &Value,
    timeline: &Value,
    me_champion: i64,
    champion_names: &HashMap<i64, String>,
    positions: &HashMap<i64, String>,
) -> Option<LiveShape> {
    let names: HashMap<i64, (String, String)> = game
        .get("participantIdentities")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let id = i.get("participantId")?.as_i64()?;
            let p = i.get("player")?;
            let s = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            Some((id, (s("gameName"), s("tagLine"))))
        })
        .collect();

    let mut riot_ids: HashMap<i64, String> = HashMap::new();
    let mut players = Vec::new();
    let mut me = None;
    let mut my_win = None;
    for p in game.get("participants").and_then(Value::as_array)? {
        let id = p.get("participantId").and_then(Value::as_i64)?;
        let champion = p.get("championId").and_then(Value::as_i64).unwrap_or(0);
        let team = p.get("teamId").and_then(Value::as_i64).unwrap_or(100);
        let (game_name, tag) = names.get(&id).cloned().unwrap_or_default();
        let game_name = if game_name.is_empty() {
            format!("Player {id}")
        } else {
            game_name
        };
        let riot_id = if tag.is_empty() {
            game_name.clone()
        } else {
            format!("{game_name}#{tag}")
        };
        let stat = |k: &str| {
            p.get("stats")
                .and_then(|s| s.get(k))
                .and_then(Value::as_i64)
                .unwrap_or(0)
        };
        if champion == me_champion {
            me = Some(riot_id.clone());
            my_win = p
                .get("stats")
                .and_then(|s| s.get("win"))
                .and_then(Value::as_bool);
        }
        players.push(json!({
            "riotId": riot_id,
            "riotIdGameName": game_name,
            "riotIdTagLine": tag,
            "championName": champion_names.get(&champion).cloned().unwrap_or_default(),
            "team": team_name(team),
            "position": positions.get(&id).cloned().unwrap_or_default(),
            "scores": {
                "kills": stat("kills"),
                "deaths": stat("deaths"),
                "assists": stat("assists"),
                "creepScore": stat("totalMinionsKilled") + stat("neutralMinionsKilled"),
            },
        }));
        riot_ids.insert(id, riot_id);
    }
    let active_name = me?;
    // a kill by no champion: executed by a turret, minions or a monster
    let name = |id: i64| {
        riot_ids
            .get(&id)
            .cloned()
            .unwrap_or_else(|| "Minion".into())
    };

    let mut events = vec![json!({ "EventName": "MinionsSpawning", "EventTime": MINIONS_SPAWN_S })];
    let (mut streak, mut last_kill) = (0u64, f64::MIN);
    let frames = timeline.get("frames").and_then(Value::as_array);
    for e in frames
        .into_iter()
        .flatten()
        .filter_map(|f| f.get("events")?.as_array())
        .flatten()
    {
        let t = e.get("timestamp").and_then(Value::as_f64).unwrap_or(0.0) / 1000.0;
        let int = |k: &str| e.get(k).and_then(Value::as_i64).unwrap_or(0);
        let text = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("");
        let killer = name(int("killerId"));
        match text("type") {
            "CHAMPION_KILL" => {
                let assisters: Vec<String> = e
                    .get("assistingParticipantIds")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_i64)
                    .map(name)
                    .collect();
                events.push(json!({
                    "EventName": "ChampionKill",
                    "EventTime": t,
                    "KillerName": killer,
                    "VictimName": name(int("victimId")),
                    "Assisters": assisters,
                }));
                if killer == active_name {
                    streak = if t - last_kill <= MULTIKILL_WINDOW_S {
                        streak + 1
                    } else {
                        1
                    };
                    last_kill = t;
                    if streak >= 2 {
                        events.push(json!({
                            "EventName": "Multikill",
                            "EventTime": t,
                            "KillerName": killer,
                            "KillStreak": streak,
                        }));
                    }
                }
            }
            "ELITE_MONSTER_KILL" => {
                let ev = match text("monsterType") {
                    "DRAGON" => {
                        json!({ "EventName": "DragonKill", "DragonType": dragon_type(text("monsterSubType")) })
                    }
                    "RIFTHERALD" => json!({ "EventName": "HeraldKill" }),
                    "BARON_NASHOR" => json!({ "EventName": "BaronKill" }),
                    "ATAKHAN" => json!({ "EventName": "AtakhanKill" }),
                    "HORDE" => json!({ "EventName": "HordeKill" }),
                    _ => continue,
                };
                let mut ev = ev;
                ev["EventTime"] = json!(t);
                ev["KillerName"] = json!(killer);
                events.push(ev);
            }
            "BUILDING_KILL" => {
                // the building's own team, named the way the game names its objects
                let owner = if int("teamId") == 200 { 2 } else { 1 };
                let lane = text("laneType");
                let ev = match text("buildingType") {
                    "TOWER_BUILDING" => {
                        json!({ "EventName": "TurretKilled", "TurretKilled": format!("Turret_T{owner}_{lane}") })
                    }
                    "INHIBITOR_BUILDING" => {
                        json!({ "EventName": "InhibKilled", "InhibKilled": format!("Barracks_T{owner}_{lane}") })
                    }
                    _ => continue,
                };
                let mut ev = ev;
                ev["EventTime"] = json!(t);
                ev["KillerName"] = json!(killer);
                events.push(ev);
            }
            _ => {}
        }
    }
    if let (Some(win), Some(duration)) = (my_win, game.get("gameDuration").and_then(Value::as_f64))
    {
        events.push(json!({
            "EventName": "GameEnd",
            "EventTime": duration,
            "Result": if win { "Win" } else { "Lose" },
        }));
    }
    // stable: a multikill stays after its kill
    events.sort_by(|a, b| {
        let t = |v: &Value| v["EventTime"].as_f64().unwrap_or(0.0);
        t(a).total_cmp(&t(b))
    });
    Some(LiveShape {
        active_name,
        players,
        events,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::features::recorder::chapters::{self, Roster};
    use crate::application::features::recorder::game_info;

    fn game() -> Value {
        let p = |id: i64, team: i64, champ: i64, win: bool| {
            json!({ "participantId": id, "teamId": team, "championId": champ,
                    "stats": { "win": win, "kills": 2, "deaths": 1, "assists": 0,
                               "totalMinionsKilled": 200, "neutralMinionsKilled": 8 } })
        };
        let i = |id: i64, n: &str| json!({ "participantId": id, "player": { "gameName": n, "tagLine": "EUW" } });
        json!({
            "gameDuration": 1800,
            "participants": [p(1, 100, 804, false), p(2, 100, 267, false), p(3, 200, 18, true), p(4, 200, 555, true)],
            "participantIdentities": [i(1, "Me"), i(2, "Sup"), i(3, "Adc"), i(4, "Pyke")],
        })
    }

    fn timeline() -> Value {
        let kill = |ms: i64, k: i64, v: i64, a: Vec<i64>| json!({ "type": "CHAMPION_KILL", "timestamp": ms, "killerId": k, "victimId": v, "assistingParticipantIds": a });
        json!({ "frames": [
            { "events": [kill(100_000, 3, 1, vec![]), kill(200_000, 1, 3, vec![2]), kill(205_000, 1, 4, vec![])] },
            { "events": [
                kill(300_000, 2, 3, vec![1]),
                kill(310_000, 0, 1, vec![]),
                { "type": "ELITE_MONSTER_KILL", "timestamp": 400_000, "killerId": 3, "monsterType": "DRAGON", "monsterSubType": "WATER_DRAGON" },
                { "type": "ELITE_MONSTER_KILL", "timestamp": 500_000, "killerId": 2, "monsterType": "HORDE" },
                { "type": "ELITE_MONSTER_KILL", "timestamp": 510_000, "killerId": 2, "monsterType": "HORDE" },
                { "type": "BUILDING_KILL", "timestamp": 600_000, "killerId": 3, "teamId": 100, "buildingType": "TOWER_BUILDING", "laneType": "BOT_LANE" },
                { "type": "BUILDING_KILL", "timestamp": 700_000, "killerId": 1, "teamId": 200, "buildingType": "INHIBITOR_BUILDING", "laneType": "MID_LANE" },
            ] },
        ] })
    }

    fn names() -> HashMap<i64, String> {
        [
            (804, "Yunara"),
            (267, "Nami"),
            (18, "Tristana"),
            (555, "Pyke"),
        ]
        .into_iter()
        .map(|(i, n)| (i, n.to_string()))
        .collect()
    }

    #[test]
    fn the_history_makes_the_recorders_chapters() {
        let pos: HashMap<i64, String> =
            [(1, "BOTTOM"), (2, "UTILITY"), (3, "BOTTOM"), (4, "UTILITY")]
                .into_iter()
                .map(|(i, p)| (i, p.to_string()))
                .collect();
        let s = live_shape(&game(), &timeline(), 804, &names(), &pos).unwrap();
        assert_eq!(s.active_name, "Me#EUW");
        let roster = Roster::new(&s.active_name, &s.players);
        let ch = chapters::build(&s.events, &roster, 0.0, 2000.0, 10.0);
        let titles: Vec<(i64, &str)> = ch
            .iter()
            .map(|c| (c.start.round() as i64, c.title.as_str()))
            .collect();
        assert_eq!(
            titles,
            vec![
                (0, "Start"),
                (30, "Minions spawn"),
                (90, "Death: Tristana"),
                (190, "Kill: Tristana"),
                (195, "Double kill: Pyke"),
                (290, "Assist: Nami > Tristana"),
                (300, "Death: Minions"),
                (390, "Enemy Ocean Dragon"),
                (490, "Ally Voidgrubs"),
                (590, "Lost turret"),
                (690, "Took inhibitor"),
                (1790, "Defeat"),
            ]
        );

        let info = game_info::build(&s.active_name, &s.players, &s.events, &[], "", 2000.0);
        assert_eq!(info.champion, "Yunara");
        assert_eq!(info.account.as_deref(), Some("Me#EUW"));
        assert_eq!(info.position, "BOTTOM");
        assert_eq!(info.result.as_deref(), Some("Lose"));
        assert_eq!(
            (info.kills, info.deaths, info.cs),
            (Some(2), Some(1), Some(208))
        );
        assert_eq!(info.allies.len(), 2);
        assert_eq!(info.enemies[0].champion, "Tristana");
    }

    #[test]
    fn a_game_without_the_player_gives_nothing() {
        assert!(live_shape(&game(), &timeline(), 1, &names(), &HashMap::new()).is_none());
    }
}
