//! What a round says about the player: how many shots they got out of, how fast they react, and why the others hit.
//!
//! Only shots count that would have hit somebody who stood still, or who had gone on as they did when it was cast.
use crate::aim::Habit;
use crate::book::Shot;
use crate::At;

/// Why a shot hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// Never another way than before. `had`: milliseconds there were to do so.
    Stayed { had: f64 },
    /// So many milliseconds after the last chance.
    Late { by: f64 },
    /// In time, but not to where the shot would not be.
    Wrong,
    /// Was on a way out of it, then turned back.
    Back,
    /// It would have missed.
    Into,
}
impl Why {
    pub fn words(&self) -> String {
        match self {
            Why::Stayed { had } => format!("You kept your way. You had {} to turn.", seconds(*had)),
            Why::Late { by } => format!("You turned {} ms too late.", (by / 10.).round().max(1.) * 10.),
            Why::Wrong => "You turned in time, but not to the side.".into(),
            Why::Back => "You were on your way out of it, then turned back.".into(),
            Why::Into => "It would have missed. You walked into it.".into(),
        }
    }
    fn kind(&self) -> usize {
        match self {
            Why::Stayed { .. } => 0,
            Why::Late { .. } => 1,
            Why::Wrong => 2,
            Why::Back => 3,
            Why::Into => 4,
        }
    }
}
fn seconds(ms: f64) -> String {
    format!("{:.1} s", ms / 1000.)
}

