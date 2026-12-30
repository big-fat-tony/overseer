//! "My view": the recording and the replay put together, so that the camera goes where the player's own did.
use crate::format::{Action, Setting, Why};
use crate::pieces::{rest, Pieces};
use crate::view::{Fix, Key, Known, Order, Seen, Sure, View, STEP};
use crate::{Spot, Track};
use std::rc::Rc;

type At = [f64; 2];
/// The places of `Game` are so far apart, in seconds.
pub const EVERY: f64 = 0.1;

/// What the replay says.
pub struct Game {
    /// Where the player sent their champion, and when, in seconds.
    pub orders: Vec<Order>,
    /// Every `EVERY`: the player and the four others of their team, in the order of the game.
    pub places: Vec<[At; 5]>,
    pub ground: Box<dyn Fn(At) -> f64>,
}
impl Game {
    pub fn place(&self, who: usize, t: f64) -> At {
        let Some(last) = self.places.len().checked_sub(1) else { return [0.; 2] };
        let k = (t / EVERY).clamp(0., last as f64);
        let (a, b, f) = (self.places[k as usize][who], self.places[(k as usize + 1).min(last)][who], k.fract());
        // (nobody walks so far in that time: it was a jump)
        if (a[0] - b[0]).hypot(a[1] - b[1]) > 200. { a } else { [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])] }
    }
}
/// Where the camera stood.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: At,
    pub distance: f64,
    /// It fits the clicks, but no saved key says so.
    pub guess: bool,
}
pub struct Mine {
    view: View,
    keys: bool,
    clicks: usize,
    /// By time, in milliseconds of the replay: the orders that came from a click on the ground.
    clicked: Vec<(f64, At)>,
    speed: Option<i32>,
}
/// A click and its order are no further apart than this: the champion also gets orders without one, as it runs after its target.
const SAME: f64 = 150.;

/// The minimap at its largest, as parts of the height of the screen: where the map begins and ends (left, top, right, bottom), from the right and the
/// lower edge. Measured in pictures of the game; how it shrinks with its setting is not known, so only the largest is read.
const MINIMAP: [f64; 4] = [0.3688, 0.3650, 0.0162, 0.0217];
const LARGEST: i32 = 30_000;
const MAP: f64 = 14_800.;
/// All of it, with its frame.
const CORNER: f64 = 0.39;
/// A delay in most games: that long after the click its order is in the replay.
const USUAL_DELAY: f64 = 0.07;

