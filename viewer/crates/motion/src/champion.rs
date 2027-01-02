//! The ten champions.
use crate::clips::{goes_off, moment, Clips, Gait, Gaits, Stand};
use crate::{blended, mixed, turned, Options, BLEND, BLEND_QUICK};
use ovr_player::format::{Attack, Cast, Ms, Team, Who, PLACE_MS, PLAYERS, SEGMENT_MS, SLOT_OTHER};
use ovr_player::{ChampionBody, Replay};
use ovr_scene::{name_hash, Timing};
use ovr_scene::stage::{Act, Actor, Stage};
use std::rc::Rc;

/// Slower than this is standing, in units a second.
const WALKS: f64 = 40.;
/// A dash belongs to the spell cast this many milliseconds before it.
const LEAP: Ms = 700;
/// No blow and no clip for one goes on for so many milliseconds.
const OVER: Ms = 20_000;
/// An attack that a state made another one may still be seen for so long after that state.
const STAYS: Ms = 3000;
/// Champions with two sets of clips: (name, buff while it is in the shape its clips are named for without anything before them, what the names
/// of the other set begin with).
const SHAPES: [(&str, &str, &str); 1] = [("jayce", "jayceismelee", "ranged_")];
/// Champions with another body: (name, buff while they have it, whose model it is).
const BODIES: [(&str, &str, &str); 3] =
    [("elise", "eliser", "elisespider"), ("gnar", "gnartransform", "gnarbig"), ("shyvana", "shyvanartransform", "shyvanadragon")];
/// Orianna's ball is a part of her body on all her skins: its bones, the unit it is while it lies somewhere, and the spells it flies with.
const BALL: [&str; 3] = ["balldown", "ballupper", "ball_main"];
const BALL_LIES: &str = "oriannaball";
/// What lasts on whoever has it: on her, and on a friend.
const BALL_HERS: &str = "orianaghostself";
const BALL_FRIENDS: &str = "orianaghost";
const BALL_FLIES: [&str; 2] = ["orianaizuna", "orianaredact"];

/// What a champion does. The same thing at two moments is equal.
#[derive(Clone, Copy)]
pub enum Doing<'a> {
    Dead(Ms),
    /// Held, and whether it flies through the air.
    Held(Ms, bool),
    Dash(Ms),
    /// A spell's second dash, after a blow that came between: since when.
    Again(&'a Cast, Ms),
    Cast(&'a Cast),
    /// The spell goes on after its windup, with a clip of its own.
    Channel(&'a Cast),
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
            Doing::Channel(c) => (10, c.t),
            Doing::Again(_, t) => (11, *t),
        }
    }
}
impl PartialEq for Doing<'_> {
    fn eq(&self, o: &Self) -> bool {
        self.key() == o.key()
    }
}

