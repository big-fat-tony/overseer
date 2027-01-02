//! How marksmen of some rank play the bottom lane. Every number here that says "games" was counted in 291 recorded games, 576 lanes of a marksman, from
//! 1:30 to 8:00, with `ovr-laners`; it counts the same in rounds of this game.

/// How good the measured players are, from the least to the best.
pub const LEVELS: u32 = 4;
pub const RANKS: [&str; LEVELS as usize] = ["Up to Silver", "Gold, Platinum", "Emerald, Diamond", "Master and up"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// As all of them together.
    #[default]
    Typical,
    /// As the quarter of them that attacks the other marksman most.
    Aggressive,
}

/// What lies below the lowest 5, 10, 25, 50, 75, 90 and 95 of a hundred.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread(pub [f64; 7]);
const SHARES: [f64; 7] = [0.05, 0.1, 0.25, 0.5, 0.75, 0.9, 0.95];
impl Spread {
    /// The value at a share from 0 to 1; nothing beyond the last ones.
    pub fn at(&self, share: f64) -> f64 {
        let v = &self.0;
        let i = SHARES.iter().position(|s| share <= *s).unwrap_or(v.len());
        if i == 0 || i == v.len() {
            return v[i.min(v.len() - 1)];
        }
        v[i - 1] + (v[i] - v[i - 1]) * (share - SHARES[i - 1]) / (SHARES[i] - SHARES[i - 1])
    }
}

