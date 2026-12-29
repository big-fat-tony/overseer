//! Who wins the fight if it began now, and why: a card above the player panel (`Place::Low`). Its bottom edge never moves; it is as high as
//! there are players and notes. What it says is in `ovr_player::fight`.
use super::desk::{font, width};
use super::{Helper, Now, Paper};
use crate::paint::{player_team, team_colour};
use ovr_player::calm::Place;
use ovr_player::fight::{balance, damage, lines, notes, reason, settled, times, title, tool};
use ovr_player::format::{Does, Fight, Fighter, Meta, Ms, Says, Tool, APART};
use ovr_player::names::names;
use ovr_player::room::Room;
use ovr_player::Colours;
use wasm_bindgen::JsValue;
use web_sys::CanvasRenderingContext2d as Ctx;

const CARD: &str = "fight";
pub const LIST: &[Helper] = &[Helper {
    id: CARD,
    group: "Fights",
    name: "If you go in, who'd win",
    tip: "If you went in now: who kills first, and why. Each player's health, the damage they do until somebody is dead, and what they have ready. Only what your team knows. A click on it, or B: what the times are made of",
    on: false,
}];

const LIGHT: &str = "#ece9e1";
const MUTED: &str = "#9aa4b0";
const GOLD: &str = "#c8aa6e";
const DARK: &str = "rgba(10,13,17,0.82)";
const WIDTH: f64 = 250.;
/// From the reason to the heads of the columns.
const ROW: f64 = 15.;
/// Down to the heads of the columns, and below the last line.
const HEAD: f64 = 82.;
const FOOT: f64 = 12.;
/// Around all.
const PAD: f64 = 7.;
/// From the left: health, damage, what is ready.
const COLUMNS: [f64; 3] = [87., 129., 137.];

/// It says something about this moment, or that there is nobody to fight.
pub fn speaks(n: &Now) -> bool {
    n.on.on(CARD) && n.replay.fight(n.me, n.ms()).is_ok()
}

fn put(c: &Ctx, s: &str, x: f64, y: f64, size: f64, colour: &str) -> Result<(), JsValue> {
    if crate::over::is_aside() {
        return Ok(());
    }
    font(c, size);
    c.set_fill_style_str(colour);
    c.fill_text(s, x, y)
}
fn fill(c: &Ctx, colour: &str, [x, y, w, h]: [f64; 4]) {
    if crate::over::is_aside() {
        return;
    }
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

/// A line with the names in the colour of their team.
fn put_named(c: &Ctx, s: &str, (m, colours): (Option<&Meta>, Colours), [x, y]: [f64; 2], size: f64, colour: &'static str) -> Result<(), JsValue> {
    let all = m.map_or(vec![(s, None)], |m| names(s, m));
    let mut at = x;
    for (piece, team) in all {
        put(c, piece, at, y, size, team.map_or(colour, |t| team_colour(colours, t)))?;
        at += width(c, piece, size);
    }
    Ok(())
}

pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    n.on.2.at.set(None);
    if !n.on.on(CARD) || n.on.2.opened {
        return Ok(());
    }
    let (c, k) = (p.ctx, (p.desk.page[1] / 1080.).clamp(1., 1.5));
    c.save();
    c.set_text_align("left");
    c.set_text_baseline("middle");
    let done = match n.replay.fight_card(n.me, n.ms()) {
        Ok(Some(f)) if f.why == APART => {
            c.set_global_composite_operation("source-over")?;
            short(p, APART, k)
        }
        Ok(Some(f)) => card(n, p, &f, k),
        Ok(None) => Ok(()),
        // (of somebody who is followed `told` says it, in one line with the others)
        Err(why) if n.me.is_none() => short(p, &why, k),
        Err(_) => Ok(()),
    };
    c.restore();
    done
}

/// Over the health bars that pass, which are drawn already: on the words they would make them unreadable.
fn plate(p: &Paper, [left, top, right, bottom]: Room) {
    fill(p.ctx, DARK, [left, top, right - left, bottom - top]);
}

fn short(p: &Paper, why: &str, k: f64) -> Result<(), JsValue> {
    let size = 11. * k;
    let says = cut(p.ctx, &format!("Fight: {}{}", why[..1].to_lowercase(), &why[1..]), size, (WIDTH - 2. * PAD) * k);
    let Some(room) = p.desk.stand(Place::Low, [width(p.ctx, &says, size) + 2. * PAD * k, 22. * k]) else { return Ok(()) };
    plate(p, room);
    put(p.ctx, &says, room[0] + PAD * k, room[1] + 11. * k, size, MUTED)
}