impl Mine {
    /// `hint`: units a second at the edge, from another recording with the same scroll speed. Err: why there is none, in a few words.
    pub fn of(track: Rc<Track>, game: Game, hint: Option<f64>) -> Pieces<Result<Mine, &'static str>> {
        Pieces::new(async move { Mine::find(&track, &game, hint).await })
    }
    async fn find(track: &Track, game: &Game, hint: Option<f64>) -> Result<Mine, &'static str> {
        if game.orders.is_empty() {
            return Err("this replay has no clicks in it: it was decoded by an older version");
        }
        let n = (game.places.len() as f64 * EVERY / STEP) as usize;
        let mut spots: Vec<Result<Spot, Option<Why>>> = Vec::with_capacity(n);
        for i in 0..n {
            if i % 1000 == 0 {
                rest().await;
            }
            spots.push(track.at((i as f64 * STEP * 1000.) as u32));
        }
        let Some(first) = spots.iter().flatten().next().map(|s| s.window) else { return Err("the recording has no place of the mouse") };
        let (w, h) = (f64::from(first.w.max(1)), f64::from(first.h.max(1)));
        let middle = Some([w as f32 / 2., h as f32 / 2.]);
        let one = |s: &Result<Spot, Option<Why>>| match s {
            Ok(s) => Some([s.x * w as f32 / s.window.w.max(1) as f32, s.y * h as f32 / s.window.h.max(1) as f32]),
            // (it went out over the edge, and so it pushes on)
            Err(Some(Why::Outside)) => None,
            // (nothing pushes)
            Err(_) => middle,
        };
        let mouse: Vec<Option<[f32; 2]>> = spots.iter().map(one).collect();
        let left = track.setting(Setting::MinimapFlipped).is_some_and(|v| v > 0);
        let large = track.setting(Setting::MinimapScale) == Some(LARGEST);
        // from the corner of the minimap, in heights of the screen
        let corner = move |c: At| [if left { c[0] } else { w - c[0] } / h, (h - c[1]) / h];
        let covered = move |c: At| corner(c).iter().all(|v| *v < CORNER);
        let minimap = move |c: At| {
            let [x, y] = corner(c);
            let [l, t, r, b] = MINIMAP;
            // (on the left the picture is the same, only its frame is on the other side)
            let along = if left { (x - r) / (l - r) } else { (l - x) / (l - r) };
            let up = (y - b) / (t - b);
            (large && (0. ..=1.).contains(&along) && (0. ..=1.).contains(&up)).then_some([along * MAP, up * MAP])
        };
        let locks: Vec<f64> = track.presses().iter().filter(|p| p.2 == Action::Lock).map(|p| f64::from(p.0) / 1000.).collect();
        let since = |a: Action| track.watched(a).map_or(f64::INFINITY, |t| f64::from(t) / 1000.);
        let mates = [Action::Ally1, Action::Ally2, Action::Ally3, Action::Ally4];
        let since = [since(Action::Centre).max(since(Action::SelectSelf)), mates.iter().map(|a| since(*a)).fold(0., f64::max)];
        let raw: Vec<Press> = track.presses().iter().filter_map(Press::of).collect();
        let all: Vec<Key> = raw.iter().map(|p| Key { from: p.from, to: p.to, who: p.key }).collect();
        let early = |who: usize, t: f64| game.place(who, t);
        let known = Known {
            mouse: &mouse,
            screen: [w, h],
            minimap: &minimap,
            covered: &covered,
            orders: &game.orders,
            team: &early,
            ground: &game.ground,
            keys: &all,
            since,
            locks: &locks,
            speed: hint,
        };
        let seen = known.seen().await;
        // the clocks may differ: what the player saw was there a little later or earlier in the replay
        let late = seen.delay - USUAL_DELAY;
        let team = |who: usize, t: f64| game.place(who, t + late);
        let keys = meaning(&raw, &seen, &team).await;
        let known = Known { team: &team, keys: &keys, ..known };
        let mut view = known.view(seen).await.ok_or("too few clicks agree on where the camera was")?;
        for (s, spot) in view.sure.iter_mut().zip(&spots) {
            if !matches!(spot, Ok(_) | Err(Some(Why::Outside))) {
                *s = Sure::No;
            }
        }
        let (delay, path) = (view.seen.delay, &view.path);
        let fits = |o: &&Order| {
            let i = ((o.t - delay) / STEP).max(0.) as usize;
            let seen = path.get(i).copied().flatten().filter(|_| view.sure[i] != Sure::No);
            seen.zip(known.camera(o, delay, view.seen.distance(o.t))).is_some_and(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < SAME)
        };
        let clicked = game.orders.iter().filter(fits).map(|o| (o.t * 1000., o.at)).collect();
        Ok(Mine { view, clicked, keys: since[0].is_finite(), clicks: game.orders.len(), speed: track.setting(Setting::ScrollSpeed) })
    }
    /// What the player saw at this time of the replay, in milliseconds. None: not known.
    pub fn at(&self, t: f64) -> Option<Place> {
        let t = self.mouse_time(t) / 1000.;
        let i = (t >= 0.).then_some(t / STEP)?;
        let sure = *self.view.sure.get(i as usize)?;
        let a = self.view.path[i as usize].filter(|_| sure != Sure::No)?;
        let b = self.view.path.get(i as usize + 1).copied().flatten().unwrap_or(a);
        let k = if (a[0] - b[0]).hypot(a[1] - b[1]) > 300. { 0. } else { i.fract() };
        Some(Place { at: [a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])], distance: self.view.seen.distance(t), guess: sure == Sure::Guess })
    }
    /// When the mouse was where it belongs to this time of the replay: a click and its order come together.
    pub fn mouse_time(&self, t: f64) -> f64 {
        t - self.view.seen.delay * 1000.
    }
    /// Where the player clicked on the ground in the `long` milliseconds up to `t`: (when, where). A click on the minimap or on the bars is none.
    pub fn clicked(&self, t: f64, long: f64) -> impl Iterator<Item = (f64, At)> + '_ {
        let from = self.clicked.partition_point(|c| c.0 <= t - long);
        self.clicked[from..].iter().take_while(move |c| c.0 <= t).copied()
    }
    /// (the setting, units a second), if this recording says so: for the next one.
    pub fn learned(&self) -> Option<(i32, f64)> {
        self.view.edge.known.then_some((self.speed?, self.view.edge.speed))
    }
    /// How well it all fits, for the player to read out: (what, how much).
    pub fn check(&self) -> Vec<(&'static str, String)> {
        let v = &self.view;
        let mut off = v.off.clone();
        off.sort_by(f64::total_cmp);
        let part = |p: usize| off.get(off.len().saturating_sub(1) * p / 100).copied().unwrap_or(0.);
        let shown = v.sure.iter().filter(|s| **s != Sure::No).count();
        let share = |n: usize, of: usize| 100 * n / of.max(1);
        let guess = v.sure.iter().filter(|s| **s == Sure::Guess).count();
        let zoom: Vec<String> = v.seen.zoom.iter().map(|z| format!("{:.0}", z.1)).collect();
        vec![
            ("Clicks that fit", format!("{} of {} ({} %)", v.off.len(), self.clicks, share(v.off.len(), self.clicks))),
            ("Off by, half of them and 95 %", format!("{:.0} and {:.0} units", part(50), part(95))),
            ("Click to replay", format!("{:.0} ms", v.seen.delay * 1000.)),
            ("Camera distance", zoom.join(", ")),
            ("Speed at the edge", if v.edge.known { format!("{:.0} units a second", v.edge.speed) } else { "not known yet".into() }),
            ("Camera keys", if self.keys { "saved" } else { "not saved" }.into()),
            ("Your view is known", format!("{} % of the game, {} % of it guessed", share(shown, v.sure.len()), share(guess, shown))),
        ]
    }
}

