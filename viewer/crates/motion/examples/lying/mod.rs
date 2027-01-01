//! Which areas of somebody out of sight a team may be shown. Worked out here from the replay alone and not asked of the picture, so that a mistake there is found.
use ovr_player::format::*;
use ovr_player::Replay;
use ovr_scene::Timings;

/// Whose, and on which key. All others stay hidden.
const THESE: [(&str, u8); 4] = [("lillia", 2), ("missfortune", 2), ("soraka", 0), ("swain", 1)];
/// What the damage of each is called at its beginning.
const THESE_HURT: [(&str, &str); 4] = [("lillia", "lilliae"), ("missfortune", "missfortunescattershot"), ("soraka", "sorakaq"), ("swain", "swainw")];
/// Looked at as well, but these have to stay hidden: Pantheon comes down short of his aim, on the line from where he was, and one of Lux' was not shown in a
/// recorded game though its ground was seen, nobody knows why.
const NEVER: [(&str, u8); 2] = [("lux", 2), ("pantheon", 3)];
/// All of the ground is seen if the middle is, and this many points as far around it as the area reaches, but at least so far.
const POINTS: u32 = 8;
const LEAST: f64 = 250.;
/// What flies there left at most so long after the cast went off; what left later is of the next cast at the same place.
const SOON: f64 = 500.;
/// So long after the cast one of them may still lie there.
pub const LONG: Ms = 10_000;

