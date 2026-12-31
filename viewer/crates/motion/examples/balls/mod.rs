//! Nami's E: a ball goes from who carries them with each hit, and a team may know of that only if it saw her give them, sees who carries them, and saw whom
//! the hit was on. Worked out from the recording alone and not asked of the picture. All other hits of somebody out of sight stay unknown.
use ovr_player::format::*;
use ovr_player::Replay;
use std::borrow::Cow;

/// Both what lasts on who carries them and the hits have this name.
const BALLS: &str = "namie";
/// A hit may be told this much before what it belongs to, and nothing of it is seen longer after it than this (ms).
const SAME: Ms = 40;
const LONG: Ms = 10_000;
/// Looked at so long after a hit (ms).
const AFTER: [Ms; 2] = [100, 700];

fn side(h: u8) -> Team {
    if h < 5 { Team::Blue } else { Team::Red }
}
/// Who carried balls of `by` as they hit with one, and since when.
fn carriers(r: &Replay, by: u8, d: &Dealt) -> Vec<(u8, Ms)> {
    if !d.spell.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(BALLS)) {
        return vec![];
    }
    let with = |w: u8| r.lasted(None, w, d.t + SAME, 2 * SAME).into_iter().filter(move |x| x.0.by == Some(by.into()) && x.0.name.eq_ignore_ascii_case(BALLS)).map(move |x| (w, x.0.since));
    (0..PLAYERS as u8).filter(|w| side(*w) == side(by) && Who::from(*w) != d.to).flat_map(with).collect()
}
/// As a control: no team knows of any of them. Then the balls have to differ.
pub fn control() -> bool {
    static CONTROL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CONTROL.get_or_init(|| std::env::var("BALLS").is_ok())
}
/// Does `team` know of this hit at `t`: it saw her as it hurt, or by the balls?
pub fn known(r: &Replay, team: Team, by: u8, d: &Dealt, t: Ms) -> bool {
    let sees = |w: Who, t: Ms| r.visible_to(Some(team), w, t.into());
    !control() && sees(d.to, d.t) && (sees(by.into(), d.t) || carriers(r, by, d).iter().any(|(w, since)| sees(by.into(), *since) && sees((*w).into(), t)))
}
/// Shortly after each hit that one of the teams does not see all of.
pub fn moments(r: &Replay, parts: &[Segment]) -> Vec<Ms> {
    let mut out = vec![];
    for (by, d) in parts.iter().flat_map(|s| (0u8..).zip(&s.champions)).flat_map(|(h, c)| c.dealt.iter().map(move |d| (h, d))) {
        let dark = |team: Team| [d.to, by.into()].iter().any(|w| !r.visible_to(Some(team), *w, d.t.into()));
        if !carriers(r, by, d).is_empty() && (dark(Team::Blue) || dark(Team::Red)) {
            out.extend(AFTER.map(|a| d.t + a));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}
/// The hits that `team` does not know of never were, of its own Nami's too. Gives how many there are.
pub fn unknown(r: &Replay, team: Team, t: Ms, parts: &mut [Cow<Segment>]) -> usize {
    let mut n = 0;
    for s in parts.iter_mut().filter(|s| s.t0 <= t && t < s.t0 + SEGMENT_MS + LONG) {
        for h in 0..PLAYERS {
            let gone = |d: &Dealt| d.t <= t && t < d.t + LONG && !carriers(r, h as u8, d).is_empty() && !known(r, team, h as u8, d, t);
            let some = s.champions.get(h).map_or(0, |c| c.dealt.iter().filter(|d| gone(d)).count());
            if some > 0 {
                s.to_mut().champions[h].dealt.retain(|d| !gone(d));
                n += some;
            }
        }
    }
    n
}
