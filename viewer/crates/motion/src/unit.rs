//! Minions, monsters, wards, pets and buildings: simpler than champions, and many.
use crate::clips::{moment, Clips, Gait, Gaits, Stand};
use crate::{blended, far, mixed, towards, turned, Options, BLEND, BLEND_QUICK};
use ovr_player::format::{Building, BuildingKind, Ms, Team, Unit, UnitKind, Who, AROUND_MS, PLAYERS};
use ovr_player::{by_file, shot_leaves, Colours, Replay, Swing, UnitBody};
use ovr_scene::stage::{Actor, Drawn, Shape, Stage};
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

/// The game takes a dead unit away after 4 s; the last of them it fades.
const GONE: f64 = 4000.;
const FADE: f64 = 700.;
/// A building this near to a thing of the map is that thing.
const SAME: f64 = 400.;

pub(crate) fn model(o: &Options, name: &str) -> String {
    o.index.unit(name).map_or_else(|| format!("unit/{name}"), String::from)
}
/// The game's name of a unit's model, lower case.
pub fn name(u: &Unit) -> Cow<'static, str> {
    looks_like(u, Colours::default())
}
/// The same with the name of the other side, where the two have changed colours: whose colour it has. What it does goes by its own name, its body by [`body`].
pub fn looks_like(u: &Unit, colours: Colours) -> Cow<'static, str> {
    let red = colours.shown(u.team) == Team::Red;
    let of = |blue: &'static str, chaos: &'static str| if red { chaos.into() } else { blue.into() };
    match u.kind {
        UnitKind::Melee => of("sru_orderminionmelee", "sru_chaosminionmelee"),
        UnitKind::Caster => of("sru_orderminionranged", "sru_chaosminionranged"),
        UnitKind::Siege => of("sru_orderminionsiege", "sru_chaosminionsiege"),
        UnitKind::Super => of("sru_orderminionsuper", "sru_chaosminionsuper"),
        UnitKind::WardTrinket => "yellowtrinket".into(),
        UnitKind::WardStealth => "sightward".into(),
        UnitKind::WardControl => "jammerdevice".into(),
        UnitKind::WardFarsight => "bluetrinket".into(),
        _ => u.name.as_deref().unwrap_or("").to_lowercase().into(),
    }
}
/// Its body, as in the game: each team keeps its own kind of minions, whoever looks, and only their colour goes with the side they are shown as. Read off
/// pictures of games of both sides, and the game has just these two skins of each.
pub fn body(u: &Unit, colours: Colours) -> Cow<'static, str> {
    let own = name(u);
    if !matches!(u.kind, UnitKind::Melee | UnitKind::Caster | UnitKind::Siege | UnitKind::Super) {
        return own;
    }
    minion_look(&own, colours).into()
}
/// The same for the name of a minion's model.
pub fn minion_look(model: &str, colours: Colours) -> String {
    format!("{model}{}", if colours.turned() { OTHER } else { "" })
}

/// The name of whoever this is, a champion, a unit or a building, as [`ovr_scene::Timings::of`] knows it.
pub(crate) fn of_whom(r: &Replay, t: f64, o: &Options, who: Who) -> Option<String> {
    if who < PLAYERS as Who {
        return Some(r.meta()?.players.get(who as usize)?.champion.to_lowercase());
    }
    if let Some(b) = r.unit_body(who, t) {
        return Some(name(b.u).into_owned());
    }
    let at = r.place_of(who, t)?;
    let away = |x: &ovr_scene::Thing| far(at, [x.at[0], x.at[2]].map(f64::from));
    let thing = o.things.iter().filter(|x| away(x) < SAME).min_by(|a, b| away(a).total_cmp(&away(b)))?;
    let file = thing.model.rsplit('/').next()?;
    Some(file.strip_suffix(CHAOS).unwrap_or(file).to_lowercase())
}

