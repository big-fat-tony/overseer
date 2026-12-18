//! What overseer works out about one player in champ select, from the client's own data: their
//! rank (`/lol-ranked/v1/ranked-stats/{puuid}`) and their recent games
//! (`/lol-match-history/v1/products/lol/{puuid}/matches`).

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

/// A player's rank in one queue.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rank {
    /// "Solo/Duo" or "Flex".
    pub queue: String,
    /// "GOLD", "MASTER", …
    pub tier: String,
    /// "I" to "IV"; empty for Master and above.
    pub division: String,
    pub lp: i64,
    pub wins: i64,
    pub losses: i64,
}

/// The player's Solo/Duo rank, or their Flex rank when they have no Solo/Duo one.
pub fn pick_rank(stats: &Value) -> Option<Rank> {
    [("RANKED_SOLO_5x5", "Solo/Duo"), ("RANKED_FLEX_SR", "Flex")]
        .iter()
        .find_map(|(key, label)| {
            let q = stats.pointer(&format!("/queueMap/{key}"))?;
            let tier = q.get("tier").and_then(Value::as_str).unwrap_or("");
            let provisional = q
                .get("isProvisional")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if tier.is_empty() || tier == "NONE" || tier == "NA" || provisional {
                return None;
            }
            let division = match q.get("division").and_then(Value::as_str) {
                Some("NA") | None => "",
                Some(d) => d,
            };
            let num = |k: &str| q.get(k).and_then(Value::as_i64).unwrap_or(0);
            Some(Rank {
                queue: (*label).into(),
                tier: tier.into(),
                division: if is_apex(tier) { "" } else { division }.into(),
                lp: num("leaguePoints"),
                wins: num("wins"),
                losses: num("losses"),
            })
        })
}

fn is_apex(tier: &str) -> bool {
    matches!(tier, "MASTER" | "GRANDMASTER" | "CHALLENGER")
}

/// "G4 63 LP", "Master 120 LP".
pub fn short_rank(rank: &Rank) -> String {
    let tier = if is_apex(&rank.tier) || rank.division.is_empty() {
        let mut t = rank.tier.to_lowercase();
        if let Some(first) = t.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        t
    } else {
        let division = match rank.division.as_str() {
            "I" => "1",
            "II" => "2",
            "III" => "3",
            "IV" => "4",
            d => d,
        };
        format!("{}{division}", &rank.tier[..1])
    };
    format!("{tier} {} LP", rank.lp)
}

/// How often a player has played one champion lately.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampionPlays {
    pub champion_id: i64,
    pub games: u32,
    pub wins: u32,
}

/// The champions a player has played in one position lately.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RolePool {
    /// "TOP", "JUNGLE", "MIDDLE", "BOTTOM" or "UTILITY".
    pub role: String,
    pub champions: Vec<ChampionPlays>,
}

/// Counts one game on a champion in a list of plays.
fn add_play(list: &mut Vec<ChampionPlays>, champion_id: i64, win: bool) {
    match list.iter_mut().find(|c| c.champion_id == champion_id) {
        Some(c) => {
            c.games += 1;
            c.wins += win as u32;
        }
        None => list.push(ChampionPlays {
            champion_id,
            games: 1,
            wins: win as u32,
        }),
    }
}

/// A player's last Summoner's Rift games, summed up.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recent {
    pub games: u32,
    pub wins: u32,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    /// CS a minute over the games, to one decimal.
    pub cs_per_min: f64,
    /// Positions played ("TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"), most played first.
    pub roles: Vec<(String, u32)>,
    /// Up to three champions, most played first.
    pub champions: Vec<ChampionPlays>,
    /// Every champion played in each position, most played first; positions as in `roles`.
    pub pool: Vec<RolePool>,
    /// Wins (positive) or losses (negative) in a row, newest game first.
    pub streak: i32,
    /// Results, newest first: true for a win.
    pub results: Vec<bool>,
    /// When the newest game started (ms since the epoch); 0 with no games.
    pub last_played: i64,
}

