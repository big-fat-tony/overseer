use serde::{Deserialize, Serialize};

/// Summoner spells for a build: a default pair, changed by the first rule that matches the
/// draft: enough of its enemies locked in, and its ally (if it names any) on our team.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpellPlan {
    /// Two summoner spell ids, e.g. [21, 4] for Barrier + Flash.
    pub default: Vec<i32>,
    #[serde(default)]
    pub rules: Vec<SpellRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpellRule {
    pub spells: Vec<i32>,
    /// Champion names (as Data Dragon spells them) to count on the enemy team.
    #[serde(default)]
    pub vs: Vec<String>,
    /// How many of `vs` must be on the enemy team. 0 or 1: any one of them.
    #[serde(default = "one", rename = "minCount")]
    pub min_count: usize,
    /// Allies, any one of whom must be on our team (e.g. Ghost with Braum). Empty: no condition.
    #[serde(default)]
    pub with: Vec<String>,
    /// Shown in the editor, e.g. "High CC threats".
    #[serde(default)]
    pub note: String,
}

fn one() -> usize {
    1
}

fn count_in(names: &[String], team: &[String]) -> usize {
    names
        .iter()
        .filter(|n| team.iter().any(|t| t.eq_ignore_ascii_case(n)))
        .count()
}

impl SpellRule {
    fn matches(&self, enemy_names: &[String], ally_names: &[String]) -> bool {
        if self.vs.is_empty() && self.with.is_empty() {
            return false;
        }
        let enemies_ok =
            self.vs.is_empty() || count_in(&self.vs, enemy_names) >= self.min_count.max(1);
        let ally_ok = self.with.is_empty() || count_in(&self.with, ally_names) > 0;
        enemies_ok && ally_ok
    }
}

impl SpellPlan {
    /// The pair to take in this draft. `None` if the plan isn't a usable pair.
    pub fn decide(&self, enemy_names: &[String], ally_names: &[String]) -> Option<[i32; 2]> {
        let spells = self
            .rules
            .iter()
            .find(|r| r.matches(enemy_names, ally_names))
            .map(|r| &r.spells)
            .unwrap_or(&self.default);

        match spells.as_slice() {
            [a, b] if a != b && *a > 0 && *b > 0 => Some([*a, *b]),
            _ => None,
        }
    }
}

/// Puts `wanted` into the two slots, keeping any spell the player already has in the slot
/// it's in, so Flash stays on the player's usual key.
pub fn arrange(wanted: [i32; 2], current: [i32; 2]) -> [i32; 2] {
    let [a, b] = wanted;
    let has = |s: i32| s == a || s == b;
    let other = |s: i32| if s == a { b } else { a };

    if has(current[0]) && has(current[1]) && current[0] != current[1] {
        current
    } else if has(current[0]) {
        [current[0], other(current[0])]
    } else if has(current[1]) {
        [other(current[1]), current[1]]
    } else {
        wanted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLASH: i32 = 4;
    const BARRIER: i32 = 21;
    const CLEANSE: i32 = 1;
    const EXHAUST: i32 = 3;
    const HEAL: i32 = 7;
    const GHOST: i32 = 6;

    fn plan() -> SpellPlan {
        SpellPlan {
            default: vec![BARRIER, FLASH],
            rules: vec![
                rule(&[CLEANSE, FLASH], &["Leona", "Ashe"], 1, &[]),
                rule(&[EXHAUST, FLASH], &["Zed", "Akali"], 1, &[]),
            ],
        }
    }

    fn rule(spells: &[i32], vs: &[&str], min_count: usize, with: &[&str]) -> SpellRule {
        SpellRule {
            spells: spells.to_vec(),
            vs: names(vs),
            min_count,
            with: names(with),
            note: String::new(),
        }
    }

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn default_without_matching_enemies() {
        assert_eq!(
            plan().decide(&names(&["Jinx", "Thresh"]), &[]),
            Some([BARRIER, FLASH])
        );
        assert_eq!(plan().decide(&[], &[]), Some([BARRIER, FLASH]));
    }

    #[test]
    fn first_matching_rule_wins() {
        assert_eq!(plan().decide(&names(&["zed"]), &[]), Some([EXHAUST, FLASH]));
        assert_eq!(
            plan().decide(&names(&["Zed", "Leona"]), &[]),
            Some([CLEANSE, FLASH])
        );
    }

    #[test]
    fn a_count_needs_that_many_enemies() {
        let p = SpellPlan {
            default: vec![BARRIER, FLASH],
            rules: vec![rule(
                &[EXHAUST, FLASH],
                &["Zed", "Akali", "Kha'Zix"],
                2,
                &[],
            )],
        };
        assert_eq!(p.decide(&names(&["Zed"]), &[]), Some([BARRIER, FLASH]));
        assert_eq!(
            p.decide(&names(&["Zed", "Kha'Zix"]), &[]),
            Some([EXHAUST, FLASH])
        );
    }

    #[test]
    fn an_ally_rule_needs_that_ally() {
        let p = SpellPlan {
            default: vec![BARRIER, FLASH],
            rules: vec![rule(&[GHOST, FLASH], &[], 1, &["Braum"])],
        };
        assert_eq!(p.decide(&[], &names(&["Lulu"])), Some([BARRIER, FLASH]));
        assert_eq!(p.decide(&[], &names(&["braum"])), Some([GHOST, FLASH]));
    }

    #[test]
    fn rules_from_before_counts_read_as_any_one() {
        let r: SpellRule =
            serde_json::from_value(serde_json::json!({ "spells": [1, 4], "vs": ["Leona"] }))
                .unwrap();
        assert_eq!(r.min_count, 1);
        assert!(r.with.is_empty());
    }

    #[test]
    fn rejects_a_broken_pair() {
        let p = SpellPlan {
            default: vec![FLASH],
            rules: vec![],
        };
        assert_eq!(p.decide(&[], &[]), None);
        let p = SpellPlan {
            default: vec![FLASH, FLASH],
            rules: vec![],
        };
        assert_eq!(p.decide(&[], &[]), None);
    }

    #[test]
    fn keeps_spells_on_their_current_keys() {
        // Flash on F (slot 2): Barrier goes on D.
        assert_eq!(arrange([BARRIER, FLASH], [HEAL, FLASH]), [BARRIER, FLASH]);
        // Flash on D (slot 1): stays there.
        assert_eq!(arrange([BARRIER, FLASH], [FLASH, HEAL]), [FLASH, BARRIER]);
        // Already the right pair, either way round: unchanged.
        assert_eq!(
            arrange([BARRIER, FLASH], [FLASH, BARRIER]),
            [FLASH, BARRIER]
        );
        // Nothing in common: use the plan's order.
        assert_eq!(arrange([EXHAUST, FLASH], [HEAL, CLEANSE]), [EXHAUST, FLASH]);
    }
}
