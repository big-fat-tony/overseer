//! The numbers of a lane: what minions and champions have at the start of a game.
//!
//! Speeds, windups and missiles come from the pack's `timings`, as for the shots. The rest is not in the pack and stands here. It is published: the
//! League of Legends Wiki (wiki.leagueoflegends.com: "Minion", its page for each kind, and each champion's list of statistics) and Riot's Data Dragon,
//! both read for patch 16.24. Health, growth and gold of minions, and what their blows take from each other, were checked against real games of 16.24.
//! What nobody publishes says "assumed".
use ovr_format::UnitKind;
use ovr_scene::Timings;

/// A new wave comes so often, and one minion after the other, in ms (wiki, and the games).
pub const WAVE_MS: u32 = 30_000;
pub const APART_MS: u32 = 800;
/// Every third wave has a siege minion early in the game (wiki).
pub const SIEGE_EVERY: u32 = 3;
/// Minions get stronger every 90 s: after so many waves (wiki, and the games).
const GROWS_EVERY: u32 = 3;
/// Of their damage champions take so much (wiki).
pub const ON_CHAMPIONS: f64 = 0.6;
/// Half as wide as the minions stand (wiki: "pathing radius").
pub const STANDS: f64 = 35.74;

/// Who reaches no farther fights by hand (the longest of those here has 175).
pub const MELEE: f64 = 300.;

/// How somebody attacks. Milliseconds, and units a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    /// From the start until the shot leaves or the blow lands.
    pub windup: f64,
    /// From one start to the next.
    pub period: f64,
    /// None: by hand.
    pub missile: Option<f64>,
    /// From edge to edge.
    pub range: f64,
    pub ad: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinionStats {
    pub arm: Arm,
    pub hp: f64,
    /// Besides its AD a blow takes this share of what another minion has left.
    pub share: f64,
    pub gold: f64,
    pub speed: f64,
    /// Half as wide as it is for attacks.
    pub radius: f64,
    /// It looks so far for somebody to attack.
    pub sight: f64,
}
/// `wave`: counted from 0.
pub fn grown(wave: u32) -> u32 {
    wave / GROWS_EVERY
}
/// A lane minion after it has grown so many times. (Its windup and how fast its missile flies are made up here: they count only without a pack.)
pub fn minion(kind: UnitKind, grown: u32, t: &Timings) -> MinionStats {
    let n = f64::from(grown);
    let arm = |name: &str, windup: f64, period: f64, missile: Option<f64>, range, ad| arm_of(name, Arm { windup, period, missile, range, ad }, t);
    let speed = |name: &str| t.of(name).map(|x| f64::from(x.speed)).filter(|v| *v > 0.).unwrap_or(350.);
    match kind {
        UnitKind::Caster => MinionStats {
            arm: arm("sru_orderminionranged", 500., 1500., Some(700.), 550., 21. + 1.5 * n),
            hp: 284. + 9. * n,
            share: 0.035,
            gold: 14.,
            speed: speed("sru_orderminionranged"),
            radius: 48.,
            sight: 900.,
        },
        UnitKind::Siege => MinionStats {
            arm: arm("sru_orderminionsiege", 350., 1000., Some(1000.), 300., 37.5 + 1.5 * n),
            hp: 835. + 85. * n,
            share: 0.05,
            gold: 50. + n,
            speed: speed("sru_orderminionsiege"),
            radius: 65.,
            // (assumed: as a caster)
            sight: 900.,
        },
        _ => MinionStats {
            arm: arm("sru_orderminionmelee", 350., 800., None, 110., 11.),
            hp: 465. + 35. * n,
            share: 0.02,
            gold: 20.,
            speed: speed("sru_orderminionmelee"),
            radius: 48.,
            sight: 1000.,
        },
    }
}
/// With the times of the pack, where it knows somebody.
fn arm_of(name: &str, usual: Arm, t: &Timings) -> Arm {
    let Some(s) = t.of(name).and_then(|x| x.attacks.first()).filter(|s| s.cast > 0. && s.total > s.cast) else { return usual };
    Arm { windup: f64::from(s.cast) * 1000., period: f64::from(s.total) * 1000., missile: s.missile.map(f64::from).filter(|v| *v > 0.), ..usual }
}

