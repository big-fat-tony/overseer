//! Which areas of somebody out of sight a team may be shown. Worked out here from the replay alone and not asked of the picture, so that a mistake there is found.
use ovr_player::format::*;
use ovr_player::Replay;
use ovr_scene::Timings;

/// Whose, and on which key. All others stay hidden.
const THESE: [(&str, u8); 4] = [("lillia", 2), ("missfortune", 2), ("soraka", 0), ("swain", 1)];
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
    pub reach: f64,
}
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
        Some(Area { may: THESE.contains(&(name.as_str(), c.slot)), by: c.by, slot: c.slot, cast: c.t, went, lies, at, reach: a.radius.first().map_or(LEAST, |x| LEAST.max((*x).into())) })
    }
    /// Does it lie at `t`, all of it on ground that is `lit` then?
    pub fn shows(&self, t: f64, lit: &dyn Fn(f64, [f64; 2]) -> bool) -> bool {
        let around = |i: u32| (f64::from(i) * std::f64::consts::TAU / f64::from(POINTS)).sin_cos();
        self.may && self.lies <= t && lit(t, self.at) && (0..POINTS).map(around).all(|(x, y)| lit(t, [self.at[0] + x * self.reach, self.at[1] + y * self.reach]))
    }
}
/// Those of the enemies of `team` out of sight at `t` that it may be shown, of these casts.
pub fn shown<'a>(r: &Replay, timings: &Timings, casts: impl Iterator<Item = &'a Cast>, team: Team, t: Ms, lit: &dyn Fn(f64, [f64; 2]) -> bool) -> Vec<Area> {
    let mut v: Vec<Area> = vec![];
    for c in casts.filter(|c| (c.by < 5) == (team == Team::Red) && c.t <= t && c.t + LONG > t && !r.visible_to(Some(team), c.by.into(), t.into())) {
        if let Some(a) = Area::of(r, timings, c).filter(|a| a.shows(t.into(), lit) && !v.iter().any(|x| (x.by, x.cast) == (a.by, a.cast))) {
            v.push(a);
        }
    }
    v
}
/// Whether `c` is the cast of one of `areas`, or one that sets it off.
pub fn is_of(areas: &[Area], c: &Cast) -> bool {
    areas.iter().any(|a| a.by == c.by && a.slot == c.slot && c.t >= a.cast)
}
