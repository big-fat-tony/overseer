//! The ten champions.
use crate::clips::{moment, Clips};
use crate::{blended, mixed, turned, Options, BLEND, BLEND_QUICK};
use ovr_player::format::{Attack, Cast, Ms, Team, PLACE_MS, PLAYERS, SLOT_OTHER};
use ovr_player::{ChampionBody, Replay};
use ovr_scene::stage::{Act, Actor, Stage};

/// Slower than this is standing, in units a second.
const WALKS: f64 = 40.;
/// A dash belongs to the spell cast this many milliseconds before it.
const LEAP: Ms = 700;
/// Champions with two sets of clips: (name, buff while it is in the shape its clips are named for without anything before them, what the names
/// of the other set begin with).
const SHAPES: [(&str, &str, &str); 1] = [("jayce", "jayceismelee", "ranged_")];

/// What a champion does. The same thing at two moments is equal.
#[derive(Clone, Copy)]
pub enum Doing<'a> {
    Dead(Ms),
    /// Held, and whether it flies through the air.
    Held(Ms, bool),
    Dash(Ms),
    Cast(&'a Cast),
    Attack(&'a Attack),
    /// (since, a teleport)
    Recall(Ms, bool),
    Arrive(Ms),
    Respawn(Ms),
    Run,
    Idle,
}
impl Doing<'_> {
    fn key(&self) -> (u8, Ms) {
        match self {
            Doing::Dead(t) => (0, *t),
            Doing::Held(t, _) => (1, *t),
            Doing::Dash(t) => (2, *t),
            Doing::Cast(c) => (3, c.t),
            Doing::Attack(a) => (4, a.t),
            Doing::Recall(t, _) => (5, *t),
            Doing::Arrive(t) => (6, *t),
            Doing::Respawn(t) => (7, *t),
            Doing::Run => (8, 0),
            Doing::Idle => (9, 0),
        }
    }
}
impl PartialEq for Doing<'_> {
    fn eq(&self, o: &Self) -> bool {
        self.key() == o.key()
    }
}

/// Milliseconds after its start at which an attack goes off, if it did: the shot leaves, or the blow lands.
fn went(a: &Attack) -> Option<f64> {
    a.fired.or(a.hit).filter(|w| *w > a.t && a.stopped.is_none_or(|s| s >= *w)).map(|w| (w - a.t) as f64)
}
/// How much faster than drawn it attacks.
fn attack_rate(b: &ChampionBody, k: &Clips, a: &Attack) -> f64 {
    let (Some(t), Some(s)) = (k.t, k.strike(false, 0)) else { return 1. };
    let Some(mult) = b.attack_speed(a.t) else { return went(a).map_or(1., |w| s.cast as f64 * 1000. / w).clamp(0.5, 5.) };
    let ratio = if t.attack_ratio > 0. { t.attack_ratio } else { t.attack_speed };
    ((t.attack_speed as f64 + ratio as f64 * (mult - 1.)) * s.total as f64).clamp(0.5, 5.)
}
/// (its clip, seconds in it until it goes off)
fn drawn<'a>(k: &Clips<'a>, me: u8, a: &Attack) -> (&'a str, f64) {
    k.attack(a.slot, a.spell, mixed(a.t, me as u32)).map_or(("Attack1", 0.25), |(c, s)| (c, s as f64))
}
fn cast_clip(k: &Clips, c: &Cast) -> Option<String> {
    k.cast(&c.spell, c.slot, c.windup.max(c.total) > 0)
}
/// (its windup in milliseconds, the same in the clip, how much faster than drawn)
fn cast_times(k: &Clips, c: &Cast) -> (f64, f64, f64) {
    let w = c.windup as f64;
    match k.t.and_then(|t| t.spell(&c.spell)).and_then(|s| s.cast) {
        Some(d) if d > 0. && w > 0. => {
            let rate = d as f64 * 1000. / w;
            // much slower or faster: the clip was not drawn for this number
            if (0.4..3.).contains(&rate) {
                (w, d as f64, rate)
            } else {
                (w, w / 1000., 1.)
            }
        }
        _ => (w, w / 1000., 1.),
    }
}
/// When a channel that follows the windup would be over; None: no channel.
fn channel(k: &Clips, c: &Cast) -> Option<f64> {
    let usual = k.t?.spell(&c.spell)?.total? as f64 * 1000.;
    (c.total as f64 > usual.max(c.windup as f64) + 100.).then_some(c.t as f64 + c.windup as f64 + c.total as f64 - usual)
}

pub(crate) fn model(o: &Options, name: &str, skin: u16) -> String {
    o.index.champion(name, skin as u32).map_or_else(|| format!("champion/{name}_{skin}"), String::from)
}

fn clips<'a>(o: &Options<'a>, name: &str, file: &str, b: &ChampionBody, t: f64) -> Clips<'a> {
    let shape = SHAPES.iter().find(|s| s.0 == name).filter(|s| !b.c.forms.iter().any(|f| f.2 == s.1 && f.0 as f64 <= t && t < f.1 as f64));
    Clips {
        t: o.timings.of(name),
        model: (o.model)(file),
        shape: shape.map_or("", |s| s.2),
    }
}

