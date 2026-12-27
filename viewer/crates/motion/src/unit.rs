//! Minions, monsters, wards, pets and buildings: simpler than champions, and many.
use crate::clips::{moment, Clips};
use crate::{blended, far, mixed, towards, turned, Options, BLEND, BLEND_QUICK};
use ovr_player::format::{Building, Ms, Team, Unit, UnitKind, Who, AROUND_MS};
use ovr_player::{Replay, Swing, UnitBody};
use ovr_scene::stage::{Actor, Stage};

/// The game takes a dead unit away after 4 s; the last of them it fades.
const GONE: f64 = 4000.;
const FADE: f64 = 700.;
/// A building this near to a thing of the map is that thing.
const SAME: f64 = 400.;

fn model(o: &Options, name: &str) -> String {
    o.index.unit(name).map_or_else(|| format!("unit/{name}"), String::from)
}
/// The game's name of a unit's model, lower case.
pub fn name(u: &Unit) -> String {
    let side = if u.team == Team::Red { "chaos" } else { "order" };
    let minion = |k: &str| format!("sru_{side}minion{k}");
    match u.kind {
        UnitKind::Melee => minion("melee"),
        UnitKind::Caster => minion("ranged"),
        UnitKind::Siege => minion("siege"),
        UnitKind::Super => minion("super"),
        UnitKind::WardTrinket => "yellowtrinket".into(),
        UnitKind::WardStealth => "sightward".into(),
        UnitKind::WardControl => "jammerdevice".into(),
        UnitKind::WardFarsight => "bluetrinket".into(),
        _ => u.name.as_deref().unwrap_or("").to_lowercase(),
    }
}

/// Wukong's clones: they look like him, in the skin he wears.
const CLONE: &str = "monkeyking";
/// Helpers named after other champions stand for them while a spell lasts (Yasuo's R, Zoe's R) and are nothing anybody sees.
pub(crate) fn helper(r: &Replay, name: &str) -> bool {
    name != CLONE && r.meta().is_some_and(|m| m.players.iter().any(|p| p.champion.eq_ignore_ascii_case(name)))
}
fn worn(r: &Replay, u: &Unit) -> u16 {
    let owner = u.owner.and_then(|p| r.meta()?.players.get(p as usize));
    owner.filter(|p| p.champion.eq_ignore_ascii_case(CLONE)).and_then(|p| p.skin).unwrap_or(0)
}

/// One blow or shot.
#[derive(Clone, Copy, Debug)]
pub struct Blow {
    /// The arm goes up, the shot leaves (or the blow lands), it hits.
    pub start: f64,
    pub went: f64,
    pub hit: Ms,
    /// It did damage; else `hit` is only when it went off.
    pub landed: bool,
    pub target: Who,
    slot: Option<u8>,
    /// How much faster than drawn.
    rate: f64,
}
/// The blow under way at `t`: the last that has begun. `from`: where the striker stands at a time.
pub fn swing(r: &Replay, k: &Clips, swings: &[Swing], t: f64, from: impl Fn(f64) -> [f64; 2]) -> Option<Blow> {
    let s = k.strike(false, 0)?;
    let cast = s.cast as f64 * 1000.;
    let shoots = s.missile.filter(|v| *v > 400.);
    let key = |x: &Swing| x.hit.or(x.start).unwrap_or(0) as f64;
    let of = |i: usize| {
        let x = swings[i];
        // (the blows after the first of a series are taken to be like it)
        let slot = x.slot.or_else(|| swings[..i].iter().rev().find_map(|y| y.slot));
        let before = swings[..i].iter().rev().find_map(|y| y.hit);
        let gap = x.hit.zip(before).map_or(f64::MAX, |(a, b)| (a - b) as f64);
        let rate = (s.total as f64 * 1000. / gap).clamp(1., 3.);
        let blow = |start: f64, went: f64, hit: Ms, rate: f64| Blow { start, went, hit, landed: x.hit.is_some(), target: x.target, slot, rate };
        match (x.start.map(f64::from), x.hit) {
            (Some(a), hit) if x.fired.is_some() => {
                let went = x.fired.unwrap_or(0) as f64;
                blow(a, went, hit.unwrap_or(went as Ms), (cast / (went - a).max(1.)).clamp(0.5, 3.))
            }
            // a blow by hand goes off when it hurts; a shot nobody told of, after the time its file says
            (Some(a), Some(hit)) if shoots.is_none() => blow(a, hit as f64, hit, (cast / (hit as f64 - a).max(1.)).clamp(1., 3.)),
            (Some(a), Some(hit)) => blow(a, (a + cast).min(hit as f64), hit, 1.),
            (Some(a), None) => blow(a, a + cast, (a + cast) as Ms, 1.),
            // only the hit is known: what comes before it is worked out backwards
            (None, hit) => {
                let hit = hit.unwrap_or(0);
                let fly = shoots.and_then(|v| Some(far(from(hit as f64), r.place_of(x.target, hit as f64)?) / v as f64 * 1000.));
                let went = hit as f64 - fly.unwrap_or(0.).min(AROUND_MS as f64 / 2.);
                blow(went - cast / rate, went, hit, rate)
            }
        }
    };
    let (a, b) = (t - AROUND_MS as f64, t + AROUND_MS as f64);
    let near = swings.partition_point(|x| key(x) < a)..swings.partition_point(|x| key(x) <= b);
    near.map(of).filter(|b| b.start <= t).max_by(|a, b| a.start.total_cmp(&b.start))
}
/// Its clip, and after how many seconds of it the blow goes off.
fn drawn<'a>(k: &Clips<'a>, b: &Blow) -> (&'a str, f64) {
    k.attack(b.slot, None, mixed(b.hit, 3)).map_or(("Attack1", 0.3), |(c, s)| (c, s as f64))
}

