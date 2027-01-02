//! Attacks on the other marksman: how often and when, what comes before and after, and how an exchange goes.
use crate::numbers::Numbers;
use crate::place::{beside, health, more, room, wave};
use crate::trace::{At, LOOK, On, Trace, far};

/// Between two blows of one exchange lies no more than this, in ms.
const APART: u32 = 3000;
/// So long before an attack one sees whether they came nearer, and so long after it or a blow whether they went away; in looks.
const BEFORE: usize = 10;
const AFTER: usize = 15;
/// Who attacked so long ago or less is busy, in ms.
const BUSY: u32 = 600;
/// A level is new for so long, in looks.
const NEW: usize = 150;

/// How far somebody went away from a place between two looks.
fn away(t: &Trace, a: usize, from: At, (i, j): (usize, usize)) -> f64 {
    far(t.laners[a].stands[j].at, from) - far(t.laners[a].stands[i].at, from)
}
/// The other one attacks a minion, or just did.
fn farms(t: &Trace, b: usize, at: u32) -> bool {
    let v = &t.laners[b].attacks;
    let i = v.partition_point(|x| x.t <= at);
    i > 0 && v[i - 1].t + BUSY > at && matches!(v[i - 1].on, On::Minion(_))
}
/// One has a level more: since when.
fn leads(t: &Trace, (a, b): (usize, usize), i: usize) -> &'static str {
    let l = |w: usize, i: usize| t.laners[w].stands[i].level;
    let was = i.saturating_sub(NEW);
    match (l(a, i).cmp(&l(b, i)), l(a, i) > l(a, was), l(b, i) > l(b, was)) {
        (std::cmp::Ordering::Greater, true, _) => "just a level ahead",
        (std::cmp::Ordering::Less, _, true) => "just a level behind",
        _ => "no new level between them",
    }
}
pub fn measure(t: &Trace, pair: (usize, usize), fits: &[bool], n: &mut Numbers) {
    let (a, b) = pair;
    let me = &t.laners[a];
    let fit = |ms: u32| t.look(ms).filter(|i| fits[*i]);
    let minutes = |f: &dyn Fn(usize) -> bool| (0..fits.len()).step_by(5).filter(|i| fits[*i] && f(*i)).count() as f64 * 5. * f64::from(LOOK) / 60_000.;
    let hits: Vec<(u32, usize)> = me.attacks.iter().filter(|x| !x.stopped && x.on == On::Laner(b)).filter_map(|x| Some((x.t, fit(x.t)?))).collect();
    let rate = |n: &mut Numbers, name: &str, f: &dyn Fn(usize) -> bool| n.rate(name, hits.iter().filter(|h| f(h.1)).count() as f64, minutes(f));
    rate(n, "attacks on the other marksman a minute", &|_| true);
    for w in ["low health", "middle health", "good health"] {
        rate(n, &format!("- with {w}"), &|i| health(me.stands[i].share()) == w);
    }
    for w in ["low health", "middle health", "good health"] {
        rate(n, &format!("- the other has {w}"), &|i| health(t.laners[b].stands[i].share()) == w);
    }
    for w in ["smaller wave", "even waves", "bigger wave"] {
        rate(n, &format!("- with a {w}"), &|i| wave(more(t, pair, i)) == w);
    }
    for w in ["just a level ahead", "no new level between them", "just a level behind"] {
        rate(n, &format!("- {w}"), &|i| leads(t, pair, i) == w);
    }
    rate(n, "- the other attacks a minion", &|i| farms(t, b, t.time(i)));
    rate(n, "- in the other's range", &|i| room(t, pair, i) < 0.);
    for (at, i) in &hits {
        n.value("enemy minions beside them at such an attack", beside(t, a, *i) as f64);
        if *i >= BEFORE && i + AFTER < fits.len() {
            let you = t.laners[b].stands[*i].at;
            n.value("they came nearer in the second before by", -away(t, a, you, (i - BEFORE, *i)));
            n.value("they went away in the 1.5 s after by", away(t, a, you, (*i, i + AFTER)));
        }
        let again = me.attacks.iter().any(|x| x.t > *at && x.t < at + 2200 && !x.stopped && x.on == On::Laner(b));
        n.rate("share followed by another one at once", f64::from(u8::from(again)), 1.);
    }
    exchanges(t, pair, fits, n);
}
fn exchanges(t: &Trace, (a, b): (usize, usize), fits: &[bool], n: &mut Numbers) {
    let mut v: Vec<_> = t.blows.iter().filter(|x| (x.by, x.to) == (a, b) || (x.by, x.to) == (b, a)).filter(|x| t.look(x.t).is_some_and(|i| fits[i])).collect();
    v.sort_by_key(|x| x.t);
    let minutes = fits.iter().filter(|f| **f).count() as f64 * f64::from(LOOK) / 60_000.;
    let full = |w: usize, at: u32| t.look(at).map_or(1., |i| t.laners[w].stands[i].full.max(1.));
    let (mut all, mut first) = (0., 0.);
    for x in v.chunk_by(|x, y| y.t < x.t + APART) {
        let part = |by: usize| x.iter().filter(|b| b.by == by).map(|b| b.much / full(b.to, b.t)).sum::<f64>() * 100.;
        all += 1.;
        first += f64::from(u8::from(x[0].by == a));
        n.value("one exchange, ms", f64::from(x[x.len() - 1].t - x[0].t));
        n.value("- blows of theirs in it", x.iter().filter(|b| b.by == a).count() as f64);
        n.value("- % of health that they take in it", part(a));
        n.rate("- share that the other answers", f64::from(u8::from(x[0].by == a && part(b) > 0.)), f64::from(u8::from(x[0].by == a)));
        // (what they do after the first blow that they got in it)
        if let Some(i) = x.iter().find(|b| b.by != a).and_then(|b| t.look(b.t)).filter(|i| i + AFTER < fits.len()) {
            let from = t.laners[b].stands[i].at;
            let went = away(t, a, from, (i, i + AFTER));
            n.value("they went away in the 1.5 s after the first blow on them by", went);
            n.rate("- share that comes nearer instead", f64::from(u8::from(went < -50.)), 1.);
            let at = t.time(i);
            let back = t.laners[a].attacks.iter().any(|x| x.t + 300 > at && x.t < at + 2000 && !x.stopped && x.on == On::Laner(b));
            n.rate("- share that attacks back within 2 s", f64::from(u8::from(back)), 1.);
        }
    }
    n.rate("exchanges a minute", all, minutes);
    n.rate("- share that they begin", first, all);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::tests::{lane, middle, minion};
    use crate::trace::{Attack, Blow};

    fn at_laner(t: u32, on: usize) -> Attack {
        Attack { t, on: On::Laner(on), stopped: false }
    }
    fn of(t: &Trace, pair: (usize, usize)) -> Numbers {
        let mut n = Numbers::default();
        measure(t, pair, &vec![true; t.looks()], &mut n);
        n
    }
    #[test]
    fn attacks_are_counted_by_the_moment() {
        // (a minute; the other one attacks a minion the whole second half of it)
        let mut t = lane(600, |_| 0., |_| 600.);
        let m = minion(&mut t, false, 100., 50., None);
        t.laners[1].attacks = (40_000..70_000).step_by(500).map(|t| Attack { t, on: On::Minion(m), stopped: false }).collect();
        t.laners[0].attacks = [20_000, 45_000, 55_000].map(|t| at_laner(t, 1)).to_vec();
        let n = of(&t, (0, 1));
        assert!((middle(&n, "attacks on the other marksman a minute") - 3.).abs() < 1e-6);
        assert!((middle(&n, "- the other attacks a minion") - 4.).abs() < 0.1);
        assert_eq!(middle(&n, "- in the other's range"), 3.);
        assert_eq!(middle(&n, "share followed by another one at once"), 0.);
    }
    #[test]
    fn walks_up_and_away_again() {
        // blue comes 300 nearer until 15 s, attacks, and goes 300 back
        let s = |i: usize| if i < 50 { i as f64 * 30. - 1500. } else { -(i.min(65) as f64 - 50.) * 20. };
        let mut t = lane(100, s, |_| 600.);
        t.laners[0].attacks = vec![at_laner(15_000, 1)];
        let n = of(&t, (0, 1));
        assert!((middle(&n, "they came nearer in the second before by") - 300.).abs() < 25.);
        assert!((middle(&n, "they went away in the 1.5 s after by") - 300.).abs() < 25.);
    }
    #[test]
    fn blows_close_together_are_one_exchange() {
        let mut t = lane(600, |_| 0., |_| 600.);
        let blow = |t, by, much| Blow { t, by, to: 1 - by, much };
        t.blows = vec![blow(20_000, 0, 10.), blow(21_000, 1, 5.), blow(22_000, 0, 10.), blow(40_000, 1, 5.)];
        let n = of(&t, (0, 1));
        assert_eq!(middle(&n, "exchanges a minute"), 2.);
        assert_eq!(middle(&n, "- share that they begin"), 0.5);
        assert_eq!(middle(&n, "- share that the other answers"), 1.);
        assert_eq!(n.get("- blows of theirs in it").unwrap().told().unwrap()[2], 2.);
        assert_eq!(n.get("one exchange, ms").unwrap().told().unwrap()[2], 2000.);
    }
    #[test]
    fn a_new_level_counts_for_a_while() {
        let mut t = lane(400, |_| 0., |_| 600.);
        t.laners[0].stands[100..].iter_mut().for_each(|s| s.level = 2);
        assert_eq!([50, 120, 300].map(|i| leads(&t, (0, 1), i)), ["no new level between them", "just a level ahead", "no new level between them"]);
        assert_eq!(leads(&t, (1, 0), 120), "just a level behind");
    }
}
