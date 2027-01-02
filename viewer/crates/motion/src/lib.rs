//! From a decoded replay to a [`Stage`]: who stands where, looks where, and plays which clip at which moment.
//!
//! [`stage`] looks only at the time it is asked for: a jump to a moment gives the same as playing up to it. Nothing is remembered between two
//! calls; what a body did a moment ago, and how far the change from it has come, is worked out anew from the times in the replay.
pub mod aims;
mod aloft;
pub mod alone;
mod borne;
pub mod breaks;
pub mod brush;
mod champion;
pub mod camps;
pub mod clicks;
pub mod clips;
mod course;
mod crowd;
pub mod crystals;
pub mod effects;
pub mod heard;
pub mod eye;
mod eyes;
mod fog;
mod laid;
pub mod platings;
mod presses;
mod real;
mod late;
mod realm;
mod shapes;
mod spells;
mod step;
mod stops;
#[cfg(test)]
mod tests;
pub mod throws;
mod unit;
pub mod wards;

pub use spells::{ended, missile_at, outside, shown, straight, Flight, Shown};
pub use eyes::{watchers, Eyes};
pub use late::late;
pub use realm::look_inside;
pub use stops::{flown_on, fly_on};
pub use step::{step, way, Step};

use ovr_player::format::{Team, Unit, What};
use ovr_player::{Colours, Replay};
use ovr_scene::stage::{Act, Stage};
use ovr_scene::{Index, Model, Thing, Timings};

/// The game's name of a unit's model, lower case.
pub fn unit_name(u: &Unit) -> String {
    unit::name(u).into_owned()
}
/// Whose colour it has: the name of the other side's minion where the two have changed colours.
pub fn unit_look(u: &Unit, colours: Colours) -> String {
    unit::looks_like(u, colours).into_owned()
}
pub use unit::{in_its_place, minion_look, thing_look};

pub struct Options<'a> {
    /// `timings.ova`. Without it everybody still moves, but blows and clips do not fall together.
    pub timings: &'a Timings,
    /// Which file a champion's or a unit's model is in. What is not in there is asked for by its plain name ("unit/sru_blue").
    pub index: &'a Index,
    /// A model that is loaded, by its file: what clips it really has. None: not loaded, then what `timings` says counts.
    pub model: &'a dyn Fn(&str) -> Option<&'a Model>,
    /// Buildings of the map (`Terrain::things`): they stand, shoot and fall as actors. Empty: no buildings.
    pub things: &'a [Thing],
    /// Height of the ground at x, z: for what flies.
    pub ground: &'a dyn Fn(f32, f32) -> f32,
    /// Only what this team sees; None: everything.
    pub view: Option<Team>,
    /// Drawn with an edge.
    pub follow: Option<u8>,
    /// Which side has which colour, and whose minions and buildings look like whose.
    pub colours: Colours,
    /// (player, slot) of spells whose ground somebody else draws at this moment: only what flies is drawn of them.
    pub bare: &'a [(u8, u8)],
    /// Does the team of `view` see the ground at this place then? A shot of the others that begins there, away from its champion, is drawn from where
    /// it comes into sight. See [`Eyes`]. Never asked without a `view`.
    pub lit: &'a dyn Fn(f64, [f64; 2]) -> bool,
}

/// Milliseconds one clip takes to become another.
const BLEND: f64 = 150.;
/// The same into a blow, which is short itself.
const BLEND_QUICK: f64 = 90.;
/// Degrees a second a body turns. The replay says where to and when, not how fast; this is a guess that looks right.
const TURN: f64 = 1000.;
/// How fast whoever is thrown into the air is pulled down, in units a second each second, for each 1 of what the table of the throws says of a spell.
/// Measured on pictures of the game: 149 on three throws, 158 and 140 on two others.
pub const FALL: f64 = 150.;

