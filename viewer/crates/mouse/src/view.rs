//! Where the player's own camera stood, worked out from their mouse and from what they ordered: a click on the ground says both where on the screen and
//! where on the map it was, and so where the camera was. Between two clicks it stood still, was pushed at the edge of the screen, followed the champion or
//! was put on somebody with a key; what fits the next click best is taken.

use crate::pieces::rest;

pub type At = [f64; 2];
/// The game's camera: how far it looks down, and how high it sees, both in radians.
const PITCH: f64 = 56. * std::f64::consts::PI / 180.;
const HALF: f64 = 20. * std::f64::consts::PI / 180.;
/// The mouse is looked at so often, in seconds.
pub const STEP: f64 = 0.01;

/// Somebody was sent there: when the replay says so, and where to.
#[derive(Clone, Copy, Debug)]
pub struct Order {
    pub t: f64,
    pub at: At,
}
/// A camera key went down and up: 0 for oneself, 1 to 4 for the others of the team.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub from: f64,
    pub to: f64,
    pub who: usize,
}
/// What is known of a game.
pub struct Known<'a> {
    /// Every `STEP` of the mouse's own clock: where it was in pixels.
    pub mouse: &'a [Option<[f32; 2]>],
    pub screen: [f64; 2],
    /// Where on the map a place on the screen is, if it is on the minimap.
    pub minimap: &'a dyn Fn([f64; 2]) -> Option<At>,
    /// Other places on the screen where a click is none on the ground.
    pub covered: &'a dyn Fn([f64; 2]) -> bool,
    pub orders: &'a [Order],
    /// Oneself and the four others.
    pub team: &'a dyn Fn(usize, f64) -> At,
    pub ground: &'a dyn Fn(At) -> f64,
    /// The saved ones that move the camera, by time.
    pub keys: &'a [Key],
    /// From when on every press is saved: for oneself, and for the others. Before, they are guessed.
    pub since: [f64; 2],
    /// When the lock of the camera was switched, as far as saved.
    pub locks: &'a [f64],
    /// What another recording said at the same setting: where to begin, and what holds if this one says nothing.
    pub speed: Option<f64>,
}
/// What the clicks alone say, before anything in between.
#[derive(Clone, Debug)]
pub struct Seen {
    /// Seconds from a click to its order.
    pub delay: f64,
    /// Since when the camera was so far away.
    pub zoom: Vec<(f64, f64)>,
    pub fixes: Vec<Fix>,
}
/// How much there is behind a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sure {
    /// Nothing: the path only bridges it.
    No,
    /// It fits the clicks, but nothing saved says so.
    Guess,
    Yes,
}
/// From what the camera looks at to what is under a place on the screen, `up` higher than it.
pub fn under([x, y]: [f64; 2], [w, h]: [f64; 2], distance: f64, up: f64) -> At {
    let (u, v) = ((2. * x / w - 1.) * w / h * HALF.tan(), (1. - 2. * y / h) * HALF.tan());
    let (s, c) = PITCH.sin_cos();
    let k = (distance * s - up) / (s - v * c);
    [k * u, k * (c + v * s) - distance * c]
}
/// How the mouse moves the camera at the edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// So many pixels from the edge it begins.
    pub wide: f64,
    /// Seconds until it has two thirds of its speed.
    pub ease: f64,
    /// Units a second.
    pub speed: f64,
    /// The clicks of this recording say so, or those of another one did.
    pub known: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// Stood still, or was pushed at the edge.
    Pushed,
    /// With somebody.
    With(usize),
    /// Put on somebody at that time, then as `Pushed`.
    Put(usize, f64),
    Minimap(f64),
    /// Nothing explains the next place.
    Unknown,
}
#[derive(Clone, Copy, Debug)]
pub struct Fix {
    pub t: f64,
    pub at: At,
}
#[derive(Debug)]
pub struct View {
    pub seen: Seen,
    pub edge: Edge,
    /// So many seconds of the mouse at the edge lie between clicks that agree: that is what the speed is made of.
    pub pushed: f64,
    /// From each fix that counts to the next: (from, to, how)
    pub ways: Vec<(usize, usize, How)>,
    /// By `STEP`s of the mouse's clock.
    pub path: Vec<Option<At>>,
    pub sure: Vec<Sure>,
    /// How far the way from the click before was off at each click that counts.
    pub off: Vec<f64>,
}
impl Seen {
    pub fn distance(&self, t: f64) -> f64 {
        self.zoom.iter().rev().find(|z| z.0 <= t).or(self.zoom.first()).map_or(USUAL, |z| z.1)
    }
}
/// As far away as most play, and how near and far it is looked for.
const USUAL: f64 = 2100.;
const NEAR: f64 = 1000.;
const FAR: f64 = 3000.;
/// Fewer clicks that agree than this, in number and as a share of all, and there is no view.
const FEWEST: usize = 40;
const SHARE: f64 = 0.55;
/// How long it was pushed in that time, whichever way.
fn busy(push: &[At], a: f64, b: f64) -> f64 {
    let n = ((b - a) / 0.1).ceil().clamp(1., 100.);
    let at = |i: f64| along(push, a + (b - a) * i / n);
    (0..n as usize).map(|i| far(at(i as f64), at(i as f64 + 1.))).sum()
}
fn far(a: At, b: At) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn add(a: At, b: At, k: f64) -> At {
    [a[0] + k * b[0], a[1] + k * b[1]]
}
fn along(all: &[At], t: f64) -> At {
    let i = (t / STEP).clamp(0., (all.len() - 1) as f64);
    let (a, b) = (all[i as usize], all[(i as usize + 1).min(all.len() - 1)]);
    add(a, sub(b, a), i.fract())
}
fn sub(a: At, b: At) -> At {
    [a[0] - b[0], a[1] - b[1]]
}
/// The camera stays on the map.
pub const MAP: [At; 2] = [[300., 300.], [14_500., 14_500.]];
fn held(p: At) -> At {
    [p[0].clamp(MAP[0][0], MAP[1][0]), p[1].clamp(MAP[0][1], MAP[1][1])]
}

