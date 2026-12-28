//! What an ultimate did, and in a corner what the helpers that are on have nothing to say about for this player. What they say is in `ovr_player::told`.
use super::desk::width;
use super::{Helper, Now, Paper};
use crate::over::words;
use ovr_player::calm::Rank;
use ovr_player::format::Mark;
use wasm_bindgen::JsValue;

const ULTIMATE: &str = "ultimate";
pub const LIST: &[Helper] = &[Helper {
    id: ULTIMATE,
    group: "Fights",
    name: "What the ultimate did",
    tip: "For Ashe and Miss Fortune, for 4 seconds: whom the arrow hit, or how many waves hit somebody",
    on: false,
}];

/// The ground of spells is not drawn if the numbers at hand are those of another patch.
fn other_patch(n: &Now) -> Option<String> {
    let patch = &n.replay.meta()?.patch;
    let t = n.timings;
    (!t.patch.is_empty() && !t.are_of(patch))
        .then(|| format!("No spell areas: this game is of patch {patch}, the numbers here are of {}", ovr_scene::short(&t.patch)))
}

pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    let Some(me) = n.me else { return Ok(()) };
    if n.on.on(ULTIMATE) {
        if let Some(u) = n.replay.ultimate(me, n.ms()) {
            if let Some([x, y]) = n.replay.whereabouts(me.into(), n.t).and_then(|at| (p.pixel)(at, 0.)) {
                let colour = match u.mark {
                    Mark::Good => "#33c98a",
                    Mark::Bad => "#f05963",
                    _ => "#ece9e1",
                };
                p.say(Rank::Fight, u.words.as_str(), [x, y + 80. * p.k], 15., colour);
            }
        }
    }
    let r = n.replay;
    // (nothing while the file is still on its way)
    if r.loaded() < r.end() {
        return Ok(());
    }
    for says in [other_patch(n), r.nothing_for(me, |id| n.on.on(id))].into_iter().flatten() {
        corner(p, &says)?;
    }
    Ok(())
}
/// A line in the corner, if there is room.
pub fn corner(p: &Paper, says: &str) -> Result<(), JsValue> {
    let (c, k) = (p.ctx, (p.desk.page[1] / 1080.).clamp(0.9, 1.5));
    if let Some(room) = p.desk.corner([width(c, says, 12. * k) + 14., 20. * k]) {
        c.save();
        c.set_fill_style_str("rgba(10,13,17,0.82)");
        c.fill_rect(room[0], room[1], room[2] - room[0], room[3] - room[1]);
        c.set_text_align("left");
        c.set_text_baseline("middle");
        words(c, says, room[0] + 7., room[1] + 10. * k + 0.5, 12. * k, "#9aa4b0")?;
        c.restore();
    }
    Ok(())
}
