//! Everything else: where their jungler was seen last, camps, key spells, go in or back off, hooks. What they say is in `ovr_player::more`.
use super::{Helper, Now, Paper};
use crate::over::{line, ring, words};
use ovr_player::format::*;
use ovr_player::words::clock_left;
use ovr_player::Camera;
use ovr_scene::stage::{Drawn, Shape};
use wasm_bindgen::JsValue;
use web_sys::CanvasRenderingContext2d as Ctx;

pub const LIST: &[Helper] = &[
    Helper { id: "hook", group: "Fights", name: "Hook line", tip: "From an enemy whose hook is ready and reaches you. Red: it would hit you. Green dashes: a minion or a teammate is in the way", on: false },
    Helper { id: "keys", group: "Fights", name: "Key enemy spells", tip: "Under the enemies: their spells that stun or hold. Red: up. Grey: down, with the seconds left, if your team saw it used", on: false },
    Helper { id: "strip", group: "Fights", name: "Go in or back off", tip: "The lane phase as a strip: above when your side was clearly stronger, below when it was weaker. Green: you did it, red: the opposite, gold: neither", on: false },
    Helper { id: "jungler", group: "Map", name: "Their jungler", tip: "Where your team saw their jungler last. The ring is as far as they can have walked since; it goes after 10 seconds. A recall takes them out of it", on: false },
    Helper { id: "lost", group: "Map", name: "Enemies out of sight", tip: "On the small map: where the other enemies were seen last, and how many seconds ago", on: false },
    Helper { id: "camps", group: "Map", name: "Camps taken", tip: "How many jungle camps each jungler took. For theirs: at your team's last look at them", on: false },
];

const RED: [f32; 3] = [1., 0.35, 0.37];
const GREEN: [f32; 3] = [0.24, 0.86, 0.59];
const RED_WORDS: &str = "#ff6b6f";
const LIGHT: &str = "#ece9e1";
const MUTED: &str = "#9aa4b0";
const DARK: &str = "rgba(10,13,17,0.82)";
/// So long the ring says something: later it is most of the map.
const RING_MS: f64 = 10_000.;
/// So long a place on the small map is worth a mark: after it the enemy can be anywhere.
const MARK_MS: f64 = 60_000.;
const DASH: f64 = 60.;

fn lies(shape: Shape, c: [f32; 3], alpha: f32) -> Drawn {
    Drawn { shape, colour: [c[0], c[1], c[2], alpha], glows: false }
}
fn f(p: [f64; 2]) -> [f32; 2] {
    p.map(|v| v as f32)
}

pub fn shapes(n: &Now, out: &mut Vec<Drawn>) {
    let Some(me) = n.me else { return };
    if n.on.on("hook") {
        for h in n.replay.hooks(me, n.t) {
            if h.open {
                out.push(lies(Shape::Band { from: f(h.from), to: f(h.to), half: 7. }, RED, 0.8));
                continue;
            }
            let (d, all) = ([h.to[0] - h.from[0], h.to[1] - h.from[1]], (h.to[0] - h.from[0]).hypot(h.to[1] - h.from[1]));
            let at = |s: f64| f([h.from[0] + d[0] * s / all, h.from[1] + d[1] * s / all]);
            let mut s = 0.;
            while s < all {
                out.push(lies(Shape::Band { from: at(s), to: at((s + DASH).min(all)), half: 5. }, GREEN, 0.7));
                s += 1.7 * DASH;
            }
        }
    }
    if n.on.on("jungler") {
        if let Some(l) = n.replay.jungler(me, true).and_then(|j| n.replay.lost(j, n.ms())) {
            let r = l.reach(n.t) as f32;
            if l.ago(n.t) < RING_MS && r > 60. {
                let fades = 1. - 0.6 * (l.ago(n.t) / RING_MS) as f32;
                out.push(lies(Shape::Disc { at: f(l.at), radius: r, inner: 1. - 12. / r, turn: 0., angle: std::f32::consts::PI }, RED, 0.7 * fades));
            }
            if l.ago(n.t) < MARK_MS {
                out.push(lies(Shape::Disc { at: f(l.at), radius: 60., inner: 0.75, turn: 0., angle: std::f32::consts::PI }, RED, 0.8));
            }
        }
    }
}

