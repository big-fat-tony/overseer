//! Where a marksman stands and how they move: how far from the other one, from the minions, and how often they turn.
use crate::numbers::Numbers;
use crate::trace::{At, LOOK, Trace, far};

/// Half as wide as a champion.
const BODY: f64 = 65.;
/// Slower than this is standing, in units a second.
const STANDS: f64 = 60.;
/// Another way than before, in degrees.
const TURN: f64 = 45.;
/// Minions so near to somebody are beside them.
pub const BESIDE: f64 = 500.;
/// And so near they are in the fight.
const FIGHT: f64 = 1400.;
/// So many minions more are a big wave.
const MORE: i32 = 3;

/// How much farther away somebody is than the other one's attacks reach; below 0: in reach.
pub fn room(t: &Trace, (a, b): (usize, usize), look: usize) -> f64 {
    far(t.laners[a].stands[look].at, t.laners[b].stands[look].at) - t.laners[b].range - 2. * BODY
}
/// How many minions more somebody's side has around there.
pub fn more(t: &Trace, (a, b): (usize, usize), look: usize) -> i32 {
    let red = t.laners[a].red;
    let (p, q) = (t.laners[a].stands[look].at, t.laners[b].stands[look].at);
    let n = |red| t.there(red, look).filter(|(_, m)| far(*m, p).min(far(*m, q)) < FIGHT).count() as i32;
    n(red) - n(!red)
}
/// The words for how the waves are.
pub fn wave(more: i32) -> &'static str {
    match more {
        i32::MIN..=-3 => "smaller wave",
        -2..MORE => "even waves",
        _ => "bigger wave",
    }
}
/// The words for how much health is left.
pub fn health(share: f64) -> &'static str {
    match share {
        x if x < 0.35 => "low health",
        x if x < 0.7 => "middle health",
        _ => "good health",
    }
}
/// How many of the other side's minions stand beside somebody.
pub fn beside(t: &Trace, a: usize, look: usize) -> usize {
    let at = t.laners[a].stands[look].at;
    t.there(!t.laners[a].red, look).filter(|m| far(m.1, at) < BESIDE).count()
}

