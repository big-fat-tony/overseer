//! A summary of the recorded game, kept beside the video as `<name>.game.json` so other
//! features (the YouTube uploader) can describe the recording without re-reading the game.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

use super::chapters::Chapter;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TeamMember {
    pub champion: String,
    /// TOP, JUNGLE, MIDDLE, BOTTOM or UTILITY; empty in modes without positions.
    #[serde(default)]
    pub position: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterMark {
    /// Seconds into the video.
    pub start: f64,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    pub champion: String,
    /// Riot ID of the account that played, "Name#TAG"; none for older recordings.
    #[serde(default)]
    pub account: Option<String>,
    /// The account, when it is not the player's main account (YouTube setting); worked out
    /// when the game is described, not saved.
    #[serde(skip)]
    pub alt_account: Option<String>,
    #[serde(default)]
    pub position: String,
    /// Your team, you included.
    #[serde(default)]
    pub allies: Vec<TeamMember>,
    #[serde(default)]
    pub enemies: Vec<TeamMember>,
    /// "Win" or "Lose" from the game's end event; none when the recording stopped first.
    #[serde(default)]
    pub result: Option<String>,
    #[serde(default)]
    pub kills: Option<u32>,
    #[serde(default)]
    pub deaths: Option<u32>,
    #[serde(default)]
    pub assists: Option<u32>,
    #[serde(default)]
    pub cs: Option<u32>,
    /// Ranked LP won or lost; filled in from Match Stats, not by the recorder.
    #[serde(default)]
    pub lp_delta: Option<i64>,
    /// Rank after the game, e.g. "Gold III, 1 LP".
    #[serde(default)]
    pub rank_after: Option<String>,
    /// "promoted" or "demoted" when the game changed the division.
    #[serde(default)]
    pub rank_move: Option<String>,
    /// For a placement game instead of an LP change: "Placements 2/5", or "Placed Gold I"
    /// after the last one.
    #[serde(default)]
    pub placement: Option<String>,
    /// Seconds into the video at which the game clock reads 0:00 (after the loading screen).
    #[serde(default)]
    pub game_start_s: Option<f64>,
    /// The League client's queue id (420 ranked solo/duo, 440 ranked flex, 400 normal draft…),
    /// from the client at the start of the game or from Match Stats.
    #[serde(default)]
    pub queue_id: Option<i64>,
    /// The League client's game id, which names the game's replay and match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_id: Option<i64>,
    /// The game's replay (.rofl), once downloaded after the game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay: Option<String>,
    /// When the recording started, RFC 3339 with the local offset.
    pub started_at: String,
    pub duration_s: f64,
    #[serde(default)]
    pub chapters: Vec<ChapterMark>,
    /// Set once the video was replaced by its edited version (loading screen cut, panels drawn
    /// in): the times above are then the edited video's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited: Option<EditMark>,
}

/// How an edited video maps onto the recording it replaced.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditMark {
    /// Seconds cut off the start of the recording.
    pub cut: f64,
    /// Seconds into the original recording at which the game clock read 0:00, when known.
    pub game_start: Option<f64>,
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn names_of(p: &Value) -> Vec<String> {
    let mut names: Vec<String> = ["riotId", "riotIdGameName", "summonerName"]
        .iter()
        .map(|k| str_of(p, k).to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let (game, tag) = (str_of(p, "riotIdGameName"), str_of(p, "riotIdTagLine"));
    if !game.is_empty() && !tag.is_empty() {
        names.push(format!("{game}#{tag}"));
    }
    names
}

/// "Name#TAG" for a player-list entry.
fn riot_id_of(p: &Value) -> Option<String> {
    let (game, tag) = (str_of(p, "riotIdGameName"), str_of(p, "riotIdTagLine"));
    if !game.is_empty() && !tag.is_empty() {
        return Some(format!("{game}#{tag}"));
    }
    Some(str_of(p, "riotId").to_string()).filter(|id| id.contains('#'))
}

fn find_me<'a>(active_name: &str, list: &'a [Value]) -> Option<&'a Value> {
    let game_name = active_name.split('#').next().unwrap_or(active_name);
    list.iter()
        .find(|p| names_of(p).iter().any(|n| n == active_name))
        .or_else(|| {
            list.iter()
                .find(|p| names_of(p).iter().any(|n| n == game_name))
        })
}

fn score(p: &Value, key: &str) -> Option<u32> {
    p.get("scores")?.get(key)?.as_u64().map(|n| n as u32)
}

