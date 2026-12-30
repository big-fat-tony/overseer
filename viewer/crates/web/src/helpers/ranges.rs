//! How far everybody's attacks reach, turrets too, when they can attack again, and free hits on the one across the lane. Drawn as the replay watcher
//! does it (labeler/src/decal.rs).
use super::{Ground, Helper, Now, Paper};
use ovr_player::calm::Rank;
use ovr_player::format::{Mark, UnitKind, Who, PLAYERS};
use ovr_player::ranges::{across, Circle, Foot, Hit};
use ovr_scene::stage::{Drawn, Shape};
use std::f32::consts::PI;
use wasm_bindgen::JsValue;

const GROUP: &str = "Ranges";
const TIMER: &str = "swings";
pub const LIST: &[Helper] = &[
    Helper { id: "range-own", group: GROUP, name: "Your attack range", tip: "How far your attacks reach the nearest enemy; wide ones are hit from further away. A second circle while Caitlyn can hit somebody in her trap or net, and around Azir's soldiers. Thicker while an enemy is in reach.", on: true },
    Helper { id: "range-enemies", group: GROUP, name: "Enemies' attack range", tip: "How far the attacks of enemies near you reach. Thicker while you are in reach. Nothing for those your team can't see. Azir's soldiers are left out: the replay doesn't say when you see them.", on: true },
    Helper { id: "range-allies", group: GROUP, name: "Allies' attack range", tip: "How far the attacks of allies near you reach.", on: false },
    Helper { id: "range-turrets", group: GROUP, name: "Enemy turrets' range", tip: "How far enemy turrets near you shoot, and at whom they do. Thicker while you are in reach.", on: true },
    Helper { id: TIMER, group: GROUP, name: "Attack timer", tip: "A ring at your feet and at those of the enemies your team sees. Gold fills while the arm goes up, until the shot leaves; then white, until they can attack again", on: true },
    Helper {
        id: "free",
        group: GROUP,
        name: "Free hits",
        tip: "The ring around the one across your lane. Green: from there you hit them and they can't hit you. Red: the other way round. With a gold edge while a hit is free: you shoot, walk back, and their attacks don't reach you. Abilities still can.",
        on: true,
    },
];

/// The watcher's colours.
const BLUE: [f32; 3] = [0.35, 0.70, 1.];
const RED: [f32; 3] = [0.94, 0.35, 0.39];
const GREEN: [f32; 3] = [0.20, 0.79, 0.54];
const GOLD: [f32; 3] = [1., 0.85, 0.2];
const WHITE: [f32; 3] = [0.93, 0.93, 0.93];
/// Around a body, and the attack timer around that.
const FOOT: f64 = 65.;
const TIMED: f64 = 84.;

/// A line around a place, `wide` pixels from every height, its outer side at `radius`.
fn line(at: [f64; 2], radius: f64, wide: f64, [r, g, b]: [f32; 3], alpha: f64, px: f64) -> Drawn {
    let inner = (1. - wide * px / radius).max(0.5) as f32;
    Drawn { shape: Shape::Disc { at: at.map(|v| v as f32), radius: radius as f32, inner, turn: 0., angle: PI }, colour: [r, g, b, alpha as f32], glows: false, lit: 0. }
}
/// A range with a glow on its inner side. `strong`, 0-1: the two across a lane, and whoever can hit the player now.
fn circle(c: &Circle, colour: [f32; 3], strong: f64, px: f64) -> Drawn {
    let mix = |a: f64, b: f64| a + (b - a) * strong.max(c.inside);
    let glow = [mix(60., 110.), mix(0.24, 0.36)];
    ring(c.at, c.radius, mix(5., 9.).max(mix(1.6, 2.6) * px), glow, 1., colour, mix(0.5, 0.95) * c.shown)
}
/// The player's own, as `range-own`. `radius`: how far they reach.
pub fn own(at: [f64; 2], radius: f64, px: f64) -> Drawn {
    circle(&Circle { who: 0, at, radius, shown: 1., inside: 0. }, BLUE, 1., px)
}
/// `share` of a line around a place, clockwise from north. `glow`: how far it goes inside, and how strong it is.
fn ring(at: [f64; 2], radius: f64, wide: f64, [glow, deep]: [f64; 2], share: f64, [r, g, b]: [f32; 3], alpha: f64) -> Drawn {
    let (turn, angle) = (share as f32 * PI, share as f32 * PI);
    let shape = Shape::Ring { at: at.map(|v| v as f32), radius: radius as f32, wide: wide as f32, glow: glow as f32, deep: deep as f32, turn, angle };
    Drawn { shape, colour: [r, g, b, alpha as f32], glows: false, lit: 0. }
}
/// As wide as a body: a line in the colour of their side, filled in the other one while somebody there can hit them.
fn foot(f: &Foot, [own, other]: [[f32; 3]; 2], px: f64) -> [Drawn; 2] {
    let full = Shape::Disc { at: f.at.map(|v| v as f32), radius: FOOT as f32, inner: 0., turn: 0., angle: PI };
    let fill = Drawn { shape: full, colour: [other[0], other[1], other[2], 0.75 * f.held as f32], glows: false, lit: 0. };
    [fill, ring(f.at, FOOT, 5f64.max(1.6 * px), [0.; 2], 1., own, 0.9)]
}
fn timers(n: &Now, me: u8, out: &mut Ground) {
    let all = n.replay.champions(n.t);
    for c in all.iter().filter(|c| c.player == me || (c.player < 5) != (me < 5)) {
        let Some(s) = n.replay.swing(me, c, n.ms()) else { continue };
        let colour = if s.waits { WHITE } else { GOLD };
        let wide = 6f64.max(2. * n.px);
        let to = out.at(if c.player == me { Rank::Range } else { Rank::Fight });
        to.push(ring(c.at, TIMED, wide, [0.; 2], 1., colour, 0.3));
        if s.share > 0.01 {
            to.push(ring(c.at, TIMED, wide, [45., 0.3], s.share, colour, 0.95));
        }
    }
}

