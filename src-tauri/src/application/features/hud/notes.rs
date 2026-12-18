//! The HUD's notes (`hud-notes.json` in the app data folder): reminders for your own champion,
//! and what the enemy ADC and support want and how to play around it.

use crate::domain::champ_select::traits::normalize;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct OwnNotes {
    pub lane: Vec<String>,
    pub mid: Vec<String>,
    /// How this champion wins the lane, for the loading screen's plan.
    pub win_con: String,
    /// What to try at level 1.
    pub level1: String,
    /// "short" or "extended": how the champion likes to trade.
    pub trade: String,
}

/// One kind of 2v2 lane, named by the two supports: "ranged-melee" is our ranged support
/// against their engage ("melee") support.
#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Blueprint {
    pub name: String,
    pub goal: String,
    pub points: Vec<String>,
    pub level1: String,
}

/// An engage support's one key spell, and the level it becomes a threat.
#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Engage {
    pub spell: String,
    pub level: u8,
}

#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanNotes {
    /// Engage supports: the "melee" side of a blueprint. Everyone else is "ranged".
    pub engage: HashMap<String, Engage>,
    pub blueprints: HashMap<String, Blueprint>,
    /// When an all-in is worth it.
    pub all_in: String,
}

/// One side's win condition, for the plan.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WinCon {
    /// "you", "yourSupport", "enemyAdc" or "enemySupport".
    pub who: String,
    pub champion: String,
    pub text: String,
    /// "short", "extended" or empty.
    pub trade: String,
}

/// The loading screen's game plan: which kind of lane this is, how each side wins it, and a
/// hypothesis for level 1.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanCard {
    pub blueprint: Option<Blueprint>,
    pub win_cons: Vec<WinCon>,
    pub level1: Vec<String>,
    pub all_in: String,
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct EnemyNotes {
    pub wants: Vec<String>,
    pub play_around: Vec<String>,
    /// "short" or "extended": how the champion likes to trade.
    pub trade: String,
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct AllyNotes {
    pub play_with: Vec<String>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HudNotes {
    #[serde(rename = "self")]
    pub own: HashMap<String, OwnNotes>,
    pub enemy_adc: HashMap<String, EnemyNotes>,
    pub enemy_support: HashMap<String, EnemyNotes>,
    pub ally_support: HashMap<String, AllyNotes>,
    pub plan: PlanNotes,
}

/// Our support: what they want (from the support notes) and how to play with them.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AllyCard {
    pub champion: String,
    pub wants: Vec<String>,
    pub play_with: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OwnCard {
    pub champion: String,
    #[serde(flatten)]
    pub notes: OwnNotes,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EnemyCard {
    pub champion: String,
    #[serde(flatten)]
    pub notes: EnemyNotes,
}

/// What the HUD shows.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HudCards {
    pub own: Option<OwnCard>,
    pub ally_support: Option<AllyCard>,
    pub enemy_adc: Option<EnemyCard>,
    pub enemy_support: Option<EnemyCard>,
    /// The game plan, for the loading screen.
    pub plan: Option<PlanCard>,
    /// "loading" on the loading screen, "lane" before 14:00, then "mid".
    pub phase: String,
    /// Shown from the settings page, not by a game.
    pub dry_run: bool,
    /// The bot lane's four picks as far as known: range, melee or ranged.
    pub lane: Option<Lane>,
}

/// One bot lane pick: its base attack range, and whether it fights in melee.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LanePick {
    pub champion: String,
    pub range: u32,
    /// Range 325 or less (Leona 125, Thresh 450 is ranged).
    pub melee: bool,
    pub marksman: bool,
    /// Not locked: their most played champion lately, a prediction.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub likely: Option<Likely>,
}

/// A predicted pick: played in `games` of their last `of` games.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Likely {
    pub games: u32,
    pub of: u32,
}

impl LanePick {
    pub fn new(champion: &str, range: u32, marksman: bool) -> Self {
        Self {
            champion: champion.to_string(),
            range,
            melee: range <= MELEE_RANGE,
            marksman,
            likely: None,
        }
    }
}

