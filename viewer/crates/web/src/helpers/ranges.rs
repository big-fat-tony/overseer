//! How far everybody's attacks reach, turrets too, and free hits on the one across the lane.
use super::{Ground, Helper, Now, Paper};
use ovr_player::calm::Rank;
use ovr_player::format::{Mark, UnitKind, Who, PLAYERS};
use ovr_player::ranges::{Circle, Hit};
use ovr_scene::stage::{Drawn, Shape};
use std::f32::consts::PI;
use wasm_bindgen::JsValue;

const GROUP: &str = "Attack range";
pub const LIST: &[Helper] = &[
    Helper { id: "range-own", group: GROUP, name: "Own", tip: "How far your attacks reach the nearest enemy; wide ones are hit from further away. A second circle while Caitlyn can hit somebody in her trap or net, and around Azir's soldiers. Thicker while an enemy is in reach.", on: true },
    Helper { id: "range-enemies", group: GROUP, name: "Enemies", tip: "How far the attacks of enemies near you reach. Thicker while you are in reach. Nothing for those your team can't see. Azir's soldiers are left out: the replay doesn't say when you see them.", on: false },
    Helper { id: "range-allies", group: GROUP, name: "Allies", tip: "How far the attacks of allies near you reach.", on: false },
    Helper { id: "range-turrets", group: GROUP, name: "Enemy turrets", tip: "How far enemy turrets near you shoot, and at whom they do. Thicker while you are in reach.", on: false },
    Helper {
        id: "free",
        group: GROUP,
        name: "Free hits",
        tip: "The ring around the one across your lane. Green: from there you hit them and they can't hit you. Red: the other way round. With a gold edge while a hit is free: you shoot, walk back, and their attacks don't reach you. Abilities still can.",
        on: false,
    },
];

/// The watcher's colours.
const BLUE: [f32; 3] = [0.35, 0.70, 1.];
const RED: [f32; 3] = [0.94, 0.35, 0.39];
const GREEN: [f32; 3] = [0.20, 0.79, 0.54];
const GOLD: [f32; 3] = [1., 0.85, 0.2];

/// A line around a place, `wide` pixels from every height, its outer side at `radius`.
fn line(at: [f64; 2], radius: f64, wide: f64, [r, g, b]: [f32; 3], alpha: f64, px: f64) -> Drawn {
    let inner = (1. - wide * px / radius).max(0.5) as f32;
    Drawn { shape: Shape::Disc { at: at.map(|v| v as f32), radius: radius as f32, inner, turn: 0., angle: PI }, colour: [r, g, b, alpha as f32], glows: false }
}
fn circle(c: &Circle, colour: [f32; 3], px: f64) -> Drawn {
    line(c.at, c.radius, 1.6 + 1.8 * c.inside, colour, (0.5 + 0.45 * c.inside) * c.shown, px)
}

pub fn shapes(n: &Now, out: &mut Ground) {
    let (Some(me), t, on) = (n.me, n.ms(), |id| n.on.on(id)) else { return };
    let all = n.replay.champions(n.t);
    if on("range-turrets") {
        out.at(Rank::Danger).extend(n.replay.turret_circles(&all, me, t).iter().map(|x| circle(&x.circle, RED, n.px)));
    }
    if let Some(d) = on("free").then(|| n.replay.duel(&all, me, t)).flatten() {
        let open = d.hit == Some(Hit::Open);
        let (low, high) = (d.mine.min(d.theirs), d.mine.max(d.theirs));
        if high - low >= 1. {
            let c = if d.mine > d.theirs { GREEN } else { RED };
            let shape = Shape::Disc { at: d.at.map(|v| v as f32), radius: high as f32, inner: (low / high) as f32, turn: 0., angle: PI };
            out.at(Rank::Danger).push(Drawn { shape, colour: [c[0], c[1], c[2], (if open { 0.4 } else { 0.16 } * d.shown) as f32], glows: false });
        }
        if open {
            out.at(Rank::Danger).push(line(d.at, d.mine, 3., GOLD, 0.95, n.px));
        }
    }
    if on("range-allies") {
        out.at(Rank::Past).extend(n.replay.circles(&all, me, t, true).iter().map(|c| circle(&Circle { shown: c.shown * 0.7, ..*c }, BLUE, n.px)));
    }
    if on("range-enemies") {
        out.at(Rank::Fight).extend(n.replay.circles(&all, me, t, false).iter().map(|c| circle(c, RED, n.px)));
    }
    if on("range-own") {
        // (always the strongest line: it is asked for most)
        let own = |c: &Circle| line(c.at, c.radius, 2. + 1.6 * c.inside, BLUE, 0.7 + 0.25 * c.inside, n.px);
        out.at(Rank::Range).extend(n.replay.more_circles(&all, me, t).iter().map(|c| circle(c, BLUE, n.px)).chain(n.replay.own_circle(&all, me, t).iter().map(own)));
    }
}

/// What a turret shoots at, as a player calls it.
fn name(n: &Now, me: u8, who: Who) -> String {
    if who == me as Who {
        return "you".into();
    }
    if (who as usize) < PLAYERS {
        return n.replay.meta().and_then(|m| m.players.get(who as usize)).map_or("a champion".into(), |p| p.champion.clone());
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
                Some(w) => (format!("Shoots at {}", name(n, me, w)), if w == me as Who { "#ff6b70" } else { "#ece9e1" }),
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
            Some(Hit::Soon(ms)) => (format!("Free hit in {:.1}", ms as f64 / 1000.), "#ffd933"),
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