/// Milliseconds after its start at which an attack goes off, if it did: the shot leaves, or the blow lands.
/// During the windup this is known only from later, and on purpose: the arm then lets go as the shot leaves. In a game cut off there the swing goes by attack
/// speed alone, mostly up to a step of the game ahead. Nothing shows before the attack begins.
fn went(k: &Clips, a: &Attack) -> Option<f64> {
    a.fired.or(a.hit).filter(|w| *w > a.t && (a.stopped.is_none_or(|s| s >= *w) || k.instead(a).is_some())).map(|w| (w - a.t) as f64)
}
/// Who casts something that takes no time still stops for it: his places say so only after this many milliseconds.
const SETTLES: f64 = 2. * PLACE_MS as f64;
/// How much faster than drawn it attacks.
pub(crate) fn attack_rate(b: &ChampionBody, k: &Clips, a: &Attack) -> f64 {
    // (the one a state makes as its own record says, or as drawn)
    if let Some(s) = k.instead(a) {
        return k.t.zip(b.attack_speed(a.t)).and_then(|(t, faster)| t.sped(&s.name, faster)).unwrap_or(1.);
    }
    let (Some(t), Some(s)) = (k.t, k.strike(false, 0)) else { return 1. };
    let Some(mult) = b.attack_speed(a.t) else { return went(k, a).map_or(1., |w| s.cast as f64 * 1000. / w).clamp(0.5, 5.) };
    let ratio = if t.attack_ratio > 0. { t.attack_ratio } else { t.attack_speed };
    ((t.attack_speed as f64 + ratio as f64 * (mult - 1.)) * s.total as f64).clamp(0.5, 5.)
}
/// (its clip, seconds in it until it goes off)
fn drawn<'a>(k: &Clips<'a>, me: u8, a: &Attack) -> (&'a str, f64) {
    if let Some(s) = k.instead(a).filter(|s| k.has(&s.clip)) {
        return (&s.clip, s.cast.unwrap_or(0.25).into());
    }
    k.attack(a.slot, a.spell, mixed(a.t, me as u32)).map_or(("Attack1", 0.25), |(c, s)| (c, s as f64))
}
fn cast_clip(k: &Clips, c: &Cast) -> Option<String> {
    k.cast(&c.spell, c.slot, c.windup.max(c.total) > 0)
}
/// (its windup in milliseconds, the same in the clip, how much faster than drawn)
pub(crate) fn cast_times(b: &ChampionBody, k: &Clips, c: &Cast) -> (f64, f64, f64) {
    let w = c.windup as f64;
    // (some strike as fast as whoever casts them attacks, whatever their usual windup)
    if let Some(rate) = b.attack_speed(c.t).filter(|_| w > 0. && k.t.is_some_and(|t| t.hasted(&c.spell))) {
        let rate = rate.clamp(0.5, 5.);
        return (w, w / 1000. * rate, rate);
    }
    if let Some(drawn) = k.t.and_then(|t| t.from_bone(&c.spell)).filter(|d| *d > 0. && w > 0.) {
        let rate = (f64::from(drawn) * 1000. / w).clamp(0.5, 5.);
        return (w, w / 1000. * rate, rate);
    }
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

/// Whose spells have a second dash, see [`second_dash`]: only those of whom stills of the game show it. Everybody else keeps the clip of the cast.
const DASH_AGAIN: [&str; 1] = ["locke"];
/// When the dash began that is the second press of a spell, under way at `t` or over by then: one that comes after a blow that began since the cast, or after
/// the cast set its champion down elsewhere. The replay does not name such a press: with another
/// cast in between that has a clip the dash is that one's.
pub(crate) fn second_dash(b: &ChampionBody, k: &Clips, c: &Cast, t: f64) -> Option<Ms> {
    k.t.filter(|x| DASH_AGAIN.contains(&x.name.as_str()))?;
    let began = t.max(0.) as Ms / SEGMENT_MS * SEGMENT_MS;
    let since = |x: Ms, d: Ms| c.t < x && x <= d;
    // (a place is that of the end of its step: a dash does not count as a jump of its own)
    let elsewhere = |d: Ms| b.c.jumps.iter().any(|j| since(began + Ms::from(*j) * PLACE_MS, d.saturating_sub(PLACE_MS)));
    let between = |d: Ms| b.c.attacks.iter().any(|a| since(a.t, d)) || elsewhere(d);
    let other = |d: Ms| b.casts().any(|x| x.slot < SLOT_OTHER && since(x.t, d + PLACE_MS) && cast_clip(k, x).is_some());
    b.c.dashes.iter().find(|d| !d.2 && c.t < d.0 && d.0 <= c.t + LEAP && d.0 as f64 <= t && between(d.0) && !other(d.0)).map(|d| d.0)
}
/// The clip in which a spell dashes, by its name ("Spell3", "Spell3_Dash"), if it has one.
fn dashes(k: &Clips, c: &Cast) -> Option<String> {
    Some(format!("{}_Dash", cast_clip(k, c)?)).filter(|n| k.has(n))
}
/// The clip of a spell while it goes on: as the files say, or the one that is named as going on after its own ("Spell3_Cast", "Spell3_Loop").
fn during(k: &Clips, c: &Cast) -> Option<String> {
    let said = || k.t?.spell(&c.spell)?.during.clone().filter(|n| k.has(n));
    let named = || {
        let clip = cast_clip(k, c)?.to_lowercase();
        let stem = ["_cast", "_in", "_start", "_windup", "_enter"].iter().find_map(|e| clip.strip_suffix(e)).unwrap_or(&clip);
        Some(format!("{stem}_loop")).filter(|n| k.has(n))
    };
    said().or_else(named)
}

/// This many steps before and after one say how fast it usually goes there.
const AROUND: i64 = 3;
/// The usual one of a few speeds around the step `n` (a tenth of a second) of a walk: at a corner or as it begins a step is shorter.
fn usual_speed(speed: impl Fn(i64) -> Option<f64>, n: i64) -> f64 {
    let walks = |i: i64| speed(i).filter(|s| *s > WALKS);
    let (mut v, mut many) = ([0.; 2 * AROUND as usize + 1], 0);
    for s in (n - AROUND..=n).rev().map_while(walks).chain((n + 1..=n + AROUND).map_while(walks)) {
        v[many] = s;
        many += 1;
    }
    let v = &mut v[..many];
    v.sort_unstable_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.)
}
fn step_speed(r: &Replay, h: u8, n: i64) -> Option<f64> {
    r.step_speed(h, u32::try_from(n).ok()?)
}
/// One walk without a stop.
struct Walk {
    /// The number of its first step.
    first: i64,
    /// Rounds of its clip until each step, and until the end of the last. They take it differently far at different speeds, so they are counted
    /// step by step: where one clip becomes another both are then at the same foot.
    rounds: Vec<f64>,
}
impl Walk {
    /// The one at `t`, or that ended a moment before: its steps still fade out.
    fn new(r: &Replay, h: u8, k: &Clips, gaits: &Gaits, t: f64) -> Walk {
        let walks = |n: i64| step_speed(r, h, n).is_some_and(|s| s > WALKS);
        let at = (t / PLACE_MS as f64) as i64;
        let last = (at - 2..=at).rev().find(|n| walks(*n));
        let first = last.and_then(|l| (0..=l).rev().take_while(|n| walks(*n)).last());
        let (Some(first), Some(last)) = (first, last) else { return Walk { first: 0, rounds: vec![] } };
        let speeds: Vec<Option<f64>> = (first..=last + AROUND).map(|n| step_speed(r, h, n)).collect();
        // (the same few speeds all the time)
        let mut known: Vec<(i64, u32, Rc<Gait>)> = vec![];
        let (mut sum, mut rounds) = (0., vec![0.]);
        for n in first..=last {
            let speed = |i: i64| *speeds.get(usize::try_from(i - first).ok()?)?;
            let usual = usual_speed(speed, n);
            let (of, round) = (usual as i64, sum as u32);
            let same = known.iter().rev().find(|x| x.0 == of && (x.1 == round || !x.2.anew())).map(|x| x.2.far());
            let far = same.unwrap_or_else(|| {
                let g = gaits.of(k, usual, h as u32, round);
                known.push((of, round, g.clone()));
                g.far()
            });
            sum += speed(n).unwrap_or(0.) * PLACE_MS as f64 / 1000. / far;
            rounds.push(sum);
        }
        Walk { first, rounds }
    }
    fn at(&self, t: f64) -> f64 {
        let s = (t / PLACE_MS as f64 - self.first as f64).max(0.);
        let of = |i: usize| self.rounds.get(i).or(self.rounds.last()).copied().unwrap_or(0.);
        of(s as usize) + s.fract() * (of(s as usize + 1) - of(s as usize))
    }
}

