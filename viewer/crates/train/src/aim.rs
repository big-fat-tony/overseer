//! How the enemies aim. At first straight at the player; the better ones shoot ahead of a player who walks on, and the best know where this one steps.
use crate::book::Shot;
use crate::shot::Live;
use crate::{ahead, At, Dice};

/// Which way the player got out of shots, seen from who shot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Habit {
    pub left: u32,
    pub right: u32,
}
/// Fewer dodges than this say nothing.
const ENOUGH: u32 = 6;
impl Habit {
    /// More than 0: mostly to the right, as seen from who shoots; 0: neither, or not known yet. At most 1.
    pub fn lean(&self) -> f64 {
        let n = self.left + self.right;
        if n < ENOUGH {
            return 0.;
        }
        let k = (f64::from(self.right) - f64::from(self.left)) / f64::from(n);
        if k.abs() < 0.3 { 0. } else { k }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// At where the player is.
    There,
    /// At where the player will be, going on like this.
    Lead,
    /// At where the player usually steps.
    Habit,
}
/// How an enemy of that level aims this time.
pub fn way(level: u32, habit: &Habit, dice: &mut Dice) -> Way {
    let l = f64::from(level);
    let (lead, habitual) = ((0.2 + 0.08 * l).min(0.65), if level >= 3 && habit.lean() != 0. { 0.25 } else { 0. });
    let x = dice.roll();
    if x < habitual {
        Way::Habit
    } else if x < habitual + lead {
        Way::Lead
    } else {
        Way::There
    }
}

/// What an enemy sees of the player.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub at: At,
    /// Units a second, to the east and north; nothing: stands.
    pub goes: At,
    pub speed: f64,
}
/// So long nobody reacts, in seconds: from then on a step to the side counts.
const SEES: f64 = 0.3;

/// Where to aim `shot` from `from`.
pub fn aim(shot: &Shot, from: At, who: &Target, how: Way, habit: &Habit) -> At {
    // when it is there, for one who stays; twice more for one who does not
    let arrives = |p: At| {
        let l = Live::new(shot.clone(), 0., from, p);
        let long = crate::far(from, p) as f32;
        if l.flies() { (l.leaves() / 1000.) + f64::from(shot.area.takes(long).unwrap_or(0.)) } else { l.ends / 1000. }
    };
    let on = |s: f64| [who.at[0] + who.goes[0] * s, who.at[1] + who.goes[1] * s];
    match how {
        Way::There => who.at,
        Way::Lead => (0..3).fold(who.at, |p, _| on(arrives(p))),
        Way::Habit => {
            let step = who.speed * (arrives(who.at) - SEES).max(0.) * 0.7;
            let turn = (who.at[0] - from[0]).atan2(who.at[1] - from[1]);
            let lean = habit.lean();
            let side = lean.signum();
            // (only what is needed to be in the middle of where one gets to)
            let step = step.min(shot.size() + crate::BODY + 40.);
            ahead(who.at, [who.at[0] + side * turn.cos(), who.at[1] - side * turn.sin()], if lean == 0. { 0. } else { step })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::tests::named;

    fn who(goes: At) -> Target {
        Target { at: [0., 700.], goes, speed: 350. }
    }
    #[test]
    fn a_lead_meets_who_walks_on() {
        for title in ["Lux Q", "Blitzcrank Q", "Jinx W", "Brand W", "Jhin W"] {
            let (s, w) = (named(title), who([300., -180.]));
            let hit = |how| Live::new(s.clone(), 0., [0., 0.], aim(&s, [0., 0.], &w, how, &Habit::default())).hits(0., |t| [w.at[0] + 0.3 * t, w.at[1] - 0.18 * t]);
            assert!(hit(Way::Lead).is_some(), "{title} led");
            // (nobody walks out of the middle of Brand's W without boots)
            assert!(hit(Way::There).is_none() || title == "Brand W", "{title} at where the player was");
        }
    }
    #[test]
    fn who_stands_is_shot_at_where_they_stand() {
        let s = named("Lux Q");
        assert_eq!(aim(&s, [0., 0.], &who([0., 0.]), Way::Lead, &Habit::default()), [0., 700.]);
    }
    #[test]
    fn a_habit_needs_some_dodges_to_one_side() {
        let lean = |left, right| Habit { left, right }.lean();
        assert_eq!((lean(0, 5), lean(5, 5), lean(4, 6)), (0., 0., 0.));
        assert!(lean(1, 9) > 0.7 && lean(9, 1) < -0.7);
    }
    #[test]
    fn a_habit_is_aimed_at_the_side_one_steps_to() {
        let s = named("Lux Q");
        let at = |h| aim(&s, [0., 0.], &who([0., 0.]), Way::Habit, &h);
        // (shot to the north: right is east)
        assert!(at(Habit { left: 0, right: 9 })[0] > 60. && at(Habit { left: 9, right: 0 })[0] < -60.);
        assert_eq!(at(Habit::default()), [0., 700.]);
    }
    #[test]
    fn enemies_get_better() {
        let share = |level, habit: Habit, w: Way| {
            let mut d = Dice::new(3);
            (0..2000).filter(|_| way(level, &habit, &mut d) == w).count() as f64 / 2000.
        };
        let right = Habit { left: 0, right: 9 };
        assert!(share(1, right, Way::There) > 0.65 && share(1, right, Way::Habit) == 0.);
        assert!(share(8, right, Way::There) < 0.2 && share(8, right, Way::Habit) > 0.2);
        assert_eq!(share(8, Habit::default(), Way::Habit), 0.);
    }
}
