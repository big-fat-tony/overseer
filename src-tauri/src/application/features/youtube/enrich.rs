//! Fills in what an older recording's file name cannot tell (result, KDA, CS, lane opponent)
//! from the Match Stats history, matching the recording to the game by start time.
//!
//! A recording starts at the loading screen, within a minute or so of the game's
//! `played_at`; one started mid-game (overseer opened late) starts during the game.

use crate::application::features::recorder::game_info::{GameInfo, TeamMember};
use crate::domain::match_stats::{ranked_queue_type, MatchRecord, Placement, RankSnapshot};

/// How long before a game's recorded start a recording may begin.
const EARLY_MS: i64 = 5 * 60 * 1000;

/// Recording start in Unix milliseconds, from the summary's RFC 3339 time.
pub fn started_ms(info: &GameInfo) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(&info.started_at)
        .ok()
        .map(|t| t.timestamp_millis())
}

/// Games the recording could belong to, closest start first.
pub fn candidates(records: &[MatchRecord], started_ms: i64) -> Vec<&MatchRecord> {
    let mut found: Vec<&MatchRecord> = records
        .iter()
        .filter(|r| {
            let end = r.played_at + r.duration_s.max(0) * 1000;
            started_ms >= r.played_at - EARLY_MS && started_ms <= end
        })
        .collect();
    found.sort_by_key(|r| (r.played_at - started_ms).abs());
    found
}

/// `Gold III, 1 LP`; apex tiers have no division.
pub fn rank_text(r: &RankSnapshot) -> String {
    let mut tier = r.tier.to_lowercase();
    if let Some(first) = tier.get(..1).map(str::to_uppercase) {
        tier.replace_range(..1, &first);
    }
    if matches!(r.tier.as_str(), "MASTER" | "GRANDMASTER" | "CHALLENGER")
        || r.division.is_empty()
        || r.division == "NA"
    {
        format!("{tier}, {} LP", r.lp)
    } else {
        format!("{tier} {}, {} LP", r.division, r.lp)
    }
}

/// A ranked game whose LP change Match Stats is still waiting for. Imported games and remakes
/// never get one.
/// Whether a game was ranked; None when its queue is not known.
pub fn is_ranked(info: &GameInfo) -> Option<bool> {
    info.queue_id.map(|q| ranked_queue_type(q).is_some())
}

pub fn lp_pending(rec: &MatchRecord) -> bool {
    rec.lp.is_none()
        && rec.placement.is_none()
        && rec.source == "live"
        && ranked_queue_type(rec.queue_id).is_some()
}

/// "Placements 2/5", or "Placed Gold I" once placed.
pub fn placement_text(p: &Placement) -> String {
    match &p.placed {
        Some(r) => {
            let rank = rank_text(r);
            let tier = rank.split(',').next().unwrap_or(&rank);
            format!("Placed {tier}")
        }
        None => format!("Placements {}/{}", p.played, p.total),
    }
}