pub(crate) fn model(o: &Options, name: &str, skin: u16) -> String {
    o.index.champion(name, skin as u32).map_or_else(|| format!("champion/{name}_{skin}"), String::from)
}

fn has(b: &ChampionBody, buff: &str, t: f64) -> bool {
    b.c.forms.iter().any(|f| f.2 == buff && f.0 as f64 <= t && t < f.1 as f64)
}
/// Whose body a champion has at `t`, if not its own.
fn body(b: &ChampionBody, name: &str, t: f64) -> Option<&'static str> {
    BODIES.iter().find(|x| x.0 == name && has(b, x.1, t)).map(|x| x.2)
}
/// Farther than this from the friend who has it, in units, the ball comes back to her: with this 97 of 100 seconds of which it is said that a friend has it
/// are right, and 94 of 100 in which one has it are found (29 games, held against what the game says of who has it).
const LEASH: f64 = 1350.;
/// So often it is looked whether they were that far apart, in milliseconds.
const APART: Ms = 250;
/// Does the friend `to` still have the ball at `t` that champion `h` sent there at `since`? (Falls one of the two it lies on the ground.) `view`: how far
/// apart they are counts only while that team sees both: else that she has it again would tell where the one out of sight went.
pub(crate) fn has_ball(r: &Replay, view: Option<Team>, h: u8, to: Who, since: Ms, t: f64) -> bool {
    let fell = |w: u8| r.champion_body(w, t).is_some_and(|b| b.dead.iter().any(|d| d.0 >= since && f64::from(d.0) <= t));
    let known = |t: f64| r.visible_to(view, to, t) && r.visible_to(view, h.into(), t);
    let near = |t: f64| !known(t) || r.place_of(to, t).zip(r.place_of(h.into(), t)).is_none_or(|(a, b)| crate::far(a, b) <= LEASH);
    to < PLAYERS as Who && to != Who::from(h) && !fell(h) && !fell(to as u8) && (since / APART + 1..=t as Ms / APART).all(|k| near(f64::from(k * APART)))
}
/// Who has the ball of champion `h` at `t`, by what lasts on them: she herself or a friend; None in it: it flies or lies. None: the replay does not say.
pub(crate) fn ball_with(r: &Replay, h: u8, t: f64) -> Option<Option<Who>> {
    let ms = t.max(0.) as Ms;
    r.lasted(None, h, ms, ms + 1).iter().any(|x| x.0.name == BALL_HERS).then(|| {
        let name = |w: u8| if w == h { BALL_HERS } else { BALL_FRIENDS };
        let has = |w: u8| r.lasting(None, w, ms).iter().any(|x| x.name == name(w) && x.by == Some(h.into()));
        (0..PLAYERS as u8).find(|w| has(*w)).map(Who::from)
    })
}
/// Does a friend have the ball of champion `h`? The last of her Q and E that `view` saw sent it there.
fn friend_has_ball(r: &Replay, view: Option<Team>, h: u8, t: f64) -> bool {
    let sends = |c: &Cast| {
        c.by == h && r.visible_to(view, h.into(), c.t.into()) && (c.slot == 0 || c.slot == 2) && !c.stopped && f64::from(c.t) + f64::from(c.windup) <= t
    };
    r.last_cast(t, sends).filter(|c| c.slot == 2).is_some_and(|c| c.target.is_some_and(|w| has_ball(r, view, h, w, c.t, t)))
}
/// Is the ball of champion `h` out on the map, or with a friend?
pub(crate) fn ball_is_out(r: &Replay, view: Option<Team>, h: u8, t: f64) -> bool {
    // (asked only while she is seen, and then so is whether she has it; how she falls has it in its clip)
    let falls = || r.champion_body(h, t).is_some_and(|b| b.fell(t.max(0.) as Ms).is_some());
    if let Some(with) = ball_with(r, h, t).filter(|_| !falls()) {
        return with != Some(h.into());
    }
    let flies = |s: &str| BALL_FLIES.iter().any(|x| s.eq_ignore_ascii_case(x));
    let lies = |n: &Option<String>| n.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(BALL_LIES));
    r.units(t).any(|u| u.unit.owner == Some(h) && lies(&u.unit.name))
        || r.shots(t).any(|s| s.shot.by == h && flies(&s.shot.spell))
        || friend_has_ball(r, view, h, t)
}

