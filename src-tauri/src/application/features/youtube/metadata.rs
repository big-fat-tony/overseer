//! The YouTube title, description and tags of a recording, built from the recorder's game
//! summary (or, for older recordings, from the file name and the chapters in the file).
//!
//! YouTube rules followed here:
//! - titles at most 100 characters, descriptions at most 5000 bytes, neither may contain `<` or `>`;
//! - a description becomes chapters when it lists timestamps starting at 0:00, at least three,
//!   each chapter at least 10 seconds long. Nothing else in the description looks like a time,
//!   so YouTube cannot mistake it for the chapter list.

use crate::application::features::recorder::game_info::{ChapterMark, GameInfo, TeamMember};

pub const TITLE_MAX_CHARS: usize = 100;
pub const DESCRIPTION_MAX_BYTES: usize = 5000;
pub const MIN_CHAPTER_SECS: u64 = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoMeta {
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
}

/// `<` and `>` are refused by the API.
fn clean(s: &str) -> String {
    s.replace('>', "→")
        .replace('<', "←")
        .replace(['\r', '\n'], " ")
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out = out.trim_end().to_string();
    out.push('…');
    out
}

fn position_name(p: &str) -> &str {
    match p {
        "TOP" => "Top",
        "JUNGLE" => "Jungle",
        "MIDDLE" => "Mid",
        "BOTTOM" => "Bot",
        "UTILITY" => "Support",
        _ => "",
    }
}

fn result_word(r: Option<&str>) -> Option<&'static str> {
    match r {
        Some("Win") => Some("Victory"),
        Some("Lose") => Some("Defeat"),
        _ => None,
    }
}

/// `+31 LP`, `-10 LP`, `±0 LP`.
pub fn lp_text(info: &GameInfo) -> Option<String> {
    Some(match info.lp_delta? {
        0 => "±0 LP".to_string(),
        d => format!("{d:+} LP"),
    })
}

/// What the game did to the rank: the LP change, or the placement ("Placements 2/5",
/// "Placed Gold I") for a placement game.
pub fn rank_change_text(info: &GameInfo) -> Option<String> {
    lp_text(info).or_else(|| info.placement.clone())
}

/// The thumbnail's line under the rank: the LP change, the placement progress, or "Placed"
/// next to the rank placed at.
pub fn thumb_change_text(info: &GameInfo) -> Option<String> {
    lp_text(info).or_else(|| {
        let p = info.placement.as_ref()?;
        Some(if info.rank_after.is_some() {
            "Placed".to_string()
        } else {
            p.clone()
        })
    })
}

fn kda(info: &GameInfo) -> Option<String> {
    Some(format!(
        "{}/{}/{}",
        info.kills?, info.deaths?, info.assists?
    ))
}

/// The enemy in your position, if positions are known.
fn lane_opponent(info: &GameInfo) -> Option<&TeamMember> {
    if info.position.is_empty() {
        return None;
    }
    info.enemies
        .iter()
        .find(|e| e.position == info.position && !e.champion.is_empty())
}

fn with_position<'a>(team: &'a [TeamMember], position: &str) -> Option<&'a str> {
    team.iter()
        .find(|m| m.position == position)
        .map(|m| m.champion.as_str())
}

/// "Jinx + Thresh vs Caitlyn + Lux" for the bot lane, when all four are known.
fn bot_lane(info: &GameInfo) -> Option<String> {
    if info.position != "BOTTOM" && info.position != "UTILITY" {
        return None;
    }
    let a = (
        with_position(&info.allies, "BOTTOM")?,
        with_position(&info.allies, "UTILITY")?,
    );
    let e = (
        with_position(&info.enemies, "BOTTOM")?,
        with_position(&info.enemies, "UTILITY")?,
    );
    Some(format!("{} + {} vs {} + {}", a.0, a.1, e.0, e.1))
}

/// `2026-12-14` from an RFC 3339 time.
fn date_of(started_at: &str) -> Option<&str> {
    started_at
        .get(..10)
        .filter(|d| d.as_bytes().get(4) == Some(&b'-'))
}