fn name(n: &Now, p: u8) -> String {
    n.replay.meta().and_then(|m| m.players.get(p as usize)).map_or(String::new(), |p| p.name.clone())
}
fn plate(c: &Ctx, x: f64, y: f64, w: f64, h: f64, edge: Option<&str>) {
    c.set_fill_style_str(DARK);
    c.fill_rect(x, y, w, h);
    if let Some(e) = edge {
        c.set_stroke_style_str(e);
        c.set_line_width(1.5);
        c.stroke_rect(x, y, w, h);
    }
}

pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    let Some(me) = n.me else { return Ok(()) };
    let c = p.ctx;
    c.save();
    c.set_text_align("center");
    c.set_text_baseline("middle");
    if n.on.on("jungler") {
        if let Some(l) = n.replay.jungler(me, true).and_then(|j| n.replay.lost(j, n.ms())).filter(|l| l.ago(n.t) < MARK_MS) {
            if let Some([x, y]) = (p.pixel)(l.at, 0.) {
                words(c, &format!("{} {:.0} s ago", name(n, l.player), l.ago(n.t) / 1000.), x, y, 14. * p.k, RED_WORDS)?;
            }
        }
    }
    if n.on.on("keys") {
        keys(n, p, me)?;
    }
    // what stands still in the picture has the size of the page, not that of the camera
    let page = c.canvas().map_or([0., 0.], |e| [e.client_width() as f64, e.client_height() as f64]);
    let k = (page[1] / 1080.).clamp(0.9, 1.5);
    if n.on.on("strip") {
        strip(n, c, me, page, k)?;
    }
    if n.on.on("camps") {
        camps(n, c, me, k)?;
    }
    c.restore();
    Ok(())
}

fn keys(n: &Now, p: &Paper, me: u8) -> Result<(), JsValue> {
    let (c, k) = (p.ctx, p.k);
    for e in n.replay.champions(n.t).iter().filter(|e| ovr_player::more::foes(me).contains(&e.player) && !e.dead && e.seen_by_enemy) {
        let all = n.replay.keys(e.player, n.ms());
        let Some([x, y]) = (p.pixel)(e.at, 0.).filter(|_| !all.is_empty()) else { continue };
        let wide = |left: Ms| if left == 0 { 20. * k } else { 42. * k };
        let mut at = x - (all.iter().map(|s| wide(s.left) + 3. * k).sum::<f64>() - 3. * k) / 2.;
        for s in &all {
            let (w, h, top) = (wide(s.left), 19. * k, y + 26. * k);
            plate(c, at, top, w, h, Some(if s.left == 0 { RED_WORDS } else { "#59636f" }));
            let letter = ["Q", "W", "E", "R"][s.slot as usize & 3];
            let says = if s.left == 0 { letter.to_string() } else { format!("{letter} {}", s.left.div_ceil(1000)) };
            words(c, &says, at + w / 2., top + h / 2. + 0.5, 13. * k, if s.left == 0 { LIGHT } else { MUTED })?;
            at += w + 3. * k;
        }
    }
    Ok(())
}

fn colour(m: Mark) -> &'static str {
    match m {
        Mark::Good => "#33c98a",
        Mark::Bad => "#f05a63",
        _ => "#e0b84c",
    }
}
/// In the corner under the camps: the lane phase from left to right, and what is true now in words below it.
fn strip(n: &Now, c: &Ctx, me: u8, page: [f64; 2], k: f64) -> Result<(), JsValue> {
    let (all, (from, to)) = (n.replay.stretches(me), n.replay.lane());
    if all.is_empty() || n.ms() > to {
        return Ok(());
    }
    let (w, h, names) = ((page[0] * 0.24).min(380. * k), 24. * k, 60. * k);
    let (left, top) = (16. + names, corner(n) + 4. + 2. * ROW * k);
    plate(c, left - names - 6., top - 4., w + names + 12., h + 8., None);
    c.set_text_align("left");
    words(c, "Go in", left - names, top + h * 0.25, 11. * k, LIGHT)?;
    words(c, "Back off", left - names, top + h * 0.75, 11. * k, LIGHT)?;
    line(c, [left, top + h / 2.], [left + w, top + h / 2.], "#3a434e", 1.);
    let x = |t: Ms| left + w * (t.clamp(from, to) - from) as f64 / (to - from) as f64;
    let mut now = None;
    for s in &all {
        let on = s.t <= n.ms() && n.ms() < s.t1;
        c.set_fill_style_str(colour(s.mark));
        c.set_global_alpha(if on { 1. } else { 0.65 });
        c.fill_rect(x(s.t), if s.go { top } else { top + h / 2. + 1. }, (x(s.t1) - x(s.t)).max(4.), h / 2. - 1.);
        now = if on { Some(s) } else { now };
    }
    c.set_global_alpha(1.);
    line(c, [x(n.ms()), top - 3.], [x(n.ms()), top + h + 3.], LIGHT, 2.);
    if let Some(s) = now {
        let why: Vec<&str> = s.why.split(". ").collect();
        c.set_font(&format!("700 {}px Barlow, 'Segoe UI', system-ui, sans-serif", 13. * k));
        let wide = why.iter().filter_map(|w| c.measure_text(w).ok()).map(|m| m.width()).fold(60. * k, f64::max);
        plate(c, 10., top + h + 6., wide + 14., (30. + 17. * why.len() as f64) * k, None);
        words(c, if s.go { "Go in" } else { "Back off" }, 16., top + h + 18. * k, 17. * k, colour(s.mark))?;
        for (i, why) in why.iter().enumerate() {
            words(c, why, 16., top + h + (37. + 17. * i as f64) * k, 13. * k, LIGHT)?;
        }
    }
    Ok(())
}

