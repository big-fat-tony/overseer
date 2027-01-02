//! What shots, casts and hits look like, for who has the files of it (`ovr_scene::effects`): which effect is where at a moment. A shot that has one
//! of its own loses its streak; whatever has none keeps it. The ground of the spells stays as `spells` draws it.
use crate::clips::{elf, Clips};
use crate::fog::{alive, known_place, seen};
use crate::laid::{around, held, laid, left, lies};
use crate::presses;
use crate::spells::{ahead, broken, burst_at, chain, ended, far_flying, missile_at, outside, reaches, shown, thrown, Of, Shown, CHAIN, CHEST, NEAR};
use crate::step::BODY;
use crate::{far, unit, Options};
use ovr_player::format::*;
use ovr_player::{Lasts, Replay, Swing};
use ovr_scene::alone::{home, ALONE};
use ovr_scene::effects::{Effect, Effects, Form, On, Played, Use};
use ovr_scene::stage::{Actor, Shape, Stage};
use ovr_scene::{name_and, name_hash, Area, Course, Kind, Timings};

pub use ovr_scene::alone::{OTHER, SHARED};

type At = [f64; 2];
/// Height of the top of a turret.
const TOP: f64 = 420.;
/// Milliseconds after its end that something of a shot, a hit or a cast may still be seen.
const AFTER: Ms = 1500;
/// Damage of one spell on one body closer together than this is one hit: burning, or a beam.
const AGAIN: Ms = 700;
/// The hits of one press of Zeri's Q lie at most 0.2 s apart, those of two presses 0.35 s at least.
const VOLLEY: Ms = 300;
/// So long before the blow of an attack lands its swing is seen.
const SWING: f64 = 120.;
/// What is worn may be seen so many milliseconds after it is gone.
const WORN: Ms = 1000;
/// After the name of a part that a champion casts by itself: its look where they stand then, the way it is aimed.
pub(crate) const PART: &str = "/part";
/// After the name of a spell: its look from its second dash on, see [`crate::champion::second_dash`].
const DASHES: &str = "/dash";
/// After the name of a thing: its look to the other team.
pub const FOE: &str = "/foe";
/// After the name of a spell: what only the team of whoever casts it may see of it, as it tells where they are or that they go unseen. Nobody else gets it, and
/// an older page knows no such name and shows nothing.
const OURS: &str = "/ours";
/// After the name of what lasts: its look on whoever gave it to themselves, where that is another than on a teammate.
const SELF: &str = "/self";
/// Behind the name of a spell: what is seen where it landed once more, [`Use::start`](ovr_scene::effects::Use::start) seconds after that.
const THEN: &str = "/then";
/// Casts are looked for this far back, twice: what the replay can be asked for at once.
const BACK: Ms = 3000;
/// A hit that shows once after each cast comes this soon after it: in 71 games all of them took 0.9 s at most, and what was none of theirs 1.5 s or more.
const SOON: Ms = 1000;
/// So many times as far for what is sent across the whole map.
const SCOUTS: Ms = 5;
/// Damage to a minion or a monster this close to the moment a spell hits, in milliseconds, comes from the spell; the shots of it reach further.
const CLOSE: f64 = 90.;
/// So far off, on the map, the head of a streak may be that belongs to an effect.
const SAME: f32 = 40.;

pub struct Looks<'a> {
    /// The effects of a file by its name, "jinx_4" or "turret"; None: not there, or not yet.
    pub file: &'a dyn Fn(&str) -> Option<&'a Effects>,
    /// Whose own shots, and those at him, are always as strong; how strong the others are.
    pub me: Option<u8>,
    pub others: f32,
}
/// How strong a look is, and whether it is of whom the picture follows, or at them.
pub(crate) type Strong = (f32, bool);
/// Something that flies, or has just arrived.
#[derive(Clone, Debug)]
pub struct Shot {
    pub by: Who,
    /// The key of its spell; SLOT_OTHER: an attack.
    pub slot: u8,
    /// Lower case name of what flies.
    pub spell: String,
    /// The files that may have its look, the first that is there counts.
    pub files: [String; 2],
    pub start: f64,
    /// When it arrives, or did.
    pub end: f64,
    pub from: [f32; 3],
    pub at: [f32; 3],
    /// Whom it is known to hit at its end.
    pub hits: Option<Who>,
    /// `start` is when it left, not when it came into sight.
    pub as_it_left: bool,
    /// Units a second it is pulled down by each second; 0: it flies flat. `from` and `at` are as high as that takes it.
    pub pull: f32,
}
/// Seconds that a throw takes at most. A record with a longer one has a speed that is none (Hwei's W: 1 unit a second), and flies flat.
const THROW: f64 = 3.;
/// How high above its flat way what is thrown is, `s` seconds of `whole` after it left: it comes down where and when the flat one does.
fn risen(pull: f32, s: f64, whole: f64) -> f32 {
    let s = s.clamp(0., whole.max(0.));
    pull / 2. * (s * (whole - s).max(0.)) as f32
}
impl Shot {
    /// Thrown at `left`, and down again at `down` if nothing stops it. Only how high it is changes, never where it is on the map or when it ends.
    fn lobbed(mut self, pull: f32, left: f64, down: f64, t: f64) -> Shot {
        let pull = if down - left > THROW * 1000. { 0. } else { pull };
        let up = |t: f64| risen(pull, (t - left) / 1000., (down - left) / 1000.);
        self.from[1] += up(self.start);
        self.at[1] += up(t.min(self.end));
        self.pull = pull;
        self
    }
}
/// "jinx_4", and the one to take where that is missing.
pub fn files(r: &Replay, h: u8) -> Option<[String; 2]> {
    let p = r.meta()?.players.get(h as usize)?;
    let name = p.champion.to_lowercase();
    Some([format!("{name}_{}", p.skin.unwrap_or(0)), format!("{name}_0")])
}
fn side(h: u8) -> Team {
    if h < 5 {
        Team::Blue
    } else {
        Team::Red
    }
}
/// The name of an attack, as the lists of the champion's file have it.
pub(crate) fn attack(timings: &Timings, name: &str, slot: Option<u8>, hash: Option<u32>) -> Option<String> {
    let t = timings.of(name)?;
    if let Some(h) = hash {
        let own = t.attacks.iter().chain(&t.crits).map(|s| &s.spell).chain(t.spells.iter().map(|s| &s.name));
        return own.into_iter().find(|n| elf(n) == h).cloned();
    }
    let s = match slot {
        Some(s @ SLOT_ATTACK..SLOT_CRIT) => t.attacks.get((s - SLOT_ATTACK) as usize),
        Some(s @ SLOT_CRIT..) => t.crits.get((s - SLOT_CRIT) as usize),
        _ => None,
    };
    s.or(t.attacks.first()).map(|s| s.spell.clone())
}
/// The name of what this attack is: that of a state, if one makes it another, else its own.
pub(crate) fn makes(timings: &Timings, name: &str, k: &Clips, a: &Attack) -> Option<String> {
    k.instead(a).map(|s| s.name.clone()).or_else(|| attack(timings, name, a.slot, a.spell))
}
pub(crate) fn on(o: &Options, p: At, up: f64) -> [f32; 3] {
    let [x, z] = p.map(|v| v as f32);
    [x, (o.ground)(x, z) + up as f32, z]
}
/// How high a look of a hit sits on this one: at the bone the game says, as high as that is on their body.
fn sits(r: &Replay, t: f64, o: &Options, e: &Effects, u: &ovr_scene::effects::Use, who: Who) -> f64 {
    let body = unit::of_whom(r, t, o, who);
    up_to(body.and_then(|n| o.timings.of(&n)?.height(e.bone(u))), e.bone(u))
}
/// As high as it is `known`, else before the chest; what is told to sit on the ground does so on everybody.
pub(crate) fn up_to(known: Option<f32>, bone: u32) -> f64 {
    known.map_or(if bone == name_hash(ovr_scene::GROUND) { 0. } else { CHEST }, f64::from)
}
/// How high somebody is in the air as far as the followed team knows: as they were when it saw them last. Only a champion is ever thrown.
pub(crate) fn aloft(r: &Replay, t: f64, o: &Options, who: Who) -> f64 {
    let Some(h) = u8::try_from(who).ok().filter(|h| usize::from(*h) < PLAYERS) else { return 0. };
    crate::fog::last_seen(r, o, who, t).map_or(0., |t| crate::aloft::lift(r, t, o, h).into())
}
/// What hangs on somebody rises with them, as does the end of a bond that is tied to them. What of it lies on the ground is drawn there all the same.
pub(crate) fn rise(r: &Replay, t: f64, o: &Options, s: &mut Stage) {
    if o.timings.throws.is_empty() {
        return;
    }
    let all: Vec<(Who, [f32; 2], f32)> = s.actors.iter().filter(|a| a.id < PLAYERS as Who).map(|a| (a.id, a.at, a.lift)).collect();
    let up: Vec<_> = all.iter().filter(|a| a.2 > 0.).collect();
    for p in &mut s.effects {
        if let Some((_, _, lift)) = up.iter().find(|u| (u.1[0] - p.tied[0]).hypot(u.1[1] - p.tied[2]) < 1.) {
            p.tied[1] += lift;
        }
        let Some((who, _, lift)) = p.worn.and_then(|w| all.iter().find(|u| u.0 == w)) else { continue };
        // (one that stays behind began where they were then, also if they are down again by now)
        p.from[1] += if p.from == p.at { *lift } else { aloft(r, t - 1000. * f64::from(p.age), o, *who) as f32 };
        p.at[1] += lift;
        // (the ground of a spell stays on the ground)
        if p.of.is_none() {
            p.up = *lift;
        }
    }
}
/// How high a shot is that left at `up` and has `k` of its way behind it, 0-1: it arrives where a hit sits on whom it flies at.
pub(crate) fn sinks(r: &Replay, t: f64, o: &Options, who: Who, (up, k): (f64, f64)) -> f64 {
    let there = unit::of_whom(r, t, o, who).and_then(|n| o.timings.of(&n)?.height(0)).map_or(CHEST, f64::from);
    up + k * (there + aloft(r, t, o, who) - up)
}