/// Melee champions' attack range tops out here; ranged starts at 425 or so.
pub const MELEE_RANGE: u32 = 325;

/// The bot lane's picks, each once it is known.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Lane {
    pub own: Option<LanePick>,
    pub ally_support: Option<LanePick>,
    pub enemy_adc: Option<LanePick>,
    pub enemy_support: Option<LanePick>,
}

impl Lane {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    /// We play a marksman: the HUD's range strip has something to say.
    pub fn own_marksman(&self) -> bool {
        self.own.as_ref().is_some_and(|o| o.marksman)
    }
}

impl HudCards {
    /// Anything to show: a card, or the attack ranges.
    pub fn has_any(&self) -> bool {
        self.lane.as_ref().is_some_and(Lane::own_marksman)
            || ["own", "allySupport", "enemyAdc", "enemySupport"]
                .iter()
                .any(|c| self.has_card(c))
    }

    /// `card` is a box name: own, allySupport, enemyAdc or enemySupport.
    pub fn has_card(&self, card: &str) -> bool {
        match card {
            "own" => self.own.is_some(),
            "allySupport" => self.ally_support.is_some(),
            "enemyAdc" => self.enemy_adc.is_some(),
            "enemySupport" => self.enemy_support.is_some(),
            "plan" => self.plan.is_some(),
            _ => false,
        }
    }
}

/// Who wins the extended trade, from both ADCs' trade styles.
fn trade_line(ours: &str, theirs: &str, enemy: &str) -> Option<String> {
    match (ours, theirs) {
        ("short", "extended") => Some(format!(
            "{enemy} wins long trades: hit after their spell, then step back"
        )),
        ("extended", "short") => Some(format!(
            "You win the extended trade vs {enemy}: once you start, stay in"
        )),
        ("extended", "extended") | ("short", "short") => {
            Some("Even trade styles: HP, cooldowns and minions decide it".into())
        }
        _ => None,
    }
}

/// Looks a champion up by name, ignoring case, spaces and apostrophes ("Kai'Sa" = "kaisa").
fn find<'a, T>(map: &'a HashMap<String, T>, name: &str) -> Option<(&'a String, &'a T)> {
    let key = normalize(name);
    if key.is_empty() {
        return None;
    }
    map.iter().find(|(k, _)| normalize(k) == key)
}

impl HudNotes {
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                log::warn!("HUD: {} is not valid notes: {e}", path.display());
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    fn ally(&self, name: &str) -> Option<AllyCard> {
        let play = find(&self.ally_support, name);
        let wants = find(&self.enemy_support, name);
        let champion = play.map(|(k, _)| k).or(wants.map(|(k, _)| k))?.clone();
        Some(AllyCard {
            champion,
            wants: wants.map(|(_, n)| n.wants.clone()).unwrap_or_default(),
            play_with: play.map(|(_, n)| n.play_with.clone()).unwrap_or_default(),
        })
    }

    pub fn cards(
        &self,
        own: &str,
        ally_support: &str,
        enemy_adc: &str,
        enemy_support: &str,
    ) -> HudCards {
        let enemy = |map: &HashMap<String, EnemyNotes>, name: &str| {
            find(map, name).map(|(k, n)| EnemyCard {
                champion: k.clone(),
                notes: n.clone(),
            })
        };
        let mut cards = HudCards {
            own: find(&self.own, own).map(|(k, n)| OwnCard {
                champion: k.clone(),
                notes: n.clone(),
            }),
            ally_support: self.ally(ally_support),
            enemy_adc: enemy(&self.enemy_adc, enemy_adc),
            enemy_support: enemy(&self.enemy_support, enemy_support),
            plan: None,
            phase: "lane".into(),
            dry_run: false,
            lane: None,
        };
        cards.plan = self.plan(&cards, ally_support, enemy_support);
        cards
    }