pub fn shapes(n: &Now, out: &mut Ground) {
    let (Some(me), t, on) = (n.me, n.ms(), |id| n.on.on(id)) else { return };
    let all = n.replay.champions(n.t);
    if on("range-turrets") {
        out.at(Rank::Danger).extend(n.replay.turret_circles(&all, me, t).iter().map(|x| circle(&x.circle, RED, 0., n.px)));
    }
    if let Some(d) = on("free").then(|| n.replay.duel(&all, me, t)).flatten() {
        let open = d.hit == Some(Hit::Open);
        let (low, high) = (d.mine.min(d.theirs), d.mine.max(d.theirs));
        if high - low >= 1. {
            let c = if d.mine > d.theirs { GREEN } else { RED };
            let shape = Shape::Disc { at: d.at.map(|v| v as f32), radius: high as f32, inner: (low / high) as f32, turn: 0., angle: PI };
            out.at(Rank::Danger).push(Drawn { shape, colour: [c[0], c[1], c[2], (if open { 0.45 } else { 0.2 } * d.shown) as f32], glows: false, lit: 0. });
        }
        if open {
            // (not of the band's rank: its edge is there already, and a second one would be left out)
            out.at(Rank::Range).push(line(d.at, d.mine, 14f64.max(4. * n.px) / n.px, GOLD, 1., n.px));
        }
    }
    if on("range-allies") {
        out.at(Rank::Past).extend(n.replay.circles(&all, me, t, true).iter().map(|c| circle(&Circle { shown: c.shown * 0.7, ..*c }, BLUE, 0., n.px)));
    }
    if on("range-enemies") {
        for c in n.replay.circles(&all, me, t, false) {
            let lane = c.who == Who::from(across(me));
            out.at(if lane { Rank::Range } else { Rank::Fight }).push(circle(&c, RED, f64::from(u8::from(lane)), n.px));
        }
        out.at(Rank::Range).extend(n.replay.feet(&all, me, t, true).iter().flat_map(|f| foot(f, [RED, BLUE], n.px)));
    }
    if on(TIMER) {
        timers(n, me, out);
    }
    if on("range-own") {
        // (always the strongest line: it is asked for most)
        let more = n.replay.more_circles(&all, me, t);
        let own = n.replay.own_circle(&all, me, t);
        out.at(Rank::Range).extend(more.iter().map(|c| circle(c, BLUE, 0., n.px)).chain(own.iter().map(|c| circle(c, BLUE, 1., n.px))));
        out.at(Rank::Range).extend(n.replay.feet(&all, me, t, false).iter().flat_map(|f| foot(f, [BLUE, RED], n.px)));
    }
}

/// What a turret shoots at, as a player calls it.
fn name(n: &Now, me: u8, who: Who) -> String {
    if who == me as Who {
        return "you".into();
    }
    if (who as usize) < PLAYERS {
        return n.replay.meta().and_then(|m| m.players.get(who as usize)).map_or("a champion".into(), |p| p.name.clone());
    }
    let kind = n.replay.units(n.t).find(|u| u.unit.id == who).map(|u| u.unit.kind);
    match kind {
        Some(UnitKind::Melee) => "a melee minion",
        Some(UnitKind::Caster) => "a caster minion",
        Some(UnitKind::Siege) => "a cannon minion",
        Some(UnitKind::Super) => "a super minion",
        Some(UnitKind::Herald) => "the Herald",
        _ => "something else",
    }
    .into()
}

pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    let (Some(me), t) = (n.me, n.ms()) else { return Ok(()) };
    let all = n.replay.champions(n.t);
    let put = |who: Who, rank: Rank, s: String, at: [f64; 2], down: f64, colour: &'static str| {
        if let Some([x, y]) = (p.pixel)(at, 0.) {
            p.of(who).say(rank, s, [x, y + down * p.k], 15., colour);
        }
    };
    if n.on.on("range-turrets") {
        for x in n.replay.turret_circles(&all, me, t) {
            let inside = x.circle.inside >= 0.5;
            let (s, colour) = match x.target {
                Some(w) => (format!("Shoots at {}", name(n, me, w)), if w == me as Who { "#ff6b70" } else if (w as usize) < PLAYERS { super::more::side(n.colours, w as u8) } else { "#ece9e1" }),
                None if inside && x.idle => ("You are in its reach".into(), "#ffd933"),
                None => continue,
            };
            let rank = if x.target.is_some_and(|w| w != me as Who) { Rank::Map } else { Rank::Danger };
            put(x.circle.who, rank, s, x.circle.at, 46., colour);
        }
    }
    if let Some(d) = n.on.on("free").then(|| n.replay.duel(&all, me, t)).flatten() {
        let (s, colour) = match d.hit {
            None => return Ok(()),
            Some(Hit::Open) => ("Free hit: shoot, then back".into(), "#ffd933"),
            Some(Hit::Just) => ("That was a free hit".into(), "#9aa4b0"),
            Some(Hit::Over(Mark::Good)) => ("Free hit taken".into(), "#33c98a"),
            Some(Hit::Over(Mark::Unsure)) => ("Free hit, but they hit back".into(), "#ffd933"),
            Some(Hit::Over(_)) => ("Free hit missed".into(), "#f05963"),
        };
        put(d.on.into(), Rank::Danger, s, d.at, 60., colour);
    }
    Ok(())
}
