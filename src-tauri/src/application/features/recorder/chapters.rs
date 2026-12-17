//! Turns the Live Client event list of one game into video chapters.
//!
//! Event times are game seconds; a chapter's start is seconds into the video, so the game time
//! at which the recording started is subtracted. Chapters start `lead` seconds before the event
//! so jumping to one shows the fight leading up to it.

use serde_json::Value;

/// How long before its event a chapter starts, so jumping to it shows the fight leading up to it.
pub const LEAD_SECS: f64 = 10.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    /// Seconds into the video.
    pub start: f64,
    pub title: String,
}

#[derive(Debug, Clone)]
struct Player {
    names: Vec<String>,
    champion: String,
    team: String,
}

/// Who is in the game, so event names can be shown as champions and sorted into ally/enemy.
#[derive(Debug, Clone, Default)]
pub struct Roster {
    players: Vec<Player>,
    me: Option<usize>,
}

impl Roster {
    /// `active_name` is what `/liveclientdata/activeplayername` returns (usually `Name#TAG`);
    /// `list` is `/liveclientdata/playerlist`.
    pub fn new(active_name: &str, list: &[Value]) -> Self {
        let players: Vec<Player> = list
            .iter()
            .map(|p| {
                let mut names: Vec<String> = ["riotId", "riotIdGameName", "summonerName"]
                    .iter()
                    .filter_map(|k| p.get(*k).and_then(Value::as_str))
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                names.dedup();
                Player {
                    names,
                    champion: str_of(p, "championName").to_string(),
                    team: str_of(p, "team").to_string(),
                }
            })
            .collect();

        let game_name = active_name.split('#').next().unwrap_or(active_name);
        let me = players
            .iter()
            .position(|p| p.names.iter().any(|n| n == active_name))
            .or_else(|| {
                players
                    .iter()
                    .position(|p| p.names.iter().any(|n| n == game_name))
            });

        Self { players, me }
    }

    fn find(&self, name: &str) -> Option<usize> {
        let game_name = name.split('#').next().unwrap_or(name);
        self.players
            .iter()
            .position(|p| p.names.iter().any(|n| n == name || n == game_name))
    }

    fn is_me(&self, name: &str) -> bool {
        self.me.is_some() && self.find(name) == self.me
    }

    pub fn my_champion(&self) -> Option<&str> {
        self.me.map(|i| self.players[i].champion.as_str())
    }

    fn my_team(&self) -> Option<&str> {
        self.me.map(|i| self.players[i].team.as_str())
    }

    /// A champion name for a player, or a readable name for a turret/minion/monster killer.
    fn display(&self, name: &str) -> String {
        if let Some(i) = self.find(name) {
            return self.players[i].champion.clone();
        }
        if name.starts_with("Turret") {
            return "Turret".into();
        }
        if name.starts_with("Minion") {
            return "Minions".into();
        }
        if name.starts_with("SRU_") {
            return "Monster".into();
        }
        name.to_string()
    }

    /// Team of a player, or of a turret/minion named like `Turret_T2_…` / `Minion_T100…`.
    fn team_of(&self, name: &str) -> Option<String> {
        if let Some(i) = self.find(name) {
            return Some(self.players[i].team.clone());
        }
        team_from_object_id(name)
    }

    /// "Ally" / "Enemy" for whoever got the objective; empty when unknown.
    fn side(&self, killer: &str) -> &'static str {
        match (self.team_of(killer), self.my_team()) {
            (Some(t), Some(mine)) if t == mine => "Ally",
            (Some(_), Some(_)) => "Enemy",
            _ => "",
        }
    }
}

