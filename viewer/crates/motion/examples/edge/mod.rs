//! Attacks at the edge of sight: whoever shot out of the dark and stands in the light by now. Where they stood as they shot the team does not know, and the
//! shot may not begin there either.
use ovr_player::format::*;
use ovr_player::Replay;
use std::borrow::Cow;

/// An attack is in the picture that long after it left at most (ms).
const LONG: Ms = 2500;
/// Its shot ends that long before it is gone from the picture (ms).
const STAYS: Ms = 60;
/// A sweeper puts out the wards within 600 units: with some room.
const SWEEPS: f64 = 700.;

/// Where somebody stands instead.
fn moved(x: f64) -> f64 {
    if x > 7400. { x - 1500. } else { x + 1500. }
}
fn other(h: usize) -> Team {
    if h < 5 { Team::Red } else { Team::Blue }
}
/// Halfway and at the end of each shot of an attack whose champion is in sight at one of the moments between its start and its end and not at another, or
/// who shoots at somebody in sight from out of it.
pub fn moments(r: &Replay, parts: &[Segment]) -> Vec<Ms> {
    let mut out = vec![];
    for (h, a) in parts.iter().flat_map(|s| s.champions.iter().enumerate()).flat_map(|(h, c)| c.attacks.iter().map(move |a| (h, a))) {
        let (Some(from), Some(to), Some(at)) = (a.fired, a.hit, a.target) else { continue };
        if to <= from {
            continue;
        }
        let sees = |w: Who, t: Ms| r.visible_to(Some(other(h)), w, t.into());
        let times = [from, from + (to - from) / 2, to + STAYS];
        let known = times.map(|t| sees(h as Who, t));
        if known.contains(&false) && (known.contains(&true) || sees(at, from)) {
            out.extend(&times[1..]);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}
/// Shortly after somebody comes into sight who pressed a spell out of it, as long as what it shows may still be there.
pub fn presses(r: &Replay, parts: &[Segment]) -> Vec<Ms> {
    let mut out = vec![];
    for c in parts.iter().flat_map(|s| &s.casts).filter(|c| usize::from(c.by) < PLAYERS) {
        let sees = |t: Ms| r.visible_to(Some(other(c.by.into())), c.by.into(), t.into());
        if sees(c.t) {
            continue;
        }
        let first = (c.t..c.t + LONG).step_by(20).find(|t| sees(*t));
        out.extend(first.into_iter().flat_map(|t| [40, 200, 600].map(|a| t + a)).filter(|t| *t < c.t + LONG));
    }
    out.sort_unstable();
    out.dedup();
    out
}
/// The looks without the hits on minions and monsters: whose hit it is goes by the way of the shot, and from elsewhere it would not have hit them.
/// Nor what attacks look like, and their hits: "attacks from the dark" asks for those.
pub fn without_hits(looks: &str, team: Team) -> String {
    let on_unit = |l: &str| l.split_once("worn: Some(").and_then(|x| x.1.split(')').next()?.parse::<Who>().ok()).is_some_and(|w| w >= PLAYERS as Who);
    let on_mine = |l: &str| (0..PLAYERS).any(|h| other(h) != team && l.contains(&format!("worn: Some({h})")));
    let attack = |l: &str| l.contains("of: None") && (l.contains("flies: true") || on_mine(l));
    looks.lines().filter(|l| (l.contains("flies: true") || !on_unit(l)) && !attack(l)).collect::<Vec<_>>().join("\n")
}
/// Without the looks of what flies at one of `at`, and of what lies on ground they see (`lit`) where in the `other` world nothing of it lies: from elsewhere
/// it is thrown elsewhere, and they see where. (So with what is drawn on lit ground only, `lit: 1.0`.)
pub fn without_those_at(looks: &str, other: &str, at: &[[f32; 2]], lit: &dyn Fn([f64; 2]) -> bool) -> String {
    let place = |l: &str| {
        let mut x = l.split_once(" at: [")?.1.split(']').next()?.split(", ").map(|x| x.parse::<f32>().ok());
        Some([x.next()??, x.nth(1)??])
    };
    let there = |l: &str| place(l).is_some_and(|p| at.iter().any(|a| (a[0] - p[0]).hypot(a[1] - p[1]) < 1.));
    let which = |l: &str| l.split_once(", seed").map(|x| x.0.to_string());
    let lies = |l: &str| {
        let at = place(l).filter(|_| l.contains("flies: false") && l.contains("worn: None"));
        at.is_some_and(|p| (l.contains(" lit: 1.0,") || lit(p.map(f64::from))) && !other.lines().any(|o| which(o) == which(l) && place(o).is_some_and(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 1.)))
    };
    looks.lines().filter(|l| !(l.contains("flies: true") && there(l) || lies(l))).collect::<Vec<_>>().join("\n")
}
/// Those in sight now whom `team` did not see as they shot, or as they pressed a spell (`casts`), stood elsewhere while they were not seen. Gives how many
/// there are. Not of those for whom `lit` holds: what they laid down lies in the light, and from elsewhere it would lie elsewhere.
pub fn stood(r: &Replay, team: Team, t: Ms, casts: bool, lit: &dyn Fn(u8) -> bool, parts: &mut [Cow<Segment>]) -> usize {
    let mut n = 0;
    for h in (0..PLAYERS).filter(|h| other(*h) == team) {
        let sees = |t: Ms| r.visible_to(Some(team), h as Who, t.into());
        let dark = |a: &Attack| a.fired.is_some_and(|f| f <= t && t < f + LONG && !sees(f)) && a.hit.is_some_and(|x| t < x + 200);
        let shot = |s: &Segment| s.champions.get(h).is_some_and(|c| c.attacks.iter().any(dark));
        let pressed = |s: &Segment| s.casts.iter().any(|c| usize::from(c.by) == h && c.t <= t && t < c.t + LONG && !sees(c.t));
        // (a shot that the replay has goes with its cast by where it was thrown: from elsewhere it would be there twice. "shots in the dark" asks for those)
        let has = |s: &Segment| s.projectiles.iter().any(|p| usize::from(p.by) == h && p.t <= t && t < p.t + LONG);
        // (nor of who leapt before their eyes and landed out of sight: the leap has its place)
        let leapt = |s: &Segment| s.champions.get(h).is_some_and(|c| c.dashes.iter().any(|d| d.0 <= t && t < d.0 + LONG && sees(d.0) && !(d.0..d.1.min(t)).step_by(20).all(sees)));
        if casts && parts.iter().any(|s| has(s) || leapt(s)) {
            continue;
        }
        if !sees(t) || casts && lit(h as u8) || !parts.iter().any(|s| if casts { pressed(s) } else { shot(s) }) {
            continue;
        }
        // (a place is told between two of them, too: also the one of now)
        let unseen = |at: Ms| at + if casts { PLACE_MS } else { 0 } < t && at + LONG > t && ![at.saturating_sub(PLACE_MS), at, at + PLACE_MS].into_iter().any(sees);
        // (who sweeps stays where they are if a ward of the team is near them or near where they would be: it sees its own wards go out)
        let sweeps = r.lasted(None, h as u8, t, LONG);
        let sweeps = |at: Ms| sweeps.iter().any(|l| l.0.name == SWEEPER && l.0.since <= at && l.1.is_none_or(|e| at < e));
        let puts_out = |at: Ms| {
            let Some(p) = r.place_of(h as Who, at.into()) else { return false };
            let wards = r.units(at.into()).filter(|u| u.unit.team == team && matches!(u.unit.kind, UnitKind::WardTrinket | UnitKind::WardStealth)).map(|u| u.at);
            wards.into_iter().any(|w| [p, p.map(moved)].iter().any(|p| (p[0] - w[0]).hypot(p[1] - w[1]) <= SWEEPS))
        };
        if (t.saturating_sub(LONG) / PLACE_MS..=t / PLACE_MS).map(|i| i * PLACE_MS).any(|at| unseen(at) && sweeps(at) && puts_out(at)) {
            continue;
        }
        n += 1;
        for s in parts.iter_mut().filter(|s| s.t0 <= t && t < s.t0 + SEGMENT_MS + LONG) {
            let t0 = s.t0;
            let c = &mut s.to_mut().champions[h];
            let mut rows = c.places.rows();
            for (i, p) in rows.iter_mut().enumerate() {
                let at = t0 + i as Ms * PLACE_MS;
                if unseen(at) {
                    *p = p.map(|x| moved(x.into()) as i16);
                }
            }
            c.places = Places::new(&rows);
        }
    }
    n
}