/// Build the summary from the last `/playerlist` read, the event list and the chapters.
pub fn build(
    active_name: &str,
    list: &[Value],
    events: &[Value],
    chapters: &[Chapter],
    started_at: &str,
    duration_s: f64,
) -> GameInfo {
    let me = find_me(active_name, list);
    let my_team = me.map(|p| str_of(p, "team")).unwrap_or("");
    let member = |p: &Value| TeamMember {
        champion: str_of(p, "championName").to_string(),
        position: str_of(p, "position").to_string(),
    };
    let (allies, enemies) = if my_team.is_empty() {
        (me.map(member).into_iter().collect(), Vec::new())
    } else {
        (
            list.iter()
                .filter(|p| str_of(p, "team") == my_team)
                .map(member)
                .collect(),
            list.iter()
                .filter(|p| str_of(p, "team") != my_team)
                .map(member)
                .collect(),
        )
    };
    let result = events
        .iter()
        .rev()
        .find(|e| str_of(e, "EventName") == "GameEnd")
        .map(|e| str_of(e, "Result").to_string())
        .filter(|r| !r.is_empty());

    GameInfo {
        champion: me
            .map(|p| str_of(p, "championName").to_string())
            .unwrap_or_default(),
        account: me
            .and_then(riot_id_of)
            .or_else(|| Some(active_name.to_string()).filter(|n| n.contains('#'))),
        alt_account: None,
        position: me
            .map(|p| str_of(p, "position").to_string())
            .unwrap_or_default(),
        allies,
        enemies,
        result,
        kills: me.and_then(|p| score(p, "kills")),
        deaths: me.and_then(|p| score(p, "deaths")),
        assists: me.and_then(|p| score(p, "assists")),
        cs: me.and_then(|p| score(p, "creepScore")),
        lp_delta: None,
        rank_after: None,
        rank_move: None,
        placement: None,
        game_start_s: None,
        queue_id: None,
        game_id: None,
        replay: None,
        started_at: started_at.to_string(),
        duration_s,
        chapters: chapters
            .iter()
            .map(|c| ChapterMark {
                start: c.start,
                title: c.title.clone(),
            })
            .collect(),
        edited: None,
    }
}

/// Game time at the start of the video, from `(seconds into the video, game clock)` samples.
/// Only samples where the clock ran in step with the video count: during the loading screen the
/// Live Client reports a clock that does not match the game's. The median survives a pause.
pub fn clock_offset(samples: &[(f64, f64)]) -> Option<f64> {
    let mut diffs: Vec<f64> = samples
        .windows(2)
        .filter(|w| {
            let (de, dg) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
            de > 0.0 && (dg - de).abs() < 0.25 && w[1].1 > 0.0
        })
        .map(|w| w[1].1 - w[1].0)
        .collect();
    if diffs.is_empty() {
        return None;
    }
    diffs.sort_by(f64::total_cmp);
    Some(diffs[diffs.len() / 2])
}

/// `<folder>/<name>.game.json` for `<folder>/<name>.mp4`.
pub fn sidecar_path(video: &Path) -> PathBuf {
    let stem = video
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("recording");
    video.with_file_name(format!("{stem}.game.json"))
}

pub fn write(video: &Path, info: &GameInfo) -> anyhow::Result<()> {
    let path = sidecar_path(video);
    std::fs::write(&path, serde_json::to_vec_pretty(info)?)?;
    Ok(())
}

pub fn read(video: &Path) -> Option<GameInfo> {
    let bytes = std::fs::read(sidecar_path(video)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builds_teams_scores_and_result() {
        let list = vec![
            json!({"riotIdGameName":"Me","riotIdTagLine":"EUW","championName":"Jinx","team":"ORDER","position":"BOTTOM",
                   "scores":{"kills":8,"deaths":2,"assists":10,"creepScore":215}}),
            json!({"riotIdGameName":"Sup","riotIdTagLine":"1","championName":"Thresh","team":"ORDER","position":"UTILITY"}),
            json!({"riotIdGameName":"Foe","riotIdTagLine":"2","championName":"Caitlyn","team":"CHAOS","position":"BOTTOM"}),
        ];
        let events = vec![json!({"EventName":"GameEnd","EventTime":900.0,"Result":"Win"})];
        let chapters = vec![Chapter {
            start: 0.0,
            title: "Start".into(),
        }];
        let info = build(
            "Me#EUW",
            &list,
            &events,
            &chapters,
            "2026-12-14T20:31:00+01:00",
            1800.0,
        );
        assert_eq!(info.champion, "Jinx");
        assert_eq!(info.account.as_deref(), Some("Me#EUW"));
        assert_eq!(info.position, "BOTTOM");
        assert_eq!(info.allies.len(), 2);
        assert_eq!(
            info.enemies,
            vec![TeamMember {
                champion: "Caitlyn".into(),
                position: "BOTTOM".into()
            }]
        );
        assert_eq!(info.result.as_deref(), Some("Win"));
        assert_eq!(
            (info.kills, info.deaths, info.assists, info.cs),
            (Some(8), Some(2), Some(10), Some(215))
        );
        assert_eq!(info.chapters.len(), 1);
    }

    #[test]
    fn clock_offset_ignores_the_loading_screen() {
        // loading screen: the clock sits at 35; the game starts 79 s into the video
        let mut s: Vec<(f64, f64)> = (0..79).map(|e| (e as f64, 35.0)).collect();
        s.extend((79..1500).map(|e| (e as f64 + 0.02, e as f64 - 79.0)));
        let o = clock_offset(&s).unwrap();
        assert!((o + 79.02).abs() < 0.01, "{o}");
        // a minute's pause late in the game does not move it
        let mut paused = s.clone();
        for (e, g) in paused.iter_mut().skip(1400) {
            *g -= (*e - 1400.0).min(60.0);
        }
        assert!((clock_offset(&paused).unwrap() + 79.02).abs() < 0.01);
        assert_eq!(clock_offset(&[(0.0, 35.0), (1.0, 35.0)]), None);
    }

    #[test]
    fn sidecar_sits_beside_the_video() {
        let p = sidecar_path(Path::new("C:\\Rec\\2026-12-14_20-31 Jinx.mp4"));
        assert_eq!(p, PathBuf::from("C:\\Rec\\2026-12-14_20-31 Jinx.game.json"));
    }
}
