//! The lanes to train in: where they are, and who comes there.
use crate::book::Shot;
use crate::{At, Dice};

/// The middle of the mid lane.
pub const MIDDLE: At = [7400., 7400.];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lane {
    #[default]
    Mid,
    Bot,
}
pub const LANES: [(Lane, &str); 2] = [(Lane::Mid, "Mid"), (Lane::Bot, "Bot")];

/// What somebody is played as.
const MAGE: u8 = 1;
const MARKSMAN: u8 = 2;
const SUPPORT: u8 = 4;
const JUNGLE: u8 = 8;
/// Everybody of the book. Who is played as more than one stands with all that are usual.
const ROLES: [(&str, u8); 45] = [
    ("Ahri", MAGE),
    ("Amumu", JUNGLE | SUPPORT),
    ("Ashe", MARKSMAN | SUPPORT),
    ("Bard", SUPPORT),
    ("Blitzcrank", SUPPORT),
    ("Brand", MAGE | SUPPORT),
    ("Braum", SUPPORT),
    ("Caitlyn", MARKSMAN),
    ("Cassiopeia", MAGE),
    ("Elise", JUNGLE),
    ("Ezreal", MARKSMAN),
    ("Ivern", JUNGLE),
    ("Jhin", MARKSMAN),
    ("Jinx", MARKSMAN),
    ("Kaisa", MARKSMAN),
    ("Kalista", MARKSMAN),
    ("Karma", MAGE | SUPPORT),
    ("Karthus", MAGE | JUNGLE),
    ("Khazix", JUNGLE),
    ("KogMaw", MARKSMAN),
    ("LeeSin", JUNGLE),
    ("Leona", SUPPORT),
    ("Lux", MAGE | SUPPORT),
    ("Morgana", MAGE | SUPPORT),
    ("Nami", SUPPORT),
    ("Nautilus", SUPPORT),
    ("Neeko", MAGE | SUPPORT),
    ("Nidalee", JUNGLE),
    ("Rakan", SUPPORT),
    ("Renata", SUPPORT),
    ("Senna", MARKSMAN | SUPPORT),
    ("Seraphine", MARKSMAN | SUPPORT),
    ("Sivir", MARKSMAN),
    ("Syndra", MAGE),
    ("TahmKench", SUPPORT),
    ("Thresh", SUPPORT),
    ("Varus", MARKSMAN),
    ("Veigar", MAGE),
    ("Velkoz", MAGE | SUPPORT),
    ("Xerath", MAGE | SUPPORT),
    ("Zed", MAGE),
    ("Zeri", MARKSMAN),
    ("Ziggs", MAGE | MARKSMAN),
    ("Zoe", MAGE),
    ("Zyra", SUPPORT),
];
fn roles(champion: &str) -> u8 {
    ROLES.iter().find(|r| r.0 == champion).map_or(0, |r| r.1)
}

impl Lane {
    /// Where the round is.
    pub fn middle(self) -> At {
        match self {
            Lane::Mid => MIDDLE,
            // (as far from any wall as it goes there, about 740, and out of reach of the turrets)
            Lane::Bot => [12_600., 2400.],
        }
    }
    /// Who comes first, second and so on: the lane's own, then a jungler, then more of the lane.
    fn team(self) -> [u8; 5] {
        match self {
            Lane::Mid => [MAGE, MAGE, JUNGLE, MAGE, MAGE],
            Lane::Bot => [MARKSMAN, SUPPORT, JUNGLE, MARKSMAN, SUPPORT],
        }
    }
    /// Whether somebody comes here, to stay or from the jungle.
    pub fn has(self, champion: &str) -> bool {
        self.team().iter().any(|r| roles(champion) & r != 0)
    }
}

