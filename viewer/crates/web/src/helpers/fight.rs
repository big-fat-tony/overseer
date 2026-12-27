//! Who wins the fight if it began now, and why: a card of one size above the player panel (`Place::Low`), so it never moves. What it says is in `ovr_player::fight`.
use super::desk::width;
use super::{Helper, Now, Paper};
use crate::paint::{player_team, team_colour};
use ovr_player::calm::Place;
use ovr_player::fight::{balance, damage, notes, reason, times, title, tool};
use ovr_player::format::{Does, Fight, Fighter, Ms, Says, Tool};
use ovr_player::room::Room;
use wasm_bindgen::JsValue;
use web_sys::CanvasRenderingContext2d as Ctx;

const CARD: &str = "fight";
pub const LIST: &[Helper] = &[Helper {
    id: CARD,
    group: "Fights",
    name: "Who wins the fight",
    tip: "If you went in now: who kills first, and why. Each player's health, the damage they do until somebody is dead, and what they have ready. Only what your team knows",
    on: false,
}];

const LIGHT: &str = "#ece9e1";
const MUTED: &str = "#9aa4b0";
const GOLD: &str = "#c8aa6e";
const YOU: &str = "#3ddc97";
const DARK: &str = "rgba(10,13,17,0.82)";
/// Always this size, whatever it says.
const SIZE: [f64; 2] = [250., 208.];
/// Of a line, and around all.
const ROW: f64 = 15.;
const PAD: f64 = 7.;
/// Players and notes under the heads of the columns.
const LINES: usize = 8;
/// From the left: health, damage, what is ready.
const COLUMNS: [f64; 3] = [87., 129., 137.];

/// It says something about this moment, or that there is nobody to fight.
pub fn speaks(n: &Now) -> bool {
    n.on.on(CARD) && n.replay.fight(n.me, n.ms()).is_ok()
}

/// Words behind what is there already.
fn put(c: &Ctx, s: &str, x: f64, y: f64, size: f64, colour: &str) -> Result<(), JsValue> {
    width(c, s, size);
    c.set_fill_style_str(colour);
    c.fill_text(s, x, y)
}
fn fill(c: &Ctx, colour: &str, [x, y, w, h]: [f64; 4]) {
    c.set_fill_style_str(colour);
    c.fill_rect(x, y, w, h);
}
/// As much of it as fits.
fn cut(c: &Ctx, s: &str, size: f64, room: f64) -> String {
    let mut s = s.to_string();
    if width(c, &s, size) <= room {
        return s;
    }
    while !s.is_empty() && width(c, &format!("{s}…"), size) > room {
        s.pop();
    }
    format!("{}…", s.trim_end())
}

pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    if !n.on.on(CARD) {
        return Ok(());
    }
    let (c, k) = (p.ctx, (p.desk.page[1] / 1080.).clamp(1., 1.5));
    c.save();
    // health bars that pass are drawn already and stay whole: the card lies behind them. So its plate comes last
    c.set_global_composite_operation("destination-over")?;
    c.set_text_align("left");
    c.set_text_baseline("middle");
    let done = match n.replay.fight(n.me, n.ms()) {
        Ok(Some(f)) => card(n, p, f, k),
        Ok(None) => Ok(()),
        Err(why) => {
            // (one line: a bar that passes would make it unreadable, and it hides little of the bar)
            c.set_global_composite_operation("source-over")?;
            short(p, &why, k)
        }
    };
    c.restore();
    done
}

fn plate(p: &Paper, [left, top, right, bottom]: Room) {
    fill(p.ctx, DARK, [left, top, right - left, bottom - top]);
}

fn short(p: &Paper, why: &str, k: f64) -> Result<(), JsValue> {
    let size = 11. * k;
    let says = cut(p.ctx, &format!("Fight: {}{}", why[..1].to_lowercase(), &why[1..]), size, (SIZE[0] - 2. * PAD) * k);
    let Some(room) = p.desk.stand(Place::Low, [width(p.ctx, &says, size) + 2. * PAD * k, 22. * k]) else { return Ok(()) };
    plate(p, room);
    put(p.ctx, &says, room[0] + PAD * k, room[1] + 11. * k, size, MUTED)
}

