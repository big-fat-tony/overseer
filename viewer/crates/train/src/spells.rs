//! The enemy's spells in the last-hitting game: when they are learned, how long they take to come back, and what they do. Only those that the trainer
//! has a shot for ([`crate::book`]); a level spent on another one shows and does nothing.
//!
//! Cooldowns are Riot's Data Dragon's (`champion/<name>.json`, `cooldown`) for patch 16.24, without ability haste. What a hit takes is not here: that is
//! the installed game's, and comes from the pack's `numbers`; only what Data Dragon's words about the ability call it stands here. Nobody has ability
//! power, for everybody begins with Doran's Blade.
use crate::book::Shot;
use crate::stats::{BLADE, Body, through};
use ovr_scene::numbers::{Numbers, Share, Stat};
use Kind::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Physical,
    Magic,
}
const Q: u8 = 0;
const W: u8 = 1;
const E: u8 = 2;
const R: u8 = 3;
/// At the first rank, and so much more with each, in seconds.
type Ranks = [f64; 2];
struct Row {
    champion: &'static str,
    slot: u8,
    /// Data Dragon's picture of it.
    icon: &'static str,
    kind: Kind,
    /// What the words about it call its damage.
    damage: &'static str,
    cooldown: Ranks,
}
const fn row(champion: &'static str, slot: u8, icon: &'static str, kind: Kind, damage: &'static str, cooldown: Ranks) -> Row {
    Row { champion, slot, icon, kind, damage, cooldown }
}
/// Everybody who harasses. Of a spell that hits more than once, or harder under a condition: the first hit, and the plain one.
/// (Ezreal's W does its damage when he hits its mark; here at once.)
const ROWS: [Row; 37] = [
    row("Ashe", R, "EnchantedCrystalArrow", Magic, "rmaindamage", [100., -20.]),
    row("Bard", Q, "BardQ", Magic, "totaldamage", [11., -1.]),
    row("Blitzcrank", Q, "RocketGrab", Magic, "totaldamage", [20., -1.]),
    row("Brand", Q, "BrandQ", Magic, "totaldamage", [8., -0.5]),
    row("Brand", W, "BrandW", Magic, "totaldamage", [10., -0.5]),
    row("Braum", Q, "BraumQ", Magic, "totaldamage", [8., -0.5]),
    row("Caitlyn", Q, "CaitlynQ", Physical, "initialdamage", [10., -1.]),
    row("Ezreal", Q, "EzrealQ", Physical, "damage", [5.5, -0.25]),
    row("Ezreal", W, "EzrealW", Magic, "damage", [8., 0.]),
    row("Jhin", W, "JhinW", Physical, "totaldamage", [12., 0.]),
    row("Jinx", W, "JinxW", Physical, "totaldamage", [8., -1.]),
    row("Kaisa", W, "KaisaW", Magic, "totaldamage", [20., -1.5]),
    row("Kalista", Q, "KalistaMysticShot", Physical, "totaldamage", [9., 0.]),
    row("Karma", Q, "KarmaQ", Magic, "totaldamage", [9., -1.]),
    row("KogMaw", E, "KogMawVoidOoze", Magic, "totaldamage", [12., 0.]),
    row("KogMaw", R, "KogMawLivingArtillery", Magic, "basedamagecalc", [2., -0.5]),
    row("Leona", E, "LeonaZenithBlade", Magic, "totaldamagetooltip", [12., -1.5]),
    row("Lux", Q, "LuxLightBinding", Magic, "totaldamagett", [10., 0.]),
    row("Lux", R, "LuxR", Magic, "totaldamage", [60., -10.]),
    row("Morgana", Q, "MorganaQ", Magic, "totaldamage", [10., 0.]),
    row("Nami", Q, "NamiQ", Magic, "totaldamagett", [12., -1.]),
    row("Nautilus", Q, "NautilusAnchorDrag", Magic, "qdamagecalc", [14., -1.]),
    row("Neeko", E, "NeekoE", Magic, "basedamage", [12., -0.5]),
    row("Rakan", Q, "RakanQ", Magic, "totaldamage", [11., -1.]),
    row("Renata", Q, "RenataQ", Magic, "totaldamage", [16., 0.]),
    row("Senna", W, "SennaW", Physical, "damage", [11., 0.]),
    row("Seraphine", E, "SeraphineE", Magic, "finaldamage", [11., 0.]),
    row("Sivir", Q, "SivirQ", Physical, "totaldamage", [10., -0.5]),
    row("TahmKench", Q, "TahmKenchQ", Magic, "totaldamage", [7., -0.5]),
    row("Thresh", Q, "ThreshQ", Magic, "totaldamage", [19., -2.5]),
    row("Varus", R, "VarusR", Magic, "totaldamage", [100., -20.]),
    row("Velkoz", E, "VelkozE", Magic, "totaldamage", [12., -0.5]),
    row("Xerath", W, "XerathArcaneBarrage2", Magic, "totaldamage", [14., -1.]),
    row("Xerath", E, "XerathMageSpear", Magic, "tooltiptotaldamage", [13., -0.5]),
    row("Zeri", W, "ZeriW", Physical, "totaldamage", [12., -1.]),
    row("Ziggs", E, "ZiggsE", Magic, "totaldamage", [16., 0.]),
    row("Zyra", E, "ZyraE", Magic, "totaldamage", [11., 0.]),
];
/// The first three spells, and which is made strong first, as most players do in the 85 real games there are; `usual` where nobody or one played the champion: what is usual as
/// far as I know, assumed.
const ORDERS: [(&str, [u8; 3], [u8; 3]); 32] = [
    ("Ashe", [W, Q, E], [W, Q, E]),
    ("Bard", [Q, W, E], [Q, W, E]),
    ("Blitzcrank", [Q, E, W], [Q, E, W]), // usual
    ("Brand", [W, Q, E], [W, Q, E]),      // usual
    ("Braum", [Q, W, E], [Q, E, W]),
    ("Caitlyn", [Q, W, E], [Q, W, E]), // usual
    ("Ezreal", [Q, E, W], [Q, E, W]),
    ("Jhin", [Q, W, E], [Q, W, E]),
    ("Jinx", [Q, W, E], [Q, W, E]),
    ("Kaisa", [Q, W, E], [Q, E, W]),
    ("Kalista", [E, Q, W], [E, Q, W]), // usual
    ("Karma", [Q, E, W], [Q, E, W]),
    ("KogMaw", [W, E, Q], [W, E, Q]), // usual
    ("Leona", [Q, E, W], [W, E, Q]),
    ("Lux", [E, Q, W], [E, Q, W]),
    ("Morgana", [Q, W, E], [Q, W, E]),
    ("Nami", [W, Q, E], [W, E, Q]),
    ("Nautilus", [Q, W, E], [Q, W, E]),
    ("Neeko", [Q, E, W], [Q, E, W]),
    ("Rakan", [W, E, Q], [W, E, Q]),
    ("Renata", [E, Q, W], [E, Q, W]), // usual
    ("Senna", [Q, W, E], [Q, W, E]),
    ("Seraphine", [Q, E, W], [Q, W, E]),
    ("Sivir", [Q, W, E], [Q, W, E]),     // usual
    ("TahmKench", [Q, W, E], [Q, W, E]), // usual
    ("Thresh", [Q, E, W], [Q, E, W]),
    ("Varus", [Q, W, E], [Q, W, E]),
    ("Velkoz", [Q, W, E], [Q, W, E]),
    ("Xerath", [Q, W, E], [Q, W, E]),
    ("Zeri", [W, E, Q], [Q, E, W]),
    ("Ziggs", [Q, E, W], [Q, E, W]), // usual
    ("Zyra", [E, Q, W], [E, Q, W]),
];
/// The levels at which the ultimate gets a point, and the most points of the others.
const ULTIMATE: [u32; 3] = [6, 11, 16];
const MOST: u32 = 5;
/// Of a shot that is nobody's.
const MADE_UP: Row = row("", 0, "", Magic, "", [10., 0.]);
/// What a hit takes at the first rank, and more with each, where no pack says it: made up.
const USUAL: Ranks = [70., 40.];