/// How much health somebody has: little, some, much.
pub fn health(share: f64) -> usize {
    match share {
        x if x < 0.35 => 0,
        x if x < 0.7 => 1,
        _ => 2,
    }
}
/// How many minions their side has more: a smaller wave, about as many, a bigger one.
pub fn wave(more: i32) -> usize {
    match more {
        i32::MIN..=-3 => 0,
        -2..=2 => 1,
        _ => 2,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Manner {
    /// How far outside the reach of the other one's attacks they stand, by how much health that one has (games).
    pub(crate) away: [Spread; 3],
    /// And by rank so much farther.
    pub(crate) farther: f64,
    /// So long they go one way, in ms (games).
    pub straight: Spread,
    /// The share of the last hits they could have that they go for, so that about as many come of it as in the games.
    pub farms: f64,
    /// They begin on the other one so many times a minute, by how far outside their own reach that one is (games: 4.3, 4, 4.3, 1.6 and 0.12, and 3.9, 4.5,
    /// 5.8, 2.6 and 0.24 of the aggressive; more here, for they are not always free to).
    pub(crate) begins: [f64; 5],
    /// After the first attack another one follows so often, and after each later one (games).
    pub goes_on: [f64; 2],
    /// An attack on them is answered so often, besides what they begin anyway: together 26 and 40 of a hundred (games).
    pub answers: f64,
    /// Against so many of the spells that somebody typical casts.
    pub casts: f64,
}
const TYPICAL: Manner = Manner {
    away: [
        Spread([-198., -50., 218., 489., 733., 973., 1121.]),
        Spread([-18., 111., 317., 490., 681., 903., 1050.]),
        Spread([89., 200., 350., 508., 705., 943., 1093.]),
    ],
    farther: 0.,
    straight: Spread([100., 100., 200., 400., 800., 1500., 2300.]),
    farms: 0.,
    begins: [6.5, 6., 6.5, 2.2, 0.15],
    goes_on: [0.44, 0.6],
    answers: 0.12,
    casts: 1.,
};
const AGGRESSIVE: Manner = Manner {
    away: [
        Spread([-285., -127., 115., 464., 725., 968., 1106.]),
        Spread([-121., 4., 246., 452., 653., 871., 1018.]),
        Spread([24., 147., 320., 486., 693., 953., 1100.]),
    ],
    begins: [6., 6.8, 8.7, 3.7, 0.3],
    goes_on: [0.57, 0.7],
    answers: 0.25,
    casts: 1.4,
    ..TYPICAL
};
/// Who attacks a minion at the moment is begun on so much less often (games: 0.72 where both are near, but then they seldom are).
pub const FARMS: f64 = 0.3;
/// So many attacks a minute on minions with more than half their health, by the wave (games: 5.9, 6.6 and 4; more here, for a last hit goes before).
pub const PUSHES: [f64; 3] = [8., 12., 8.5];
/// A distance is forgotten after about so long, in ms (games: after 1, 2 and 4 s it is alike by 0.78, 0.55 and 0.27).
pub const FORGETS: f64 = 3200.;
/// How far to the side of the middle of the lane, as a usual deviation (games: the middle half is 90 to 312 away).
pub const ASIDE: f64 = 270.;
/// Where a skill shot goes, beside where the other one is: to the side they walk to (games).
pub const AIMS: Spread = Spread([-185., -139., -61., 6., 75., 145., 185.]);

pub fn manner(level: u32, style: Style) -> Manner {
    let i = level.clamp(1, LEVELS) as usize - 1;
    let usual = if style == Style::Aggressive { AGGRESSIVE } else { TYPICAL };
    let much = [0.75, 0.6, 0.57, 0.5][i];
    Manner {
        // (games: the middle is 539, 487, 487 and 477, and 503 of all)
        farther: [36., -16., -16., -26.][i],
        // (games: 500, 400, 400 and 300 in the middle; shorter here, for a turn of less than 30 degrees does not count as another way)
        straight: Spread(usual.straight.0.map(|x| x * much)),
        farms: [0.86, 0.92, 0.94, 0.98][i],
        ..usual
    }
}
impl Manner {
    /// Of those who stand nearest to farthest, where somebody does; `other`: the share of health that the other one has.
    pub fn away(&self, share: f64, other: f64) -> f64 {
        self.away[health(other)].at(share) + self.farther
    }
    /// Of those who stand nearest to farthest, where somebody is who stands there.
    pub fn share(&self, away: f64, other: f64) -> f64 {
        (1..50).map(|i| f64::from(i) * 0.02).find(|s| self.away(*s, other) >= away).unwrap_or(0.98)
    }
    /// So many times a minute they begin on somebody so far outside their own reach.
    pub fn begins(&self, outside: f64) -> f64 {
        self.begins[match outside {
            x if x < -100. => 0,
            x if x < 50. => 1,
            x if x < 200. => 2,
            x if x < 400. => 3,
            _ => 4,
        }]
    }
}

/// How often a spell is cast at the other marksman a minute, once it is learned (games; of whom there were fewer than five, and of ultimates: none).
const CASTS: [(&str, u8, f64); 31] = [
    ("Bard", 0, 2.),
    ("Blitzcrank", 0, 1.2),
    ("Braum", 0, 2.4),
    ("Caitlyn", 0, 2.1),
    ("Ezreal", 0, 5.6),
    ("Ezreal", 1, 1.8),
    ("Jhin", 1, 1.3),
    ("Jinx", 1, 1.6),
    ("Kaisa", 1, 0.9),
    ("Kalista", 0, 1.9),
    ("Karma", 0, 2.9),
    ("KogMaw", 2, 1.8),
    ("Leona", 2, 1.1),
    ("Lux", 0, 1.5),
    ("Morgana", 0, 2.1),
    ("Nami", 0, 1.2),
    ("Nautilus", 0, 1.1),
    ("Neeko", 2, 1.2),
    ("Rakan", 0, 1.5),
    ("Renata", 0, 1.2),
    ("Senna", 1, 1.5),
    ("Seraphine", 2, 1.5),
    ("Sivir", 0, 2.3),
    ("TahmKench", 0, 3.),
    ("Thresh", 0, 1.2),
    ("Velkoz", 2, 2.),
    ("Xerath", 1, 2.6),
    ("Xerath", 2, 1.6),
    ("Zeri", 1, 0.8),
    ("Zyra", 2, 1.3),
    ("Brand", 1, 2.),
];
/// What is not known: in the middle of the others.
const USUAL: f64 = 1.5;
/// From so far away a spell is thrown, as a share of its range (games: 760 to 1070 in the middle half, of about 1200).
pub const THROWN: [f64; 2] = [0.5, 0.95];
/// Until somebody is that near takes about so much of the time that a spell is held.
const NEARS: f64 = 0.5;
/// So long a spell is held that could be cast, on average, in ms. `again`: how long it takes to come back.
pub fn holds(champion: &str, slot: u8, again: f64, m: &Manner) -> f64 {
    let rate = CASTS.iter().find(|c| c.0 == champion && c.1 == slot).map_or(USUAL, |c| c.2) * m.casts;
    // (an ultimate comes back far later than that, and is not kept as long again)
    (NEARS * (60_000. / rate - again)).max(LEAST)
}
/// Nobody casts the moment a spell is back (games: Ezreal's Q, the one used most, 1.3 s in the middle).
const LEAST: f64 = 1300.;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_spread_goes_evenly_from_one_to_the_next() {
        let s = Spread([0., 1., 2., 3., 4., 5., 6.]);
        assert_eq!([0., 0.05, 0.25, 0.375, 0.5, 0.95, 1.].map(|x| s.at(x)), [0., 0., 2., 2.5, 3., 6., 6.]);
    }
    #[test]
    fn better_players_move_more_and_miss_less() {
        assert!((1..LEVELS).all(|l| {
            let (a, b) = (manner(l, Style::Typical), manner(l + 1, Style::Typical));
            b.farms > a.farms && b.straight.at(0.5) < a.straight.at(0.5) && b.away(0.5, 1.) <= a.away(0.5, 1.)
        }));
    }
    #[test]
    fn the_aggressive_come_nearer_begin_more_and_go_on() {
        let (a, b) = (manner(2, Style::Typical), manner(2, Style::Aggressive));
        assert!([0.1, 0.5, 1.].iter().all(|hp| [0.1, 0.5].iter().all(|s| b.away(*s, *hp) < a.away(*s, *hp))));
        assert!(b.begins(100.) > a.begins(100.) && b.begins(300.) > a.begins(300.) && b.goes_on[0] > a.goes_on[0] && b.answers > a.answers);
        assert_eq!(a.farms, b.farms);
    }
    #[test]
    fn who_is_nearly_dead_is_gone_for() {
        let m = manner(2, Style::Typical);
        assert!(m.away(0.05, 0.2) < m.away(0.05, 0.5) && m.away(0.05, 0.5) < m.away(0.05, 1.));
    }
    #[test]
    fn a_spell_used_often_is_hardly_held() {
        let m = manner(2, Style::Typical);
        assert!(holds("Ezreal", 0, 5500., &m) < 3000. && holds("Kaisa", 1, 20_000., &m) > 20_000.);
        assert_eq!(holds("Lux", 3, 60_000., &m), LEAST);
        assert!(holds("Caitlyn", 0, 10_000., &manner(2, Style::Aggressive)) < holds("Caitlyn", 0, 10_000., &m));
    }
}