#[derive(Clone, Copy)]
enum Doing {
    Dead(Ms),
    Blow(Blow),
    Spawn(Ms),
    Run,
    Idle,
}
impl PartialEq for Doing {
    fn eq(&self, o: &Doing) -> bool {
        let key = |d: &Doing| match d {
            Doing::Dead(_) => (0, 0),
            Doing::Blow(b) => (1, b.start as Ms),
            Doing::Spawn(_) => (2, 0),
            Doing::Run => (3, 0),
            Doing::Idle => (4, 0),
        };
        key(self) == key(o)
    }
}
fn doing(r: &Replay, b: &UnitBody, k: &Clips, t: f64) -> Doing {
    if let Some(g) = b.u.gone.filter(|g| *g as f64 <= t) {
        return Doing::Dead(g);
    }
    let walks = b.walked(t).1 > 0.;
    if let Some(x) = swing(r, k, b.swings(), t, |t| b.at(t)) {
        let s = k.strike(false, 0).unwrap();
        let long = k.seconds(drawn(k, &x).0).or(k.seconds("Attack1")).unwrap_or(s.total as f64).max(s.cast as f64);
        // (one that did no damage may have been stopped: then walking ends it at once)
        if (t < x.went && (x.landed || !walks)) || (!walks && t < x.start + long * 1000. / x.rate) {
            return Doing::Blow(x);
        }
    }
    if walks {
        return Doing::Run;
    }
    let ward = matches!(b.u.kind, UnitKind::WardTrinket | UnitKind::WardStealth | UnitKind::WardControl | UnitKind::WardFarsight);
    if ward && ["Spawn", "Idle_In"].iter().any(|c| k.seconds(c).is_some_and(|s| t < b.u.born as f64 + s * 1000.)) {
        return Doing::Spawn(b.u.born);
    }
    Doing::Idle
}
fn act(b: &UnitBody, k: &Clips, d: &Doing, t: f64) -> ovr_scene::stage::Act {
    match d {
        Doing::Dead(g) => k.once(&["Death", "Death1", "Death_Base", "Idle1"], t - *g as f64),
        Doing::Blow(x) => {
            let goes = if b.walked(t).1 > 0. { Doing::Run } else { Doing::Idle };
            blow_act(k, x, t, act(b, k, &goes, t))
        }
        Doing::Spawn(a) => k.once(&["Spawn", "Idle_In", "Idle1"], t - *a as f64),
        Doing::Run => {
            let (walked, speed) = b.walked(t);
            k.run(walked, speed)
        }
        Doing::Idle => k.idle(t, b.u.id),
    }
}
/// `under`: what it does besides.
fn blow_act(k: &Clips, x: &Blow, t: f64, under: ovr_scene::stage::Act) -> ovr_scene::stage::Act {
    let (clip, cast) = drawn(k, x);
    let at = moment(t - x.start, x.went - x.start, cast, x.rate);
    ovr_scene::stage::Act { t: at as f32, under: Some(Box::new(under)), ..k.once(&[clip, "Attack1", "Attack2", "Idle1"], 0.) }
}
/// Where it looks: at what it strikes, else where it goes or went. None: nothing says so.
fn look(r: &Replay, b: &UnitBody, k: &Clips, t: f64) -> Option<f64> {
    let t = b.u.gone.map_or(t, |g| t.min(g as f64));
    let way = b.way(t);
    let last = swing(r, k, b.swings(), t, |t| b.at(t));
    if let Some(x) = last.filter(|x| t < x.went || way.is_none_or(|w| w.1 <= x.went)) {
        let (at, to) = (b.at(x.went.min(t)), r.place_of(x.target, x.went.min(t)));
        if let Some(to) = to.filter(|p| far(at, *p) > 1.) {
            return Some(towards(at, to));
        }
    }
    way.map(|(d, _)| d[0].atan2(d[1]).to_degrees())
}

