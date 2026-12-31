//! What the followed team knows of whoever is not on its side: nothing that is drawn may point to one it does not see.
use crate::Options;
use ovr_player::format::{Ms, Team, Who, PLAYERS};
use ovr_player::Replay;

/// The last moment up to `t` at which the followed team saw `who`; None: not in this part of the game. Buildings never hide.
pub fn last_seen(r: &Replay, o: &Options, who: Who, t: f64) -> Option<f64> {
    let Some(view) = o.view else { return Some(t) };
    let ms = t.max(0.) as Ms;
    // (at the end of a span they are out of sight, and may have blinked away just then: the moment before is the last)
    let last = |spans: &[(Ms, Ms)]| spans.iter().filter(|s| s.0 <= ms).map(|s| if ms < s.1 { t } else { s.1 as f64 - 1. }).reduce(f64::max);
    if who >= PLAYERS as Who {
        return match r.unit_body(who, t) {
            Some(b) if b.u.team != view => last(&b.u.seen[usize::from(view == Team::Red)]),
            _ => Some(t),
        };
    }
    let side = if who < 5 { Team::Blue } else { Team::Red };
    let dead = || r.tables().and_then(|x| x.players.get(who as usize)).is_some_and(|p| p.dead.iter().any(|d| d.0 <= ms && d.1.is_none_or(|b| ms < b)));
    if side == view || dead() {
        return Some(t);
    }
    let b = r.champion_body(who as u8, t)?;
    last(&b.c.seen)
}
pub fn seen(r: &Replay, o: &Options, who: Who, t: f64) -> bool {
    last_seen(r, o, who, t) == Some(t)
}
/// `t`, or the last moment a unit lived: from then on it lies where it fell.
pub fn alive(r: &Replay, who: Who, t: f64) -> f64 {
    r.unit_body(who, t).and_then(|b| b.u.gone).map_or(t, |g| t.min(g as f64 - 1.))
}
/// Where `who` is as far as the followed team knows.
pub fn known_place(r: &Replay, o: &Options, who: Who, t: f64) -> Option<[f64; 2]> {
    r.place_of(who, last_seen(r, o, who, t)?)
}
