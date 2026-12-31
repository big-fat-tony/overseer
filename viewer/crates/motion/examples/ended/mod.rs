//! Shots of somebody out of sight that ended before the eyes of the others: on ground that was lit then, at somebody they saw hurt at that moment. What was
//! seen there may finish, however dark that ground is since. Worked out from the recording alone and not asked of the picture.
use ovr_player::format::*;
use ovr_player::Replay;

/// The damage is that close to the end of its shot (ms), and whom it hurt stands that close to it.
const AT_ONCE: Ms = 40;
const TOUCHES: f64 = 160.;
/// Their health is less from so long before the end of the shot until so long after it (ms).
const LOSES: [Ms; 2] = [50, 100];
/// Nothing of the end of a shot is seen longer after it than this (ms).
const LONG: Ms = 2500;
/// Looked at so long after such an end (ms).
const AFTER: [Ms; 3] = [100, 500, 900];

/// Where it ended.
fn place(p: &Projectile, end: Ms) -> [f64; 2] {
    let (from, to) = (p.from.map(f64::from), p.to.map(f64::from));
    let long = (to[0] - from[0]).hypot(to[1] - from[1]).max(1.);
    let part = (f64::from(p.speed) * f64::from(end.saturating_sub(p.t)) / 1000. / long).min(1.);
    [0, 1].map(|i| from[i] + (to[i] - from[i]) * part)
}
/// Whom it hurt as it ended by `t`, if `team` saw them hurt.
fn hurt(r: &Replay, team: Team, p: &Projectile, t: Ms) -> Option<Who> {
    let end = p.end.filter(|e| *e <= t)?;
    let at = place(p, end);
    let near = |d: &Dealt| stood(r, d.to, d.t, at);
    let named = r.dealt(p.by, f64::from(end.saturating_sub(AT_ONCE)), f64::from((end + AT_ONCE).min(t))).find(|d| r.visible_to(Some(team), d.to, d.t.into()) && near(d)).map(|d| d.to);
    // (not every damage to a champion is in the recording: then one who stood there and lost health is meant)
    named.or_else(|| (0..PLAYERS as Who).filter(|w| (*w < 5) != (p.by < 5)).find(|w| r.visible_to(Some(team), *w, end.into()) && stood(r, *w, end, at) && fell(r, *w as u8, end, t)))
}
fn stood(r: &Replay, who: Who, t: Ms, at: [f64; 2]) -> bool {
    r.place_of(who, t.into()).is_some_and(|x| (x[0] - at[0]).hypot(x[1] - at[1]) <= TOUCHES)
}
/// Did this champion lose health as the shot ended, by `t`?
fn fell(r: &Replay, h: u8, end: Ms, t: Ms) -> bool {
    let (from, to) = (end.saturating_sub(LOSES[0]), (end + LOSES[1]).min(t));
    let health = |t: Ms| r.champions(t.into()).iter().find(|c| c.player == h).map(|c| c.hp);
    let all: Vec<_> = (from.saturating_sub(1)..=to).step_by(3).chain([to]).filter_map(health).collect();
    all.windows(2).any(|w| w[1] < w[0])
}
/// Did `team` see its hit? (That the ground was lit where it ended is asked beside this.)
pub fn hit(r: &Replay, team: Team, p: &Projectile, t: Ms) -> bool {
    hurt(r, team, p, t).is_some()
}
/// Is `d`, which `by` did, the hit of a shot that ended by `t` on lit ground, at somebody `team` saw? Then the team knows of it, wherever `by` was.
pub fn known(r: &Replay, team: Team, by: u8, d: &Dealt, t: Ms, lit: &dyn Fn(f64, [f64; 2]) -> bool) -> bool {
    let its = |p: &&Projectile| p.by == by && p.end.is_some_and(|e| e <= t && e.abs_diff(d.t) <= AT_ONCE && stood(r, d.to, d.t, place(p, e)) && lit(e.into(), place(p, e)));
    r.visible_to(Some(team), d.to, d.t.into()) && r.recent_shots(f64::from(d.t + AT_ONCE), LONG).into_iter().any(|p| its(&p))
}
/// As a control: the page is lit where such a shot ended on dark ground, at that moment alone. Then it tells of that shot.
pub fn planted() -> bool {
    static PLANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PLANTED.get_or_init(|| std::env::var("ENDED").is_ok())
}
/// When and where these shots ended on dark ground, for the control.
pub fn dark(r: &Replay, team: Team, t: Ms, lit: &dyn Fn(f64, [f64; 2]) -> bool) -> Vec<(f64, [f64; 2])> {
    if !planted() {
        return vec![];
    }
    let theirs = |p: &&Projectile| p.by < PLAYERS as u8 && (p.by < 5) == (team == Team::Red) && !r.visible_to(Some(team), p.by.into(), t.into());
    let ends = r.recent_shots(t.into(), LONG).into_iter().filter(theirs).filter(|p| hit(r, team, p, t));
    ends.filter_map(|p| p.end.map(|e| (f64::from(e), place(p, e)))).filter(|(e, x)| !lit(*e, *x)).collect()
}
/// Is this one of them?
pub fn there(ends: &[(f64, [f64; 2])], t: f64, at: [f64; 2]) -> bool {
    ends.iter().any(|(e, x)| (e - t).abs() < 1. && (x[0] - at[0]).hypot(x[1] - at[1]) < TOUCHES / 4.)
}
/// Shortly after the ends of such shots whose ground is dark then or at the end, or whom they hurt is out of sight by then.
pub fn moments(r: &Replay, parts: &[Segment], lit: &dyn Fn(Team, f64, [f64; 2]) -> bool) -> Vec<Ms> {
    let mut out = vec![];
    for p in parts.iter().flat_map(|s| &s.projectiles).filter(|p| p.by < PLAYERS as u8) {
        let team = if p.by < 5 { Team::Red } else { Team::Blue };
        let sees = |w: Who, t: Ms| r.visible_to(Some(team), w, t.into());
        let Some((end, to)) = p.end.and_then(|e| Some((e, hurt(r, team, p, e + LOSES[1])?))) else { continue };
        let at = place(p, end);
        let then = AFTER.map(|a| end + a).into_iter().filter(|t| *t < r.end() && !sees(p.by.into(), *t));
        out.extend(then.filter(|t| !sees(to, *t) || !lit(team, end.into(), at) || !lit(team, f64::from(*t), at)));
    }
    out.sort_unstable();
    out.dedup();
    out
}