/// Things of the game without a body. The one of the sun disc is only there to be clicked.
const NO_BODY: [&str; 4] = ["sru_crabward", "hexgate_exit", "sruap_mapprop", "azirtowerclicker"];

pub fn units(r: &Replay, t: f64, o: &Options, s: &mut Stage) {
    let ms = t.max(0.) as Ms;
    for b in r.unit_bodies(t) {
        let u = b.u;
        if let Some(v) = o.view.filter(|v| *v != u.team) {
            // a body is seen where it was seen fall
            let at = u.gone.map_or(ms, |g| ms.min(g.saturating_sub(1)));
            if !u.seen[(v == Team::Red) as usize].iter().any(|x| x.0 <= at && at < x.1) {
                continue;
            }
        }
        let name = name(u);
        if name.is_empty() || NO_BODY.contains(&name.as_str()) || helper(r, &name) {
            continue;
        }
        let file = if name == CLONE { crate::champion::model(o, CLONE, worn(r, u)) } else { model(o, &name) };
        let k = Clips { t: o.timings.of(&name), model: (o.model)(&file), ..Default::default() };
        let dead = u.gone.filter(|g| *g <= ms).map(|g| t - g as f64);
        // what has no clip for its end is gone at once
        let stays = if k.t.is_some() && !k.has("Death") { 0. } else { GONE };
        if dead.is_some_and(|d| d >= stays) {
            continue;
        }
        let now = doing(r, &b, &k, t);
        let turn = {
            // turned at its speed since a little while ago
            let from = t - 1000. * 180. / crate::TURN;
            let now = look(r, &b, &k, t);
            let was = if from > u.born as f64 { look(r, &b, &k, from) } else { None };
            match (was, now) {
                (Some(a), Some(z)) if ((a - z + 180.).rem_euclid(360.) - 180.).abs() > 2. => {
                    const STEPS: usize = 6;
                    let step = (t - from) / STEPS as f64;
                    (1..=STEPS).fold(a, |at, i| turned(at, look(r, &b, &k, from + step * i as f64).unwrap_or(at), step))
                }
                // (nobody said: to where the camera stands)
                (_, z) => z.unwrap_or(180.),
            }
        };
        let quick = matches!(now, Doing::Blow(_));
        let state = |t: f64| (t >= u.born as f64).then(|| doing(r, &b, &k, t));
        s.actors.push(Actor {
            id: u.id,
            model: file,
            at: b.at(u.gone.map_or(t, |g| t.min(g as f64))).map(|x| x as f32),
            height: None,
            turn: (turn as f32).to_radians(),
            scale: 1.,
            before: blended(t, if quick { BLEND_QUICK } else { BLEND }, &now, state, |d| act(&b, &k, d, t)),
            now: act(&b, &k, &now, t),
            alpha: dead.map_or(1., |d| ((stays - d) / FADE).clamp(0., 1.)) as f32,
            tint: [1.; 3],
            outline: None,
            parts: vec![],
            speed: Some(b.walked(t).1 as f32),
        });
    }
}

pub fn buildings(r: &Replay, t: f64, o: &Options, s: &mut Stage) {
    let ms = t.max(0.) as Ms;
    let all = r.tables().map_or(&[][..], |t| &t.buildings);
    for (n, thing) in o.things.iter().enumerate() {
        let at = [thing.at[0] as f64, thing.at[2] as f64];
        let near = |b: &Building| far(b.at.map(f64::from), at);
        let i = (0..all.len()).filter(|i| near(&all[*i]) < SAME).min_by(|a, b| near(&all[*a]).total_cmp(&near(&all[*b])));
        let k = Clips { t: o.timings.of(thing.model.rsplit('/').next().unwrap_or("")), model: (o.model)(&thing.model), ..Default::default() };
        let changed = i.and_then(|i| all[i].standing.iter().rev().find(|x| x.0 <= ms));
        let strikes = i.map_or(&[][..], |i| r.building_swings(i));
        let now = match changed {
            Some((t0, false)) => k.once(&["Death", "Destroyed", "Idle1"], t - *t0 as f64),
            _ => {
                let turret = Clips { t: o.timings.of("turret"), ..Default::default() };
                let x = swing(r, &turret, strikes, t, |_| at).filter(|x| t < x.start + 1000.);
                x.map_or_else(|| k.idle(t, n as u32), |x| blow_act(&k, &x, t, k.idle(t, n as u32)))
            }
        };
        s.actors.push(Actor {
            // ids of units lie above 0x4000_0000, champions below 10
            id: i.map_or(1000 + n as u32, |i| all[i].id),
            model: thing.model.clone(),
            at: at.map(|x| x as f32),
            height: Some(thing.at[1]),
            turn: thing.turn,
            scale: thing.scale,
            now,
            before: None,
            alpha: 1.,
            tint: [1.; 3],
            outline: None,
            parts: vec![],
            speed: Some(0.),
        });
    }
}