/// The position a game was played in, from the match history's lane and role. Unknown in
/// ARAM and for games the client couldn't place.
fn position(participant: &Value) -> Option<&'static str> {
    let lane = participant
        .pointer("/timeline/lane")
        .and_then(Value::as_str)?;
    let role = participant
        .pointer("/timeline/role")
        .and_then(Value::as_str)
        .unwrap_or("");
    Some(match (lane, role) {
        ("TOP", _) => "TOP",
        ("JUNGLE", _) => "JUNGLE",
        ("MIDDLE" | "MID", _) => "MIDDLE",
        ("BOTTOM" | "BOT", "DUO_SUPPORT" | "SUPPORT") => "UTILITY",
        ("BOTTOM" | "BOT", _) => "BOTTOM",
        _ => return None,
    })
}

/// A game counts when it was on Summoner's Rift and not a remake: ARAM, Arena and remakes say
/// little about how someone plays ranked.
fn counts(game: &Value) -> bool {
    let rift = game.get("mapId").and_then(Value::as_i64) == Some(11)
        || game.get("gameMode").and_then(Value::as_str) == Some("CLASSIC");
    let remake = game
        .pointer("/participants/0/stats/gameEndedInEarlySurrender")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || game
            .get("gameDuration")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            < 300;
    rift && !remake
}

/// Sums up a match-history response (`{ games: { games: [...] } }`); its games come newest
/// first, and each has only the player's own participant.
pub fn summarize(history: &Value) -> Recent {
    let games: Vec<&Value> = history
        .pointer("/games/games")
        .and_then(Value::as_array)
        .map(|g| g.iter().filter(|g| counts(g)).collect())
        .unwrap_or_default();

    let mut recent = Recent::default();
    let mut minutes = 0.0;
    let mut cs = 0i64;
    let mut roles: HashMap<&str, u32> = HashMap::new();
    let mut champs: Vec<ChampionPlays> = Vec::new();
    let mut pools: Vec<(&str, Vec<ChampionPlays>)> = Vec::new();

    for game in &games {
        let Some(p) = game.pointer("/participants/0") else {
            continue;
        };
        let stat = |k: &str| p.pointer(&format!("/stats/{k}")).and_then(Value::as_i64);
        let win = p
            .pointer("/stats/win")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        recent.games += 1;
        recent.wins += win as u32;
        recent.results.push(win);
        recent.kills += stat("kills").unwrap_or(0);
        recent.deaths += stat("deaths").unwrap_or(0);
        recent.assists += stat("assists").unwrap_or(0);
        cs += stat("totalMinionsKilled").unwrap_or(0) + stat("neutralMinionsKilled").unwrap_or(0);
        minutes += game
            .get("gameDuration")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            / 60.0;
        let champion_id = p.get("championId").and_then(Value::as_i64).unwrap_or(0);
        if let Some(pos) = position(p) {
            *roles.entry(pos).or_default() += 1;
            match pools.iter_mut().find(|(r, _)| *r == pos) {
                Some((_, list)) => add_play(list, champion_id, win),
                None => {
                    let mut list = Vec::new();
                    add_play(&mut list, champion_id, win);
                    pools.push((pos, list));
                }
            }
        }
        add_play(&mut champs, champion_id, win);
    }

    if minutes > 0.0 {
        recent.cs_per_min = (cs as f64 / minutes * 10.0).round() / 10.0;
    }
    if let Some(&first) = recent.results.first() {
        let run = recent.results.iter().take_while(|&&w| w == first).count() as i32;
        recent.streak = if first { run } else { -run };
    }
    recent.last_played = games
        .first()
        .and_then(|g| g.get("gameCreation"))
        .and_then(Value::as_i64)
        .unwrap_or(0);

    let mut roles: Vec<(String, u32)> = roles.into_iter().map(|(r, n)| (r.into(), n)).collect();
    roles.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    recent.roles = roles;
    // in the order of `roles`, champions most played first (ties: most recent first)
    recent.pool = recent
        .roles
        .iter()
        .filter_map(|(role, _)| {
            let (_, mut list) = pools.iter().find(|(r, _)| r == role)?.clone();
            list.sort_by_key(|c| std::cmp::Reverse(c.games));
            Some(RolePool {
                role: role.clone(),
                champions: list,
            })
        })
        .collect();

    // Stable: on a tie the champion played most recently stays first.
    champs.sort_by_key(|c| std::cmp::Reverse(c.games));
    champs.truncate(3);
    recent.champions = champs;
    recent
}

