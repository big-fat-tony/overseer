//! Skill shots that come at the player: the ground they take, when they arrive, where to step. What was judged beforehand has its ground drawn
//! here, and the drawing of spells leaves it out (`taken`); of any other shot that is about to hit, only the clock.
use super::{Helper, Now, Paper};
use ovr_player::calm::Rank;
use ovr_player::dodge::{self, Known, Lane, AFTER};
use ovr_player::format::{Dodge, Way};
use ovr_scene::stage::{Drawn, Shape};
use std::f32::consts::PI;
use wasm_bindgen::JsValue;

const PATH: &str = "dodge";
pub(super) const STEP: &str = "dodge-step";
const WORD: &str = "dodge-word";
pub const LIST: &[Helper] = &[
    Helper {
        id: PATH,
        group: "Spells and dodging",
        name: "Path of enemy skill shots",
        tip: "Enemy skill shots that come at the player, from when their team can see them. Orange: the ground it takes, filling as it comes. The ring at the feet and the number: seconds until it is there",
        on: true,
    },
    Helper {
        id: STEP,
        group: "Spells and dodging",
        name: "Where to step",
        tip: "While an enemy skill shot or area would hit you if you went on like now: the shortest walk out of it, and a word: step, stand still, or no way out. Only from what is to be seen at that moment. Once one has hit, for a second: green, the walk that would have dodged it in time; gold, too late for that, but from this spot it could have been dodged",
        on: true,
    },
    Helper { id: WORD, group: "Spells and dodging", name: "How a dodge went", tip: "A word once a skill shot is over: dodged, could walk out, no way out, or better spot (from the gold one there was a way out)", on: true },
];

const ORANGE: [f32; 3] = [1., 0.45, 0.15];
const GREEN: [f32; 3] = [0.2, 0.79, 0.54];
const GOLD: [f32; 3] = [1., 0.85, 0.2];
const WHITE: [f32; 3] = [0.93; 3];
/// Half the width of a drawn edge.
const EDGE: f32 = 3.;
/// The same of the front of what comes.
const FRONT: f32 = 8.;
/// The clock's ring, and half as wide as a champion.
const CLOCK: f32 = 118.;
const BODY: f32 = 65.;
/// A way shorter than this is none: the last known place is up to a tenth of a second old.
const STILL: f64 = 40.;
/// The ring of a shot that is not in the list is full this many milliseconds before it is there.
const FULL: f64 = 1000.;

type Flat = [f32; 2];
fn flat(p: [f64; 2]) -> Flat {
    p.map(|x| x as f32)
}
struct Pen<'a>(&'a mut Vec<Drawn>);
impl Pen<'_> {
    fn put(&mut self, shape: Shape, [r, g, b]: [f32; 3], alpha: f32) {
        if alpha > 0.004 {
            self.0.push(Drawn { shape, colour: [r, g, b, alpha], glows: false, lit: 0. });
        }
    }
    fn band(&mut self, from: Flat, to: Flat, half: f32, colour: [f32; 3], alpha: f32) {
        self.put(Shape::Band { from, to, half }, colour, alpha);
    }
    /// `share` of a ring, clockwise from north.
    fn ring(&mut self, at: Flat, radius: f32, wide: f32, share: f32, colour: [f32; 3], alpha: f32) {
        self.put(Shape::Disc { at, radius, inner: 1. - wide / radius, turn: PI * share, angle: PI * share }, colour, alpha);
    }
    /// `left`: 1 while it comes, then fading. `fill`: how strong its ground is. The line around all of them is `outline`.
    fn lane(&mut self, l: &Lane, fill: f32, left: f32) {
        let (a, b, half) = (flat(l.from), flat(l.to), l.half as f32);
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        let come = l.come as f32;
        if long < 1. {
            self.put(Shape::Disc { at: a, radius: half, inner: 0., turn: 0., angle: PI }, ORANGE, 0.16 * fill * left);
            self.put(Shape::Disc { at: a, radius: half * come, inner: 0., turn: 0., angle: PI }, ORANGE, 0.2 * fill * left);
            return;
        }
        let e = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
        let by = |p: Flat, along: f32, aside: f32| [p[0] + along * e[0] + aside * e[1], p[1] + along * e[1] - aside * e[0]];
        let front = by(a, long * come, 0.);
        self.band(a, b, half, ORANGE, 0.16 * fill * left);
        self.band(a, front, half, ORANGE, 0.2 * fill * left);
        if (0.001..0.999).contains(&come) {
            self.band(by(front, 0., -half), by(front, 0., half), FRONT, ORANGE, 0.95 * fill * left);
        }
    }
    /// From where they stood to where to go.
    fn step(&mut self, from: Flat, to: Flat, colour: [f32; 3], left: f32) {
        self.ring(to, BODY, 9., 1., colour, 0.95 * left);
        self.put(Shape::Disc { at: to, radius: BODY, inner: 0., turn: 0., angle: PI }, colour, 0.18 * left);
        let long = (to[0] - from[0]).hypot(to[1] - from[1]);
        // (up to the ring; one that is nearly there has no room for an arrow)
        if long < BODY + 30. {
            return;
        }
        let e = [(to[0] - from[0]) / long, (to[1] - from[1]) / long];
        let tip = [to[0] - BODY * e[0], to[1] - BODY * e[1]];
        self.band(from, tip, 5., colour, 0.9 * left);
        for s in [-1f32, 1.] {
            let back = [tip[0] - 32. * e[0] + s * 24. * e[1], tip[1] - 32. * e[1] - s * 24. * e[0]];
            self.band(tip, back, 5., colour, 0.9 * left);
        }
    }
}
/// 1 until it is there, then less and less.
fn left(d: &Dodge, t: f64) -> f32 {
    (1. - (t - d.t1 as f64) / AFTER).clamp(0., 1.) as f32
}