pub fn doing<'a>(b: &ChampionBody<'a>, k: &Clips, t: f64) -> Doing<'a> {
    let ms = t.max(0.) as Ms;
    let on = |a: Ms, z: Ms| a <= ms && ms < z;
    if let Some(fell) = b.fell(ms) {
        return Doing::Dead(fell);
    }
    let speed = b.walked(t).1;
    let walks = speed > WALKS;
    let held = b.c.control.iter().filter(|c| on(c.0, c.1) && ["stun", "suppression", "knock up", "knock back"].contains(&c.2.as_str()));
    if let Some(c) = held.max_by_key(|c| c.0) {
        return Doing::Held(c.0, c.2.starts_with("knock"));
    }
    let dash = b.c.dashes.iter().find(|d| on(d.0, d.1));
    if let Some(d) = dash.filter(|d| d.2) {
        return Doing::Held(d.0, true);
    }

    // the latest cast or attack that is not over; until it goes off nothing ends it but the game
    let mut best: Option<(bool, Ms, Doing)> = None;
    let mut take = |binds: bool, since: Ms, d: Doing<'a>| {
        if best.is_none_or(|x| (x.0, x.1) <= (binds, since)) {
            best = Some((binds, since, d));
        }
    };
    for a in b.c.attacks.iter().filter(|a| a.t <= ms) {
        let (at, w) = (t - a.t as f64, went(a));
        if w.is_none() && a.stopped.is_some_and(|s| s <= ms) {
            continue;
        }
        let rate = attack_rate(b, k, a);
        let s = k.strike(false, 0);
        let windup = w.unwrap_or(s.map_or(300., |s| s.cast as f64 * 1000. / rate));
        let long = k.seconds(drawn(k, b.player, a).0).unwrap_or(1.) * 1000. / rate;
        // (some attacks leap at their target)
        let leaps = dash.is_some_and(|d| a.t <= d.0 + PLACE_MS && a.t + LEAP >= d.0) && at < long;
        if at < windup || leaps || (!walks && dash.is_none() && at < long) {
            take(at < windup || leaps, a.t, Doing::Attack(a));
        }
    }
    for c in b.casts().filter(|c| c.t <= ms && c.slot < SLOT_OTHER) {
        let at = t - c.t as f64;
        if c.until.is_some_and(|u| u <= ms && (c.stopped || channel(k, c).is_some())) {
            continue;
        }
        let Some(clip) = cast_clip(k, c) else { continue };
        let (w, _, rate) = cast_times(k, c);
        let leaps = dash.is_some_and(|d| c.t <= d.1 && c.t + LEAP >= d.0);
        let binds = at < w || leaps || channel(k, c).is_some_and(|e| t < e);
        if binds || (!walks && dash.is_none() && at < k.seconds(&clip).unwrap_or(0.8) * 1000. / rate) {
            take(binds, c.t, Doing::Cast(c));
        }
    }
    match (best, dash) {
        (Some((true, _, d)), _) => return d,
        (_, Some(d)) => return Doing::Dash(d.0),
        (Some((.., d)), _) => return d,
        _ => {}
    }
    if let Some(c) = b.c.recall.iter().find(|c| on(c.0, c.1)) {
        return Doing::Recall(c.0, c.3);
    }
    if walks {
        return Doing::Run;
    }
    let lasts = |from: Ms, clip: &str| k.seconds(clip).is_some_and(|s| t < from as f64 + s * 1000.);
    if let Some(back) = b.dead.iter().rev().find_map(|d| d.1.filter(|b| *b <= ms)).filter(|b| lasts(*b, "Respawn")) {
        return Doing::Respawn(back);
    }
    if let Some(c) = b.c.recall.iter().rev().find(|c| c.2 && !c.3 && c.1 <= ms && lasts(c.1, "Recall_Winddown")) {
        return Doing::Arrive(c.1);
    }
    Doing::Idle
}

