//! Made-up cameras over what a player really ordered: how well does `view` find them again?
//! With SAVE=PATH the first game, played as usual, is only written: PATH.mouse, a recording as Overseer saves it, and PATH.json, where the camera was
//! every tenth of a second, PATH.orders.json, the orders that were clicked.
//! made_up FILE...   ("o TIME X Y": an order; "p X Y X Y ...": oneself and the four others, ten times a second)
use ovr_mouse::view::*;

/// All at once.
fn now<T>(work: impl std::future::Future<Output = T>) -> T {
    let mut work = std::pin::pin!(work);
    loop {
        if let std::task::Poll::Ready(x) = work.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
            return x;
        }
    }
}
struct Rng(u64);
impl Rng {
    fn n(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn of(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.n()
    }
}
struct Game {
    orders: Vec<Order>,
    at: Vec<[At; 5]>,
}
fn read(file: &str) -> Game {
    let mut g = Game { orders: vec![], at: vec![] };
    for l in std::fs::read_to_string(file).unwrap().lines() {
        let v: Vec<f64> = l[2..].split(' ').map(|x| x.parse().unwrap()).collect();
        if l.starts_with('o') {
            g.orders.push(Order { t: v[0], at: [v[1], v[2]] });
        } else {
            g.at.push(std::array::from_fn(|i| [v[2 * i], v[2 * i + 1]]));
        }
    }
    g
}
fn far(a: At, b: At) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
impl Game {
    fn who(&self, i: usize, t: f64) -> At {
        let k = (t * 10.).clamp(0., self.at.len() as f64 - 1.001);
        let (a, b, f) = (self.at[k as usize][i], self.at[k as usize + 1][i], k.fract());
        if far(a, b) > 200. { a } else { [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])] }
    }
}
fn ground(p: At) -> f64 {
    // (the page has the map's real one, which is nearly even)
    if std::env::var_os("SAVE").is_some() {
        return 0.;
    }
    45. * (p[0] / 700.).sin() + 35. * (p[1] / 900.).cos()
}
const SCREEN: [f64; 2] = [2560., 1440.];
const MINI: f64 = 340.;
fn minimap(c: At) -> Option<At> {
    let [x, y] = [c[0] - (SCREEN[0] - MINI), c[1] - (SCREEN[1] - MINI)];
    (x >= 0. && y >= 0.).then_some([x / MINI * 14_800., 14_800. - y / MINI * 14_800.])
}
fn on_minimap(p: At) -> At {
    [SCREEN[0] - MINI + p[0] / 14_800. * MINI, SCREEN[1] - p[1] / 14_800. * MINI]
}
fn covered(c: At) -> bool {
    c[1] > SCREEN[1] - 190. && (c[0] - SCREEN[0] / 2.).abs() < 560.
}
/// Where a place on the map is on the screen.
fn on_screen(p: At, cam: At, d: f64) -> Option<At> {
    let up = ground(p) - ground(cam);
    let mut c = [SCREEN[0] / 2., SCREEN[1] / 2.];
    for _ in 0..25 {
        let at = |c: At| under(c, SCREEN, d, up);
        let (a, x, y) = (at(c), at([c[0] + 1., c[1]]), at([c[0], c[1] + 1.]));
        let r = [p[0] - cam[0] - a[0], p[1] - cam[1] - a[1]];
        let j = [[x[0] - a[0], y[0] - a[0]], [x[1] - a[1], y[1] - a[1]]];
        let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
        let by = [(r[0] * j[1][1] - r[1] * j[0][1]) / det, (r[1] * j[0][0] - r[0] * j[1][0]) / det];
        c = [c[0] + by[0].clamp(-300., 300.), c[1] + by[1].clamp(-300., 300.)];
        if c[1] < -300. || c[1] > 3000. || c[0].abs() > 5000. {
            return None;
        }
    }
    ((0. ..SCREEN[0]).contains(&c[0]) && (0. ..SCREEN[1]).contains(&c[1])).then_some(c)
}
#[derive(Clone, Copy)]
struct Way {
    locked: bool,
    /// Seconds between two moves of the camera, and how long one at the edge takes.
    every: f64,
    long: (f64, f64),
    /// Shares: edge, a look at a teammate, minimap click, dragging; the rest is the key for oneself without need.
    share: [f64; 4],
    /// Share of keys that are held.
    hold: f64,
    /// Share of ways back with the key; else over the edge.
    back: f64,
    /// Seconds between clicks at least.
    clicks: f64,
    clock: f64,
    wrong: f64,
    speed: f64,
    ease: f64,
    /// From when on it is zoomed in.
    nearer: f64,
}
#[derive(Default)]
struct Made {
    cam: Vec<At>,
    mouse: Vec<Option<[f32; 2]>>,
    orders: Vec<Order>,
    keys: Vec<Key>,
    scrolls: Vec<(f64, f64)>,
    /// What moved it last: own key, mate, edge, minimap or pulled.
    why: Vec<u8>,
}
fn edge_place(d: At) -> At {
    let one = |v: f64, size: f64| if v < 0. { 0. } else if v > 0. { size - 1. } else { size / 2. };
    [one(d[0], SCREEN[0]), one(-d[1], SCREEN[1])]
}
fn make(g: &Game, w: &Way, end: f64, seed: u64) -> Made {
    let mut r = Rng(seed);
    (0..20).for_each(|_| _ = r.n());
    const D: f64 = 0.005;
    let delay = 0.07;
    let mut out = Made::default();
    let (mut cam, mut c, mut v) = (g.who(0, 0.), [1280., 700.], [0.; 2]);
    let (mut next, mut last) = (0, 0u8);
    let mut busy: Option<(f64, f64, At)> = None;
    let (mut after, mut key, mut mini, mut drag) = (None::<f64>, None::<Key>, None::<(f64, At)>, None::<(f64, At)>);
    let (mut then, mut lost, mut last_click, mut way_back) = (20., 0., 0., None::<(At, f64)>);
    for s in 0..(end / D) as usize {
        let t = s as f64 * D;
        let dist = if t > w.nearer { 1550. } else { 2050. };
        if !w.locked && busy.is_none() && key.is_none() && mini.is_none() && drag.is_none() {
            let me = g.who(0, t);
            lost = if (cam[0] - me[0]).hypot((cam[1] - me[1]) * 1.4) > 1100. { lost + D } else { 0. };
            let mut press = |who: usize, r: &mut Rng| {
                let long = if r.n() < w.hold { r.of(0.4, 2.5) } else { r.of(0.05, 0.12) };
                key = Some(Key { from: t, to: t + long, who });
                long
            };
            if let Some(at) = after {
                if t >= at {
                    after = None;
                    match way_back.take().filter(|_| r.n() > w.back) {
                        Some((d, long)) => busy = Some((t + 0.12, t + 0.12 + long, edge_place([-d[0], -d[1]]))),
                        None => _ = press(0, &mut r),
                    }
                }
            } else if lost > 0.4 {
                press(0, &mut r);
                lost = 0.;
            } else if t > then {
                then = t + w.every * r.of(0.5, 1.5);
                let x = r.n();
                let [edge, mate, map, pull] = w.share;
                if x < edge {
                    let (a, long) = (r.of(0., std::f64::consts::TAU), r.of(w.long.0, w.long.1));
                    let d = [a.cos(), a.sin()].map(|v| if v.abs() < 0.35 { 0. } else { v });
                    busy = Some((t + 0.12, t + 0.12 + long, edge_place(d)));
                    way_back = Some((d, long));
                    after = Some(t + 0.12 + long + r.of(0.15, 1.2));
                } else if x < edge + mate {
                    let who = 1 + (r.n() * 4.) as usize % 4;
                    let long = press(who, &mut r);
                    after = Some(t + long + r.of(0.5, 2.5));
                } else if x < edge + mate + map {
                    let p = g.who((r.n() * 5.) as usize % 5, t);
                    let p = [p[0] + r.of(-900., 900.), p[1] + r.of(-900., 900.)].map(|v| v.clamp(400., 14_000.));
                    mini = Some((t + 0.25, on_minimap(p)));
                    after = Some(t + r.of(1., 3.));
                } else if x < edge + mate + map + pull {
                    drag = Some((t + 0.4, [r.of(-900., 900.), r.of(-600., 600.)]));
                    after = Some(t + r.of(1., 3.));
                } else {
                    press(0, &mut r);
                }
            }
        }
        while next < g.orders.len() && g.orders[next].t - delay < t {
            next += 1;
        }
        let click = g.orders.get(next).filter(|o| o.t - last_click > w.clicks);
        let at_edge = c[0] < 60. || c[1] < 60. || c[0] > SCREEN[0] - 60. || c[1] > SCREEN[1] - 60.;
        let (mut to, mut left) = if at_edge { ([1280. + r.of(-200., 200.), 700.], 0.1) } else { ([c[0] + r.of(-3., 3.), c[1] + r.of(-3., 3.)], 0.05) };
        if let Some((from, till, place)) = busy {
            (to, left) = (place, (from - t).max(D));
            if t >= from && out.scrolls.last().is_none_or(|s| s.0 != from) {
                out.scrolls.push((from, till));
            }
            if t >= till {
                busy = None;
            }
        } else if let Some((at, place)) = mini {
            (to, left) = (place, at - t);
            if t >= at {
                last = 3;
                cam = minimap(place).unwrap_or(cam);
                mini = None;
            }
        } else if let Some((at, by)) = drag {
            (to, left) = ([1280. - by[0] * 0.5, 700. + by[1] * 0.5], at - t);
            cam = [cam[0] + by[0] * D / 0.4, cam[1] + by[1] * D / 0.4];
            last = 3;
            if t >= at {
                drag = None;
            }
        } else if let Some(o) = click.filter(|o| o.t - delay - t < 0.18) {
            let at = o.t - delay;
            if let Some(p) = on_screen(o.at, cam, dist).filter(|p| !covered(*p) && minimap(*p).is_none()) {
                (to, left) = (p, at - t);
                if at - t <= D {
                    last_click = t;
                    // (the replay says it in steps of the server)
                    let mut told = Order { t: o.t + r.of(-0.015, 0.015), at: o.at };
                    if r.n() < w.wrong {
                        let (a, f) = (r.of(0., std::f64::consts::TAU), r.of(60., 700.));
                        told.at = [o.at[0] + a.cos() * f, o.at[1] + a.sin() * f];
                    }
                    out.orders.push(told);
                }
            }
        }
        let k = (D / left.max(D)).min(1.);
        c = [0, 1].map(|i| (c[i] + (to[i] - c[i]) * k).clamp(0., SCREEN[i] - 1.));
        let one = |v: f64, size: f64| if v < 8. { -1. } else if v >= size - 8. { 1. } else { 0. };
        let dir = [one(c[0], SCREEN[0]), -one(c[1], SCREEN[1])];
        let e = if w.ease > 0. { 1. - (-D / w.ease).exp() } else { 1. };
        v = [0, 1].map(|i| v[i] + (dir[i] - v[i]) * e);
        cam = [0, 1].map(|i| cam[i] + v[i] * w.speed * D);
        if dir != [0.; 2] {
            last = 2;
        }
        if let Some(k) = key {
            last = (k.who > 0) as u8;
            cam = g.who(k.who, t);
            if t >= k.to {
                out.keys.push(Key { to: t, ..k });
                key = None;
            }
        }
        if w.locked {
            cam = g.who(0, t);
        }
        cam = [0, 1].map(|i| cam[i].clamp(MAP[0][i], MAP[1][i]));
        if s % 2 == 0 {
            out.cam.push(cam);
            out.why.push(last);
            out.mouse.push(Some(c.map(|v| v.round() as f32)));
        }
    }
    // the mouse's clock is wrong by so much
    let by = (w.clock / STEP).round() as i64;
    let old = out.mouse.clone();
    out.mouse.iter_mut().enumerate().for_each(|(i, m)| *m = old[(i as i64 + by).clamp(0, old.len() as i64 - 1) as usize]);
    out
}
fn part(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get((v.len().max(1) - 1) * (p * 100.) as usize / 100).copied().unwrap_or(f64::NAN)
}
fn save(path: &str, m: &Made, keys: bool) {
    use ovr_mouse::format::*;
    let w = Window { x: 0, y: 0, w: SCREEN[0] as u32, h: SCREEN[1] as u32, dpi: 96 };
    let ms = |t: f64| (t * 1000.).max(0.) as u32;
    // all that a real recording has, in ten-thousandths
    let settings = [30_000, 0, 3_300, w.w as i32 * 10_000, w.h as i32 * 10_000, 20_000, 0, 10_000, 20_000, 5_000];
    let mut all = vec![Record::Run(1), Record::Settings(SETTINGS.into_iter().zip(settings).collect()), Record::Window(0, w)];
    all.extend((0..m.mouse.len() as u32 / 100).map(|s| Record::Tick(Tick { t: s * 1000, game_ms: s * 1000, took: 3 })));
    let sample = |(i, p): (usize, &Option<[f32; 2]>)| p.map(|p| Sample { t: i as u32 * 10, x: p[0] as i32, y: p[1] as i32 });
    all.push(Record::Moves(m.mouse.iter().enumerate().filter_map(sample).collect()));
    if keys {
        all.push(Record::Watched(0, ACTIONS.to_vec()));
        let which = [Action::Centre, Action::Ally1, Action::Ally2, Action::Ally3, Action::Ally4];
        all.extend(m.keys.iter().flat_map(|k| [(k.from, true), (k.to, false)].map(|(t, down)| Record::Key(ovr_mouse::format::Key { t: ms(t), action: which[k.who], down }))));
    }
    std::fs::write(format!("{path}.mouse"), [head(), block(&all)].concat()).unwrap();
    // (only what this camera could click on: these belong into the game's file for a try on the page)
    let orders: Vec<String> = m.orders.iter().map(|o| format!("[{:.3},{},{}]", o.t, o.at[0], o.at[1])).collect();
    std::fs::write(format!("{path}.orders.json"), format!("[{}]", orders.join(","))).unwrap();
    let cam: Vec<String> = m.cam.iter().step_by(10).map(|c| format!("[{:.0},{:.0}]", c[0], c[1])).collect();
    std::fs::write(format!("{path}.json"), format!("[{}]", cam.join(","))).unwrap();
}
fn main() {
    let games: Vec<Game> = std::env::args().skip(1).map(|f| read(&f)).collect();
    let usual = Way { locked: false, every: 8., long: (0.3, 1.2), share: [0.45, 0.1, 0.1, 0.03], hold: 0.25, back: 0.7, clicks: 0., clock: 0., wrong: 0.12, speed: 3400., ease: 0., nearer: f64::MAX };
    if let Ok(path) = std::env::var("SAVE") {
        let m = make(&games[0], &usual, games[0].at.len() as f64 / 10., 23757);
        for (path, keys) in [(format!("{path}-keys"), true), (path, false)] {
            save(&path, &m, keys);
            // (the whole way once more, from the file)
            let track = ovr_mouse::Track::read(&std::fs::read(format!("{path}.mouse")).unwrap()).unwrap();
            let game = ovr_mouse::Game { orders: m.orders.clone(), places: games[0].at.clone(), ground: Box::new(ground) };
            let mine = ovr_mouse::Mine::of(track.into(), game, None).now().unwrap();
            let shown = (0..m.cam.len()).step_by(20).filter_map(|i| Some((i, far(mine.at(i as f64 * 10. + mine.mouse_time(0.).abs())?.at, m.cam[i]))));
            let mut off: Vec<f64> = shown.map(|x| x.1).collect();
            let over = 100 * off.iter().filter(|e| **e > 300.).count() / off.len().max(1);
            println!("{path}: off by {:.0}, 95 % {:.0}, over 300 {over} %; {:?}", part(&mut off, 0.5), part(&mut off, 0.95), mine.check());
        }
        return;
    }
    let edge = Way { every: 5., long: (1., 3.), share: [0.9, 0., 0.03, 0.], ..usual };
    let keys = Way { every: 4., share: [0.2, 0.4, 0.05, 0.], ..usual };
    let all = [
        ("locked", Way { locked: true, ..usual }),
        ("usual", usual),
        ("usual, clock 0.1 s off", Way { clock: 0.1, ..usual }),
        ("usual, click per 3 s", Way { clicks: 3., ..usual }),
        ("usual, click per 10 s", Way { clicks: 10., ..usual }),
        ("usual, edge eases 0.15 s", Way { ease: 0.15, ..usual }),
        ("usual, zoomed in after 700 s", Way { nearer: 700., ..usual }),
        ("much edge", edge),
        ("much edge, click per 3 s", Way { clicks: 3., ..edge }),
        ("much edge, click per 10 s", Way { clicks: 10., ..edge }),
        ("many keys", keys),
        ("many keys, click per 3 s", Way { clicks: 3., ..keys }),
    ];
    println!("error in units: half of the time, 95 %; ends of scrolls and the click after (half); found of own taps, own holds, mates; off by (half); made up; 2 s from a tap, a hold on (half, 95 %)");
    for (name, w) in all.into_iter().filter(|a| std::env::var("ONLY").map_or(true, |o| o == a.0)) {
        for (with, fast) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut e: [Vec<f64>; 6] = Default::default();
            let [err, ends, afters, off, near_tap, near_hold] = &mut e;
            let mut why = [0usize; 4];
            let (mut levels, mut took): ([Vec<f64>; 3], f64) = Default::default();
            let mut zooms = 0;
            let (mut found_of, mut made_up, mut told) = ([[0; 2]; 3], 0, String::new());
            for (n, g) in games.iter().enumerate() {
                let end = (g.at.len() as f64 / 10.).min(1200.);
                let m = make(g, &w, end, 7919 * (n as u64 + 3));
                let who = |i: usize, t: f64| g.who(i, t);
                let known = Known { mouse: &m.mouse, screen: SCREEN, minimap: &minimap, covered: &covered, orders: &m.orders, team: &who, ground: &ground, keys: if with { &m.keys } else { &[] }, since: [if with { 0. } else { f64::INFINITY }; 2], locks: &[], speed: fast.then_some(w.speed) };
                let at = std::time::Instant::now();
                let Some(v) = now(async { known.view(known.seen().await).await }) else {
                    println!("{name}: too few clicks agree");
                    continue;
                };
                took = at.elapsed().as_secs_f64();
                zooms = v.seen.zoom.len();
                told = format!("{:6.3} {:4.0} {:2.0} {:4.2} {:4.0}", v.seen.delay, v.seen.distance(60.), v.edge.wide, v.edge.ease, v.edge.speed);
                // (the path is by the mouse's clock)
                let wrong = |t: f64| {
                    let i = (t / STEP) as usize;
                    Some(far(v.path.get(((t - w.clock) / STEP).max(0.) as usize).copied().flatten()?, m.cam[i.min(m.cam.len() - 1)]))
                };
                for i in 0..(end * 20.) as usize {
                    let s = v.sure.get(((i as f64 / 20. - w.clock) / STEP).max(0.) as usize).map_or(0, |s| *s as usize);
                    levels[s].extend(wrong(i as f64 / 20.));
                }
                err.extend((0..(end * 20.) as usize).filter_map(|i| wrong(i as f64 / 20.)));
                for i in 0..(end * 20.) as usize {
                    if wrong(i as f64 / 20.).is_some_and(|e| e > 300.) { why[m.why[(i * 5).min(m.why.len() - 1)] as usize] += 1; }
                }
                for s in &m.scrolls {
                    ends.extend(wrong(s.1 - 0.02));
                    afters.extend(m.orders.iter().find(|o| o.t > s.1).and_then(|o| wrong(o.t)));
                }
                let found: Vec<(f64, usize)> = v.ways.iter().filter_map(|x| if let How::Put(who, t) = x.2 { Some((t + w.clock, who)) } else { None }).collect();
                let mut used = vec![false; found.len()];
                for k in &m.keys {
                    let i = (k.from / STEP) as usize;
                    let moved = i > 2 && far(m.cam[i - 1], m.cam[(i + 2).min(m.cam.len() - 1)]) > 100.;
                    let tapped = k.to - k.from < 0.25;
                    if tapped { &mut *near_tap } else { &mut *near_hold }.extend((0..40).filter_map(|i| wrong(k.from + i as f64 * 0.05)));
                    let hit = (0..found.len()).filter(|i| !used[*i] && found[*i].1 == k.who && found[*i].0 > k.from - 1.5 && found[*i].0 < k.to + 1.5).min_by(|a, b| (found[*a].0 - k.from).abs().total_cmp(&(found[*b].0 - k.from).abs()));
                    if let Some(i) = hit {
                        used[i] = true;
                    }
                    if moved {
                        let c = &mut found_of[if k.who > 0 { 2 } else { !tapped as usize }];
                        c[1] += 1;
                        c[0] += hit.is_some() as i32;
                        off.extend(hit.map(|i| if tapped { (found[i].0 - k.from).abs() } else { (k.from - found[i].0).max(found[i].0 - k.to).max(0.) }));
                    }
                }
                made_up += used.iter().filter(|u| !**u).count();
            }
            if !with && !fast && name.starts_with("usual") && !name.contains("off") { println!("      share of all time over 300, by what moved the camera last (own key, mate, edge, minimap or pulled): {:?}", why.map(|n| (1000 * n / err.len().max(1)) as f64 / 10.)); }
            let n = levels.iter().map(Vec::len).sum::<usize>().max(1);
            let said: Vec<String> = levels.iter_mut().rev().map(|l| format!("{:2}% {:4.0} {:5.0} {:2}%", 100 * l.len() / n, part(l, 0.5), part(l, 0.95), 100 * l.iter().filter(|e| **e > 300.).count() / l.len().max(1))).collect();
            println!("   sure, guess, none: {} | zoom {} | {took:.2} s", said.join(" | "), zooms);
            let over = err.iter().filter(|e| **e > 300.).count() * 100 / err.len().max(1);
            let two = |v: &mut Vec<f64>| format!("{:4.0} {:4.0}", part(v, 0.5), part(v, 0.95));
            println!("{name:26} {:9} | {told} | {} >300 {over:2}% | {:4.0} {:4.0} | {found_of:?} {:4.2} {made_up:3} | {} | {}", match (with, fast) { (false, false) => "clicks", (false, true) => "speed", (true, false) => "keys", _ => "both" }, two(err), part(ends, 0.5), part(afters, 0.5), part(off, 0.5), two(near_tap), two(near_hold));
        }
    }
}