/// Everything about one of the two. `fits`: the looks to take.
pub fn measure(t: &Trace, pair: (usize, usize), fits: &[bool], n: &mut Numbers) {
    let (a, b) = pair;
    let (me, you) = (&t.laners[a], &t.laners[b]);
    let looks: Vec<usize> = (0..fits.len()).filter(|i| fits[*i]).collect();
    // (twice a second is enough for where)
    let (mut within, mut near) = (0., 0.);
    for i in looks.iter().copied().step_by(5) {
        let (x, r) = (me.stands[i], room(t, pair, i));
        near += 1.;
        within += f64::from(u8::from(r < 0.));
        n.value("distance to the other marksman", far(x.at, you.stands[i].at));
        n.value("outside the other's attack range by", r);
        n.value(&format!("- {}", health(x.share())), r);
        let m = more(t, pair, i);
        n.value(&format!("- {}", wave(m)), r);
        let s = |p: At| Trace::ahead(me.red, p);
        // (the siege and melee ones go first; those far down the lane are another wave)
        let front = t.there(me.red, i).map(|m| s(m.1)).filter(|m| (m - s(x.at)).abs() < FIGHT).fold(f64::MIN, f64::max);
        if front > f64::MIN {
            n.value("behind the foremost own minion by", front - s(x.at));
        }
        let least = t.there(!me.red, i).map(|m| far(m.1, x.at)).fold(f64::MAX, f64::min);
        if least < 2. * FIGHT {
            n.value("to the nearest enemy minion", least);
        }
    }
    n.rate("share of the time in the other's range", within, near);
    steps(t, pair, &looks, n);
}
fn steps(t: &Trace, (a, b): (usize, usize), looks: &[usize], n: &mut Numbers) {
    let (me, you) = (&t.laners[a].stands, &t.laners[b].stands);
    let (mut stood, mut all, mut turns, mut aside, mut long, mut pauses) = (0., 0., 0., 0., 0., 0.);
    let (mut way, mut since, mut still): (Option<At>, usize, usize) = (None, 0, 0);
    for w in looks.windows(2).filter(|w| w[1] == w[0] + 1) {
        let (p, q) = (me[w[0]].at, me[w[1]].at);
        let d = [q[0] - p[0], q[1] - p[1]];
        let l = d[0].hypot(d[1]);
        // (nobody walks so fast: a jump)
        if l > 100. {
            way = None;
            continue;
        }
        all += 1.;
        if l * 1000. / f64::from(LOOK) < STANDS {
            stood += 1.;
            still += 1;
            continue;
        }
        if still > 0 {
            n.value("one pause, ms", f64::from(LOOK) * still as f64);
            pauses += 1.;
            still = 0;
        }
        let to = you[w[0]].at;
        let line = [to[0] - p[0], to[1] - p[1]];
        let far = line[0].hypot(line[1]).max(1.);
        aside += (d[0] * line[1] - d[1] * line[0]).abs() / far;
        long += l;
        if way.is_none_or(|v| turned(v, d) > TURN) {
            if way.is_some() {
                turns += 1.;
                n.value("one way straight on, ms", f64::from(LOOK) * (w[0] - since) as f64);
            }
            since = w[0];
        }
        way = Some(d);
    }
    let minutes = all * f64::from(LOOK) / 60_000.;
    n.rate("share of the time standing still", stood, all);
    n.rate("pauses a minute", pauses, minutes);
    n.rate("other ways a minute", turns, minutes);
    n.rate("share of the steps to the side", aside, long);
}
/// Degrees between two ways.
pub fn turned(a: At, b: At) -> f64 {
    let c = (a[0] * b[0] + a[1] * b[1]) / (a[0].hypot(a[1]) * b[0].hypot(b[1])).max(1e-9);
    c.clamp(-1., 1.).acos().to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::tests::{lane, middle, minion};

    fn of(t: &Trace, pair: (usize, usize)) -> Numbers {
        let mut n = Numbers::default();
        measure(t, pair, &vec![true; t.looks()], &mut n);
        n
    }
    #[test]
    fn says_how_far_they_are_from_each_other() {
        let n = of(&lane(20, |_| 0., |_| 700.), (0, 1));
        assert!((middle(&n, "distance to the other marksman") - 700.).abs() < 5.);
        assert!((middle(&n, "outside the other's attack range by") - 70.).abs() < 5., "500 and two times half a body");
        assert_eq!(middle(&n, "share of the time in the other's range"), 0.);
        assert_eq!(middle(&of(&lane(20, |_| 0., |_| 600.), (1, 0)), "share of the time in the other's range"), 1.);
    }
    #[test]
    fn behind_is_behind_for_both_sides() {
        let mut t = lane(5, |_| -300., |_| 400.);
        for (red, s) in [(false, -50.), (false, -400.), (true, 50.), (true, 300.)] {
            minion(&mut t, red, s, 100., None);
        }
        for (pair, far) in [((0, 1), 250.), ((1, 0), 350.)] {
            assert!((middle(&of(&t, pair), "behind the foremost own minion by") - far).abs() < 5.);
        }
        assert!((middle(&of(&t, (0, 1)), "to the nearest enemy minion") - 350.).abs() < 5.);
    }
    #[test]
    fn counts_pauses_and_other_ways() {
        // forward for 1 s, standing for 0.5 s, back for 1 s, forward again
        let s = |i: usize| match i {
            0..10 => i as f64 * 30.,
            10..15 => 300.,
            15..25 => 300. - (i - 15) as f64 * 30.,
            _ => (i - 25) as f64 * 30.,
        };
        let n = of(&lane(36, s, |_| 1500.), (0, 1));
        assert_eq!(middle(&n, "one pause, ms"), 500.);
        assert!((middle(&n, "other ways a minute") * 3500. / 60_000. - 2.).abs() < 1e-6);
        assert!(middle(&n, "share of the steps to the side") < 0.2);
    }
    #[test]
    fn waves_and_health_have_words() {
        assert_eq!([-3, -2, 2, 3].map(wave), ["smaller wave", "even waves", "even waves", "bigger wave"]);
        assert_eq!([0.2, 0.5, 0.9].map(health), ["low health", "middle health", "good health"]);
        assert!((turned([1., 0.], [0., 1.]) - 90.).abs() < 1e-6);
    }
}
