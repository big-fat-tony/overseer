//! Last hits: how many of the other side's minions a marksman gets, and what else they attack.
use crate::numbers::Numbers;
use crate::trace::{At, Attack, LOOK, Minion, On, Trace, far};

/// Who is farther away when a minion dies is not there for it.
const THERE: f64 = 1000.;
/// More than this of its health left: the attack was not for a last hit.
const PUSHES: f64 = 0.5;
/// An attack is over after so long, in ms.
const LANDS: u32 = 1100;

const REASONS: [&str; 4] = ["had attacked it before", "had just attacked another one", "out of reach", "in reach and nothing done"];
/// What they did instead when one died that somebody else got.
fn missed(t: &Trace, a: usize, m: &Minion, (at, i): (u32, usize), place: At) -> &'static str {
    let me = &t.laners[a];
    let recent = || me.attacks.iter().filter(|x| !x.stopped && x.t <= at && x.t + 2000 > at);
    let it = |x: &Attack| matches!(x.on, On::Minion(k) if std::ptr::eq(&t.minions[k], m));
    if recent().any(it) {
        REASONS[0]
    } else if recent().any(|x| x.t + LANDS > at) {
        REASONS[1]
    } else if far(place, me.stands[i].at) > me.range + 113. {
        REASONS[2]
    } else {
        REASONS[3]
    }
}

pub fn measure(t: &Trace, (a, _): (usize, usize), fits: &[bool], n: &mut Numbers) {
    let me = &t.laners[a];
    let fit = |ms: u32| t.look(ms).filter(|i| fits[*i]);
    let (mut got, mut died) = ([0.; 2], [0.; 2]);
    for m in t.minions.iter().filter(|m| m.red != me.red) {
        let Some((at, by)) = m.died else { continue };
        let (Some(i), Some(p)) = (fit(at), m.places.last()) else { continue };
        if far(*p, me.stands[i].at) < THERE {
            died[usize::from(m.siege)] += 1.;
            got[usize::from(m.siege)] += f64::from(u8::from(by == Some(a)));
            if by != Some(a) {
                let why = missed(t, a, m, (at, i), *p);
                REASONS.iter().for_each(|r| n.rate(&format!("missed: {r}"), f64::from(u8::from(*r == why)), 1.));
            }
        }
    }
    n.rate("share of the minions near that they last hit", got[0] + got[1], died[0] + died[1]);
    n.rate("- of the siege minions", got[1], died[1]);
    let minutes = fits.iter().filter(|f| **f).count() as f64 * f64::from(LOOK) / 60_000.;
    n.rate("last hits a minute", got[0] + got[1], minutes);
    let on_minions = me.attacks.iter().filter(|x| !x.stopped).filter_map(|x| if let On::Minion(m) = x.on { Some((x.t, &t.minions[m], fit(x.t)?)) } else { None });
    let (mut all, mut kills, mut pushes) = (0., 0., 0.);
    for (at, m, i) in on_minions {
        all += 1.;
        kills += f64::from(u8::from(m.died.is_some_and(|d| d.1 == Some(a) && d.0 >= at && d.0 < at + LANDS)));
        pushes += f64::from(u8::from(m.hp(i).is_some_and(|hp| hp > PUSHES * m.full)));
    }
    n.rate("attacks on minions a minute", all, minutes);
    n.rate("- of them for a last hit that came", kills, all);
    n.rate("- of them on one with more than half its health", pushes, all);
    let broken = me.attacks.iter().filter(|x| fit(x.t).is_some()).fold((0., 0.), |s, x| (s.0 + f64::from(u8::from(x.stopped)), s.1 + 1.));
    n.rate("share of attacks broken off", broken.0, broken.1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::tests::{lane, middle, minion};

    #[test]
    fn counts_what_dies_near_and_by_whom() {
        let mut t = lane(600, |_| 0., |_| 700.);
        let got = minion(&mut t, true, 300., 90., Some((20_000, Some(0))));
        let lost = minion(&mut t, true, 300., 20., Some((21_000, None)));
        minion(&mut t, true, 1800., 20., Some((21_000, None)));
        minion(&mut t, false, 200., 20., Some((22_000, Some(1))));
        let hit = |t, m, stopped| Attack { t, on: On::Minion(m), stopped };
        t.laners[0].attacks = vec![hit(19_500, got, false), hit(20_500, lost, false), hit(20_700, lost, true)];
        let mut n = Numbers::default();
        measure(&t, (0, 1), &vec![true; 600], &mut n);
        assert_eq!(middle(&n, "share of the minions near that they last hit"), 0.5);
        assert_eq!([middle(&n, "last hits a minute"), middle(&n, "attacks on minions a minute")], [1., 2.]);
        assert_eq!([middle(&n, "- of them for a last hit that came"), middle(&n, "- of them on one with more than half its health")], [0.5, 0.5]);
        assert_eq!(middle(&n, "share of attacks broken off"), 1. / 3.);
        assert_eq!(REASONS.map(|r| middle(&n, &format!("missed: {r}"))), [1., 0., 0., 0.]);
    }
}