    /// "melee" for an engage support, "ranged" for any other; None when unknown.
    fn side(&self, support: &str) -> Option<&'static str> {
        if normalize(support).is_empty() {
            return None;
        }
        let engage = find(&self.plan.engage, support).is_some();
        Some(if engage { "melee" } else { "ranged" })
    }

    /// What the supports' engage timings say about level 1: who gets to take space.
    fn engage_lines(&self, ally_support: &str, enemy_support: &str) -> Vec<String> {
        let ours = find(&self.plan.engage, ally_support);
        let theirs = find(&self.plan.engage, enemy_support);
        let mut lines = Vec::new();
        if let Some((name, e)) = theirs {
            if e.level >= 2 {
                lines.push(format!(
                    "Their {name} is weak until level {}: take space now",
                    e.level
                ));
            } else {
                lines.push(format!(
                    "Their {name} threatens from level 1: respect {}",
                    e.spell
                ));
            }
        }
        if let Some((name, e)) = ours {
            let ahead = theirs.map(|(_, t)| e.level < t.level).unwrap_or(true);
            if e.level <= 1 && ahead {
                lines.push(format!(
                    "Your {name} wins level 1: stand forward, follow {}",
                    e.spell
                ));
            } else {
                lines.push(format!(
                    "Stay full HP so you can follow your {name}'s {} at level {}",
                    e.spell,
                    e.level.max(1)
                ));
            }
        }
        lines
    }

    fn plan(&self, cards: &HudCards, ally_support: &str, enemy_support: &str) -> Option<PlanCard> {
        let blueprint = match (self.side(ally_support), self.side(enemy_support)) {
            (Some(ours), Some(theirs)) => self
                .plan
                .blueprints
                .get(&format!("{ours}-{theirs}"))
                .cloned(),
            _ => None,
        };

        let mut win_cons = Vec::new();
        let mut push = |who: &str, champion: &str, text: Option<&String>, trade: &str| {
            if let Some(t) = text.filter(|t| !t.is_empty()) {
                win_cons.push(WinCon {
                    who: who.into(),
                    champion: champion.into(),
                    text: t.clone(),
                    trade: trade.into(),
                });
            }
        };
        if let Some(o) = &cards.own {
            push("you", &o.champion, Some(&o.notes.win_con), &o.notes.trade);
        }
        if let Some(a) = &cards.ally_support {
            push("yourSupport", &a.champion, a.wants.first(), "");
        }
        if let Some(e) = &cards.enemy_adc {
            push(
                "enemyAdc",
                &e.champion,
                e.notes.wants.first(),
                &e.notes.trade,
            );
        }
        if let Some(e) = &cards.enemy_support {
            push("enemySupport", &e.champion, e.notes.wants.first(), "");
        }

        let mut level1: Vec<String> = self.engage_lines(ally_support, enemy_support);
        if let (Some(o), Some(e)) = (&cards.own, &cards.enemy_adc) {
            if let Some(line) = trade_line(&o.notes.trade, &e.notes.trade, &e.champion) {
                level1.insert(0, line);
            }
        }
        level1.extend(
            [
                cards.own.as_ref().map(|o| o.notes.level1.clone()),
                blueprint.as_ref().map(|b| b.level1.clone()),
            ]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty()),
        );
        level1.truncate(3);

        if blueprint.is_none() && win_cons.is_empty() {
            return None;
        }
        Some(PlanCard {
            blueprint,
            win_cons,
            level1,
            all_in: self.plan.all_in.clone(),
        })
    }

    pub fn has_enemy_adc(&self, name: &str) -> bool {
        find(&self.enemy_adc, name).is_some()
    }

    pub fn has_enemy_support(&self, name: &str) -> bool {
        find(&self.enemy_support, name).is_some()
    }

    /// The champions with notes, for the dry run's pickers.
    pub fn names(&self) -> serde_json::Value {
        let sorted = |m: Vec<&String>| {
            let mut v: Vec<String> = m.into_iter().cloned().collect();
            v.sort();
            v
        };
        serde_json::json!({
            "own": sorted(self.own.keys().collect()),
            "allySupport": sorted(self.ally_support.keys().collect()),
            "enemyAdc": sorted(self.enemy_adc.keys().collect()),
            "enemySupport": sorted(self.enemy_support.keys().collect()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes() -> HudNotes {
        serde_json::from_value(serde_json::json!({
            "_about": "ignored",
            "self": { "Miss Fortune": { "lane": ["Q bounce"], "mid": ["No R, no fight"],
                                        "winCon": "Short trades", "level1": "Bounce Q", "trade": "short" } },
            "plan": {
                "engage": {
                    "Leona": { "spell": "E", "level": 2 },
                    "Pyke": { "spell": "Q", "level": 1 }
                },
                "blueprints": {
                    "ranged-melee": { "name": "Ranged vs melee", "level1": "Poke while pushing" },
                    "melee-melee": { "name": "Melee vs melee", "level1": "First engage wins" }
                }
            },
            "enemyAdc": { "Kai'Sa": { "wants": ["All-ins"], "playAround": ["Short trades"], "trade": "extended" } },
            "enemySupport": { "Leona": { "wants": ["Engage"], "playAround": ["Poke"] } },
            "allySupport": { "Leona": { "playWith": ["Follow her in"] } }
        }))
        .unwrap()
    }

    #[test]
    fn finds_champions_however_the_game_spells_them() {
        let c = notes().cards("MissFortune", "leona", "kaisa", "Leona");
        let ally = c.ally_support.clone().unwrap();
        assert_eq!(ally.wants, vec!["Engage"]);
        assert_eq!(ally.play_with, vec!["Follow her in"]);
        assert_eq!(c.own.unwrap().notes.lane, vec!["Q bounce"]);
        assert_eq!(c.enemy_adc.unwrap().champion, "Kai'Sa");
        assert_eq!(c.enemy_support.unwrap().notes.play_around, vec!["Poke"]);
    }

    #[test]
    fn the_plan_picks_the_blueprint_from_both_supports() {
        let c = notes().cards("Miss Fortune", "Lulu", "Kai'Sa", "Leona");
        let plan = c.plan.unwrap();
        assert_eq!(plan.blueprint.unwrap().name, "Ranged vs melee");
        assert_eq!(
            plan.level1,
            vec![
                "Kai'Sa wins long trades: hit after their spell, then step back",
                "Their Leona is weak until level 2: take space now",
                "Bounce Q",
            ]
        );
        assert_eq!(plan.win_cons[0].trade, "short");
        let who: Vec<_> = plan.win_cons.iter().map(|w| w.who.as_str()).collect();
        assert_eq!(who, vec!["you", "enemyAdc", "enemySupport"]);

        let c = notes().cards("Miss Fortune", "leona", "Kai'Sa", "Leona");
        assert_eq!(c.plan.unwrap().blueprint.unwrap().name, "Melee vs melee");
    }

    #[test]
    fn the_support_strong_earlier_takes_space_at_level_1() {
        let c = notes().cards("Miss Fortune", "Pyke", "Kai'Sa", "Leona");
        let plan = c.plan.unwrap();
        assert_eq!(
            plan.level1[2],
            "Your Pyke wins level 1: stand forward, follow Q"
        );

        let c = notes().cards("Miss Fortune", "Leona", "Kai'Sa", "Pyke");
        let plan = c.plan.unwrap();
        assert_eq!(
            plan.level1[1],
            "Their Pyke threatens from level 1: respect Q"
        );
        assert_eq!(
            plan.level1[2],
            "Stay full HP so you can follow your Leona's E at level 2"
        );
    }

    #[test]
    fn no_support_known_means_no_blueprint() {
        let c = notes().cards("Miss Fortune", "", "Kai'Sa", "");
        let plan = c.plan.unwrap();
        assert!(plan.blueprint.is_none());
        assert_eq!(plan.win_cons.len(), 2);
    }

    #[test]
    fn champions_without_notes_have_no_card() {
        let c = notes().cards("Ashe", "Lulu", "Jinx", "");
        assert!(c.own.is_none() && c.enemy_adc.is_none() && c.enemy_support.is_none());
        assert!(c.ally_support.is_none());
        assert!(c.plan.is_none() || c.plan.unwrap().win_cons.is_empty());
    }

    #[test]
    fn a_missing_file_is_empty_notes() {
        let n = HudNotes::load(Path::new("does/not/exist.json"));
        assert!(n.own.is_empty());
    }
}
