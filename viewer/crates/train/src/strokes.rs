//! Which of its attacks somebody strikes with: many have two or three that look different. Counted in real games, 100 to 14,000 attacks of each champion.
use crate::Dice;
use ovr_format::{UnitKind, Who};

/// In this order, again and again.
const TURNS: [(&str, &[u8]); 10] = [
    ("Bard", &[0, 1, 2, 1]),
    ("Braum", &[0, 1, 2]),
    // (nothing was counted of him, as his go by other names: a guess)
    ("Jhin", &[0, 1, 2]),
    ("Jinx", &[0, 1]),
    ("Kaisa", &[0, 1, 2]),
    ("Lucian", &[0, 1]),
    ("MissFortune", &[0, 1]),
    ("Morgana", &[0, 1]),
    ("TahmKench", &[0, 1, 2, 1]),
    ("Velkoz", &[0, 1, 2]),
];
/// The second one so often, whatever the one before was.
const THROWN: [(&str, f64); 10] = [
    ("Ashe", 0.25),
    ("Blitzcrank", 0.5),
    ("Karma", 0.5),
    ("KogMaw", 0.5),
    ("Lux", 0.25),
    ("Nami", 0.5),
    ("Nautilus", 0.25),
    ("Tristana", 0.15),
    ("Xerath", 0.5),
    ("Zyra", 0.5),
];
fn dice(who: Who, now: u32) -> Dice {
    Dice::new(u64::from(who) << 32 | u64::from(now))
}
/// The attack of a champion that begins now, `before` of theirs came before it. All others always strike with their first one, as Ezreal, Caitlyn and Vayne.
pub fn of_champion(champion: &str, who: Who, before: usize, now: u32) -> u8 {
    if let Some(t) = TURNS.iter().find(|t| t.0 == champion) {
        return t.1[before % t.1.len()];
    }
    THROWN.iter().find(|t| t.0 == champion).is_some_and(|t| dice(who, now).roll() < t.1).into()
}
/// Caster minions have two, one as often as the other.
pub fn of_minion(kind: UnitKind, who: Who, now: u32) -> u8 {
    (kind == UnitKind::Caster && dice(who, now).roll() < 0.5).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn many(champion: &str) -> Vec<u8> {
        (0..1000).map(|n| of_champion(champion, 0, n, n as u32 * 1520)).collect()
    }
    #[test]
    fn some_take_turns() {
        assert_eq!(many("Kaisa")[..5], [0, 1, 2, 0, 1]);
        assert_eq!(many("Jinx")[..4], [0, 1, 0, 1]);
    }
    #[test]
    fn some_strike_the_other_way_now_and_then() {
        let second = |c| many(c).iter().filter(|x| **x == 1).count();
        assert!((200..300).contains(&second("Ashe")) && (440..560).contains(&second("Karma")));
    }
    #[test]
    fn the_others_have_one() {
        assert!(["Ezreal", "Caitlyn", "Vayne"].iter().all(|c| many(c).iter().all(|x| *x == 0)));
    }
    #[test]
    fn only_casters_among_the_minions_have_two() {
        let second = |k| (0..1000u32).filter(|n| of_minion(k, 1000 + n % 7, n * 1600) == 1).count();
        assert!((440..560).contains(&second(UnitKind::Caster)) && second(UnitKind::Melee) + second(UnitKind::Siege) == 0);
    }
}
