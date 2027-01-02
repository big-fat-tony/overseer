//! What makes a marksman go where they go: how long they keep a distance, how they walk up to a minion, when they begin on the other one and when they stop,
//! and what they do with their time in between.
use crate::numbers::Numbers;
use crate::place::{beside, health, more, room, turned, wave};
use crate::trace::{LOOK, On, Trace, far};
use ovr_train::fight::{along, how_far};

/// So long without an attack on the other one, and the next begins something new; in ms.
const NEW: u32 = 3000;
/// Half as wide as a champion, and as a minion.
const WIDE: f64 = 65. + 48.;

fn far_away(r: f64) -> &'static str {
    match r {
        x if x < -100. => "well in range",
        x if x < 50. => "at the edge",
        x if x < 200. => "up to 200 outside",
        x if x < 400. => "up to 400 outside",
        _ => "farther outside",
    }
}
fn spread(v: &[(f64, f64)]) -> f64 {
    let n = v.len() as f64;
    let (mx, my) = v.iter().fold((0., 0.), |s, x| (s.0 + x.0 / n, s.1 + x.1 / n));
    let s = v.iter().fold((0., 0., 0.), |s, x| (s.0 + (x.0 - mx) * (x.1 - my), s.1 + (x.0 - mx).powi(2), s.2 + (x.1 - my).powi(2)));
    s.0 / (s.1 * s.2).sqrt().max(1e-9)
}
pub fn measure(t: &Trace, pair: (usize, usize), fits: &[bool], n: &mut Numbers) {
    let me = &t.laners[pair.0];
    let at = |i: usize| me.stands[i].at;
    let all = |i: usize, long: usize| i + long < fits.len() && (i..=i + long).step_by(5).all(|k| fits[k]);
    for s in [1usize, 2, 4, 8] {
        let v: Vec<(f64, f64)> = (0..fits.len()).step_by(5).filter(|i| all(*i, s * 10)).map(|i| (room(t, pair, i), room(t, pair, i + s * 10))).collect();
        if v.len() > 60 {
            n.value(&format!("how alike the distance is {s} s later"), spread(&v));
        }
    }
    for s in [1usize, 3] {
        for i in (0..fits.len()).step_by(10).filter(|i| all(*i, s * 10)) {
            let way: f64 = (i..i + s * 10).map(|k| far(at(k), at(k + 1))).sum();
            n.rate(&format!("of the steps in {s} s so much leads somewhere"), far(at(i), at(i + s * 10)), way);
        }
    }
    for i in (0..fits.len()).step_by(5).filter(|i| fits[*i]) {
        let you = t.laners[pair.1].stands[i].share();
        n.value(&format!("outside the other's range by, and the other has {}", health(you)), room(t, pair, i));
        n.value("beside the middle of the lane by", far(along(how_far(at(i))), at(i)));
        n.value(&format!("outside the other's range by at level {}", ["1", "2, 3", "4, 5", "6 and more"][(me.stands[i].level / 2).clamp(0, 3) as usize]), room(t, pair, i));
    }
    minions(t, pair, fits, n);
    begins(t, pair, fits, n);
    let busy = |i: usize| me.attacks.iter().any(|x| !x.stopped && x.t <= t.time(i) && x.t + 1000 > t.time(i));
    let v: Vec<usize> = (0..fits.len()).step_by(5).filter(|i| fits[*i]).collect();
    n.rate("share of the time within a second after an own attack", v.iter().filter(|i| busy(**i)).count() as f64, v.len() as f64);
    for i in (2..fits.len().saturating_sub(2)).step_by(3).filter(|i| fits[*i] && fits[i - 2]) {
        let d = |i: usize| [at(i + 1)[0] - at(i)[0], at(i + 1)[1] - at(i)[1]];
        let (x, y) = (d(i - 1), d(i));
        if x[0].hypot(x[1]) > 15. && y[0].hypot(y[1]) > 15. && turned(x, y) > 30. {
            n.value("how far they turn, degrees", turned(x, y));
        }
    }
}
/// The way up to a minion, and what is attacked when.
fn minions(t: &Trace, pair: (usize, usize), fits: &[bool], n: &mut Numbers) {
    let me = &t.laners[pair.0];
    let minutes = |f: &dyn Fn(usize) -> bool| (0..fits.len()).step_by(5).filter(|i| fits[*i] && f(*i)).count() as f64 * 5. * f64::from(LOOK) / 60_000.;
    let mut pushes = vec![];
    for x in me.attacks.iter().filter(|x| !x.stopped) {
        let (On::Minion(m), Some(i)) = (x.on, t.look(x.t).filter(|i| fits[*i])) else { continue };
        let m = &t.minions[m];
        let last = m.died.is_some_and(|d| d.1 == Some(pair.0) && d.0 < x.t + 1100);
        if !last && m.hp(i).is_some_and(|hp| hp > 0.5 * m.full) {
            pushes.push(i);
        }
        if last {
            n.value("outside the other's range by at a last hit", room(t, pair, i));
            for (k, name) in [(0, "at a last hit"), (5, "0.5 s before"), (10, "1 s before"), (20, "2 s before")] {
                if let Some(p) = i.checked_sub(k).filter(|i| fits[*i]).and_then(|i| Some((m.at(i)?, me.stands[i].at))) {
                    n.value(&format!("the minion is out of reach by {name}"), far(p.0, p.1) - me.range - WIDE);
                }
            }
            if let Some(hp) = m.hp(i) {
                n.value("health that the minion has then", hp);
            }
        }
    }
    n.rate("attacks a minute on minions with more than half", pushes.len() as f64, minutes(&|_| true));
    for w in ["smaller wave", "even waves", "bigger wave"] {
        let f = |i: usize| wave(more(t, pair, i)) == w;
        n.rate(&format!("- with a {w}, on minions with more than half"), pushes.iter().filter(|i| f(**i)).count() as f64, minutes(&f));
    }
}
/// When they begin on the other one, and how many attacks it becomes.
fn begins(t: &Trace, pair: (usize, usize), fits: &[bool], n: &mut Numbers) {
    let (a, b) = pair;
    let hits: Vec<u32> = t.laners[a].attacks.iter().filter(|x| !x.stopped && x.on == On::Laner(b)).map(|x| x.t).collect();
    let runs: Vec<(usize, usize, u32)> = hits.chunk_by(|x, y| y - x < NEW).filter_map(|r| Some((t.look(r[0]).filter(|i| fits[*i])?, r.len(), r[0]))).collect();
    let fit = |f: &dyn Fn(usize) -> bool| (0..fits.len()).step_by(5).filter(|i| fits[*i] && f(*i)).count() as f64 * 5. * f64::from(LOOK) / 60_000.;
    n.rate("begins on the other one, times a minute", runs.len() as f64, fit(&|_| true));
    let mut when = |name: String, f: &dyn Fn(usize) -> bool| n.rate(&name, runs.iter().filter(|r| f(r.0)).count() as f64, fit(f));
    // (from where they are a second before, for at the attack itself they are in reach)
    let before = |i: usize| i.checked_sub(10).map(|i| room(t, pair, i) + t.laners[b].range - t.laners[a].range);
    for w in ["well in range", "at the edge", "up to 200 outside", "up to 400 outside", "farther outside"] {
        when(format!("- a second after {w}"), &|i| before(i).is_some_and(|r| far_away(r) == w));
    }
    let near = |i: usize| before(i).is_some_and(|r| r < 200.);
    for (w, low, high) in [("none", 0, 1), ("one or two", 1, 3), ("three or more", 3, 99)] {
        when(format!("- near, and {w} of the minions beside them"), &|i| near(i) && (low..high).contains(&beside(t, a, i)));
    }
    for w in ["low health", "middle health", "good health"] {
        when(format!("- near, and the other has {w}"), &|i| near(i) && health(t.laners[b].stands[i].share()) == w);
        when(format!("- near, with {w}"), &|i| near(i) && health(t.laners[a].stands[i].share()) == w);
    }
    let hurt = |i: usize| t.blows.iter().any(|x| (x.by, x.to) == (b, a) && x.t <= t.time(i) && x.t + 2000 > t.time(i));
    when("- near, and hit by them in the last 2 s".into(), &|i| near(i) && hurt(i));
    when("- near, and not hit".into(), &|i| near(i) && !hurt(i));
    let farms = |i: usize| t.laners[b].attacks.iter().any(|x| matches!(x.on, On::Minion(_)) && x.t <= t.time(i) && x.t + 600 > t.time(i));
    when("- near, and the other attacks a minion".into(), &|i| near(i) && farms(i));
    when("- near, and the other does not".into(), &|i| near(i) && !farms(i));
    for (k, h) in hits.iter().enumerate() {
        let Some(i) = t.look(*h).filter(|i| fits[*i]) else { continue };
        let goes_on = f64::from(u8::from(hits.get(k + 1).is_some_and(|x| x - h < NEW)));
        n.rate(&format!("goes on after an attack, the other has {}", health(t.laners[b].stands[i].share())), goes_on, 1.);
        n.rate(&format!("goes on after an attack with {}", health(t.laners[a].stands[i].share())), goes_on, 1.);
        if let Some(x) = hits.get(k + 1).filter(|x| *x - h < NEW) {
            n.value("from one attack of a go to the next, ms", f64::from(x - h));
        }
    }
    for r in &runs {
        n.value("attacks in one go", r.1 as f64);
        n.rate("- share of just one", f64::from(u8::from(r.1 == 1)), 1.);
        n.rate("- share of four and more", f64::from(u8::from(r.1 > 3)), 1.);
        let answered = t.blows.iter().any(|x| (x.by, x.to) == (b, a) && x.t > r.2 && x.t < r.2 + 1500);
        n.rate(if answered { "- share of just one, answered" } else { "- share of just one, not answered" }, f64::from(u8::from(r.1 == 1)), 1.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::Attack;
    use crate::trace::tests::{lane, middle, minion};

    fn of(t: &Trace) -> Numbers {
        let mut n = Numbers::default();
        measure(t, (0, 1), &vec![true; t.looks()], &mut n);
        n
    }
    #[test]
    fn attacks_close_together_are_one_go() {
        let mut t = lane(600, |_| 0., |_| 600.);
        t.laners[0].attacks = [20_000, 21_500, 23_000, 40_000].map(|t| Attack { t, on: On::Laner(1), stopped: false }).to_vec();
        let n = of(&t);
        assert_eq!([middle(&n, "begins on the other one, times a minute"), middle(&n, "- share of just one")], [2., 0.5]);
        assert!((middle(&n, "- a second after at the edge") - 2.).abs() < 0.1);
    }
    #[test]
    fn says_how_they_come_to_a_last_hit() {
        // (60 nearer each look, and there at 15 s)
        let mut t = lane(100, |i| -60. * (50. - i.min(50) as f64), |_| 1500.);
        let m = minion(&mut t, true, 600., 30., Some((15_500, Some(0))));
        t.laners[0].attacks = vec![Attack { t: 15_000, on: On::Minion(m), stopped: false }];
        let n = of(&t);
        let out = |w: &str| middle(&n, &format!("the minion is out of reach by {w}"));
        assert!((out("at a last hit") + 13.).abs() < 5. && (out("0.5 s before") - 287.).abs() < 12.);
        assert_eq!(middle(&n, "health that the minion has then"), 30.);
    }
    #[test]
    fn a_walk_back_and_forth_leads_nowhere() {
        let t = lane(200, |i| if i / 5 % 2 == 0 { (i % 5) as f64 * 30. } else { 150. - (i % 5) as f64 * 30. }, |_| 900.);
        assert!(middle(&of(&t), "of the steps in 1 s so much leads somewhere") < 0.05);
    }
}
