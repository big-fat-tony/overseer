//! The rounds with three lives that were played, to see how it goes over time and which were the best. Kept as words, one line a round.

/// So many are kept.
pub const KEPT: usize = 2000;
/// The line through the rounds is the middle of so many.
pub const TREND: usize = 10;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Round {
    /// Milliseconds since 1970: also its name.
    pub when: u64,
    pub points: u32,
    pub ms: u32,
    pub dodged: u32,
    pub hit: u32,
    pub best_row: u32,
    pub level: u32,
    /// Until they turned, in ms; 0: never.
    pub reaction: u32,
    /// Data Dragon's id of the champion played.
    pub me: String,
}
impl Round {
    /// Of the shots that would have hit, in percent.
    pub fn share(&self) -> u32 {
        (self.dodged * 100 + (self.dodged + self.hit) / 2) / (self.dodged + self.hit).max(1)
    }
}
/// In the order they were played.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rounds(pub Vec<Round>);
impl Rounds {
    pub fn words(&self) -> String {
        let one = |r: &Round| {
            let Round { when, points, ms, dodged, hit, best_row, level, reaction, me } = r;
            format!("{when} {points} {ms} {dodged} {hit} {best_row} {level} {reaction} {me}\n")
        };
        self.0.iter().map(one).collect()
    }
    /// A line that cannot be read is left out.
    pub fn parse(s: &str) -> Rounds {
        let one = |l: &str| {
            let (when, rest) = l.split_once(' ')?;
            let v: Vec<&str> = rest.split(' ').collect();
            let [n @ .., me] = &v[..] else { return None };
            let n: Vec<u32> = n.iter().map(|x| x.parse().ok()).collect::<Option<_>>()?;
            let [points, ms, dodged, hit, best_row, level, reaction] = n[..] else { return None };
            Some(Round { when: when.parse().ok()?, points, ms, dodged, hit, best_row, level, reaction, me: me.to_string() })
        };
        Rounds(s.lines().filter_map(one).collect())
    }
    /// One more. Which place it took among those that are kept: 1 is the best.
    pub fn add(&mut self, r: Round) -> usize {
        let points = r.points;
        self.0.push(r);
        while self.0.len() > KEPT {
            // (the best one stays, however old)
            let best = self.best().first().map(|b| b.when);
            let i = self.0.iter().position(|x| Some(x.when) != best).unwrap_or(0);
            self.0.remove(i);
        }
        self.0.iter().filter(|x| x.points >= points).count()
    }
    /// Those of `other` too that are not here, by time.
    pub fn join(&mut self, other: Rounds) {
        let more: Vec<Round> = other.0.into_iter().filter(|r| self.0.iter().all(|x| x.when != r.when)).collect();
        self.0.extend(more);
        self.0.sort_by_key(|r| r.when);
    }
    /// The best first; of two with as many points the older one.
    pub fn best(&self) -> Vec<&Round> {
        let mut v: Vec<&Round> = self.0.iter().collect();
        v.sort_by_key(|r| std::cmp::Reverse(r.points));
        v
    }
    /// For each round the average of it and up to nine before.
    pub fn trend(&self) -> Vec<f64> {
        let p: Vec<f64> = self.0.iter().map(|r| r.points.into()).collect();
        (1..=p.len()).map(|i| &p[i.saturating_sub(TREND)..i]).map(|v| v.iter().sum::<f64>() / v.len() as f64).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn of(points: &[u32]) -> Rounds {
        let one = |(i, p): (usize, &u32)| Round { when: 1000 + i as u64, points: *p, ms: 61_000, dodged: 9, hit: 3, best_row: 5, level: 6, reaction: 310, me: "Jinx".into() };
        Rounds(points.iter().enumerate().map(one).collect())
    }
    #[test]
    fn are_the_same_after_a_restart() {
        let r = of(&[300, 900]);
        assert_eq!(Rounds::parse(&r.words()), r);
        assert_eq!(Rounds::parse(&format!("what\n1 2 3\n{}", r.words())), r);
        assert_eq!(Rounds::parse(""), Rounds::default());
        assert_eq!(r.0[0].share(), 75);
        assert_eq!(Round::default().share(), 0);
    }
    #[test]
    fn a_round_takes_its_place() {
        let mut r = of(&[300, 900, 600]);
        let new = |p| Round { when: 9, points: p, ..Default::default() };
        assert_eq!([r.add(new(700)), r.add(new(1000)), r.add(new(1000)), r.add(new(0))], [2, 1, 2, 7]);
        assert_eq!(r.best().iter().map(|r| r.points).collect::<Vec<_>>(), [1000, 1000, 900, 700, 600, 300, 0]);
    }
    #[test]
    fn the_best_one_stays() {
        let mut r = of(&vec![5; KEPT]);
        r.0[0].points = 50;
        r.add(Round { when: 9, ..Default::default() });
        assert_eq!((r.0.len(), r.0[0].points, r.0[1].when), (KEPT, 50, 1002));
    }
    #[test]
    fn no_place_is_after_the_last_one() {
        let mut r = of(&vec![5; KEPT]);
        assert_eq!((r.add(Round { when: 9, ..Default::default() }), r.0.len()), (KEPT, KEPT));
    }
    #[test]
    fn what_could_not_be_saved_joins_the_others() {
        let all = of(&[300, 900, 600]);
        let mut r = Rounds(vec![all.0[0].clone(), all.0[2].clone()]);
        r.join(Rounds(all.0[..2].to_vec()));
        assert_eq!(r, all);
    }
    #[test]
    fn the_trend_is_the_average_of_ten() {
        assert_eq!(of(&[100, 300]).trend(), [100., 200.]);
        let mut v = vec![0; 10];
        v.extend([100; 10]);
        assert_eq!((of(&v).trend()[9], of(&v).trend()[14], of(&v).trend()[19]), (0., 50., 100.));
    }
}