/// "2.85 KDA", or "Perfect KDA" without deaths.
pub fn kda_text(r: &Recent) -> String {
    if r.deaths == 0 {
        return "Perfect KDA".into();
    }
    format!("{:.2} KDA", (r.kills + r.assists) as f64 / r.deaths as f64)
}

fn role_text(role: &str) -> &str {
    match role {
        "TOP" => "Top",
        "JUNGLE" => "Jungle",
        "MIDDLE" => "Mid",
        "BOTTOM" => "Bot",
        "UTILITY" => "Support",
        r => r,
    }
}

/// One line per player for the champ select chat, e.g.
/// "Preaches · G4 63 LP · 30% of 30 ranked · last 20: 45% Bot 2.10 KDA".
pub fn chat_line(name: &str, rank: Option<&Rank>, recent: Option<&Recent>) -> String {
    let mut parts = vec![name.to_string()];
    match rank {
        Some(r) => {
            parts.push(short_rank(r));
            let total = r.wins + r.losses;
            if total > 0 {
                parts.push(format!(
                    "{}% of {total} {}",
                    (r.wins * 100 + total / 2) / total,
                    r.queue
                ));
            }
        }
        None => parts.push("Unranked".into()),
    }
    if let Some(r) = recent.filter(|r| r.games > 0) {
        let mut form = format!(
            "last {}: {}%",
            r.games,
            (r.wins * 100 + r.games / 2) / r.games
        );
        if let Some((role, _)) = r.roles.first() {
            form.push(' ');
            form.push_str(role_text(role));
        }
        form.push(' ');
        form.push_str(&kda_text(r));
        parts.push(form);
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn game(win: bool, lane: &str, role: &str, champ: i64, k: i64, d: i64, a: i64) -> Value {
        json!({
            "mapId": 11, "gameMode": "CLASSIC", "gameDuration": 1800, "gameCreation": 1000,
            "participants": [{
                "championId": champ,
                "timeline": { "lane": lane, "role": role },
                "stats": {
                    "win": win, "kills": k, "deaths": d, "assists": a,
                    "totalMinionsKilled": 200, "neutralMinionsKilled": 10,
                    "gameEndedInEarlySurrender": false
                }
            }]
        })
    }

    #[test]
    fn pools_each_role_most_played_first() {
        let history = json!({ "games": { "games": [
            game(true, "MIDDLE", "SOLO", 134, 1, 1, 1),
            game(false, "MIDDLE", "SOLO", 103, 1, 1, 1),
            game(true, "MIDDLE", "SOLO", 103, 1, 1, 1),
            game(true, "TOP", "SOLO", 24, 1, 1, 1),
        ]}});
        let r = summarize(&history);
        let roles: Vec<&str> = r.pool.iter().map(|p| p.role.as_str()).collect();
        assert_eq!(roles, ["MIDDLE", "TOP"]);
        let mid: Vec<(i64, u32, u32)> = r.pool[0]
            .champions
            .iter()
            .map(|c| (c.champion_id, c.games, c.wins))
            .collect();
        assert_eq!(mid, [(103, 2, 1), (134, 1, 1)]);
    }

    #[test]
    fn picks_solo_then_flex_and_skips_placements() {
        let stats = json!({ "queueMap": {
            "RANKED_SOLO_5x5": { "tier": "GOLD", "division": "IV", "isProvisional": false,
                                 "leaguePoints": 63, "wins": 9, "losses": 21 },
            "RANKED_FLEX_SR": { "tier": "", "division": "NA", "isProvisional": true }
        }});
        let rank = pick_rank(&stats).unwrap();
        assert_eq!(rank.queue, "Solo/Duo");
        assert_eq!(short_rank(&rank), "G4 63 LP");

        let flex = json!({ "queueMap": {
            "RANKED_SOLO_5x5": { "tier": "SILVER", "division": "I", "isProvisional": true },
            "RANKED_FLEX_SR": { "tier": "MASTER", "division": "NA", "leaguePoints": 120 }
        }});
        let rank = pick_rank(&flex).unwrap();
        assert_eq!((rank.queue.as_str(), rank.division.as_str()), ("Flex", ""));
        assert_eq!(short_rank(&rank), "Master 120 LP");

        assert_eq!(pick_rank(&json!({ "queueMap": {} })), None);
        assert_eq!(pick_rank(&Value::Null), None);
    }

    #[test]
    fn sums_up_rift_games_only() {
        let mut aram = game(true, "NONE", "SOLO", 1, 20, 0, 20);
        aram["mapId"] = json!(12);
        aram["gameMode"] = json!("ARAM");
        let mut remake = game(false, "TOP", "SOLO", 2, 0, 0, 0);
        remake["gameDuration"] = json!(200);
        let history = json!({ "games": { "games": [
            game(false, "BOTTOM", "CARRY", 22, 2, 5, 3),
            aram,
            game(false, "BOTTOM", "DUO_SUPPORT", 412, 0, 4, 10),
            remake,
            game(true, "BOTTOM", "CARRY", 22, 8, 1, 4),
            game(true, "BOTTOM", "CARRY", 51, 5, 0, 5),
        ]}});
        let r = summarize(&history);
        assert_eq!((r.games, r.wins), (4, 2));
        assert_eq!((r.kills, r.deaths, r.assists), (15, 10, 22));
        assert_eq!(r.streak, -2);
        assert_eq!(r.results, vec![false, false, true, true]);
        assert_eq!(r.cs_per_min, 7.0);
        assert_eq!(
            r.roles,
            vec![("BOTTOM".to_string(), 3), ("UTILITY".to_string(), 1)]
        );
        let champs: Vec<(i64, u32, u32)> = r
            .champions
            .iter()
            .map(|c| (c.champion_id, c.games, c.wins))
            .collect();
        assert_eq!(champs, vec![(22, 2, 1), (412, 1, 0), (51, 1, 1)]);
        assert_eq!(kda_text(&r), "3.70 KDA");
    }

    #[test]
    fn an_empty_history_sums_to_nothing() {
        let r = summarize(&json!({ "games": { "games": [] } }));
        assert_eq!(r, Recent::default());
        assert_eq!(kda_text(&r), "Perfect KDA");
    }

    #[test]
    fn writes_a_chat_line() {
        let rank = Rank {
            queue: "Solo/Duo".into(),
            tier: "GOLD".into(),
            division: "IV".into(),
            lp: 63,
            wins: 9,
            losses: 21,
        };
        let recent = summarize(&json!({ "games": { "games": [
            game(true, "BOTTOM", "CARRY", 22, 6, 2, 4),
            game(false, "MIDDLE", "SOLO", 22, 1, 3, 1),
            game(true, "BOTTOM", "CARRY", 22, 3, 0, 2),
        ]}}));
        assert_eq!(
            chat_line("Preaches", Some(&rank), Some(&recent)),
            "Preaches · G4 63 LP · 30% of 30 Solo/Duo · last 3: 67% Bot 3.40 KDA"
        );
        assert_eq!(chat_line("New", None, None), "New · Unranked");
    }
}
