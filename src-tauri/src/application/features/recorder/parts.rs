//! What becomes of a game's files once it is over: usually one, and one more for each time the
//! recorder died (`keeper`). Each of them stands for itself, with chapters and a summary in its
//! own time.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::chapters::{self, Chapter, Roster, LEAD_SECS};
use super::game_info::{self, GameInfo};
use super::keeper::Part;

/// What was seen of the game while it was recorded.
pub struct Game<'a> {
    pub me: &'a str,
    pub players: &'a [Value],
    pub events: &'a [Value],
    pub roster: &'a Roster,
    /// (seconds since the recording began, the game's own clock)
    pub clock: &'a [(f64, f64)],
    pub queue_id: Option<i64>,
    pub game_id: Option<i64>,
}

impl Game<'_> {
    /// The game's clock at the start of the video (negative: it starts during loading).
    fn offset(&self, part: &Part, length: f64) -> Option<f64> {
        let own: Vec<(f64, f64)> = (self.clock.iter())
            .map(|(at, t)| (at - part.from, *t))
            .filter(|(at, _)| (0.0..=length).contains(at))
            .collect();
        // one too short to tell goes by the whole recording
        let whole = || game_info::clock_offset(self.clock).map(|o| o + part.from);
        game_info::clock_offset(&own).or_else(whole)
    }

    pub fn of(&self, part: &Part, length: f64) -> (GameInfo, Vec<Chapter>) {
        let offset = self.offset(part, length);
        let chapters = chapters::build(
            self.events,
            self.roster,
            offset.unwrap_or(0.0),
            length,
            LEAD_SECS,
        );
        let began = part.began.to_rfc3339();
        let mut info = game_info::build(
            self.me,
            self.players,
            self.events,
            &chapters,
            &began,
            length,
        );
        info.game_start_s = offset.map(|o| -o);
        info.queue_id = self.queue_id;
        info.game_id = self.game_id;
        (info, chapters)
    }
}

#[derive(Debug)]
pub struct Saved {
    pub path: PathBuf,
    pub length: f64,
    /// How many are in the video, or why none are.
    pub chapters: anyhow::Result<usize>,
}

pub fn longest(saved: &[Saved]) -> Option<&Saved> {
    saved.iter().max_by(|a, b| a.length.total_cmp(&b.length))
}

/// How it went, for the player. `game` seconds were to be recorded, and the recorder ended by
/// itself `stops` times.
pub fn message(saved: &[Saved], broken: &[PathBuf], game: f64, stops: usize) -> String {
    let name = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let mut said: Vec<String> = (saved.iter())
        .map(|s| match &s.chapters {
            Ok(n) => format!("Saved {} with {n} chapters", s.path.display()),
            Err(e) => format!("Saved {} without chapters: {e:#}", s.path.display()),
        })
        .collect();
    if stops > 0 {
        let times = match stops {
            1 => "once".into(),
            n => format!("{n} times"),
        };
        // what is recorded is rounded down
        let minutes = (saved.iter().map(|s| s.length).sum::<f64>() / 60.0).floor();
        let game = (game / 60.0).round().max(minutes);
        let whole = match (saved.len(), stops) {
            (0, _) => String::new(),
            (1, _) => format!(": {minutes} of {game} minutes are in the video"),
            (n, _) => format!(": {minutes} of {game} minutes are in these {n} videos"),
        };
        said.push(format!("The recorder stopped by itself {times}{whole}"));
    }
    for path in broken {
        said.push(match path.exists() {
            true => format!(
                "{} was not finished and can't be played; it stays as it is",
                name(path)
            ),
            false => format!("{} was never written", name(path)),
        });
    }
    said.join(". ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn part(from: f64) -> Part {
        Part {
            path: "a.mp4".into(),
            from,
            began: chrono::Local::now(),
            seen: from,
            lost: None,
        }
    }

    #[test]
    fn each_part_has_the_games_clock_and_only_its_own_chapters() {
        let players = [json!({ "riotId": "Me#1", "championName": "Lux", "team": "ORDER" })];
        let died = |at: f64| json!({ "EventName": "ChampionKill", "EventTime": at, "KillerName": "x", "VictimName": "Me#1" });
        let events = [
            died(100.0),
            died(900.0),
            json!({ "EventName": "GameEnd", "EventTime": 1500.0, "Result": "Win" }),
        ];
        // the game's clock runs 60 s behind the recording's
        let clock: Vec<(f64, f64)> = (0..1600)
            .map(|s| (f64::from(s), f64::from(s) - 60.0))
            .collect();
        let game = Game {
            me: "Me#1",
            players: &players,
            events: &events,
            roster: &Roster::new("Me#1", &players),
            clock: &clock,
            queue_id: Some(420),
            game_id: Some(7),
        };
        let starts = |c: &[Chapter]| c.iter().map(|c| c.start).collect::<Vec<_>>();
        let (info, chapters) = game.of(&part(0.0), 1600.0);
        assert_eq!(starts(&chapters), [0.0, 150.0, 950.0, 1550.0]);
        assert_eq!(info.game_start_s, Some(60.0));

        let (first, chapters) = game.of(&part(0.0), 500.0);
        assert_eq!(starts(&chapters), [0.0, 150.0]);
        let (second, chapters) = game.of(&part(510.5), 1000.0);
        assert_eq!(starts(&chapters), [0.0, 439.5]);
        assert_eq!(
            (first.game_start_s, second.game_start_s),
            (Some(60.0), Some(-450.5))
        );
        assert_eq!((first.game_id, second.game_id), (Some(7), Some(7)));
        // one of a second
        let (short, _) = game.of(&part(700.0), 0.5);
        assert_eq!(short.game_start_s, Some(-640.0));
    }

    fn saved(path: &str, minutes: f64) -> Saved {
        Saved {
            path: path.into(),
            length: minutes * 60.0,
            chapters: Ok(4),
        }
    }

    #[test]
    fn the_message_says_how_much_of_the_game_there_is() {
        let one = [saved("a.mp4", 30.0)];
        assert_eq!(message(&one, &[], 1800.0, 0), "Saved a.mp4 with 4 chapters");
        assert_eq!(
            message(&one, &[], 2100.0, 1),
            "Saved a.mp4 with 4 chapters. The recorder stopped by itself once: 30 of 35 minutes are in the video"
        );
        let two = [saved("a.mp4", 12.0), saved("b.mp4", 22.9)];
        let said = message(&two, &["gone.mp4".into()], 2220.0, 2);
        assert!(
            said.contains("2 times: 34 of 37 minutes are in these 2 videos"),
            "{said}"
        );
        assert!(said.ends_with("gone.mp4 was never written"), "{said}");
        assert_eq!(longest(&two).unwrap().path, Path::new("b.mp4"));
        assert_eq!(
            message(&[], &[], 60.0, 1),
            "The recorder stopped by itself once"
        );
    }
}