/// Where they came into sight after `t`, at which nobody of the team that looks saw them: only from there on does it know of them. (That may be in the next
/// part of the game.) None: they did not, then they stay where they were seen last.
fn came_out(r: &Replay, o: &Options, h: u8, t: f64) -> Option<At> {
    let parts = [t, t + f64::from(SEGMENT_MS)].into_iter().filter_map(|x| r.champion_body(h, x));
    let first = parts.flat_map(|b| b.c.seen.iter().map(|x| f64::from(x.0))).filter(|x| *x > t).reduce(f64::min);
    first.and_then(|x| r.place_of(h.into(), x)).or_else(|| known_place(r, o, h.into(), t))
}
/// Where the shot of a champion's attack begins, and how high over the ground: where it left their body, or before the chest of who stood at `from`.
/// It stays there however long it flies, and whatever the one it is meant for does.
pub(crate) fn start(r: &Replay, o: &Options, h: u8, attack: &str, (fired, at): (f64, Who), from: At) -> (At, f64) {
    if !seen(r, o, h.into(), fired) {
        return (came_out(r, o, h, fired).unwrap_or(from), CHEST);
    }
    let start = crate::champion::leaves(r, o, h, attack, fired, known_place(r, o, at, fired));
    start.map_or((from, CHEST), |[x, y, z]| ([x.into(), z.into()], (y - (o.ground)(x, z)).into()))
}
/// Whether an attack sends this out by itself, as wide as it is: the replay has each, with its own way. All other shots of attacks go to whom they are
/// meant for.
fn is_pellet(o: &Options, champion: &str, spell: &str) -> bool {
    spell.contains("attack") && o.timings.of(champion).and_then(|x| x.spell(spell)).is_some_and(|s| !s.area.half.is_empty())
}
/// Whether the replay has the pellets of the attack of `h` that was let go at `fired`: nothing else flies then.
pub(crate) fn pellets(r: &Replay, o: &Options, h: u8, champion: &str, fired: Ms) -> bool {
    let all = r.recent_shots(f64::from(fired + TOGETHER), 2 * TOGETHER);
    all.iter().any(|m| m.by == h && m.t.abs_diff(fired) <= TOGETHER && is_pellet(o, champion, &m.spell.to_lowercase()))
}
/// An attack and its pellets have the same moment in the replay, give or take these milliseconds.
const TOGETHER: Ms = 5;
/// Where the look of a shot begins and where it is. The way of a pellet begins in the middle of who shoots: it is seen to leave the gun, and comes onto
/// its way as it flies.
fn out_of_the_gun(r: &Replay, o: &Options, x: &Shot, there: &dyn Fn(Who) -> bool) -> ([f32; 3], [f32; 3]) {
    let gun = || {
        let h = u8::try_from(x.by).ok().filter(|h| (*h as usize) < PLAYERS && x.as_it_left && there(x.by))?;
        let name = r.meta()?.players.get(h as usize)?.champion.to_lowercase();
        let fired = is_pellet(o, &name, &x.spell).then_some(x.start)?;
        crate::champion::leaves(r, o, h, &x.spell, fired, Some([x.at[0].into(), x.at[2].into()]))
    };
    gun().map_or((x.from, x.at), |g| {
        let come = (((x.at[0] - x.from[0]).hypot(x.at[2] - x.from[2])) / ONTO_ITS_WAY).min(1.);
        (g, std::array::from_fn(|i| x.at[i] + (1. - come) * (g[i] - x.from[i])))
    })
}
/// After how many units a pellet is on its way.
const ONTO_ITS_WAY: f32 = 300.;
/// All that flies at `t`, and what has arrived in the last moments; of those whose shots are in the picture. `there`: who is in it.
pub fn shots<'a>(r: &'a Replay, t: f64, o: &Options<'a>, there: &dyn Fn(Who) -> bool) -> Vec<Shot> {
    let mut out = vec![];
    let ms = t.max(0.) as Ms;
    let (recent, cast): (Vec<_>, Vec<_>) = (r.recent_shots(t, AFTER).into_iter().collect(), r.casts(t, 3000).collect());
    for h in 0..PLAYERS as u8 {
        let Some(files) = files(r, h) else { continue };
        // (of somebody out of sight only what flies over ground they see, and nothing that tells where they are)
        let known = o.view.is_none_or(|v| v == side(h)) || there(h.into());
        let name = &r.meta().map_or("", |m| &m.players[h as usize].champion).to_lowercase();
        let of = o.timings.of(name);
        for m in recent.iter().filter(|m| m.by == h && m.speed > 0) {
            let spell = m.spell.to_lowercase();
            if crate::spells::around_a_wall(&spell) {
                continue;
            }
            // (the shots of attacks come from the attacks)
            let pellet = is_pellet(o, name, &spell);
            if spell.contains("attack") && !pellet {
                continue;
            }
            let (from, to) = (m.from.map(f64::from), m.to.map(f64::from));
            let whole = m.t as f64 + far(from, to) / m.speed as f64 * 1000.;
            let f = Of { r, known: of, by: h, view: o.view, lit: o.lit };
            let end = m.end.map(f64::from).or_else(|| f.met(m, t).filter(|_| known)).unwrap_or(whole);
            let flies = || Some((f.comes_from(m, t)?, missile_at(r, o, m, t.min(end))?));
            if chain(m) {
                // (from the one who threw it to whom it holds, as long as both are in sight)
                let place = |w: Who| r.place_of(w, t.min(end)).filter(|_| there(w));
                let ends = f.holds_on(m, t.min(end)).and_then(|w| Some((place(h.into())?, place(w)?)));
                let one = |(a, b)| Shot {
                    by: h.into(),
                    slot: m.slot,
                    spell,
                    files: files.clone(),
                    start: m.t.into(),
                    end,
                    from: on(o, a, CHEST),
                    at: on(o, b, CHEST),
                    hits: None,
                    as_it_left: true,
                    pull: 0.,
                };
                out.extend(ends.map(one));
                continue;
            }
            if let Some(((start, from), at)) = if known { flies() } else { f.glimpsed(m, t).map(|x| ((x.0, x.1), x.2)) } {
                // (gone before it was there: something was in its way)
                let x = Shot {
                    by: h.into(),
                    slot: if known { f.cast_of(m, t).1 } else { m.slot },
                    spell,
                    files: files.clone(),
                    start,
                    end,
                    from: on(o, from, CHEST),
                    at: on(o, at, CHEST),
                    hits: None,
                    as_it_left: start == f64::from(m.t),
                    pull: 0.,
                };
                // (an arc tells how far it goes: only whoever saw it thrown knows that, wherever the one who threw it is now)
                let pull = if seen(r, o, h.into(), m.t.into()) { of.map_or(0., |x| x.pull(&m.spell)) } else { 0. };
                out.push(x.lobbed(pull, m.t.into(), whole, t));
            }
        }
        let f = Of { r, known: of, by: h, view: o.view, lit: o.lit };
        if !known {
            continue;
        }
        for c in cast.iter().copied().filter(|c| c.by == h && c.slot < SLOT_OTHER).chain(f.let_loose(t)).chain(long_ago(&f, t)) {
            let Some(Shown::Flies(x)) = shown(r, o, c).filter(|_| c.t as f64 <= t) else { continue };
            if t < x.go {
                continue;
            }
            let end = ended(r, o, c).unwrap_or(f64::MAX).min(x.ends());
            let long = x.area.flown(((t.min(end) - x.go) / 1000.) as f32).unwrap_or(0.) as f64;
            let at = ahead(x.from, x.to, long.min(far(x.from, x.to)));
            // (one that left out of sight only from where it came over ground they see)
            let Some((start, from)) = f.flight_from(&x, Some(end), t) else { continue };
            // (of several missiles each has its own look: Corki's every third is a large one)
            let form = f.spell(&c.spell).and_then(|s| f.formed(s, c));
            let own = f.spell(&c.spell).and_then(|s| crate::spells::own(&f, &s.area, c, crate::spells::rank(&f, c, x.go), &f.launched(c, &s.root), f64::MAX)).map(|x| x.1);
            let one = Shot {
                by: h.into(),
                slot: c.slot,
                spell: own.unwrap_or_else(|| form.map_or(&c.spell, |s| &s.name)).to_lowercase(),
                files: files.clone(),
                start,
                end,
                from: on(o, from, CHEST),
                at: on(o, at, CHEST),
                hits: None,
                as_it_left: start == x.go,
                pull: 0.,
            };
            out.push(one.lobbed(of.map_or(0., |k| k.pull(&c.spell)), x.go, x.ends(), t));
        }
        let lob = |x: Shot| {
            let (pull, left, down) = (of.map_or(0., |k| k.pull(&x.spell)), x.start, x.end);
            x.lobbed(pull, left, down, t)
        };
        out.extend(cast.iter().filter(|c| c.by == h && there(h.into())).filter_map(|c| at_target(r, t, o, c, &files)).map(lob));
        out.extend(cast.iter().filter(|c| c.by == h && c.slot < SLOT_OTHER).filter_map(|c| onto(r, t, o, c, &files)).map(lob));
        if o.view.is_none_or(|v| v == side(h)) {
            let old = (0..SCOUTS).filter_map(|n| Some(t - f64::from(n * BACK)).filter(|t| *t >= 0.));
            out.extend(old.flat_map(|x| r.casts(x, BACK)).filter(|c| c.by == h).filter_map(|c| scout(r, t, o, c, &files)));
        }
        let Some(b) = r.champion_body(h, t).filter(|_| there(h.into())) else { continue };
        for a in b.c.attacks.iter().filter(|a| a.fired.is_some_and(|f| f <= ms)) {
            let (Some(f), Some(hit), Some(u)) = (a.fired, a.hit, a.target) else { continue };
            if ms >= hit + AFTER || hit <= f {
                continue;
            }
            let now = t.min(hit as f64);
            let k = (now - f as f64) / (hit - f) as f64;
            if let (Some(from), Some(to), Some(spell)) = (r.place_of(h.into(), f as f64), known_place(r, o, u, now), attack(o.timings, name, a.slot, a.spell)) {
                let (from, up) = start(r, o, h, &spell, (f.into(), u), from);
                let at = std::array::from_fn(|i| from[i] + k * (to[i] - from[i]));
                out.push(lob(Shot {
                    by: h.into(),
                    slot: SLOT_OTHER,
                    spell,
                    files: files.clone(),
                    start: f.into(),
                    end: hit.into(),
                    from: on(o, from, up),
                    at: on(o, at, sinks(r, now, o, u, (up, k))),
                    hits: Some(u),
                    as_it_left: true,
                    pull: 0.,
                }));
            }
        }
    }
    // (`other`: it has the colour of the other side)
    let mut swings = |name: &str, other: bool, file: String, id: Who, (all, filed): (&[Swing], bool), stands: &dyn Fn(f64) -> At, up: f64| {
        let k = Clips { t: o.timings.of(name), ..Default::default() };
        let key = |x: &Swing| x.hit.or(x.start).unwrap_or(0);
        let from = all.partition_point(|x| key(x) + AFTER + 2500 <= ms);
        for one in all[from..].iter().take_while(|x| key(x) < ms + 2500).filter(|x| x.hit.is_none_or(|h| h + AFTER > ms)) {
            let Some((x, fell)) = unit::flown((r, o.view), &k, one, filed, t, stands) else { continue };
            let end = x.hit as f64;
            // (it goes to where they fell)
            let now = t.min(end).min(fell.map_or(end, |f| f64::from(f) - 1.));
            if end <= x.went || ms >= x.hit + AFTER {
                continue;
            }
            let k = (t.min(end) - x.went) / (end - x.went);
            if let (Some(to), Some(spell)) = (known_place(r, o, x.target, now), attack(o.timings, name, one.slot, None)) {
                let spell = if other { spell + OTHER } else { spell };
                let a = stands(x.went);
                let at = std::array::from_fn(|i| a[i] + k * (to[i] - a[i]));
                let (from, at) = (on(o, a, up), on(o, at, sinks(r, now, o, x.target, (up, k))));
                out.push(Shot {
                    by: id,
                    slot: SLOT_OTHER,
                    spell,
                    files: [file.clone(), name.into()],
                    start: x.went,
                    end,
                    from,
                    at,
                    // (a minion's flashes also on who lies there; of a turret's no picture shows it)
                    hits: (fell.is_none() || r.unit_body(id, t).is_some()).then_some(x.target),
                    as_it_left: true,
                    pull: 0.,
                });
            }
        }
    };
    for b in r.unit_bodies(t).filter(|b| there(b.u.id) && !b.swings().is_empty()) {
        let name = unit::name(b.u);
        let look = unit::looks_like(b.u, o.colours);
        swings(&name, look != name, look.to_string(), b.u.id, (b.swings(), ovr_player::by_file(b.u.kind)), &|t| b.at(t), CHEST / 2.);
    }
    for (i, b) in r.tables().map_or(&[][..], |t| &t.buildings).iter().enumerate().filter(|b| b.1.kind != BuildingKind::Crystal) {
        let file = if o.colours.shown(b.team) == Team::Red { "turret_3" } else { "turret" };
        swings("turret", false, file.into(), b.id, (r.building_swings(i), true), &|_| b.at.map(f64::from), TOP);
    }
    out
}
/// The casts of what flies across the map, from [`BACK`] before `t` on: they are looked for as long as the slowest takes from corner to corner.
fn long_ago<'a>(f: &Of<'a>, t: f64) -> impl Iterator<Item = &'a Cast> {
    let (r, by, known) = (f.r, f.by, f.known);
    let flies = move |c: &&Cast| c.by == by && c.slot < SLOT_OTHER && known.and_then(|k| k.spell(&c.spell)).is_some_and(|s| far_flying(&s.area, c.slot));
    (1..SCOUTS).map(move |n| t - f64::from(n * BACK)).filter(|t| *t >= 0.).flat_map(move |x| r.casts(x, BACK)).filter(flies)
}
/// What flies to where it was sent and hits nobody, as Ashe's hawk: its record says how fast, but no width and no range, and the replay has no shot of
/// it. Only for its own team: to the other one its way would tell more than they saw.
fn scout(r: &Replay, t: f64, o: &Options, c: &Cast, files: &[String; 2]) -> Option<Shot> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(c.by as usize)?.champion.to_lowercase()), by: c.by, view: o.view, lit: o.lit };
    let harmless = |a: &Area| a.flies && a.kind == Kind::Line && a.half.is_empty() && a.radius.is_empty() && a.range.is_empty();
    let s = f.spell(&c.spell).filter(|s| c.slot < SLOT_OTHER && !broken(c, t) && harmless(&s.area))?;
    let (to, go) = (c.aim?.map(f64::from), f.goes(&s.area, c));
    if t < go || !f.launched(c, &s.root).is_empty() {
        return None;
    }
    let from = r.place_of(c.by.into(), go)?;
    let end = go + s.area.takes(far(from, to) as f32)? as f64 * 1000.;
    if t >= end + f64::from(AFTER) {
        return None;
    }
    let at = ahead(from, to, s.area.flown(((t.min(end) - go) / 1000.) as f32)? as f64);
    let (from, at) = (on(o, from, CHEST), on(o, at, CHEST));
    Some(Shot {
        by: c.by.into(),
        slot: c.slot,
        spell: c.spell.to_lowercase(),
        files: files.clone(),
        start: go,
        end,
        from,
        at,
        hits: None,
        as_it_left: true,
        pull: 0.,
    })
}
/// What is thrown onto its area, as Lux' E, where the replay has no shot of it: as its streak flies. Only if the team saw it leave.
fn onto(r: &Replay, t: f64, o: &Options, c: &Cast, files: &[String; 2]) -> Option<Shot> {
    let (from, to, go, end) = thrown(r, o, c).filter(|x| x.2 <= t && seen(r, o, c.by.into(), x.2))?;
    let at = ahead(from, to, far(from, to) * ((t - go) / (end - go)).min(1.));
    let (from, at) = (on(o, from, CHEST), on(o, at, CHEST));
    Some(Shot {
        by: c.by.into(),
        slot: c.slot,
        spell: c.spell.to_lowercase(),
        files: files.clone(),
        start: go,
        end,
        from,
        at,
        hits: None,
        as_it_left: true,
        pull: 0.,
    })
}
/// The shot of a spell cast at somebody, for those whose shot the replay does not have, as Miss Fortune's Q or Annie's: from who cast it to where the
/// target is known to be, as fast as its record says, just as `spells` lets the streak of such a spell fly.
fn at_target(r: &Replay, t: f64, o: &Options, c: &Cast, files: &[String; 2]) -> Option<Shot> {
    let f = Of { r, known: o.timings.of(&r.meta()?.players.get(c.by as usize)?.champion.to_lowercase()), by: c.by, view: o.view, lit: o.lit };
    let s = f.spell(&c.spell).filter(|s| c.slot < SLOT_OTHER && !c.stopped && s.area.flies && matches!(s.area.kind, Kind::Target | Kind::Cone))?;
    let (who, go) = (c.target.filter(|w| *w != c.by as Who)?, f.goes(&s.area, c));
    if t < go || !seen(r, o, c.by.into(), go) || !f.launched(c, &s.root).is_empty() {
        return None;
    }
    let from = r.place_of(c.by.into(), go)?;
    let arrives = |at: At| Some(go + s.area.delay.unwrap_or(0.) as f64 * 1000. + s.area.takes(far(from, at) as f32)? as f64 * 1000.);
    // (as long as it flies it goes after them)
    let usual = arrives(known_place(r, o, who, t.min(arrives(known_place(r, o, who, go)?)?))?)?;
    // (the damage says when it was there, if it is one that the team sees)
    let hurt = |d: &&Dealt| d.to == who && who < PLAYERS as Who && d.spell.as_deref().and_then(|n| f.spell(n)).is_some_and(|x| x.root == s.root);
    let told = r.dealt(c.by, usual - NEAR, usual + NEAR).filter(hurt).map(|d| d.t as f64).filter(|x| seen(r, o, who, *x));
    let told = told.min_by(|a, b| (a - usual).abs().total_cmp(&(b - usual).abs()));
    if told.is_none() && f.fell_before(c, &s.root, go, go) {
        return None;
    }
    let end = told.unwrap_or(usual).max(go + 1.);
    let (now, k) = (t.min(end), ((t - go) / (end - go)).min(1.));
    let to = known_place(r, o, who, now)?;
    let boned = f.known.is_some_and(|k| k.from_bone(&c.spell).is_some());
    let (from, up) = if boned { start(r, o, c.by, &c.spell, (go, who), from) } else { (from, CHEST) };
    let at = std::array::from_fn(|i| from[i] + k * (to[i] - from[i]));
    // (its hits come from the damage, as those of all spells)
    let (from, at) = (on(o, from, up), on(o, at, sinks(r, now, o, who, (up, k))));
    Some(Shot {
        by: c.by.into(),
        slot: c.slot,
        spell: c.spell.to_lowercase(),
        files: files.clone(),
        start: go,
        end,
        from,
        at,
        hits: None,
        as_it_left: true,
        pull: 0.,
    })
}
/// How much does a shot lose without light at `t`? As the plain drawing of it.
fn dark(r: &Replay, o: &Options, x: &Shot, t: f64) -> f32 {
    let building = || r.tables()?.buildings.iter().find(|b| b.id == x.by).map(|b| b.team);
    let Some(by) = (if x.by < PLAYERS as Who { Some(side(x.by as u8)) } else { r.unit_body(x.by, t).map(|b| b.u.team).or_else(building) }) else { return 0. };
    // (what the dodge list shows)
    if o.bare.iter().any(|b| Who::from(b.0) == x.by && b.1 == x.slot) {
        return 0.;
    }
    let (from, at) = ([x.from[0], x.from[2]].map(f64::from), [x.at[0], x.at[2]].map(f64::from));
    crate::spells::hidden(r, o.view, by, at, far(from, at) / (t.min(x.end) - x.start).max(1.), t)
}
pub(crate) fn seed(by: Who, start: f64, what: u32) -> u32 {
    (by.wrapping_mul(0x9e37_79b1) ^ (start as u32).wrapping_mul(0x85eb_ca6b)).rotate_left(13) ^ what
}
fn first<'a>(l: &Looks<'a>, files: &[String; 2]) -> Option<(String, &'a Effects)> {
    files.iter().find_map(|f| Some((f.clone(), (l.file)(f)?)))
}
/// The file with the look of a shot: its own, or that of what belongs to nobody: items, runes, plants.
pub fn of<'a>(file: &dyn Fn(&str) -> Option<&'a Effects>, files: &[String; 2], what: u32) -> Option<(String, &'a Effects)> {
    let own = files.iter().find_map(|f| Some((f.as_str(), file(f)?)));
    let has = |e: &Effects| [On::Flies, On::Hits].iter().any(|on| !e.of(what, *on).is_empty());
    own.filter(|x| has(x.1)).or_else(|| nobodys(file, what, has)).map(|x| (x.0.to_string(), x.1))
}
/// The file of what belongs to no champion in which `has` finds the look of `what`. (In an older pack all of it is in one.)
fn nobodys<'a>(file: &dyn Fn(&str) -> Option<&'a Effects>, what: u32, has: impl Fn(&Effects) -> bool) -> Option<(&'static str, &'a Effects)> {
    [home(what), SHARED].into_iter().find_map(|f| Some((f, file(f)?)).filter(|x| has(x.1)))
}

