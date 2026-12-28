//! One finished game, reduced to the numbers tracked over time, and the pure functions that
//! build it from the client's match-history game (`/lol-match-history/v1/games/{id}`).
//!
//! Records hold no account identity: every game played on this computer lands in one history.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

use crate::domain::match_timeline::{extract, positions_from_timeline, LaneIds, Timeline};

pub const SMITE: i64 = 11;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayerLine {
    pub champion_id: i64,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    /// Lane minions plus jungle monsters.
    pub cs: i64,
    pub gold: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RankSnapshot {
    pub tier: String,
    pub division: String,
    pub lp: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LpChange {
    pub queue_type: String,
    pub before: RankSnapshot,
    pub after: RankSnapshot,
    /// Difference on the whole ladder, so promotions and demotions count right.
    pub delta: i64,
}

/// A placement game: how far into the queue's placements it was and, after the last one,
/// the rank placed at. Placement games have no LP change.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub queue_type: String,
    /// Placement games played, this one included.
    pub played: i64,
    pub total: i64,
    /// The rank placed at, once the last placement game is done.
    pub placed: Option<RankSnapshot>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MatchRecord {
    pub game_id: i64,
    /// Game start, Unix milliseconds.
    pub played_at: i64,
    pub duration_s: i64,
    pub queue_id: i64,
    pub game_mode: String,
    /// TOP, JUNGLE, MIDDLE, BOTTOM or UTILITY when known.
    pub position: Option<String>,
    pub win: bool,
    /// Ended in an early surrender (remake): left out of win rates.
    pub remake: bool,
    pub me: PlayerLine,
    /// The enemy in the same position, when positions are known.
    pub opponent: Option<PlayerLine>,
    pub lp: Option<LpChange>,
    /// Set instead of `lp` for a placement game.
    #[serde(default)]
    pub placement: Option<Placement>,
    /// "live" when recorded at the end of the game, "history" when imported afterwards.
    pub source: String,
    /// The lane minute by minute, when the client's timeline was read.
    #[serde(default)]
    pub timeline: Option<Timeline>,
}

/// Ranked queue whose LP a queue id moves.
pub fn ranked_queue_type(queue_id: i64) -> Option<&'static str> {
    match queue_id {
        420 => Some("RANKED_SOLO_5x5"),
        440 => Some("RANKED_FLEX_SR"),
        _ => None,
    }
}

const TIERS: [&str; 7] = [
    "IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND",
];
const APEX: [&str; 3] = ["MASTER", "GRANDMASTER", "CHALLENGER"];

/// Position on one continuous ladder: Iron IV 0 LP is 0, each division is 100,
/// and Master and above share one LP scale starting at 2800.
pub fn ladder_value(rank: &RankSnapshot) -> Option<i64> {
    let tier = rank.tier.to_ascii_uppercase();
    if APEX.contains(&tier.as_str()) {
        return Some(TIERS.len() as i64 * 400 + rank.lp);
    }
    let t = TIERS.iter().position(|x| *x == tier)? as i64;
    let d = match rank.division.as_str() {
        "IV" => 0,
        "III" => 1,
        "II" => 2,
        "I" => 3,
        _ => return None,
    };
    Some(t * 400 + d * 100 + rank.lp)
}

/// This queue's rank in `/lol-ranked/v1/current-ranked-stats`, with its games played.
/// Where the player stands in one ranked queue (`/lol-ranked/v1/current-ranked-stats`).
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    /// None while unranked. During placements the client shows a provisional estimate here;
    /// it is not a real rank.
    pub rank: Option<RankSnapshot>,
    /// Wins plus losses: moves once the game is counted.
    pub games: i64,
    /// (placement games remaining, placement games in all) while placements are running.
    pub provisional: Option<(i64, i64)>,
}