/// Does the team of the player see this place then?
fn lit<'a>(n: &'a Now) -> impl Fn(f64, [f64; 2]) -> bool + 'a {
    move |t, at| n.me.is_some_and(|me| (n.lit)(ovr_player::more::team_of(me), t, at))
}
/// What was judged beforehand, as far as their team knows of it now: nothing else of the list is drawn or said.
fn known<'a>(n: &'a Now) -> Vec<Known<'a>> {
    n.made().map_or(vec![], |h| dodge::known(n.replay, h, n.t, &lit(n)))
}
/// Whose spells' ground is drawn here at this moment.
pub fn taken(n: &Now) -> Vec<(u8, u8)> {
    n.made().filter(|_| n.on.on(PATH)).map_or(vec![], |h| dodge::taken(n.replay, h, n.t, &lit(n)))
}
/// Milliseconds until the next one is there, and how much of the ring that is.
fn clock(n: &Now, known: &[Known]) -> Option<(f64, f32)> {
    let me = n.me?;
    let listed = known.iter().filter_map(|k| Some((k.left(n.t)?, k.d))).min_by(|a, b| a.0.total_cmp(&b.0));
    let listed = listed.map(|(ms, d)| (ms, (ms / (d.t1 - d.t).max(1) as f64) as f32));
    let straight = |p: &ovr_player::format::Projectile| ovr_motion::straight(n.replay, n.timings, p).filter(|_| n.replay.helpers().is_some_and(|h| dodge::sound(h, &p.spell)));
    let other = dodge::loose(n.replay, n.made(), me, n.t, &straight, &lit(n)).map(|(_, ms)| (ms, (ms / FULL).min(1.) as f32));
    listed.into_iter().chain(other).min_by(|a, b| a.0.total_cmp(&b.0))
}
fn place(n: &Now) -> Option<[f64; 2]> {
    let me = n.me?;
    n.replay.champions(n.t).iter().find(|c| c.player == me && !c.dead).map(|c| c.at)
}

pub fn shapes(n: &Now, out: &mut Vec<Drawn>) {
    let mut pen = Pen(out);
    let known = known(n);
    if n.on.on(PATH) {
        for Known { d, lanes: all, .. } in &known {
            // (a fan lies over itself)
            let fill = 1. / (all.len().max(1) as f32).sqrt();
            for l in all {
                pen.lane(l, fill, left(d, n.t));
            }
            for [a, b] in dodge::outline(all) {
                pen.band(flat(a), flat(b), EDGE.max(n.px as f32), ORANGE, 0.9 * left(d, n.t));
            }
        }
        if let Some(((_, share), at)) = clock(n, &known).zip(place(n)) {
            pen.ring(flat(at), CLOCK, 14., 1., ORANGE, 0.25);
            pen.ring(flat(at), CLOCK, 14., share, ORANGE, 0.95);
        }
    }
    if n.on.on(STEP) {
        // what is still to come knows nothing of how it ends
        if let Some((from, to)) = n.step {
            if let Some(to) = to {
                pen.step(flat(from), flat(to), GREEN, 1.);
            }
            return;
        }
        // (once it is over: the one that was last)
        let over = known.iter().filter(|k| k.over(n.t)).map(|k| k.d).filter(|d| matches!(d.way, Way::Walk | Way::Spot));
        if let Some((d, to)) = over.max_by_key(|d| d.t1).and_then(|d| Some((d, d.to?))) {
            // (and where they stood)
            pen.ring(d.from.map(f32::from), BODY, 4f32.max(1.5 * n.px as f32), 1., WHITE, 0.6 * left(d, n.t));
            pen.step(d.from.map(f32::from), to.map(f32::from), if d.way == Way::Walk { GREEN } else { GOLD }, left(d, n.t));
        }
    }
}
pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    let Some([x, y]) = place(n).and_then(|at| (p.pixel)(at, 0.)) else { return Ok(()) };
    let mut y = y + 62. * p.k;
    let known = known(n);
    if let Some((ms, _)) = clock(n, &known).filter(|_| n.on.on(PATH)) {
        p.say(Rank::Dodge, format!("{:.1}", ms / 1000.), [x, y], 19., "#ff9a5c");
        y += 22. * p.k;
    }
    // (only from what is to be seen now: the list knows how it ends)
    if let Some((from, to)) = n.step.filter(|_| n.on.on(STEP)) {
        let (word, colour) = match to {
            None => ("No way to walk out", "#f05a64"),
            Some(to) if (to[0] - from[0]).hypot(to[1] - from[1]) < STILL => ("Stand still", "#33c98a"),
            Some(_) => ("Step out of it", "#33c98a"),
        };
        p.say(Rank::Dodge, word, [x, y], 17., colour);
        return Ok(());
    }
    let over = known.iter().filter(|k| n.on.on(WORD) && k.over(n.t)).map(|k| k.d).max_by_key(|d| d.t1);
    if let Some(d) = over {
        let (word, colour) = match d.way {
            Way::Dodged => ("Dodged", "#33c98a"),
            Way::Walk if d.to == Some(d.from) => ("Stand still", "#f05a64"),
            Way::Walk => ("Could walk out", "#f05a64"),
            Way::Spot => ("Better spot", "#ffd933"),
            Way::No => ("No way out", "#d9dfe6"),
        };
        // (whole for a while, then gone within the last part)
        p.say_faint(Rank::Dodge, word, [x, y], 17., colour, 2.5 * left(d, n.t) as f64);
    }
    Ok(())
}
