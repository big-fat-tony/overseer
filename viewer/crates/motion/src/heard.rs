//! Which sounds begin at what moment, and from where: the attacks of champions and what they cast, from the windup to whom it hits; their deaths and their
//! way home; the turrets. Of the other team only what the followed one sees at that moment, as `visible_to` has it: a sound out of the dark would tell of
//! somebody.
use crate::effects::attack;
use ovr_league::sounds::Kind;
use ovr_player::format::*;
use ovr_player::more::team_of;
use ovr_player::Replay;
use ovr_scene::{Timing, Timings};

/// The summoner spell that has a sound.
pub const FLASH: &str = "summonerflash";
/// What is no spell: somebody dies, sets out for home and is there, and a turret falls.
pub const DEATH: &str = "death";
pub const RECALL: &str = "recall";
pub const HOME: &str = "home";
pub const FALLS_DOWN: &str = "turret-falls";
/// A turret of blue and of red.
pub const TURRETS: [&str; 2] = ["turret-blue", "turret-red"];

/// One sound that begins.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub t: f64,
    /// A champion or a building.
    pub by: Who,
    /// Whom it hits, if it is a hit; of the others nothing is said.
    pub on: Option<Who>,
    pub kind: Kind,
    /// Lower case: "jinxbasicattack2", "jinxw", "summonerflash", or one of the names above.
    pub spell: String,
    /// Where it comes from.
    pub at: [f64; 2],
    /// It ends then, however long it is.
    pub until: Option<f64>,
}
/// What begins after `since`, until `t`; for a moment of playing, not for a jump: at most three seconds. `view`: with the eyes of this team; None: everybody's.
pub fn heard(r: &Replay, timings: &Timings, view: Option<Team>, since: f64, t: f64) -> Vec<Heard> {
    let mut out = vec![];
    let Some(meta) = r.meta().filter(|_| t > since) else { return out };
    let new = |x: Ms| f64::from(x) > since && f64::from(x) <= t;
    let sees = |h: u8, x: Ms| in_sight(r, view, h, x);
    let of = |h: u8| timings.of(&meta.players.get(usize::from(h))?.champion.to_lowercase());
    for (h, p) in (0u8..).zip(&meta.players) {
        let Some(b) = r.champion_body(h, t) else { continue };
        let recent = b.c.attacks.iter().filter(|a| [Some(a.t), a.fired, a.hit].into_iter().flatten().any(new));
        for a in recent {
            let Some(spell) = attack(timings, &p.champion.to_lowercase(), a.slot, a.spell) else { continue };
            let mut put = |kind, x: Option<Ms>, on: Option<Who>| {
                // (a blow is heard where it lands, but never without the one who strikes)
                if let Some(x) = x.filter(|x| new(*x) && sees(h, *x) && on.is_none_or(|w| hit_is_seen(r, view, w, *x))) {
                    let at = r.place_of(on.unwrap_or(h.into()), x.into());
                    out.extend(at.map(|at| Heard { on, ..one(h, x, kind, &spell, at) }));
                }
            };
            put(Kind::Cast, Some(a.t), None);
            put(Kind::Flight, a.fired, None);
            put(Kind::Hit, a.hit, a.target);
        }
        hits(r, view, (h, of(h)), &new, t, &mut out);
        for (from, to, done, teleport) in b.c.recall.iter().copied() {
            if !teleport && new(from) && sees(h, from) {
                let end = if view.is_none_or(|v| v == team_of(h)) { to } else { until_unseen(r, h, from, to) };
                // (a fast one takes half as long and sounds different. In a replay that does not say which it was, one that ends early, or goes on out of sight,
                // does not tell.)
                let old = || end - from > if done && end == to { SHORT_WAY + SHORT_WAY / 2 } else { SHORT_WAY + 500 };
                let usual = r.way_home(h, from).map_or_else(old, |w| w > SHORT_WAY);
                let at = r.place_of(h.into(), from.into()).filter(|_| usual);
                out.extend(at.map(|at| Heard { until: Some(end.into()), ..one(h, from, Kind::Cast, RECALL, at) }));
            }
            // (nobody of the other team sees them there)
            if !teleport && done && new(to) && view.is_none_or(|v| v == team_of(h)) {
                out.extend(r.place_of(h.into(), to.into()).map(|at| one(h, to, Kind::Cast, HOME, at)));
            }
        }
        let dead = r.tables().and_then(|x| x.players.get(usize::from(h))).map_or(&[][..], |x| &x.dead);
        for d in dead.iter().map(|d| d.0).filter(|d| new(*d) && (sees(h, *d) || r.fell_seen(h, *d))) {
            out.extend(r.place_of(h.into(), d.into()).map(|at| one(h, d, Kind::Cast, DEATH, at)));
        }
    }
    // (a part of a spell has its own sound, by its own name; if it is a blow it is among the attacks)
    let casts = || r.casts(t, LONGEST).chain(r.cast_parts(t, LONGEST).filter(|c| !c.spell.to_lowercase().contains("attack"))).filter(|c| sees(c.by, c.t));
    let put = |c: &Cast, x: Ms, kind| r.place_of(c.by.into(), x.into()).map(|at| one(c.by, x, kind, &c.spell.to_lowercase(), at));
    out.extend(casts().filter(|c| new(c.t)).filter_map(|c| put(c, c.t, Kind::Cast)));
    let root = |h: u8, n: &str| root(of(h), n);
    for c in casts().filter(|c| !c.stopped) {
        let go = c.t + Ms::from(c.windup);
        // (something flies for it: then that is what sounds)
        let flies =
            || r.shots_since(c.t.into(), f64::from(go + FLIES)).any(|p| p.by == c.by && sees(p.by, p.t) && root(p.by, &p.spell) == root(c.by, &c.spell));
        if new(go) && c.until.is_none_or(|u| u >= go) && sees(c.by, go) && !flies() {
            out.extend(put(c, go, Kind::Release));
        }
    }
    let blow = |p: &Projectile| of(p.by).is_some_and(|t| t.attacks.iter().chain(&t.crits).any(|s| s.spell.eq_ignore_ascii_case(&p.spell)));
    let shots: Vec<&Projectile> = r.shots_since(since - f64::from(FAN), t).filter(|p| !blow(p) && leaves_in_sight(r, view, p)).collect();
    for (i, p) in shots.iter().enumerate().filter(|(_, p)| new(p.t)) {
        // (a fan is one sound)
        if !shots[..i].iter().any(|q| q.by == p.by && q.spell == p.spell && q.t <= p.t && q.t + FAN > p.t) {
            out.push(one(p.by, p.t, Kind::Flight, &p.spell.to_lowercase(), p.from.map(f64::from)));
        }
    }
    turrets(r, timings, view, &new, &mut out);
    out
}
/// Somebody was hit by a shot that once hit them too, a little earlier or later.
pub struct HitAgain {
    pub by: u8,
    /// When it hit them then.
    pub then: f64,
    pub at: [f64; 2],
}
/// The same where somebody else walks as `me` (`ovr_player::StepIn`), with the eyes of their team. `game`: as it was. `walks`: they go another way by now, so
/// nothing of then lands on them, only what is in `hit`, at `t`.
pub fn heard_instead(game: &Replay, film: &Replay, timings: &Timings, me: u8, (since, t): (f64, f64), walks: bool, hit: Option<HitAgain>) -> Vec<Heard> {
    let (view, on) = (Some(team_of(me)), Some(Who::from(me)));
    let mut all = heard(film, timings, view, since, t);
    if !walks {
        return all;
    }
    all.retain(|h| h.on != on);
    if let Some(x) = hit {
        let from = all.len();
        for h in heard(game, timings, view, x.then - HIT_WITH, x.then + HIT_WITH) {
            if h.on == on && h.by == Who::from(x.by) && !h.spell.contains("attack") && !all[from..].iter().any(|b| b.kind == h.kind) {
                all.push(Heard { t, at: x.at, ..h });
            }
        }
    }
    all
}
/// The damage of a shot is so close to its hit.
const HIT_WITH: f64 = 100.;
fn one(by: impl Into<Who>, t: Ms, kind: Kind, spell: &str, at: [f64; 2]) -> Heard {
    Heard { t: t.into(), by: by.into(), on: None, kind, spell: spell.into(), at, until: None }
}
/// No windup is longer (`Replay::casts` goes back so far).
const LONGEST: Ms = 3000;
/// The fast way home takes so long, the usual one twice as long.
const SHORT_WAY: Ms = 4000;
/// What flies for a cast has begun so long after its windup.
const FLIES: Ms = 300;
/// Shots of the same spell so close together leave at once.
const FAN: Ms = 40;
/// So far from its champion a shot still leaves from them.
const NEAR: f64 = 400.;