/// What somebody has ready, as far as it fits. Summoner spells take long to come back: only those that are up.
fn ready(c: &Ctx, who: &Fighter, t: Ms, [x, y, right]: [f64; 3], k: f64) -> Result<(), JsValue> {
    let mut at = x;
    for r in &who.ready {
        let (says, up) = tool(r, t);
        if !up && !matches!(r.0, Tool::Q | Tool::W | Tool::E | Tool::R) {
            continue;
        }
        let wide = width(c, &says, 11. * k);
        if at + wide > right + 1. {
            break;
        }
        put(c, &says, at, y, 11. * k, if up { LIGHT } else { MUTED })?;
        at += wide + 5. * k;
    }
    Ok(())
}

fn card(n: &Now, p: &Paper, f: &Fight, k: f64) -> Result<(), JsValue> {
    let (c, t) = (p.ctx, n.ms());
    let Some(room) = p.desk.stand(Place::Low, SIZE.map(|s| s * k)) else { return Ok(()) };
    let name = |p: u8| n.replay.meta().and_then(|m| m.players.get(usize::from(p))).map_or(String::new(), |p| p.name.clone());
    let (row, x, inner) = (ROW * k, room[0] + PAD * k, (SIZE[0] - 2. * PAD) * k);

    let mut y = room[1] + 14. * k;
    put(c, title(f.says), x, y, 14. * k, LIGHT)?;
    y += 16. * k;
    put(c, &cut(c, &times(f), 11. * k, inner), x, y, 11. * k, LIGHT)?;
    y += 12. * k;
    // from the middle to the side that wins
    let (middle, by) = (x + inner / 2., balance(f));
    fill(c, LIGHT, [middle - 0.5, y - 4. * k, 1., 8. * k]);
    fill(c, if f.says == Says::Even { MUTED } else { GOLD }, [middle + by.min(0.) * inner / 2., y - 2. * k, by.abs() * inner / 2., 4. * k]);
    fill(c, "#2a323d", [x, y - 2. * k, inner, 4. * k]);
    y += 13. * k;
    put(c, &cut(c, &reason(f, t), 12. * k, inner), x, y, 12. * k, LIGHT)?;
    y += row;
    let [health, hurts, up] = COLUMNS.map(|at| x + at * k);
    c.set_text_align("right");
    put(c, "Health", health, y, 10. * k, MUTED)?;
    put(c, "Dmg", hurts, y, 10. * k, MUTED)?;
    c.set_text_align("left");
    put(c, "Ready", up, y, 10. * k, MUTED)?;
    let mut used = 0;
    for (i, who) in f.sides.iter().flatten().take(LINES).enumerate() {
        y += row;
        used += 1;
        // the own side, a line, the others
        if i == f.sides[0].len() {
            fill(c, "#354253", [x, y - row / 2., inner, 1.]);
        }
        put(c, &cut(c, &name(who.player), 11. * k, 58. * k), x, y, 11. * k, if n.me == Some(who.player) { YOU } else { team_colour(player_team(who.player)) })?;
        c.set_text_align("right");
        put(c, &who.hp.to_string(), health, y, 11. * k, LIGHT)?;
        put(c, &damage(who), hurts, y, 11. * k, if who.does == Does::Fights { LIGHT } else { MUTED })?;
        c.set_text_align("left");
        ready(c, who, t, [up, y, x + inner], k)?;
    }
    for s in notes(f, &name).iter().take(LINES - used) {
        y += row;
        put(c, &cut(c, s, 11. * k, inner), x, y, 11. * k, MUTED)?;
    }
    fill(c, GOLD, [room[0], room[1], 3., room[3] - room[1]]);
    plate(p, room);
    Ok(())
}
