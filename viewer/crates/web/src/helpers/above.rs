//! The spells over the health bars. What is known of them is in `ovr_player::above`, `over` draws them as a part of the bar.
use super::{Helper, Switches};
use crate::over::Chip;
use crate::paint::Painter;
use ovr_player::format::{Meta, Ms};
use ovr_player::Replay;

const ABOVE: &str = "above";
pub const LIST: &[Helper] = &[Helper {
    id: ABOVE,
    group: "Cooldowns",
    name: "Cooldowns over health bars",
    tip: "Everybody's spells over their health bar: grey with the seconds left, or ready. In a fight only the ultimate and the summoner spells. For the other team only what your team saw them use. The one you follow has them in the panel below",
    on: false,
}];

/// With whose knowledge, and who is in a fight at `t`; None: it is off.
pub fn fights(r: &Replay, on: &Switches, me: Option<u8>, t: Ms) -> Option<(u8, [bool; 10])> {
    let me = me.filter(|_| on.on(ABOVE))?;
    Some((me, r.in_fights(me, t)))
}
pub fn chips(r: &Replay, m: &Meta, painter: &Painter, (me, fights): (u8, [bool; 10]), h: u8, t: Ms) -> Vec<Chip> {
    let file = |slot: u8| m.players.get(usize::from(h))?.spells.get(usize::from(slot)).filter(|f| !m.icons.is_empty() && !f.is_empty());
    let chip = |a: ovr_player::above::Above| Chip {
        picture: file(a.slot).and_then(|f| painter.pictures.get(&format!("{}/{}/img/spell/{f}", painter.icons, m.icons))),
        letter: ["Q", "W", "E", "R", "D", "F"][usize::from(a.slot).min(5)],
        says: r.cooldown(a.left, false),
        part: a.part,
    };
    r.above(me, h, t, fights.get(usize::from(h)).is_some_and(|f| *f)).into_iter().map(chip).collect()
}