/// The ability that something belongs to, by its first name.
fn root(timing: Option<&Timing>, spell: &str) -> String {
    timing.and_then(|t| t.spell(spell)).map(|s| s.root.as_str()).filter(|r| !r.is_empty()).unwrap_or(spell).to_lowercase()
}
/// Whether the team sees where it begins to fly. What comes back, or bounces on, begins somewhere else, and nothing says whether that place is in sight.
fn leaves_in_sight(r: &Replay, view: Option<Team>, p: &Projectile) -> bool {
    let near = || r.place_of(p.by.into(), p.t.into()).is_some_and(|a| (a[0] - f64::from(p.from[0])).hypot(a[1] - f64::from(p.from[1])) < NEAR);
    view.is_none_or(|v| v == team_of(p.by)) || in_sight(r, view, p.by, p.t) && near()
}
/// The first damage of a cast on each champion, and where it comes down: the first of all. What goes on hurting after that is silent, for the replay
/// does not say what of it sounds anew.
fn hits(r: &Replay, view: Option<Team>, (h, timing): (u8, Option<&Timing>), new: &dyn Fn(Ms) -> bool, t: f64, out: &mut Vec<Heard>) {
    let mine = |d: &&Dealt| d.to < PLAYERS as Who && d.spell.is_some();
    if !r.dealt(h, t - f64::from(LONGEST), t).filter(mine).any(|d| new(d.t)) {
        return;
    }
    let known = |d: &&Dealt| in_sight(r, view, h, d.t) && hit_is_seen(r, view, d.to, d.t);
    let all: Vec<&Dealt> = r.dealt(h, t - f64::from(FLOWN_MS), t).filter(mine).filter(known).collect();
    let root = |n: &str| root(timing, n);
    for (i, d) in all.iter().enumerate().filter(|(_, d)| new(d.t)) {
        let Some(spell) = d.spell.as_deref() else { continue };
        let of = root(spell);
        let casts = r.casts(d.t.into(), LONGEST).chain(r.cast_parts(d.t.into(), LONGEST));
        let cast = casts.filter(|c| c.by == h && in_sight(r, view, h, c.t) && root(&c.spell) == of).map(|c| c.t).max();
        // (without one: in the last seconds)
        let from = cast.unwrap_or(d.t.saturating_sub(LONGEST));
        let before = || all[..i].iter().filter(|b| b.t >= from && b.spell == d.spell);
        let Some(at) = r.place_of(d.to, d.t.into()) else { continue };
        let mut put = |kind| out.push(Heard { on: Some(d.to), ..one(h, d.t, kind, &spell.to_lowercase(), at) });
        if !before().any(|b| b.to == d.to) {
            put(Kind::Hit);
        }
        if before().next().is_none() {
            put(Kind::Land);
        }
    }
}
/// Everybody knows of a turret, but not whom it hits.
fn turrets(r: &Replay, timings: &Timings, view: Option<Team>, new: &dyn Fn(Ms) -> bool, out: &mut Vec<Heard>) {
    let all = r.tables().map_or(&[][..], |x| &x.buildings);
    let cast = timings.of("turret").and_then(|k| k.attacks.first()).map(|s| s.cast);
    for (i, b) in all.iter().enumerate().filter(|(_, b)| !matches!(b.kind, BuildingKind::Fountain | BuildingKind::Crystal)) {
        let (name, at) = (TURRETS[usize::from(b.team == Team::Red)], b.at.map(f64::from));
        for s in r.building_swings(i) {
            // (its shot is heard as it is seen to leave)
            let leaves = |fired: Ms| s.start.zip(cast).map_or(fired, |(a, c)| ovr_player::shot_leaves(a.into(), fired.into(), c) as Ms);
            if let Some(x) = s.fired.map(leaves).filter(|x| new(*x)) {
                out.push(one(b.id, x, Kind::Flight, name, at));
            }
            if let Some(x) = s.hit.filter(|x| new(*x) && hit_is_seen(r, view, s.target, *x)) {
                out.extend(r.place_of(s.target, x.into()).map(|at| Heard { on: Some(s.target), ..one(b.id, x, Kind::Hit, name, at) }));
            }
        }
        for x in b.standing.iter().filter(|x| !x.1 && new(x.0)) {
            out.push(one(b.id, x.0, Kind::Cast, FALLS_DOWN, at));
        }
    }
}
/// When the other team loses sight of somebody it sees at `from`, at most `to`.
fn until_unseen(r: &Replay, h: u8, from: Ms, to: Ms) -> Ms {
    let mut t = from;
    // (a span ends with its piece of the game, and goes on in the next)
    while t < to {
        let Some(end) = r.champion_body(h, t.into()).and_then(|b| b.c.seen.iter().filter(|s| (s.0..s.1).contains(&t)).map(|s| s.1).max()) else { break };
        t = end;
    }
    t.min(to)
}
/// Whether `view` sees this champion just then. Not as `visible_to`: whoever does something while they lie dead is not heard because they fell in sight.
fn in_sight(r: &Replay, view: Option<Team>, h: u8, t: Ms) -> bool {
    view.is_none_or(|v| v == team_of(h)) || r.champion_body(h, t.into()).is_some_and(|b| b.c.seen.iter().any(|s| (s.0..s.1).contains(&t)))
}
/// The blow that kills lands a hair after the death: it is heard if they fell in sight.
const FALLS: Ms = 500;
fn hit_is_seen(r: &Replay, view: Option<Team>, who: Who, t: Ms) -> bool {
    if who >= PLAYERS as Who {
        return r.visible_to(view, who, t.into());
    }
    let h = who as u8;
    let died = || r.tables()?.players.get(who as usize)?.dead.iter().map(|d| d.0).filter(|d| *d <= t).max();
    in_sight(r, view, h, t) || died().is_some_and(|d| t - d <= FALLS && r.fell_seen(h, t))
}
