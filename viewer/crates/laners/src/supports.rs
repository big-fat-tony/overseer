//! How supports play beside their marksman: where they stand, what they do with their key spell, what the others do after it; and how two stand around the
//! one they fight, in trades that were won and that were lost.
use crate::numbers::Numbers;
use crate::place::{room, beside};
use crate::trace::{At, LOOK, On, Trace, far};

/// Who goes first, with the spell that catches; and who stays behind, with the spell that stops somebody and the one that helps the marksman.
const ENGAGE: [(&str, u8); 9] = [("Leona", 2), ("Nautilus", 0), ("Thresh", 0), ("Blitzcrank", 0), ("Alistar", 1), ("Rell", 1), ("Rakan", 1), ("Pyke", 0), ("Braum", 0)];
const ENCHANT: [(&str, u8, u8); 9] =
    [("Lulu", 0, 2), ("Nami", 0, 2), ("Milio", 0, 2), ("Soraka", 0, 1), ("Janna", 0, 2), ("Sona", 0, 1), ("Karma", 0, 2), ("Seraphine", 2, 1), ("Renata", 0, 2)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Engage(u8),
    Enchant(u8, u8),
    Other,
}
pub fn kind(champion: &str) -> Kind {
    let is = |n: &str| n.eq_ignore_ascii_case(champion);
    if let Some(e) = ENGAGE.iter().find(|e| is(e.0)) {
        return Kind::Engage(e.1);
    }
    ENCHANT.iter().find(|e| is(e.0)).map_or(Kind::Other, |e| Kind::Enchant(e.1, e.2))
}
/// Between two blows of one trade lies no more than this; after a spell one sees for so long what comes of it; in ms.
const APART: u32 = 3000;
const AFTER: u32 = 4000;
/// A spell that hurts somebody so soon hit them.
const HITS: u32 = 1300;
/// As wide as a hook and a minion, each from its middle.
const BLOCKS: f64 = 70. + 48.;

