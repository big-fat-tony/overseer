//! Last hits: which minion next and when, and which were missed.
use super::desk::width;
use super::{Helper, Now, Paper};
use crate::over::{ring, words};
use ovr_player::calm::Rank;
use ovr_player::farm::{self, is_lane_minion, Takes};
use ovr_player::format::{Mark, Ms, Team, Who};
use ovr_scene::stage::{Drawn, Shape};
use std::f32::consts::PI;
use wasm_bindgen::JsValue;

const BARS: &str = "lasthit-bars";
const NEXT: &str = "lasthit-next";
const MISSED: &str = "lasthit-missed";
const COUNT: &str = "lasthit-count";
const GROUP: &str = "Last hits and waves";
pub const LIST: &[Helper] = &[
    Helper {
        id: BARS,
        group: GROUP,
        name: "One attack on minions",
        tip: "A white line in the health bar of enemy minions: what the next attack takes, going by the last ones. Below it one attack kills the minion. The health turns gold when it is time to begin that attack.",
        on: true,
    },
    Helper {
        id: NEXT,
        group: GROUP,
        name: "Which minion next",
        tip: "A ring around the minion to hit next. It fills like a clock: when it is full, begin the attack. Gold: the last hit. White: hit it once now, so that one attack is enough later, as under a turret. Numbers: the ones after it. A golden line in its health bar: from there on begin the attack, others do the rest before it lands.",
        on: true,
    },
    Helper { id: MISSED, group: GROUP, name: "Missed last hits", tip: "Says why where a minion died that could have been had, or by how much the attack came too late.", on: true },
    Helper { id: COUNT, group: GROUP, name: "Count of last hits", tip: "In lane so far: last hits, minions that could have been had, and attacks that came too late.", on: false },
];

const GOLD: &str = "#ffd166";
const WHITE: &str = "#ece9e1";
const RED: &str = "#ff7a6b";
/// Around a minion's feet, and how much of it the line leaves free.
const RING: f32 = 65.;
const INNER: f32 = 0.9;
/// So far from the player minions are of interest.
const NEAR: f64 = 2000.;
/// So long a missed one is spoken of.
const SAID_MS: Ms = 2500;

fn colour(kills: bool, alpha: f32) -> [f32; 4] {
    if kills {
        [1., 0.82, 0.4, alpha]
    } else {
        [0.93, 0.91, 0.88, alpha]
    }
}
/// Of a minion their team sees.
fn place(n: &Now, unit: Who) -> Option<[f64; 2]> {
    let red = n.me? >= 5;
    n.replay.units(n.t).find(|u| u.unit.id == unit && u.seen[red as usize]).map(|u| u.at)
}

pub fn shapes(n: &Now, out: &mut Vec<Drawn>) {
    let Some(f) = n.made().map(|h| &h.farm).filter(|_| n.on.on(NEXT)) else { return };
    for h in farm::next(f, n.t) {
        let Some(at) = place(n, h.unit).map(|p| p.map(|v| v as f32)) else { continue };
        // the line runs clockwise from the north
        let mut arc = |inner: f32, share: f32, alpha: f32| {
            out.push(Drawn {
                shape: Shape::Disc { at, radius: RING, inner, turn: share * PI, angle: share * PI },
                colour: colour(h.kills, alpha),
                glows: false,
                lit: 0.,
            })
        };
        match h.share {
            None => arc(0.95, 1., 0.5),
            Some(s) if s >= 1. => {
                arc(0., 1., 0.22);
                arc(INNER, 1., 0.95);
            }
            Some(s) => {
                arc(INNER, 1., 0.28);
                if s > 0.01 {
                    arc(INNER, s as f32, 0.95);
                }
            }
        }
    }
}

pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    bars(n, p);
    let Some(f) = n.made().map(|h| &h.farm) else { return Ok(()) };
    if n.on.on(NEXT) {
        for (i, h) in farm::next(f, n.t).iter().enumerate() {
            if i == 0 && h.kills {
                begin(n, p, h.unit, farm::enough(f, h.unit, n.t));
            }
            // below the ring
            let Some([x, y]) = place(n, h.unit).and_then(|at| (p.pixel)([at[0], at[1] - RING as f64 * 1.15], 0.)) else { continue };
            let c = if h.kills { GOLD } else { WHITE };
            match (h.now, h.kills) {
                (true, true) => p.of(h.unit).say(Rank::LastHit, "Last hit", [x, y + 8. * p.k], 13., c),
                (true, false) => p.of(h.unit).say(Rank::LastHit, "Hit once", [x, y + 8. * p.k], 13., c),
                _ if i > 0 => p.of(h.unit).say(Rank::LastHit, (i + 1).to_string(), [x, y + 7. * p.k], 12., c),
                _ => {}
            }
        }
    }
    if n.on.on(MISSED) {
        for g in farm::missed(f, n.t, SAID_MS) {
            let Some([x, y]) = (p.pixel)(g.at.map(f64::from), 0.) else { continue };
            let left = 1. - (n.t - g.t as f64) / SAID_MS as f64;
            let c = if g.late.is_some() { GOLD } else { RED };
            let alpha = (left * 3.).clamp(0., 1.);
            p.ctx.set_global_alpha(alpha * Rank::Past.left(p.desk.busy));
            ring(p.ctx, [x, y], 4. * p.k, c, 2. * p.k)?;
            p.ctx.set_global_alpha(1.);
            p.of(g.unit).say_faint(Rank::Past, farm::why(g), [x, y - 14. * p.k], 13., c, alpha);
        }
    }
    // (the file speaks of one lane: whoever got nothing in it was in another)
    if n.on.on(COUNT) && farm::in_lane(f, n.t) && f.gone.iter().any(|g| g.mark == Mark::Good) {
        let [got, missed, late] = farm::tally(f, n.t);
        let s = format!("In lane: {got} last hits, {missed} missed, {late} late");
        if let Some([x, y, ..]) = p.desk.corner([width(p.ctx, &s, 13.) + 4., 18.]) {
            p.ctx.set_text_align("left");
            p.ctx.set_text_baseline("middle");
            words(p.ctx, &s, x + 2., y + 9., 13., WHITE)?;
        }
    }
    Ok(())
}

/// The health at which to begin the attack, where others hit the minion before it lands: a golden line apart from the white one.
fn begin(n: &Now, p: &Paper, unit: Who, enough: Option<i32>) {
    let Some((enough, [x, y, w, h])) = enough.zip((p.bar)(unit)) else { return };
    let full = n.replay.units(n.t).find(|u| u.unit.id == unit).and_then(|u| u.hp_max).filter(|f| *f > enough);
    let one = n.me.and_then(|me| n.replay.takes(me, n.t)).map_or(0, |t| t.from(unit));
    if let Some(at) = full.map(|f| w / f as f64).filter(|k| (enough - one) as f64 * k >= 2. * p.k).map(|k| k * enough as f64) {
        p.ctx.set_fill_style_str(GOLD);
        p.ctx.fill_rect((x + at).round() - 0.5, y - 1.5, (1.5 * p.k).max(1.), h + 3.);
    }
}

/// What one attack takes, on the minions' own bars.
fn bars(n: &Now, p: &Paper) {
    let Some(me) = n.me.filter(|_| n.on.on(BARS)) else { return };
    let Some(here) = n.replay.champions(n.t).into_iter().find(|c| c.player == me && !c.dead).map(|c| c.at) else { return };
    let mine = if me < 5 { Team::Blue } else { Team::Red };
    let mut takes: Option<Takes> = None;
    for u in n.replay.units(n.t) {
        let (Some(hp), Some(full)) = (u.hp, u.hp_max) else { continue };
        let near = || (u.at[0] - here[0]).hypot(u.at[1] - here[1]) < NEAR;
        // (only what their team sees)
        if !is_lane_minion(u.unit.kind) || u.unit.team == mine || hp <= 0 || full <= 0 || !u.seen[(mine == Team::Red) as usize] || !near() {
            continue;
        }
        let Some([x, y, w, h]) = (p.bar)(u.unit.id) else { continue };
        let Some(t) = takes.or_else(|| n.replay.takes(me, n.t)) else { return };
        takes = Some(t);
        let one = t.from(u.unit.id);
        let at = |hp: i32| (w * hp as f64 / full as f64).min(w);
        if farm::ripe(n.made().map(|h| &h.farm), u.unit.id, hp, one, n.t) {
            p.ctx.set_fill_style_str(GOLD);
            p.ctx.fill_rect(x, y, at(hp).max(1.), h);
        }
        if one < full {
            p.ctx.set_fill_style_str("#ffffff");
            p.ctx.fill_rect((x + at(one)).round() - 0.5, y - 1.5, (1.5 * p.k).max(1.), h + 3.);
        }
    }
}
