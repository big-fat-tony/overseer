//! Spells: how often, in which moment, how they are aimed, and how fast somebody gets out of their way.
use crate::numbers::Numbers;
use crate::place::turned;
use crate::trace::{At, Cast, LOOK, On, Trace, far};

/// A spell aimed within so many degrees of the other one, and not farther away than this, is for them.
const AIMED: f64 = 35.;
const REACHES: f64 = 1600.;
/// So long after a cast a blow may be its, in ms.
const HITS: u32 = 1500;
/// The moment around a last hit, in ms.
const MOMENT: u32 = 500;
/// Within so much of a spell's start somebody reacts to it, in looks.
const REACTS: usize = 12;

fn off(from: At, to: At, p: At) -> f64 {
    let (d, e) = ([to[0] - from[0], to[1] - from[1]], [p[0] - from[0], p[1] - from[1]]);
    (d[0] * e[1] - d[1] * e[0]).abs() / d[0].hypot(d[1]).max(1.)
}
/// Whether the cast is for the one who stands there.
fn meant(c: &Cast, from: At, you: At) -> bool {
    c.slot < 4 && c.aim.is_some_and(|q| turned([q[0] - from[0], q[1] - from[1]], [you[0] - from[0], you[1] - from[1]]) < AIMED && far(from, you) < REACHES && far(from, q) > 200.)
}
/// They attack a minion around that moment.
fn farms(t: &Trace, b: usize, at: u32) -> bool {
    t.laners[b].attacks.iter().any(|x| x.t < at + MOMENT && x.t + MOMENT > at && matches!(x.on, On::Minion(_)))
}
pub fn measure(t: &Trace, (a, b): (usize, usize), fits: &[bool], n: &mut Numbers) {
    let (me, you) = (&t.laners[a], &t.laners[b]);
    let minutes = fits.iter().filter(|f| **f).count() as f64 * f64::from(LOOK) / 60_000.;
    let fit = |ms: u32| t.look(ms).filter(|i| fits[*i]);
    let mut all = 0.;
    for c in &me.casts {
        let Some(i) = fit(c.t) else { continue };
        let (from, to) = (me.stands[i].at, you.stands[i].at);
        if !meant(c, from, to) {
            continue;
        }
        all += 1.;
        n.rate("- share while the other attacks a minion", f64::from(u8::from(farms(t, b, c.t))), 1.);
        n.value("- aimed beside where the other is by", off(from, c.aim.unwrap_or(to), to));
        n.value("- at a distance of", far(from, to));
        let hit = t.blows.iter().any(|x| (x.by, x.to) == (a, b) && x.t >= c.t && x.t < c.t + HITS) && !me.attacks.iter().any(|x| x.on == On::Laner(b) && x.t + 700 > c.t && x.t < c.t + HITS);
        n.rate("- share that hits", f64::from(u8::from(hit)), 1.);
        if let Some(r) = c.ready.filter(|r| *r >= t.from && *r <= c.t) {
            n.value("- held for, s", f64::from(c.t - r) / 1000.);
        }
    }
    n.rate("spells at the other marksman a minute", all, minutes);
    let moments = (0..fits.len()).step_by(5).filter(|i| fits[*i]).map(|i| farms(t, b, t.time(i)));
    let m = moments.fold((0., 0.), |s, f| (s.0 + f64::from(u8::from(f)), s.1 + 1.));
    n.rate("share of all the time that the other attacks a minion", m.0, m.1);
    reacts(t, (a, b), fits, n);
}
/// A spell aimed closer than this beside somebody was for them, and not for the minions beside them.
const CLOSE: f64 = 250.;
/// The spells that the trainer's enemy has too: how often they are cast at the other marksman once they are learned, and how they are aimed, seen from where
/// that one is going. Of supports too: `a` is anybody of the lane.
pub fn ours(t: &Trace, (a, b): (usize, usize), fits: &[bool], n: &mut Numbers) {
    let (me, v) = (&t.laners[a], &t.laners[b].stands);
    for slot in SLOTS.iter().filter(|x| x.0.eq_ignore_ascii_case(&me.champion)).map(|x| x.1) {
        let title = format!("{} {}", me.champion, ['Q', 'W', 'E', 'R'][usize::from(slot)]);
        let Some(learned) = me.casts.iter().find(|c| c.slot == slot).and_then(|c| t.look(c.t)) else { continue };
        let here = |i: &usize| fits[*i] && me.stands[*i].here && far(me.stands[*i].at, v[*i].at) < 2000.;
        let minutes = (learned..fits.len()).filter(here).count() as f64 * f64::from(LOOK) / 60_000.;
        let mut all = 0.;
        for c in me.casts.iter().filter(|c| c.slot == slot) {
            let (Some(i), Some(aim)) = (t.look(c.t).filter(here), c.aim) else { continue };
            let from = me.stands[i].at;
            if !meant(c, from, v[i].at) || off(from, aim, v[i].at) > CLOSE || i < 2 {
                continue;
            }
            all += 1.;
            let d = [v[i].at[0] - v[i - 2].at[0], v[i].at[1] - v[i - 2].at[1]];
            let line = [v[i].at[0] - from[0], v[i].at[1] - from[1]];
            let side = (line[0] * d[1] - line[1] * d[0]).signum();
            let q = [aim[0] - from[0], aim[1] - from[1]];
            n.value("the trainer's spells: beside where the other is by", off(from, aim, v[i].at));
            if d[0].hypot(d[1]) > 30. {
                n.value("the trainer's spells: to the side that the other walks to by", (line[0] * q[1] - line[1] * q[0]) / q[0].hypot(q[1]).max(1.) * side);
            }
            n.value("the trainer's spells: from a distance of", far(from, v[i].at));
            if let Some(r) = c.ready.filter(|r| *r >= t.from && *r <= c.t) {
                n.value(&format!("{title} held for, s"), f64::from(c.t - r) / 1000.);
            }
        }
        n.rate(&format!("{title} at them a minute"), all, minutes);
    }
}
/// Who of those that stand in the bottom lane has which spell in the trainer.
const SLOTS: [(&str, u8); 33] = [
    ("Bard", 0), ("Blitzcrank", 0), ("Brand", 0), ("Brand", 1), ("Braum", 0), ("Caitlyn", 0), ("Ezreal", 0), ("Ezreal", 1), ("Jhin", 1), ("Jinx", 1), ("Kaisa", 1),
    ("Kalista", 0), ("Karma", 0), ("KogMaw", 2), ("Leona", 2), ("Lux", 0), ("Morgana", 0), ("Nami", 0), ("Nautilus", 0), ("Neeko", 2), ("Rakan", 0), ("Renata", 0),
    ("Senna", 1), ("Seraphine", 2), ("Sivir", 0), ("TahmKench", 0), ("Thresh", 0), ("Velkoz", 2), ("Xerath", 1), ("Xerath", 2), ("Zeri", 1), ("Ziggs", 2), ("Zyra", 2),
];
/// How often somebody takes another way so long after a spell for them began, and how often else.
fn reacts(t: &Trace, (a, b): (usize, usize), fits: &[bool], n: &mut Numbers) {
    let p = &t.laners[a].stands;
    let other_way = |i: usize| {
        let d = |i: usize| [p[i + 1].at[0] - p[i].at[0], p[i + 1].at[1] - p[i].at[1]];
        let (x, y) = (d(i - 1), d(i));
        let (k, l) = (x[0].hypot(x[1]) > 6., y[0].hypot(y[1]) > 6.);
        k != l || k && turned(x, y) > 30.
    };
    let ok = |i: usize| i > 0 && i + 1 < fits.len() && fits[i];
    let usual = (1..fits.len()).step_by(3).filter(|i| ok(*i)).fold((0., 0.), |s, i| (s.0 + f64::from(u8::from(other_way(i))), s.1 + 1.));
    n.rate("another way in any tenth of a second", usual.0, usual.1);
    for c in &t.laners[b].casts {
        let Some(i) = t.look(c.t).filter(|i| ok(*i) && ok(i + REACTS)) else { continue };
        if meant(c, t.laners[b].stands[i].at, p[i].at) {
            for k in 0..REACTS {
                n.rate(&format!("- {} ms after a spell for them began", k as u32 * LOOK), f64::from(u8::from(other_way(i + k))), 1.);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::Blow;
    use crate::trace::tests::{lane, middle};
    use ovr_train::fight::along;

    fn cast(t: u32, aim: At) -> Cast {
        Cast { t, slot: 0, aim: Some(aim), ready: Some(t - 2000) }
    }
    #[test]
    fn only_what_is_aimed_at_the_other_one_counts() {
        let mut t = lane(600, |_| 0., |_| 800.);
        t.laners[0].casts = vec![cast(20_000, along(1000.)), cast(30_000, along(-500.))];
        t.blows = vec![Blow { t: 20_700, by: 0, to: 1, much: 30. }];
        let mut n = Numbers::default();
        measure(&t, (0, 1), &vec![true; 600], &mut n);
        assert_eq!(middle(&n, "spells at the other marksman a minute"), 1.);
        assert_eq!([middle(&n, "- share that hits"), middle(&n, "- held for, s")], [1., 2.]);
        assert!(middle(&n, "- aimed beside where the other is by") < 40.);
    }
    #[test]
    fn sees_when_somebody_turns_after_a_spell() {
        // red stands until 0.4 s after the cast, then walks
        let mut t = lane(600, |_| 0., |i| 800. + (i as f64 - 104.).clamp(0., 20.) * 30.);
        t.laners[0].casts = vec![cast(20_000, along(900.))];
        let mut n = Numbers::default();
        measure(&t, (1, 0), &vec![true; 600], &mut n);
        let at = |ms: u32| middle(&n, &format!("- {ms} ms after a spell for them began"));
        assert_eq!([at(300), at(400), at(500)], [0., 1., 0.]);
        assert!(middle(&n, "another way in any tenth of a second") < 0.02);
    }
}
