//! Per-patch jungle priors (`<patch>.json` next to this file, made by
//! tools/replay/streams/camps/priors.py from decoded replays): where the camps are, when they first
//! spawn and respawn, the CS each gives, clear times, and how junglers move between camps, lanes and base.

use std::collections::HashMap;

use serde::Deserialize;

/// The patch whose priors ship with the app.
pub const DEFAULT_PATCH: &str = "16.24";
const BUILT_IN: &[(&str, &str)] = &[("16.24", include_str!("16.24.json"))];

#[derive(Debug, Clone, Deserialize)]
pub struct CampDef {
    /// `b_blue`, `r_krugs`, `scuttle_top`...: `b_` / `r_` = the blue (100) / red (200) team's jungle
    pub id: String,
    /// blue, red, gromp, wolves, raptors, krugs, scuttle
    #[serde(rename = "type")]
    pub kind: String,
    /// the team whose jungle it is (None: the scuttles)
    pub side: Option<u16>,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TypePrior {
    pub first_spawn: Option<f64>,
    pub respawn: Option<f64>,
    pub cs: u32,
    /// seconds from first hit to clear, after 4:00
    pub clear_s: Option<f64>,
    /// the same before 4:00 (levels 1-3: about twice as long)
    #[serde(default)]
    pub clear_s_early: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SpeedPrior {
    /// camp centre to camp centre over (next first hit - last clear): an effective speed
    pub straight_line_u_per_s: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct LanePrior {
    pub cs_per_s: Option<f64>,
    pub visit_s: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Priors {
    pub patch: Option<String>,
    pub camps: Vec<CampDef>,
    pub types: HashMap<String, TypePrior>,
    #[serde(default)]
    pub clear_s_by_champion: HashMap<String, HashMap<String, Option<f64>>>,
    #[serde(default)]
    pub speed: SpeedPrior,
    #[serde(default)]
    pub lane: LanePrior,
    /// the first thing junglers did (relative labels: own_red, base...) -> count
    #[serde(default)]
    pub starts: HashMap<String, u32>,
    /// the same per champion (his own habits, from every replay of him so far)
    #[serde(default)]
    pub starts_by_champion: HashMap<String, HashMap<String, u32>>,
    /// relative label -> next relative label -> count
    #[serde(default)]
    pub moves: HashMap<String, HashMap<String, u32>>,
    /// relative label -> option -> how often the option was there to pick (a camp only while up)
    #[serde(default)]
    pub moves_avail: HashMap<String, HashMap<String, u32>>,
    /// clears per second a camp stands up by others than him: `camp` (his camps: laners, the other
    /// jungler), `scuttle` (per jungler), `owner_camp` (a camp by its own team's jungler)
    #[serde(default)]
    pub others_per_s: HashMap<String, f64>,
}

impl Priors {
    /// The built-in priors of `patch`, else of the latest patch there are priors for.
    pub fn for_patch(patch: &str) -> Priors {
        let text = BUILT_IN
            .iter()
            .find(|(p, _)| *p == patch)
            .or_else(|| BUILT_IN.iter().find(|(p, _)| *p == DEFAULT_PATCH))
            .map(|(_, t)| *t)
            .unwrap_or(BUILT_IN[0].1);
        Self::parse(text).expect("built-in jungle priors parse")
    }

    pub fn parse(text: &str) -> Result<Priors, serde_json::Error> {
        serde_json::from_str(text)
    }

    pub fn kind(&self, kind: &str) -> Option<&TypePrior> {
        self.types.get(kind)
    }

    pub fn respawn(&self, kind: &str) -> f64 {
        self.kind(kind)
            .and_then(|t| t.respawn)
            .unwrap_or(if kind == "blue" || kind == "red" {
                300.0
            } else {
                135.0
            })
    }

    pub fn first_spawn(&self, kind: &str) -> f64 {
        self.kind(kind).and_then(|t| t.first_spawn).unwrap_or(60.0)
    }

    pub fn cs(&self, kind: &str) -> u32 {
        self.kind(kind).map(|t| t.cs).unwrap_or(4)
    }

    /// How likely `champion` starts at `label` (own_blue...): his own starts weigh 3 games each
    /// against the share over all junglers, so one game of him already moves it.
    pub fn start_weight(&self, champion: &str, label: &str) -> f64 {
        let all: u32 = self.starts.values().sum();
        let share =
            (self.starts.get(label).copied().unwrap_or(0) as f64 + 0.05) / (all as f64 + 1.0);
        match self.starts_by_champion.get(champion) {
            Some(his) => {
                let n: u32 = his.values().sum();
                let own = his.get(label).copied().unwrap_or(0) as f64;
                (3.0 * own + share) / (3.0 * n as f64 + 1.0)
            }
            None => share,
        }
    }

    /// Seconds a camp of `kind` takes before 4:00, scaled to `champion` by his later clears.
    pub fn clear_s_early(&self, champion: &str, kind: &str) -> f64 {
        let late = self.clear_s(champion, kind);
        match self.kind(kind).and_then(|t| t.clear_s_early.zip(t.clear_s)) {
            Some((early, typical)) if typical > 0.0 => early * late / typical,
            _ => late * 1.8,
        }
    }

    /// Seconds `champion` takes to clear a camp of `kind` (his own median when known).
    pub fn clear_s(&self, champion: &str, kind: &str) -> f64 {
        self.clear_s_by_champion
            .get(champion)
            .and_then(|m| m.get(kind).copied().flatten())
            .or_else(|| self.kind(kind).and_then(|t| t.clear_s))
            .unwrap_or(14.0)
    }

    /// How readily a jungler who just did `from` picks `to` when he can: his moves there over the times
    /// it was there to pick (smoothed; without availability counts, over all his moves from `from`).
    pub fn move_rate(&self, from: &str, to: &str) -> f64 {
        let n = self.move_count(from, to) as f64;
        let avail = self
            .moves_avail
            .get(from)
            .and_then(|m| m.get(to))
            .map(|v| f64::from(*v))
            .unwrap_or_else(|| {
                self.moves
                    .get(from)
                    .map(|m| m.values().sum::<u32>())
                    .unwrap_or(0) as f64
            });
        (n + 0.05) / (avail + 1.0)
    }

    pub fn move_count(&self, from: &str, to: &str) -> u32 {
        self.moves
            .get(from)
            .and_then(|m| m.get(to))
            .copied()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_priors_have_every_camp_and_sane_timers() {
        let p = Priors::for_patch("16.24");
        assert_eq!(p.camps.len(), 14, "12 camps and 2 scuttles");
        for kind in ["gromp", "wolves", "raptors", "krugs"] {
            let r = p.respawn(kind);
            assert!((120.0..150.0).contains(&r), "{kind} respawn {r}");
        }
        for kind in ["blue", "red"] {
            let r = p.respawn(kind);
            assert!((280.0..320.0).contains(&r), "{kind} respawn {r}");
        }
        assert!(p.first_spawn("scuttle") > p.first_spawn("blue"));
        for c in &p.camps {
            assert!(c.x > 0.0 && c.x < 15000.0 && c.y > 0.0 && c.y < 15000.0);
        }
    }

    #[test]
    fn an_unknown_patch_falls_back_to_the_latest() {
        let p = Priors::for_patch("99.1");
        assert_eq!(p.patch.as_deref(), Some(DEFAULT_PATCH));
    }

    #[test]
    fn clear_time_prefers_the_champions_own() {
        let p = Priors::parse(
            r#"{"camps":[],"types":{"gromp":{"first_spawn":64,"respawn":132,"cs":4,"clear_s":13}},
                "clear_s_by_champion":{"Ekko":{"gromp":9.5}}}"#,
        )
        .unwrap();
        assert_eq!(p.clear_s("Ekko", "gromp"), 9.5);
        assert_eq!(p.clear_s("Hecarim", "gromp"), 13.0);
    }

    #[test]
    fn a_champions_own_starts_outweigh_the_rest() {
        let p = Priors::parse(
            r#"{"patch":"x","camps":[],"types":{},"starts":{"own_blue":20,"own_red":10},
                "starts_by_champion":{"Ekko":{"own_red":2}}}"#,
        )
        .unwrap();
        assert!(p.start_weight("Ekko", "own_red") > 0.8);
        assert!(p.start_weight("Ekko", "own_blue") < 0.15);
        assert!(p.start_weight("Lillia", "own_blue") > p.start_weight("Lillia", "own_red"));
    }

    #[test]
    fn move_rates_are_per_chance_to_take_it() {
        let p = Priors::parse(
            r#"{"camps":[],"types":{},"moves":{"own_red":{"own_krugs":9,"enemy_blue":1}},
                "moves_avail":{"own_red":{"own_krugs":10,"enemy_blue":10}}}"#,
        )
        .unwrap();
        assert!((p.move_rate("own_red", "own_krugs") - 9.05 / 11.0).abs() < 1e-9);
        assert!(p.move_rate("own_red", "enemy_blue") < 0.1);
        assert!(p.move_rate("nowhere", "own_krugs") < 0.06);
    }
}