pub fn standing_in(ranked_stats: &Value, queue_type: &str) -> Option<Standing> {
    let q = ranked_stats
        .get("queues")?
        .as_array()?
        .iter()
        .find(|q| q.get("queueType").and_then(Value::as_str) == Some(queue_type))?;
    let int = |k: &str| q.get(k).and_then(Value::as_i64).unwrap_or(0);
    let rank = RankSnapshot {
        tier: q
            .get("tier")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        division: q
            .get("division")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        lp: int("leaguePoints"),
    };
    let provisional = q
        .get("isProvisional")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        .then(|| {
            let total = match int("provisionalGameThreshold") {
                n if n > 0 => n,
                _ => 5,
            };
            (int("provisionalGamesRemaining").clamp(0, total), total)
        });
    Some(Standing {
        rank: ladder_value(&rank).map(|_| rank),
        games: int("wins") + int("losses"),
        provisional,
    })
}

/// The player's tier as the client names it ("GOLD"): solo queue's, else flex's. Empty while
/// unranked: the estimate shown during placements is not a rank. None if this isn't the client's
/// answer about ranks.
pub fn tier_now(ranked_stats: &Value) -> Option<String> {
    ranked_stats.get("queues")?.as_array()?;
    let of = |queue| {
        let s = standing_in(ranked_stats, queue)?;
        s.rank.filter(|_| s.provisional.is_none())
    };
    let rank = of("RANKED_SOLO_5x5").or_else(|| of("RANKED_FLEX_SR"));
    Some(rank.map_or(String::new(), |r| r.tier.to_ascii_uppercase()))
}

/// The tier after the last recorded game that says one: solo queue's, else flex's; empty if none
/// does. `games` from old to new.
pub fn tier_last_known(games: &[MatchRecord]) -> String {
    let of = |queue| {
        games.iter().rev().find_map(|g| {
            let lp = g.lp.as_ref().filter(|l| l.queue_type == queue);
            let placed = g.placement.as_ref().filter(|p| p.queue_type == queue);
            lp.map(|l| &l.after)
                .or_else(|| placed.and_then(|p| p.placed.as_ref()))
        })
    };
    of("RANKED_SOLO_5x5")
        .or_else(|| of("RANKED_FLEX_SR"))
        .map_or(String::new(), |r| r.tier.to_ascii_uppercase())
}

/// What a counted ranked game did to the player's standing.
#[derive(Clone, Debug, PartialEq)]
pub enum RankOutcome {
    Lp(LpChange),
    Placement(Placement),
}

/// Compares the standing before and after a game. A provisional rank is never compared:
/// a game during placements, or the one that ends them, is a placement.
pub fn rank_outcome(queue_type: &str, before: &Standing, after: &Standing) -> Option<RankOutcome> {
    let placement = |played: i64, total: i64, placed: Option<RankSnapshot>| {
        RankOutcome::Placement(Placement {
            queue_type: queue_type.to_string(),
            played,
            total,
            placed,
        })
    };
    if let Some((remaining, total)) = after.provisional {
        return Some(placement(total - remaining, total, None));
    }
    let after_rank = after.rank.clone()?;
    match (&before.provisional, &before.rank) {
        (Some((_, total)), _) => Some(placement(*total, *total, Some(after_rank))),
        (None, None) => Some(placement(5, 5, Some(after_rank))),
        (None, Some(b)) => lp_change(queue_type, b.clone(), after_rank).map(RankOutcome::Lp),
    }
}

pub fn lp_change(queue_type: &str, before: RankSnapshot, after: RankSnapshot) -> Option<LpChange> {
    let delta = ladder_value(&after)? - ladder_value(&before)?;
    Some(LpChange {
        queue_type: queue_type.to_string(),
        before,
        after,
        delta,
    })
}

pub fn normalize_position(p: &str) -> Option<String> {
    match p.to_ascii_uppercase().as_str() {
        "TOP" => Some("TOP".into()),
        "JUNGLE" => Some("JUNGLE".into()),
        "MIDDLE" | "MID" => Some("MIDDLE".into()),
        "BOTTOM" | "BOT" | "ADC" => Some("BOTTOM".into()),
        "UTILITY" | "SUPPORT" => Some("UTILITY".into()),
        _ => None,
    }
}

