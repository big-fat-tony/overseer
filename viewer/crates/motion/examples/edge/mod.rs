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
/// Those in sight now whom `team` did not see as they shot stood elsewhere while they were not seen. Gives how many there are.
pub fn stood(r: &Replay, team: Team, t: Ms, parts: &mut [Cow<Segment>]) -> usize {
    let mut n = 0;
    for h in (0..PLAYERS).filter(|h| other(*h) == team) {
        let sees = |t: Ms| r.visible_to(Some(team), h as Who, t.into());
        let dark = |a: &Attack| a.fired.is_some_and(|f| f <= t && t < f + LONG && !sees(f)) && a.hit.is_some_and(|x| t < x + 200);
        if !sees(t) || !parts.iter().any(|s| s.champions.get(h).is_some_and(|c| c.attacks.iter().any(dark))) {
            continue;
        }
        // (a place is told between two of them, too)
        let unseen = |at: Ms| at < t && at + LONG > t && ![at.saturating_sub(PLACE_MS), at, at + PLACE_MS].into_iter().any(sees);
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
