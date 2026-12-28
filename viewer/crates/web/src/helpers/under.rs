//! What to do now, under one's own champion and under each in the bottom lane. What is said is in `ovr_player::plan` and `laners`, where in `under`.
//! It has a fixed place and is there by the moment alone: it is drawn first, health bars lie over it, and all other words make room for it.
use super::desk::width;
use super::Helper;
use crate::over::words;
use ovr_player::format::Mark;
use ovr_player::laners::Came;
use ovr_player::room::Room;
use wasm_bindgen::JsValue;
use web_sys::CanvasRenderingContext2d as Ctx;

pub const PLAN: &str = "plan";
pub const LANERS: &str = "laners";
#[rustfmt::skip]
pub const LIST: &[Helper] = &[
    Helper { id: PLAN, group: "Coach", name: "What to do now, at your champion", tip: "The headline of What to do now under your champion. Why, and what comes next, is in the side panel. In a big fight, or while a spell comes at you, it is not there", on: false },
    Helper { id: LANERS, group: "Coach", name: "What the bottom lane wants to do", tip: "Under each of the four in the bottom lane: what they want to do now, and for three seconds how the thing before went: green well, red badly, gold unsure. An enemy has it only while your team sees them and nobody hidden is near them. In a big fight it is not there", on: false },
];
/// What stands under one champion.
#[derive(Clone, Debug)]
pub struct Label {
    pub player: u8,
    /// Whose name stands before it; empty: one's own champion.
    pub name: String,
    pub ours: bool,
    pub says: String,
    pub came: Option<Came>,
}
/// What to do, its size and colour; how it went, and its colour.
type Lines = (String, f64, &'static str, Option<(String, &'static str)>);
const OWN: &str = "#ece9e1";
const OURS: &str = "#8fc4ff";
const THEIRS: &str = "#ff9d96";
/// Below the middle of the champion.
const BELOW: f64 = 62.;

/// `at`: where a champion is in the picture. What is written on may have no other words.
pub fn draw(c: &Ctx, k: f64, page: [f64; 2], panels: &[Room], labels: &[Label], at: impl Fn(u8) -> Option<[f64; 2]>) -> Result<Vec<Room>, JsValue> {
    if labels.is_empty() {
        return Ok(vec![]);
    }
    let small = 12. * k;
    let lines: Vec<Lines> = labels
        .iter()
        .map(|l| {
            let came = l.came.as_ref().map(|c| match c.mark {
                Mark::Good => (format!("Good: {}", c.says), "#33c98a"),
                Mark::Bad => (format!("Mistake: {}", c.says), "#f05963"),
                _ => (format!("Unsure: {}", c.says), "#ffd166"),
            });
            if l.name.is_empty() {
                (l.says.clone(), 15. * k, OWN, came)
            } else {
                (format!("{}: {}", l.name, l.says), 13. * k, if l.ours { OURS } else { THEIRS }, came)
            }
        })
        .collect();
    // (from the upper edge of the first line)
    let second = |size: f64| size + 4. * k;
    let wishes: Vec<Option<Room>> = labels
        .iter()
        .zip(&lines)
        .map(|(l, (says, size, _, came))| {
            let [x, y] = at(l.player)?;
            let wide = came.iter().map(|x| width(c, &x.0, small)).fold(width(c, says, *size), f64::max) / 2. + 2.;
            let top = y + BELOW * k - size / 2.;
            Some([x - wide, top, x + wide, top + if came.is_some() { second(*size) + small } else { *size }])
        })
        .collect();
    let rooms = ovr_player::under::places(&wishes, page, panels, BELOW * k);
    c.set_text_align("center");
    c.set_text_baseline("middle");
    for (r, (says, size, colour, came)) in rooms.iter().zip(&lines) {
        let Some(r) = r else { continue };
        let x = (r[0] + r[2]) / 2.;
        words(c, says, x, r[1] + size / 2., *size, colour)?;
        if let Some((says, colour)) = came {
            words(c, says, x, r[1] + second(*size) + small / 2., small, colour)?;
        }
    }
    Ok(rooms.into_iter().flatten().collect())
}