/// `name#tag`, lower-cased: how the game's live data and match history name the same player.
pub fn riot_id_key(game_name: &str, tag_line: &str) -> Option<String> {
    (!game_name.is_empty()).then(|| format!("{game_name}#{tag_line}").to_lowercase())
}

/// Positions from the game's live player list (`/liveclientdata/playerlist`), by riot id key.
pub fn positions_from_live_players(players: &[Value]) -> HashMap<String, String> {
    players
        .iter()
        .filter_map(|p| {
            let pos = normalize_position(p.get("position").and_then(Value::as_str)?)?;
            let s = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("");
            let key = riot_id_key(s("riotIdGameName"), s("riotIdTagLine"))
                .or_else(|| (!s("riotId").is_empty()).then(|| s("riotId").to_lowercase()))?;
            Some((key, pos))
        })
        .collect()
}

/// Whether the end-of-game stats block (`/lol-end-of-game/v1/eog-stats-block`) is of a
/// remake (an early surrender). None until the block says.
pub fn eog_is_remake(eog: &Value) -> Option<bool> {
    eog.get("gameEndedInEarlySurrender")
        .and_then(Value::as_bool)
}

/// Positions from the end-of-game stats block (`/lol-end-of-game/v1/eog-stats-block`), by puuid.
pub fn positions_from_eog(block: &Value) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for team in block
        .get("teams")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        for p in team
            .get("players")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(puuid) = p.get("puuid").and_then(Value::as_str) else {
                continue;
            };
            let pos = ["selectedPosition", "detectedTeamPosition", "position"]
                .iter()
                .filter_map(|k| p.get(*k).and_then(Value::as_str))
                .find_map(normalize_position);
            if let Some(pos) = pos {
                out.insert(puuid.to_string(), pos);
            }
        }
    }
    out
}

struct Participant<'a> {
    id: i64,
    team: i64,
    puuid: String,
    riot_id: Option<String>,
    raw: &'a Value,
}

fn participants(game: &Value) -> Vec<Participant<'_>> {
    let identities: HashMap<i64, &Value> = game
        .get("participantIdentities")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|i| Some((i.get("participantId")?.as_i64()?, i.get("player")?)))
        .collect();

    game.get("participants")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let id = p.get("participantId")?.as_i64()?;
            let player = identities.get(&id);
            let s = |k: &str| {
                player
                    .and_then(|pl| pl.get(k))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            };
            Some(Participant {
                id,
                team: p.get("teamId").and_then(Value::as_i64).unwrap_or(0),
                puuid: s("puuid"),
                riot_id: riot_id_key(&s("gameName"), &s("tagLine")),
                raw: p,
            })
        })
        .collect()
}

fn line(p: &Value) -> PlayerLine {
    let st = |k: &str| {
        p.get("stats")
            .and_then(|s| s.get(k))
            .and_then(Value::as_i64)
            .unwrap_or(0)
    };
    PlayerLine {
        champion_id: p.get("championId").and_then(Value::as_i64).unwrap_or(0),
        kills: st("kills"),
        deaths: st("deaths"),
        assists: st("assists"),
        cs: st("totalMinionsKilled") + st("neutralMinionsKilled"),
        gold: st("goldEarned"),
    }
}