fn of(shot: &Shot) -> &'static Row {
    ROWS.iter().find(|r| !shot.made_up && r.champion == shot.champion && r.slot == shot.slot).unwrap_or(&MADE_UP)
}
fn at(v: Ranks, rank: u32) -> f64 {
    v[0] + v[1] * f64::from(rank.max(1) - 1)
}
/// So many ms after it was cast it can be cast again.
pub fn cooldown(shot: &Shot, rank: u32) -> f64 {
    at(of(shot).cooldown, rank) * 1000.
}
/// Data Dragon's picture of it, without ".png"; empty: it has none.
pub fn icon(shot: &Shot) -> &'static str {
    of(shot).icon
}
/// What a hit takes from `on`, and how. `numbers`: the pack's, once they are there. `level`: of the one who casts.
pub fn takes(shot: &Shot, rank: u32, (by, level): (&Body, u32), on: &Body, numbers: Option<&Numbers>) -> (f64, Kind) {
    let r = of(shot);
    let has = |stat, share| {
        let (all, extra) = match stat {
            Stat::Attack => (by.arm.ad, BLADE[0]),
            Stat::Health => (by.hp, BLADE[1]),
            Stat::Armor => (by.armour, 0.),
            Stat::MagicResist => (by.resist, 0.),
            Stat::AbilityPower | Stat::Haste | Stat::Lethality | Stat::CritChance => (0., 0.),
            _ => return None,
        };
        Some(match share {
            Share::All => all,
            Share::Base => all - extra,
            Share::Bonus => extra,
        })
    };
    let said = || numbers?.abilities(r.champion)?.part(r.slot.into(), r.damage)?.said(rank as usize, level as usize)?.value(&has);
    let raw = said().unwrap_or_else(|| at(USUAL, rank));
    (raw * through(if r.kind == Magic { on.resist } else { on.armour }), r.kind)
}
/// Into which spell the points of the first 18 levels go. The first one goes to one of `shots`, else the enemy could do nothing with it here.
fn points(champion: &str, shots: &[Shot]) -> Vec<u8> {
    let (first, strong) = ORDERS.iter().find(|o| o.0 == champion).map_or(([Q, W, E], [Q, W, E]), |o| (o.1, o.2));
    let mut order = first.to_vec();
    if let Some(i) = first.iter().position(|s| shots.iter().any(|x| x.slot == *s)) {
        let s = order.remove(i);
        order.insert(0, s);
    }
    for level in 4..=18u32 {
        let has = |s: u8| order.iter().filter(|x| **x == s).count() as u32;
        let next = strong.iter().copied().find(|s| has(*s) < level.div_ceil(2).min(MOST));
        order.push(if ULTIMATE.contains(&level) { R } else { next.unwrap_or(R) });
    }
    order
}
/// How strong each of `shots` is at that level; 0: not learned.
pub fn ranks(champion: &str, shots: &[Shot], level: u32) -> Vec<u32> {
    let all = points(champion, shots);
    let so_far = &all[..all.len().min(level as usize)];
    shots.iter().map(|x| so_far.iter().filter(|s| **s == x.slot).count() as u32).collect()
}
/// Whether this one can throw something before the ultimate.
pub fn early(shots: &[Shot]) -> bool {
    shots.iter().any(|s| s.slot != R)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lane::harasses;
    use crate::shot::tests::named;
    use crate::stats::champion;
    use ovr_scene::Timings;
    use ovr_scene::numbers::{Abilities, Part};

    fn shot(champion: &'static str, slot: u8) -> Shot {
        Shot { champion, slot, made_up: false, ..named("ball") }
    }
    fn all_of(champion: &str) -> Vec<Shot> {
        ROWS.iter().filter(|r| r.champion == champion).map(|r| shot(r.champion, r.slot)).collect()
    }
    #[test]
    fn whoever_harasses_has_numbers_for_every_shot() {
        for (champion, slot) in crate::book::slots().filter(|s| harasses(s.0)) {
            assert!(ROWS.iter().any(|r| (r.champion, r.slot) == (champion, slot)), "{champion} {slot}");
            assert!(ORDERS.iter().any(|o| o.0 == champion), "{champion}");
        }
        assert!(ROWS.iter().all(|r| harasses(r.champion) && r.cooldown[0] + 4. * r.cooldown[1] >= 0.));
    }
    #[test]
    fn cooldowns_as_in_data_dragon() {
        let s = |c, slot, rank| cooldown(&shot(c, slot), rank) / 1000.;
        assert_eq!([s("Lux", Q, 1), s("Lux", R, 1), s("Lux", R, 3)], [10., 60., 40.]);
        assert_eq!([s("Thresh", Q, 1), s("Thresh", Q, 5), s("Jinx", W, 2), s("Ezreal", Q, 5)], [19., 9., 7., 4.5]);
    }
    /// Numbers that are no ability's: so much by rank, and a share of a stat.
    fn numbers(champion: &str, slot: usize, name: &str, by: (Stat, Share, f32)) -> Numbers {
        let sum = Part::Sum(vec![Part::Rank(vec![11., 22., 33.]), Part::Of(by.0, by.1, Box::new(Part::Is(by.2)))]);
        let mut a = Abilities { name: champion.into(), ..Default::default() };
        a.of[slot] = vec![(ovr_scene::name_hash(name), sum)];
        Numbers { champions: vec![a], ..Default::default() }
    }
    #[test]
    fn a_hit_takes_what_the_pack_says() {
        let of = |c| champion(c, 1, &Timings::default());
        let (lux, senna, ashe) = (of("Lux"), of("Senna"), of("Ashe"));
        let n = numbers("lux", 0, "totaldamagett", (Stat::AbilityPower, Share::All, 5.));
        assert_eq!(takes(&shot("Lux", Q), 2, (&lux, 1), &ashe, Some(&n)), (22. * through(ashe.resist), Magic), "nobody has ability power");
        let n = numbers("senna", 1, "damage", (Stat::Attack, Share::Bonus, 0.5));
        let (took, kind) = takes(&shot("Senna", W), 1, (&senna, 1), &ashe, Some(&n));
        assert!((took - (11. + 0.5 * BLADE[0]) * through(ashe.armour)).abs() < 1e-9 && kind == Physical);
    }
    #[test]
    fn a_hit_takes_something_without_a_pack() {
        let of = |c| champion(c, 1, &Timings::default());
        let (lux, ashe) = (of("Lux"), of("Ashe"));
        let other = numbers("lux", 0, "something else", (Stat::Attack, Share::All, 1.));
        for n in [None, Some(&other)] {
            assert_eq!(takes(&shot("Lux", Q), 2, (&lux, 1), &ashe, n).0, 110. * through(ashe.resist));
        }
    }
    #[test]
    fn one_spell_a_level_and_the_ultimate_at_six() {
        let lux = all_of("Lux");
        let v: Vec<Vec<u32>> = [1, 2, 5, 6, 10, 11, 18].map(|l| ranks("Lux", &lux, l)).to_vec();
        assert_eq!(v, [[1, 0], [1, 0], [1, 0], [1, 1], [3, 1], [3, 2], [5, 3]], "Q first, for it is the one that can be thrown; then E is made strong");
        for o in ORDERS {
            let p = points(o.0, &all_of(o.0));
            let has = |s: u8, l: usize| p[..l].iter().filter(|x| **x == s).count();
            assert!(p.len() == 18 && has(R, 5) == 0 && [6, 11, 16].iter().all(|l| p[l - 1] == R) && (1..=18).all(|l| (0..3).all(|s| has(s, l) <= l.div_ceil(2))));
            assert_eq!([Q, W, E, R].map(|s| has(s, 18)), [5, 5, 5, 3], "{}", o.0);
        }
    }
    #[test]
    fn some_have_nothing_before_the_ultimate() {
        assert!(early(&all_of("Lux")) && !early(&all_of("Ashe")) && !early(&all_of("Varus")));
        assert_eq!(ranks("Ashe", &all_of("Ashe"), 5), [0]);
    }
    #[test]
    fn a_made_up_shot_has_something() {
        assert_eq!((cooldown(&named("hook"), 1), icon(&named("hook")), ranks("Thresh", &[named("hook")], 1)), (10_000., "", vec![1]));
    }
}