/// The picture at `t` milliseconds of game time.
pub fn stage(r: &Replay, t: f64, o: &Options) -> Stage {
    stage_with(r, t, o, Areas::Always, true)
}
/// When the ground of a spell is drawn, with the lines between champions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Areas {
    /// Only while the game's own look of the spell does not show it: [`effects::effects`] takes it away where that is really there.
    #[default]
    Usual,
    Always,
    Never,
}
/// The same. `hits`: rings at whoever a spell hits, and short glows at the feet of who is hurt, healed or shielded. What flies is there in any case.
pub fn stage_with(r: &Replay, t: f64, o: &Options, areas: Areas, hits: bool) -> Stage {
    let mut s = Stage { seconds: (t / 1000.) as f32, layer: layer(r, t), ..Default::default() };
    champion::champions(r, t, o, true, &mut s);
    unit::units(r, t, o, None, &mut s);
    unit::buildings(r, t, o, None, &mut s);
    shapes::shapes(r, t, o, (areas, hits), &mut s);
    s
}
/// Only who is there, where, and how tall, as in [`stage`]: enough for the bars and words over them, and quick. What they do is not worked out.
/// Of units and buildings only those at a place that is `near`.
pub fn bodies(r: &Replay, t: f64, o: &Options, near: &dyn Fn([f64; 2]) -> bool) -> Stage {
    let mut s = Stage { seconds: (t / 1000.) as f32, ..Default::default() };
    champion::champions(r, t, o, false, &mut s);
    unit::units(r, t, o, Some(near), &mut s);
    unit::buildings(r, t, o, Some(near), &mut s);
    s
}

/// The map after the second dragon has fallen is that of the third: its bit in `Piece::layers`. Known once the third has fallen too.
fn layer(r: &Replay, t: f64) -> u8 {
    let events = r.tables().map_or(&[][..], |t| &t.events);
    let mut dragons = events.iter().filter_map(|e| match &e.what {
        What::Epic { name, .. } => name.strip_prefix("dragon_").map(|n| (e.t, n)),
        _ => None,
    });
    let (Some(second), Some((_, kind))) = (dragons.nth(1), dragons.next()) else { return 0 };
    if t < second.0 as f64 {
        return 0;
    }
    ["fire", "earth", "water", "air", "hextech", "chemtech"].iter().position(|k| *k == kind).map_or(0, |i| i as u8 + 1)
}

/// What still fades out at `t`, the oldest first, and how much of what came after it has taken over: a second change may come before the first is
/// done. `state`: what is done at a time (None: no body then), `long`: how many milliseconds the change from one thing to another takes, `act`: the clip of
/// something at `t`.
fn blended<S: Clone + PartialEq>(t: f64, now: &S, long: impl Fn(&S, &S) -> f64, state: impl Fn(f64) -> Option<S>, act: impl Fn(&S) -> Act) -> Vec<(Act, f32)> {
    /// Looks this many times into the time a change takes; what lasts shorter may be missed.
    const LOOKS: usize = 3;
    let from = t - BLEND;
    let Some(mut was) = state(from) else { return vec![] };
    let (mut out, mut a): (Vec<(S, f32)>, f64) = (vec![], from);
    for i in 1..=LOOKS {
        let z = from + BLEND * i as f64 / LOOKS as f64;
        let there = if i == LOOKS { Some(now.clone()) } else { state(z) };
        let Some(there) = there else { return vec![] };
        // (each round finds the first change after a)
        for _ in 0..4 {
            if was == there {
                break;
            }
            let (mut lo, mut hi, mut next) = (a, z, there.clone());
            while hi - lo > 2. {
                let m = (lo + hi) / 2.;
                match state(m) {
                    Some(s) if s != was => (hi, next) = (m, s),
                    _ => lo = m,
                }
            }
            let k = ((t - hi) / long(&was, &next)).clamp(0., 1.) as f32;
            if k >= 1. {
                out.clear();
            } else {
                out.push((was, k * k * (3. - 2. * k)));
            }
            (was, a) = (next, hi);
        }
        (was, a) = (there, z);
    }
    out.into_iter().map(|(s, k)| (act(&s), k)).collect()
}

/// `from` turned towards `to`, both in degrees, for `ms` milliseconds; the short way.
fn turned(from: f64, to: f64, ms: f64) -> f64 {
    let d = (to - from + 180.).rem_euclid(360.) - 180.;
    from + d.clamp(-TURN * ms / 1000., TURN * ms / 1000.)
}
/// Degrees from north to the east.
fn towards(from: [f64; 2], to: [f64; 2]) -> f64 {
    (to[0] - from[0]).atan2(to[1] - from[1]).to_degrees()
}
fn far(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
/// The same number for the same thing, spread evenly: to choose one of several clips.
fn mixed(a: u32, b: u32) -> usize {
    let x = (a ^ b.rotate_left(16)).wrapping_mul(0x9e37_79b1);
    (x ^ (x >> 15)) as usize
}