/// What somebody has ready, as far as it fits. Summoner spells take long to come back: only those that are up.
fn ready(c: &Ctx, who: &Fighter, t: Ms, [x, y, right]: [f64; 3], size: f64) -> Result<(), JsValue> {
    let mut at = x;
    for r in &who.ready {
        let (says, up) = tool(r, t);
        if !up && !matches!(r.0, Tool::Q | Tool::W | Tool::E | Tool::R) {
            continue;
        }
        let wide = width(c, &says, size);
        if at + wide > right + 1. {
            break;
        }
        put(c, &says, at, y, size, if up { LIGHT } else { MUTED })?;
        at += wide + 0.45 * size;
    }
    Ok(())
}

fn card(n: &Now, p: &Paper, f: &Fight, k: f64) -> Result<(), JsValue> {
    let (c, t) = (p.ctx, n.ms());
    let name = |p: u8| n.replay.meta().and_then(|m| m.players.get(usize::from(p))).map_or(String::new(), |p| p.name.clone());
    let inner = (WIDTH - 2. * PAD) * k;
    let players = f.sides[0].len() + f.sides[1].len();
    let mut say = notes(f, &name);
    // (in a small picture without the notes, and if that is too much still, in one line)
    let (row, notes, room) = loop {
        let (row, notes) = lines(players, say.clone());
        if let Some(r) = p.desk.stand(Place::Low, [WIDTH * k, (HEAD + FOOT) * k + row * k * (players + notes.len()) as f64]) {
            break (row, notes, r);
        }
        if say.pop().is_none() {
            return short(p, title(f).trim_start_matches("If you go in: "), k);
        }
    };
    let (row, size) = (row * k, 11_f64.min(row * 0.88) * k);
    let x = room[0] + PAD * k;
    plate(p, room);
    fill(c, GOLD, [room[0], room[1], 3., room[3] - room[1]]);
    if n.replay.has_parts(n.me) || n.replay.lacks_parts(n.me) {
        n.on.2.at.set(Some(room));
        c.set_text_align("right");
        put(c, "Details (B)", x + inner, room[1] + 14. * k, 10. * k, MUTED)?;
        c.set_text_align("left");
    }

    let mut y = room[1] + 14. * k;
    put(c, title(f), x, y, 14. * k, LIGHT)?;
    y += 16. * k;
    for s in times(f, n.me, &name) {
        // (a long name makes it smaller: the time must not be cut off)
        let size = 11. * k;
        let fits = (inner / width(c, &s, size).max(1.)).min(1.);
        put_named(c, &s, (n.replay.meta(), n.colours), [x, y], size * fits, LIGHT)?;
        y += 14. * k;
    }
    y -= 2. * k;
    // from the middle to the side that wins
    let (middle, by) = (x + inner / 2., balance(f));
    fill(c, "#2a323d", [x, y - 2. * k, inner, 4. * k]);
    if settled(f) {
        fill(c, if f.says == Says::Even { MUTED } else { GOLD }, [middle + by.min(0.) * inner / 2., y - 2. * k, by.abs() * inner / 2., 4. * k]);
        fill(c, LIGHT, [middle - 0.5, y - 4. * k, 1., 8. * k]);
    }
    y += 13. * k;
    put(c, &cut(c, &reason(f, t), 12. * k, inner), x, y, 12. * k, LIGHT)?;
    y += ROW * k;
    let [health, hurts, up] = COLUMNS.map(|at| x + at * k);
    c.set_text_align("right");
    put(c, "Health", health, y, 10. * k, MUTED)?;
    put(c, "Dmg", hurts, y, 10. * k, MUTED)?;
    c.set_text_align("left");
    put(c, "Ready", up, y, 10. * k, MUTED)?;
    y += (ROW * k - row) / 2.;
    for (i, who) in f.sides.iter().flatten().enumerate() {
        y += row;
        // the own side, a line, the others
        if i == f.sides[0].len() {
            fill(c, "#354253", [x, y - row / 2., inner, 1.]);
        }
        put(c, &cut(c, &name(who.player), size, 58. * k), x, y, size, if n.me == Some(who.player) { n.colours.own() } else { team_colour(n.colours, player_team(who.player)) })?;
        c.set_text_align("right");
        put(c, &who.hp.to_string(), health, y, size, LIGHT)?;
        put(c, &damage(f, who), hurts, y, size, if who.does == Does::Fights { LIGHT } else { MUTED })?;
        c.set_text_align("left");
        ready(c, who, t, [up, y, x + inner], size)?;
    }
    for s in &notes {
        y += row;
        put_named(c, &cut(c, s, size, inner), (n.replay.meta(), n.colours), [x, y], size, MUTED)?;
    }
    Ok(())
}
