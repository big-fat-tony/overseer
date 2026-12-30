//! What stands on the small map and how large, where the pack has the game's marks for it.
use crate::format::{BuildingKind, UnitKind};

/// What marks a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    /// The pack's picture of this name.
    Mark(&'static str),
    /// Our own sign: what the game shows for it is not known.
    Ours,
    /// Nothing: the small ones of a camp, whose large one stands for all.
    None,
}
/// Every name that `unit` and `building` give.
pub const NAMES: [&str; 30] = [
    "turret",
    "turret_1",
    "turret_2",
    "turret_3",
    "turret_4",
    "turret_5",
    "ward",
    "ward_ending",
    "ward_enemy",
    "control",
    "control_enemy",
    "farsight",
    "farsight_enemy",
    "plant",
    "inhibitor",
    "nexus",
    "minion",
    "camp",
    "lesser_camp",
    "baron",
    "herald",
    "grub",
    "dragon",
    "dragon_air",
    "dragon_chemtech",
    "dragon_earth",
    "dragon_elder",
    "dragon_fire",
    "dragon_hextech",
    "dragon_water",
];
/// `name`: the game's, for monsters.
pub fn unit(kind: UnitKind, name: Option<&str>) -> Sign {
    use UnitKind::*;
    let name = name.unwrap_or("").to_lowercase();
    Sign::Mark(match kind {
        Melee | Caster | Siege | Super => "minion",
        Baron => "baron",
        Herald => "herald",
        Grub => "grub",
        Dragon => {
            let of = name.rsplit('_').next().unwrap_or("");
            NAMES.iter().find(|n| n.strip_prefix("dragon_") == Some(of)).copied().unwrap_or("dragon")
        }
        // the two that give a buff
        Monster if name.ends_with("_blue") || name.ends_with("_red") => "camp",
        Monster | Scuttle => "lesser_camp",
        SmallMonster => return Sign::None,
        Other if name.starts_with("sru_plant_") => "plant",
        WardTrinket | WardStealth | WardControl | WardFarsight | Other => return Sign::Ours,
    })
}
pub fn building(kind: BuildingKind) -> Option<&'static str> {
    match kind {
        BuildingKind::Outer | BuildingKind::Inner | BuildingKind::Inhibitor | BuildingKind::Nexus => Some("turret"),
        BuildingKind::Crystal => Some("inhibitor"),
        BuildingKind::Fountain | BuildingKind::Core => None,
    }
}
/// A turret that has so many parts of its health left, each ending where a plating falls. None: it has no such parts.
pub fn turret(left: Option<usize>) -> &'static str {
    left.and_then(|n| ["turret_1", "turret_2", "turret_3", "turret_4", "turret_5"].get(n.checked_sub(1)?).copied()).unwrap_or("turret")
}
/// A ward; `left`: seconds it still stands, if that is known and may be told. The last half minute it is only an outline.
pub fn ward(kind: UnitKind, enemy: bool, left: Option<f64>) -> Option<&'static str> {
    use UnitKind::*;
    Some(match (kind, enemy) {
        (WardTrinket | WardStealth, false) if left.is_some_and(|s| s <= 30.) => "ward_ending",
        (WardTrinket | WardStealth, false) => "ward",
        (WardTrinket | WardStealth, true) => "ward_enemy",
        (WardControl, false) => "control",
        (WardControl, true) => "control_enemy",
        (WardFarsight, false) => "farsight",
        (WardFarsight, true) => "farsight_enemy",
        _ => return None,
    })
}
/// When a camp comes back, as the small map has it: the words, their colour, and how large on a map of width 1.
pub fn back(ms: f64) -> (String, &'static str, f64) {
    const WHITE: &str = "#f0f0ea";
    match (ms / 1000.).ceil().max(0.) as u32 {
        s if s > 120 => ("2m+".into(), WHITE, 0.045),
        s if s >= 60 => (format!("{}:{:02}", s / 60, s % 60), WHITE, 0.045),
        s => (s.to_string(), if s < 10 { "#ffd92e" } else { WHITE }, 0.053),
    }
}
/// What kind of great monster a camp of this name has, whose fall is told to both teams. None: it is another camp.
pub fn great(camp: &str) -> Option<UnitKind> {
    match camp {
        "baron" => Some(UnitKind::Baron),
        "herald" => Some(UnitKind::Herald),
        "grubs" => Some(UnitKind::Grub),
        n if n.starts_with("dragon") => Some(UnitKind::Dragon),
        _ => None,
    }
}
/// The mark of a camp, by the name the replay has for it.
pub fn camp(name: &str) -> Sign {
    unit(great(name).unwrap_or(UnitKind::Monster), Some(&format!("_{name}")))
}
/// On a small map this wide a mark has the size that its file says. That it is so is assumed: with it a champion is as large as on pictures of the game.
const FULL: f64 = 1024.;
/// A mark's width in pixels on a small map `wide` pixels wide; `pixel`: one of the game's own drawing, on which `least` counts.
pub fn size(size: f32, least: f32, wide: f64, pixel: f64) -> f64 {
    f64::from(size) * (wide / FULL).max(f64::from(least) * pixel)
}
/// A champion's: as the game's own.
pub const CHAMPION: [f32; 2] = [80., 0.33];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragons_have_their_own_mark_and_an_unknown_one_the_plain_mark() {
        let of = |n| unit(UnitKind::Dragon, n);
        assert_eq!((of(Some("X_Dragon_Fire")), of(Some("X_Dragon_New")), of(None)), (Sign::Mark("dragon_fire"), Sign::Mark("dragon"), Sign::Mark("dragon")));
    }
    #[test]
    fn a_camp_has_one_mark() {
        let of = |k, n| unit(k, Some(n));
        assert_eq!(of(UnitKind::Monster, "X_Blue"), Sign::Mark("camp"));
        assert_eq!(of(UnitKind::Monster, "X_Gromp"), Sign::Mark("lesser_camp"));
        assert_eq!(of(UnitKind::SmallMonster, "X_KrugMini"), Sign::None);
    }
    #[test]
    fn a_turret_tells_how_many_parts_are_left() {
        assert_eq!([Some(5), Some(1), Some(0), Some(6), None].map(turret), ["turret_5", "turret_1", "turret", "turret", "turret"]);
    }
    #[test]
    fn an_own_ward_is_an_outline_before_it_ends_and_an_enemys_tells_nothing() {
        let of = |enemy, left| ward(UnitKind::WardTrinket, enemy, left).unwrap();
        assert_eq!([of(false, Some(31.)), of(false, Some(29.)), of(false, None), of(true, Some(5.))], ["ward", "ward_ending", "ward", "ward_enemy"]);
        assert_eq!(ward(UnitKind::Melee, false, None), None);
    }
    #[test]
    fn the_time_of_a_camp_is_written_as_in_the_game() {
        let of = |s: f64| back(s * 1000.).0;
        assert_eq!([121., 108., 60., 58.2, 9., 0.5].map(of), ["2m+", "1:48", "1:00", "59", "9", "1"]);
        assert!(back(9000.).1 != back(10_000.).1 && back(50_000.).1 == back(100_000.).1, "yellow for the last seconds");
    }
    #[test]
    fn a_camp_has_the_mark_of_its_monster() {
        assert_eq!(["red", "gromp", "baron", "grubs", "dragon_fire"].map(camp), ["camp", "lesser_camp", "baron", "grub", "dragon_fire"].map(Sign::Mark));
    }
    #[test]
    fn marks_grow_with_the_map_but_do_not_get_too_small() {
        assert_eq!(size(80., 0.33, 512., 1.), 40.);
        assert!((size(80., 0.33, 200., 1.) - 26.4).abs() < 1e-4, "at least a third");
        assert!((size(80., 0.33, 200., 0.5) - 15.625).abs() < 1e-4, "of a small picture less");
    }
}