/// Of a champion: health, armour, AD, and what each level adds; attack range.
struct Base {
    hp: [f64; 2],
    armour: [f64; 2],
    ad: [f64; 2],
    range: f64,
}
type Row = (&'static str, [f64; 2], [f64; 2], [f64; 2], f64);
/// Everybody one can play, and who comes to the bottom lane to harass.
#[allow(clippy::approx_constant)] // (3.14 is Vel'Koz's, not pi)
const ROWS: [Row; 38] = [
    ("Ahri", [590., 104.], [21., 4.2], [53., 3.], 550.),
    ("Ashe", [610., 101.], [26., 4.6], [59., 3.], 600.),
    ("Bard", [630., 103.], [32., 4.7], [52., 3.], 500.),
    ("Blitzcrank", [600., 109.], [37., 4.7], [62., 3.5], 125.),
    ("Brand", [570., 105.], [24., 4.2], [57., 3.], 550.),
    ("Braum", [610., 112.], [35., 5.], [55., 3.2], 125.),
    ("Caitlyn", [580., 107.], [27., 4.7], [62., 3.8], 650.),
    ("Ezreal", [600., 102.], [24., 4.2], [60., 3.75], 550.),
    ("Jhin", [655., 107.], [24., 4.7], [61., 4.4], 550.),
    ("Jinx", [610., 105.], [26., 4.2], [59., 3.], 525.),
    ("Kaisa", [640., 102.], [25., 4.2], [59., 2.6], 525.),
    ("Kalista", [560., 114.], [24., 5.2], [57., 4.75], 525.),
    ("Karma", [630., 109.], [28., 5.], [49., 3.], 525.),
    ("KogMaw", [635., 99.], [24., 4.45], [61., 3.1], 500.),
    ("Leona", [646., 101.], [38., 4.8], [60., 3.], 125.),
    ("Lucian", [641., 100.], [28., 4.2], [60., 2.9], 500.),
    ("Lux", [580., 99.], [21., 5.2], [54., 3.3], 550.),
    ("MissFortune", [625., 100.], [25., 4.], [55., 2.4], 550.),
    ("Morgana", [630., 104.], [25., 4.2], [56., 3.5], 450.),
    ("Nami", [560., 88.], [29., 5.2], [54., 3.1], 550.),
    ("Nautilus", [646., 100.], [39., 4.95], [58., 3.3], 175.),
    ("Neeko", [610., 104.], [21., 5.2], [48., 2.5], 550.),
    ("Rakan", [610., 99.], [30., 4.9], [62., 3.5], 300.),
    ("Renata", [545., 94.], [27., 4.7], [49., 3.], 550.),
    ("Senna", [530., 89.], [25., 4.], [50., 0.], 600.),
    ("Seraphine", [570., 95.], [26., 4.2], [50., 3.], 525.),
    ("Sivir", [600., 104.], [30., 4.], [60., 2.5], 500.),
    ("TahmKench", [640., 103.], [39., 4.7], [56., 3.2], 175.),
    ("Thresh", [620., 120.], [33., 0.], [54., 2.2], 450.),
    ("Tristana", [640., 102.], [30., 4.], [60., 3.4], 550.),
    ("Varus", [600., 105.], [24., 4.], [59., 3.4], 575.),
    ("Vayne", [580., 98.], [23., 4.6], [60., 2.35], 550.),
    ("Velkoz", [590., 102.], [22., 4.7], [55., 3.14], 525.),
    ("Xayah", [630., 107.], [25., 4.2], [60., 3.], 525.),
    ("Xerath", [575., 106.], [22., 4.7], [55., 3.], 525.),
    ("Zeri", [600., 110.], [24., 4.2], [56., 2.], 550.),
    ("Ziggs", [606., 106.], [21., 4.7], [55., 3.1], 550.),
    ("Zyra", [574., 93.], [29., 4.2], [53., 3.2], 575.),
];
fn base(champion: &str) -> Option<Base> {
    ROWS.iter().find(|r| r.0 == champion).map(|r| Base { hp: r.1, armour: r.2, ad: r.3, range: r.4 })
}
/// Whether the numbers of this champion are here.
pub fn known(champion: &str) -> bool {
    base(champion).is_some()
}
/// Doran's Blade: AD and health (Data Dragon 16.24). Everybody here begins with it, and there are no runes.
const BLADE: [f64; 2] = [10., 80.];
/// What champions have at each of the first waves: the middle one of all bottom laners in real games of 16.24, when that wave is fought.
pub const LEVEL_AT: [u32; 6] = [1, 1, 2, 2, 3, 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub arm: Arm,
    pub hp: f64,
    pub armour: f64,
}
/// A champion at that level.
pub fn champion(id: &str, level: u32, t: &Timings) -> Body {
    let b = base(id).unwrap_or(Base { hp: [600., 102.], armour: [25., 4.5], ad: [59., 3.], range: 550. });
    // (each level adds a little more than the one before; wiki, "Champion statistic")
    let n = f64::from(level.max(1) - 1);
    let at = |x: [f64; 2]| x[0] + x[1] * n * (0.7025 + 0.0175 * n);
    // (without a pack: a usual one of a marksman, made up)
    let usual = Arm { windup: 300., period: 1540., missile: (b.range > MELEE).then_some(2000.), range: b.range, ad: at(b.ad) + BLADE[0] };
    Body { arm: arm_of(&id.to_lowercase(), usual, t), hp: at(b.hp) + BLADE[1], armour: at(b.armour) }
}
/// What is left of a blow (wiki, "Armor").
pub fn through(armour: f64) -> f64 {
    100. / (100. + armour.max(0.))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::PLAYED;
    use UnitKind::*;
    use ovr_scene::{Strike, Timing};

    #[test]
    fn minions_are_as_in_the_first_waves_of_real_games() {
        let hp = |k, wave| minion(k, grown(wave), &Timings::default()).hp;
        assert_eq!([0, 2, 3, 6].map(|w| hp(Melee, w)), [465., 465., 500., 535.]);
        assert_eq!([0, 3, 6].map(|w| hp(Caster, w)), [284., 293., 302.]);
        assert_eq!([2, 5].map(|w| hp(Siege, w)), [835., 920.]);
        assert_eq!([2, 5].map(|w| minion(Siege, grown(w), &Timings::default()).gold), [50., 51.]);
    }
    #[test]
    fn a_blow_takes_what_it_takes_in_real_games() {
        let blow = |a, b| {
            let (a, b) = (minion(a, 0, &Timings::default()), minion(b, 0, &Timings::default()));
            (a.arm.ad + a.share * b.hp) as u32
        };
        assert_eq!([blow(Melee, Melee), blow(Melee, Caster), blow(Caster, Caster), blow(Siege, Melee)], [20, 16, 30, 60]);
    }
    #[test]
    fn everybody_one_can_play_is_known() {
        assert!(PLAYED.iter().all(|p| known(p.0)) && !known("Zed"));
        assert!(ROWS.is_sorted_by_key(|r| r.0));
    }
    #[test]
    fn levels_add_up() {
        let ad = |l| champion("Ashe", l, &Timings::default()).arm.ad;
        assert_eq!(ad(1), 69.);
        assert!((ad(2) - 69. - 3. * 0.72).abs() < 1e-9 && ad(3) > ad(2));
    }
    #[test]
    fn the_pack_says_how_fast() {
        let strike = Strike { cast: 0.2, total: 1.25, missile: Some(1700.), ..Default::default() };
        let of = |name: &str| Timing { name: name.into(), speed: 300., attacks: vec![strike.clone()], ..Default::default() };
        let t = Timings { characters: vec![of("ashe"), of("sru_orderminionranged")], ..Default::default() };
        let a = champion("Ashe", 1, &t).arm;
        assert!((a.windup - 200.).abs() < 0.01 && a.period == 1250. && a.missile == Some(1700.) && a.range == 600.);
        let m = minion(Caster, 0, &t);
        assert_eq!((m.arm.period, m.speed, m.hp), (1250., 300., 284.));
    }
}