/// What the player did about one shot. Times are milliseconds of the round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub began: f64,
    /// The last moment to turn; None: it would have missed.
    pub latest: Option<f64>,
    /// Where the player was when it began.
    pub stood: At,
    /// Whether the way they are on leads out of it, now and at any time.
    pub out: bool,
    pub was_out: bool,
    /// The first time they took another way.
    pub first: Option<f64>,
}
/// Nobody reacts faster than this: it was another reason to turn.
const TOO_FAST: f64 = 120.;
impl Seen {
    pub fn order(&mut self, now: f64, changed: bool, out: bool) {
        if changed && self.first.is_none() {
            self.first = Some(now);
        }
        self.out = out;
        self.was_out |= out;
    }
    pub fn why(&self, threat: bool) -> Why {
        let Some(latest) = self.latest.filter(|_| threat) else { return Why::Into };
        match self.first {
            _ if self.was_out => Why::Back,
            None => Why::Stayed { had: latest - self.began },
            Some(t) if t > latest => Why::Late { by: t - latest },
            Some(_) => Why::Wrong,
        }
    }
    fn reaction(&self) -> Option<f64> {
        self.first.map(|t| t - self.began).filter(|r| *r >= TOO_FAST)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    pub dodged: u32,
    pub hit: u32,
    pub close: u32,
    /// In a row now, and the most.
    pub row: u32,
    pub best_row: u32,
    reactions: Vec<f64>,
    late: Vec<f64>,
    whys: [u32; 5],
    /// "Lux Q", dodged, hit
    shots: Vec<(String, u32, u32)>,
}
impl Tally {
    fn of(&mut self, s: &Shot) -> &mut (String, u32, u32) {
        let title = s.title();
        let i = self.shots.iter().position(|x| x.0 == title).unwrap_or_else(|| {
            self.shots.push((title, 0, 0));
            self.shots.len() - 1
        });
        &mut self.shots[i]
    }
    pub fn dodged(&mut self, s: &Shot, seen: &Seen, close: bool) {
        self.of(s).1 += 1;
        self.dodged += 1;
        self.close += u32::from(close);
        self.row += 1;
        self.best_row = self.best_row.max(self.row);
        self.reactions.extend(seen.reaction());
    }
    pub fn hit(&mut self, s: &Shot, seen: &Seen, why: Why) {
        self.of(s).2 += 1;
        self.hit += 1;
        self.row = 0;
        self.whys[why.kind()] += 1;
        self.reactions.extend(seen.reaction());
        if let Why::Late { by } = why {
            self.late.push(by);
        }
    }
    /// Hundredths of the shots that they got out of; None: there were none.
    pub fn share(&self) -> Option<u32> {
        let n = self.dodged + self.hit;
        (n > 0).then(|| (100 * self.dodged + n / 2) / n)
    }
    /// The usual time from the start of a cast until they turned, in milliseconds.
    pub fn reaction(&self) -> Option<f64> {
        middle(&self.reactions)
    }
    /// Every shot there was, the ones that hit most often first: title, dodged, hit.
    pub fn shots(&self) -> Vec<(String, u32, u32)> {
        let mut v = self.shots.clone();
        let share = |x: &(String, u32, u32)| x.2 as f64 / (x.1 + x.2) as f64;
        v.sort_by(|a, b| share(b).total_cmp(&share(a)).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
        v
    }
    /// At most three things to work on, the most important one first.
    pub fn lessons(&self, habit: &Habit) -> Vec<String> {
        let mut v = vec![];
        if self.hit > 0 {
            let most = (0..5).max_by_key(|i| (self.whys[*i], 5 - i)).unwrap_or(0);
            let n = format!("{} of {} hits", self.whys[most], self.hit);
            v.push(match most {
                0 => format!("{n}: you kept your way. Turn as soon as an arm goes up."),
                1 => format!("{n}: you turned too late, by {} ms as a rule.", (middle(&self.late).unwrap_or(0.) / 10.).round() * 10.),
                2 => format!("{n}: you turned in time, but not to the side of the shot."),
                3 => format!("{n}: you were on your way out, then turned back."),
                _ => format!("{n}: the shot would have missed, and you walked into it."),
            });
        }
        let lean = habit.lean();
        if lean != 0. {
            let share = ((1. + lean.abs()) * 50.).round();
            v.push(format!("You step to your {} {share}% of the time. Good players aim there.", if lean > 0. { "left" } else { "right" }));
        }
        if let Some(x) = self.shots().first().filter(|x| x.2 >= 2 && self.shots.len() > 1) {
            v.push(format!("{} hit you most: {} of {}.", x.0, x.2, x.1 + x.2));
        }
        v
    }
}
fn middle(v: &[f64]) -> Option<f64> {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::tests::named;

    fn seen(first: Option<f64>) -> Seen {
        Seen { began: 1000., latest: Some(1500.), stood: [0., 0.], out: false, was_out: false, first }
    }
    #[test]
    fn says_why() {
        assert_eq!(seen(None).why(true), Why::Stayed { had: 500. });
        assert_eq!(seen(Some(1620.)).why(true), Why::Late { by: 120. });
        assert_eq!(seen(Some(1200.)).why(true), Why::Wrong);
        assert_eq!(Seen { was_out: true, ..seen(Some(1200.)) }.why(true), Why::Back);
        assert_eq!(seen(None).why(false), Why::Into);
        assert_eq!(Why::Late { by: 118. }.words(), "You turned 120 ms too late.");
        assert_eq!(Why::Stayed { had: 520. }.words(), "You kept your way. You had 0.5 s to turn.");
    }
    #[test]
    fn only_another_way_is_a_reaction() {
        let mut s = seen(None);
        s.order(1100., false, false);
        assert_eq!(s.first, None);
        s.order(1300., true, true);
        s.order(1400., true, false);
        assert_eq!((s.first, s.out, s.was_out), (Some(1300.), false, true));
        assert_eq!(seen(Some(1050.)).reaction(), None, "faster than anybody");
    }
    #[test]
    fn counts() {
        let (lux, brand) = (named("Lux Q"), named("Brand W"));
        let mut t = Tally::default();
        assert_eq!((t.share(), t.reaction(), t.lessons(&Habit::default())), (None, None, vec![]));
        for r in [1200., 1300., 1400.] {
            t.dodged(&lux, &seen(Some(r)), r > 1300.);
        }
        t.hit(&brand, &seen(Some(1600.)), Why::Late { by: 100. });
        t.hit(&brand, &seen(Some(1650.)), Why::Late { by: 150. });
        t.dodged(&brand, &seen(None), false);
        assert_eq!((t.share(), t.close, t.row, t.best_row, t.reaction()), (Some(67), 1, 1, 3, Some(400.)));
        assert_eq!(t.shots(), [("Brand W".to_string(), 1, 2), ("Lux Q".to_string(), 3, 0)]);
        let v = t.lessons(&Habit { left: 9, right: 1 });
        assert_eq!(v[0], "2 of 2 hits: you turned too late, by 150 ms as a rule.");
        assert!(v[1].starts_with("You step to your right 90%"), "left for who shoots: {}", v[1]);
        assert_eq!(v[2], "Brand W hit you most: 2 of 3.");
    }
}