/// A key or a click on the minimap that was not saved is looked for so often, and so many times before a click.
const EACH: usize = 5;
const GRID: f64 = EACH as f64 * STEP;
const LOOKS: usize = 400;
/// By `GRID`: where everybody was, and the place on the minimap under the mouse.
struct Grid(Vec<([At; 5], Option<At>)>);

impl Known<'_> {
    fn mouse(&self, t: f64) -> Option<[f64; 2]> {
        let i = t / STEP;
        let a = (*self.mouse.get(i.floor().max(0.) as usize)?)?;
        let b = self.mouse.get(i.floor() as usize + 1).copied().flatten().unwrap_or(a);
        let k = i.fract() as f32;
        Some([(a[0] + k * (b[0] - a[0])) as f64, (a[1] + k * (b[1] - a[1])) as f64])
    }
    pub(crate) fn camera(&self, o: &Order, delay: f64, distance: f64) -> Option<At> {
        let c = self.mouse(o.t - delay).filter(|c| !(self.covered)(*c) && (self.minimap)(*c).is_none())?;
        let mut at = sub(o.at, under(c, self.screen, distance, 0.));
        for _ in 0..2 {
            at = sub(o.at, under(c, self.screen, distance, (self.ground)(o.at) - (self.ground)(at)));
        }
        Some(at)
    }
    /// How far it was pushed in all up to every step, for a speed of 1.
    async fn pushed(&self, wide: f64, ease: f64) -> Vec<At> {
        let [w, h] = self.screen;
        let (mut v, mut all, mut dir) = ([0.; 2], [0.; 2], [0.; 2]);
        let k = if ease > 0. { 1. - (-STEP / ease).exp() } else { 1. };
        let mut out = Vec::with_capacity(self.mouse.len() + 1);
        for (i, m) in self.mouse.iter().enumerate() {
            if i % 20_000 == 0 {
                rest().await;
            }
            // (out of the window: as it left)
            if let Some(m) = m.map(|m| m.map(f64::from)) {
                let one = |v: f64, size: f64| if v < wide { -1. } else if v >= size - wide { 1. } else { 0. };
                dir = [one(m[0], w), -one(m[1], h)];
            }
            out.push(all);
            v = add(v, sub(dir, v), k);
            all = add(all, v, STEP);
        }
        out
    }
    /// Clicks after each other between which the mouse was not at the edge: (from, to, how much they count).
    async fn still_pairs(&self) -> Vec<(usize, usize, f64)> {
        let edge = self.pushed(12., 0.).await;
        let one = |i: usize| {
            let (a, b) = (self.orders[i - 1].t, self.orders[i].t);
            let still = b - a < 12. && far(along(&edge, a - 0.4), along(&edge, b + 0.3)) == 0. && self.key(a - 0.4, b + 0.3).is_none();
            // (the longer it takes, the more can happen in between)
            still.then_some((i - 1, i, 0.5 / (0.5 + b - a)))
        };
        (1..self.orders.len()).filter_map(one).collect()
    }
    /// How much two clicks close together disagree on where the camera was: (how much they count, that times how far).
    fn differ(&self, (a, b, counts): &(usize, usize, f64), delay: f64, distance: f64) -> Option<(f64, f64)> {
        let (a, b) = (&self.orders[*a], &self.orders[*b]);
        let (from, to) = (self.camera(a, delay, distance)?, self.camera(b, delay, distance)?);
        let went = sub((self.team)(0, b.t - delay), (self.team)(0, a.t - delay));
        let d = sub(to, from);
        Some((*counts, counts * far(d, [0.; 2]).min(far(d, went)).min(150.)))
    }
    fn apart(&self, pairs: &[(usize, usize, f64)], delay: f64, distance: f64) -> f64 {
        let one = |p: &(usize, usize, f64)| self.differ(p, delay, distance);
        let (n, all) = pairs.iter().filter_map(one).fold((0., 0.), |(n, a), d| (n + d.0, a + d.1));
        // (most play zoomed out in full, and a click takes about so long to arrive: only for when the clicks say too little)
        let usual = 4. * ((delay - 0.07) / 0.1).powi(2).min(9.) + 4. * ((distance - USUAL) / 300.).powi(2).min(9.);
        (all + usual) / (n + 1.)
    }
    /// When a click arrives and how far away the camera is; and with that, where it was at every click.
    pub async fn seen(&self) -> Seen {
        let mut pairs = self.still_pairs().await;
        pairs.sort_by(|a, b| b.2.total_cmp(&a.2));
        let all = pairs.clone();
        pairs.truncate(500);
        let mut best = (f64::MAX, 0.07, 2000.);
        for (span, step, zoom, zstep) in [(0.8, 0.04, 1000., 125.), (0.04, 0.01, 100., 25.), (0.01, 0.0025, 25., 5.)] {
            let (_, d0, z0) = best;
            let (n, m) = ((span / step) as i32, (zoom / zstep) as i32);
            for (i, j) in (-n..=n).flat_map(|i| (-m..=m).map(move |j| (i, j))) {
                let (d, z) = (d0 + i as f64 * step, z0 + j as f64 * zstep);
                rest().await;
                let c = self.apart(&pairs, d, z);
                if c < best.0 {
                    best = (c, d, z);
                }
            }
        }
        let (_, delay, usual) = best;
        let zoom = self.zoom(&all, delay, usual).await;
        let mut seen = Seen { delay, zoom, fixes: vec![] };
        seen.fixes = self.orders.iter().filter_map(|o| Some(Fix { t: o.t - delay, at: self.camera(o, delay, seen.distance(o.t))? })).collect();
        seen
    }
    /// Another distance for a while only where the clicks say so clearly: the way through the game's half minutes that disagrees least, and every change costs.
    async fn zoom(&self, pairs: &[(usize, usize, f64)], delay: f64, usual: f64) -> Vec<(f64, f64)> {
        const LONG: f64 = 30.;
        const CHANGE: f64 = 260.;
        let mut parts: Vec<Vec<(usize, usize, f64)>> = vec![vec![]; (self.mouse.len() as f64 * STEP / LONG) as usize + 1];
        for p in pairs {
            let i = (self.orders[p.0].t.max(0.) / LONG) as usize;
            if let Some(v) = parts.get_mut(i).filter(|v| v.len() < 40) {
                v.push(*p);
            }
        }
        let mut all: Vec<f64> = (0..=20).map(|i| NEAR + f64::from(i) * (FAR - NEAR) / 20.).filter(|z| (z - usual).abs() > 60.).collect();
        all.insert(0, usual);
        // (sum of what disagrees so far, for each distance now; and which it was in the part before)
        let mut sum: Vec<f64> = vec![0.; all.len()];
        let mut from: Vec<Vec<usize>> = vec![];
        for part in &parts {
            let least = (0..all.len()).min_by(|a, b| sum[*a].total_cmp(&sum[*b])).unwrap_or(0);
            let was: Vec<usize> = (0..all.len()).map(|z| if sum[z] > sum[least] + CHANGE { least } else { z }).collect();
            let mut now = Vec::with_capacity(all.len());
            for (z, distance) in all.iter().enumerate() {
                rest().await;
                let before = sum[was[z]] + if was[z] == z { 0. } else { CHANGE };
                now.push(before + part.iter().filter_map(|p| self.differ(p, delay, *distance)).map(|d| d.1).sum::<f64>());
            }
            sum = now;
            from.push(was);
        }
        let mut z = (0..all.len()).min_by(|a, b| sum[*a].total_cmp(&sum[*b])).unwrap_or(0);
        let mut out: Vec<(f64, f64)> = vec![];
        for (i, was) in from.iter().enumerate().rev() {
            if was[z] != z || i == 0 {
                out.push((i as f64 * LONG, all[z]));
            }
            z = was[z];
        }
        out.reverse();
        out
    }
    /// From here on by the clicks and all that is between them. None: too few of them agree.
    pub async fn view(&self, seen: Seen) -> Option<View> {
        let grid = self.grid().await;
        let edge = self.edge(&grid, &seen.fixes).await;
        let push = self.pushed(edge.wide, edge.ease).await;
        let ways = self.ways(&grid, &seen.fixes, &push, &edge).await.1;
        let fit = ways.iter().filter(|w| w.2 != How::Unknown).count();
        if fit < FEWEST || (fit as f64) < SHARE * seen.fixes.len() as f64 {
            return None;
        }
        let (path, sure, off) = self.path(&seen.fixes, &ways, &push, &edge).await;
        let at_edge = |w: &(usize, usize, How)| far(along(&push, seen.fixes[w.1].t), along(&push, seen.fixes[w.0].t));
        let pushed = ways.iter().filter(|w| w.2 == How::Pushed).map(at_edge).sum();
        Some(View { seen, edge, pushed, ways, path, sure, off })
    }
    /// How fast it goes at the edge: what explains all clicks best.
    async fn edge(&self, grid: &Grid, fixes: &[Fix]) -> Edge {
        // (some stretches with much of it are enough, and all would take long)
        const BLOCK: usize = 60;
        let near = self.pushed(12., 0.).await;
        let much = |c: &[Fix]| c.windows(2).map(|w| far(along(&near, w[0].t), along(&near, w[1].t)).min(2.)).sum::<f64>();
        let mut blocks: Vec<(f64, &[Fix])> = fixes.chunks(BLOCK).map(|c| (much(c), c)).collect();
        blocks.sort_by(|a, b| b.0.total_cmp(&a.0));
        blocks.truncate(16);
        let first = Edge { wide: 12., ease: 0.05, speed: self.speed.unwrap_or(3000.), known: self.speed.is_some() };
        // (the one it has comes first, so that it stays where nothing says otherwise)
        let speeds = |e: Edge, by: f64, n: i32| -> Vec<Edge> {
            let mut v: Vec<i32> = (-n..=n).collect();
            v.sort_by_key(|i| i.abs());
            v.into_iter().map(|i| Edge { speed: e.speed * by.powi(i), ..e }).collect()
        };
        let mut best = self.least(grid, &blocks, speeds(first, 1.06, if self.speed.is_some() { 5 } else { 20 })).await;
        best = self.least(grid, &blocks, [0.05, 0., 0.1, 0.2].into_iter().flat_map(|ease| speeds(Edge { ease, ..best }, 1.03, 1)).collect()).await;
        best = self.least(grid, &blocks, [12., 2., 6., 24., 48.].into_iter().map(|wide| Edge { wide, ..best }).collect()).await;
        best = self.least(grid, &blocks, speeds(best, 1.015, 3)).await;
        // now by all clicks: where hardly any was made after a push, another speed does as well
        let push = self.pushed(best.wide, best.ease).await;
        let it = self.ways(grid, fixes, &push, &best).await.0;
        for k in [0.35, 0.5, 0.7, 1.4, 2., 2.8] {
            if self.ways(grid, fixes, &push, &Edge { speed: best.speed * k, ..best }).await.0 < it + 8. {
                return first;
            }
        }
        Edge { known: true, ..best }
    }
    /// The one of these that explains the clicks at the least cost.
    async fn least(&self, grid: &Grid, blocks: &[(f64, &[Fix])], all: Vec<Edge>) -> Edge {
        let mut best = (f64::MAX, all[0]);
        let mut push = (all[0], self.pushed(all[0].wide, all[0].ease).await);
        for e in all {
            if (e.wide, e.ease) != (push.0.wide, push.0.ease) {
                push = (e, self.pushed(e.wide, e.ease).await);
            }
            let mut cost = self.speed.map_or(0., |s| 2. * ((e.speed / s).ln() / 0.1).powi(2));
            for b in blocks {
                cost += self.ways(grid, b.1, &push.1, &e).await.0;
            }
            if cost < best.0 {
                best = (cost, e);
            }
        }
        best.1
    }
    async fn grid(&self) -> Grid {
        let one = |k: usize| {
            let t = k as f64 * GRID;
            (std::array::from_fn(|who| (self.team)(who, t)), self.mouse(t).and_then(|c| (self.minimap)(c)))
        };
        let mut all = vec![];
        for k in 0..self.mouse.len() / EACH + 1 {
            if k % 1000 == 0 {
                rest().await;
            }
            all.push(one(k));
        }
        Grid(all)
    }
    /// The last key in that time.
    fn key(&self, a: f64, b: f64) -> Option<&Key> {
        let i = self.keys.partition_point(|k| k.from < b);
        self.keys[..i].last().filter(|k| k.to > a)
    }
    async fn ways(&self, grid: &Grid, fixes: &[Fix], push: &[At], edge: &Edge) -> (f64, Vec<(usize, usize, How)>) {
        const SKIP: f64 = 5.;
        let e = |t: f64| along(push, t);
        let mut cost: Vec<(f64, Option<(usize, How)>)> = vec![];
        for (i, f) in fixes.iter().enumerate() {
            if i % 16 == 0 {
                rest().await;
            }
            let mut best = (i as f64 * SKIP, None);
            // the cheapest key or click on the minimap from `at` steps on until this click, whatever was before it
            let (mut at, mut put) = ((f.t.max(0.) / GRID) as usize + 1, (f64::MAX, How::Unknown));
            let lowest = at.saturating_sub(LOOKS);
            let at_f = e(f.t);
            for back in 1..=8.min(i) {
                let j = i - back;
                let a = &fixes[j];
                let base = cost[j].0 + (back - 1) as f64 * SKIP;
                if base >= best.0 {
                    continue;
                }
                let mut consider = |p: At, extra: f64, loose: f64, how: How| {
                    let c = base + extra + far(p, f.at).powi(2) / (2. * (900. + loose * loose));
                    if c < best.0 {
                        best = (c, Some((j, how)));
                    }
                };
                let gone = sub(e(f.t), e(a.t));
                let loose = |g: At| 0.04 * edge.speed * far(g, [0.; 2]);
                if let Some(k) = self.key(a.t, f.t) {
                    let from = k.to.min(f.t);
                    let g = sub(e(f.t), e(from));
                    consider(held(add((self.team)(k.who, from), g, edge.speed)), 0., loose(g), How::Put(k.who, from));
                    consider(f.at, 14., 0., How::Unknown);
                    // (with a locked camera the key does nothing)
                    if far(a.at, (self.team)(0, a.t)) < 90. {
                        consider((self.team)(0, f.t), 1.5, 0., How::With(0));
                    }
                    continue;
                }
                let switched = self.locks.iter().rev().find(|l| **l > a.t && **l < f.t);
                if let Some(l) = switched {
                    consider((self.team)(0, f.t), 0.7, 0., How::Put(0, f.t));
                    let g = sub(e(f.t), e(*l));
                    consider(held(add((self.team)(0, *l), g, edge.speed)), 0.7, loose(g), How::Put(0, *l));
                }
                consider(held(add(a.at, gone, edge.speed)), 0., loose(gone), How::Pushed);
                consider(f.at, 14., 0., How::Unknown);
                // (somebody who follows does not go to the edge)
                let went = if busy(push, a.t, f.t) > 0.15 { 5. } else { 0. };
                for who in 0..5 {
                    if far(a.at, (self.team)(who, a.t)) < 90. {
                        consider((self.team)(who, f.t), went + if who == 0 { 0.7 } else { 4. }, 0., How::With(who));
                    }
                }
                while at > lowest && (at - 1) as f64 * GRID >= a.t {
                    at -= 1;
                    let Some((team, mini)) = grid.0.get(at) else { continue };
                    let e = |k: usize| push[(k * EACH).min(push.len() - 1)];
                    let g = sub(at_f, e(at));
                    // most press it once they have seen enough: when the mouse has left the edge
                    let left = far(e(at), e(at.saturating_sub(8))) > 0.05 && far(e(at + 1), e(at)) == 0.;
                    let slack = loose(g);
                    let mut one = |p: At, extra: f64, loose: f64, how: How| {
                        let c = extra + far(held(add(p, g, edge.speed)), f.at).powi(2) / (2. * (900. + loose * loose));
                        if c < put.0 {
                            put = (c, how);
                        }
                    };
                    let t = at as f64 * GRID;
                    for (who, p) in team.iter().enumerate().filter(|w| t < self.since[(w.0 > 0) as usize]) {
                        one(*p, if left { 0. } else { 0.7 } + if who == 0 { 4. } else { 7. }, slack, How::Put(who, t));
                    }
                    if let Some(p) = mini {
                        one(*p, 4., 60. + slack, How::Minimap(t));
                    }
                }
                if base + put.0 < best.0 {
                    best = (base + put.0, Some((j, put.1)));
                }
            }
            cost.push(best);
        }
        let n = fixes.len();
        let last = (0..n).rev().take(8).min_by(|a, b| (cost[*a].0 + (n - a) as f64 * SKIP).total_cmp(&(cost[*b].0 + (n - b) as f64 * SKIP)));
        let mut out = vec![];
        let mut at = last;
        while let Some(i) = at {
            at = cost[i].1.map(|(j, how)| {
                out.push((j, i, how));
                j
            });
        }
        out.reverse();
        (last.map_or(0., |i| cost[i].0 + (n - i) as f64 * SKIP), out)
    }
    async fn path(&self, fixes: &[Fix], ways: &[(usize, usize, How)], push: &[At], edge: &Edge) -> (Vec<Option<At>>, Vec<Sure>, Vec<f64>) {
        let e = |t: f64| along(push, t);
        let mut out = vec![None; self.mouse.len()];
        let mut sure = vec![Sure::No; self.mouse.len()];
        let mut off = vec![];
        let Some(first) = ways.first() else { return (out, sure, off) };
        // where each fix says it was, evened out with those before and after between which it only stood or was pushed
        let far_off = 1e6;
        let mut kept: Vec<(At, f64, At, f64, f64)> = vec![(fixes[first.0].at, 900., fixes[first.0].at, far_off, 0.)];
        for (j, i, how) in ways {
            let (a, f) = (&fixes[*j], &fixes[*i]);
            let was = kept[kept.len() - 1];
            let loose = |g: At| (0.04 * edge.speed * far(g, [0.; 2])).powi(2);
            let (p, var, carries) = match how {
                How::Pushed => {
                    let g = sub(e(f.t), e(a.t));
                    let q = 20. * (f.t - a.t) + loose(g);
                    (held(add(was.0, g, edge.speed)), was.1 + q, was.1 / (was.1 + q))
                }
                How::With(who) => ((self.team)(*who, f.t), 100., 0.),
                How::Put(who, t) => {
                    let g = sub(e(f.t), e(*t));
                    (held(add((self.team)(*who, *t), g, edge.speed)), 400. + loose(g), 0.)
                }
                How::Minimap(_) | How::Unknown => (f.at, far_off, 0.),
            };
            if *how != How::Unknown {
                off.push(far(p, f.at));
            }
            let k = var / (var + 900.);
            kept.push((add(p, sub(f.at, p), k), var * (1. - k), p, var, carries));
        }
        let mut even: Vec<At> = kept.iter().map(|k| k.0).collect();
        for i in (1..kept.len()).rev() {
            even[i - 1] = add(even[i - 1], sub(even[i], kept[i].2), kept[i].4);
        }
        // (who plays with a locked camera has the champion under it at nearly every click)
        let locked = ways.iter().filter(|w| far(fixes[w.1].at, (self.team)(0, fixes[w.1].t)) < 90.).count() * 10 > ways.len() * 9;
        for (n, (j, i, how)) in ways.iter().enumerate() {
            rest().await;
            let (a, f) = (fixes[*j].t, fixes[*i].t);
            let (from, to) = (even[n], even[n + 1]);
            let mut put: Vec<(f64, f64, usize)> = match how {
                How::Put(who, t) => vec![(*t, *t, *who)],
                _ => vec![],
            };
            let saved = self.keys[..self.keys.partition_point(|k| k.from < f)].iter().rev().take(20).filter(|k| k.to > a);
            let mut saved: Vec<_> = saved.map(|k| (k.from, k.to, k.who)).collect();
            saved.reverse();
            if !saved.is_empty() && !matches!(how, How::With(_)) {
                put = saved;
            }
            let known = [0, 1].map(|i| a >= self.since[i]);
            let told = match how {
                How::Unknown => Sure::No,
                _ if !edge.known && busy(push, a, f) > 0.1 => Sure::No,
                // every key is known, so nothing else can have moved it
                _ if known[0] && known[1] => Sure::Yes,
                // without them a key may have been pressed in any longer while: the bounds are from made-up games (`examples/made_up.rs`), where what
                // is called sure is wrong 1 to 2 % of the time, a guess about 5 %, and all that is left out 15 to 80 %
                How::With(0) if locked && f - a < 8. => Sure::Yes,
                How::With(0) if f - a < 1. && busy(push, a, f) < 0.15 => Sure::Yes,
                How::Pushed if f - a < 3. => Sure::Yes,
                How::Pushed if f - a < 4. => Sure::Guess,
                _ => Sure::No,
            };
            // the stretch after the last key ends at the next fix: what is missing there is spread over it
            let begins = put.last().map_or(a, |p| p.1.min(f));
            let start = put.last().map_or(from, |p| (self.team)(p.2, begins));
            let whole = held(add(start, sub(e(f), e(begins)), edge.speed));
            let miss = sub(to, whole);
            for (s, slot) in out.iter_mut().enumerate().take((f / STEP) as usize + 1).skip((a / STEP).max(0.) as usize) {
                let t = s as f64 * STEP;
                sure[s] = told;
                let part = ((t - begins) / (f - begins).max(1e-6)).clamp(0., 1.);
                *slot = Some(match how {
                    How::With(who) => add((self.team)(*who, t), sub(to, (self.team)(*who, f)), 0.),
                    How::Minimap(at) if t >= *at => add(to, sub(e(t), e(f)), edge.speed),
                    How::Unknown if put.is_empty() && part > 0.5 => add(to, sub(e(t), e(f)), edge.speed),
                    How::Minimap(_) | How::Unknown if put.is_empty() => held(add(from, sub(e(t), e(a)), edge.speed)),
                    _ if t >= begins => add(held(add(start, sub(e(t), e(begins)), edge.speed)), miss, part),
                    _ => match put.iter().rev().find(|p| p.0 <= t) {
                        Some(p) if t < p.1 => (self.team)(p.2, t),
                        Some(p) => held(add((self.team)(p.2, p.1), sub(e(t), e(p.1)), edge.speed)),
                        None => held(add(from, sub(e(t), e(a)), edge.speed)),
                    },
                });
            }
        }
        steady(&mut sure);
        (out, sure, off)
    }
}
/// No view that comes for a moment, and none that goes for one.
fn steady(sure: &mut [Sure]) {
    for (gone, least) in [(true, 0.7), (false, 3.)] {
        let mut from = 0;
        while from < sure.len() {
            let no = sure[from] == Sure::No;
            let to = sure[from..].iter().position(|s| (*s == Sure::No) != no).map_or(sure.len(), |n| from + n);
            if no == gone && ((to - from) as f64) * STEP < least && (!gone || (from > 0 && to < sure.len())) {
                sure[from..to].fill(if gone { Sure::Guess } else { Sure::No });
            }
            from = to;
        }
    }
}