/// `14 Dec 2026, 20.31`: written without a colon so YouTube does not read it as a timestamp.
fn played_at(started_at: &str) -> Option<String> {
    let t = chrono::DateTime::parse_from_rfc3339(started_at).ok()?;
    Some(t.format("%-d %b %Y, %H.%M").to_string())
}

/// `31m 12s`, again without a colon.
fn length(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}h {}m {}s", s / 3600, s % 3600 / 60, s % 60)
    } else {
        format!("{}m {}s", s / 60, s % 60)
    }
}

/// `m:ss`, or `h:mm:ss` from an hour.
pub fn timestamp(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

/// Chapters YouTube will accept: whole seconds, first at 0:00, each at least 10 s long
/// (a chapter too close to the previous one is folded into it). Fewer than three: none.
pub fn youtube_chapters(chapters: &[ChapterMark], duration_s: f64) -> Vec<(u64, String)> {
    let mut sorted: Vec<&ChapterMark> = chapters.iter().filter(|c| c.start.is_finite()).collect();
    sorted.sort_by(|a, b| a.start.total_cmp(&b.start));

    let mut out: Vec<(u64, String)> = Vec::new();
    for c in sorted {
        let at = c.start.max(0.0).floor() as u64;
        let title = clean(c.title.trim());
        if title.is_empty() {
            continue;
        }
        match out.last_mut() {
            None if at > 0 => {
                out.push((0, "Start".into()));
                if at < MIN_CHAPTER_SECS {
                    let last = out.last_mut().unwrap();
                    last.1 = format!("{} / {title}", last.1);
                } else {
                    out.push((at, title));
                }
            }
            None => out.push((0, title)),
            Some(last) if at < last.0 + MIN_CHAPTER_SECS => {
                last.1 = format!("{} / {title}", last.1);
            }
            Some(_) => out.push((at, title)),
        }
    }
    // the last chapter runs to the end of the video, so it too needs 10 s
    let end = duration_s.max(0.0).floor() as u64;
    if out.len() > 1 && end < out.last().unwrap().0 + MIN_CHAPTER_SECS {
        let (_, title) = out.pop().unwrap();
        let last = out.last_mut().unwrap();
        last.1 = format!("{} / {title}", last.1);
    }
    for c in &mut out {
        c.1 = truncate_chars(&c.1, 80);
    }
    if out.len() < 3 {
        return Vec::new();
    }
    out
}

pub fn title(info: &GameInfo) -> String {
    let champion = if info.champion.is_empty() {
        "League of Legends"
    } else {
        info.champion.as_str()
    };
    let mut head = champion.to_string();
    if let Some(opp) = lane_opponent(info) {
        head = format!("{head} vs {}", opp.champion);
    }
    let mut parts = vec![head];
    let outcome: Vec<String> = [
        result_word(info.result.as_deref()).map(str::to_string),
        kda(info),
        rank_change_text(info),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !outcome.is_empty() {
        parts.push(outcome.join(" "));
    }
    if let Some(d) = date_of(&info.started_at) {
        parts.push(d.to_string());
    }
    truncate_chars(&clean(&parts.join(" · ")), TITLE_MAX_CHARS)
}

fn team_line(label: &str, team: &[TeamMember]) -> Option<String> {
    if team.is_empty() {
        return None;
    }
    let names: Vec<String> = team
        .iter()
        .map(|m| match position_name(&m.position) {
            "" => m.champion.clone(),
            p => format!("{} ({p})", m.champion),
        })
        .collect();
    Some(format!("{label}: {}", names.join(", ")))
}

pub fn description(info: &GameInfo) -> String {
    let mut head: Vec<String> = Vec::new();
    let champion = if info.champion.is_empty() {
        "Unknown champion"
    } else {
        info.champion.as_str()
    };
    let mut matchup = match lane_opponent(info) {
        Some(o) => format!("{champion} vs {}", o.champion),
        None => champion.to_string(),
    };
    if let Some(lane) = bot_lane(info) {
        matchup = format!("{matchup} (bot lane: {lane})");
    }
    if !position_name(&info.position).is_empty() {
        matchup = format!("{matchup}, {}", position_name(&info.position));
    }
    head.push(matchup);
    if let Some(alt) = &info.alt_account {
        head.push(format!("Played on my alt account: {alt}"));
    }
    let rank = match (info.rank_move.as_deref(), info.rank_after.as_deref()) {
        (Some(m), Some(r)) => Some(format!("{m} to {r}")),
        (None, Some(r)) => Some(format!("now {r}")),
        _ => None,
    };
    let lp = match (lp_text(info), rank) {
        (Some(l), Some(r)) => Some(format!("{l} ({r})")),
        (l, _) => l.or_else(|| info.placement.clone()),
    };
    match (result_word(info.result.as_deref()), lp) {
        (Some(r), Some(l)) => head.push(format!("Result: {r}, {l}")),
        (Some(r), None) => head.push(format!("Result: {r}")),
        (None, Some(l)) => head.push(format!("LP: {l}")),
        _ => {}
    }
    match (kda(info), info.cs) {
        (Some(k), Some(cs)) => head.push(format!("KDA: {k} · {cs} CS")),
        (Some(k), None) => head.push(format!("KDA: {k}")),
        (None, Some(cs)) => head.push(format!("{cs} CS")),
        _ => {}
    }
    if let Some(p) = played_at(&info.started_at) {
        head.push(format!("Played: {p}"));
    } else if let Some(d) = date_of(&info.started_at) {
        head.push(format!("Played: {d}"));
    }
    if info.duration_s > 0.0 {
        head.push(format!("Length: {}", length(info.duration_s)));
    }

    let mut text = head.join("\n");
    let teams: Vec<String> = [
        team_line("Allies", &info.allies),
        team_line("Enemies", &info.enemies),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !teams.is_empty() {
        text.push_str("\n\n");
        text.push_str(&teams.join("\n"));
    }
    text = clean_keep_lines(&text);

    let footer = "\n\nRecorded and uploaded with overseer.";
    let chapters = youtube_chapters(&info.chapters, info.duration_s);
    if !chapters.is_empty() {
        let mut block = String::from("\n\nChapters\n");
        let mut listed = 0;
        for (at, title) in &chapters {
            let line = format!("{} {title}\n", timestamp(*at));
            if text.len() + block.len() + line.len() + footer.len() > DESCRIPTION_MAX_BYTES {
                break;
            }
            block.push_str(&line);
            listed += 1;
        }
        if listed >= 3 {
            text.push_str(block.trim_end());
        }
    }
    text.push_str(footer);
    text
}

fn clean_keep_lines(s: &str) -> String {
    s.split('\n').map(clean).collect::<Vec<_>>().join("\n")
}

pub fn tags(info: &GameInfo) -> Vec<String> {
    let mut tags = vec!["League of Legends".to_string()];
    for name in [
        Some(info.champion.as_str()),
        lane_opponent(info).map(|o| o.champion.as_str()),
    ]
    .into_iter()
    .flatten()
    {
        if !name.is_empty() && !tags.iter().any(|t| t == name) {
            tags.push(clean(name));
        }
    }
    tags
}

pub fn build(info: &GameInfo) -> VideoMeta {
    VideoMeta {
        title: title(info),
        description: description(info),
        tags: tags(info),
    }
}

/// What is known of a recording without a game summary: `2026-12-14_20-31 Jinx.mp4`
/// gives the date, time and champion.
pub fn info_from_file_name(stem: &str) -> GameInfo {
    let mut info = GameInfo::default();
    let (stamp, rest) = stem.split_once(' ').unwrap_or((stem, ""));
    if let Ok(t) = chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d_%H-%M") {
        if let Some(local) = t.and_local_timezone(chrono::Local).single() {
            info.started_at = local.to_rfc3339();
        }
    }
    // drop a " (2)" that made the name unique
    let champion = rest.trim();
    let champion = match champion.rfind(" (") {
        Some(i) if champion.ends_with(')') => &champion[..i],
        _ => champion,
    };
    if champion != "League" {
        info.champion = champion.to_string();
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(c: &str, p: &str) -> TeamMember {
        TeamMember {
            champion: c.into(),
            position: p.into(),
        }
    }

    fn mark(start: f64, title: &str) -> ChapterMark {
        ChapterMark {
            start,
            title: title.into(),
        }
    }

    fn jinx_game() -> GameInfo {
        GameInfo {
            champion: "Jinx".into(),
            account: None,
            alt_account: None,
            position: "BOTTOM".into(),
            allies: vec![
                member("Jinx", "BOTTOM"),
                member("Thresh", "UTILITY"),
                member("Ahri", "MIDDLE"),
            ],
            enemies: vec![
                member("Caitlyn", "BOTTOM"),
                member("Lux", "UTILITY"),
                member("Zed", "MIDDLE"),
            ],
            result: Some("Win".into()),
            kills: Some(8),
            deaths: Some(2),
            assists: Some(10),
            cs: Some(215),
            lp_delta: None,
            rank_after: None,
            rank_move: None,
            placement: None,
            game_start_s: None,
            queue_id: None,
            started_at: "2026-12-14T20:31:05+01:00".into(),
            duration_s: 1872.4,
            chapters: vec![
                mark(0.0, "Start"),
                mark(65.0, "Minions spawn"),
                mark(190.2, "Double kill: Caitlyn"),
                mark(290.0, "Death: Lux"),
                mark(390.0, "Assist: Thresh > Lux"),
                mark(1860.0, "Victory"),
            ],
            edited: None,
        }
    }

    #[test]
    fn title_has_matchup_result_kda_and_date() {
        assert_eq!(
            title(&jinx_game()),
            "Jinx vs Caitlyn · Victory 8/2/10 · 2026-12-14"
        );
    }

    #[test]
    fn title_without_opponent_or_result() {
        let info = GameInfo {
            champion: "Ezreal".into(),
            started_at: "2026-12-14T20:31:05+01:00".into(),
            ..Default::default()
        };
        assert_eq!(title(&info), "Ezreal · 2026-12-14");
        let unknown = GameInfo::default();
        assert_eq!(title(&unknown), "League of Legends");
    }

    #[test]
    fn title_is_capped_and_cleaned() {
        let info = GameInfo {
            champion: format!("<{}>", "A".repeat(150)),
            ..Default::default()
        };
        let t = title(&info);
        assert_eq!(t.chars().count(), TITLE_MAX_CHARS);
        assert!(!t.contains('<') && !t.contains('>'));
        assert!(t.ends_with('…'));
    }

    #[test]
    fn description_lists_game_and_chapters() {
        let d = description(&jinx_game());
        let expected = "Jinx vs Caitlyn (bot lane: Jinx + Thresh vs Caitlyn + Lux), Bot\n\
            Result: Victory\n\
            KDA: 8/2/10 · 215 CS\n\
            Played: 14 Dec 2026, 20.31\n\
            Length: 31m 12s\n\
            \n\
            Allies: Jinx (Bot), Thresh (Support), Ahri (Mid)\n\
            Enemies: Caitlyn (Bot), Lux (Support), Zed (Mid)\n\
            \n\
            Chapters\n\
            0:00 Start\n\
            1:05 Minions spawn\n\
            3:10 Double kill: Caitlyn\n\
            4:50 Death: Lux\n\
            6:30 Assist: Thresh → Lux\n\
            31:00 Victory\n\
            \n\
            Recorded and uploaded with overseer.";
        assert_eq!(d, expected);
        assert!(!d.contains('>') && !d.contains('<'));
    }

    #[test]
    fn description_without_chapters_has_no_timestamps() {
        let info = GameInfo {
            chapters: vec![mark(0.0, "Start")],
            ..jinx_game()
        };
        let d = description(&info);
        assert!(!d.contains("Chapters"));
        assert!(!d.lines().any(|l| l.starts_with("0:00")));
    }

    #[test]
    fn chapters_start_at_zero_and_last_ten_seconds() {
        let ch = youtube_chapters(
            &[
                mark(4.0, "Minions spawn"),
                mark(30.0, "Kill: Zed"),
                mark(35.0, "Double kill: Zed"),
                mark(100.0, "Death"),
                mark(195.0, "Victory"),
            ],
            200.0,
        );
        assert_eq!(
            ch,
            vec![
                (0, "Start / Minions spawn".to_string()),
                (30, "Kill: Zed / Double kill: Zed".to_string()),
                (100, "Death / Victory".to_string()),
            ]
        );
    }

    #[test]
    fn fewer_than_three_chapters_are_dropped() {
        assert!(youtube_chapters(&[mark(0.0, "Start"), mark(60.0, "Kill")], 600.0).is_empty());
    }

    #[test]
    fn lp_change_in_title_and_description() {
        let info = GameInfo {
            lp_delta: Some(31),
            rank_after: Some("Gold III, 1 LP".into()),
            rank_move: Some("promoted".into()),
            ..jinx_game()
        };
        assert_eq!(
            title(&info),
            "Jinx vs Caitlyn · Victory 8/2/10 +31 LP · 2026-12-14"
        );
        assert!(
            description(&info).contains("\nResult: Victory, +31 LP (promoted to Gold III, 1 LP)\n")
        );

        let lost = GameInfo {
            result: Some("Lose".into()),
            lp_delta: Some(-10),
            rank_after: Some("Gold IV, 81 LP".into()),
            ..jinx_game()
        };
        assert!(title(&lost).contains("Defeat 8/2/10 -10 LP"));
        assert!(description(&lost).contains("Result: Defeat, -10 LP (now Gold IV, 81 LP)"));

        let shielded = GameInfo {
            lp_delta: Some(0),
            ..jinx_game()
        };
        assert!(title(&shielded).contains("±0 LP"));
    }

    #[test]
    fn alt_account_is_named_in_the_description() {
        let alt = GameInfo {
            account: Some("Smurf#EUNE".into()),
            alt_account: Some("Smurf#EUNE".into()),
            ..jinx_game()
        };
        assert!(description(&alt).contains("\nPlayed on my alt account: Smurf#EUNE\n"));
        let main = GameInfo {
            account: Some("Preaches#EUW".into()),
            ..jinx_game()
        };
        assert!(!description(&main).contains("alt account"));
    }

    #[test]
    fn placements_show_instead_of_lp() {
        let placing = GameInfo {
            result: Some("Lose".into()),
            placement: Some("Placements 1/5".into()),
            ..jinx_game()
        };
        assert!(title(&placing).contains("Defeat 8/2/10 Placements 1/5 ·"));
        assert!(description(&placing).contains("\nResult: Defeat, Placements 1/5\n"));
        assert_eq!(
            thumb_change_text(&placing).as_deref(),
            Some("Placements 1/5")
        );

        let placed = GameInfo {
            placement: Some("Placed Gold I".into()),
            rank_after: Some("Gold I, 12 LP".into()),
            ..jinx_game()
        };
        assert!(title(&placed).contains("Victory 8/2/10 Placed Gold I ·"));
        assert!(description(&placed).contains("\nResult: Victory, Placed Gold I\n"));
        assert_eq!(thumb_change_text(&placed).as_deref(), Some("Placed"));
    }

    #[test]
    fn timestamps_switch_to_hours() {
        assert_eq!(timestamp(65), "1:05");
        assert_eq!(timestamp(3725), "1:02:05");
    }

    #[test]
    fn description_stays_under_the_limit() {
        let chapters: Vec<ChapterMark> = (0..800)
            .map(|i| {
                mark(
                    i as f64 * 15.0,
                    &format!("Kill number {i} on a very long chapter title"),
                )
            })
            .collect();
        let info = GameInfo {
            chapters,
            duration_s: 20000.0,
            ..jinx_game()
        };
        let d = description(&info);
        assert!(d.len() <= DESCRIPTION_MAX_BYTES, "{}", d.len());
        assert!(d.contains("\n0:00 Kill number 0"));
        assert!(d.ends_with("overseer."));
    }

    #[test]
    fn old_recordings_are_described_from_the_file_name() {
        let info = info_from_file_name("2026-12-14_20-31 Kai'Sa (2)");
        assert_eq!(info.champion, "Kai'Sa");
        assert!(info.started_at.starts_with("2026-12-14T20:31:00"));
        assert_eq!(info_from_file_name("2026-12-14_20-31 League").champion, "");
    }

    #[test]
    fn tags_name_both_champions() {
        assert_eq!(
            tags(&jinx_game()),
            vec!["League of Legends", "Jinx", "Caitlyn"]
        );
    }
}