fn clips<'a>(r: &Replay, o: &Options<'a>, name: &str, file: &str, b: &ChampionBody, t: f64) -> Clips<'a> {
    let shape = SHAPES.iter().find(|s| s.0 == name).filter(|s| !has(b, s.1, t));
    let of = o.timings.of(name);
    let instead = Clips::while_it_lasts((r, o.view), b.player, of, t, STAYS);
    Clips { t: of, model: (o.model)(file), shape: shape.map_or("", |s| s.2), instead }
}

/// How long before the recording tells of it somebody sets out on a recall. They stand still for it then, but when the body begins to move is not the same
/// for all of them: 0 for whom it is not known.
fn sets_out(of: Option<&Timing>) -> Ms {
    of.map_or(0, |k| (k.sets_out() * 1000.) as Ms)
}
/// When the body begins what a recall (from, to, done, teleport) shows: so long before, but never before it stands still and is done with what it did.
/// Of a teleport it is not known.
pub(crate) fn recall_begins(b: &ChampionBody, of: Option<&Timing>, c: &(Ms, Ms, bool, bool)) -> Ms {
    let from = c.0;
    let first = from.saturating_sub(sets_out(of));
    if c.3 || first == from {
        return from;
    }
    let mut begins = from;
    while begins > first && b.walked(f64::from(begins - 1)).1 <= WALKS {
        begins = ((begins - 1) / PLACE_MS * PLACE_MS).max(first);
    }
    let casts = b.casts().map(|c| c.t + Ms::from(c.windup));
    let over = b.c.dashes.iter().map(|d| d.1).chain(b.c.control.iter().map(|c| c.1)).chain(b.c.recall.iter().map(|c| c.1)).chain(casts);
    over.filter(|z| *z <= from).fold(begins, Ms::max)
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
    let broken = |a: &Attack| went(k, a).is_none() && k.instead(a).is_none() && a.stopped.is_some_and(|s| s <= ms);
    // (who breaks off an attack lets the arm sink, and does not go on with the one before)
    let since = b.c.attacks.iter().filter(|a| a.t <= ms && broken(a)).map(|a| a.t).max();
    for a in b.c.attacks.iter().filter(|a| a.t <= ms && ms < a.t + OVER && since.is_none_or(|s| a.t > s)) {
        let (at, w) = (t - a.t as f64, went(k, a));
        let rate = attack_rate(b, k, a);
        let windup = w.unwrap_or_else(|| k.strike(false, 0).map_or(300., |s| s.cast as f64 * 1000. / rate));
        // (its clip is looked for only where it matters: most attacks are long over)
        let lasts = || at < k.seconds(drawn(k, b.player, a).0).unwrap_or(1.) * 1000. / rate;
        // (some attacks leap at their target)
        let leaps = dash.is_some_and(|d| a.t <= d.0 + PLACE_MS && a.t + LEAP >= d.0) && lasts();
        // (who walked away after the blow does not go on with it when he stops)
        if at < windup || leaps || (!walks && dash.is_none() && !b.stepped(a.t as f64 + windup, t, WALKS) && lasts()) {
            take(at < windup || leaps, a.t, Doing::Attack(a));
        }
    }
    for c in b.casts().filter(|c| c.t <= ms && c.slot < SLOT_OTHER) {
        let at = t - c.t as f64;
        let leaps = dash.is_some_and(|d| c.t <= d.1 && c.t + LEAP >= d.0);
        // long over, and it has moved since: no need to look for its clip
        if at > c.windup as f64 + c.total as f64 && !leaps && (walks || dash.is_some() || b.stepped(c.t as f64 + (c.windup as f64).max(SETTLES), t, WALKS)) {
            continue;
        }
        if c.until.is_some_and(|u| u <= ms && (c.stopped || channel(k, c).is_some())) {
            continue;
        }
        let Some(clip) = cast_clip(k, c) else { continue };
        // (Locke dives into the ground, comes up elsewhere, lifts his arm, and dashes at whom he strikes: with the clip of the dive he would be down there again)
        // (and one that turns on the way is two in the replay)
        if let Some(d) = second_dash(b, k, c, t).filter(|_| leaps && dashes(k, c).is_some()) {
            take(true, d, Doing::Again(c, d));
            continue;
        }
        let (w, _, rate) = cast_times(b, k, c);
        let binds = at < w || leaps || channel(k, c).is_some_and(|e| t < e);
        let goes_on = || at < k.seconds(&clip).unwrap_or(0.8) * 1000. / rate && !b.stepped(c.t as f64 + w.max(SETTLES), t, WALKS);
        if binds || (!walks && dash.is_none() && goes_on()) {
            let on = at > w && channel(k, c).is_some() && during(k, c).is_some();
            take(binds, c.t, if on { Doing::Channel(c) } else { Doing::Cast(c) });
        }
    }
    match (best, dash) {
        (Some((true, _, d)), _) => return d,
        (_, Some(d)) => return Doing::Dash(d.0),
        (Some((.., d)), _) => return d,
        _ => {}
    }
    if let Some(c) = b.c.recall.iter().find(|c| on(c.0, c.1)) {
        return Doing::Recall(recall_begins(b, k.t, c), c.3);
    }
    if walks {
        return Doing::Run;
    }
    if let Some(from) = b.c.recall.iter().filter(|c| on(c.0.saturating_sub(sets_out(k.t)), c.0)).map(|c| recall_begins(b, k.t, c)).find(|from| *from <= ms) {
        return Doing::Recall(from, false);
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

/// What a champion does, and how its legs go if it walks or stands, or if they do so under a clip for the rest of the body.
#[derive(Clone)]
struct State<'a> {
    doing: Doing<'a>,
    legs: Legs,
}
#[derive(Clone)]
enum Legs {
    /// The clip has them.
    Taken,
    Walk(Rc<Gait>),
    Stand(Stand),
}
impl PartialEq for State<'_> {
    fn eq(&self, o: &Self) -> bool {
        self.doing == o.doing
            && match (&self.legs, &o.legs) {
                (Legs::Taken, Legs::Taken) => true,
                (Legs::Walk(a), Legs::Walk(b)) => a.clip() == b.clip(),
                (Legs::Stand(a), Legs::Stand(b)) => a == b,
                _ => false,
            }
    }
}
fn state<'a>(r: &'a Replay, h: u8, k: &Clips, gaits: &Gaits, walk: &Walk, t: f64) -> Option<State<'a>> {
    let b = r.champion_body(h, t)?;
    let doing = doing(&b, k, t);
    let walks = match doing {
        Doing::Run => Some(true),
        Doing::Idle => Some(false),
        Doing::Dead(_) => None,
        _ => k.leaves_some(&alone(&b, k, &doing, t)).then(|| b.walked(t).1 > WALKS),
    };
    let speed = || usual_speed(|n| step_speed(r, h, n), (t / PLACE_MS as f64) as i64);
    let legs = match walks {
        None => Legs::Taken,
        Some(true) => Legs::Walk(gaits.of(k, speed(), h as u32, walk.at(t) as u32)),
        Some(false) => Legs::Stand(k.stands(t, h as u32, None)),
    };
    Some(State { doing, legs })
}
/// The clip for `s`, `t` milliseconds into the game, and what the body does where that clip leaves it alone.
fn act(b: &ChampionBody, k: &Clips, s: &State, walk: &Walk, t: f64) -> Act {
    let legs = match &s.legs {
        Legs::Taken => None,
        Legs::Walk(g) => Some(g.act(walk.at(t))),
        Legs::Stand(x) => Some(x.act(t)),
    };
    match (s.doing, legs) {
        (Doing::Run | Doing::Idle, Some(legs)) => legs,
        (_, legs) => Act { under: legs.map(Box::new), ..alone(b, k, &s.doing, t) },
    }
}
fn alone(b: &ChampionBody, k: &Clips, d: &Doing, t: f64) -> Act {
    let since = |a: &Ms| t - *a as f64;
    match d {
        Doing::Dead(a) => k.once(&["Death", "Death1", "Death_Base"], since(a)),
        Doing::Held(a, true) => Act { loops: true, ..k.once(&["Knockup", "Stunned", "Stun", "Idle1"], since(a)) },
        Doing::Held(a, false) => Act { loops: true, ..k.once(&["Stunned", "Stun", "Idle1"], since(a)) },
        Doing::Dash(a) => Act { loops: true, ..k.once(&["Dash", "Run_Fast", "Run", "Idle1"], since(a)) },
        Doing::Again(c, since_then) => k.once(&[dashes(k, c).as_deref().unwrap_or("Idle1"), "Idle1"], since(since_then)),
        Doing::Cast(c) => {
            let clip = cast_clip(k, c).unwrap_or_default();
            let (w, cast, rate) = cast_times(b, k, c);
            Act { t: moment(since(&c.t), w, cast, rate) as f32, loops: channel(k, c).is_some(), ..k.once(&[clip.as_str(), "Idle1"], 0.) }
        }
        Doing::Channel(c) => Act { loops: true, ..k.once(&[during(k, c).as_deref().unwrap_or("Idle1"), "Idle1"], since(&c.t) - c.windup as f64) },
        Doing::Attack(a) => {
            let rate = attack_rate(b, k, a);
            let (clip, cast) = drawn(k, b.player, a);
            let usual = k.usual(a.spell).filter(|_| k.instead(a).is_none());
            let cast = usual.map_or(cast, |u| goes_off(cast, u.into(), went(k, a).map(|w| w / 1000. * rate)));
            let w = went(k, a).unwrap_or(cast * 1000. / rate);
            // (the one a state makes goes at one pace from its start on, whenever its wounds are counted)
            let at = if k.instead(a).is_some() { since(&a.t) / 1000. * rate } else { moment(since(&a.t), w, cast, rate) };
            Act { t: at as f32, ..k.once(&[clip, "Attack1", "Attack2", "Idle1"], 0.) }
        }
        Doing::Recall(a, false) => k.once(&["Recall", "Channel", "Idle1"], since(a)),
        Doing::Recall(a, true) => Act { loops: true, ..k.once(&["Channel", "Recall", "Idle1"], since(a)) },
        Doing::Arrive(a) => k.once(&["Recall_Winddown", "Idle1"], since(a)),
        Doing::Respawn(a) => k.once(&["Respawn", "Idle1"], since(a)),
        // (`act` knows how it walks)
        Doing::Run | Doing::Idle => k.idle(t, b.player as u32),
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

/// `acts`: also what they do, not only where they are.
pub fn champions(r: &Replay, t: f64, o: &Options, acts: bool, s: &mut Stage) {
    s.actors.extend((0..PLAYERS as u8).filter_map(|h| champion(r, t, o, acts, h)));
}
/// One of them. None: not there, or the team that looks does not see them.
fn champion(r: &Replay, t: f64, o: &Options, acts: bool, h: u8) -> Option<Actor> {
    let p = r.meta()?.players.get(h as usize)?;
    let h = h as usize;
    let b = r.champion_body(h as u8, t)?;
    let mine = if h < 5 { Team::Blue } else { Team::Red };
    let ms = t.max(0.) as Ms;
    let dead = b.dead.iter().any(|d| d.0 <= ms && d.1.is_none_or(|x| ms < x));
    // (a body lies there only for those who saw the fall)
    if o.view.is_some_and(|v| v != mine) && !(dead && r.fell_seen(h as u8, ms)) && !b.c.seen.iter().any(|x| x.0 <= ms && ms < x.1) {
        return None;
    }
    let name = p.champion.to_lowercase();
    // frozen: the clip and the turn of that moment stay
    let frozen = b.c.frozen.iter().find(|f| f.0 <= ms && ms < f.1);
    let tc = frozen.map_or(t, |f| f.0 as f64);
    let (name, file) = match body(&b, &name, tc) {
        Some(other) => (other.to_string(), crate::unit::model(o, other)),
        None => (name.clone(), model(o, &name, p.skin.unwrap_or(0))),
    };
    if !acts {
        // (a body stays where it fell, see below)
        let fell = b.fell(tc.max(0.) as Ms).and_then(|d| r.champion_body(h as u8, d as f64)?.at(d as f64));
        let at = fell.or_else(|| b.at(t)).map(|at| at.map(|x| x as f32));
        return at.map(|at| Actor { id: h as u32, model: file, at, lift: crate::aloft::lift(r, t, o, h as u8), scale: 1., ..Default::default() });
    }
    let k = clips(r, o, &name, &file, &b, tc);
    let gaits = Gaits::default();
    let walk = Walk::new(r, h as u8, &k, &gaits, tc);
    let now = state(r, h as u8, &k, &gaits, &walk, tc)?;
    let long = |was: &State, s: &State| match (was.doing, s.doing) {
        // (it is somewhere else now, not the body that lay there)
        (Doing::Dead(_), _) | (_, Doing::Arrive(_)) => 1.,
        (_, Doing::Attack(_) | Doing::Cast(_) | Doing::Again(..)) => BLEND_QUICK,
        _ => BLEND,
    };
    let before = |t: f64| state(r, h as u8, &k, &gaits, &walk, t);
    // (a body stays where it fell; the replay's walking orders may go on)
    let place = match now.doing {
        Doing::Dead(d) => r.champion_body(h as u8, d as f64).and_then(|b| b.at(d as f64)),
        _ => None,
    };
    let at = place.or_else(|| b.at(t))?;
    let stealth = b.c.stealth.iter().any(|x| x.0 <= ms && ms < x.1);
    Some(Actor {
        id: h as u32,
        model: file,
        at: at.map(|x| x as f32),
        height: None,
        lift: crate::aloft::lift(r, t, o, h as u8),
        turn: (turn(&b, tc) as f32).to_radians(),
        scale: 1.,
        before: blended(tc, &now, long, before, |s| act(&b, &k, s, &walk, tc)),
        now: act(&b, &k, &now, &walk, tc),
        alpha: if stealth { 0.45 } else { 1. },
        tint: [1.; 3],
        outline: (o.follow == Some(h as u8)).then_some([1., 0.85, 0.4]),
        parts: if name == "orianna" && ball_is_out(r, o.view, h as u8, t) { BALL.map(|b| (name_hash(b), false)).to_vec() } else { vec![] },
        speed: Some(b.walked(t).1 as f32),
        // (a body lies in the light of its place)
        seen: !matches!(now.doing, Doing::Dead(_)),
    })
}
/// What a skeleton without the bone that a record names has instead, the first there is.
const ARMED: [&str; 2] = ["Buffbone_Glb_Weapon_1", "R_Hand"];
/// Where the shot of this attack at `to` left their body, `fired` milliseconds into the game: at the bone the record says, else at the weapon, else at
/// the hand, the first that is not behind the body then (a hand that draws a string is). None: none is, the pack or the model does not know, or the
/// team that looks did not see them then.
pub(crate) fn leaves(r: &Replay, o: &Options, h: u8, attack: &str, fired: f64, to: Option<[f64; 2]>) -> Option<[f32; 3]> {
    let p = r.meta()?.players.get(h as usize)?;
    let bone = o.timings.of(&p.champion.to_lowercase())?.start(attack, p.skin.unwrap_or(0))?;
    let mut who = champion(r, fired, o, true, h)?;
    // (whoever turns only as they strike may not have come all the way round yet: what they shoot leaves towards the aim all the same)
    if let Some(to) = to.map(|p| p.map(|x| x as f32)).filter(|p| (p[0] - who.at[0]).hypot(p[1] - who.at[1]) > 1.) {
        who.turn = (to[0] - who.at[0]).atan2(to[1] - who.at[1]);
    }
    let (m, ground) = ((o.model)(&who.model)?, (o.ground)(who.at[0], who.at[1]));
    let rest = m.skeleton.stand(&m.skeleton.rest());
    // (a bone that rests where the body stands on the ground is there for the name only, and moves with nothing)
    let used = |b: &u32| m.skeleton.bones.iter().zip(&rest).any(|(x, p)| name_hash(&x.name) == *b && [p[3], p[7], p[11]].iter().any(|v| v.abs() > 1.));
    let before = |p: &[f32; 3]| (p[0] - who.at[0]) * who.turn.sin() + (p[2] - who.at[1]) * who.turn.cos() > -1.;
    let bones = [bone].into_iter().chain(ARMED.map(name_hash).into_iter().filter(used));
    bones.filter_map(|b| ovr_scene::act::bone_of(m, &who, ground, b)).find(before)
}
