//! What lies between the bodies: the spells, and the shots of attacks, minions and turrets.
use crate::clips::Clips;
use crate::effects::{aloft, attack, start};
use crate::spells::{colour as tone, hidden, spells, CHEST};
use crate::{far, unit, Areas, Options};
use ovr_player::format::{BuildingKind, Ms, Team, UnitKind};
use ovr_player::{Replay, Swing};
use ovr_scene::stage::{Drawn, Shape, Stage};

/// Height of the top of a turret.
const TOP: f64 = 420.;
/// No shot flies longer, in milliseconds.
const LONGEST: Ms = 2500;

/// Of an attack.
fn colour(team: Team) -> [f32; 4] {
    let [r, g, b] = tone(team, 9);
    [r, g, b, 0.9]
}
struct Flight {
    from: [f64; 2],
    to: [f64; 2],
    /// Heights over the ground.
    up: (f64, f64),
    /// How far it has come, 0-1.
    k: f64,
    radius: f32,
    colour: [f32; 4],
    /// How much it loses where the watching team does not see the ground.
    lit: f32,
}
fn bolt(o: &Options, f: Flight, s: &mut Stage) {
    let long = far(f.from, f.to).max(1.);
    let at = |k: f64| {
        let p: [f64; 2] = std::array::from_fn(|i| f.from[i] + k * (f.to[i] - f.from[i]));
        let ground = (o.ground)(p[0] as f32, p[1] as f32);
        [p[0] as f32, ground + (f.up.0 + k * (f.up.1 - f.up.0)) as f32, p[1] as f32]
    };
    let tail = (f.k - 6. * f.radius as f64 / long).max(0.);
    s.shapes.push(Drawn { shape: Shape::Bolt { at: at(f.k), tail: at(tail), radius: f.radius }, colour: f.colour, glows: true, lit: f.lit });
}

/// How much does it lose without light, `k` of the way from `from` to `to`, for all of which it takes `long` milliseconds?
#[allow(clippy::too_many_arguments)]
fn dark(r: &Replay, o: &Options, by: Team, from: [f64; 2], to: [f64; 2], k: f64, long: f64, t: f64) -> f32 {
    hidden(r, o.view, by, [0, 1].map(|i| from[i] + k * (to[i] - from[i])), far(from, to) / long.max(1.), t)
}

pub fn shapes(r: &Replay, t: f64, o: &Options, (areas, hits): (Areas, bool), s: &mut Stage) {
    let ms = t.max(0.) as Ms;
    // only what flies from or to somebody in the picture
    let shown: std::collections::HashSet<u32> = s.actors.iter().map(|a| a.id).collect();
    let side = |h: u8| if h < 5 { Team::Blue } else { Team::Red };
    // (before them are the marks of things that have no look, as a trap: they stay)
    let things = s.shapes.len();
    spells(r, t, o, &|h| shown.contains(&(h as u32)), s);
    let rings = std::mem::take(&mut s.rings);
    if areas == Areas::Never || !hits {
        let of_spells = s.shapes.split_off(things);
        s.shapes.extend(of_spells.into_iter().filter(|d| d.glows || if rings.contains(&d.shape) { hits } else { areas != Areas::Never }));
    }
    if areas != Areas::Usual {
        s.areas.clear();
    }
    for h in 0..10u8 {
        let Some(b) = r.champion_body(h, t).filter(|_| shown.contains(&(h as u32))) else { continue };
        for a in &b.c.attacks {
            let (Some(f), Some(hit), Some(u)) = (a.fired, a.hit, a.target) else { continue };
            if f <= ms && ms < hit {
                if let (Some(from), Some(to)) = (r.place_of(h as u32, f as f64), r.place_for(o.view, u, t)) {
                    let k = (t - f as f64) / (hit - f) as f64;
                    let lit = dark(r, o, side(h), from, to, k, (hit - f) as f64, t);
                    let name = r.meta().map_or("", |m| &m.players[h as usize].champion).to_lowercase();
                    if crate::effects::pellets(r, o, h, &name, f) {
                        continue;
                    }
                    let attack = attack(o.timings, &name, a.slot, a.spell).unwrap_or_default();
                    let (from, up) = start(r, o, h, &attack, (f as f64, u), from);
                    bolt(o, Flight { from, to, up: (up, CHEST + aloft(r, t, o, u)), k, radius: 12., colour: colour(o.colours.shown(side(h))), lit }, s);
                }
            }
        }
    }
    let mut shot = |k: &Clips, (swings, filed): (&[Swing], bool), from: &dyn Fn(f64) -> [f64; 2], up: f64, radius: f32, team: Team| {
        // (one can be on its way while the arm goes up for the next: every one that has yet to hit, by itself)
        let key = |x: &Swing| x.hit.or(x.start).unwrap_or(0);
        let ahead = swings[swings.partition_point(|x| key(x) + LONGEST <= ms)..].iter().take_while(|x| key(x) < ms + LONGEST);
        for one in ahead.filter(|x| x.hit.is_none_or(|h| h > ms)) {
            let Some((x, fell)) = unit::flown((r, o.view), k, one, filed, t, from).filter(|x| t < f64::from(x.0.hit)) else { continue };
            if let Some(to) = r.place_for(o.view, x.target, fell.map_or(t, |f| t.min(f64::from(f) - 1.))) {
                let (from, long) = (from(x.went), (x.hit as f64 - x.went).max(1.));
                let k = (t - x.went) / long;
                bolt(o, Flight { from, to, up: (up, CHEST + aloft(r, t, o, x.target)), k, radius, colour: colour(o.colours.shown(team)), lit: dark(r, o, team, from, to, k, long, t) }, s);
            }
        }
    };
    for b in r.unit_bodies(t).filter(|b| shown.contains(&b.u.id) && !b.swings().is_empty()) {
        // (few monsters shoot, and those that do have a speed for it)
        let radius = if b.u.kind == UnitKind::Siege { 18. } else { 10. };
        let k = Clips { t: o.timings.of(&unit::name(b.u)), ..Default::default() };
        shot(&k, (b.swings(), ovr_player::by_file(b.u.kind)), &|t| b.at(t), CHEST / 2., radius, b.u.team);
    }
    let turret = Clips { t: o.timings.of("turret"), ..Default::default() };
    for (i, b) in r.tables().map_or(&[][..], |t| &t.buildings).iter().enumerate().filter(|b| b.1.kind != BuildingKind::Crystal) {
        shot(&turret, (r.building_swings(i), true), &|_| b.at.map(f64::from), TOP, 24., b.team);
    }
    crate::crowd::thin(&mut s.shapes);
}
