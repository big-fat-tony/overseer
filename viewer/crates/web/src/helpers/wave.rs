//! What the minions of the player's lane do, in a few words over the small map. What it says is in `ovr_player::wave`.
use super::{Helper, Now, Paper};
use crate::over::line;
use ovr_player::calm::Place;
use ovr_player::format::{Ms, Tone};
use ovr_player::wave::{Memo, Wave};
use std::cell::RefCell;
use wasm_bindgen::JsValue;

const WAVE: &str = "wave";
pub const LIST: &[Helper] = &[Helper {
    id: WAVE,
    group: "Last hits and waves",
    name: "What the wave does",
    tip: "Over the small map, for the lane you stand in, until its first turret falls or 14:00: whether the minions push, crash, come to you or stay, and what to do. The arrow is the way they go next. Only from minions your team sees. A freeze says you can hold it there, not that it stays by itself",
    on: false,
}];

const LIGHT: &str = "#ece9e1";
const PLATE: &str = "rgba(10,13,17,0.82)";
const FONT: &str = "Barlow, 'Segoe UI', system-ui, sans-serif";

/// Game, how much of it is loaded, player, second.
type Of = (String, Ms, u8, Ms);
thread_local! {
    /// It changes once a second only.
    static SAID: RefCell<Option<(Of, Option<Wave>)>> = const { RefCell::new(None) };
    static MEMO: RefCell<Memo> = RefCell::default();
}
fn said(n: &Now, me: u8) -> Option<Wave> {
    let of: Of = (n.replay.meta()?.game.clone(), n.replay.loaded(), me, n.ms() / 1000);
    SAID.with_borrow_mut(|s| {
        if s.as_ref().is_none_or(|x| x.0 != of) {
            *s = Some((of, MEMO.with_borrow_mut(|m| n.replay.wave_again(m, me, n.t))));
        }
        s.as_ref().and_then(|x| x.1)
    })
}
/// How good it is for the followed player. Blue is only for the blue side.
fn colour(t: Tone) -> &'static str {
    match t {
        Tone::Go | Tone::Ours => "#33c98a",
        Tone::Theirs | Tone::Danger => "#ff6b6f",
        _ => "#e0b84c",
    }
}

pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    let Some(w) = n.me.filter(|_| n.on.on(WAVE)).and_then(|me| said(n, me)) else { return Ok(()) };
    let c = p.ctx;
    let k = (p.desk.page[1] / 1080.).clamp(1., 1.4);
    let (head, body, row, pad) = (format!("700 {}px {FONT}", 16. * k), format!("600 {}px {FONT}", 13. * k), 17. * k, 8. * k);
    let wide = |s: &str| c.measure_text(s).map_or(0., |m| m.width());
    // about as wide as the small map
    let most = 200. * k;
    c.save();
    c.set_font(&body);
    let mut rows = vec![String::new()];
    for word in w.line.say.split(' ') {
        let last = rows.last_mut().expect("begins with one");
        let longer = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
        if wide(&longer) <= most || last.is_empty() {
            *last = longer;
        } else {
            rows.push(word.into());
        }
    }
    let arrow = if w.way.is_some() { 24. * k } else { 0. };
    let across = rows.iter().map(|r| wide(r)).fold(0., f64::max);
    c.set_font(&head);
    let width = across.max(arrow + wide(w.line.name)) + 2. * pad;
    let height = 22. * k + row * rows.len() as f64 + 1.5 * pad;
    let Some([left, top, ..]) = p.desk.stand(Place::Map, [width, height]) else {
        c.restore();
        return Ok(());
    };
    c.set_fill_style_str(PLATE);
    c.fill_rect(left, top, width, height);
    c.set_text_align("left");
    c.set_text_baseline("middle");
    let (tone, y) = (colour(w.line.tone), top + pad + 9. * k);
    c.set_fill_style_str(tone);
    c.fill_text(w.line.name, left + pad + arrow, y)?;
    if let Some([x, z]) = w.way {
        // (north is up in the picture)
        let (d, m, r) = ([x, -z], [left + pad + 9. * k, y], 8. * k);
        let at = |along: f64, side: f64| [m[0] + d[0] * along - d[1] * side, m[1] + d[1] * along + d[0] * side];
        line(c, at(-r, 0.), at(r, 0.), tone, 2.5 * k);
        line(c, at(r, 0.), at(r * 0.2, r * 0.7), tone, 2.5 * k);
        line(c, at(r, 0.), at(r * 0.2, -r * 0.7), tone, 2.5 * k);
    }
    c.set_font(&body);
    c.set_fill_style_str(LIGHT);
    for (i, r) in rows.iter().enumerate() {
        c.fill_text(r, left + pad, top + pad + 22. * k + row * (i as f64 + 0.5))?;
    }
    c.restore();
    Ok(())
}