pub struct Area {
    /// It may be shown at all.
    pub may: bool,
    pub by: u8,
    pub slot: u8,
    /// When it was cast, when it went off, and from when on it lies there.
    pub cast: Ms,
    pub went: f64,
    pub lies: f64,
    pub at: [f64; 2],
    pub aim: [f64; 2],
    pub reach: f64,
    /// Up to there it hurts, from when and until when.
    pub radius: f64,
    pub hits: f64,
    pub over: f64,
}
/// Faults that can be planted, as controls: the page is lit around the grounds in the dark that have met nobody, or around those that somebody stands in
/// before they hit.
#[derive(Clone, Copy, PartialEq)]
pub enum Fault {
    Nobody,
    Early,
}
pub fn planted() -> Option<Fault> {
    static PLANTED: std::sync::OnceLock<Option<Fault>> = std::sync::OnceLock::new();
    let there = |n: &str| std::env::var(n).is_ok();
    *PLANTED.get_or_init(|| if there("NOBODY") { Some(Fault::Nobody) } else if there("EARLY") { Some(Fault::Early) } else { None })
}
/// Looked at so long after one of them lies there (ms).
const AFTER: [Ms; 6] = [60, 260, 510, 960, 1510, 2010];
fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
impl Area {
    pub fn of(r: &Replay, timings: &Timings, c: &Cast) -> Option<Area> {
        let name = r.meta()?.players.get(usize::from(c.by))?.champion.to_lowercase();
        let aim = c.aim.filter(|_| !c.stopped && THESE.iter().chain(&NEVER).any(|x| *x == (name.as_str(), c.slot)))?.map(f64::from);
        let a = &timings.of(&name)?.spell(&c.spell)?.area;
        let went = f64::from(c.t) + if a.at_once { 0. } else { f64::from(c.windup) };
        let from = r.place_of(c.by.into(), went)?;
        let (far, most) = (apart(from, aim), a.range.iter().fold(0f32, |a, b| a.max(*b)).into());
        let at = if most > 0. && far > most { [0, 1].map(|i| from[i] + (aim[i] - from[i]) * most / far) } else { aim };
        // (what flies there says when it is there; else it takes as long as it is far)
        let shots = r.recent_shots(went + 6000., 6000);
        let there: Vec<_> = shots.iter().filter(|p| p.by == c.by && p.t >= c.t && f64::from(p.t) <= went + SOON && p.spell.to_lowercase().starts_with(&c.spell.to_lowercase()) && apart(p.to.map(f64::from), aim) < 200.).map(|p| p.end).collect();
        let lies = match there.iter().copied().collect::<Option<Vec<Ms>>>() {
            // (one of them does not say when it came to its end)
            None => f64::MAX,
            Some(ends) => ends.into_iter().max().map_or(went + a.takes(apart(from, at) as f32).unwrap_or(0.) as f64 * 1000., f64::from),
        };
        let radius = a.radius.first().map_or(0., |x| f64::from(*x));
        let hits = lies + f64::from(a.delay.unwrap_or(0.)) * 1000.;
        let over = hits + f64::from(a.lasts.unwrap_or(0.)) * 1000.;
        Some(Area { aim, radius, hits, over, may: THESE.contains(&(name.as_str(), c.slot)), by: c.by, slot: c.slot, cast: c.t, went, lies, at, reach: a.radius.first().map_or(LEAST, |x| LEAST.max((*x).into())) })
    }
    /// Does it lie at `t`, all of it on ground that is `lit` then?
    pub fn shows(&self, t: f64, lit: &dyn Fn(f64, [f64; 2]) -> bool) -> bool {
        let around = |i: u32| (f64::from(i) * std::f64::consts::TAU / f64::from(POINTS)).sin_cos();
        self.may && self.lies <= t && lit(t, self.at) && (0..POINTS).map(around).all(|(x, y)| lit(t, [self.at[0] + x * self.reach, self.at[1] + y * self.reach]))
    }
}
/// Is this champion up, and on the map with the others?
fn stands(r: &Replay, h: usize, x: f64) -> bool {
    let dead = r.tables().and_then(|a| a.players.get(h)).is_some_and(|p| p.dead.iter().any(|d| f64::from(d.0) <= x && d.1.is_none_or(|b| x < b.into())));
    !dead && !r.realms().iter().any(|e| usize::from(e.0) == h && f64::from(e.2) <= x && x < e.3.into())
}
impl Area {
    /// Has it met one of `team` by `t` (`dealt`: what its caster did)? It hurt them, or they stood in it when it hit or later. Then they know of it, however
    /// dark its ground is. That it is on its way or about to hit they do not know, wherever they stand.
    pub fn met<'a>(&self, r: &Replay, dealt: impl Iterator<Item = &'a Dealt>, team: Team, t: f64) -> bool {
        let until = t.min(self.over);
        if !self.may || self.lies > t {
            return false;
        }
        let name = r.meta().and_then(|m| m.players.get(usize::from(self.by))).map_or(String::new(), |p| p.champion.to_lowercase());
        // (what hurts bears the name of its champion and its key, whatever comes after it)
        let its = |n: &str| THESE_HURT.iter().any(|x| x.0 == name && n.to_lowercase().starts_with(x.1));
        let mine = |w: Who| (w as usize) < PLAYERS && (w < 5) == (team == Team::Blue);
        // (the replay may have the first damage a moment before the data has the ground there)
        let hurt = |d: &Dealt| (self.went..=until.max(self.hits.min(t))).contains(&f64::from(d.t)) && mine(d.to) && stands(r, d.to as usize, d.t.into()) && d.spell.as_deref().is_some_and(its);
        { dealt }.any(hurt) || self.hits <= t && self.stood_in(r, team, self.hits, until)
    }
    /// Did one of `team` stand in it between these moments? (Closer in time than the page looks.)
    fn stood_in(&self, r: &Replay, team: Team, from: f64, to: f64) -> bool {
        let times = || (0..=((to - from).max(0.) / 5.) as u32).map(|i| from + f64::from(i) * 5.).chain([to]);
        let mut mine = if team == Team::Blue { 0..5 } else { 5..PLAYERS };
        mine.any(|h| times().any(|x| r.place_of(h as Who, x).is_some_and(|p| apart(p, self.at) <= self.radius) && stands(r, h, x)))
    }
}
/// Every cast of one of these whose champion was out of sight for the others soon after: the moments to look at.
pub fn moments(r: &Replay, timings: &Timings, parts: &[Segment]) -> Vec<Ms> {
    let mut out = vec![];
    for c in parts.iter().flat_map(|s| &s.casts) {
        let Some(a) = Area::of(r, timings, c).filter(|a| a.may && a.lies < f64::from(r.end())) else { continue };
        let other = if c.by < 5 { Team::Red } else { Team::Blue };
        out.extend(AFTER.map(|x| a.lies as Ms + x).into_iter().chain([a.went as Ms + 30, (a.lies as Ms).saturating_sub(60).max(a.went as Ms), a.hits as Ms + 60]).filter(|t| !r.visible_to(Some(other), c.by.into(), f64::from(*t))));
    }
    out.sort_unstable();
    out.dedup();
    out
}
/// The middles of those out of sight that have met nobody and are not all in the light.
pub fn untold(r: &Replay, timings: &Timings, team: Team, t: Ms, lit: &dyn Fn(f64, [f64; 2]) -> bool) -> Vec<Area> {
    let whose = |c: &&Cast| planted().is_some() && (c.by < 5) == (team == Team::Red) && !r.visible_to(Some(team), c.by.into(), t.into());
    let border = f64::from(t / SEGMENT_MS * SEGMENT_MS) - 1.;
    let casts = r.casts(t.into(), LONG).chain((border > 0.).then(|| r.casts(border, LONG)).into_iter().flatten()).filter(whose);
    let mut all: Vec<Area> = casts.filter_map(|c| Area::of(r, timings, c)).filter(|a| a.may && a.lies <= t.into() && !a.shows(t.into(), lit)).collect();
    all.retain(|a| !a.met(r, [border.max(0.), t.into()].into_iter().flat_map(|x| r.dealt(a.by, a.went, x)), team, t.into()));
    if planted() == Some(Fault::Early) {
        all.retain(|a| f64::from(t) < a.hits && a.stood_in(r, team, t.into(), t.into()));
    }
    all
}
/// Those of the enemies of `team` out of sight at `t` that it may be shown, of these casts.
pub fn shown(r: &Replay, timings: &Timings, parts: &[&Segment], team: Team, t: Ms, lit: &dyn Fn(f64, [f64; 2]) -> bool) -> Vec<Area> {
    let mut v: Vec<Area> = vec![];
    for c in parts.iter().flat_map(|s| &s.casts).filter(|c| (c.by < 5) == (team == Team::Red) && c.t <= t && c.t + LONG > t && !r.visible_to(Some(team), c.by.into(), t.into())) {
        if let Some(a) = Area::of(r, timings, c).filter(|a| (a.shows(t.into(), lit) || a.met(r, parts.iter().filter_map(|s| s.champions.get(usize::from(a.by))).flat_map(|c| &c.dealt), team, t.into())) && !v.iter().any(|x| (x.by, x.cast) == (a.by, a.cast))) {
            v.push(a);
        }
    }
    v
}
/// Those of the enemies of `team` out of sight at `t` that it saw begin and not go off, and that it may not be told of (`areas`).
pub fn half_seen(r: &Replay, timings: &Timings, team: Team, t: Ms, areas: &[Area], parts: &[&Segment]) -> Vec<Area> {
    let sees = |by: u8, x: f64| r.visible_to(Some(team), by.into(), x);
    let theirs = |c: &&Cast| (c.by < 5) == (team == Team::Red) && c.t <= t && c.t + LONG > t && !is_of(areas, c) && !sees(c.by, t.into());
    parts.iter().flat_map(|s| &s.casts).filter(theirs).filter_map(|c| Area::of(r, timings, c)).filter(|a| a.may && sees(a.by, a.cast.into()) && !sees(a.by, a.went)).collect()
}
/// These are aimed elsewhere, a quarter around who casts them. (What flies there stays: it may have been seen on its way, and `theirs` asks for it.) Gives
/// how many.
pub fn aimed_elsewhere(r: &Replay, t: Ms, half: &[Area], parts: &mut [std::borrow::Cow<Segment>]) -> usize {
    // (once it lies there; before that its aim is told by how they stand)
    let all: Vec<&Area> = half.iter().filter(|a| a.lies <= t.into()).collect();
    for a in &all {
        let Some(from) = r.place_of(a.by.into(), a.went) else { continue };
        let round = |p: Point| [from[0] - (f64::from(p[1]) - from[1]), from[1] + (f64::from(p[0]) - from[0])].map(|x| x.round() as i16);
        for s in parts.iter_mut().filter(|s| s.casts.iter().any(|c| (c.by, c.t, c.slot) == (a.by, a.cast, a.slot))) {
            let s = s.to_mut();
            for c in s.casts.iter_mut().filter(|c| (c.by, c.t, c.slot) == (a.by, a.cast, a.slot)) {
                c.aim = c.aim.map(round);
            }
        }
    }
    all.len()
}
/// Whether this shot came down on one of `areas`: who knows of the ground knows when that was. (It is over: nothing flies any more.)
pub fn brought(areas: &[Area], p: &Projectile) -> bool {
    areas.iter().any(|a| p.end.is_some_and(|e| f64::from(e) <= a.lies) && flies_to(std::slice::from_ref(a), p))
}
/// Whether this shot flies to one of `areas`.
pub fn flies_to(areas: &[Area], p: &Projectile) -> bool {
    areas.iter().any(|a| a.by == p.by && p.t >= a.cast && f64::from(p.t) <= a.went + SOON && [a.at, a.aim].iter().any(|x| apart(p.to.map(f64::from), *x) < 200.))
}
/// Whether one of `areas` of this champion hurt somebody of `team`: they felt it, wherever its caster was.
pub fn felt(r: &Replay, areas: &[Area], by: usize, team: Team, d: &Dealt) -> bool {
    let name = r.meta().and_then(|m| m.players.get(by)).map_or(String::new(), |p| p.champion.to_lowercase());
    let its = d.spell.as_ref().is_some_and(|n| THESE_HURT.iter().any(|x| x.0 == name && n.to_lowercase().starts_with(x.1)));
    its && (d.to as usize) < PLAYERS && (d.to < 5) == (team == Team::Blue) && areas.iter().any(|a| usize::from(a.by) == by && a.went <= d.t.into())
}
/// Whether `c` is the cast of one of `areas`, or one that sets it off. (Not the next one: of that they know nothing by an area that is over.)
pub fn is_of(areas: &[Area], c: &Cast) -> bool {
    areas.iter().any(|a| a.by == c.by && a.slot == c.slot && (a.cast..=a.cast.max(a.over as Ms)).contains(&c.t))
}

/// Of an area that is over nobody knows the next cast on the same key: with it, but without its shot, the changed game had it come down at another time.
#[test]
fn the_next_cast_is_not_of_an_area_that_is_over() {
    let area = Area { may: true, by: 5, slot: 0, cast: 1000, went: 1250., lies: 1800., at: [0.; 2], aim: [0.; 2], reach: 250., radius: 200., hits: 1800., over: 2500. };
    let cast = |t| Cast { by: 5, slot: 0, t, aim: None, target: None, stopped: false, spell: "S".into(), windup: 250, total: 250, until: None };
    assert_eq!([900, 1000, 2400, 5000].map(|t| is_of(std::slice::from_ref(&area), &cast(t))), [false, true, true, false]);
}
