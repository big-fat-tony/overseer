//! The three kinds of support a marksman is picked around (Tonirel's ADC drafting rule, see
//! docs/wtl-wiki/wiki/concepts/support-classes.md): engage, enchanter, or anything else.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pillar {
    /// Melee CC supports that start fights: Leona, Nautilus, Rell, ...
    Engage,
    /// Shields, heals and peel: Lulu, Milio, Nami, ... and Braum as a peeler.
    Enchanter,
    /// Mages, poke, roamers and off-meta picks.
    Other,
}

impl Pillar {
    pub const ALL: [Pillar; 3] = [Pillar::Engage, Pillar::Enchanter, Pillar::Other];

    pub fn parse(s: &str) -> Option<Pillar> {
        match s.trim().to_ascii_lowercase().as_str() {
            "engage" => Some(Pillar::Engage),
            "enchanter" => Some(Pillar::Enchanter),
            "other" => Some(Pillar::Other),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Pillar::Engage => "engage",
            Pillar::Enchanter => "enchanter",
            Pillar::Other => "other",
        }
    }
}

/// A champion's name as a lookup key: lower case letters and digits only ("Renata Glasc" ->
/// "renataglasc", "Vel'Koz" -> "velkoz").
pub fn key(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

const ENGAGE: &[&str] = &[
    "Leona",
    "Nautilus",
    "Rell",
    "Alistar",
    "Thresh",
    "Blitzcrank",
    "Pyke",
    "Rakan",
    "Maokai",
    "Poppy",
];

const ENCHANTER: &[&str] = &[
    "Lulu",
    "Milio",
    "Nami",
    "Janna",
    "Soraka",
    "Yuumi",
    "Karma",
    "Sona",
    "Renata Glasc",
    "Braum",
];

/// Which pillar a support champion (by name, any spelling `key` accepts) belongs to. Every
/// champion that is neither engage nor enchanter counts as other.
pub fn of_support(name: &str) -> Pillar {
    let k = key(name);
    let listed = |names: &[&str]| names.iter().any(|n| key(n) == k);
    if listed(ENGAGE) {
        Pillar::Engage
    } else if listed(ENCHANTER) {
        Pillar::Enchanter
    } else {
        Pillar::Other
    }
}

/// The engage and enchanter supports by name, as the client spells them, with their pillar.
/// Every other champion is `Other`.
pub fn listed() -> impl Iterator<Item = (&'static str, Pillar)> {
    ENGAGE
        .iter()
        .map(|n| (*n, Pillar::Engage))
        .chain(ENCHANTER.iter().map(|n| (*n, Pillar::Enchanter)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_fall_into_their_pillar() {
        assert_eq!(of_support("Leona"), Pillar::Engage);
        assert_eq!(of_support("Renata Glasc"), Pillar::Enchanter);
        assert_eq!(of_support("Braum"), Pillar::Enchanter);
        assert_eq!(of_support("Vel'Koz"), Pillar::Other);
        assert_eq!(of_support("Bard"), Pillar::Other);
    }

    #[test]
    fn parses_its_own_names() {
        for p in Pillar::ALL {
            assert_eq!(Pillar::parse(p.name()), Some(p));
        }
        assert_eq!(Pillar::parse("tank"), None);
    }
}
