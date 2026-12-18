//! What a champion brings to a draft, as far as drafting cares: crowd control, dive,
//! frontline, tankiness. Built from Data Dragon's tags (Tank, Fighter, Assassin, ...), with
//! short lists for what the tags miss: a support's lockdown, and fighters that dive the backline.

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Traits {
    /// Reliable lockdown to follow up on (a stun, a root, a knock-up).
    pub cc: bool,
    /// Gets onto the backline: assassins and diving fighters.
    pub dive: bool,
    /// Stands in front: tanks and fighters.
    pub frontline: bool,
    pub tank: bool,
    /// Tagged Marksman: usually the bot laner.
    pub marksman: bool,
    /// Tagged Support.
    pub support: bool,
    /// An engage support: the "melee" side of a 2v2 lane. Other supports poke or sustain.
    pub engage: bool,
    /// Base auto-attack range (Data Dragon `stats.attackrange`); 0 when unknown.
    pub attack_range: u32,
}

/// Supports that lane by engaging: one key spell to start an all-in.
const ENGAGE: &[&str] = &[
    "alistar",
    "amumu",
    "blitzcrank",
    "braum",
    "camille",
    "galio",
    "leona",
    "maokai",
    "nautilus",
    "poppy",
    "pyke",
    "rakan",
    "rell",
    "shen",
    "tahmkench",
    "taric",
    "thresh",
];

/// Champions with lockdown that Data Dragon doesn't tag as tanks.
const CC: &[&str] = &[
    "thresh",
    "blitzcrank",
    "rakan",
    "braum",
    "taric",
    "pyke",
    "morgana",
    "lux",
    "zyra",
    "neeko",
    "seraphine",
    "bard",
    "renataglasc",
    "lulu",
    "nami",
    "karma",
    "xerath",
    "brand",
    "velkoz",
    "sona",
    "swain",
    "elise",
];

/// Fighters and tanks that dive the backline, beyond those tagged Assassin.
const DIVE: &[&str] = &[
    "camille", "irelia", "vi", "jarvaniv", "wukong", "xinzhao", "hecarim", "leesin", "kayn",
    "ambessa", "briar", "yone", "yasuo", "renekton", "diana", "zac", "malphite", "warwick",
    "volibear", "belveth", "nidalee", "olaf", "singed",
];

/// "Jarvan IV" -> "jarvaniv", "Kha'Zix" -> "khazix".
pub fn normalize(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub fn classify(name: &str, tags: &[String]) -> Traits {
    let key = normalize(name);
    let has = |t: &str| tags.iter().any(|x| x.eq_ignore_ascii_case(t));

    let tank = has("Tank");
    // Marksmen tagged Assassin (Twitch, Akshan) don't dive.
    let dive = (has("Assassin") && !has("Marksman")) || DIVE.contains(&key.as_str());
    Traits {
        cc: tank || CC.contains(&key.as_str()),
        dive,
        frontline: tank || has("Fighter"),
        tank,
        marksman: has("Marksman"),
        support: has("Support"),
        engage: ENGAGE.contains(&key.as_str()),
        attack_range: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn tank_support_is_cc_frontline_and_tank() {
        let t = classify("Leona", &tags(&["Tank", "Support"]));
        assert_eq!(
            t,
            Traits {
                cc: true,
                dive: false,
                frontline: true,
                tank: true,
                marksman: false,
                support: true,
                engage: true,
                attack_range: 0,
            }
        );
    }

    #[test]
    fn engage_supports_are_listed_and_enchanters_are_not() {
        assert!(classify("Tahm Kench", &tags(&["Support", "Tank"])).engage);
        assert!(!classify("Lulu", &tags(&["Support", "Mage"])).engage);
        assert!(classify("Lulu", &tags(&["Support", "Mage"])).support);
    }

    #[test]
    fn listed_support_without_tank_tag_has_cc() {
        assert!(classify("Thresh", &tags(&["Support", "Fighter"])).cc);
        assert!(!classify("Soraka", &tags(&["Support", "Mage"])).cc);
    }

    #[test]
    fn assassins_and_listed_fighters_dive() {
        assert!(classify("Zed", &tags(&["Assassin"])).dive);
        assert!(classify("Camille", &tags(&["Fighter"])).dive);
        assert!(!classify("Garen", &tags(&["Fighter", "Tank"])).dive);
    }

    #[test]
    fn marksmen_tagged_assassin_do_not_dive() {
        assert!(!classify("Twitch", &tags(&["Marksman", "Assassin"])).dive);
        assert!(classify("Twitch", &tags(&["Marksman", "Assassin"])).marksman);
    }

    #[test]
    fn names_are_matched_without_spaces_or_punctuation() {
        assert_eq!(normalize("Jarvan IV"), "jarvaniv");
        assert!(classify("Jarvan IV", &tags(&["Tank", "Fighter"])).dive);
    }
}
