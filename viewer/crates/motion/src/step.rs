//! Where to step out of the way of what comes at a player. Only from what can be seen at that moment: the enemy's shots in the air, the ground of the
//! spells he is casting, and where and how fast the player walks. Whoever would be hit by going on like that gets the shortest walk out; whatever
//! became of it is never asked.
//!
//! Not in it: leaps, spells whose key is held, what comes with an attack, and ground that goes on hurting once it lies there.
use crate::far;
use crate::spells::{anywhere, grounds, has_shape, line_of, rank, spun, At, Ground, Of, BACK, NEAR};
use ovr_player::dodge::{self, Lit};
use ovr_player::format::{holds, Cast, Ms, Projectile, PLACE_MS, PLAYERS, SLOT_OTHER};
use ovr_player::Replay;
use ovr_scene::{Area, Course, Kind, Stops, Timings};
use std::cell::Cell;

/// Half as wide as a champion: a shot hits when it touches that. (The size of a round area is meant for their middle.)
pub(crate) const BODY: f64 = 65.;
/// Milliseconds between two looks at a shot, and until the first step.
const LOOK: f64 = 20.;
const START: f64 = 50.;
/// So far ahead is looked.
const LONGEST: f64 = 5000.;
/// Units to stay off the edge, and the farthest anybody is told to walk for one spell.
const CLEAR: f64 = 15.;
const FARTHEST: f64 = 700.;
/// Directions that are tried, and units from one place to the next.
const WAYS: usize = 48;
const GRID: f64 = 20.;
/// Units a second: whoever is faster does not walk, and whose speed is not known walks like this.
const DASH: f64 = 900.;
const USUAL: f64 = 330.;

/// Something of the enemy that is about to hit.
#[derive(Clone, Debug)]
struct Threat<'a> {
    by: u8,
    spell: &'a str,
    what: What,
}
#[derive(Clone, Debug)]
enum What {
    /// `half` to each side of the way it flies from `leaves` on.
    Flies { from: At, to: At, half: f64, leaves: f64, speed: f64, gains: Option<(f32, f32)> },
    /// All of the ground at once.
    Lands { ground: Ground, at: f64 },
}
/// From p to the stretch from a to b.
fn off(p: At, a: At, b: At) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    let k = if l > 0. { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0., 1.) } else { 0. };
    far(p, [a[0] + k * d[0], a[1] + k * d[1]])
}
fn towards(a: At, b: At, long: f64) -> At {
    let l = far(a, b);
    if l < 1e-6 {
        a
    } else {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * (long / l).min(1.))
    }
}
impl What {
    /// When it first comes closer than `clear` to somebody on `path`, from `t` on; None: it misses.
    fn touches(&self, t: f64, path: &dyn Fn(f64) -> At, clear: f64) -> Option<f64> {
        match self {
            What::Lands { ground, at } => {
                let body = if matches!(ground, Ground::Round { .. }) { 0. } else { BODY };
                (*at >= t && ground.outside(path(*at)) < body + clear.max(1e-6)).then_some(*at)
            }
            What::Flies { from, to, half, leaves, speed, gains } => {
                let area = Area { speed: Some(*speed as f32), gains: *gains, ..Default::default() };
                let flown = |t: f64| area.flown(((t - leaves).max(0.) / 1000.) as f32).unwrap_or(0.) as f64;
                let long = far(*from, *to);
                let fastest = (gains.map_or(0., |g| g.1 as f64).max(*speed) + DASH) / 1000.;
                let start = t.max(*leaves);
                let mut now = start;
                loop {
                    let way = flown(now);
                    let gap = off(path(now), towards(*from, *to, flown((now - LOOK).max(start))), towards(*from, *to, way)) - half - BODY - clear;
                    if gap < 0. {
                        return Some(now);
                    }
                    if way >= long || now > t + LONGEST {
                        return None;
                    }
                    // (before that they cannot meet)
                    now += (gap / fastest).max(LOOK);
                }
            }
        }
    }
    fn over(&self) -> f64 {
        match self {
            What::Lands { at, .. } => *at,
            What::Flies { from, to, leaves, speed, gains, .. } => {
                let area = Area { speed: Some(*speed as f32), gains: *gains, ..Default::default() };
                leaves + area.takes(far(*from, *to) as f32).unwrap_or(0.) as f64 * 1000.
            }
        }
    }
}