/// `Turret_T1_…`, `Barracks_T2_…`, `Minion_T100…` → ORDER/CHAOS.
fn team_from_object_id(id: &str) -> Option<String> {
    let rest = &id[id.find("_T")? + 2..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    match digits.as_str() {
        "1" | "100" => Some("ORDER".into()),
        "2" | "200" => Some("CHAOS".into()),
        _ => None,
    }
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn dragon_name(kind: &str) -> &str {
    match kind {
        "Fire" => "Infernal",
        "Earth" => "Mountain",
        "Water" => "Ocean",
        "Air" => "Cloud",
        other => other,
    }
}

fn with_side(side: &str, what: &str) -> String {
    if side.is_empty() {
        what.to_string()
    } else {
        format!("{side} {what}")
    }
}

/// Build the chapter list. `offset` is the game time when recording started, `duration` the
/// video length in seconds, `lead` how many seconds before an event its chapter starts.
pub fn build(
    events: &[Value],
    roster: &Roster,
    offset: f64,
    duration: f64,
    lead: f64,
) -> Vec<Chapter> {
    let mut chapters = vec![Chapter {
        start: 0.0,
        title: "Start".into(),
    }];
    let my_team = roster.my_team().unwrap_or("").to_string();

    for ev in events {
        let Some(game_time) = ev.get("EventTime").and_then(Value::as_f64) else {
            continue;
        };
        let t = game_time - offset;
        if t < 0.0 || t > duration {
            continue;
        }
        let at = (t - lead).max(0.0);

        let title = match str_of(ev, "EventName") {
            "MinionsSpawning" => {
                chapters.push(Chapter {
                    start: t,
                    title: "Minions spawn".into(),
                });
                continue;
            }
            "ChampionKill" => {
                let killer = str_of(ev, "KillerName");
                let victim = str_of(ev, "VictimName");
                let assisted = ev
                    .get("Assisters")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).any(|n| roster.is_me(n)))
                    .unwrap_or(false);
                if roster.is_me(killer) {
                    format!("Kill: {}", roster.display(victim))
                } else if roster.is_me(victim) {
                    format!("Death: {}", roster.display(killer))
                } else if assisted {
                    format!(
                        "Assist: {} > {}",
                        roster.display(killer),
                        roster.display(victim)
                    )
                } else {
                    continue;
                }
            }
            "Multikill" => {
                if roster.is_me(str_of(ev, "KillerName")) {
                    let streak = ev.get("KillStreak").and_then(Value::as_u64).unwrap_or(0);
                    let label = match streak {
                        2 => "Double kill",
                        3 => "Triple kill",
                        4 => "Quadra kill",
                        5 => "Penta kill",
                        _ => "Multikill",
                    };
                    if let Some(last) = chapters
                        .iter_mut()
                        .rev()
                        .find(|c| c.title.starts_with("Kill: ") || c.title.contains(" kill: "))
                    {
                        let victim = last
                            .title
                            .split_once(": ")
                            .map(|x| x.1)
                            .unwrap_or("")
                            .to_string();
                        last.title = format!("{label}: {victim}");
                    }
                }
                continue;
            }
            "DragonKill" => {
                let side = roster.side(str_of(ev, "KillerName"));
                let mut s = with_side(
                    side,
                    &format!("{} Dragon", dragon_name(str_of(ev, "DragonType"))),
                );
                if str_of(ev, "Stolen").eq_ignore_ascii_case("true") {
                    s.push_str(" (stolen)");
                }
                s
            }
            "HeraldKill" => with_side(roster.side(str_of(ev, "KillerName")), "Rift Herald"),
            "BaronKill" => with_side(roster.side(str_of(ev, "KillerName")), "Baron"),
            "AtakhanKill" => with_side(roster.side(str_of(ev, "KillerName")), "Atakhan"),
            "HordeKill" => {
                let title = with_side(roster.side(str_of(ev, "KillerName")), "Voidgrubs");
                // one chapter per grub fight, not per grub
                if chapters
                    .iter()
                    .rev()
                    .any(|c| c.title == title && at - c.start < 60.0)
                {
                    continue;
                }
                title
            }
            "TurretKilled" => match team_from_object_id(str_of(ev, "TurretKilled")) {
                Some(owner) if owner == my_team => "Lost turret".into(),
                Some(_) => "Took turret".into(),
                None => "Turret".into(),
            },
            "InhibKilled" => match team_from_object_id(str_of(ev, "InhibKilled")) {
                Some(owner) if owner == my_team => "Lost inhibitor".into(),
                Some(_) => "Took inhibitor".into(),
                None => "Inhibitor".into(),
            },
            "Ace" => {
                if !my_team.is_empty() && str_of(ev, "AcingTeam") == my_team {
                    "Ace".into()
                } else {
                    "Aced".into()
                }
            }
            "GameEnd" => match str_of(ev, "Result") {
                "Win" => "Victory".into(),
                "Lose" => "Defeat".into(),
                _ => "Game end".into(),
            },
            _ => continue,
        };

        chapters.push(Chapter { start: at, title });
    }

    chapters.sort_by(|a, b| a.start.total_cmp(&b.start));
    chapters
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '=' | ';' | '#' | '\\' | '\n') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// FFMETADATA text for `ffmpeg -i video -i meta -map_chapters 1`.
pub fn to_ffmetadata(chapters: &[Chapter], duration: f64) -> String {
    let mut out = String::from(";FFMETADATA1\n");
    let end_ms = (duration * 1000.0).round() as u64;
    for (i, c) in chapters.iter().enumerate() {
        let start = ((c.start * 1000.0).round() as u64).min(end_ms);
        let end = chapters
            .get(i + 1)
            .map(|n| (n.start * 1000.0).round() as u64)
            .unwrap_or(end_ms)
            .clamp(start, end_ms.max(start));
        out.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={start}\nEND={end}\ntitle={}\n",
            escape(&c.title)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn roster() -> Roster {
        let list = vec![
            json!({"riotId":"Me#EUW","riotIdGameName":"Me","summonerName":"Me#EUW","championName":"Ahri","team":"ORDER"}),
            json!({"riotId":"Ally#1","riotIdGameName":"Ally","summonerName":"Ally#1","championName":"Leona","team":"ORDER"}),
            json!({"riotId":"Foe#2","riotIdGameName":"Foe","summonerName":"Foe#2","championName":"Zed","team":"CHAOS"}),
        ];
        Roster::new("Me#EUW", list.as_slice())
    }

    #[test]
    fn my_kills_deaths_assists_and_objectives() {
        let events = vec![
            json!({"EventName":"GameStart","EventTime":0.05}),
            json!({"EventName":"MinionsSpawning","EventTime":65.0}),
            json!({"EventName":"ChampionKill","EventTime":200.0,"KillerName":"Me","VictimName":"Foe","Assisters":[]}),
            json!({"EventName":"Multikill","EventTime":200.0,"KillerName":"Me","KillStreak":2}),
            json!({"EventName":"ChampionKill","EventTime":300.0,"KillerName":"Foe","VictimName":"Me","Assisters":[]}),
            json!({"EventName":"ChampionKill","EventTime":400.0,"KillerName":"Ally","VictimName":"Foe","Assisters":["Me"]}),
            json!({"EventName":"ChampionKill","EventTime":450.0,"KillerName":"Foe","VictimName":"Ally","Assisters":[]}),
            json!({"EventName":"DragonKill","EventTime":500.0,"KillerName":"Foe","DragonType":"Fire","Stolen":"True"}),
            json!({"EventName":"TurretKilled","EventTime":600.0,"TurretKilled":"Turret_T2_R_03_A","KillerName":"Me"}),
            json!({"EventName":"TurretKilled","EventTime":610.0,"TurretKilled":"Turret_T1_L_03_A","KillerName":"Minion_T200L0S01N0003"}),
            json!({"EventName":"HordeKill","EventTime":700.0,"KillerName":"Ally"}),
            json!({"EventName":"HordeKill","EventTime":705.0,"KillerName":"Ally"}),
            json!({"EventName":"GameEnd","EventTime":900.0,"Result":"Win"}),
        ];
        let titles: Vec<(f64, String)> = build(&events, &roster(), 0.0, 1000.0, 10.0)
            .into_iter()
            .map(|c| (c.start, c.title))
            .collect();
        assert_eq!(
            titles,
            vec![
                (0.0, "Start".to_string()),
                (65.0, "Minions spawn".into()),
                (190.0, "Double kill: Zed".into()),
                (290.0, "Death: Zed".into()),
                (390.0, "Assist: Leona > Zed".into()),
                (490.0, "Enemy Infernal Dragon (stolen)".into()),
                (590.0, "Took turret".into()),
                (600.0, "Lost turret".into()),
                (690.0, "Ally Voidgrubs".into()),
                (890.0, "Victory".into()),
            ]
        );
    }

    #[test]
    fn offset_drops_events_before_recording() {
        let events = vec![
            json!({"EventName":"ChampionKill","EventTime":100.0,"KillerName":"Me","VictimName":"Foe"}),
            json!({"EventName":"ChampionKill","EventTime":400.0,"KillerName":"Me","VictimName":"Foe"}),
        ];
        let ch = build(&events, &roster(), 300.0, 1000.0, 10.0);
        assert_eq!(ch.len(), 2);
        assert_eq!(ch[1].start, 90.0);
    }

    #[test]
    fn ffmetadata_ends_each_chapter_at_the_next() {
        let ch = vec![
            Chapter {
                start: 0.0,
                title: "Start".into(),
            },
            Chapter {
                start: 5.5,
                title: "Kill: Zed; =#".into(),
            },
        ];
        let m = to_ffmetadata(&ch, 20.0);
        assert!(m.contains("START=0\nEND=5500\ntitle=Start\n"));
        assert!(m.contains("START=5500\nEND=20000\ntitle=Kill: Zed\\; \\=\\#\n"));
    }
}