/// Champion names compare without case, spaces or punctuation ("Kai'Sa" = "Kaisa").
pub fn same_champion(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// Whether the recording can be of this game, as far as its summary knows the score.
pub fn same_score(info: &GameInfo, rec: &MatchRecord) -> bool {
    let same = |a: Option<u32>, b: i64| a.is_none_or(|a| i64::from(a) == b);
    same(info.kills, rec.me.kills)
        && same(info.deaths, rec.me.deaths)
        && same(info.assists, rec.me.assists)
}

/// Fill the fields the recording does not know; anything it knows is kept.
pub fn apply(
    info: &mut GameInfo,
    rec: &MatchRecord,
    my_champion: Option<&str>,
    opponent: Option<&str>,
) {
    if info.game_id.is_none() && same_score(info, rec) {
        info.game_id = Some(rec.game_id);
    }
    if info.champion.is_empty() {
        if let Some(c) = my_champion {
            info.champion = c.to_string();
        }
    }
    if info.position.is_empty() {
        info.position = rec.position.clone().unwrap_or_default();
    }
    if info.queue_id.is_none() {
        info.queue_id = Some(rec.queue_id);
    }
    if rec.remake {
        info.result = Some("Remake".into());
    } else if info.result.is_none() {
        info.result = Some(if rec.win { "Win" } else { "Lose" }.into());
    }
    let n = |x: i64| u32::try_from(x).ok();
    if info.kills.is_none() && info.deaths.is_none() && info.assists.is_none() {
        info.kills = n(rec.me.kills);
        info.deaths = n(rec.me.deaths);
        info.assists = n(rec.me.assists);
    }
    if info.cs.is_none() {
        info.cs = n(rec.me.cs);
    }
    if info.lp_delta.is_none() {
        if let Some(lp) = &rec.lp {
            info.lp_delta = Some(lp.delta);
            info.rank_after = Some(rank_text(&lp.after));
            let division_changed =
                lp.before.tier != lp.after.tier || lp.before.division != lp.after.division;
            info.rank_move = match (division_changed, lp.delta.signum()) {
                (true, 1) => Some("promoted".into()),
                (true, -1) => Some("demoted".into()),
                _ => None,
            };
        }
    }
    if info.lp_delta.is_none() && info.placement.is_none() {
        if let Some(p) = &rec.placement {
            info.placement = Some(placement_text(p));
            if let Some(r) = &p.placed {
                info.rank_after = Some(rank_text(r));
            }
        }
    }
    if info.duration_s <= 0.0 {
        info.duration_s = rec.duration_s as f64;
    }
    if info.allies.is_empty() && !info.champion.is_empty() {
        info.allies.push(TeamMember {
            champion: info.champion.clone(),
            position: info.position.clone(),
        });
    }
    if let (Some(name), false) = (opponent, info.position.is_empty()) {
        if !info.enemies.iter().any(|e| e.position == info.position) {
            info.enemies.push(TeamMember {
                champion: name.to_string(),
                position: info.position.clone(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::features::youtube::metadata;
    use crate::domain::match_stats::PlayerLine;

    fn record(played_at: i64, duration_s: i64, win: bool) -> MatchRecord {
        MatchRecord {
            game_id: played_at,
            played_at,
            duration_s,
            queue_id: 420,
            game_mode: "CLASSIC".into(),
            position: Some("BOTTOM".into()),
            win,
            remake: false,
            me: PlayerLine {
                champion_id: 21,
                kills: 10,
                deaths: 8,
                assists: 9,
                cs: 210,
                gold: 0,
            },
            opponent: Some(PlayerLine {
                champion_id: 145,
                ..Default::default()
            }),
            lp: None,
            placement: None,
            source: "live".into(),
            timeline: None,
        }
    }

    const MIN: i64 = 60_000;

    #[test]
    fn picks_the_game_that_started_with_the_recording() {
        let games = vec![
            record(0, 1800, true),
            record(40 * MIN, 1800, false),
            record(80 * MIN, 1800, true),
        ];
        let c = candidates(&games, 40 * MIN + 20_000);
        assert_eq!(c[0].played_at, 40 * MIN);
        // a recording started mid-game still finds its game
        assert_eq!(candidates(&games, 95 * MIN)[0].played_at, 80 * MIN);
        // between games: nothing
        assert!(candidates(&games, 31 * MIN).is_empty());
    }

    #[test]
    fn ranked_comes_from_the_queue() {
        let mut info = GameInfo::default();
        assert_eq!(is_ranked(&info), None);
        info.queue_id = Some(420);
        assert_eq!(is_ranked(&info), Some(true));
        info.queue_id = Some(440);
        assert_eq!(is_ranked(&info), Some(true));
        info.queue_id = Some(450); // ARAM
        assert_eq!(is_ranked(&info), Some(false));
        // Match Stats fills it in for recordings made before the recorder saved it
        let mut old = GameInfo::default();
        let mut rec = record(1000, 1800, true);
        rec.queue_id = 400;
        apply(&mut old, &rec, None, None);
        assert_eq!(is_ranked(&old), Some(false));
    }

    #[test]
    fn champion_names_match_loosely() {
        assert!(same_champion("Kai'Sa", "Kaisa"));
        assert!(same_champion("Miss Fortune", "MissFortune"));
        assert!(!same_champion("Jinx", "Jhin"));
    }

    #[test]
    fn old_recording_gets_result_kda_and_opponent() {
        let mut info = metadata::info_from_file_name("2026-12-15_19-37 Miss Fortune");
        apply(
            &mut info,
            &record(0, 1888, false),
            Some("Miss Fortune"),
            Some("Kai'Sa"),
        );
        assert_eq!(
            metadata::title(&info),
            "Miss Fortune vs Kai'Sa · Defeat 10/8/9 · 2026-12-15"
        );
        assert_eq!(info.cs, Some(210));
        assert_eq!(info.duration_s, 1888.0);
        assert!(metadata::description(&info).contains("Length: 31m 28s"));
    }

    #[test]
    fn the_game_id_comes_from_the_game_with_the_same_score() {
        let rec = record(7, 1888, false);
        let mut old = metadata::info_from_file_name("2026-12-15_19-37 Miss Fortune");
        apply(&mut old, &rec, None, None);
        assert_eq!(old.game_id, Some(7));
        let mut other = GameInfo {
            kills: Some(1),
            deaths: Some(8),
            assists: Some(9),
            ..Default::default()
        };
        apply(&mut other, &rec, None, None);
        assert_eq!(other.game_id, None);
        let mut known = GameInfo {
            game_id: Some(5),
            ..Default::default()
        };
        apply(&mut known, &rec, None, None);
        assert_eq!(known.game_id, Some(5));
    }

    #[test]
    fn what_the_recording_knows_is_kept() {
        let mut info = GameInfo {
            champion: "Jinx".into(),
            position: "BOTTOM".into(),
            kills: Some(1),
            deaths: Some(1),
            assists: Some(1),
            enemies: vec![TeamMember {
                champion: "Caitlyn".into(),
                position: "BOTTOM".into(),
            }],
            ..Default::default()
        };
        apply(
            &mut info,
            &record(0, 100, true),
            Some("Miss Fortune"),
            Some("Kai'Sa"),
        );
        assert_eq!(info.champion, "Jinx");
        assert_eq!((info.kills, info.result.as_deref()), (Some(1), Some("Win")));
        assert_eq!(info.enemies.len(), 1);
    }

    #[test]
    fn lp_comes_from_the_match_record() {
        use crate::domain::match_stats::LpChange;
        let snap = |tier: &str, division: &str, lp: i64| RankSnapshot {
            tier: tier.into(),
            division: division.into(),
            lp,
        };
        let mut rec = record(0, 1800, true);
        assert!(lp_pending(&rec));
        rec.lp = Some(LpChange {
            queue_type: "RANKED_SOLO_5x5".into(),
            before: snap("GOLD", "IV", 70),
            after: snap("GOLD", "III", 1),
            delta: 31,
        });
        assert!(!lp_pending(&rec));
        // a recording that knows everything else still gets its LP
        let mut info = GameInfo {
            result: Some("Win".into()),
            kills: Some(9),
            deaths: Some(5),
            assists: Some(7),
            ..Default::default()
        };
        apply(&mut info, &rec, None, None);
        assert_eq!(info.lp_delta, Some(31));
        assert_eq!(info.rank_after.as_deref(), Some("Gold III, 1 LP"));
        assert_eq!(info.rank_move.as_deref(), Some("promoted"));
        assert_eq!(rank_text(&snap("MASTER", "I", 120)), "Master, 120 LP");

        let mut imported = record(0, 1800, true);
        imported.source = "history".into();
        assert!(!lp_pending(&imported));
        let mut normal = record(0, 1800, true);
        normal.queue_id = 400;
        assert!(!lp_pending(&normal));
    }

    #[test]
    fn placement_comes_from_the_match_record() {
        let mut rec = record(0, 1800, false);
        rec.placement = Some(Placement {
            queue_type: "RANKED_SOLO_5x5".into(),
            played: 1,
            total: 5,
            placed: None,
        });
        assert!(!lp_pending(&rec));
        let mut info = GameInfo::default();
        apply(&mut info, &rec, None, None);
        assert_eq!(info.placement.as_deref(), Some("Placements 1/5"));
        assert_eq!((info.lp_delta, info.rank_after.as_deref()), (None, None));

        rec.placement = Some(Placement {
            queue_type: "RANKED_SOLO_5x5".into(),
            played: 5,
            total: 5,
            placed: Some(RankSnapshot {
                tier: "GOLD".into(),
                division: "I".into(),
                lp: 12,
            }),
        });
        let mut info = GameInfo::default();
        apply(&mut info, &rec, None, None);
        assert_eq!(info.placement.as_deref(), Some("Placed Gold I"));
        assert_eq!(info.rank_after.as_deref(), Some("Gold I, 12 LP"));
    }

    #[test]
    fn remakes_say_remake_and_wait_for_their_lp() {
        let mut info = GameInfo::default();
        let mut r = record(0, 200, false);
        r.remake = true;
        apply(&mut info, &r, None, None);
        assert_eq!(info.result.as_deref(), Some("Remake"));
        // whether it cost LP decides whether it's uploaded
        r.source = "live".into();
        r.queue_id = 420;
        assert!(lp_pending(&r));
    }
}