/// Their names, each once.
fn names(shots: &[Shot]) -> Vec<&'static str> {
    let mut v: Vec<&str> = shots.iter().map(|s| s.champion).collect();
    v.dedup();
    v
}
fn shots_of(names: &[&str], shots: &[Shot]) -> Vec<Shot> {
    names.iter().flat_map(|n| shots.iter().filter(move |s| s.champion == *n)).cloned().collect()
}
/// Five champions of `shots` as they come to that lane, thrown by `seed`, with all of their shots. Anybody where the lane has too few.
pub fn five(shots: &[Shot], lane: Lane, seed: u64) -> Vec<Shot> {
    let (mut left, mut dice) = (names(shots), Dice::new(seed));
    let mut team = lane.team();
    // (marksman or support, whoever is first)
    if dice.roll() < 0.5 {
        team.swap(0, 1);
    }
    let mut v = vec![];
    for role in team {
        let of = |f: &dyn Fn(&str) -> bool| left.iter().enumerate().filter(|x| f(x.1)).map(|x| x.0).collect::<Vec<usize>>();
        let fits = [of(&|n| roles(n) & role != 0), of(&|n| lane.has(n)), of(&|_| true)].into_iter().find(|x| !x.is_empty());
        let Some(fits) = fits else { break };
        v.push(left.remove(fits[dice.pick(fits.len())]));
    }
    shots_of(&v, shots)
}
/// Whether somebody stands in the bottom lane against the player who last hits: no jungler, and only whose numbers are known.
pub fn harasses(champion: &str) -> bool {
    roles(champion) & (MARKSMAN | SUPPORT) != 0 && crate::stats::known(champion)
}
/// The shots of this one, or of anybody who harasses.
pub fn one(shots: &[Shot], who: Option<&str>, seed: u64) -> Vec<Shot> {
    let all: Vec<&str> = names(shots).into_iter().filter(|n| harasses(n)).collect();
    // (not one who can do nothing before the ultimate, unless chosen)
    let early: Vec<&str> = all.iter().copied().filter(|n| crate::spells::early(&shots_of(&[n], shots))).collect();
    let thrown = || (!early.is_empty()).then(|| early[Dice::new(seed).pick(early.len())]);
    let who = who.and_then(|w| all.iter().copied().find(|n| *n == w)).or_else(thrown);
    who.map_or(vec![], |w| shots_of(&[w], shots))
}
/// All of them, one after the other in a thrown order.
pub fn shuffled(shots: &[Shot], seed: u64) -> Vec<Shot> {
    let (mut v, mut dice) = (names(shots), Dice::new(seed));
    for i in (1..v.len()).rev() {
        v.swap(i, dice.pick(i + 1));
    }
    shots_of(&v, shots)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::{book, listed};
    /// A shot for everybody in the book.
    fn all() -> Vec<Shot> {
        let one = book(&Default::default()).remove(0);
        listed().map(|champion| Shot { champion, ..one.clone() }).collect()
    }
    #[test]
    fn everybody_is_played_somewhere() {
        let mut v: Vec<&str> = listed().collect();
        v.dedup();
        assert_eq!(v, ROLES.map(|r| r.0));
        assert!(v.iter().all(|n| LANES.iter().any(|l| l.0.has(n))));
    }
    #[test]
    fn everybody_harasses_at_some_time_but_junglers() {
        let all = all();
        let mut seen: Vec<&str> = (0..2000).map(|s| one(&all, None, s)[0].champion).collect();
        seen.sort_unstable();
        seen.dedup();
        assert!(seen.len() > 20 && !seen.contains(&"LeeSin") && !seen.contains(&"Zed"), "{seen:?}");
        assert!(one(&all, Some("Lux"), 1).iter().all(|s| s.champion == "Lux"));
        assert!(one(&[], None, 1).is_empty());
    }
    #[test]
    fn bot_is_a_marksman_and_a_support_first() {
        let all = all();
        let mut firsts = [false; 2];
        for seed in 0..200 {
            let v = names(&five(&all, Lane::Bot, seed));
            assert_eq!(v.len(), 5);
            let r = |i: usize| roles(v[i]);
            assert!(r(0) & MARKSMAN != 0 && r(1) & SUPPORT != 0 || r(1) & MARKSMAN != 0 && r(0) & SUPPORT != 0, "{v:?}");
            assert!(r(2) & JUNGLE != 0 && v.iter().all(|n| Lane::Bot.has(n)), "{v:?}");
            firsts[usize::from(r(0) & MARKSMAN != 0)] = true;
        }
        assert_eq!(firsts, [true; 2], "not always the same one is first");
    }
    #[test]
    fn bot_is_out_of_reach_of_the_turrets() {
        // (the outer ones of both sides; the round goes 1300 far, a turret shoots 750)
        for turret in [[10_504., 1029.], [13_866., 4505.]] {
            assert!(crate::far(Lane::Bot.middle(), turret) > 1300. + 750.);
        }
    }
    #[test]
    fn mid_has_mages_and_a_jungler() {
        let all = all();
        for seed in 0..200 {
            let v = names(&five(&all, Lane::Mid, seed));
            assert!(v.len() == 5 && [0, 1, 3, 4].iter().all(|i| roles(v[*i]) & MAGE != 0) && roles(v[2]) & JUNGLE != 0, "{v:?}");
        }
        assert!(!Lane::Mid.has("Thresh") && !Lane::Bot.has("Zed") && Lane::Mid.has("LeeSin") && Lane::Bot.has("LeeSin"));
    }
    #[test]
    fn a_small_book_still_makes_five() {
        let v = book(&Default::default());
        for (lane, _) in LANES {
            let mut five = names(&five(&v, lane, 3));
            five.sort();
            five.dedup();
            assert_eq!(five.len(), 5);
        }
        assert!(five(&[], Lane::Bot, 1).is_empty());
    }
    #[test]
    fn shuffled_are_all_of_them() {
        let all = all();
        let v = shuffled(&all, 5);
        assert!(v.len() == all.len() && names(&v) != names(&all));
        assert_eq!(names(&v), names(&shuffled(&all, 5)));
    }
}