/// A key as it was saved: 0 the one for the own champion, 1 to 4 the teammates' in the order of the keys, 5 select oneself.
#[derive(Clone, Copy, Debug)]
struct Press {
    from: f64,
    to: f64,
    key: usize,
}
const OWN: usize = 5;
impl Press {
    fn of((from, to, a): &(u32, u32, Action)) -> Option<Press> {
        let key = match a {
            Action::Centre => 0,
            Action::Ally1 => 1,
            Action::Ally2 => 2,
            Action::Ally3 => 3,
            Action::Ally4 => 4,
            Action::SelectSelf => OWN,
            Action::Lock => return None,
        };
        Some(Press { from: f64::from(*from) / 1000., to: f64::from(*to) / 1000., key })
    }
}
/// Which presses move the camera, and to whom. The one for the own champion always does. A teammate's or the own portrait's does when held or pressed
/// twice; whether a single press does too, and which key is whose, the clicks right after it say.
async fn meaning(raw: &[Press], seen: &Seen, team: &dyn Fn(usize, f64) -> At) -> Vec<Key> {
    const HELD: f64 = 0.25;
    const TWICE: f64 = 0.4;
    const FAR: f64 = 600.;
    let after = |i: usize| -> Option<&Fix> {
        let p = &raw[i];
        let f = seen.fixes.get(seen.fixes.partition_point(|f| f.t < p.to))?;
        (f.t < p.to + 1.5 && raw.get(i + 1).is_none_or(|n| n.from > f.t)).then_some(f)
    };
    let off = |i: usize, who: usize| {
        let (f, p) = (after(i)?, team(who, raw[i].to));
        Some((f.at[0] - p[0]).hypot(f.at[1] - p[1]).min(FAR))
    };
    // whose the keys are: as in the game's own order, unless the clicks say something else
    let mut best = (f64::MAX, [1, 2, 3, 4]);
    for a in 1..=4 {
        for b in (1..=4).filter(|b| *b != a) {
            for c in (1..=4).filter(|c| ![a, b].contains(c)) {
                rest().await;
                let whose = [a, b, c, 10 - a - b - c];
                let sum: f64 = (0..raw.len()).filter(|i| (1..OWN).contains(&raw[*i].key)).filter_map(|i| off(i, whose[raw[i].key - 1])).sum();
                let sum = sum + if whose == [1, 2, 3, 4] { 0. } else { 2. * FAR };
                if sum < best.0 {
                    best = (sum, whose);
                }
            }
        }
    }
    let who = |p: &Press| if p.key == 0 || p.key == OWN { 0 } else { best.1[p.key - 1] };
    let twice = |i: usize| i > 0 && raw[..i].iter().rev().take(3).any(|q| q.key == raw[i].key && raw[i].from - q.from < TWICE);
    let single: Vec<usize> = (0..raw.len()).filter(|i| raw[*i].key != 0 && !twice(*i) && raw[*i].to - raw[*i].from < HELD).collect();
    let mut hits: Vec<f64> = single.iter().filter_map(|i| off(*i, who(&raw[*i]))).collect();
    hits.sort_by(f64::total_cmp);
    let one_is_enough = hits.len() >= 3 && hits[hits.len() / 2] < 200.;
    let moves = |i: &usize| raw[*i].key == 0 || one_is_enough || !single.contains(i);
    (0..raw.len()).filter(moves).map(|i| Key { from: raw[i].from, to: raw[i].to, who: who(&raw[i]) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{block, head, Key as Saved, Record, Sample, Tick, Window};
    use crate::view::under;

    const W: Window = Window { x: 0, y: 0, w: 1920, h: 1080, dpi: 96 };
    const SPEED: f64 = 2600.;
    const LATE: f64 = 0.12;
    /// Everybody walks in a circle, each in their own corner.
    fn place(who: usize, t: f64) -> At {
        let c = [[7000., 7000.], [3000., 11_000.], [11_000., 3000.], [4000., 4000.], [10_500., 10_500.]][who];
        [c[0] + 900. * (t / 9.).cos(), c[1] + 900. * (t / 9.).sin()]
    }
    /// Every 10 s: a push at the right edge, a click from there, the key for the own champion; then the key of a teammate, whose is `whose`, held, and
    /// back. In between a click every 0.4 s, at places that go round on the screen.
    fn made(keys: bool, whose: usize, wrong: bool) -> (Vec<u8>, Vec<Order>, Vec<At>) {
        let (mut cam, mut path, mut orders, mut moves, mut saved) = (place(0, 0.), vec![], vec![], vec![], vec![]);
        for i in 0..24_000u32 {
            let t = f64::from(i) * STEP;
            let (part, k) = (i % 1000, f64::from(i) / 40.);
            let mut at = [960. + 500. * (0.4 * k).cos(), 480. + 300. * (0.9 * k).sin()].map(f64::round);
            if (300..330).contains(&part) {
                at = [1919., 500.];
                cam[0] += SPEED * STEP;
            }
            let mut key = |from: u32, to: u32, action: Action, who: usize| {
                if part == from || part == to {
                    saved.push(Record::Key(Saved { t: i * 10, action, down: part == from }));
                }
                if (from..to).contains(&part) {
                    cam = place(who, t);
                }
            };
            key(450, 455, Action::Centre, 0);
            key(600, 700, Action::Ally1, whose);
            key(720, 725, Action::Centre, 0);
            moves.push(Sample { t: i * 10, x: at[0] as i32, y: at[1] as i32 });
            path.push(cam);
            if i % 40 == 20 && !(290..330).contains(&part) {
                let by = under(at, [1920., 1080.], 2100., 0.);
                let off = if wrong { 900. * (k * k).sin() } else { 0. };
                orders.push(Order { t: t + LATE, at: [cam[0] + by[0] + off, cam[1] + by[1] - 1.3 * off] });
            }
        }
        let mut all = vec![Record::Run(1), Record::Window(0, W)];
        all.extend((0..240).map(|s| Record::Tick(Tick { t: s * 1000, game_ms: s * 1000, took: 3 })));
        all.push(Record::Moves(moves));
        if keys {
            all.push(Record::Settings(vec![(Setting::ScrollSpeed, 5000)]));
            all.push(Record::Watched(0, crate::format::ACTIONS.to_vec()));
            all.extend(saved);
        }
        ([head(), block(&all)].concat(), orders, path)
    }
    fn mine(m: &(Vec<u8>, Vec<Order>, Vec<At>)) -> Result<Mine, &'static str> {
        let places = (0..2400).map(|i| std::array::from_fn(|w| place(w, f64::from(i) * EVERY))).collect();
        Mine::of(Track::read(&m.0).unwrap().into(), Game { orders: m.1.clone(), places, ground: Box::new(|_| 0.) }, None).now()
    }
    /// (share of the time that is shown, share of that which is off by more than 150 units), in per cent.
    fn wrong(m: &Mine, path: &[At]) -> [usize; 2] {
        let all: Vec<f64> = (100..23_500).step_by(7).filter_map(|i| m.at(f64::from(i) * 10. + LATE * 1000.).map(|p| (p.at[0] - path[i as usize][0]).hypot(p.at[1] - path[i as usize][1]))).collect();
        [all.len() * 100 / 3343, all.iter().filter(|e| **e > 150.).count() * 100 / all.len().max(1)]
    }
    #[test]
    fn goes_where_the_camera_went() {
        let made = made(true, 1, false);
        let m = mine(&made).unwrap();
        let [shown, off] = wrong(&m, &made.2);
        assert!(shown > 95 && off < 3, "{shown} % shown, {off} % of it wrong: {:?}", m.check());
        let (setting, speed) = m.learned().unwrap();
        assert!(setting == 5000 && (speed / SPEED - 1.).abs() < 0.05, "{speed}");
        assert!((m.view.seen.delay - LATE).abs() < 0.02 && (m.view.seen.distance(9.) - 2100.).abs() < 40., "{:?}", m.check());
        assert_eq!(m.at(-50.), None);
    }
    #[test]
    fn an_order_away_from_the_mouse_was_no_click() {
        let mut made = made(true, 1, false);
        // (as where a target runs to)
        made.1.iter_mut().skip(7).step_by(20).for_each(|o| o.at[0] += 700.);
        let m = mine(&made).unwrap();
        let clicks: Vec<_> = m.clicked(240_000., 240_000.).collect();
        let far = |c: &(f64, At)| made.1.iter().skip(7).step_by(20).any(|o| o.t * 1000. == c.0);
        assert!(clicks.len() > made.1.len() * 85 / 100 && !clicks.iter().any(far), "{} of {}", clicks.len(), made.1.len());
        let t = clicks[9].0;
        assert_eq!(m.clicked(t, 500.).last(), Some(clicks[9]));
        assert!(m.clicked(t - 1., 300.).all(|c| c.0 < t && c.0 > t - 301.));
    }
    #[test]
    fn learns_whose_key_it_is() {
        let made = made(true, 3, false);
        let [shown, off] = wrong(&mine(&made).unwrap(), &made.2);
        assert!(shown > 95 && off < 3, "{shown} % shown, {off} % of it wrong");
    }
    #[test]
    fn without_keys_little_is_wrong_and_guesses_are_marked() {
        let made = made(false, 1, false);
        let m = mine(&made).unwrap();
        let [shown, off] = wrong(&m, &made.2);
        assert!(shown > 40 && off < 6, "{shown} % shown, {off} % of it wrong");
        assert!((0..2350).any(|i| m.at(f64::from(i) * 100.).is_some_and(|p| p.guess)));
    }
    #[test]
    fn says_so_when_the_clicks_disagree() {
        assert!(mine(&made(true, 1, true)).is_err());
        let mut none = made(true, 1, false);
        none.1.clear();
        assert!(mine(&none).is_err());
    }
}
