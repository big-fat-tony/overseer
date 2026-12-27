//! From a decoded replay to a [`Stage`]: who stands where, looks where, and plays which clip at which moment.
//!
//! [`stage`] looks only at the time it is asked for: a jump to a moment gives the same as playing up to it. Nothing is remembered between two
//! calls; what a body did a moment ago, and how far the change from it has come, is worked out anew from the times in the replay.
mod borne;
mod champion;
pub mod clips;
mod course;
mod shapes;
mod spells;
#[cfg(test)]
mod tests;
mod unit;

pub use spells::{ended, missile_at, outside, shown, straight, Flight, Shown};
pub use unit::name as unit_name;

use ovr_player::format::{Team, What};
use ovr_player::Replay;
use ovr_scene::stage::{Act, Stage};
use ovr_scene::{Index, Model, Thing, Timings};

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
    /// (player, slot) of spells whose ground somebody else draws at this moment: only what flies is drawn of them.
    pub bare: &'a [(u8, u8)],
}

/// Milliseconds one clip takes to become another.
const BLEND: f64 = 150.;
/// The same into a blow, which is short itself.
const BLEND_QUICK: f64 = 90.;
/// Degrees a second a body turns. The replay says where to and when, not how fast; this is a guess that looks right.
const TURN: f64 = 1000.;

/// The picture at `t` milliseconds of game time.
pub fn stage(r: &Replay, t: f64, o: &Options) -> Stage {
    let mut s = Stage { seconds: (t / 1000.) as f32, layer: layer(r, t), ..Default::default() };
    champion::champions(r, t, o, &mut s);
    unit::units(r, t, o, &mut s);
    unit::buildings(r, t, o, &mut s);
    shapes::shapes(r, t, o, &mut s);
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

/// What plays now and what still fades out. `state`: what is done at a time (None: no body then), `act`: the clip of that at `t`.
fn blended<S: Clone + PartialEq>(t: f64, long: f64, now: &S, state: impl Fn(f64) -> Option<S>, act: impl Fn(&S) -> Act) -> Option<(Act, f32)> {
    let before = state(t - long)?;
    if before == *now {
        return None;
    }
    // the change lies between a and b
    let (mut a, mut b, mut from) = (t - long, t, before);
    while b - a > 2. {
        let m = (a + b) / 2.;
        match state(m)? {
            s if s == *now => b = m,
            s => (a, from) = (m, s),
        }
    }
    let k = ((t - b) / long).clamp(0., 1.) as f32;
    Some((act(&from), k * k * (3. - 2. * k)))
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