/// The clip for `d`, `t` milliseconds into the game, and what the body does where that clip leaves it alone.
pub fn act(b: &ChampionBody, k: &Clips, d: &Doing, t: f64) -> Act {
    let a = alone(b, k, d, t);
    if matches!(d, Doing::Dead(_) | Doing::Run | Doing::Idle) {
        return a;
    }
    let goes = if b.walked(t).1 > WALKS { Doing::Run } else { Doing::Idle };
    Act { under: Some(Box::new(alone(b, k, &goes, t))), ..a }
}
fn alone(b: &ChampionBody, k: &Clips, d: &Doing, t: f64) -> Act {
    let since = |a: &Ms| t - *a as f64;
    match d {
        Doing::Dead(a) => k.once(&["Death", "Death1", "Death_Base"], since(a)),
        Doing::Held(a, true) => Act { loops: true, ..k.once(&["Knockup", "Stunned", "Stun", "Idle1"], since(a)) },
        Doing::Held(a, false) => Act { loops: true, ..k.once(&["Stunned", "Stun", "Idle1"], since(a)) },
        Doing::Dash(a) => Act { loops: true, ..k.once(&["Dash", "Run_Fast", "Run", "Idle1"], since(a)) },
        Doing::Cast(c) => {
            let clip = cast_clip(k, c).unwrap_or_default();
            let (w, cast, rate) = cast_times(k, c);
            let during = k.t.and_then(|t| t.spell(&c.spell)).and_then(|s| s.during.as_deref()).filter(|_| since(&c.t) > w && channel(k, c).is_some());
            if let Some(during) = during.filter(|n| k.has(n)) {
                return Act { loops: true, ..k.once(&[during], since(&c.t) - w) };
            }
            Act { t: moment(since(&c.t), w, cast, rate) as f32, loops: channel(k, c).is_some(), ..k.once(&[clip.as_str(), "Idle1"], 0.) }
        }
        Doing::Attack(a) => {
            let rate = attack_rate(b, k, a);
            let (clip, cast) = drawn(k, b.player, a);
            let w = went(a).unwrap_or(cast * 1000. / rate);
            Act { t: moment(since(&a.t), w, cast, rate) as f32, ..k.once(&[clip, "Attack1", "Attack2", "Idle1"], 0.) }
        }
        Doing::Recall(a, false) => k.once(&["Recall", "Channel", "Idle1"], since(a)),
        Doing::Recall(a, true) => Act { loops: true, ..k.once(&["Channel", "Recall", "Idle1"], since(a)) },
        Doing::Arrive(a) => k.once(&["Recall_Winddown", "Idle1"], since(a)),
        Doing::Respawn(a) => k.once(&["Respawn", "Idle1"], since(a)),
        Doing::Run => {
            let (walked, speed) = b.walked(t);
            k.run(walked, speed)
        }
        Doing::Idle => k.idle(t, b.player as u32),
    }
}

/// Degrees from north to the east: where it was told to look, reached at the speed a body turns.
fn turn(b: &ChampionBody, t: f64) -> f64 {
    let v = b.look();
    let start = t - 1000. * 180. / crate::TURN;
    let i = v.partition_point(|x| x.0 as f64 <= start);
    let mut at = v.get(i.saturating_sub(1)).map_or(0., |x| x.1 as f64 / 10.);
    let row = |j: usize| v.get(j).filter(|x| x.0 as f64 <= t);
    let mut j = i;
    while let Some(x) = row(j) {
        let until = row(j + 1).map_or(t, |n| n.0 as f64);
        at = turned(at, x.1 as f64 / 10., until - x.0 as f64);
        j += 1;
    }
    at
}

pub fn champions(r: &Replay, t: f64, o: &Options, s: &mut Stage) {
    let Some(meta) = r.meta() else { return };
    for (h, p) in meta.players.iter().enumerate().take(PLAYERS) {
        let Some(b) = r.champion_body(h as u8, t) else { continue };
        let mine = if h < 5 { Team::Blue } else { Team::Red };
        let ms = t.max(0.) as Ms;
        let dead = b.dead.iter().any(|d| d.0 <= ms && d.1.is_none_or(|x| ms < x));
        if o.view.is_some_and(|v| v != mine) && !dead && !b.c.seen.iter().any(|x| x.0 <= ms && ms < x.1) {
            continue;
        }
        let name = p.champion.to_lowercase();
        let file = model(o, &name, p.skin.unwrap_or(0));
        // frozen: the clip and the turn of that moment stay
        let frozen = b.c.frozen.iter().find(|f| f.0 <= ms && ms < f.1);
        let tc = frozen.map_or(t, |f| f.0 as f64);
        let k = clips(o, &name, &file, &b, tc);
        let now = doing(&b, &k, tc);
        let quick = matches!(now, Doing::Attack(_) | Doing::Cast(_));
        let state = |t: f64| Some(doing(&r.champion_body(h as u8, t)?, &k, t));
        // (a body stays where it fell; the replay's walking orders may go on)
        let place = match now {
            Doing::Dead(d) => r.champion_body(h as u8, d as f64).and_then(|b| b.at(d as f64)),
            _ => None,
        };
        let Some(at) = place.or_else(|| b.at(t)) else { continue };
        let stealth = b.c.stealth.iter().any(|x| x.0 <= ms && ms < x.1);
        s.actors.push(Actor {
            id: h as u32,
            model: file,
            at: at.map(|x| x as f32),
            height: None,
            turn: (turn(&b, tc) as f32).to_radians(),
            scale: 1.,
            before: blended(tc, if quick { BLEND_QUICK } else { BLEND }, &now, state, |d| act(&b, &k, d, tc)),
            now: act(&b, &k, &now, tc),
            alpha: if stealth { 0.45 } else { 1. },
            tint: if frozen.is_some() { [1., 0.85, 0.4] } else { [1.; 3] },
            outline: (o.follow == Some(h as u8)).then_some([1., 0.85, 0.4]),
            parts: vec![],
            speed: Some(b.walked(t).1 as f32),
        });
    }
}