/// The support, and with and against whom.
#[derive(Clone, Copy)]
struct Four {
    me: usize,
    mine: usize,
    foe: usize,
    their: usize,
}
fn four(t: &Trace, me: usize) -> Option<Four> {
    let red = t.laners[me].red;
    let of = |r: bool, marksman: bool| t.laners.iter().position(|l| l.red == r && l.marksman == marksman);
    Some(Four { me, mine: of(red, true)?, foe: of(!red, true)?, their: of(!red, false)? })
}
/// Everything about one support.
pub fn measure(t: &Trace, me: usize) -> Option<Numbers> {
    let w = four(t, me)?;
    let all = [w.me, w.mine, w.foe, w.their];
    let fits: Vec<bool> = (0..t.looks()).map(|i| !t.guests[i] && all.iter().all(|l| t.laners[*l].stands[i].here) && t.meet((w.mine, w.foe), i) && dist(t, w.me, w.mine, i) < 2000.).collect();
    let mut n = Numbers::default();
    n.value("minutes of four in the lane", minutes(&fits, |_| true));
    stands(t, w, &fits, &mut n);
    match kind(&t.laners[me].champion) {
        Kind::Engage(key) => catches(t, w, key, &fits, &mut n),
        Kind::Enchant(key, helps) => {
            catches(t, w, key, &fits, &mut n);
            help(t, w, helps, &fits, &mut n);
        }
        Kind::Other => {}
    }
    trades(t, w, &fits, &mut n);
    Some(n)
}
fn at(t: &Trace, who: usize, i: usize) -> At {
    t.laners[who].stands[i].at
}
fn dist(t: &Trace, a: usize, b: usize, i: usize) -> f64 {
    far(at(t, a, i), at(t, b, i))
}
fn minutes(fits: &[bool], f: impl Fn(usize) -> bool) -> f64 {
    (0..fits.len()).step_by(5).filter(|i| fits[*i] && f(*i)).count() as f64 * 5. * f64::from(LOOK) / 60_000.
}
fn share(b: bool) -> f64 {
    f64::from(u8::from(b))
}
fn stands(t: &Trace, w: Four, fits: &[bool], n: &mut Numbers) {
    let red = t.laners[w.me].red;
    for i in (0..fits.len()).step_by(5).filter(|i| fits[*i]) {
        let s = |l: usize| Trace::ahead(red, at(t, l, i));
        n.value("before their marksman by", s(w.me) - s(w.mine));
        n.value("from their marksman by", dist(t, w.me, w.mine, i));
        n.value("from the other marksman by", dist(t, w.me, w.foe, i));
        n.value("from the other support by", dist(t, w.me, w.their, i));
        n.value("their marksman outside the other marksman's range by", room(t, (w.mine, w.foe), i));
        n.value("their marksman from the other support by", dist(t, w.mine, w.their, i));
        n.value("the angle between the two, from the other marksman, degrees", angle(t, w, w.foe, i));
    }
}
/// At `on`, between the support and the marksman.
fn angle(t: &Trace, w: Four, on: usize, i: usize) -> f64 {
    let (c, a, b) = (at(t, on, i), at(t, w.me, i), at(t, w.mine, i));
    let turn = |p: At| (p[0] - c[0]).atan2(p[1] - c[1]);
    let d = (turn(a) - turn(b)).abs().to_degrees();
    d.min(360. - d)
}
/// How far somebody is beside the way from `a` to `b`, if not past its ends.
fn beside_way(a: At, b: At, p: At) -> Option<f64> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]).max(1.);
    let k = ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l;
    (0. ..l).contains(&k).then(|| ((p[0] - a[0]) * d[1] - (p[1] - a[1]) * d[0]).abs() / l)
}
/// A minion of the other side stands on the way.
fn covered(t: &Trace, red: bool, (a, b): (At, At), i: usize) -> bool {
    t.there(!red, i).any(|(_, p)| beside_way(a, b, p).is_some_and(|d| d < BLOCKS))
}
/// The key spell: when, at whom, and what comes of it.
fn catches(t: &Trace, w: Four, slot: u8, fits: &[bool], n: &mut Numbers) {
    let me = &t.laners[w.me];
    let mut all = 0.;
    for c in me.casts.iter().filter(|c| c.slot == slot) {
        let Some(i) = t.look(c.t).filter(|i| fits[*i]) else { continue };
        all += 1.;
        let hit = t.blows.iter().filter(|b| b.by == w.me && [w.foe, w.their].contains(&b.to) && b.t >= c.t && b.t < c.t + HITS).map(|b| b.to).next();
        let hit = hit.filter(|h| !me.attacks.iter().any(|x| x.on == On::Laner(*h) && x.t + 700 > c.t && x.t < c.t + HITS));
        let from = at(t, w.me, i);
        let on = hit.unwrap_or_else(|| {
            let off = |l: usize| c.aim.and_then(|p| beside_way(from, [from[0] + (p[0] - from[0]) * 3., from[1] + (p[1] - from[1]) * 3.], at(t, l, i))).unwrap_or(f64::MAX);
            if off(w.foe) <= off(w.their) { w.foe } else { w.their }
        });
        n.rate("key spell: share that hits", share(hit.is_some()), 1.);
        n.rate("key spell: share for the marksman", share(on == w.foe), 1.);
        n.value("key spell: from a distance of", dist(t, w.me, on, i));
        n.rate("key spell: share with a minion on the way", share(covered(t, me.red, (from, at(t, on, i)), i)), 1.);
        n.value("key spell: minions beside whom it is for", beside(t, on, i) as f64);
        n.value("key spell: their marksman is from them by", dist(t, w.mine, on, i));
        if let Some(r) = c.ready.filter(|r| *r >= t.from && *r <= c.t) {
            n.value("key spell: held for, s", f64::from(c.t - r) / 1000.);
        }
        let farms = t.laners[on].attacks.iter().any(|x| matches!(x.on, On::Minion(_)) && x.t < c.t && x.t + 800 > c.t);
        n.rate("key spell: share while they attack a minion", share(farms), 1.);
        let how = if hit.is_some() { "after a hit" } else { "after a miss" };
        let j = i + 20;
        if j < fits.len() && at(t, w.me, j) != [0.; 2] {
            let nearer = |a: usize| far(at(t, a, i), at(t, on, i)) - dist(t, a, on, j);
            n.value(&format!("{how}: they come nearer in 2 s by"), nearer(w.me));
            n.value(&format!("{how}: their marksman comes nearer in 2 s by"), nearer(w.mine));
        }
        let blows = |by: usize, to: &[usize]| t.blows.iter().filter(|b| b.by == by && to.contains(&b.to) && b.t > c.t && b.t < c.t + AFTER).count();
        let (ours, theirs) = ([w.me, w.mine], [w.foe, w.their]);
        n.rate(&format!("{how}: share where their marksman joins in 4 s"), share(blows(w.mine, &theirs) > 0), 1.);
        n.value(&format!("{how}: blows of their marksman in 4 s"), blows(w.mine, &theirs) as f64);
        n.value(&format!("{how}: blows of the others in 4 s"), (blows(w.foe, &ours) + blows(w.their, &ours)) as f64);
    }
    n.rate("key spell: times a minute", all, minutes(fits, |_| true));
    if let Some(long) = reach(&me.champion) {
        // (what the other marksman does about it)
        let within = |i: usize| dist(t, w.me, w.foe, i) < long;
        let free = |i: usize| !covered(t, me.red, (at(t, w.me, i), at(t, w.foe, i)), i);
        let (mut a, mut b, mut c) = (0., 0., 0.);
        for i in (0..fits.len()).step_by(5).filter(|i| fits[*i]) {
            a += 1.;
            b += share(within(i));
            c += share(within(i) && free(i));
        }
        n.rate("share of the time that the other marksman is in its range", b, a);
        n.rate("- and no minion on the way", c, a);
    }
}
/// How far that spell reaches, from middle to middle (wiki).
fn reach(champion: &str) -> Option<f64> {
    let known = [("Leona", 875.), ("Nautilus", 1122.), ("Thresh", 1100.), ("Blitzcrank", 1079.), ("Braum", 1000.), ("Nami", 875.), ("Lulu", 925.), ("Milio", 1200.)];
    known.iter().find(|k| k.0.eq_ignore_ascii_case(champion)).map(|k| k.1)
}
/// The spell that helps: how often, and when.
fn help(t: &Trace, w: Four, slot: u8, fits: &[bool], n: &mut Numbers) {
    let mut all = 0.;
    for c in t.laners[w.me].casts.iter().filter(|c| c.slot == slot) {
        let Some(i) = t.look(c.t).filter(|i| fits[*i]) else { continue };
        all += 1.;
        let near = |by: &[usize], to: &[usize], from: u32, until: u32| t.blows.iter().any(|b| by.contains(&b.by) && to.contains(&b.to) && b.t >= from && b.t < until);
        let (ours, theirs) = ([w.me, w.mine], [w.foe, w.their]);
        n.rate("helping spell: share within 1.5 s after a blow on one of them", share(near(&theirs, &ours, c.t.saturating_sub(1500), c.t)), 1.);
        n.rate("helping spell: share within 1.5 s after their marksman hit somebody", share(near(&[w.mine], &theirs, c.t.saturating_sub(1500), c.t)), 1.);
        n.rate("helping spell: share with a blow on one of them in the next 2 s", share(near(&theirs, &ours, c.t, c.t + 2000)), 1.);
        n.value("helping spell: from their marksman by", dist(t, w.me, w.mine, i));
        n.value("helping spell: their marksman's health, %", 100. * t.laners[w.mine].stands[i].share());
    }
    n.rate("helping spell: times a minute", all, minutes(fits, |_| true));
}
/// Trades of two against two: how the two stood around the one who got the most, and how it went.
fn trades(t: &Trace, w: Four, fits: &[bool], n: &mut Numbers) {
    let (ours, theirs) = ([w.me, w.mine], [w.foe, w.their]);
    let mut v: Vec<_> = t.blows.iter().filter(|b| ours.contains(&b.by) && theirs.contains(&b.to) || theirs.contains(&b.by) && ours.contains(&b.to)).filter(|b| t.look(b.t).is_some_and(|i| fits[i])).collect();
    v.sort_by_key(|b| b.t);
    for x in v.chunk_by(|a, b| b.t < a.t + APART) {
        let part = |by: &[usize], to: &[usize]| {
            x.iter().filter(|b| by.contains(&b.by) && to.contains(&b.to)).map(|b| 100. * b.much / t.look(b.t).map_or(1., |i| t.laners[b.to].stands[i].full.max(1.))).sum::<f64>()
        };
        let (did, got) = (part(&ours, &theirs), part(&theirs, &ours));
        // (a single poke is no trade)
        if did + got < 15. || did == 0. {
            continue;
        }
        let on = if part(&ours, &[w.foe]) >= part(&ours, &[w.their]) { w.foe } else { w.their };
        let Some(i) = x.iter().find(|b| b.to == on).and_then(|b| t.look(b.t)) else { continue };
        let how = if did - got > 5. { "won" } else if got - did > 5. { "lost" } else { "even" };
        let both = [w.me, w.mine].iter().all(|b| part(&[*b], &[on]) > 0.);
        let turn = angle(t, w, on, i);
        n.rate("trades: share won", share(how == "won"), 1.);
        n.rate(if both { "trades: share won, both on one" } else { "trades: share won, not both on one" }, share(how == "won"), 1.);
        if both {
            let wide = match turn { x if x < 20. => "below 20", x if x < 45. => "20 to 45", x if x < 90. => "45 to 90", _ => "over 90" };
            n.rate(&format!("trades: both on one, an angle {wide}: share won"), share(how == "won"), 1.);
            n.value(&format!("trades: both on one, an angle {wide}: % of health ahead"), did - got);
            let apart = match dist(t, w.me, w.mine, i) { x if x < 250. => "below 250", x if x < 500. => "250 to 500", x if x < 800. => "500 to 800", _ => "over 800" };
            n.rate(&format!("trades: both on one, {apart} apart: share won"), share(how == "won"), 1.);
            n.value(&format!("trades {how}: angle between the two, degrees"), turn);
            n.value(&format!("trades {how}: apart by"), dist(t, w.me, w.mine, i));
            n.value(&format!("trades {how}: the marksman from the one they fight by"), dist(t, w.mine, on, i));
            n.value(&format!("trades {how}: the support from them by"), dist(t, w.me, on, i));
        }
        let first = x[0].by;
        let who = if first == w.me { "the support" } else if first == w.mine { "the marksman" } else { "the others" };
        n.rate(&format!("trades: begun by {who}: share won"), share(how == "won"), 1.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::tests::{lane, middle, minion};
    use crate::trace::{Blow, Cast, Laner, Stand};
    use ovr_train::fight::along;

    /// A lane of four: a support of blue's beside its marksman there, one of red's behind theirs.
    fn two(champion: &str, s: f64, side: f64) -> Trace {
        let mut t = lane(200, |_| 0., |_| 600.);
        let one = |champion: &str, red, at: At| Laner {
            champion: champion.into(),
            red,
            marksman: false,
            range: 125.,
            stands: vec![Stand { at, hp: 100., full: 100., level: 1, here: true }; 200],
            attacks: vec![],
            casts: vec![],
        };
        let (p, q) = (along(s), along(s + 1.));
        t.laners.insert(1, one(champion, false, [p[0] + (q[1] - p[1]) * side, p[1] - (q[0] - p[0]) * side]));
        t.laners.push(one("Nami", true, along(900.)));
        t
    }
    #[test]
    fn a_hook_that_hits_is_followed() {
        let mut t = two("Nautilus", 100., 0.);
        t.laners[1].casts = vec![Cast { t: 12_000, slot: 0, aim: Some(along(600.)), ready: Some(11_000) }];
        t.blows = vec![Blow { t: 12_500, by: 1, to: 2, much: 10. }, Blow { t: 13_000, by: 0, to: 2, much: 10. }];
        minion(&mut t, true, 300., 100., None);
        let n = measure(&t, 1).unwrap();
        for (name, is) in [("key spell: share that hits", 1.), ("key spell: share with a minion on the way", 1.), ("after a hit: share where their marksman joins in 4 s", 1.), ("key spell: share for the marksman", 1.), ("key spell: held for, s", 1.)] {
            assert_eq!(middle(&n, name), is, "{name}");
        }
        assert!((middle(&n, "before their marksman by") - 100.).abs() < 2.);
    }
    #[test]
    fn two_that_stand_apart_have_an_angle() {
        for (side, deg) in [(0., 0.), (600., 45.)] {
            let t = two("Leona", 0., side);
            let w = four(&t, 1).unwrap();
            assert!((angle(&t, w, 2, 0) - deg).abs() < 3.);
        }
    }
    #[test]
    fn a_trade_is_won_by_who_took_more() {
        let mut t = two("Leona", 0., 800.);
        t.blows = vec![Blow { t: 12_000, by: 1, to: 2, much: 12. }, Blow { t: 12_500, by: 0, to: 2, much: 12. }, Blow { t: 13_000, by: 2, to: 0, much: 8. }];
        let n = measure(&t, 1).unwrap();
        assert_eq!(middle(&n, "trades: both on one, an angle 45 to 90: share won").max(0.) + 0., 1.);
        let n = measure(&t, 3).unwrap();
        assert_eq!(middle(&n, "trades: share won"), 0.);
    }
}