/// The game's skin of the red side's buildings.
const CHAOS: &str = "_3";
/// The skin of a side's own shape in the colour of the other: of blue's buildings and of all minions, and of red's buildings.
const OTHER: &str = "_1";
const CHAOS_OTHER: &str = "_2";
/// The model of a building, in the colour of the other side where the two have changed colours: "unit/turret_2" for "unit/turret_3". Its shape stays that of
/// its team, as in the game. What has one look for both keeps it.
pub fn thing_look(model: &str, colours: Colours) -> Cow<'_, str> {
    const BOTH: [&str; 3] = ["turret", "inhibitor", "nexus"];
    if !colours.turned() {
        return model.into();
    }
    if let Some((kind, side)) = model.strip_prefix("own/").and_then(|m| m.rsplit_once('_')) {
        return match side {
            "blue" => format!("own/{kind}_red").into(),
            "red" => format!("own/{kind}_blue").into(),
            _ => model.into(),
        };
    }
    let file = model.rsplit('/').next().unwrap_or("");
    match file.strip_suffix(CHAOS) {
        Some(kind) if BOTH.contains(&kind) => format!("{}{CHAOS_OTHER}", &model[..model.len() - CHAOS.len()]).into(),
        None if BOTH.contains(&file) => format!("{model}{OTHER}").into(),
        _ => model.into(),
    }
}
/// The model of the other side in this colour, for one of [`body`] or [`thing_look`] in the colour that is not its own: what a pack made before has of it, and
/// whose effects it has. None: it is no such model.
pub fn in_its_place(model: &str) -> Option<String> {
    let (rest, kind) = model.rsplit_once('/').unwrap_or(("", model));
    let to = match kind {
        "turret_1" | "inhibitor_1" | "nexus_1" => kind.replace(OTHER, CHAOS),
        "turret_2" | "inhibitor_2" | "nexus_2" => kind.replace(CHAOS_OTHER, ""),
        _ => {
            let own = kind.strip_suffix(OTHER).filter(|n| n.contains("minion"))?;
            if own.starts_with("sru_order") { own.replacen("order", "chaos", 1) } else { own.strip_prefix("sru_chaos").map(|n| format!("sru_order{n}"))? }
        }
    };
    Some(if rest.is_empty() { to } else { format!("{rest}/{to}") })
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
/// Blows of one body that were worked out already for this picture, by their numbers: it is asked for them at several moments.
type Blows = RefCell<Vec<(usize, Blow)>>;
/// The replay, and with whose eyes: what a unit strikes may be out of sight.
type Seen<'a> = (&'a Replay, Option<Team>);
/// The blow under way at `t`: the last that has begun. `from`: where the striker stands at a time.
#[cfg(test)]
pub fn swing(r: Seen, k: &Clips, swings: &[Swing], t: f64, from: impl Fn(f64) -> [f64; 2]) -> Option<Blow> {
    swing_of(r, k, (swings, false), &Blows::default(), t, from)
}
/// One on its way, or that was, and if its target died before it came, when. `filed`: see [`shot_leaves`].
pub fn flown(r: Seen, k: &Clips, one: &Swing, filed: bool, t: f64, from: impl Fn(f64) -> [f64; 2]) -> Option<(Blow, Option<Ms>)> {
    let blow = |at: Ms| swing_of(r, k, (std::slice::from_ref(one), filed), &Blows::default(), at.into(), &from).filter(|b| b.went <= t);
    if let Some(hit) = one.hit {
        return blow(hit).map(|b| (b, None));
    }
    // (in pictures of the game it flies on to where its target fell. Of one that did a champion no damage nobody knows why)
    let target = r.0.unit_body(one.target, t)?;
    let (gone, b) = (one.fired.and(target.u.gone)?, blow(one.start?)?);
    let fell = target.at(gone.into());
    let comes = b.went + far(from(b.went), fell) / f64::from(k.strike(false, 0)?.missile.filter(|v| *v > 400.)?) * 1000.;
    // (it was dead before, or it should have been hit before; or they lost sight of it by now: whether they will, nothing tells before)
    let known = b.went < f64::from(gone) && f64::from(gone) < comes + EARLY && r.0.visible_all_along(r.1, one.target, b.went, t.min(f64::from(gone) - 1.));
    known.then(|| (Blow { hit: comes.max(gone.into()) as Ms, ..b }, Some(gone)))
}
/// A shot that would have come so many milliseconds before its target died may just have been slower.
const EARLY: f64 = 150.;
fn swing_of((r, view): Seen, k: &Clips, (swings, filed): (&[Swing], bool), known: &Blows, t: f64, from: impl Fn(f64) -> [f64; 2]) -> Option<Blow> {
    let key = |x: &Swing| x.hit.or(x.start).unwrap_or(0) as f64;
    let (a, b) = (t - AROUND_MS as f64, t + AROUND_MS as f64);
    let near = swings.partition_point(|x| key(x) < a)..swings.partition_point(|x| key(x) <= b);
    if near.is_empty() {
        return None;
    }
    let s = k.strike(false, 0)?;
    let cast = s.cast as f64 * 1000.;
    let shoots = s.missile.filter(|v| *v > 400.);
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
                let told = x.fired.unwrap_or(0) as f64;
                let went = if filed { shot_leaves(a, told, s.cast) } else { told };
                blow(a, went, hit.map_or(went as Ms, |h| (f64::from(h) - (told - went)) as Ms), (cast / (went - a).max(1.)).clamp(0.5, 3.))
            }
            // a blow by hand goes off when it hurts; a shot nobody told of, after the time its file says
            (Some(a), Some(hit)) if shoots.is_none() => blow(a, hit as f64, hit, (cast / (hit as f64 - a).max(1.)).clamp(1., 3.)),
            (Some(a), Some(hit)) => blow(a, (a + cast).min(hit as f64), hit, 1.),
            (Some(a), None) => blow(a, a + cast, (a + cast) as Ms, 1.),
            // only the hit is known: what comes before it is worked out backwards
            (None, hit) => {
                let hit = hit.unwrap_or(0);
                // (where the target is by then nobody knows before, unless they see it all the time: else from where it was known to be)
                // (from the earliest moment on that the blow can begin: it is drawn from then on)
                let first = (hit as f64 - AROUND_MS as f64 / 2. - cast / rate).max(0.);
                let known = if view.is_none() || r.visible_all_along(view, x.target, first, hit as f64) { hit as f64 } else { first };
                let fly = shoots.and_then(|v| Some(far(from(hit as f64), r.place_for(view, x.target, known)?) / v as f64 * 1000.));
                let went = hit as f64 - fly.unwrap_or(0.).min(AROUND_MS as f64 / 2.);
                blow(went - cast / rate, went, hit, rate)
            }
        }
    };
    let of = |i: usize| {
        let mut known = known.borrow_mut();
        known.iter().find(|x| x.0 == i).map(|x| x.1).unwrap_or_else(|| {
            let b = of(i);
            known.push((i, b));
            b
        })
    };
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
/// When the clip of a blow is over.
fn ends(k: &Clips, x: &Blow) -> f64 {
    let s = k.strike(false, 0).map_or((0., 0.), |s| (s.total as f64, s.cast as f64));
    x.start + k.seconds(drawn(k, x).0).or(k.seconds("Attack1")).unwrap_or(s.0).max(s.1) * 1000. / x.rate
}
/// `blow`: its last one.
fn doing(b: &UnitBody, k: &Clips, blow: Option<Blow>, t: f64) -> Doing {
    if let Some(g) = b.u.gone.filter(|g| *g as f64 <= t) {
        return Doing::Dead(g);
    }
    let walks = b.walked(t).1 > 0.;
    if let Some(x) = blow {
        // (one that did no damage may have been stopped: then walking ends it at once)
        if (t < x.went && (x.landed || !walks)) || (!walks && t < ends(k, &x)) {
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
/// What it does, and its legs meanwhile (None: the clip has them).
#[derive(Clone)]
struct State {
    doing: Doing,
    /// Its last blow, also if it does something else by now.
    blow: Option<Blow>,
    legs: Option<Legs>,
}
#[derive(Clone)]
enum Legs {
    Walk(Rc<Gait>),
    Stand(Stand),
}
impl PartialEq for State {
    fn eq(&self, o: &State) -> bool {
        self.doing == o.doing
            && match (&self.legs, &o.legs) {
                (None, None) => true,
                (Some(Legs::Walk(a)), Some(Legs::Walk(b))) => a.clip() == b.clip(),
                (Some(Legs::Stand(a)), Some(Legs::Stand(b))) => a == b,
                _ => false,
            }
    }
}
/// Rounds of its walking clip: as many as the usual one of its clips takes for the way.
fn rounds(k: &Clips, g: &Gaits, id: u32, (walked, speed): (f64, f64)) -> f64 {
    walked / g.of(k, speed, id, 0).far()
}
/// Where the living champions are at the moments asked for: many units ask for the same ones.
#[derive(Default)]
struct Champions(RefCell<Vec<(f64, Vec<[f64; 2]>)>>);
impl Champions {
    /// How far away the nearest is.
    fn nearest(&self, (r, view): Seen, at: [f64; 2], t: f64) -> f64 {
        let mut known = self.0.borrow_mut();
        let i = known.iter().position(|k| k.0 == t).unwrap_or_else(|| {
            let there = (0..PLAYERS as u8).filter(|h| r.visible_to(view, u32::from(*h), t)).filter_map(|h| r.champion_body(h, t)).filter(|b| b.fell(t as Ms).is_none());
            known.push((t, there.filter_map(|b| b.at(t)).collect()));
            known.len() - 1
        });
        known[i].1.iter().map(|p| far(*p, at)).fold(f64::MAX, f64::min)
    }
}
fn state(r: Seen, b: &UnitBody, k: &Clips, (g, blows): (&Gaits, &Blows), near: Option<&Champions>, t: f64) -> State {
    let blow = swing_of(r, k, (b.swings(), by_file(b.u.kind)), blows, t, |t| b.at(t));
    let doing = doing(b, k, blow, t);
    let legs = match doing {
        Doing::Dead(_) | Doing::Spawn(_) => false,
        Doing::Run | Doing::Idle => true,
        Doing::Blow(x) => k.leaves_some(&k.once(&[drawn(k, &x).0, "Attack1", "Attack2", "Idle1"], 0.)),
    };
    let legs = legs.then(|| match b.walked(t) {
        w if w.1 > 0. => Legs::Walk(g.of(k, w.1, b.u.id, rounds(k, g, b.u.id, w) as u32)),
        _ => Legs::Stand(k.stands(t, b.u.id, near.map(|n| n.nearest(r, b.at(t), t)))),
    });
    State { doing, blow, legs }
}
/// Whether it surely did nothing else since `from` than now, at `t`: most of them, most of the time, and nobody has to look closer then.
fn quiet(r: Seen, b: &UnitBody, k: &Clips, g: &Gaits, near: Option<&Champions>, now: &State, (from, t): (f64, f64)) -> bool {
    let since = |x: f64| from < x && x <= t;
    if let Doing::Dead(g) = now.doing {
        return !since(g as f64);
    }
    // (a ward that was just put down)
    if from < b.u.born as f64 + 10_000. || b.turned(from, t) {
        return false;
    }
    let (was, is) = (b.walked(from), b.walked(t));
    let legs = match &now.legs {
        Some(Legs::Walk(x)) => !x.anew() || rounds(k, g, b.u.id, was) as u32 == rounds(k, g, b.u.id, is) as u32,
        Some(Legs::Stand(x)) => x.since_before(from) && near.is_none_or(|n| k.woken(n.nearest(r, b.at(from), from)) == k.woken(n.nearest(r, b.at(t), t))),
        None => true,
    };
    // (it may have gone a step in between)
    let stood = is.1 > 0. || was.0 == is.0;
    legs && stood && was.1 == is.1 && now.blow.is_none_or(|x| ![x.start, x.went, ends(k, &x)].into_iter().any(since))
}
fn act(b: &UnitBody, k: &Clips, gaits: &Gaits, s: &State, t: f64) -> ovr_scene::stage::Act {
    let legs = s.legs.as_ref().map(|l| match l {
        Legs::Walk(g) => {
            // (it may stand by now: at the speed it had, its steps fade out)
            let (walked, speed) = b.walked(t);
            g.act(if speed > 0. { rounds(k, gaits, b.u.id, (walked, speed)) } else { walked / g.far() })
        }
        Legs::Stand(x) => x.act(t),
    });
    match (&s.doing, legs) {
        (Doing::Dead(g), _) => k.once(&["Death", "Death1", "Death_Base", "Idle1"], t - *g as f64),
        (Doing::Spawn(a), _) => k.once(&["Spawn", "Idle_In", "Idle1"], t - *a as f64),
        (Doing::Blow(x), legs) => blow_act(k, x, t, legs.unwrap_or_default()),
        (Doing::Run | Doing::Idle, legs) => legs.unwrap_or_default(),
    }
}
/// `under`: what it does besides.
fn blow_act(k: &Clips, x: &Blow, t: f64, under: ovr_scene::stage::Act) -> ovr_scene::stage::Act {
    let (clip, cast) = drawn(k, x);
    let at = moment(t - x.start, x.went - x.start, cast, x.rate);
    ovr_scene::stage::Act { t: at as f32, under: Some(Box::new(under)), ..k.once(&[clip, "Attack1", "Attack2", "Idle1"], 0.) }
}
/// Where it looks: at what it strikes, else where it goes or went. None: nothing says so.
fn look(r: Seen, b: &UnitBody, k: &Clips, blows: &Blows, t: f64) -> Option<f64> {
    let t = b.u.gone.map_or(t, |g| t.min(g as f64));
    look_after(r, b, swing_of(r, k, (b.swings(), by_file(b.u.kind)), blows, t, |t| b.at(t)), t)
}
/// `last`: its last blow.
fn look_after((r, view): Seen, b: &UnitBody, last: Option<Blow>, t: f64) -> Option<f64> {
    let way = b.way(t);
    if let Some(x) = last.filter(|x| t < x.went || way.is_none_or(|w| w.1 <= x.went)) {
        let (at, to) = (b.at(x.went.min(t)), r.place_for(view, x.target, x.went.min(t)));
        if let Some(to) = to.filter(|p| far(at, *p) > 1.) {
            return Some(towards(at, to));
        }
    }
    way.map(|(d, _)| d[0].atan2(d[1]).to_degrees())
}

/// What lies where it was thrown, and by which spell: it looks the way it flew, for a team that saw it thrown or saw it land. (To others it would tell
/// from where.)
const THROWN: (&str, &str) = ("OlafAxe", "OlafAxeThrow");
fn thrown(r: &Replay, u: &Unit, o: &Options) -> Option<f64> {
    let born = f64::from(u.born);
    let of = |s: &&ovr_player::format::Projectile| s.spell == THROWN.1 && Some(s.by) == u.owner && s.end.is_some_and(|e| e.abs_diff(u.born) < 100);
    let shot = (u.name.as_deref() == Some(THROWN.0)).then(|| [born, born - 1000.].iter().find_map(|t| r.shots_since(born - 2000., *t).find(of)))??;
    let to = shot.to.map(f64::from);
    let told = o.view.is_none_or(|v| v == u.team) || r.visible_to(o.view, shot.by.into(), shot.t.into()) || (o.lit)(shot.end?.into(), to);
    told.then(|| towards(shot.from.map(f64::from), to))
}
/// Its body has a size and shows nothing: the orb that Syndra's Q leaves, which her E pushes. (Of others like it some would tell what no player sees.)
const MARKED: &str = "syndrasphere";
/// The radius of the plain mark for what has the model `file`, if it gets one.
pub(crate) fn mark(o: &Options, file: &str) -> Option<f32> {
    file.rsplit('/').next().filter(|n| *n == MARKED).and_then(|_| (o.model)(file)).map(|m| m.size.radius)
}
/// Things of the game without a body. The one of the sun disc is only there to be clicked.
const NO_BODY: [&str; 4] = ["sru_crabward", "hexgate_exit", "sruap_mapprop", "azirtowerclicker"];

/// `only`: those at such a place, and only where they are, not what they do.
pub fn units(r: &Replay, t: f64, o: &Options, only: Option<&dyn Fn([f64; 2]) -> bool>, s: &mut Stage) {
    let seen = (r, o.view);
    let ms = t.max(0.) as Ms;
    let champions = Champions::default();
    for b in r.unit_bodies(t) {
        let u = b.u;
        let at = b.at(u.gone.map_or(t, |g| t.min(g as f64)));
        if only.is_some_and(|near| !near(at)) {
            continue;
        }
        let at = at.map(|x| x as f32);
        if let Some(v) = o.view.filter(|v| *v != u.team) {
            // a body is seen where it was seen fall
            let last = u.gone.map_or(ms, |g| ms.min(g.saturating_sub(1)));
            if u.crystals() {
                if !(o.lit)(last.into(), at.map(f64::from)) {
                    continue;
                }
            } else if !u.seen[(v == Team::Red) as usize].iter().any(|x| x.0 <= last && last < x.1) {
                continue;
            }
        }
        let name = name(u);
        if name.is_empty() || NO_BODY.contains(&&*name) || helper(r, &name) {
            continue;
        }
        let file = if u.crystals() {
            crate::crystals::model(o, u.team)
        } else if name == CLONE { crate::champion::model(o, CLONE, worn(r, u)) } else { model(o, &body(u, o.colours)) };
        let k = Clips { t: o.timings.of(&name), model: (o.model)(&file), ..Default::default() };
        let dead = u.gone.filter(|g| *g <= ms).map(|g| t - g as f64);
        // what has no clip for its end is gone at once
        let stays = if k.t.is_some() && !k.has("Death") { 0. } else { GONE };
        if dead.is_some_and(|d| d >= stays) {
            continue;
        }
        if only.is_some() {
            s.actors.push(Actor { id: u.id, model: file, at, scale: 1., ..Default::default() });
            continue;
        }
        let near = k.sleeps().then_some(&champions);
        let (gaits, blows) = (Gaits::default(), Blows::default());
        let now = state(seen, &b, &k, (&gaits, &blows), near, t);
        let turn = {
            // turned at its speed since a little while ago
            let from = t - 1000. * 180. / crate::TURN;
            let now = if dead.is_some() { look(seen, &b, &k, &blows, t) } else { look_after(seen, &b, now.blow, t) };
            // (one that stands and never struck looks where it did)
            let still = b.swings().is_empty() && dead.is_none() && !b.turned(from, t) && b.walked(from).0 == b.walked(t).0;
            let was = if from > u.born as f64 && !still { look(seen, &b, &k, &blows, from) } else { None };
            match (was, now) {
                (Some(a), Some(z)) if ((a - z + 180.).rem_euclid(360.) - 180.).abs() > 2. => {
                    const STEPS: usize = 6;
                    let step = (t - from) / STEPS as f64;
                    (1..=STEPS).fold(a, |at, i| turned(at, look(seen, &b, &k, &blows, from + step * i as f64).unwrap_or(at), step))
                }
                // (nobody said: to where the camera stands)
                (_, z) => z.or_else(|| thrown(r, u, o)).unwrap_or(if u.crystals() { crate::crystals::looks(u.team) } else { 180. }),
            }
        };
        let long = |_: &State, s: &State| if matches!(s.doing, Doing::Blow(_)) { BLEND_QUICK } else { BLEND };
        let before = |t: f64| (t >= u.born as f64).then(|| state(seen, &b, &k, (&gaits, &blows), near, t));
        if let Some(radius) = mark(o, &file).filter(|_| dead.is_none()) {
            let [r, g, b] = crate::spells::colour(o.colours.shown(u.team), 0);
            let disc = |inner, alpha| Drawn { shape: Shape::Disc { at, radius, inner, turn: 0., angle: std::f32::consts::PI }, colour: [r, g, b, alpha], glows: false, lit: 0. };
            s.shapes.extend([disc(0., 0.3), disc(0.86, 0.85)]);
        }
        s.actors.push(Actor {
            id: u.id,
            model: file,
            at,
            height: None,
            lift: 0.,
            turn: (turn as f32).to_radians(),
            scale: 1.,
            before: if quiet(seen, &b, &k, &gaits, near, &now, (t - BLEND, t)) { vec![] } else { blended(t, &now, long, before, |d| act(&b, &k, &gaits, d, t)) },
            now: if u.crystals() && dead.is_none() { crate::crystals::act(&k, t - u.born as f64) } else { act(&b, &k, &gaits, &now, t) },
            alpha: (dead.map_or(1., |d| ((stays - d) / FADE).clamp(0., 1.)) * crate::wards::solid(u, t)) as f32,
            tint: [1.; 3],
            outline: None,
            parts: vec![],
            speed: Some(b.walked(t).1 as f32),
            // (here only who is seen; what dies is gone soon. Crystals that are drawn at the edge of the light are as dark as their turret)
            seen: !u.crystals(),
        });
    }
}

/// `only`: those at such a place, and only where they are, not what they do.
pub fn buildings(r: &Replay, t: f64, o: &Options, only: Option<&dyn Fn([f64; 2]) -> bool>, s: &mut Stage) {
    let ms = t.max(0.) as Ms;
    let all = r.tables().map_or(&[][..], |t| &t.buildings);
    for (n, thing) in o.things.iter().enumerate() {
        let at = [thing.at[0] as f64, thing.at[2] as f64];
        if only.is_some_and(|near| !near(at)) {
            continue;
        }
        let near = |b: &Building| far(b.at.map(f64::from), at);
        let i = (0..all.len()).filter(|i| near(&all[*i]) < SAME).min_by(|a, b| near(&all[*a]).total_cmp(&near(&all[*b])));
        let file = thing_look(&thing.model, o.colours);
        // (the nexuses are not among `all`; their number is the one that blows call them by, if the file tells it. Without one: above the champions and below
        // the units)
        let core = || r.all_buildings().find(|b| b.kind == BuildingKind::Core && near(b) < SAME);
        let id = i.map(|i| &all[i]).or_else(core).map_or(1000 + n as u32, |b| b.id);
        if only.is_some() {
            s.actors.push(Actor { id, model: file.into_owned(), at: at.map(|x| x as f32), height: Some(thing.at[1]), scale: thing.scale, ..Default::default() });
            continue;
        }
        let k = Clips { t: o.timings.of(thing.model.rsplit('/').next().unwrap_or("")), model: (o.model)(&file), ..Default::default() };
        let changed = i.and_then(|i| all[i].standing.iter().rev().find(|x| x.0 <= ms));
        let strikes = i.map_or(&[][..], |i| r.building_swings(i));
        let now = match changed {
            Some((t0, false)) => k.once(&["Death", "Destroyed", "Idle1"], t - *t0 as f64),
            _ => {
                let turret = Clips { t: o.timings.of("turret"), ..Default::default() };
                let x = swing_of((r, o.view), &turret, (strikes, true), &Blows::default(), t, |_| at).filter(|x| t < x.start + 1000.);
                x.map_or_else(|| k.idle(t, n as u32), |x| blow_act(&k, &x, t, k.idle(t, n as u32)))
            }
        };
        s.actors.push(Actor {
            id,
            model: file.into_owned(),
            at: at.map(|x| x as f32),
            height: Some(thing.at[1]),
            lift: 0.,
            turn: thing.turn,
            scale: thing.scale,
            now,
            before: vec![],
            alpha: 1.,
            tint: [1.; 3],
            outline: None,
            parts: vec![],
            speed: Some(0.),
            // (it stands there also when nobody sees it)
            seen: false,
        });
    }
}