/// The way out, and of what.
#[derive(Clone, Debug, PartialEq)]
pub struct Step<'a> {
    /// Where they stand; the same as `to`: they are to stop there.
    pub from: At,
    pub to: At,
    /// Whose spell is there first if they go on, its name, and when.
    pub by: u8,
    pub spell: &'a str,
    pub hits: f64,
}

/// What is about to come from the enemies of `me`, whether it would hit or not.
fn threats<'a>(r: &'a Replay, timings: &'a Timings, me: u8, t: f64, lit: &Lit) -> Vec<Threat<'a>> {
    let mut out = vec![];
    let Some(meta) = r.meta() else { return out };
    let foe = |p: u8| (p < 5) != (me < 5);
    for x in r.shots(t).filter(|x| foe(x.shot.by)) {
        let m = x.shot;
        let Some((half, a)) = line_of(r, timings, m).filter(|_| harms(&m.spell)) else { continue };
        // (the speed in the file is that of all its way where it came to its end: nobody knows that yet)
        let Some(speed) = a.speed.filter(|v| *v > 0.).map(f64::from) else { continue };
        // (nor where that speed has it by now: `x.at` says only whether anybody knows where it is)
        let (from, to) = (m.from.map(f64::from), m.to.map(f64::from));
        let at = |t: f64| towards(from, to, a.flown(((t - m.t as f64) / 1000.) as f32).unwrap_or(0.).max(0.) as f64);
        if !dodge::in_sight(r, m, &at, a.gains.is_none().then_some(x.at), t, lit) {
            continue;
        }
        let what = What::Flies { from, to, half: half as f64, leaves: m.t as f64, speed, gains: a.gains };
        out.push(Threat { by: m.by, spell: &m.spell, what });
    }
    for by in (0..PLAYERS as u8).filter(|p| foe(*p)) {
        let Some(known) = meta.players.get(by as usize).and_then(|p| timings.of(&p.champion.to_lowercase())) else { continue };
        let f = Of { r, known: Some(known), by, view: Some(crate::spells::side(me)), lit };
        let whole = r.casts(t, BACK).filter(|c| c.by == by && c.slot < SLOT_OTHER);
        // (what is let go has its ground from the part that is cast then)
        let shown = |c: &Cast| {
            let root = f.spell(&c.spell).map(|s| s.root.as_str()).filter(|r| !r.is_empty());
            r.casts(t, BACK)
                .filter(|w| w.by == by && w.t <= c.t)
                .any(|w| f.spell(&w.spell).is_some_and(|s| Some(s.root.as_str()) == root && !s.area.charged && has_shape(&s.area)))
        };
        let parts = r.cast_parts(t, BACK).filter(|c| c.by == by && !shown(c));
        for c in whole.chain(parts) {
            out.extend(of_cast(&f, c, t).into_iter().map(|what| Threat { by, spell: &c.spell, what }));
        }
    }
    out
}
/// The ground a cast is about to hit.
fn of_cast(f: &Of, c: &Cast, t: f64) -> Vec<What> {
    if spun(f, c) {
        return vec![];
    }
    let start = c.t as f64;
    let Some(s) = f.spell(&c.spell) else { return vec![] };
    let a = &s.area;
    let go = f.goes(a, c);
    // (whoever went out of sight just now still counts, for what they began before that: nobody saw them begin anything since)
    let seen = |t: f64| f.r.champion_body(f.by, t).is_some_and(|b| b.c.seen.iter().any(|s| s.0 as f64 <= t && s.1 as f64 > start.max(t - 2. * PLACE_MS as f64)));
    if a.charged
        || !harms(&c.spell)
        || !has_shape(a)
        || a.kind == Kind::Dash
        || !matches!(a.course, Course::Stays | Course::Both)
        || !a.forms.is_empty()
        || f.waits(a)
        // (where his things are, or he after a blink, is known a moment later)
        || (t < start + NEAR && (a.pet.is_some() || a.kind == Kind::Around && a.at_once))
        || (c.stopped && t >= c.until.map_or(go, f64::from))
        || !seen(t.min(go))
    {
        return vec![];
    }
    let rank = rank(f, c, t);
    // (from where they were seen last, not from where they went since)
    let there = if f.sees(f.by.into(), t) { t } else { f64::from(f.r.known_at(f.view, f.by, t as Ms).saturating_sub(1)) };
    let all = grounds(f, a, c, rank, there, go);
    // (the size of a dash that goes anywhere is no ground: everybody would stand in it)
    let all = all.into_iter().filter(|g| !anywhere(g)).take(if a.bend.is_some() { 1 } else { usize::MAX });
    let goes = go + a.delay.unwrap_or(0.) as f64 * 1000.;
    let flies = a.kind == Kind::Line && (a.speed.is_some() || a.flies);
    if flies {
        let mine = |m: &Projectile| m.by == f.by && m.t + 20 >= c.t && f.spell(&m.spell).is_some_and(|x| !s.root.is_empty() && x.root == s.root);
        // (once it flies the shot itself tells, and it may be gone; one the replay does not have may have hit somebody. Of a caster out of sight nothing
        // from when it should leave: whether it did would be told by the warning going out)
        let left = || f.r.shots_since(start - 20., t).any(mine);
        let over = || a.stops != Stops::Never && f.r.dealt(f.by, go, t).any(|h| h.spell.as_deref().and_then(|n| f.spell(n)).is_some_and(|x| x.root == s.root));
        let (Some(speed), true) = (a.speed.filter(|v| *v > 0.), t < go || f.sees(f.by.into(), t) && !left() && !over()) else { return vec![] };
        let one = |g: Ground| match g {
            Ground::Lane { from, to, half } => Some(What::Flies { from, to, half: half as f64, leaves: goes, speed: speed as f64, gains: a.gains }),
            _ => None,
        };
        return all.filter_map(one).collect();
    }
    let one = |ground: Ground| {
        let way = match (&ground, f.place(there.min(go))) {
            (Ground::Round { at, .. }, Some(from)) if a.kind == Kind::Circle => far(from, *at),
            _ => 0.,
        };
        let flight = a.flight.map(f64::from).filter(|_| a.speed.is_none()).or(a.takes(way as f32).map(f64::from)).unwrap_or(0.);
        What::Lands { ground, at: goes + flight * 1000. }
    };
    all.map(one).filter(|w| w.over() >= t).collect()
}
/// Spells with a ground that does nothing to an enemy who stands there: for the caster and friends, a thing that is put down, a mark that is set off;
/// and two whose numbers do not tell where they hit (Milio's Q, Miss Fortune's Q: hardly any of 169 hit).
#[rustfmt::skip]
const HARMLESS: &[&str] = &[
    "aatroxr", "akaliw", "akshane2", "akshane3", "azirw", "caitlynw", "camilleeleft", "camilleeright", "elisespidere", "hallucinateguide",
    "heimerdingerq", "hweiwq", "hweiww", "jackinthebox", "jayceaccelerationgate", "jhine", "jinxe", "kaylew", "kindredw", "kledr", "leesinw",
    "luxprismaticwave", "malzaharw", "milioq", "missfortunericochetshot", "neekow", "sennae", "threshw", "trundlecircle", "tryndamerew",
    "twitchexpunge", "veigardarkmattercastlockout", "yasuor", "yorickw", "zyraw",
];
fn harms(spell: &str) -> bool {
    let name = spell.to_lowercase();
    // (attacks along a line come at whom they are meant for)
    !name.ends_with("lineattack") && !HARMLESS.iter().any(|h| name.starts_with(h))
}