/// Match history's own lane guess, used only when nothing better is known. Its lane field is
/// often wrong for the jungle, so the jungler is whoever took Smite.
fn guessed_position(p: &Value) -> Option<String> {
    let tl = p.get("timeline");
    let lane = tl
        .and_then(|t| t.get("lane"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let role = tl
        .and_then(|t| t.get("role"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let smite = [p.get("spell1Id"), p.get("spell2Id")]
        .iter()
        .any(|s| s.and_then(|v| v.as_i64()) == Some(SMITE));
    if smite {
        return Some("JUNGLE".into());
    }
    match (lane, role) {
        ("TOP", _) => Some("TOP".into()),
        ("MIDDLE" | "MID", _) => Some("MIDDLE".into()),
        ("BOTTOM" | "BOT", "CARRY" | "DUO_CARRY") => Some("BOTTOM".into()),
        ("BOTTOM" | "BOT", "SUPPORT" | "DUO_SUPPORT") => Some("UTILITY".into()),
        _ => None,
    }
}

/// Positions known for the game's players: from the live game, then end-of-game stats,
/// and only when neither knows anyone, match history's lane guess.
pub struct KnownPositions {
    pub by_riot_id: HashMap<String, String>,
    pub by_puuid: HashMap<String, String>,
}

/// Build the record for the player `puuid` from a full match-history game and, when there is
/// one, its timeline (`/lol-match-history/v1/game-timelines/{id}`).
pub fn record_from_game(
    game: &Value,
    timeline: Option<&Value>,
    puuid: &str,
    known: &KnownPositions,
    source: &str,
) -> Option<MatchRecord> {
    let players = participants(game);
    let me = players
        .iter()
        .find(|p| !puuid.is_empty() && p.puuid == puuid)?;

    let mut positions: HashMap<i64, String> = players
        .iter()
        .filter_map(|p| {
            let pos = p
                .riot_id
                .as_ref()
                .and_then(|r| known.by_riot_id.get(r))
                .or_else(|| known.by_puuid.get(&p.puuid))?;
            Some((p.id, pos.clone()))
        })
        .collect();
    if positions.is_empty() {
        if let Some(tl) = timeline {
            positions = positions_from_timeline(game, tl);
        }
    }
    if positions.is_empty() {
        positions = players
            .iter()
            .filter_map(|p| Some((p.id, guessed_position(p.raw)?)))
            .collect();
    }

    let position = positions.get(&me.id).cloned();
    // The one player in `pos` on my team (or the other), if exactly one holds it on both teams:
    // a position held twice means the guess is unreliable.
    let holder = |pos: &str, mine: bool| {
        let on = |team_mine: bool| {
            players
                .iter()
                .filter(|p| {
                    (p.team == me.team) == team_mine
                        && positions.get(&p.id).map(String::as_str) == Some(pos)
                })
                .collect::<Vec<_>>()
        };
        let (a, b) = (on(true), on(false));
        (a.len() == 1 && b.len() == 1).then(|| if mine { a[0] } else { b[0] })
    };
    let opp = position.as_deref().and_then(|pos| holder(pos, false));
    let opponent = opp.map(|p| line(p.raw));

    let partner = match position.as_deref() {
        Some("BOTTOM") => Some("UTILITY"),
        Some("UTILITY") => Some("BOTTOM"),
        _ => None,
    };
    let timeline = timeline.map(|tl| {
        let ids = LaneIds {
            me: me.id,
            opp: opp.map(|p| p.id),
            ally_duo: partner.and_then(|pos| holder(pos, true)).map(|p| p.id),
            enemy_duo: partner.and_then(|pos| holder(pos, false)).map(|p| p.id),
            team_of: players.iter().map(|p| (p.id, p.team)).collect(),
        };
        extract(tl, &ids)
    });

    let stats = me.raw.get("stats");
    let flag = |k: &str| {
        stats
            .and_then(|s| s.get(k))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };

    Some(MatchRecord {
        game_id: game.get("gameId")?.as_i64()?,
        played_at: game
            .get("gameCreation")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        duration_s: game
            .get("gameDuration")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        queue_id: game.get("queueId").and_then(Value::as_i64).unwrap_or(0),
        game_mode: game
            .get("gameMode")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        position,
        win: flag("win"),
        remake: flag("gameEndedInEarlySurrender"),
        me: line(me.raw),
        opponent,
        lp: None,
        placement: None,
        source: source.to_string(),
        timeline,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn remakes_from_end_of_game_stats() {
        let flag = |v: Value| eog_is_remake(&v);
        assert_eq!(
            flag(json!({ "gameEndedInEarlySurrender": true })),
            Some(true)
        );
        assert_eq!(
            flag(json!({ "gameEndedInEarlySurrender": false })),
            Some(false)
        );
        assert_eq!(flag(json!({ "gameLength": 212 })), None);
    }

    fn p(
        id: i64,
        team: i64,
        champ: i64,
        lane: &str,
        role: &str,
        spells: [i64; 2],
        gold: i64,
    ) -> Value {
        json!({
            "participantId": id, "teamId": team, "championId": champ,
            "spell1Id": spells[0], "spell2Id": spells[1],
            "timeline": { "lane": lane, "role": role },
            "stats": { "kills": id, "deaths": 2, "assists": 3, "totalMinionsKilled": 100,
                       "neutralMinionsKilled": 10, "goldEarned": gold, "win": team == 100,
                       "gameEndedInEarlySurrender": false }
        })
    }

    fn ident(id: i64, puuid: &str, name: &str) -> Value {
        json!({ "participantId": id, "player": { "puuid": puuid, "gameName": name, "tagLine": "EUW" } })
    }

    /// Match history labels the top laner JUNGLE here, as it does in real games.
    fn game() -> Value {
        json!({
            "gameId": 1, "gameCreation": 1000, "gameDuration": 1800, "queueId": 420, "gameMode": "CLASSIC",
            "participants": [
                p(1, 100, 10, "JUNGLE", "NONE", [4, 12], 9000),
                p(2, 100, 20, "JUNGLE", "NONE", [4, 11], 8000),
                p(3, 100, 30, "MIDDLE", "SOLO", [4, 14], 10000),
                p(6, 200, 60, "JUNGLE", "NONE", [4, 12], 8500),
                p(7, 200, 70, "JUNGLE", "NONE", [11, 4], 7000),
                p(8, 200, 80, "MIDDLE", "SOLO", [4, 14], 11000),
            ],
            "participantIdentities": [
                ident(1, "a", "Alpha"), ident(2, "b", "Bravo"), ident(3, "c", "Charlie"),
                ident(6, "f", "Foxtrot"), ident(7, "g", "Golf"), ident(8, "h", "Hotel"),
            ]
        })
    }

    fn none() -> KnownPositions {
        KnownPositions {
            by_riot_id: HashMap::new(),
            by_puuid: HashMap::new(),
        }
    }

    #[test]
    fn mid_laner_faces_enemy_mid_from_lane_guess() {
        let r = record_from_game(&game(), None, "c", &none(), "history").unwrap();
        assert_eq!(r.position.as_deref(), Some("MIDDLE"));
        assert!(r.win);
        assert_eq!(r.me.cs, 110);
        assert_eq!(r.opponent.unwrap().gold, 11000);
    }

    #[test]
    fn jungler_is_the_smite_holder_not_the_lane_label() {
        let r = record_from_game(&game(), None, "b", &none(), "history").unwrap();
        assert_eq!(r.position.as_deref(), Some("JUNGLE"));
        assert_eq!(r.opponent.unwrap().champion_id, 70);
        // The mislabelled top laner gets no guessed opponent.
        let top = record_from_game(&game(), None, "a", &none(), "history").unwrap();
        assert_eq!(top.position, None);
        assert_eq!(top.opponent, None);
    }

    #[test]
    fn live_positions_win_over_the_guess() {
        let live = positions_from_live_players(&[
            json!({ "riotIdGameName": "Alpha", "riotIdTagLine": "EUW", "position": "TOP" }),
            json!({ "riotIdGameName": "Foxtrot", "riotIdTagLine": "EUW", "position": "TOP" }),
        ]);
        let known = KnownPositions {
            by_riot_id: live,
            by_puuid: HashMap::new(),
        };
        let r = record_from_game(&game(), None, "a", &known, "live").unwrap();
        assert_eq!(r.position.as_deref(), Some("TOP"));
        assert_eq!(r.opponent.unwrap().champion_id, 60);
    }

    #[test]
    fn eog_positions_by_puuid() {
        let eog = json!({ "teams": [
            { "players": [ { "puuid": "c", "selectedPosition": "MIDDLE" } ] },
            { "players": [ { "puuid": "h", "selectedPosition": "", "detectedTeamPosition": "MIDDLE" } ] }
        ]});
        let known = KnownPositions {
            by_riot_id: HashMap::new(),
            by_puuid: positions_from_eog(&eog),
        };
        let r = record_from_game(&game(), None, "c", &known, "live").unwrap();
        assert_eq!(r.opponent.unwrap().champion_id, 80);
    }

    #[test]
    fn unknown_player_gives_no_record() {
        assert!(record_from_game(&game(), None, "zzz", &none(), "live").is_none());
        assert!(record_from_game(&game(), None, "", &none(), "live").is_none());
    }

    fn rank(t: &str, d: &str, lp: i64) -> RankSnapshot {
        RankSnapshot {
            tier: t.into(),
            division: d.into(),
            lp,
        }
    }

    #[test]
    fn ladder_handles_promotion_demotion_and_apex() {
        assert_eq!(ladder_value(&rank("IRON", "IV", 0)), Some(0));
        assert_eq!(ladder_value(&rank("GOLD", "IV", 60)), Some(1260));
        assert_eq!(ladder_value(&rank("MASTER", "I", 50)), Some(2850));
        assert_eq!(ladder_value(&rank("", "NA", 0)), None);
        assert_eq!(
            lp_change("q", rank("GOLD", "IV", 90), rank("GOLD", "III", 12))
                .unwrap()
                .delta,
            22
        );
        assert_eq!(
            lp_change("q", rank("GOLD", "IV", 0), rank("SILVER", "I", 75))
                .unwrap()
                .delta,
            -25
        );
    }

    #[test]
    fn standing_reads_queue_and_games() {
        let stats = json!({ "queues": [
            { "queueType": "RANKED_SOLO_5x5", "tier": "GOLD", "division": "IV", "leaguePoints": 60, "wins": 2, "losses": 3 },
            { "queueType": "RANKED_FLEX_SR", "tier": "", "division": "NA", "leaguePoints": 0, "wins": 0, "losses": 0 }
        ]});
        let solo = standing_in(&stats, "RANKED_SOLO_5x5").unwrap();
        assert_eq!(solo.rank, Some(rank("GOLD", "IV", 60)));
        assert_eq!((solo.games, solo.provisional), (5, None));
        let flex = standing_in(&stats, "RANKED_FLEX_SR").unwrap();
        assert_eq!((flex.rank, flex.games), (None, 0));
        assert!(standing_in(&stats, "RANKED_TFT").is_none());
    }

    #[test]
    fn standing_reads_placements() {
        // As the client shows it after the first placement game.
        let stats = json!({ "queues": [{
            "queueType": "RANKED_SOLO_5x5", "tier": "GOLD", "division": "III", "leaguePoints": 0,
            "wins": 0, "losses": 1, "isProvisional": true,
            "provisionalGameThreshold": 5, "provisionalGamesRemaining": 4
        }]});
        let s = standing_in(&stats, "RANKED_SOLO_5x5").unwrap();
        assert_eq!((s.games, s.provisional), (1, Some((4, 5))));
    }

    #[test]
    fn tier_is_solo_queues_else_flexs() {
        let queue = |name: &str, tier: &str, provisional: bool| {
            json!({ "queueType": name, "tier": tier, "division": if tier.is_empty() { "NA" } else { "I" },
                "leaguePoints": 10, "isProvisional": provisional })
        };
        let now = |solo: (&str, bool), flex: (&str, bool)| {
            tier_now(&json!({ "queues": [
                queue(FLEX, flex.0, flex.1),
                queue(SOLO, solo.0, solo.1)
            ]}))
        };
        assert_eq!(now(("GOLD", false), ("SILVER", false)).unwrap(), "GOLD");
        assert_eq!(now(("MASTER", false), ("", false)).unwrap(), "MASTER");
        assert_eq!(now(("", false), ("SILVER", false)).unwrap(), "SILVER");
        // an estimate during placements is no rank
        assert_eq!(now(("GOLD", true), ("SILVER", false)).unwrap(), "SILVER");
        assert_eq!(now(("", false), ("", false)).unwrap(), "");
        assert_eq!(
            tier_now(&json!({ "errorCode": "RESOURCE_NOT_FOUND" })),
            None
        );
    }

    #[test]
    fn last_known_tier_comes_from_the_newest_ranked_game() {
        let game = |lp: Option<(&str, &str)>, placed: Option<(&str, &str)>| {
            let mut r =
                record_from_game(&super::tests::game(), None, "c", &none(), "history").unwrap();
            r.lp = lp.map(|(queue, tier)| LpChange {
                queue_type: queue.into(),
                before: rank("IRON", "I", 0),
                after: rank(tier, "IV", 0),
                delta: 20,
            });
            r.placement = placed.map(|(queue, tier)| Placement {
                queue_type: queue.into(),
                played: 5,
                total: 5,
                placed: Some(rank(tier, "IV", 0)),
            });
            r
        };
        assert_eq!(tier_last_known(&[]), "");
        assert_eq!(tier_last_known(&[game(None, None)]), "");
        let mut all = vec![game(Some((FLEX, "EMERALD")), None), game(None, None)];
        assert_eq!(tier_last_known(&all), "EMERALD");
        all.insert(0, game(None, Some((SOLO, "SILVER"))));
        assert_eq!(tier_last_known(&all), "SILVER");
        all.push(game(Some((SOLO, "GOLD")), None));
        assert_eq!(tier_last_known(&all), "GOLD");
    }

    const FLEX: &str = "RANKED_FLEX_SR";

    fn standing(
        rank: Option<RankSnapshot>,
        games: i64,
        provisional: Option<(i64, i64)>,
    ) -> Standing {
        Standing {
            rank,
            games,
            provisional,
        }
    }

    const SOLO: &str = "RANKED_SOLO_5x5";

    #[test]
    fn first_placement_game() {
        let before = standing(None, 0, Some((5, 5)));
        let after = standing(Some(rank("GOLD", "III", 0)), 1, Some((4, 5)));
        let Some(RankOutcome::Placement(p)) = rank_outcome(SOLO, &before, &after) else {
            panic!("not a placement");
        };
        assert_eq!((p.played, p.total, p.placed), (1, 5, None));
    }

    #[test]
    fn provisional_ranks_are_never_compared() {
        // The client's estimate moves between placement games; that is no LP change.
        let before = standing(Some(rank("GOLD", "III", 0)), 1, Some((4, 5)));
        let after = standing(Some(rank("GOLD", "II", 0)), 2, Some((3, 5)));
        assert!(matches!(
            rank_outcome(SOLO, &before, &after),
            Some(RankOutcome::Placement(Placement {
                played: 2,
                placed: None,
                ..
            }))
        ));
    }

    #[test]
    fn last_placement_game_places() {
        let before = standing(Some(rank("GOLD", "II", 0)), 4, Some((1, 5)));
        let after = standing(Some(rank("GOLD", "I", 12)), 5, None);
        let Some(RankOutcome::Placement(p)) = rank_outcome(SOLO, &before, &after) else {
            panic!("not a placement");
        };
        assert_eq!((p.played, p.total), (5, 5));
        assert_eq!(p.placed, Some(rank("GOLD", "I", 12)));
    }

    #[test]
    fn ranked_game_changes_lp() {
        let before = standing(Some(rank("GOLD", "IV", 60)), 5, None);
        let after = standing(Some(rank("GOLD", "IV", 85)), 6, None);
        let Some(RankOutcome::Lp(lp)) = rank_outcome(SOLO, &before, &after) else {
            panic!("not an LP change");
        };
        assert_eq!(lp.delta, 25);
    }

    #[test]
    fn no_outcome_without_a_rank_after() {
        let before = standing(None, 0, None);
        let after = standing(None, 1, None);
        assert!(rank_outcome(SOLO, &before, &after).is_none());
    }
}