/// How far a look that flies reaches from where it is, in units: what goes along with it, not what it leaves behind.
fn reach(e: &Effects, effect: u32) -> f32 {
    let far = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let goes = e.effects[effect as usize].emitters.iter().filter(|m| m.bound.numbers.first().is_some_and(|b| *b > 0.5));
    goes.filter_map(|m| {
        let form = match m.form {
            Form::Trail(_) | Form::Beam(_) | Form::Chain(_) => return None,
            Form::Mesh(i) => e.meshes.get(i as usize)?.at.iter().map(|p| far(p)).fold(0., f32::max),
            Form::Ray => 2.,
            _ => 1.,
        };
        Some(m.place.numbers.chunks(3).map(far).fold(0., f32::max) + form * m.size.most(1, 1.) * m.grows.most(1, 1.))
    })
    .fold(0., f32::max)
}
/// How much of the shot of an attack there is yet: as it leaves it comes out of the hand, and does not lie back over whoever shoots. Of those of whom the
/// pack says so it is whole as soon as it has a way to point.
fn out(r: &Replay, o: &Options, x: &Shot, e: &Effects, effect: u32) -> f32 {
    if x.by >= PLAYERS as Who || x.slot != SLOT_OTHER {
        return 1.;
    }
    let flown = (0..3).map(|i| (x.at[i] - x.from[i]).powi(2)).sum::<f32>().sqrt();
    let whole = || r.meta().and_then(|m| o.timings.of(&m.players.get(x.by as usize)?.champion.to_lowercase())).is_some_and(|k| k.whole());
    if flown > 1. && whole() {
        return 1.;
    }
    (flown / reach(e, effect).max(1.)).clamp(0.1, 1.)
}