/// The walking speed of a player: the fastest of their last steps that were one (corners make steps look slow).
fn speed(r: &Replay, me: u8, t: f64) -> f64 {
    let step = |i: usize| {
        let at = t - (i as u32 * PLACE_MS) as f64;
        let v = far(r.place_of(me.into(), at - PLACE_MS as f64)?, r.place_of(me.into(), at)?) * 1000. / PLACE_MS as f64;
        (100. ..DASH).contains(&v).then_some(v)
    };
    (0..8).find_map(|s| (10 * s..10 * s + 10).take_while(|i| t > (*i as u32 * PLACE_MS) as f64 + 100.).filter_map(step).reduce(f64::max)).unwrap_or(USUAL)
}
/// Where `me` should step to at `t`; None: `way` has nothing to say, or there is no way out.
pub fn step<'a>(r: &'a Replay, timings: &'a Timings, me: u8, t: f64, open: &dyn Fn(At, At) -> bool, lit: &Lit) -> Option<Step<'a>> {
    way(r, timings, me, t, open, lit)?
}
/// `lit`: the ground that the team of `me` sees. None: going on as they do now they are not hit, or they cannot walk. Some(None): they are, and there is no way out. `open`: can one walk straight
/// from one place to the other. Looks at the last known place, ten times a second, so that it stays the same until the next one.
pub fn way<'a>(r: &'a Replay, timings: &'a Timings, me: u8, t: f64, open: &dyn Fn(At, At) -> bool, lit: &Lit) -> Option<Option<Step<'a>>> {
    let t = (t.max(0.) as Ms / PLACE_MS * PLACE_MS) as f64;
    let my = r.champions(t).into_iter().find(|c| c.player == me && !c.dead && !c.control.iter().any(|x| holds(x)))?;
    let p = my.at;
    let coming = threats(r, timings, me, t, lit);
    if coming.is_empty() {
        return None;
    }
    let was = r.place_of(me.into(), t - PLACE_MS as f64).unwrap_or(p);
    let v = [0, 1].map(|i| (p[i] - was[i]) / PLACE_MS as f64);
    let v = if v[0].hypot(v[1]) * 1000. < DASH { v } else { [0.; 2] };
    // (up to a wall)
    let pace = v[0].hypot(v[1]);
    let last = coming.iter().map(|x| x.what.over()).fold(t, f64::max).min(t + LONGEST);
    let mut free = 0.;
    while pace > 0. && free < (last - t) * pace {
        let to = free + GRID;
        if !open(p, [0, 1].map(|i| p[i] + v[i] / pace * to)) {
            break;
        }
        free = to;
    }
    let on = |x: f64| {
        let k = if pace > 0. { (x - t).max(0.).min(free / pace) } else { 0. };
        [p[0] + v[0] * k, p[1] + v[1] * k]
    };
    let (first, hits) = coming.iter().filter_map(|x| Some((x, x.what.touches(t, &on, 0.)?))).min_by(|a, b| a.1.total_cmp(&b.1))?;
    let fast = speed(r, me, t) / 1000.;
    let all: Vec<&What> = coming.iter().map(|x| &x.what).collect();
    // (out of all of it; if there is no such way, out of what comes first)
    let to = out(&all, p, t, fast, open).or_else(|| out(&[&first.what], p, t, fast, open));
    Some(to.map(|to| Step { from: p, to, by: first.by, spell: first.spell, hits }))
}
/// The nearest place to walk to from `p`, straight and at `fast` units a millisecond, that all of these miss.
fn out(all: &[&What], p: At, t: f64, fast: f64, open: &dyn Fn(At, At) -> bool) -> Option<At> {
    // (the one that hit last is asked first: it mostly hits the next place too)
    let last = Cell::new(0);
    let safe = |to: At| {
        let path = |x: f64| towards(p, to, (x - t - START).max(0.) * fast);
        let hits = |i: &usize| all[*i].touches(t, &path, CLEAR).is_some();
        let hit = std::iter::once(last.get()).chain(0..all.len()).find(hits);
        hit.inspect(|i| last.set(*i)).is_none()
    };
    if safe(p) {
        return Some(p);
    }
    let last = all.iter().map(|w| w.over()).fold(t, f64::max);
    let reach = ((last - t) * fast).min(FARTHEST);
    let mut walls = [false; WAYS];
    for k in 1..=(reach / GRID) as usize {
        for (i, wall) in walls.iter_mut().enumerate().filter(|w| !*w.1) {
            let (s, c) = (i as f64 / WAYS as f64 * std::f64::consts::TAU).sin_cos();
            let to = [p[0] + k as f64 * GRID * s, p[1] + k as f64 * GRID * c];
            *wall = !open(p, to);
            if !*wall && safe(to) {
                return Some(to);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Nobody sees any ground.
    const DARK: &Lit = &|_, _| false;
    /// They see the ground around 0 0, this far.
    const EDGE: i16 = 1200;
    const AROUND: &Lit = &|_, p| p[0].hypot(p[1]) < EDGE as f64;
    use ovr_player::format::*;
    use ovr_scene::{Kind, Spell, Timing};

    /// Player 0 walks `v` units a tenth of a second to the east until `stops` and is at 0 0 at one second. Player 5, far in the south, has shot a line at
    /// 800 ms or casts a circle on 0 0 that lands at 1900 ms.
    fn at(v: [i16; 2], stops: usize, circle: bool, change: impl Fn(&mut Segment)) -> Option<Step<'static>> {
        let (r, timings) = game(v, stops, circle, None, change);
        step(r, timings, 0, 1049., &|_, _| true, DARK)
    }
    /// The same with walls, and with another line shot at the same moment from `from` to `to`.
    fn two(from: Point, to: Point, open: &dyn Fn(At, At) -> bool) -> Option<Step<'static>> {
        let (r, timings) = game([0, 0], 300, false, None, |s| {
            let shot = Projectile { from, to, ..s.projectiles[0].clone() };
            s.projectiles.push(shot);
        });
        step(r, timings, 0, 1049., open, &|_, _| true)
    }
    fn game(v: [i16; 2], stops: usize, circle: bool, gains: Option<(f32, f32)>, change: impl Fn(&mut Segment)) -> (&'static Replay, &'static Timings) {
        let line = Area { kind: Kind::Line, half: vec![70.], range: vec![2000.], speed: Some(1000.), gains, flies: true, ..Default::default() };
        let round = Area { kind: Kind::Circle, radius: vec![200.], range: vec![2000.], delay: Some(0.8), ..Default::default() };
        let spell = |name: &str, area| Spell { name: name.into(), root: name.into(), area, ..Default::default() };
        let foe = Timing { name: "foe".into(), spells: vec![spell("line", line), spell("round", round)], ..Default::default() };
        let timings: &'static Timings = Box::leak(Box::new(Timings { characters: vec![foe], ..Default::default() }));
        let walks: Vec<Point> = (0..=SEGMENT_MS / PLACE_MS).map(|i| v.map(|v| ((i as usize).min(stops) as i16 - 10) * v)).collect();
        let stands = |at| Champion { places: Places::new(&[at; 301]), seen: vec![(0, SEGMENT_MS)], ..Default::default() };
        let mut champions = vec![stands([9000, 9000]); 6];
        champions[0].places = Places::new(&walks);
        champions[5] = stands([0, -1000]);
        let shot = Projectile { by: 5, slot: 0, t: 800, from: [0, -1000], to: [0, 1000], speed: 1000, end: None, spell: "line".into() };
        let cast =
            Cast { by: 5, slot: 1, t: 600, aim: Some([0, 0]), target: None, stopped: false, spell: "round".into(), windup: 500, total: 500, until: None };
        let mut s = Segment { champions, ..Default::default() };
        if circle {
            s.casts.push(cast)
        } else {
            s.projectiles.push(shot)
        }
        change(&mut s);
        let player = |c: &str| Player { champion: c.into(), ..Default::default() };
        let meta = Meta { end: SEGMENT_MS, players: ["Me", "A", "B", "C", "D", "Foe"].map(player).to_vec(), ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables::default(), None, None, &[s])).unwrap();
        (Box::leak(Box::new(r)), timings)
    }
    /// Milliseconds until the shot touches player 0, as the clock says.
    fn clock(gains: Option<(f32, f32)>, change: impl Fn(&mut Segment)) -> Option<f64> {
        let (r, timings) = game([0, 0], 300, false, gains, change);
        dodge::loose(r, None, 0, 1049., &|p| crate::straight(r, timings, p), AROUND).map(|x| x.1.round())
    }
    /// Player 5 winds up a line until 1100 ms, is out of sight from 900 ms on, and is somewhere else from 1000 ms on or not.
    #[test]
    fn a_warning_tells_nothing_of_where_they_went() {
        let told = |went: Point| {
            let (r, timings) = game([0, 0], 300, false, None, |s| {
                let cast = Cast { by: 5, slot: 0, t: 800, aim: Some([0, 1000]), target: None, stopped: false, spell: "line".into(), windup: 300, total: 300, until: None };
                s.casts.push(cast);
                s.champions[5].seen = vec![(0, 900)];
                s.champions[5].places = Places::new(&(0..=300).map(|i| if i < 10 { [0, -1000] } else { went }).collect::<Vec<_>>());
                s.projectiles.clear();
            });
            step(r, timings, 0, 1049., &|_, _| true, DARK)
        };
        assert!(told([0, -1000]).is_some(), "the wind-up was seen");
        assert_eq!(told([700, -1000]), told([0, -1000]));
    }
    /// Player 5 is out of sight from 900 ms on, and winds up a line from `begins` on for half a second. Is there a step at 1000 ms and a bit?
    #[test]
    fn what_is_begun_right_after_they_were_last_seen_warns_of_nothing() {
        let told = |begins: Ms| {
            let (r, timings) = game([0, 0], 300, false, None, |s| {
                let cast = Cast { by: 5, slot: 0, t: begins, aim: Some([0, 1000]), target: None, stopped: false, spell: "line".into(), windup: 500, total: 500, until: None };
                s.casts.push(cast);
                s.champions[5].seen = vec![(0, 900)];
                s.projectiles.clear();
            });
            step(r, timings, 0, 1049., &|_, _| true, DARK).is_some()
        };
        assert_eq!([800, 899, 900, 950].map(told), [true, true, false, false]);
    }
    /// Player 5 winds up a line at 800 ms that leaves at 1000 ms and is seen until `until`: does the step at 1000 ms and a bit know of it, if the shot is there and if not?
    #[test]
    fn a_warning_does_not_tell_whether_an_unseen_shot_left() {
        let told = |t: f64, until: Ms, leaves: bool| {
            let (r, timings) = game([0, 0], 300, false, None, |s| {
                let cast = Cast { by: 5, slot: 0, t: 800, aim: Some([0, 1000]), target: None, stopped: false, spell: "line".into(), windup: 200, total: 200, until: None };
                s.casts.push(cast);
                s.champions[5].seen = vec![(0, until)];
                s.projectiles[0].t = 1000;
                s.projectiles.retain(|_| leaves);
            });
            step(r, timings, 0, t, &|_, _| true, DARK).is_some()
        };
        assert_eq!([true, false].map(|leaves| told(949., 900, leaves)), [true; 2], "the wind-up was seen");
        assert_eq!([true, false].map(|leaves| told(1049., 900, leaves)), [false; 2], "nobody knows whether it left");
        assert_eq!([true, false].map(|leaves| told(1049., 9000, leaves)), [true; 2], "the caster is in sight");
    }
    #[test]
    fn no_step_out_of_a_thrust_that_is_a_spin() {
        // (the spell of the game with a round area to stand in)
        let q = |dash: Option<(Ms, Ms, bool)>| {
            let (r, timings) = game([0, 0], 300, true, None, |s| {
                s.casts[0].spell = "YasuoQ1Wrapper".into();
                s.champions[5].dashes.extend(dash);
            });
            let mut timings = timings.clone();
            timings.characters[0].spells[1].name = "yasuoq1wrapper".into();
            step(r, Box::leak(Box::new(timings)), 0, 1049., &|_, _| true, DARK).is_some()
        };
        assert_eq!([q(None), q(Some((550, 900, true))), q(Some((100, 500, false)))], [true; 3], "standing, thrown, and after a dash");
        assert!(!q(Some((550, 900, false))), "in the middle of a dash");
    }
    #[test]
    fn nobody_stands_in_a_spell_that_goes_anywhere() {
        // Riven's E: a dash whose size in the data is the whole map
        let of = |radius: f32| {
            let (r, timings) = game([0, 0], 300, true, None, |_| {});
            let mut timings = timings.clone();
            timings.characters[0].spells[1].area.radius = vec![radius];
            way(r, Box::leak(Box::new(timings)), 0, 1049., &|_, _| true, DARK).map(|s| s.is_some())
        };
        assert_eq!([200., 2000., 25000.].map(of), [Some(true), Some(false), None], "a way out, none, and nothing to get out of");
    }
    #[test]
    fn the_clock_of_a_shot_knows_nothing_of_how_it_ends() {
        // one that arrives has in the file the speed that took it there; one that is stopped has the one it left with
        for gains in [None, Some((-500., 400.)), Some((500., 2000.))] {
            let ends = |end: Ms, speed| clock(gains, |s| (s.projectiles[0].end, s.projectiles[0].speed) = (Some(end), speed));
            let stopped = ends(1500, 1000);
            assert!(stopped.is_some());
            assert_eq!([ends(2800, 1000), ends(4800, 500), ends(1800, 2000)], [stopped; 3], "{gains:?}");
        }
        assert_eq!(clock(None, |s| s.projectiles[0].end = Some(1500)), Some(616.), "865 units at 1000 a second, 249 ms on its way");
        // (nor is it seen sooner or later: from the dark, by somebody unseen)
        let shown = |far: i16, speed: u16| {
            let change = |s: &mut Segment| {
                s.champions[5].seen.clear();
                (s.projectiles[0].from, s.projectiles[0].speed, s.projectiles[0].end) = ([0, -far], speed, Some(9000));
            };
            clock(None, change).is_some()
        };
        assert_eq!([700, 1000, 1300].map(|v| shown(EDGE + 100, v)), [true; 3], "over ground they see");
        assert_eq!([700, 1000, 1300].map(|v| shown(EDGE + 200, v)), [false; 3], "so close to the edge that it may be in the dark");
        assert_eq!([100, 3000].map(|v| shown(EDGE + 100, v)), [false; 2], "nobody knows where it is");
    }
    #[test]
    fn whoever_would_be_hit_gets_the_way_out() {
        let s = at([0, 0], 300, false, |_| ()).unwrap();
        // 135 to the side, and a bit
        assert!(s.to[0].abs() >= 150. && s.to[0].abs() < 175. && s.from == [0., 0.] && (s.by, s.spell) == (5, "line"), "{s:?}");
        // 865 units from its start
        assert!((s.hits - 1665.).abs() < 25., "{s:?}");
        let s = at([0, 0], 300, true, |_| ()).unwrap();
        assert!((215. ..240.).contains(&s.to[0].hypot(s.to[1])) && (s.hits - 1900.).abs() < 1., "{s:?}");
    }
    #[test]
    fn who_walks_out_gets_none() {
        assert_eq!(at([40, 0], 300, false, |_| ()), None);
        assert_eq!(at([40, 0], 300, true, |_| ()), None);
        // and who walks into it is to stop
        let into = at([40, 0], 300, false, |s| (s.projectiles[0].from[0], s.projectiles[0].to[0]) = (240, 240)).unwrap();
        assert_eq!(into.from, into.to);
    }
    #[test]
    fn nothing_from_later_counts() {
        let s = at([0, 0], 300, false, |_| ());
        // it is stopped on its way, they walk away, are held by it
        assert_eq!(at([0, 0], 300, false, |s| s.projectiles[0].end = Some(1100)), s);
        assert_eq!(at([0, 0], 300, false, |s| s.projectiles[0].speed = 700), s, "the file has the speed of all its way");
        assert_eq!(at([0, 0], 300, false, |s| s.champions[0].control = vec![(1200, 2000, "root".into())]), s);
        assert_eq!(at([0, 0], 300, false, |s| s.champions[0].dealt = vec![Dealt { t: 1665, to: 0, spell: None }]), s);
        assert_eq!(at([40, 0], 10, false, |_| ()), None, "they stop there, but not yet");
        let c = at([0, 0], 300, true, |_| ());
        assert_eq!(at([0, 0], 300, true, |s| (s.casts[0].stopped, s.casts[0].until) = (true, Some(1090))), c, "broken off later");
    }
    #[test]
    fn a_shot_of_somebody_unseen_is_where_its_own_speed_takes_it() {
        // 200 ms on its way, at 1000 a second by the game's data; the file says how fast it was over all of its way, which it slows down or speeds up on
        let shown = |far: i16, speed: u16| {
            let change = |s: &mut Segment| {
                s.champions[5].seen.clear();
                (s.projectiles[0].from, s.projectiles[0].speed) = ([0, -far], speed);
            };
            let (r, timings) = game([0, 0], 300, false, None, change);
            step(r, timings, 0, 1049., &|_, _| true, AROUND).is_some()
        };
        assert_eq!([700, 1000, 1300].map(|v| shown(EDGE + 50, v)), [true; 3], "over ground they see");
        assert_eq!([700, 1000, 1300].map(|v| shown(EDGE + 200, v)), [false; 3], "so close to the edge that it may be in the dark");
        assert_eq!([100, 3000].map(|v| shown(EDGE + 50, v)), [false; 2], "nobody knows where it is");
    }
    #[test]
    fn the_way_out_of_one_is_not_into_the_other() {
        let open = |_: At, _: At| true;
        // one line up x = 0, and one beside it: 150 to that side is out of the first and in the second
        let away = |x: i16| two([x, -1000], [x, 1000], &open).unwrap().to[0];
        assert!(away(200) <= -150. && away(-200) >= 150., "{} {}", away(200), away(-200));
        // one across it: out of both is into a corner
        let s = two([-1400, 0], [1000, 0], &open).unwrap();
        assert!(s.to[0].abs() >= 150. && s.to[1].abs() >= 150., "{s:?}");
        // the one that is there first is named
        let s = two([0, -1400], [0, 1000], &open).unwrap();
        assert!((s.hits - 1665.).abs() < 25., "{s:?}");
    }
    #[test]
    fn without_a_way_out_of_both_out_of_the_first() {
        // walls on both sides of a lane just wide enough to leave the first one, which the other covers; it comes later
        let open = |_: At, b: At| b[0].abs() < 180. && b[1].abs() < 60.;
        let late = |x: i16| two([x, -1400], [x, 1000], &open);
        let s = late(140).unwrap();
        assert!(s.to[0] <= -150., "the side the other one leaves free: {s:?}");
        let (r, timings) = game([0, 0], 300, false, None, |s| {
            for x in [-140, 140] {
                let shot = Projectile { from: [x, -1400], to: [x, 1000], ..s.projectiles[0].clone() };
                s.projectiles.push(shot);
            }
        });
        let s = step(r, timings, 0, 1049., &open, DARK).unwrap();
        assert!(s.to[0].abs() >= 150. && (s.hits - 1665.).abs() < 25., "{s:?}");
    }
    #[test]
    fn nobody_is_sent_through_a_wall() {
        let walled = |circle, open: &dyn Fn(At, At) -> bool| {
            let (r, timings) = game([0, 0], 300, circle, None, |_| ());
            step(r, timings, 0, 1049., open, DARK)
        };
        for circle in [false, true] {
            // a wall to the east, one to the west, and one all around
            assert!(walled(circle, &|_, b| b[0] < 100.).unwrap().to[0] < 100.);
            assert!(walled(circle, &|_, b| b[0] > -100.).unwrap().to[0] > -100.);
            assert_eq!(walled(circle, &|_, b| b[0].hypot(b[1]) < 100.), None);
        }
        // (also where the first place out of the line is just inside it)
        assert!(walled(false, &|_, b| b[0] < 152.).unwrap().to[0] < 152.);
        // a thin one is not walked through either: behind it there is room
        assert!(walled(false, &|_, b| !(100. ..130.).contains(&b[0])).unwrap().to[0] < 100.);
    }
    #[test]
    fn no_way_out_is_not_the_same_as_no_danger() {
        let way = |v, open: &dyn Fn(At, At) -> bool| {
            let (r, timings) = game(v, 300, false, None, |_| ());
            super::way(r, timings, 0, 1049., open, DARK).map(|s| s.is_some())
        };
        // walls all around, no walls, and one who walks out of it anyway
        assert_eq!([way([0, 0], &|_, _| false), way([0, 0], &|_, _| true), way([40, 0], &|_, _| true)], [Some(false), Some(true), None]);
    }
    #[test]
    fn who_walks_against_a_wall_stops_there() {
        // to the east out of the line, or held up by a wall while still in it
        let (r, timings) = game([40, 0], 300, false, None, |_| ());
        assert_eq!(step(r, timings, 0, 1049., &|_, _| true, DARK), None);
        let s = step(r, timings, 0, 1049., &|_, b| b[0] < 60., DARK).unwrap();
        assert!(s.to[0] <= -150., "{s:?}");
    }
    #[test]
    fn no_way_no_arrow() {
        assert_eq!(at([0, 0], 300, false, |s| s.champions[0].control = vec![(900, 2000, "root".into())]), None);
        assert_eq!(at([0, 0], 300, true, |s| (s.casts[0].stopped, s.casts[0].until) = (true, Some(900))), None);
        assert_eq!(at([0, 0], 300, true, |s| s.champions[5].seen.clear()), None, "nobody sees it");
        assert_eq!(at([0, 0], 300, false, |s| s.projectiles[0].by = 1), None, "a friend's");
        assert_eq!(at([0, 0], 300, false, |s| s.projectiles[0].t = 300), None, "too late");
    }
}
