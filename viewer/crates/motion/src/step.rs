//! Where to step out of the way of what comes at a player. Only from what can be seen at that moment: the enemy's shots in the air, the ground of the
//! spells he is casting, and where and how fast the player walks. Whoever would be hit by going on like that gets the shortest walk out; whatever
//! became of it is never asked.
//!
//! Not in it: leaps, spells whose key is held, what comes with an attack, and ground that goes on hurting once it lies there.
use crate::far;
use crate::spells::{grounds, has_shape, line_of, rank, At, Ground, Of, BACK, NEAR};
use ovr_player::format::{Cast, Ms, Projectile, PLACE_MS, PLAYERS, SLOT_OTHER};
use ovr_player::{dodge, Replay};
use ovr_scene::{Area, Course, Kind, Stops, Timings};
use std::cell::Cell;

/// Half as wide as a champion: a shot hits when it touches that. (The size of a round area is meant for their middle.)
const BODY: f64 = 65.;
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
/// Nobody walks in these.
const HELD: [&str; 12] = ["stun", "root", "charm", "knock up", "flee", "taunt", "suppress", "sleep", "polymorph", "knock back", "fear", "airborne"];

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
fn threats<'a>(r: &'a Replay, timings: &'a Timings, me: u8, my: At, t: f64) -> Vec<Threat<'a>> {
    let mut out = vec![];
    let Some(meta) = r.meta() else { return out };
    let foe = |p: u8| (p < 5) != (me < 5);
    for x in r.shots(t).filter(|x| foe(x.shot.by) && dodge::in_sight(r, x.shot, x.at, my, t)) {
        let m = x.shot;
        let Some((half, a)) = line_of(r, timings, m).filter(|_| harms(&m.spell)) else { continue };
        // (the speed in the file is that of all its way where it came to its end: nobody knows that yet)
        let Some(speed) = a.speed.filter(|v| *v > 0.).map(f64::from) else { continue };
        let what = What::Flies { from: m.from.map(f64::from), to: m.to.map(f64::from), half: half as f64, leaves: m.t as f64, speed, gains: a.gains };
        out.push(Threat { by: m.by, spell: &m.spell, what });
    }
    for by in (0..PLAYERS as u8).filter(|p| foe(*p)) {
        let Some(known) = meta.players.get(by as usize).and_then(|p| timings.of(&p.champion.to_lowercase())) else { continue };
        let f = Of { r, known: Some(known), by, view: Some(crate::spells::side(me)) };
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
    let start = c.t as f64;
    let Some(s) = f.spell(&c.spell) else { return vec![] };
    let a = &s.area;
    let go = f.goes(a, c);
    let seen = |t: f64| f.r.champion_body(f.by, t).is_some_and(|b| b.c.seen.iter().any(|s| s.0 as f64 <= t && s.1 as f64 > t - 2. * PLACE_MS as f64));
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
    let all = grounds(f, a, c, rank, t, go);
    let all = all.into_iter().take(if a.bend.is_some() { 1 } else { usize::MAX });
    let goes = go + a.delay.unwrap_or(0.) as f64 * 1000.;
    let flies = a.kind == Kind::Line && (a.speed.is_some() || a.flies);
    if flies {
        let mine = |m: &Projectile| m.by == f.by && m.t + 20 >= c.t && f.spell(&m.spell).is_some_and(|x| !s.root.is_empty() && x.root == s.root);
        // (once it flies the shot itself tells, and it may be gone; one the replay does not have may have hit somebody)
        let left = || f.r.shots_since(start - 20., t).any(mine);
        let over = || a.stops != Stops::Never && f.r.dealt(f.by, go, t).any(|h| h.spell.as_deref().and_then(|n| f.spell(n)).is_some_and(|x| x.root == s.root));
        let (Some(speed), true) = (a.speed.filter(|v| *v > 0.), t < go || !left() && !over()) else { return vec![] };
        let one = |g: Ground| match g {
            Ground::Lane { from, to, half } => Some(What::Flies { from, to, half: half as f64, leaves: goes, speed: speed as f64, gains: a.gains }),
            _ => None,
        };
        return all.filter_map(one).collect();
    }
    let one = |ground: Ground| {
        let way = match (&ground, f.place(t.min(go))) {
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
/// Where `me` should step to at `t`; None: going on as they do now they are not hit, cannot walk, or there is no way out. `open`: can one walk straight
/// from one place to the other. Looks at the last known place, ten times a second, so that it stays the same until the next one.
pub fn step<'a>(r: &'a Replay, timings: &'a Timings, me: u8, t: f64, open: &dyn Fn(At, At) -> bool) -> Option<Step<'a>> {
    let t = (t.max(0.) as Ms / PLACE_MS * PLACE_MS) as f64;
    let my = r.champions(t).into_iter().find(|c| c.player == me && !c.dead && !c.control.iter().any(|x| HELD.contains(x)))?;
    let p = my.at;
    let coming = threats(r, timings, me, p, t);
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
    let to = out(&all, p, t, fast, open).or_else(|| out(&[&first.what], p, t, fast, open))?;
    Some(Step { from: p, to, by: first.by, spell: first.spell, hits })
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
    use ovr_player::format::*;
    use ovr_scene::{Spell, Timing};

    /// Player 0 walks `v` units a tenth of a second to the east until `stops` and is at 0 0 at one second. Player 5, far in the south, has shot a line at
    /// 800 ms or casts a circle on 0 0 that lands at 1900 ms.
    fn at(v: [i16; 2], stops: usize, circle: bool, change: impl Fn(&mut Segment)) -> Option<Step<'static>> {
        let line = Area { kind: Kind::Line, half: vec![70.], range: vec![2000.], speed: Some(1000.), flies: true, ..Default::default() };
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
        step(Box::leak(Box::new(r)), timings, 0, 1049., &|_, _| true)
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
    fn no_way_no_arrow() {
        assert_eq!(at([0, 0], 300, false, |s| s.champions[0].control = vec![(900, 2000, "root".into())]), None);
        assert_eq!(at([0, 0], 300, true, |s| (s.casts[0].stopped, s.casts[0].until) = (true, Some(900))), None);
        assert_eq!(at([0, 0], 300, true, |s| s.champions[5].seen.clear()), None, "nobody sees it");
        assert_eq!(at([0, 0], 300, false, |s| s.projectiles[0].by = 1), None, "a friend's");
        assert_eq!(at([0, 0], 300, false, |s| s.projectiles[0].t = 300), None, "too late");
    }
}
