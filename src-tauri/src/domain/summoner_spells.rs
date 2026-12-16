use serde::{Deserialize, Serialize};

/// Summoner spells for a build: a default pair, changed by the first rule whose
/// enemy champions show up in champ select.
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
    /// Champion names (as Data Dragon spells them); any one on the enemy team triggers the rule.
    pub vs: Vec<String>,
    /// Shown in the editor, e.g. "High CC threats".
    #[serde(default)]
    pub note: String,
}

impl SpellPlan {
    /// The pair to take against these enemies. `None` if the plan isn't a usable pair.
    pub fn decide(&self, enemy_names: &[String]) -> Option<[i32; 2]> {
        let has_enemy = |vs: &[String]| {
            vs.iter()
                .any(|v| enemy_names.iter().any(|e| e.eq_ignore_ascii_case(v)))
        };

        let spells = self
            .rules
            .iter()
            .find(|r| has_enemy(&r.vs))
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

    fn plan() -> SpellPlan {
        SpellPlan {
            default: vec![BARRIER, FLASH],
            rules: vec![
                SpellRule {
                    spells: vec![CLEANSE, FLASH],
                    vs: vec!["Leona".into(), "Ashe".into()],
                    note: String::new(),
                },
                SpellRule {
                    spells: vec![EXHAUST, FLASH],
                    vs: vec!["Zed".into(), "Akali".into()],
                    note: String::new(),
                },
            ],
        }
    }

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn default_without_matching_enemies() {
        assert_eq!(
            plan().decide(&names(&["Jinx", "Thresh"])),
            Some([BARRIER, FLASH])
        );
        assert_eq!(plan().decide(&[]), Some([BARRIER, FLASH]));
    }

    #[test]
    fn first_matching_rule_wins() {
        assert_eq!(plan().decide(&names(&["zed"])), Some([EXHAUST, FLASH]));
        assert_eq!(
            plan().decide(&names(&["Zed", "Leona"])),
            Some([CLEANSE, FLASH])
        );
    }

    #[test]
    fn rejects_a_broken_pair() {
        let p = SpellPlan {
            default: vec![FLASH],
            rules: vec![],
        };
        assert_eq!(p.decide(&[]), None);
        let p = SpellPlan {
            default: vec![FLASH, FLASH],
            rules: vec![],
        };
        assert_eq!(p.decide(&[]), None);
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
