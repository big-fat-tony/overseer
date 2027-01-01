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

/// Of a champion: health, armour, AD, and what each level adds; attack range; magic resist in the same way; by how many percent a level makes its attacks faster.
struct Base {
    hp: [f64; 2],
    armour: [f64; 2],
    ad: [f64; 2],
    range: f64,
    resist: [f64; 2],
    faster: f64,
}
type Row = (&'static str, [f64; 2], [f64; 2], [f64; 2], f64, [f64; 2], f64);
/// Everybody one can play, and who comes to the bottom lane to harass. (Jhin's attacks get faster by level although the published number is 0: so in the games.)
#[allow(clippy::approx_constant)] // (3.14 is Vel'Koz's, not pi)
const ROWS: [Row; 38] = [
    ("Ahri", [590., 104.], [21., 4.2], [53., 3.], 550., [30., 1.3], 2.2),
    ("Ashe", [610., 101.], [26., 4.6], [59., 3.], 600., [33., 1.1], 3.),
    ("Bard", [630., 103.], [32., 4.7], [52., 3.], 500., [30., 1.3], 2.),
    ("Blitzcrank", [600., 109.], [37., 4.7], [62., 3.5], 125., [32., 2.05], 1.13),
    ("Brand", [570., 105.], [24., 4.2], [57., 3.], 550., [30., 1.3], 2.),
    ("Braum", [610., 112.], [35., 5.], [55., 3.2], 125., [32., 2.05], 3.5),
    ("Caitlyn", [580., 107.], [27., 4.7], [62., 3.8], 650., [33., 1.1], 4.),
    ("Ezreal", [600., 102.], [24., 4.2], [60., 3.75], 550., [33., 1.1], 2.5),
    ("Jhin", [655., 107.], [24., 4.7], [61., 4.4], 550., [33., 1.1], 3.),
    ("Jinx", [610., 105.], [26., 4.2], [59., 3.], 525., [33., 1.1], 1.),
    ("Kaisa", [640., 102.], [25., 4.2], [59., 2.6], 525., [33., 1.1], 1.8),
    ("Kalista", [560., 114.], [24., 5.2], [57., 4.75], 525., [33., 1.1], 4.5),
    ("Karma", [630., 109.], [28., 5.], [49., 3.], 525., [30., 1.3], 2.3),
    ("KogMaw", [635., 99.], [24., 4.45], [61., 3.1], 500., [33., 1.1], 2.65),
    ("Leona", [646., 101.], [38., 4.8], [60., 3.], 125., [32., 2.05], 2.9),
    ("Lucian", [641., 100.], [28., 4.2], [60., 2.9], 500., [33., 1.1], 2.5),
    ("Lux", [580., 99.], [21., 5.2], [54., 3.3], 550., [30., 1.3], 3.),
    ("MissFortune", [625., 100.], [25., 4.], [55., 2.4], 550., [33., 1.1], 3.),
    ("Morgana", [630., 104.], [25., 4.2], [56., 3.5], 450., [30., 1.3], 1.53),
    ("Nami", [560., 88.], [29., 5.2], [54., 3.1], 550., [30., 1.3], 2.61),
    ("Nautilus", [646., 100.], [39., 4.95], [58., 3.3], 175., [32., 2.05], 1.),
    ("Neeko", [610., 104.], [21., 5.2], [48., 2.5], 550., [30., 1.3], 3.5),
    ("Rakan", [610., 99.], [30., 4.9], [62., 3.5], 300., [32., 2.05], 3.),
    ("Renata", [545., 94.], [27., 4.7], [49., 3.], 550., [30., 1.3], 2.11),
    ("Senna", [530., 89.], [25., 4.], [50., 0.], 600., [33., 1.1], 2.6),
    ("Seraphine", [570., 95.], [26., 4.2], [50., 3.], 525., [30., 1.3], 2.),
    ("Sivir", [600., 104.], [30., 4.], [60., 2.5], 500., [33., 1.1], 1.6),
    ("TahmKench", [640., 103.], [39., 4.7], [56., 3.2], 175., [32., 2.05], 2.5),
    ("Thresh", [620., 120.], [33., 0.], [54., 2.2], 450., [30., 1.55], 3.5),
    ("Tristana", [640., 102.], [30., 4.], [60., 3.4], 550., [33., 1.1], 1.5),
    ("Varus", [600., 105.], [24., 4.], [59., 3.4], 575., [33., 1.1], 3.5),
    ("Vayne", [580., 98.], [23., 4.6], [60., 2.35], 550., [33., 1.1], 2.8),
    ("Velkoz", [590., 102.], [22., 4.7], [55., 3.14], 525., [30., 1.3], 1.59),
    ("Xayah", [630., 107.], [25., 4.2], [60., 3.], 525., [33., 1.1], 3.9),
    ("Xerath", [575., 106.], [22., 4.7], [55., 3.], 525., [30., 1.3], 1.36),
    ("Zeri", [600., 110.], [24., 4.2], [56., 2.], 550., [33., 1.1], 2.),
    ("Ziggs", [606., 106.], [21., 4.7], [55., 3.1], 550., [30., 1.3], 2.),
    ("Zyra", [574., 93.], [29., 4.2], [53., 3.2], 575., [30., 1.3], 2.11),
];
fn base(champion: &str) -> Option<Base> {
    ROWS.iter().find(|r| r.0 == champion).map(|r| Base { hp: r.1, armour: r.2, ad: r.3, range: r.4, resist: r.5, faster: r.6 })
}
/// Whether the numbers of this champion are here.
pub fn known(champion: &str) -> bool {
    base(champion).is_some()
}
/// Doran's Blade: AD and health (Data Dragon 16.24). Everybody here begins with it, and there are no runes.
pub const BLADE: [f64; 2] = [10., 80.];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub arm: Arm,
    pub hp: f64,
    pub armour: f64,
    pub resist: f64,
}
/// A champion at that level.
pub fn champion(id: &str, level: u32, t: &Timings) -> Body {
    let b = base(id).unwrap_or(Base { hp: [600., 102.], armour: [25., 4.5], ad: [59., 3.], range: 550., resist: [30., 1.3], faster: 3. });
    // (each level adds a little more than the one before; wiki, "Champion statistic")
    let n = f64::from(level.max(1) - 1);
    let at = |x: [f64; 2]| x[0] + x[1] * n * (0.7025 + 0.0175 * n);
    // (without a pack: a usual one of a marksman, made up)
    let usual = Arm { windup: 300., period: 1540., missile: (b.range > MELEE).then_some(2000.), range: b.range, ad: at(b.ad) + BLADE[0] };
    let arm = arm_of(&id.to_lowercase(), usual, t);
    let times = t.of(&id.to_lowercase());
    // (the record of an attack is of its animation: how often somebody attacks at the start is a number of its own, for some another one. In the games the
    // whole attack follows that, with the windup the same part of it)
    let drawn = times.filter(|x| x.attack_speed > 0. && !x.attacks.is_empty()).map_or(1., |x| f64::from(x.attack_speed) * arm.period / 1000.);
    // (a share of the speed it begins with, or of another one that a few champions have for it. Wiki, "Attack speed")
    let of = times.filter(|x| x.attack_ratio > 0. && x.attack_speed > 0.).map_or(1., |x| f64::from(x.attack_ratio / x.attack_speed));
    let faster = 1. + of * at([0., b.faster]) / 100.;
    // (the pack knows of whom only a share of the windup gets shorter, and of whom it is another one at each level)
    let windup = times.and_then(|x| x.windup(level, faster)).map_or(arm.windup / faster, |s| s * 1000.);
    let arm = Arm { windup: windup / drawn, period: arm.period / drawn / faster, ..arm };
    Body { arm, resist: at(b.resist), hp: at(b.hp) + BLADE[1], armour: at(b.armour) }
}
/// What is left of a blow, or of a spell with magic resist (wiki, "Armor", "Magic resistance").
pub fn through(armour: f64) -> f64 {
    100. / (100. + armour.max(0.))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::PLAYED;
    use UnitKind::*;
    use ovr_scene::{Spell, Strike, Timing};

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
    fn some_get_faster_by_a_share_of_another_speed() {
        let of = |attack_ratio| Timings {
            characters: vec![Timing { name: "ashe".into(), attack_speed: 1., attack_ratio, attacks: vec![Strike { cast: 0.2, total: 1., ..Default::default() }], ..Default::default() }],
            ..Default::default()
        };
        let faster = |r| 1000. / champion("Ashe", 9, &of(r)).arm.period - 1.;
        assert!((faster(0.5) * 2. - faster(1.)).abs() < 1e-6 && (faster(0.) - faster(1.)).abs() < 1e-9 && faster(1.) > 0.1);
    }
    /// How fast they attack counts as it does for the time between attacks; how the windup goes by it is the pack's affair.
    #[test]
    fn the_windup_is_what_the_pack_says_at_that_level_and_speed() {
        let entry = |end: &str, cast, total| Spell { name: format!("blow{end}"), cast: Some(cast), total, ..Default::default() };
        let of = |id: &str, level, spells: &[Spell]| {
            let attacks = vec![Strike { spell: "blow".into(), cast: 0.25, total: 1., ..Default::default() }];
            let who = Timing { name: id.to_lowercase(), attack_speed: 1., attack_ratio: 0.5, attacks, spells: spells.to_vec(), ..Default::default() };
            (champion(id, level, &Timings { characters: vec![who.clone()], ..Default::default() }).arm, who)
        };
        for id in ["Ashe", "Senna", "Thresh"] {
            for spells in [vec![], vec![entry(Timing::SHARE, 0.5, None)], vec![entry(Timing::LEVELS, 0.3, Some(0.2)), entry(Timing::SHARE, 0., None)]] {
                for level in [1, 9, 18] {
                    let (arm, who) = of(id, level, &spells);
                    let faster = 1000. / arm.period;
                    assert!((arm.windup - who.windup(level, faster).unwrap() * 1000.).abs() < 1e-6, "{id} {level}");
                }
            }
            let plain = [1, 9].map(|l| of(id, l, &[]).0);
            assert!(plain[0].windup == 250. && (plain[1].windup / plain[1].period - plain[0].windup / plain[0].period).abs() < 1e-9 && plain[1].windup < 249.);
        }
        let none = [1, 9].map(|l| champion("Ashe", l, &Timings::default()).arm);
        assert!(none[0].windup == 300. && (none[1].windup / none[1].period - 300. / 1540.).abs() < 1e-9);
    }
    /// An animation of two seconds, and one attack a second.
    #[test]
    fn the_first_speed_counts_and_not_how_long_the_attack_is_drawn() {
        let of = |attack_speed| {
            let strike = Strike { cast: 0.5, total: 2., ..Default::default() };
            let who = Timing { name: "ashe".into(), attack_speed, attacks: vec![strike], ..Default::default() };
            let a = champion("Ashe", 1, &Timings { characters: vec![who], ..Default::default() }).arm;
            (a.windup, a.period)
        };
        assert_eq!([of(1.), of(0.5), of(0.)], [(250., 1000.), (500., 2000.), (500., 2000.)]);
    }
    #[test]
    fn everybody_one_can_play_is_known() {
        assert!(PLAYED.iter().all(|p| known(p.0)) && !known("Zed"));
        assert!(ROWS.is_sorted_by_key(|r| r.0));
    }
    /// At level 11 about 1.27 s between his attacks, at the 18th 1.07 (the games).
    #[test]
    fn jhin_gets_faster_by_level_too() {
        let pace = |l| champion("Jhin", 1, &Timings::default()).arm.period / champion("Jhin", l, &Timings::default()).arm.period;
        assert!((pace(11) - 1.263).abs() < 0.01 && (pace(18) - 1.5).abs() < 0.02, "{} {}", pace(11), pace(18));
    }
    #[test]
    fn levels_add_up() {
        let ad = |l| champion("Ashe", l, &Timings::default()).arm.ad;
        assert_eq!(ad(1), 69.);
        assert!((ad(2) - 69. - 3. * 0.72).abs() < 1e-9 && ad(3) > ad(2));
        let [a, b] = [1, 6].map(|l| champion("Ashe", l, &Timings::default()));
        assert!(b.arm.period < a.arm.period && b.arm.windup / b.arm.period - a.arm.windup / a.arm.period < 1e-9 && b.resist > a.resist);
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
    /// A pack that knows somebody and no shot of theirs says that the blow lands at once, however far they reach. Only who it does not know has a usual shot.
    #[test]
    fn who_has_no_shot_in_the_pack_hits_at_once() {
        let of = |missile| Timing { name: "ashe".into(), attacks: vec![Strike { cast: 0.2, total: 1., missile, ..Default::default() }], ..Default::default() };
        let shot = |characters| champion("Ashe", 1, &Timings { characters, ..Default::default() }).arm.missile;
        assert_eq!([shot(vec![of(None)]), shot(vec![of(Some(1700.))]), shot(vec![])], [None, Some(1700.), Some(2000.)]);
    }
}
