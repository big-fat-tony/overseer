//! What the numbers in the words about an ability are made of: written by the converter as `numbers.ova`, asked by the tooltip.
use crate::from_bytes;
use serde::{Deserialize, Serialize};
mod words;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Numbers {
    pub patch: String,
    /// By name.
    pub champions: Vec<Abilities>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Abilities {
    /// Lower case.
    pub name: String,
    /// Of Q W E R: ([`crate::name_hash`] of what the words call it, what it is), by hash.
    pub of: [Vec<(u32, Part)>; 4],
    /// Of its other spells, which the words sometimes name: by the hash of the spell's name.
    pub others: Vec<(u32, Vec<(u32, Part)>)>,
    /// Of Q W E R: nothing speaks against its numbers. Where real hits do not fit, only the formula is said.
    pub sure: [bool; 4],
    /// Real casts have shown that ability haste, and nothing else, shortens its cooldown.
    pub hasted: [bool; 4],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Stat {
    AbilityPower,
    Attack,
    Armor,
    MagicResist,
    Health,
    Mana,
    CritChance,
    CritDamage,
    AttackSpeed,
    MoveSpeed,
    Haste,
    Lethality,
}
/// All of a stat, what the champion has by itself, or what came on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Share {
    All,
    Base,
    Bonus,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Part {
    Is(f32),
    /// By rank, from 1.
    Rank(Vec<f32>),
    /// By level, from 1.
    Level(Vec<f32>),
    /// So much for each point.
    Of(Stat, Share, Box<Part>),
    /// So much for each of something that is counted in the game, such as stacks.
    Each(Box<Part>),
    Sum(Vec<Part>),
    Times(Box<Part>, Box<Part>),
    /// At least, at most.
    Within(Box<Part>, f32, f32),
    /// To be shown as a share of a hundred.
    Percent(Box<Part>),
}
/// A formula at one rank and level: a number, and so much for each point of some stats.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub base: f64,
    /// Each once, in order, none with 0.
    pub by: Vec<(Stat, Share, f64)>,
    /// For each of what is counted.
    pub each: f64,
    pub percent: bool,
}
impl Line {
    fn is(base: f64) -> Line {
        Line { base, ..Default::default() }
    }
    fn plain(&self) -> bool {
        self.by.is_empty() && self.each == 0.
    }
    fn times(mut self, x: f64) -> Line {
        self.base *= x;
        self.each *= x;
        self.by.iter_mut().for_each(|b| b.2 *= x);
        self.by.retain(|b| b.2 != 0.);
        self
    }
    fn and(mut self, o: Line) -> Line {
        self.base += o.base;
        self.each += o.each;
        self.percent |= o.percent;
        for (stat, share, x) in o.by {
            match self.by.iter_mut().find(|b| (b.0, b.1) == (stat, share)) {
                Some(b) => b.2 += x,
                None => self.by.push((stat, share, x)),
            }
        }
        self.by.retain(|b| b.2 != 0.);
        self.by.sort_by_key(|b| (b.0, b.1));
        self
    }
    /// With the numbers of a champion. None: one of them is not known, or something is counted.
    pub fn value(&self, stat: impl Fn(Stat, Share) -> Option<f64>) -> Option<f64> {
        if self.each != 0. {
            return None;
        }
        self.by.iter().try_fold(self.base, |sum, b| Some(sum + b.2 * stat(b.0, b.1)?))
    }
}
/// The same where a stat is multiplied by a stat.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Line(Line),
    Times(Box<Said>, Box<Said>),
    Sum(Vec<Said>),
    /// So long before ability haste.
    Waits(Box<Said>),
}
impl Said {
    pub(crate) fn times(self, x: f64) -> Said {
        match self {
            Said::Line(l) => Said::Line(l.times(x)),
            Said::Times(a, b) => Said::Times(Box::new(a.times(x)), b),
            Said::Sum(v) => Said::Sum(v.into_iter().map(|s| s.times(x)).collect()),
            Said::Waits(s) => Said::Waits(Box::new(s.times(x))),
        }
    }
    pub fn value(&self, stat: &impl Fn(Stat, Share) -> Option<f64>) -> Option<f64> {
        Some(match self {
            Said::Line(l) => l.value(stat)?,
            Said::Times(a, b) => a.value(stat)? * b.value(stat)?,
            Said::Sum(v) => v.iter().try_fold(0., |sum, s| Some(sum + s.value(stat)?))?,
            Said::Waits(s) => s.value(stat)? * 100. / (100. + stat(Stat::Haste, Share::All)?),
        })
    }
}
fn nth(v: &[f32], n: usize) -> Option<f64> {
    v.get(n.max(1) - 1).or(v.last()).map(|x| f64::from(*x))
}
impl Part {
    /// What a waiting time is multiplied by: less with ability haste. Written so that a viewer that does not know it finds no plain sum in it, and says nothing.
    pub fn less_with_haste() -> Part {
        let haste = |by| Part::Of(Stat::Haste, Share::Base, Box::new(by));
        haste(haste(Part::Is(1.)))
    }
    /// None: there is no short way to say it.
    pub fn said(&self, rank: usize, level: usize) -> Option<Said> {
        if let Some(l) = self.line(rank, level) {
            return Some(Said::Line(l));
        }
        let of = |p: &Part| p.said(rank, level);
        let plain = |s: &Said| matches!(s, Said::Line(l) if l.plain() && !l.percent).then(|| s.value(&|_, _| None)).flatten();
        Some(match self {
            // (the haste may stand first or last, or by itself)
            p if *p == Part::less_with_haste() => Said::Waits(Box::new(Said::Line(Line::is(1.)))),
            Part::Of(stat, share, by) => Said::Times(Box::new(Said::Line(Line { by: vec![(*stat, *share, 1.)], ..Default::default() })), Box::new(of(by)?)),
            Part::Sum(v) => {
                let (mut line, mut more) = (Line::default(), vec![]);
                for s in v.iter().map(of) {
                    match s? {
                        Said::Line(l) => line = line.and(l),
                        Said::Sum(v) => v.into_iter().for_each(|s| match s {
                            Said::Line(l) => line = std::mem::take(&mut line).and(l),
                            s => more.push(s),
                        }),
                        s => more.push(s),
                    }
                }
                if line != Line::default() {
                    more.insert(0, Said::Line(line));
                }
                if more.len() == 1 { more.pop()? } else { Said::Sum(more) }
            }
            Part::Times(a, b) if **b == Part::less_with_haste() => Said::Waits(Box::new(of(a)?)),
            Part::Times(a, b) if **a == Part::less_with_haste() => Said::Waits(Box::new(of(b)?)),
            Part::Times(a, b) => {
                let (a, b) = (of(a)?, of(b)?);
                match (plain(&a), plain(&b)) {
                    (Some(x), _) => b.times(x),
                    (_, Some(x)) => a.times(x),
                    _ => Said::Times(Box::new(a), Box::new(b)),
                }
            }
            _ => return None,
        })
    }
    /// None: it is no plain sum, so there is no short way to say it.
    pub fn line(&self, rank: usize, level: usize) -> Option<Line> {
        let of = |p: &Part| p.line(rank, level);
        Some(match self {
            Part::Is(x) => Line::is(f64::from(*x)),
            Part::Rank(v) => Line::is(nth(v, rank)?),
            Part::Level(v) => Line::is(nth(v, level)?),
            Part::Of(stat, share, by) => {
                let x = of(by).filter(Line::plain)?.base;
                Line { by: if x == 0. { vec![] } else { vec![(*stat, *share, x)] }, ..Default::default() }
            }
            Part::Each(by) => Line { each: of(by).filter(Line::plain)?.base, ..Default::default() },
            Part::Sum(v) => v.iter().try_fold(Line::default(), |sum, p| Some(sum.and(of(p)?)))?,
            Part::Times(a, b) => match (of(a)?, of(b)?) {
                (a, b) if b.plain() => a.times(b.base),
                (a, b) if a.plain() => b.times(a.base),
                _ => return None,
            },
            Part::Within(p, least, most) => {
                let x = of(p).filter(Line::plain)?;
                Line::is(x.base.clamp(f64::from(*least), f64::from(*most)))
            }
            Part::Percent(p) => Line { percent: true, ..of(p)?.times(100.) },
        })
    }
}
/// Stands among an ability's formulas if its numbers may be said, but no hits prove them. An older viewer does not ask for this name, and says formulas only.
const WORKED_OUT: &str = "~";
impl Abilities {
    pub fn worked_out(&self, slot: usize) -> bool {
        at(&self.of[slot], WORKED_OUT).is_some()
    }
    pub fn set_worked_out(&mut self, slot: usize) {
        let (of, name) = (&mut self.of[slot], crate::name_hash(WORKED_OUT));
        if let Err(i) = of.binary_search_by_key(&name, |x| x.0) {
            of.insert(i, (name, Part::Is(1.)));
        }
    }
}
impl Numbers {
    pub fn read(b: &[u8]) -> Result<Numbers, String> {
        from_bytes(b)
    }
    /// `name`: in any case.
    pub fn abilities(&self, name: &str) -> Option<&Abilities> {
        let name = name.to_lowercase();
        Some(&self.champions[self.champions.binary_search_by(|c| c.name.cmp(&name)).ok()?])
    }
}
fn at<'a, T>(all: &'a [(u32, T)], name: &str) -> Option<&'a T> {
    Some(&all[all.binary_search_by_key(&crate::name_hash(name), |x| x.0).ok()?].1)
}
impl Abilities {
    /// `slot`: 0-3; `name`: what the words call it, "name" or "spell.other:name".
    pub fn part(&self, slot: usize, name: &str) -> Option<&Part> {
        match name.strip_prefix("spell.").and_then(|n| n.split_once(':')) {
            Some((spell, name)) => at(at(&self.others, spell)?, name),
            None => at(self.of.get(slot)?, name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Part::*;

    #[test]
    fn found_by_name_also_in_another_spell() {
        let list = |x: f32| vec![(crate::name_hash("Damage"), Is(x))];
        let a = Abilities { name: "a".into(), of: [list(1.), vec![], vec![], vec![]], others: vec![(crate::name_hash("other"), list(2.))], ..Default::default() };
        let n = Numbers { patch: "1.2".into(), champions: vec![a] };
        let a = n.abilities("A").unwrap();
        assert_eq!((a.part(0, "damage"), a.part(0, "spell.other:damage"), a.part(1, "damage"), a.part(0, "spell.x:damage")), (Some(&Is(1.)), Some(&Is(2.)), None, None));
        assert_eq!(n.abilities("b"), None);
    }
    fn shot() -> Part {
        Sum(vec![Rank(vec![10., 20., 30.]), Of(Stat::AbilityPower, Share::All, Box::new(Is(0.5)))])
    }
    #[test]
    fn a_base_by_rank_and_a_share_of_a_stat() {
        let l = shot().line(2, 1).unwrap();
        assert_eq!((l.base, l.by.clone()), (20., vec![(Stat::AbilityPower, Share::All, 0.5)]));
        assert_eq!(l.value(|_, _| Some(100.)), Some(70.));
    }
    #[test]
    fn no_number_without_the_stat_or_with_something_counted() {
        assert_eq!(shot().line(1, 1).unwrap().value(|_, _| None), None);
        let l = Sum(vec![Is(5.), Each(Box::new(Is(2.)))]).line(1, 1).unwrap();
        assert_eq!((l.each, l.value(|_, _| Some(1.))), (2., None));
    }
    #[test]
    fn all_of_it_times_a_number() {
        let l = Times(Box::new(Is(2.)), Box::new(shot())).line(3, 1).unwrap();
        assert_eq!((l.base, l.by[0].2), (60., 1.));
        assert_eq!(Times(Box::new(shot()), Box::new(shot())).line(1, 1), None, "a stat times a stat is no sum");
    }
    #[test]
    fn a_stat_times_a_stat() {
        let s = Times(Box::new(shot()), Box::new(Sum(vec![Is(1.), Of(Stat::CritChance, Share::All, Box::new(Is(0.5)))]))).said(1, 1).unwrap();
        assert_eq!(s.value(&|s, _| Some(if s == Stat::CritChance { 1. } else { 100. })), Some(90.));
        assert_eq!(s.value(&|s, _| (s != Stat::CritChance).then_some(1.)), None);
    }
    #[test]
    fn a_wait_is_shorter_with_haste_and_no_plain_sum_for_an_older_viewer() {
        let p = Times(Box::new(Is(30.)), Box::new(Part::less_with_haste()));
        assert_eq!((p.said(1, 1).unwrap().value(&|_, _| Some(50.)), p.line(1, 1)), (Some(20.), None));
        let turned = Times(Box::new(Part::less_with_haste()), Box::new(Is(30.)));
        assert_eq!(turned.said(1, 1), p.said(1, 1));
        assert_eq!(Part::less_with_haste().said(1, 1).unwrap().value(&|_, _| Some(100.)), Some(0.5));
    }
    #[test]
    fn what_has_a_limit_only_if_it_is_a_number() {
        assert_eq!(Within(Box::new(Level(vec![1., 9.])), 0., 5.).line(1, 2).unwrap().base, 5.);
        assert_eq!(Within(Box::new(shot()), 0., 5.).line(1, 1), None);
    }
    #[test]
    fn the_same_stat_twice_is_said_once() {
        assert_eq!(Sum(vec![shot(), shot()]).line(1, 1).unwrap().by, [(Stat::AbilityPower, Share::All, 1.)]);
    }
    #[test]
    fn a_share_of_a_hundred() {
        let l = Percent(Box::new(Is(0.25))).line(1, 1).unwrap();
        assert_eq!((l.base, l.percent), (25., true));
    }
}