/// Adds the effects to the picture at `t`, and takes away the streaks they stand for. `s`: what [`crate::stage`] made of the same moment.
pub fn effects<'a>(r: &'a Replay, t: f64, o: &Options<'a>, l: &Looks, s: &mut Stage) {
    let ids: std::collections::HashSet<Who> = s.actors.iter().map(|a| a.id).collect();
    let there = |w: Who| ids.contains(&w);
    s.about = l.me.and_then(|me| s.actors.iter().find(|a| a.id == Who::from(me))).map(|a| a.at);
    let mine = |w: Option<Who>| w.is_some() && w == l.me.map(Who::from);
    let strong = |by: Who, on: Option<Who>| match () {
        _ if mine(Some(by)) || mine(on) => (1., true),
        _ if by < PLAYERS as Who => (l.others, false),
        _ => (0.8 * l.others, false),
    };
    let mut heads: Vec<[f32; 2]> = vec![];
    // (the plain line that stands for a chain between two)
    let mut tied: Vec<([f32; 2], [f32; 2])> = vec![];
    let all = shots(r, t, o, &there);
    for x in &all {
        let what = name_hash(&x.spell);
        let Some((file, e)) = of(l.file, &x.files, what) else { continue };
        let way = [x.at[0] - x.from[0], x.at[2] - x.from[2]];
        let (from, at) = out_of_the_gun(r, o, x, &there);
        let one = Played {
            file,
            effect: 0,
            seed: seed(x.by, x.start, what),
            age: ((t - x.start) / 1000.) as f32,
            over: (t >= x.end).then_some(((t - x.end) / 1000.) as f32),
            from,
            at,
            ahead: way,
            pull: x.pull,
            flies: true,
            tied: r.place_of(x.by, t).filter(|_| r.visible_to(o.view, x.by, t)).map_or(from, |p| on(o, p, (from[1] - (o.ground)(from[0], from[2])) as f64)),
            strength: strong(x.by, x.hits).0,
            mine: strong(x.by, x.hits).1,
            scale: 1.,
            wide: 0.,
            lit: dark(r, o, x, t),
            of: Some((x.by, x.slot)).filter(|s| s.0 < PLAYERS as Who && s.1 < SLOT_OTHER).map(|s| (s.0 as u8, s.1)),
            worn: None,
            bone: 0,
            up: 0.,
        };
        for u in e.of(what, On::Flies).iter().chain(&with(r, o, x, e)) {
            if one.over.is_none() && !e.effects[u.effect as usize].faint {
                heads.push([x.at[0], x.at[2]]);
                tied.extend(x.spell.eq_ignore_ascii_case(CHAIN).then_some(([x.from[0], x.from[2]], [x.at[0], x.at[2]])));
            }
            if one.over.is_none_or(|over| over < e.effects[u.effect as usize].fades) {
                s.effects.push(Played { effect: u.effect, scale: out(r, o, x, e, u.effect), ..one.clone() });
            }
        }
        // (of what belongs to a champion the casts say where it lands. One of the others shows only on ground the team sees)
        let ours = o.view.is_none_or(|v| x.by < PLAYERS as Who && v == side(x.by as u8));
        let bursts = |_: &f32| home(what) != SHARED && (ours || (o.lit)(x.end, [x.at[0].into(), x.at[2].into()]));
        if let Some(over) = one.over.filter(bursts) {
            let looks = e.of(what, On::Lands).iter().filter(|u| over < e.effects[u.effect as usize].lasts);
            let at = [x.at[0], (o.ground)(x.at[0], x.at[2]), x.at[2]];
            s.effects.extend(looks.map(|u| Played {
                effect: u.effect,
                seed: one.seed ^ 2,
                age: over,
                over: None,
                from: at,
                at,
                flies: false,
                pull: 0.,
                tied: at,
                ..one.clone()
            }));
        }
        if let (Some(over), Some(who)) = (one.over, x.hits.filter(|w| seen(r, o, *w, alive(r, *w, x.end)))) {
            // (whom it hit is in sight)
            let one = Played { lit: 0., of: None, pull: 0., ..one };
            for u in e.of(what, On::Hits).iter().filter(|u| over < e.effects[u.effect as usize].lasts.min(1.5)) {
                // (it goes along with whom it hit, as long as they are in sight: else it would show where they went)
                let now = r.place_of(who, alive(r, who, t)).filter(|_| there(who)).map(|p| on(o, p, sits(r, t, o, e, u, who)));
                // (the shot ended as high as they were: [`rise`] is to say that once, and only of who is there)
                let from = now.map_or(x.at, |_| [x.at[0], x.at[1] - aloft(r, x.end, o, who) as f32, x.at[2]]);
                let at = now.unwrap_or(x.at);
                s.effects.push(Played {
                    effect: u.effect,
                    seed: one.seed ^ 1,
                    age: over,
                    over: None,
                    from,
                    at,
                    flies: false,
                    worn: Some(who),
                    bone: 0,
                    ..one.clone()
                });
            }
        }
    }
    // (what only flies was drawn above, and what lasts comes with whom it is on)
    let begins = |e: &Effects| e.uses.iter().any(|u| [On::Casts, On::Hits, On::Lands].contains(&u.on));
    let nobodys: Vec<_> = ALONE.iter().map(|a| a.0).chain([SHARED]).filter_map(|f| Some((f, (l.file)(f)?))).filter(|x| begins(x.1)).collect();
    for h in 0..PLAYERS as u8 {
        for (file, e) in &nobodys {
            casts(r, t, o, (h, file, e), true, strong(h.into(), None), s);
            if o.view.is_none_or(|v| v == side(h)) || there(h.into()) {
                given(r, t, o, (h, file, e), &|to| strong(h.into(), Some(to)), &there, s);
            }
            arrives(r, t, o, (h, file, e), strong(h.into(), None), s);
            homeward(r, t, o, (h, file, e), strong(h.into(), None), there(h.into()), s);
            flashes(r, t, o, (h, file, e), strong(h.into(), None), there(h.into()), s);
        }
        let Some((file, e)) = files(r, h).and_then(|f| first(l, &f)) else { continue };
        let ally = l.me.map(side).or(o.view).unwrap_or(Team::Blue);
        casts(r, t, o, (h, &file, e), ally == side(h), strong(h.into(), None), s);
        sets_out(r, t, o, (h, &file, e), strong(h.into(), None), s);
        let marks = bodies(r, t, o, (h, &file, e), ally, strong(h.into(), None), s);
        let f = Of { r, known: r.meta().and_then(|m| o.timings.of(&m.players[h as usize].champion.to_lowercase())), by: h, view: o.view, lit: o.lit };
        laid(&f, t, o, (&file, e), ally == side(h), strong(h.into(), None), s);
        left(&f, t, o, (&file, e), ally == side(h), strong(h.into(), None), s);
        lies(&f, t, o, (&file, e), ally == side(h), strong(h.into(), None), s);
        around(&f, t, o, (&file, e), ally == side(h), strong(h.into(), None), s);
        held(&f, t, o, (&file, e), ally == side(h), strong(h.into(), None), s);
        s.shapes.retain(|d| !matches!(d.shape, Shape::Disc { at, radius, .. } if marks.contains(&(at, radius))));
        if o.view.is_none_or(|v| v == side(h)) || there(h.into()) {
            hits(r, t, o, (h, &file, e), &|to| strong(h.into(), Some(to)), &there, s);
            struck(r, t, o, (h, &file, e), &|to| strong(h.into(), Some(to)), &there, s);
            one_burst(r, t, o, (h, &file, e), s);
            heals(r, t, o, (h, &file, e), &|to| strong(h.into(), Some(to)), &there, s);
            // (what is seen where it lands stands for what flies there)
            let there = grounds(&f, t, o, (&file, e), (true, ally == side(h)), strong(h.into(), None), s);
            heads.extend(all.iter().filter(|x| x.by == u32::from(h) && of_cast(r, o, h, x).is_some_and(|c| there.contains(&c))).map(|x| [x.at[0], x.at[2]]));
        } else {
            grounds(&f, t, o, (&file, e), (false, ally == side(h)), strong(h.into(), None), s);
        }
        // (whoever shot at them may be out of sight)
        ends(r, t, o, (h, &file, e), &|to| strong(h.into(), Some(to)), &there, s);
    }
    for h in 0..PLAYERS as u8 {
        worn(r, t, o, (h, l.me.map(side).or(o.view).unwrap_or(Team::Blue) == side(h)), l.file, &|by| strong(by, Some(h.into())), s);
        spreads(r, t, o, h, l.file, &|by| strong(by, Some(h.into())), s);
        carries(r, t, o, h, l.file, strong(h.into(), None), s);
    }
    s.shapes.retain(|d| match d.shape {
        Shape::Band { from, to, .. } => !tied.contains(&(from, to)),
        Shape::Bolt { at, .. } => !heads.iter().any(|h| (h[0] - at[0]).hypot(h[1] - at[2]) < SAME),
        _ => true,
    });
    rise(r, t, o, s);
    crate::real::instead(l.file, s);
}
/// When the cast went off that a shot belongs to.
fn of_cast(r: &Replay, o: &Options, h: u8, x: &Shot) -> Option<Ms> {
    let of = o.timings.of(&r.meta()?.players.get(h as usize)?.champion.to_lowercase())?;
    let root = |n: &str| of.spell(n).map_or("", |s| s.root.as_str());
    let own = root(&x.spell);
    // (an upgraded one that says no root of its own is on the same key)
    let same = |c: &&Cast| !own.is_empty() && (root(&c.spell) == own || c.spell.to_lowercase().starts_with(own));
    recent(r, h, x.start).filter(same).map(|c| c.t).filter(|c| f64::from(*c) <= x.start).last()
}
/// What is seen around the things of a champion as long as they are there, as an axe that lies on the ground. `ally`: to which team it looks
/// like one of theirs; to the other it can have another look, by the name with [`FOE`]. Gives the plain marks it stands for: where, and how large.
fn bodies(r: &Replay, t: f64, o: &Options, (h, file, e): (u8, &str, &Effects), ally: Team, strength: Strong, s: &mut Stage) -> Vec<([f32; 2], f32)> {
    let (mut new, mut marks) = (vec![], vec![]);
    for a in s.actors.iter().filter(|a| a.id >= PLAYERS as Who) {
        let Some(u) = r.unit_body(a.id, t).map(|b| b.u).filter(|u| u.kind == UnitKind::Other && u.owner.map_or(u.team == side(h), |w| w == h)) else {
            continue;
        };
        let Some(name) = u.name.as_ref().map(|n| n.to_lowercase()) else { continue };
        let foe = e.of(name_hash(&format!("{name}{FOE}")), On::Marks);
        let uses = if u.team == ally || foe.is_empty() { e.of(name_hash(&name), On::Marks) } else { foe };
        let (sin, cos) = a.turn.sin_cos();
        let floor = a.height.unwrap_or_else(|| (o.ground)(a.at[0], a.at[1]));
        for x in uses {
            let look = &e.effects[x.effect as usize];
            let age = ((t - u.born as f64) / 1000.) as f32;
            let over = u.gone.map(|g| ((t - g as f64) / 1000.) as f32).filter(|x| *x >= 0.);
            if age >= look.lasts || over.is_some_and(|o| o >= look.fades) {
                continue;
            }
            marks.extend(crate::unit::mark(o, &a.model).map(|radius| (a.at, radius)));
            let at = [a.at[0], floor + x.at[1], a.at[1]];
            let seed = seed(a.id, u.born.into(), x.effect);
            new.push(Played {
                file: file.into(),
                effect: x.effect,
                seed,
                age,
                over,
                from: at,
                at,
                ahead: [sin, cos],
                pull: 0.,
                flies: false,
                tied: at,
                strength: strength.0,
                mine: strength.1,
                scale: 1.,
                wide: 0.,
                lit: 0.,
                of: None,
                worn: Some(a.id),
                bone: 0,
                up: 0.,
            });
        }
    }
    s.effects.extend(new);
    marks
}
/// What champion `h` wears as long as it lasts on them, whoever it is from: a shield, say. Its look is that of who gave it, by the game's own name for
/// what lasts. Only in replays that say what lasts on whom.
fn worn<'a>(r: &Replay, t: f64, o: &Options, (h, ours): (u8, bool), file: &dyn Fn(&str) -> Option<&'a Effects>, strength: &dyn Fn(Who) -> Strong, s: &mut Stage) {
    let Some(a) = s.actors.iter().find(|a| a.id == h as Who) else { return };
    let (sin, cos) = a.turn.sin_cos();
    let floor = a.height.unwrap_or_else(|| (o.ground)(a.at[0], a.at[1]));
    let mut all = r.lasted(o.view, h, t.max(0.) as Ms, WORN);
    let gear = r.geared(o.view, h, t.max(0.) as Ms, WORN);
    let first = all.len();
    all.extend(gear.iter().map(|g| (g.what.clone(), g.gone)));
    // (a bond goes from whoever gave it, as long as they are drawn too)
    let givers: Vec<(Who, [f32; 3])> = s.actors.iter().filter(|a| a.id != h as Who).map(|a| (a.id, on(o, a.at.map(f64::from), CHEST))).collect();
    let giver = |by: Who| givers.iter().find(|g| g.0 == by).map(|g| g.1);
    let mut new = vec![];
    for (i, (x, gone)) in all.iter().enumerate() {
        // (the same given anew while the first is still there does not begin again)
        if all[..i].iter().any(|(y, g)| y.name == x.name && g.is_none_or(|g| g > x.since)) {
            continue;
        }
        let (plain, by) = (name_hash(x.name), x.by.filter(|b| *b < PLAYERS as Who));
        // (what piles up looks otherwise with each one more: "name#2")
        let piled = by.and_then(|b| piles(r, o, b as u8, h, x, gone.map_or(t, |g| f64::from(g) - SAME_BLOW)));
        let (what, since) = piled.map_or((plain, x.since), |(n, at)| (name_hash(&format!("{}#{n}", x.name)), at));
        let own = by.and_then(|b| files(r, b as u8)).and_then(|f| f.into_iter().find_map(|f| Some((file(&f)?, f))));
        // (what an item or a rune piles up the replay counts itself)
        let counted = i.checked_sub(first).map(|i| gear[i].many).filter(|m| m.0 > 1).map(|(n, at)| (name_hash(&format!("{}#{n}", x.name)), at));
        let (what, since) = counted.filter(|c| nobodys(file, c.0, |e| !e.of(c.0, On::Marks).is_empty()).is_some()).unwrap_or((what, since));
        if let Some(gone) = gone.filter(|g| went_off(r, h, x, *g)) {
            if let Some((file, e)) = nobodys(file, plain, |e| !e.of(plain, On::Hits).is_empty()) {
                bursts((h, plain, gone), t, (file, e), (a.at, floor), strength(h.into()), &mut new);
            }
        }
        if let (Some((e, name)), Some(by), Some(gone)) = (&own, by, *gone) {
            spent(r, t, o, (by, h, x.name, what, gone), (name, e), (a.at, floor), strength(by), &mut new);
        }
        let (what, since) = if own.as_ref().is_some_and(|(e, _)| e.of(what, On::Marks).is_empty()) { (plain, x.since) } else { (what, since) };
        // (what is used up blow by blow has less of it with each: "name#used1")
        let used = |n: usize| name_hash(&format!("{}#used{n}", x.name));
        let counts = own.as_ref().is_some_and(|(e, _)| !e.of(used(1), On::Marks).is_empty());
        let spent = by.filter(|_| counts).map(|b| uses_up(r, o, b as u8, h, x, gone.map_or(t, f64::from))).unwrap_or_default();
        let (what, since) = spent.last().map_or((what, since), |at| (used(spent.len()), *at));
        let own = own.filter(|(e, _)| !e.of(what, On::Marks).is_empty());
        let foe = name_hash(&format!("{}{FOE}", x.name));
        let theirs = !ours && what == plain && own.as_ref().is_some_and(|(e, _)| !e.of(foe, On::Marks).is_empty());
        let myself = name_hash(&format!("{}{SELF}", x.name));
        let alone = !theirs && what == plain && by == Some(h.into()) && own.as_ref().is_some_and(|(e, _)| !e.of(myself, On::Marks).is_empty());
        let what = if theirs { foe } else if alone { myself } else { what };
        // (Ignite and runes belong to no champion, and show whether or not anybody knows who gave them)
        let Some((e, name)) = own.or_else(|| nobodys(file, what, |e| !e.of(what, On::Marks).is_empty()).map(|(f, e)| (e, f.into()))) else { continue };
        let by = by.unwrap_or(h.into());
        let slot = r.meta().and_then(|m| o.timings.of(&m.players.get(by as usize)?.champion.to_lowercase())?.spell(x.name)?.slot);
        // (what else is on them may change how it looks: a look of its own on top, since both are there and until one is gone)
        let others = all.iter().filter(|(y, _)| y.name != x.name).flat_map(|(y, g)| {
            let uses = e.of(name_hash(&format!("{}/{}", x.name, y.name)), On::Marks);
            let (from, to) = (since.max(y.since), gone.iter().chain(g).copied().min());
            uses.iter().map(move |u| (u, from, to))
        });
        let wide = wide(r, o, h);
        for (u, since, gone) in e.of(what, On::Marks).iter().map(|u| (u, since, *gone)).chain(others) {
            // (that of a cast on the ground: Soraka's Q leaves a state of the same name on whom it hits)
            if u.goes {
                continue;
            }
            let look = &e.effects[u.effect as usize];
            let age = ((t - since as f64) / 1000.) as f32;
            let over = gone.map(|g| ((t - g as f64) / 1000.) as f32);
            if age < 0. || age >= look.lasts || over.is_some_and(|o| o >= look.fades) {
                continue;
            }
            let at = [a.at[0] + cos * u.at[0] + sin * u.at[2], floor + u.at[1], a.at[1] - sin * u.at[0] + cos * u.at[2]];
            new.push(Played {
                file: name.clone(),
                effect: u.effect,
                seed: seed(h.into(), since.into(), what ^ u.effect),
                age,
                over,
                from: at,
                at,
                ahead: [sin, cos],
                pull: 0.,
                flies: false,
                tied: giver(by).unwrap_or(at),
                strength: strength(by).0,
                mine: strength(by).1,
                scale: 1.,
                wide,
                lit: 0.,
                of: slot.map(|s| (by as u8, s)),
                worn: Some(a.id),
                bone: e.bone(u),
                up: 0.,
            });
        }
    }
    s.effects.extend(new);
}
/// How wide this player's champion is, for what is larger on somebody large. 0: not known.
fn wide(r: &Replay, o: &Options, h: u8) -> f32 {
    r.meta().and_then(|m| Some(o.timings.of(&m.players.get(usize::from(h))?.champion.to_lowercase())?.wide)).unwrap_or(0.)
}
/// The names under which the file of what belongs to nobody has the look of whoever carries this from a monster.
pub const BOONS: [(Boon, &str); 4] = [(Boon::Red, "buff/red"), (Boon::Blue, "buff/blue"), (Boon::Baron, "buff/baron"), (Boon::Elder, "buff/elder")];
/// What a champion who is in the picture has around the feet and on the body, for as long as the replay says that they carry the buff.
fn carries<'a>(r: &Replay, t: f64, o: &Options, h: u8, file: &dyn Fn(&str) -> Option<&'a Effects>, strength: Strong, s: &mut Stage) {
    let (Some(a), Some(e)) = (s.actors.iter().find(|a| a.id == h as Who), file(SHARED)) else { return };
    let ms = t.max(0.) as Ms;
    if r.champion_body(h, t).is_none_or(|b| b.fell(ms).is_some()) {
        return;
    }
    let (sin, cos) = a.turn.sin_cos();
    let floor = a.height.unwrap_or_else(|| (o.ground)(a.at[0], a.at[1]));
    let mut new = vec![];
    for (which, name) in BOONS {
        let Some(since) = r.boon_since(h, ms, which) else { continue };
        for u in e.of(name_hash(name), On::Marks) {
            let age = ((t - f64::from(since)) / 1000.) as f32;
            if age >= e.effects[u.effect as usize].lasts {
                continue;
            }
            let at = [a.at[0], floor + u.at[1], a.at[1]];
            new.push(Played {
                file: SHARED.into(),
                effect: u.effect,
                seed: seed(h.into(), since.into(), u.effect),
                age,
                over: None,
                from: at,
                at,
                ahead: [sin, cos],
                pull: 0.,
                flies: false,
                tied: at,
                strength: strength.0,
                mine: strength.1,
                scale: 1.,
                wide: 0.,
                lit: 0.,
                of: None,
                worn: Some(a.id),
                bone: 0,
                up: 0.,
            });
        }
    }
    s.effects.extend(new);
}
/// What a shot shows besides its own look because of what was on its champion as it left: "missile/state".
fn with(r: &Replay, o: &Options, x: &Shot, e: &Effects) -> Vec<ovr_scene::effects::Use> {
    // (of one of the others only if they were seen as it left)
    if x.by >= PLAYERS as Who || !x.as_it_left || !seen(r, o, x.by, x.start) {
        return vec![];
    }
    let on = r.lasted(o.view, x.by as u8, (x.start + SAME_BLOW).max(0.) as Ms, 0);
    on.iter().flat_map(|(y, _)| e.of(name_hash(&format!("{}/{}", x.spell, y.name)), On::Flies).iter().cloned()).collect()
}
/// After the name of a state: what grows from who has it to all of their side near enough, as the root of Varus's ultimate spreads. Its use has the numbers of
/// the spell's record: `start` how many seconds it grows, `at` how far it reaches, how far off one gets away, and after how many seconds that is decided.
pub const NEXT: &str = "/next";
/// So long after a state began something may still grow from it, and so long before it whoever had it already is spared.
const GROWS: Ms = 4000;
const SPARED: Ms = 10_000;
/// The way of a state from `h` to whomever it may reach, told only by what is known at `t`: it never shows whom it will get. It grows on when the state itself
/// is over sooner. Who is too far off when that is decided sees it end there, short of them. It spans the whole way from the start: its pictures slide along
/// it and make it grow, as fast as the record says, from the end that a chain is not tied to.
fn spreads<'a>(r: &Replay, t: f64, o: &Options, h: u8, file: &dyn Fn(&str) -> Option<&'a Effects>, strength: &dyn Fn(Who) -> Strong, s: &mut Stage) {
    let height = |a: &Actor| a.height.unwrap_or_else(|| (o.ground)(a.at[0], a.at[1]));
    let Some(floor) = s.actors.iter().find(|a| a.id == h as Who).map(height) else { return };
    let place = |who: Who, t: f64| r.place_of(who, t).filter(|_| r.visible_to(o.view, who, t));
    let mut new = vec![];
    for (x, _) in r.lasted(o.view, h, t.max(0.) as Ms, GROWS) {
        let Some(by) = x.by.filter(|b| *b < PLAYERS as Who) else { continue };
        let Some((e, name)) = files(r, by as u8).and_then(|f| f.into_iter().find_map(|f| Some((file(&f)?, f)))) else { continue };
        let since = f64::from(x.since);
        // (looks of before say no numbers)
        for u in e.of(name_hash(&format!("{}{NEXT}", x.name)), On::Marks).iter().filter(|u| u.start > 0.) {
            let (look, [reach, leash, decided]) = (&e.effects[u.effect as usize], u.at.map(f64::from));
            let (decided, there) = (since + 1000. * decided, since + 1000. * f64::from(u.start));
            let apart = |who: Who, t: f64| Some(far(place(who, t)?, place(h.into(), t)?) - BODY);
            for a in s.actors.iter().filter(|a| a.id < PLAYERS as Who && a.id != h as Who && side(a.id as u8) == side(h)) {
                let had = r.lasted(o.view, a.id as u8, x.since, SPARED).iter().any(|(y, _)| y.name == x.name && y.by == x.by);
                if had || apart(a.id, since).is_none_or(|d| d > reach) {
                    continue;
                }
                // (where they were as it was decided is not known of who was out of sight then)
                let stays = if t < decided { Some(true) } else { apart(a.id, decided).map(|d| d <= leash) };
                let Some(stays) = stays else { continue };
                let end = if stays { there } else { decided };
                let over = (t >= end).then_some(((t - end) / 1000.) as f32);
                if over.is_some_and(|o| o >= look.fades) {
                    continue;
                }
                let now = if stays { t } else { t.min(end) };
                let (Some(from), Some(to)) = (place(h.into(), now), place(a.id, now)) else { continue };
                let (from, to) = ([from[0] as f32, floor + CHEST as f32, from[1] as f32], [to[0] as f32, height(a) + CHEST as f32, to[1] as f32]);
                new.push(Played {
                    file: name.clone(),
                    effect: u.effect,
                    seed: seed(h.into(), since + f64::from(a.id), u.effect),
                    age: ((t - since) / 1000.) as f32,
                    over,
                    from,
                    at: from,
                    ahead: [0., 1.],
                    pull: 0.,
                    flies: false,
                    tied: to,
                    strength: strength(by).0,
                    mine: strength(by).1,
                    scale: 1.,
                    wide: 0.,
                    lit: 0.,
                    of: None,
                    worn: None,
                    bone: 0,
                    up: 0.,
                });
            }
        }
    }
    s.effects.extend(new);
}
/// Of what lasts on `h` and piles up with every blow of its spell, as the marks of Varus: how many there are by `until`, 1-3, and since when the last.
/// The replay counts them not, so it is told by the damage that has the name of their spell; what adds one without damage is missed, never made up.
/// None: that spell hurt nobody as it began, so nothing can be told.
fn piles(r: &Replay, o: &Options, by: u8, h: u8, x: &Lasts, until: f64) -> Option<(usize, Ms)> {
    let hits = blows(r, o, by, |to, _| to == Who::from(h), x.name, f64::from(x.since) - SAME_BLOW, until);
    let n = hits.len().min(3);
    Some((n, *hits.get(n.checked_sub(1)?)?))
}
/// When each blow fell that used up some of what lasts on `h`, as the bubbles of Nami's E: each hurts somebody in the name of its spell. The replay
/// tells only of champions that were hurt, so what went into anything else is missed; and so is a blow in the dark, which it would tell of.
fn uses_up(r: &Replay, o: &Options, by: u8, h: u8, x: &Lasts, until: f64) -> Vec<Ms> {
    let mut at = blows(r, o, by, |to, t| to != Who::from(h) && seen(r, o, to, t), x.name, f64::from(x.since) - SAME_BLOW, until);
    at.dedup_by(|b, a| f64::from(*b - *a) < SAME_BLOW);
    at
}
/// This much apart it is still the same blow.
const SAME_BLOW: f64 = 40.;
/// When `by` hurt whom `on` says, and when, with the spell that `name` is a part of, after `from` and until `to`.
fn blows(r: &Replay, o: &Options, by: u8, on: impl Fn(Who, f64) -> bool, name: &str, from: f64, to: f64) -> Vec<Ms> {
    if to <= from {
        return vec![];
    }
    let of = r.meta().and_then(|m| o.timings.of(&m.players.get(usize::from(by))?.champion.to_lowercase()));
    let name = name.to_lowercase();
    // (its own record says nothing of where it belongs, but it is called after its spell: "varuswdebuff")
    let part = |spell: &str| {
        let root = of.and_then(|f| f.spell(spell)).map(|s| s.root.clone()).filter(|r| !r.is_empty());
        name.starts_with(&root.unwrap_or_else(|| spell.to_lowercase()))
    };
    r.dealt(by, from, to).filter(|d| on(d.to, d.t.into()) && d.spell.as_deref().is_some_and(part)).map(|d| d.t).collect()
}
/// What piled up is used up by a blow: its burst, "name#2" on [`On::Hits`]. What only runs out shows nothing.
#[allow(clippy::too_many_arguments)]
fn spent(
    r: &Replay,
    t: f64,
    o: &Options,
    (by, h, name, what, gone): (Who, u8, &str, u32, Ms),
    (file, e): (&str, &Effects),
    (at, floor): ([f32; 2], f32),
    strength: Strong,
    out: &mut Vec<Played>,
) {
    let end = f64::from(gone);
    if e.of(what, On::Hits).is_empty() || blows(r, o, by as u8, |to, _| to == Who::from(h), name, end - SAME_BLOW, end + SAME_BLOW).is_empty() {
        return;
    }
    bursts((h, what, gone), t, (file, e), (at, floor), strength, out);
}
/// What a rune has piled up on somebody, and what whoever has the rune gets as it goes off. What only runs out gives them nothing.
const GOES_OFF: (&str, &str) = ("presstheattackstack", "presstheattack/goes off");
/// Whether what was gone from champion `h` then went off. (Whose it is counts, whether or not anybody sees them: its burst is on `h`.)
fn went_off(r: &Replay, h: u8, x: &ovr_player::Lasts, gone: Ms) -> bool {
    let whose = || r.geared(None, h, gone, 1).into_iter().find(|g| g.what.name == x.name && g.what.since == x.since)?.what.by;
    let gets = |by: Who| {
        let of = r.geared(None, u8::try_from(by).ok()?, gone + SAME_BLOW as Ms, 2 * SAME_BLOW as Ms);
        of.iter().any(|g| g.what.name == GOES_OFF.1 && f64::from(g.what.since.abs_diff(gone)) <= SAME_BLOW).then_some(())
    };
    x.name == GOES_OFF.0 && whose().and_then(gets).is_some()
}
/// The burst of what was on champion `h` until then, where they stand.
fn bursts((h, what, gone): (u8, u32, Ms), t: f64, (file, e): (&str, &Effects), (at, floor): ([f32; 2], f32), strength: Strong, out: &mut Vec<Played>) {
    let (uses, end) = (e.of(what, On::Hits), f64::from(gone));
    let age = ((t - end) / 1000.) as f32;
    let at = [at[0], floor + CHEST as f32, at[1]];
    out.extend(uses.iter().filter(|u| age >= 0. && age < e.effects[u.effect as usize].lasts).map(|u| Played {
        file: file.into(),
        effect: u.effect,
        seed: seed(h.into(), end, u.effect),
        age,
        over: None,
        from: at,
        at,
        ahead: [0., 1.],
        flies: false,
        tied: at,
        strength: strength.0,
        mine: strength.1,
        scale: 1.,
        wide: 0.,
        lit: 0.,
        pull: 0.,
        of: None,
        worn: Some(h.into()),
        bone: 0,
        up: 0.,
    }));
}
/// Whether a champion leapt, or was somewhere else at once, between two times (of the same piece of the replay or the one before).
fn jumps(r: &Replay, h: u8, from: f64, to: f64) -> bool {
    [from, to].into_iter().filter_map(|t| Some((t.max(0.) as Ms / SEGMENT_MS * SEGMENT_MS, r.champion_body(h, t)?))).any(|(began, b)| {
        let at = |m: Ms| (from..=to).contains(&f64::from(m));
        b.c.dashes.iter().any(|d| at(d.0)) || b.c.jumps.iter().any(|j| at(began + Ms::from(*j) * PLACE_MS))
    })
}
/// So near to the blow a part begins that shows it, or a look ends that leads to it, in milliseconds.
const NEARLY: f64 = 50.;
/// Whether the replay has a shot of this cast, which goes off at `go`.
fn sent(r: &Replay, c: &Cast, go: f64) -> bool {
    let of = c.spell.to_lowercase();
    let until = go + SENT_BY;
    r.recent_shots(until, (until - f64::from(c.t)) as Ms).iter().any(|m| m.by == c.by && m.t + 20 >= c.t && m.spell.to_lowercase().starts_with(&of))
}
/// So much later than it goes off the replay has the shot of a cast at the most, in milliseconds.
const SENT_BY: f64 = 300.;
/// Whether a look from the press on shows the blow of its cast, or leads to it.
fn shows_blow(x: &Effect, c: &Cast, blow: f64) -> bool {
    let at = |s: f32| f64::from(c.t) + f64::from(s) * 1000.;
    (at(x.lasts) - blow).abs() <= NEARLY || x.emitters.iter().any(|p| at(p.start) >= blow - NEARLY)
}
/// When a cast lets go or strikes: some strike before their windup is over, as Lux's R, and what goes off around him does so later.
fn blow(f: &Of, c: &Cast) -> f64 {
    let Some(a) = f.spell(&c.spell).map(|s| &s.area) else { return f64::from(c.t) + c.windup as f64 };
    let later = f64::from(a.delay.unwrap_or(0.)) * 1000.;
    f.goes(a, c) + if a.kind == Kind::Around { later } else { later.min(0.) }
}
/// By how many milliseconds a look that waits for the blow has to begin before the press: it waits as long as the slowest windup takes, and whoever
/// attacks faster strikes sooner. Only of what hits all along its line at once as the windup ends: of others nobody knows what they wait for. A spell
/// that is known to go as fast as they attack needs none of it: its look runs from the press on.
fn sooner(x: &Effect, c: &Cast, of: Option<&ovr_scene::Timing>) -> f64 {
    let blow = |a: &ovr_scene::Area| a.kind == Kind::Line && a.delay.is_some() && a.speed.is_none() && a.flight.is_none();
    let waits = x.emitters.iter().map(|e| e.start).filter(|s| *s >= 0.1).reduce(f32::min).unwrap_or(0.) as f64 * 1000.;
    let s = of.filter(|k| !k.hasted(&c.spell)).and_then(|k| k.spell(&c.spell));
    s.filter(|s| blow(&s.area)).map_or(0., |_| (waits - c.windup as f64).max(0.))
}
/// Whether it runs as fast as the clip that shows it.
fn paced(e: &Effects, u: &ovr_scene::effects::Use) -> bool {
    e.paced.binary_search(&u.effect).is_ok()
}
/// After how many seconds a look begins again to go on without a gap: when the first of its parts has given off all it has. None: it goes on by itself.
fn round(x: &Effect) -> Option<f32> {
    x.emitters.iter().map(|e| e.start + e.lasts).reduce(f32::min).filter(|s| x.lasts <= 60. && *s >= 0.1)
}
/// The rounds of a look that are there, (which, how old), if the first is `age` old and another begins each `again` seconds.
fn rounds(age: f32, lasts: f32, again: Option<f32>) -> Vec<(u32, f32)> {
    let last = again.map_or(0, |s| (age / s).max(0.) as u32);
    (0..=last).map(|i| (i, age - i as f32 * again.unwrap_or(0.))).filter(|x| (0. ..lasts).contains(&x.1)).collect()
}
/// What is seen on who casts.
fn casts(r: &Replay, t: f64, o: &Options, (h, file, e): (u8, &str, &Effects), ours: bool, strength: Strong, s: &mut Stage) {
    if !e.uses.iter().any(|u| u.on == On::Casts) {
        return;
    }
    let Some(a) = s.actors.iter().find(|a| a.id == h as Who) else { return };
    let (sin, cos) = a.turn.sin_cos();
    let floor = a.height.unwrap_or_else(|| (o.ground)(a.at[0], a.at[1]));
    let mut new = vec![];
    let of = r.meta().and_then(|m| o.timings.of(&m.players[h as usize].champion.to_lowercase()));
    // (what goes with him for a while is not over with the cast)
    let stays = |c: &Cast| of.and_then(|x| x.spell(&c.spell)).filter(|s| s.area.kind == Kind::Around && !c.stopped).and_then(|s| s.area.lasts).unwrap_or(0.);
    // (some are held for longer than the replay can be asked for at once)
    let held = (0..4).rev().map(|k| t - (k * BACK) as f64).filter(|t| *t >= 0.).flat_map(|t| r.casts(t, BACK));
    // (a part that he casts by itself, as the beam after he charged it, has a look only under a name of its own)
    let parts = r
        .cast_parts(t, BACK)
        .filter(|c| c.by == h)
        .map(|c| (c, Some(name_and(name_hash(&c.spell), PART)), None))
        .filter(|(_, n, _)| n.is_some_and(|n| !e.of(n, On::Casts).is_empty()));
    let clips = Clips { t: of, ..Default::default() };
    let second = r.casts(t, BACK).filter(|c| c.by == h && c.slot < SLOT_OTHER).filter_map(|c| {
        let name = name_and(name_hash(&c.spell), DASHES);
        let d = (!e.of(name, On::Casts).is_empty()).then(|| crate::champion::second_dash(&r.champion_body(h, t)?, &clips, c, t))??;
        Some((c, None, Some((name, f64::from(d)))))
    });
    for (c, part, second) in held.filter(|c| c.by == h && c.slot < SLOT_OTHER).map(|c| (c, None, None)).chain(parts).chain(second) {
        let what = name_hash(&c.spell);
        let looks = part.or(second.map(|a| a.0)).unwrap_or_else(|| presses::what(r, e, c, On::Casts, t as Ms));
        // (what is there only while it goes on, which the other team can see otherwise)
        let during = name_and(looks, WHILE);
        let foe = if ours { &[][..] } else { e.of(name_and(during, FOE), On::Casts) };
        let during = if foe.is_empty() { e.of(during, On::Casts) } else { foe };
        let own = if ours { e.of(name_and(looks, OURS), On::Casts) } else { &[] };
        let uses = || e.of(looks, On::Casts).iter().chain(own).map(|u| (u, false)).chain(during.iter().map(|u| (u, true)));
        if uses().next().is_none() {
            continue;
        }
        // (a spin comes as his dash ends, and where: that is when the replay has the part of the spell that hits)
        let dash = second.map(|a| a.1).or_else(|| crate::spells::in_dash(r, c).filter(|_| looks == name_and(what, "#spin")));
        let set_out = dash.unwrap_or(c.t.into());
        if set_out > t {
            continue;
        }
        let stood = r.place_of(h.into(), set_out).filter(|_| seen(r, o, h.into(), set_out));
        // (what is cast in a direction keeps it, however he turns after it)
        let kind = of.and_then(|x| x.spell(&c.spell)).map(|s| s.area.kind).filter(|_| second.is_none());
        let aimed = part.is_some() || matches!(kind, Some(Kind::Line | Kind::Cone));
        // (such a look is the ground it hits, from him on: it ends at the light as that does, and so does what he left behind)
        let ground = aimed || kind == Some(Kind::Around);
        let way = stood.zip(c.aim.filter(|_| aimed)).map(|(p, a)| [a[0] as f64 - p[0], a[1] as f64 - p[1]]).filter(|w| w[0].hypot(w[1]) > 1.);
        // (what turns with him looks where he does, as its area)
        let f = Of { r, known: of, by: h, view: o.view, lit: o.lit };
        let sprays = f.spell(&c.spell).map(|s| &s.area).filter(|a| a.course == Course::Faced && a.lasts.is_some());
        let way = if sprays.is_some() { f.looks(t).map(|l| [l.sin(), l.cos()]) } else { way };
        let [sin, cos] = way.map_or([sin, cos], |w| w.map(|x| (x / w[0].hypot(w[1])) as f32));
        // (it is over with that, or as he falls)
        let fell = r.champion_body(h, t).and_then(|b| b.fell(t as Ms)).map(f64::from).filter(|d| *d >= c.t as f64);
        let stops = sprays.map(|a| f.over(a, c, f.goes(a, c)).min(fell.unwrap_or(f64::MAX)));
        let next = presses::next(r, e, c, t).map(|n| ((t - n) / 1000.) as f32);
        let blow = blow(&f, c);
        // (the beams of a part that is a lane go to its end, as Lux's R: nobody is aimed at)
        let lane = part.and(f.spell(&c.spell)).map(|s| &s.area).filter(|a| a.kind == Kind::Line);
        let long = lane.and_then(|a| a.range.get(crate::spells::rank(&f, c, t) - 1).or(a.range.last()));
        for (u, during) in uses() {
            let x = &e.effects[u.effect as usize];
            let began = dash.unwrap_or(c.t as f64 + if u.goes { c.windup as f64 } else { -sooner(x, c, of) });
            // (who falls before the blow does not strike any more: nothing of what begins as it goes off, nor of a look from the press on that shows the blow)
            // (some go off a little before their record says: then the replay has their shot)
            if u.goes && fell.is_some_and(|d| d < began) && !sent(r, c, began) {
                continue;
            }
            let short = fell.filter(|d| *d < blow && !u.goes && shows_blow(x, c, blow));
            // (some run as fast as the clip that shows them)
            let clip = || r.champion_body(h, t).map_or(1., |b| crate::champion::cast_times(&b, &Clips { t: of, ..Default::default() }, c).2);
            let pace = if x.lasts <= 60. && second.is_none() && paced(e, u) { clip() } else { 1. };
            // (others only begin with it: what comes out of a gun as it goes off stays there, whatever the gun does then)
            let boned = !u.goes && second.is_none() && of.is_some_and(|k| k.from_bone(&c.spell).is_some());
            let begins = if pace == 1. && boned { u.start / clip() as f32 } else { u.start };
            let first = ((t - began) / 1000. * pace) as f32 - begins;
            let shown = began + f64::from(begins) * 1000.;
            if boned && (first < 0. || !seen(r, o, h.into(), shown)) {
                continue;
            }
            let gun = boned.then(|| crate::champion::leaves(r, o, h, &c.spell, shown, c.aim.map(|a| a.map(f64::from)))).flatten();
            // one without an end of its own is over with the cast
            let done = c.until.unwrap_or(c.t + c.total.max(c.windup) as Ms).max(c.t + (stays(c) * 1000.) as Ms) as f64;
            let over = (x.lasts > 60. || c.stopped || during).then_some(((t - done) / 1000.) as f32).filter(|o| *o >= 0.);
            // (the next press ends what is left of the one before)
            let over = next.filter(|n| over.is_none_or(|o| *n > o)).or(over);
            let over = short.map(|d| ((t - d) / 1000.) as f32).or(over);
            let again = stops.zip(round(x));
            let over = again.map_or(over, |(s, _)| Some(((t - s) / 1000.) as f32).filter(|o| *o >= 0.));
            let at = |p: At| [p[0] as f32 + cos * u.at[0] + sin * u.at[2], floor + u.at[1], p[1] as f32 - sin * u.at[0] + cos * u.at[2]];
            let now = at(a.at.map(f64::from));
            // (who jumps away leaves it where it was; what is held goes with him)
            let left = stood.filter(|_| x.lasts <= 60. && jumps(r, h, set_out, t)).filter(|p| far(*p, a.at.map(f64::from)) >= 600.).map(at);
            let left = gun.or(left);
            let from = left.or(stood.filter(|p| far(*p, a.at.map(f64::from)) < 600.).map(at)).unwrap_or(now);
            for (i, age) in rounds(first, x.lasts, again.map(|a| a.1)) {
                if over.is_some_and(|o| o >= x.fades || o > age) {
                    continue;
                }
                new.push(Played {
                    file: file.into(),
                    effect: u.effect,
                    seed: seed(h.into(), c.t.into(), what ^ u.effect ^ (i << 16)),
                    age,
                    over,
                    from,
                    at: left.unwrap_or(now),
                    ahead: [sin, cos],
                    pull: 0.,
                    flies: false,
                    tied: long.map_or(left.unwrap_or(now), |l| [from[0] + sin * l, from[1], from[2] + cos * l]),
                    strength: strength.0,
                    mine: strength.1,
                    scale: 1.,
                    wide: 0.,
                    lit: (crate::spells::cut(o, h) && (ground || left.is_some())).into(),
                    of: ground.then_some((h, c.slot)),
                    // (what stayed where it was lies on nobody any more)
                    worn: left.is_none().then_some(a.id),
                    bone: if gun.is_some() { 0 } else { e.bone(u) },
                    up: 0.,
                });
            }
        }
    }
    let name = r.meta().map_or(String::new(), |m| m.players[h as usize].champion.to_lowercase());
    let attacks = r.champion_body(h, t).map_or(&[][..], |b| &b.c.attacks);
    // (when a blow comes nobody knows before it does: like the last one that is known, or as the file says)
    let known = |a: &Attack| a.fired.or(a.hit).map(f64::from).filter(|x| *x <= t);
    let usual = of.and_then(|x| x.attacks.first()).map_or(0.3, |a| a.cast) as f64 * 1000.;
    let k = Clips { t: of, instead: Clips::while_it_lasts((r, o.view), h, of, t, AFTER), ..Default::default() };
    for (i, w) in attacks.iter().enumerate().filter(|(_, w)| w.t as f64 <= t) {
        let instead = k.instead(w);
        let takes = attacks[..i].iter().rev().find_map(|a| Some(known(a)? - a.t as f64)).unwrap_or(usual);
        let blow = known(w).unwrap_or(f64::MAX).min(w.t as f64 + takes);
        if t >= blow + AFTER as f64 || instead.is_none() && w.stopped.is_some_and(|x| x as f64 <= t.min(blow)) {
            continue;
        }
        let Some(what) = makes(o.timings, &name, &k, w).map(|n| name_hash(&n)) else { continue };
        for u in e.of(what, On::Casts) {
            // (the faster they attack, the sooner their clip is where it shows this)
            let rate = r.champion_body(h, t).filter(|_| !u.goes).map(|b| crate::champion::attack_rate(&b, &k, w));
            let of_clip = w.t as f64 + u.start as f64 * 1000. / rate.unwrap_or(1.);
            let fast = rate.filter(|_| paced(e, u));
            let began = if instead.is_some() {
                of_clip
            } else if u.goes {
                blow - SWING
            } else {
                of_clip.min(blow)
            };
            let age = fast.map_or((t - began) / 1000., |f| (t - w.t as f64) / 1000. * f - f64::from(u.start)) as f32;
            let x = &e.effects[u.effect as usize];
            if age < 0. || age >= x.lasts || x.lasts > 60. {
                continue;
            }
            let p = a.at;
            let at = [p[0] + cos * u.at[0] + sin * u.at[2], floor + u.at[1], p[1] - sin * u.at[0] + cos * u.at[2]];
            let seed = seed(h.into(), w.t.into(), what ^ u.effect);
            new.push(Played {
                file: file.into(),
                effect: u.effect,
                seed,
                age,
                over: None,
                from: at,
                at,
                ahead: [sin, cos],
                pull: 0.,
                flies: false,
                tied: at,
                strength: strength.0,
                mine: strength.1,
                scale: 1.,
                wide: 0.,
                lit: 0.,
                of: None,
                worn: Some(a.id),
                bone: e.bone(u),
                up: 0.,
            });
        }
    }
    s.effects.extend(new);
}
/// The casts of `h` that may still show something at `t`, by time.
fn recent(r: &Replay, h: u8, t: f64) -> impl Iterator<Item = &Cast> {
    let old = (t >= BACK as f64).then(|| r.casts(t - BACK as f64, BACK));
    old.into_iter().flatten().chain(r.casts(t, BACK)).filter(move |c| c.by == h && c.slot < SLOT_OTHER && c.t as f64 <= t && !broken(c, t))
}
/// What is seen where a spell lands. `known`: is their champion in the picture? If not, only on ground they see all of. `ours`: of the team that looks.
fn grounds(f: &Of, t: f64, o: &Options, (file, e): (&str, &Effects), (known, ours): (bool, bool), strength: Strong, s: &mut Stage) -> Vec<Ms> {
    let (r, h, mut shown) = (f.r, f.by, vec![]);
    for c in recent(r, h, t) {
        let what = name_hash(&c.spell);
        let uses = [On::Lands, On::Marks].map(|on| {
            // (some look otherwise to the other team)
            let foe = if ours { &[][..] } else { e.of(name_hash(&format!("{}{FOE}", c.spell.to_lowercase())), on) };
            Some(foe).filter(|f| !f.is_empty()).unwrap_or_else(|| e.of(presses::what(r, e, c, on, t as Ms), on))
        });
        let then = e.of(name_and(what, THEN), On::Lands);
        if uses.iter().all(|u| u.is_empty()) && then.is_empty() {
            continue;
        }
        // (nor does it show where one was who is out of sight)
        let Some(x) = (if known { f.landed(o, c, t) } else { f.lain(c, t).map(|x| x.2) }) else { continue };
        let all = uses.into_iter().flatten().map(|u| (u, 0.)).chain(then.iter().map(|u| (u, u.start)));
        for (u, later) in all {
            let look = &e.effects[u.effect as usize];
            let marks = u.on == On::Marks;
            // (some are there only from when it has left, and of what lands some from the press on: their parts wait for the blow themselves)
            let begins = match (marks, u.goes) {
                (true, true) => x.begins.max((c.t + c.windup as Ms).into()),
                (true, false) => x.begins,
                (false, true) => x.begins.min(x.hits),
                (false, false) => x.hits,
            };
            let age = ((t - begins) / 1000.) as f32 - later;
            let over = (marks && t >= x.hits).then_some(((t - x.hits) / 1000.) as f32);
            // (what shows from the press on ends with who falls before the blow)
            let fell = r.champion_body(h, t).and_then(|b| b.fell(t as Ms)).map(f64::from).filter(|d| !marks && u.goes && (c.t.into()..x.hits).contains(d));
            let over = fell.map(|d| ((t - d) / 1000.) as f32).or(over);
            if age < 0. || age >= look.lasts.min(6.) || over.is_some_and(|o| o >= look.fades) {
                continue;
            }
            let at = on(o, x.at, u.at[1] as f64);
            // (until the blow its area shows as before)
            if marks || t >= x.hits {
                shown.push(c.t);
            }
            s.effects.push(Played {
                file: file.into(),
                effect: u.effect,
                seed: seed(h.into(), c.t.into(), what ^ u.effect),
                age,
                over,
                from: at,
                at,
                ahead: x.way.map(|v| v as f32),
                pull: 0.,
                flies: false,
                tied: at,
                strength: strength.0,
                mine: strength.1,
                scale: 1.,
                wide: 0.,
                lit: crate::spells::cut(o, h).into(),
                of: Some((h, c.slot)),
                worn: None,
                bone: 0,
                up: 0.,
            });
        }
    }
    shown
}
/// What is seen on whom a summoner spell is cast on: at once, whatever its record says of a windup. It stays where they stood if they fall to it, or go
/// out of sight.
fn given(r: &Replay, t: f64, o: &Options, (h, file, e): (u8, &str, &Effects), strength: &dyn Fn(Who) -> Strong, there: &dyn Fn(Who) -> bool, s: &mut Stage) {
    for c in recent(r, h, t).filter(|c| c.slot >= 4) {
        // (who falls to it is gone at the moment of the cast)
        let Some((to, when)) = c.target.and_then(|w| [c.t, c.t.saturating_sub(1)].map(f64::from).into_iter().find(|t| seen(r, o, w, *t)).map(|t| (w, t)))
        else {
            continue;
        };
        let (what, at, age) = (name_hash(&c.spell), c.t as f64, ((t - c.t as f64) / 1000.) as f32);
        for u in e.of(what, On::Hits).iter().filter(|u| age < e.effects[u.effect as usize].lasts) {
            let Some(then) = r.place_of(to, when) else { continue };
            let now = r.place_of(to, t).filter(|_| there(to)).unwrap_or(then);
            let from = known_place(r, o, h.into(), at).unwrap_or(then);
            let up = sits(r, t, o, e, u, to);
            s.effects.push(Played {
                file: file.into(),
                effect: u.effect,
                seed: seed(h.into(), at, u.effect ^ to),
                age,
                over: None,
                from: on(o, then, up),
                at: on(o, now, up),
                ahead: [(then[0] - from[0]) as f32, (then[1] - from[1]) as f32],
                pull: 0.,
                flies: false,
                tied: on(o, from, CHEST),
                strength: strength(to).0,
                mine: strength(to).1,
                scale: 1.,
                wide: 0.,
                lit: 0.,
                of: None,
                worn: Some(to),
                bone: 0,
                up: 0.,
            });
        }
    }
}
/// Behind the name of what flies, or of a spell without a shot: what is seen on a friend it healed.
const HEALS: &str = "/heals";
/// So much health a heal gives at least; less at once may be what everybody gets back by themselves.
const HEALED: i32 = 15;
/// So far outside of what is drawn of a spell, in units, it still heals: in 71 games 110 of 163 who stood up to here beside it got back health just then,
/// and 6 of 88 up to twice as far.
const MENDS: f64 = 150.;
/// What is seen on a friend whom a spell heals, from when the replay tells that their health rises, but not before the shot leaves. The replay names no
/// heal: the cast says for whom it was, and the health has to rise between it and the end of the shot. In 72 games 375 of 387 such heals came 0.035 s
/// after the cast in the middle, 0.23 s before the shot arrived. The team has to see who gives it, as with [`given`].
fn heals(r: &Replay, t: f64, o: &Options, (h, file, e): (u8, &str, &Effects), strength: &dyn Fn(Who) -> Strong, there: &dyn Fn(Who) -> bool, s: &mut Stage) {
    let friend = |w: Who| w < PLAYERS as Who && w != Who::from(h) && side(w as u8) == side(h);
    for m in r.recent_shots(t, AFTER).into_iter().filter(|m| m.by == h) {
        let uses = e.of(name_and(name_hash(&m.spell), HEALS), On::Hits);
        let Some(end) = m.end.filter(|_| !uses.is_empty()) else { continue };
        let cast = recent(r, h, m.t.into()).filter(|c| c.target.is_some()).max_by_key(|c| c.t);
        let Some((c, to)) = cast.and_then(|c| Some((c, c.target.filter(|w| friend(*w))?))) else { continue };
        let told = if paid(r, (h, to as u8), c.t) { Some(c.t) } else { back_at(r, to as u8, c.t, end + SOON_AFTER) };
        let Some(at) = told.map(|x| f64::from(x.max(m.t))).filter(|at| *at <= t) else { continue };
        if !there(to) || !seen(r, o, to, at) || ![c.t.into(), at].iter().all(|x| seen(r, o, h.into(), *x)) {
            continue;
        }
        // (always the same way: turned to an end it would tell where it came from)
        reached(r, t, o, (h, file, e), (uses, to, at, [0., 1.]), strength(to), s);
    }
    // (over its whole ground at once: whoever stands there, or a step beside it, and gets back health just then)
    for c in recent(r, h, t).filter(|c| !c.stopped && !r.recent_shots(t, AFTER).iter().any(|m| m.by == h && m.spell.eq_ignore_ascii_case(&c.spell))) {
        let uses = e.of(name_and(name_hash(&c.spell), HEALS), On::Hits);
        if uses.is_empty() || !seen(r, o, h.into(), c.t.into()) {
            continue;
        }
        for to in (0..PLAYERS as Who).filter(|w| friend(*w) && there(*w)) {
            let Some(at) = reaches(r, o, c, to).filter(|at| *at <= t && seen(r, o, to, *at)) else { continue };
            let near = r.place_of(to, at).and_then(|p| outside(r, o, c, at, p)).is_some_and(|x| x <= MENDS);
            if near && rises(r, to as u8, at as Ms, at as Ms + SOON_AFTER) {
                reached(r, t, o, (h, file, e), (uses, to, at, [0., 1.]), strength(to), s);
            }
        }
    }
}
/// The look of a shot on whom it reached at `at`, turned `ahead`.
fn reached(
    r: &Replay,
    t: f64,
    o: &Options,
    (h, file, e): (u8, &str, &Effects),
    (uses, to, at, ahead): (&[Use], Who, f64, [f32; 2]),
    strength: Strong,
    s: &mut Stage,
) {
    let (Some(then), Some(now)) = (r.place_of(to, at), r.place_of(to, t)) else { return };
    let age = ((t - at) / 1000.) as f32;
    for u in uses.iter().filter(|u| age < e.effects[u.effect as usize].lasts) {
        let up = sits(r, t, o, e, u, to);
        s.effects.push(Played {
            file: file.into(),
            effect: u.effect,
            seed: seed(h.into(), at, u.effect ^ to),
            age,
            over: None,
            from: on(o, then, up),
            at: on(o, now, up),
            ahead,
            pull: 0.,
            flies: false,
            tied: on(o, now, up),
            strength: strength.0,
            mine: strength.1,
            scale: 1.,
            wide: 0.,
            lit: 0.,
            of: None,
            worn: Some(to),
            bone: 0,
            up: 0.,
        });
    }
}
/// Behind the name of what flies: what is seen on whom it ended at, where the replay names no spell for the damage.
const ENDS: &str = "/ends";
/// The damage of a shot is that close to its end, in milliseconds.
const AT_ONCE: f64 = 40.;
/// So far from where it ended somebody it hit stands at most, in units.
const TOUCHES: f64 = 160.;
/// What is seen on whom a shot ended at before it had flown its whole way: a unit that was hurt at that moment and stood there, else a champion of the
/// others who stood there and lost health then. Several shots of one cast show one hit on each. A shot of the others has to end on ground the team sees.
fn ends(r: &Replay, t: f64, o: &Options, (h, file, e): (u8, &str, &Effects), strength: &dyn Fn(Who) -> Strong, there: &dyn Fn(Who) -> bool, s: &mut Stage) {
    let mut hit: Vec<(Ms, Who)> = vec![];
    for m in r.recent_shots(t, AFTER).into_iter().filter(|m| m.by == h) {
        let uses = e.of(name_and(name_hash(&m.spell), ENDS), On::Hits);
        let Some(end) = m.end.filter(|x| !uses.is_empty() && f64::from(*x) <= t) else { continue };
        let (at, place) = (f64::from(end), burst_at(m));
        if far(place, m.to.map(f64::from)) < f64::from(m.speed) * CLOSE / 1000. {
            continue;
        }
        let off = |w: Who| r.place_of(w, at).map(|p| far(p, place)).filter(|d| *d <= TOUCHES);
        let nearest = |all: &mut dyn Iterator<Item = Who>| all.filter_map(|w| Some((off(w)?, w))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
        let unit = nearest(&mut r.dealt(h, at - AT_ONCE, at + AT_ONCE).filter(|d| d.to >= PLAYERS as Who && d.spell.is_none()).map(|d| d.to));
        let other = || nearest(&mut (0..PLAYERS as u8).filter(|w| side(*w) != side(h)).map(Who::from));
        let Some(to) = unit.or_else(|| other().filter(|w| falls(r, *w as u8, end.saturating_sub(SOON_AFTER / 2), end + SOON_AFTER))) else { continue };
        let known = o.view.is_none() || o.view == Some(side(h)) || (o.lit)(at, place);
        if !known || hit.contains(&(m.t, to)) || !there(to) || !seen(r, o, to, at) {
            continue;
        }
        hit.push((m.t, to));
        let ahead = [0, 1].map(|i| f32::from(m.to[i]) - f32::from(m.from[i]));
        reached(r, t, o, (h, file, e), (uses, to, at, ahead), strength(to), s);
    }
}
/// The replay tells health a moment late.
const SOON_AFTER: Ms = 100;
/// When this champion first gets back [`HEALED`] or more at once between the two moments.
fn back_at(r: &Replay, h: u8, from: Ms, to: Ms) -> Option<Ms> {
    [from, to].iter().filter_map(|t| r.champion_body(h, f64::from(*t))?.heals_at(from, to, HEALED)).min()
}
fn rises(r: &Replay, h: u8, from: Ms, to: Ms) -> bool {
    back_at(r, h, from, to).is_some()
}
/// So long before a cast the replay may tell what the cast did to health: both are from one step of the game. In 48 of 386 heals it was only then.
const JUST_BEFORE: Ms = 5;
/// Was this heal told just before its cast? Somebody else's can be too, so whoever gives it has to lose health in that moment: it is what they pay.
fn paid(r: &Replay, (by, to): (u8, u8), cast: Ms) -> bool {
    let from = cast.saturating_sub(JUST_BEFORE);
    rises(r, to, from, cast) && falls(r, by, from, cast)
}
/// Does this champion lose health between the two moments?
fn falls(r: &Replay, h: u8, from: Ms, to: Ms) -> bool {
    [from, to].iter().filter_map(|t| r.champion_body(h, f64::from(*t))).any(|b| b.hurt(from, to))
}
/// The name under which the look of the way home is in the shared file. (League shows nothing around who begins to teleport.)
const WAY_HOME: &str = "recall/way";
/// What is seen around who sets out for home, until they are gone or break off; and where they come home. `there`: they are drawn.
fn homeward(r: &Replay, t: f64, o: &Options, (h, file, e): (u8, &str, &Effects), strength: Strong, there: bool, s: &mut Stage) {
    let (who, [out, home]) = (Who::from(h), [On::Casts, On::Lands].map(|on| e.of(name_hash(WAY_HOME), on)));
    let Some(b) = r.champion_body(h, t).filter(|_| !out.is_empty()) else { return };
    // (the fast way home looks different in the game. Nothing says beforehand which one it is, and leaving it out would tell that they get there)
    for (from, to, done, _) in b.c.recall.iter().copied().filter(|c| !c.3 && f64::from(c.0) <= t && t < f64::from(c.1 + BACK)) {
        let (start, end) = (f64::from(from), f64::from(to));
        // (who saw them go sees it fade; to all others it was over when they lost sight of them)
        let sees = if t < end { there } else { seen(r, o, who, end - 1.) };
        // (who sets out unseen is known to be there only from where they come into sight)
        let first = || b.c.seen.iter().map(|x| f64::from(x.0)).filter(|x| start < *x && *x <= t.min(end)).reduce(f64::min);
        let around = Some(start).filter(|x| seen(r, o, who, *x)).or_else(first).and_then(|x| r.place_of(who, x)).filter(|_| sees);
        let comes = r.place_of(who, end).filter(|_| done && t >= end && seen(r, o, who, end));
        for (uses, at, age, over) in [(out, around, t - start, (t >= end).then_some(t - end)), (home, comes, t - end, None)] {
            let (Some(at), age, over) = (at.map(|p| on(o, p, 0.)), (age / 1000.) as f32, over.map(|x| (x / 1000.) as f32)) else { continue };
            for u in uses.iter().filter(|u| age < e.effects[u.effect as usize].lasts && over.is_none_or(|x| x < e.effects[u.effect as usize].fades)) {
                s.effects.push(Played {
                    file: file.into(),
                    effect: u.effect,
                    seed: seed(who, start, u.effect),
                    age,
                    over,
                    from: at,
                    at,
                    ahead: [0., 1.],
                    pull: 0.,
                    flies: false,
                    tied: at,
                    strength: strength.0,
                    mine: strength.1,
                    scale: 1.,
                    wide: 0.,
                    lit: 0.,
                    of: None,
                    // (who is thrown leaves it on the ground where they set out)
                    worn: (aloft(r, t, o, who) == 0.).then_some(who),
                    bone: 0,
                    up: 0.,
                });
            }
        }
    }
}
/// The name under which a champion's own file has what its clip shows on the way home.
const OWN_WAY: &str = "home/part";
/// What a champion who is in the picture shows of their own on the way home. Who breaks off sees it fade; who gets there left it behind.
fn sets_out(r: &Replay, t: f64, o: &Options, (h, file, e): (u8, &str, &Effects), strength: Strong, s: &mut Stage) {
    let uses = e.of(name_hash(OWN_WAY), On::Casts);
    let Some(a) = s.actors.iter().find(|a| a.id == Who::from(h)).filter(|_| !uses.is_empty()) else { return };
    let Some(b) = r.champion_body(h, t) else { return };
    let of = r.meta().and_then(|m| o.timings.of(&m.players[h as usize].champion.to_lowercase()));
    let (sin, cos) = a.turn.sin_cos();
    let floor = a.height.unwrap_or_else(|| (o.ground)(a.at[0], a.at[1]));
    let mut new = vec![];
    let ways = b.c.recall.iter().filter(|c| !c.3 && (t < f64::from(c.1) || !c.2 && t < f64::from(c.1 + BACK)));
    // (who did not see it broken off is not told of it: they may come into sight while it fades)
    let ways = ways.filter(|c| t < f64::from(c.1) || seen(r, o, a.id, f64::from(c.1) - 1.));
    for (from, to) in ways.map(|c| (crate::champion::recall_begins(&b, of, c), c.1)).filter(|w| f64::from(w.0) <= t) {
        let over = (t >= f64::from(to)).then(|| ((t - f64::from(to)) / 1000.) as f32);
        for u in uses {
            let (look, age) = (&e.effects[u.effect as usize], ((t - f64::from(from)) / 1000.) as f32 - u.start);
            if age < over.unwrap_or(0.) || age >= look.lasts || over.is_some_and(|x| x >= look.fades) {
                continue;
            }
            let at = [a.at[0] + cos * u.at[0] + sin * u.at[2], floor + u.at[1], a.at[1] - sin * u.at[0] + cos * u.at[2]];
            new.push(Played {
                file: file.into(),
                effect: u.effect,
                seed: seed(h.into(), from.into(), u.effect),
                age,
                over,
                from: at,
                at,
                ahead: [sin, cos],
                pull: 0.,
                flies: false,
                tied: at,
                strength: strength.0,
                mine: strength.1,
                scale: 1.,
                wide: 0.,
                lit: 0.,
                of: None,
                worn: Some(a.id),
                bone: e.bone(u),
                up: 0.,
            });
        }
    }
    s.effects.extend(new);
}
/// The name under which the look of a teleport's end is in the shared file; it is no spell of its own.
const TELEPORT: &str = "teleport";
/// What is seen where a teleport ends, by who sees it end. The replay's own mark whether it came through is not there for teleports: one that did
/// has flown until then, faster than anybody walks.
fn arrives(r: &Replay, t: f64, o: &Options, (h, file, e): (u8, &str, &Effects), strength: Strong, s: &mut Stage) {
    let (who, looks) = (Who::from(h), e.of(name_hash(TELEPORT), On::Lands));
    let Some(b) = r.champion_body(h, t).filter(|_| !looks.is_empty()) else { return };
    let flown = |from: f64, to: f64| r.place_of(who, from).zip(r.place_of(who, to)).map_or(0., |(a, b)| far(a, b));
    for end in b.c.recall.iter().filter(|c| c.3 && c.1 as f64 <= t).map(|c| f64::from(c.1)).filter(|end| flown(end - 400., *end) >= 300.) {
        // (some are still in the air when the replay says it is over)
        let end = (0..15).map(|i| end + (i * PLACE_MS) as f64).find(|x| flown(*x, x + PLACE_MS as f64) < 150.).unwrap_or(end);
        let Some(at) = r.place_of(who, end).filter(|_| (0. ..BACK as f64).contains(&(t - end)) && seen(r, o, who, end)) else { continue };
        let age = ((t - end) / 1000.) as f32;
        for u in looks.iter().filter(|u| age < e.effects[u.effect as usize].lasts) {
            let at = on(o, at, 0.);
            s.effects.push(Played {
                file: file.into(),
                effect: u.effect,
                seed: seed(who, end, u.effect),
                age,
                over: None,
                from: at,
                at,
                ahead: [0., 1.],
                pull: 0.,
                flies: false,
                tied: at,
                strength: strength.0,
                mine: strength.1,
                scale: 1.,
                wide: 0.,
                lit: 0.,
                of: None,
                worn: Some(who),
                bone: 0,
                up: 0.,
            });
        }
    }
}
/// The name under which the looks of a Flash are in the shared file: Casts is where it starts, Lands where it ends. Under the spell's own name they would
/// be drawn around who casts it, and where they aimed.
const FLASH: &str = "flash";
/// What is seen where a Flash starts, and where it ends: each only by who sees the champion there. Both places are the champion's own, never the aim.
fn flashes(r: &Replay, t: f64, o: &Options, (h, file, e): (u8, &str, &Effects), strength: Strong, there: bool, s: &mut Stage) {
    let (who, looks) = (Who::from(h), [On::Casts, On::Lands].map(|on| e.of(name_hash(FLASH), on)));
    if looks.iter().all(|l| l.is_empty()) {
        return;
    }
    for c in recent(r, h, t).filter(|c| c.spell.eq_ignore_ascii_case("summonerflash")) {
        // the places say it a little after the cast, at their next step
        let steps = (c.t.saturating_sub(25).div_ceil(PLACE_MS)..=(c.t + 200) / PLACE_MS).map(|i| f64::from(i * PLACE_MS));
        let jump = |j: f64| Some((j, r.place_of(who, j - 1.)?, r.place_of(who, j)?)).filter(|x| far(x.1, x.2) > 100.);
        let Some((j, from, to)) = steps.filter_map(jump).next().filter(|x| x.0 <= t) else { continue };
        // (who comes into sight between the cast and that step has landed already: nobody saw them start)
        let start = [f64::from(c.t) - 1., f64::from(c.t)].iter().all(|t| seen(r, o, who, *t));
        let (age, now) = (((t - j) / 1000.) as f32, r.place_of(who, t).filter(|_| there).unwrap_or(to));
        for (uses, at, now, _) in [(looks[0], from, from, start), (looks[1], to, now, seen(r, o, who, j))].into_iter().filter(|x| x.3) {
            for u in uses.iter().filter(|u| age < e.effects[u.effect as usize].lasts) {
                let at = on(o, at, 0.);
                s.effects.push(Played {
                    file: file.into(),
                    effect: u.effect,
                    seed: seed(who, j, u.effect),
                    age,
                    over: None,
                    from: at,
                    at: on(o, now, 0.),
                    // (always the same way: turned to an end it would tell who saw only one where the other is)
                    ahead: [0., 1.],
                    pull: 0.,
                    flies: false,
                    tied: at,
                    strength: strength.0,
                    mine: strength.1,
                    scale: 1.,
                    wide: 0.,
                    lit: 0.,
                    of: None,
                    worn: (u.on == On::Lands).then_some(who),
                    bone: 0,
                    up: 0.,
                });
            }
        }
    }
}
/// Behind the name of what goes on: what is seen on minions and monsters each time it hurts them; behind that of a cast: what is there only while it goes on.
const WHILE: &str = "/while";
/// The wounds that something of this champion deals as long as it goes on, of which the replay names no spell: whoever is hurt lies in its area then, and
/// neither an attack nor anything else they pressed can be what did it.
fn meanwhile(r: &Replay, t: f64, o: &Options, (h, e): (u8, &Effects), attacks: &[Attack]) -> Vec<(Who, f64, u32)> {
    let mut found = vec![];
    for d in r.dealt(h, t - AFTER as f64, t).filter(|d| d.to >= PLAYERS as Who && d.spell.is_none()) {
        let at = f64::from(d.t);
        for (x, _) in r.lasted(o.view, h, d.t, 0) {
            let what = name_and(name_hash(x.name), WHILE);
            if e.of(what, On::Hits).is_empty() || attacks.iter().any(|a| a.target == Some(d.to) && a.hit.is_some_and(|b| (f64::from(b) - at).abs() <= CLOSE)) {
                continue;
            }
            let all: Vec<&Cast> =
                [at - BACK as f64, at].into_iter().filter(|x| *x >= 0.).flat_map(|x| r.casts(x, BACK)).filter(|c| c.by == h && c.slot < SLOT_OTHER).collect();
            let Some(c) = all.iter().rev().find(|c| c.spell.eq_ignore_ascii_case(x.name) && !c.stopped) else { continue };
            let other = all.iter().any(|b| b.t != c.t && d.t - b.t <= AFTER);
            let inside = || r.place_of(d.to, at).and_then(|p| outside(r, o, c, at, p)).is_some_and(|x| x <= 65.);
            if !other && inside() {
                found.push((d.to, at, what));
            }
        }
    }
    found
}
/// What is seen on whom blows land that the replay does not name a spell for: attacks without a shot, and spells on minions and monsters.
fn struck<'a>(
    r: &'a Replay,
    t: f64,
    o: &Options<'a>,
    (h, file, e): (u8, &str, &Effects),
    strength: &dyn Fn(Who) -> Strong,
    there: &dyn Fn(Who) -> bool,
    s: &mut Stage,
) {
    let name = r.meta().map_or(String::new(), |m| m.players[h as usize].champion.to_lowercase());
    let mut found: Vec<(Who, f64, u32)> = vec![];
    let fresh = |at: f64| at <= t && t < at + AFTER as f64;
    let attacks = r.champion_body(h, t).map_or(&[][..], |b| &b.c.attacks);
    let of = o.timings.of(&name);
    let k = Clips { t: of, instead: Clips::while_it_lasts((r, o.view), h, of, t, AFTER), ..Default::default() };
    // Is it a spell that hurt them then, one with the same look? (Zeri's attack may begin while her Q is out: its blow is then one of the Q's, which
    // `hits` shows once)
    let told = |&(to, at, what): &(Who, f64, u32)| {
        let look = |n: u32| e.of(n, On::Hits).iter().any(|u| e.of(what, On::Hits).iter().any(|w| w.effect == u.effect));
        let root = |n: &str| of.and_then(|x| x.spell(n)).map(|s| name_hash(&s.root));
        r.dealt(h, at - 1., at + 1.).filter(|d| d.to == to).filter_map(|d| d.spell.as_deref()).any(|n| look(name_hash(n)) || root(n).is_some_and(look))
    };
    // (without a hit it is still in the air, or never arrived)
    let blow = |a: &Attack| a.hit.map(f64::from);
    for a in attacks {
        let (Some(to), Some(at)) = (a.target, blow(a).filter(|x| fresh(*x))) else { continue };
        if a.hit.zip(a.fired).is_some_and(|(hit, fired)| hit > fired) {
            continue;
        }
        found.extend(makes(o.timings, &name, &k, a).map(|n| (to, at, name_hash(&n))).filter(|x| !told(x)));
    }
    let looks = |c: &Cast| {
        let root = of.and_then(|x| x.spell(&c.spell)).map(|s| s.root.as_str()).filter(|r| !r.is_empty());
        [Some(presses::what(r, e, c, On::Hits, t as Ms)), root.map(name_hash)].into_iter().flatten().find(|w| !e.of(*w, On::Hits).is_empty())
    };
    let casts: Vec<(&Cast, u32)> = recent(r, h, t).filter_map(|c| Some((c, looks(c)?))).collect();
    let blows = found.len();
    // (a champion's damage has the name of its spell: `hits`)
    let unit = |w: Who| w >= PLAYERS as Who;
    for (c, what) in &casts {
        // (what is aimed at one of their own is no blow)
        let own = |w: Who| r.unit_body(w, c.t.into()).is_some_and(|b| b.u.team == side(h));
        let Some(to) = c.target.filter(|w| unit(*w) && !own(*w)) else { continue };
        found.extend(reaches(r, o, c, to).filter(|x| fresh(*x)).map(|x| (to, x, *what)));
    }
    if !casts.is_empty() {
        // (`ends` shows what these hit)
        let own = |m: &&Projectile| m.by == h && !e.of(name_and(name_hash(&m.spell), ENDS), On::Hits).is_empty();
        let shots: Vec<f64> = r.recent_shots(t, AFTER).into_iter().filter(own).filter_map(|m| m.end.map(f64::from)).collect();
        for d in r.dealt(h, t - AFTER as f64, t).filter(|d| unit(d.to) && d.spell.is_none()) {
            let at = d.t as f64;
            if attacks.iter().any(|a| a.target == Some(d.to) && blow(a).is_some_and(|b| (b - at).abs() <= CLOSE))
                // (one hit for wounds of a spell that follow each other; an attack before it is none of them)
                || found[blows..].iter().any(|f| f.0 == d.to && (f.1 - at).abs() < 400.)
                || shots.iter().any(|end| (end - at).abs() <= AT_ONCE)
            {
                continue;
            }
            let Some(p) = r.place_of(d.to, at) else { continue };
            let hit = |c: &Cast| {
                let near = match shown(r, o, c) {
                    Some(Shown::At(x)) => (x - at).abs() <= CLOSE,
                    Some(Shown::Flies(x)) => at >= x.go && at <= x.ends() + CLOSE,
                    None => at >= (c.t + c.windup as Ms) as f64 && at <= ended(r, o, c).unwrap_or((c.t + c.windup as Ms) as f64) + CLOSE,
                };
                near && outside(r, o, c, at, p).is_some_and(|x| x <= 65.)
            };
            found.extend(casts.iter().rev().find(|c| hit(c.0)).map(|c| (d.to, at, c.1)));
        }
    }
    if e.uses.iter().any(|u| u.on == On::Hits) {
        found.extend(meanwhile(r, t, o, (h, e), attacks));
    }
    for (to, at, what) in found.into_iter().filter(|x| there(x.0) && seen(r, o, x.0, x.1)) {
        let age = ((t - at) / 1000.) as f32;
        for u in e.of(what, On::Hits).iter().filter(|u| age < e.effects[u.effect as usize].lasts) {
            let (Some(then), Some(now)) = (r.place_of(to, at), r.place_of(to, t)) else { continue };
            let from = known_place(r, o, h.into(), at).unwrap_or(then);
            let up = sits(r, t, o, e, u, to);
            s.effects.push(Played {
                file: file.into(),
                effect: u.effect,
                seed: seed(h.into(), at, u.effect ^ to),
                age,
                over: None,
                from: on(o, then, up),
                at: on(o, now, up),
                ahead: [(then[0] - from[0]) as f32, (then[1] - from[1]) as f32],
                pull: 0.,
                flies: false,
                tied: on(o, from, CHEST),
                strength: strength(to).0 * (1. - age / (AFTER as f32 / 1000.)).clamp(0., 0.25) * 4.,
                mine: strength(to).1,
                scale: 1.,
                wide: 0.,
                lit: 0.,
                of: None,
                worn: Some(to),
                bone: 0,
                up: 0.,
            });
        }
    }
}
/// Of a shot that bursts and hurts everybody around ([`ovr_scene::effects::Use::one`]) only one burst stays: on whom it met, the nearest to where the
/// shot ended. Without a shot: the nearest to who sent it. Of a beam through all of them: the one to the farthest.
fn one_burst(r: &Replay, t: f64, o: &Options, (h, file, e): (u8, &str, &Effects), s: &mut Stage) {
    let once: Vec<u32> = e.uses.iter().filter(|u| u.one()).map(|u| u.effect).collect();
    let through: Vec<u32> = e.uses.iter().filter(|u| u.through()).map(|u| u.effect).collect();
    let mine = |p: &Played| !p.flies && p.file == file && once.contains(&p.effect);
    let when = |p: &Played| t - f64::from(p.age) * 1000.;
    let all: Vec<_> = s.effects.iter().filter(|p| mine(p)).map(|p| (p.effect, when(p), p.from)).collect();
    if all.len() < 2 {
        return;
    }
    let far = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[2] - b[2]);
    // (looked up at the time of the hit, so that it stays the same one as long as the burst lasts)
    let ended = |at: f64| {
        let shots = r.recent_shots(at + CLOSE, AFTER).into_iter().filter(|m| m.by == h);
        let ends = shots.filter_map(|m| Some((f64::from(m.end?), m))).filter(|x| (x.0 - at).abs() <= CLOSE);
        let (end, m) = ends.min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs()))?;
        missile_at(r, o, m, end).map(|p| on(o, p, CHEST))
    };
    s.effects.retain(|p| {
        if !mine(p) {
            return true;
        }
        let mut same = all.iter().filter(|x| x.0 == p.effect && (x.1 - when(p)).abs() <= CLOSE);
        if through.contains(&p.effect) {
            return same.all(|x| far(p.from, p.tied) >= far(x.2, p.tied));
        }
        let to = ended(when(p)).unwrap_or(p.tied);
        same.all(|x| far(p.from, to) <= far(x.2, to))
    });
}
/// What is seen on champions that a spell hurt: the replay names the spell.
fn hits(r: &Replay, t: f64, o: &Options, (h, file, e): (u8, &str, &Effects), strength: &dyn Fn(Who) -> Strong, there: &dyn Fn(Who) -> bool, s: &mut Stage) {
    let of = r.meta().and_then(|m| o.timings.of(&m.players[h as usize].champion.to_lowercase()));
    let all: Vec<_> = r.dealt(h, t - (AFTER + AGAIN) as f64, t).collect();
    for (i, d) in all.iter().enumerate().filter(|(_, d)| t - (d.t as f64) < AFTER as f64 && there(d.to) && seen(r, o, d.to, d.t.into())) {
        let Some(name) = &d.spell else { continue };
        let root_of = |n: &str| of.and_then(|x| x.spell(n)).map(|s| s.root.as_str()).filter(|r| !r.is_empty());
        let root = root_of(name);
        // the last cast of the whole ability, whichever part of it that was
        let last = r.casts(d.t.into(), BACK).filter(|c| c.by == h && root.is_some() && root_of(&c.spell) == root).max_by_key(|c| c.t);
        // Is it of another press than `b`, one that sends shots? (the last ones of a volley may land after the next press; and one that the
        // team did not see is told by nothing)
        let anew = |b: &Dealt| {
            let sent = |c: &Cast| r.recent_shots(d.t.into(), AFTER).iter().any(|m| m.by == h && m.t + 50 >= c.t && root_of(&m.spell) == root);
            d.t - b.t >= VOLLEY && last.is_some_and(|c| b.t < c.t && c.t <= d.t && seen(r, o, h.into(), c.t.into()) && sent(c))
        };
        // (once for hits that follow each other; one that the team did not see showed nothing)
        if all[..i].iter().any(|b| b.to == d.to && b.spell == d.spell && d.t - b.t < AGAIN && !anew(b) && seen(r, o, b.to, b.t.into())) {
            continue;
        }
        let by = r.casts(d.t.into(), BACK).filter(|c| c.by == h && [Some(name.as_str()), root].iter().flatten().any(|n| n.eq_ignore_ascii_case(&c.spell)));
        let cast = by.max_by_key(|c| c.t);
        let kind = cast.map(|c| presses::what(r, e, c, On::Hits, d.t));
        // (last by what was pressed: Jhin's R has its look there, and neither at the shot nor at the whole ability)
        let names = [kind, Some(name_hash(name)), root.map(name_hash), last.map(|c| name_hash(&c.spell))];
        let uses = names.into_iter().flatten().map(|n| e.of(n, On::Hits)).find(|u| !u.is_empty());
        let age = ((t - d.t as f64) / 1000.) as f32;
        // (also when the team did not see the first one: rather nothing than a hit that was none)
        let first = || cast.is_some_and(|c| d.t - c.t <= SOON && !r.dealt(h, c.t.into(), t).any(|b| b.t < d.t && b.to == d.to && b.spell == d.spell));
        for u in uses.unwrap_or(&[]).iter().filter(|u| age < e.effects[u.effect as usize].lasts && (!u.goes || first())) {
            let (Some(then), Some(now)) = (r.place_of(d.to, d.t.into()), r.place_of(d.to, t)) else { continue };
            let from = known_place(r, o, h.into(), d.t.into()).unwrap_or(then);
            let (a, b) = [then, now].map(|p| on(o, p, sits(r, t, o, e, u, d.to))).into();
            s.effects.push(Played {
                file: file.into(),
                effect: u.effect,
                seed: seed(h.into(), d.t.into(), u.effect ^ d.to),
                age,
                over: None,
                from: a,
                at: b,
                ahead: [(then[0] - from[0]) as f32, (then[1] - from[1]) as f32],
                pull: 0.,
                flies: false,
                tied: on(o, from, CHEST),
                strength: strength(d.to).0 * (1. - age / (AFTER as f32 / 1000.)).clamp(0., 0.25) * 4.,
                mine: strength(d.to).1,
                scale: 1.,
                wide: 0.,
                lit: 0.,
                of: None,
                worn: Some(d.to),
                bone: 0,
                up: 0.,
            });
        }
    }
}

#[test]
fn a_speed_that_is_none_throws_nothing() {
    let x = Shot {
        by: 0,
        slot: 0,
        spell: "a".into(),
        files: Default::default(),
        start: 0.,
        end: 500.,
        from: [0., 100., 0.],
        at: [0., 100., 9.],
        hits: None,
        as_it_left: true,
        pull: 0.,
    };
    let up = |down: f64| {
        let y = x.clone().lobbed(8000., 0., down, 250.);
        (y.at[1], y.pull)
    };
    assert_eq!((up(500.), up(1_300_000.)), ((350., 8000.), (100., 0.)));
}