/// Height of a line in the corner.
const ROW: f64 = 22.;
/// Where the corner begins: below the count of last hits, when that is on.
fn corner(n: &Now) -> f64 {
    if n.on.on(super::farm::COUNT) {
        32.
    } else {
        10.
    }
}
/// In the corner: both junglers' camps.
fn camps(n: &Now, c: &Ctx, me: u8, k: f64) -> Result<(), JsValue> {
    let all = n.replay.camp_counts(me, n.ms());
    c.set_text_align("left");
    for (i, x) in all.iter().enumerate() {
        let ago = n.ms().saturating_sub(x.known);
        let seen = if ago < 1000 {
            String::new()
        } else {
            if ago < 60_000 {
                format!(", {} s ago", ago / 1000)
            } else {
                format!(", {} ago", clock_left(ago as f64))
            }
        };
        let says = format!("{}: {} {}{seen}", name(n, x.player), x.n, if x.n == 1 { "camp" } else { "camps" });
        let y = corner(n) + ROW * k * (i as f64 + 0.5);
        c.set_font(&format!("700 {}px Barlow, 'Segoe UI', system-ui, sans-serif", 14. * k));
        let w = c.measure_text(&says)?.width();
        plate(c, 10., y - 10. * k, w + 14., 20. * k, None);
        words(c, &says, 17., y + 0.5, 14. * k, if (x.player < 5) == (me < 5) { "#7db8ff" } else { RED_WORDS })?;
    }
    Ok(())
}

/// Over the small map.
pub fn map(n: &Now, c: &Ctx, camera: &Camera) -> Result<(), JsValue> {
    let Some(me) = n.me else { return Ok(()) };
    let jungler = n.replay.jungler(me, true);
    c.save();
    c.set_text_align("center");
    c.set_text_baseline("middle");
    for l in n.replay.all_lost(me, n.ms()) {
        let ago = l.ago(n.t);
        let hunter = Some(l.player) == jungler;
        if !n.on.on(if hunter { "jungler" } else { "lost" }) || ago >= MARK_MS {
            continue;
        }
        let at = camera.to_screen(l.at);
        if hunter && ago < RING_MS {
            ring(c, at, l.reach(n.t) * camera.scale(), "rgba(255,107,111,0.8)", 1.5)?;
        }
        c.set_global_alpha(1. - 0.6 * ago / MARK_MS);
        ring(c, at, 4., RED_WORDS, if hunter { 2. } else { 1.2 })?;
        let short: String = name(n, l.player).chars().take(if hunter { 12 } else { 3 }).collect();
        // (the edge of the map would cut the words off)
        let room = c.canvas().map_or(0., |e| e.client_width() as f64);
        let half = 3.2 * (short.len() + 3) as f64;
        words(
            c,
            &format!("{short} {:.0}", ago / 1000.),
            at[0].clamp(half, (room - half).max(half)),
            if at[1] > 16. { at[1] - 10. } else { at[1] + 11. },
            10.5,
            LIGHT,
        )?;
    }
    c.restore();
    Ok(())
}
