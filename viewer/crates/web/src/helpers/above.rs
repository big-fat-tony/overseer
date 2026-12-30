//! The spells over the health bars. What is known of them is in `ovr_player::above`, `over` draws them as a part of the bar.
use super::{Helper, Switches};
use crate::over::Chip;
use crate::paint::Painter;
use ovr_player::format::{Meta, Ms};
use ovr_player::Replay;

const FOES: &str = "above-foes";
pub const OWN: &str = "above-own";
const GROUP: &str = "Cooldowns";
pub const LIST: &[Helper] = &[
    Helper {
        id: FOES,
        group: GROUP,
        name: "Enemies' cooldowns over their bars",
        tip: "An enemy's spells over their health bar, with the seconds left. Only what your team saw them use: a dim one was not seen yet, or nothing is known of it. In a fight only the ultimate and the summoner spells. ~: about",
        on: true,
    },
    Helper {
        id: OWN,
        group: GROUP,
        name: "Your team's cooldowns over their bars",
        tip: "The same for your teammates. The one you follow has them in the panel below",
        on: false,
    },
];

/// With whose knowledge, and who is in a fight at `t`; None: it is off.
pub fn fights(r: &Replay, on: &Switches, me: Option<u8>, t: Ms) -> Option<(u8, [bool; 10])> {
    let me = me.filter(|_| on.on(FOES) || on.on(OWN))?;
    Some((me, r.in_fights(me, t)))
}
/// Is it on for `h`?
pub fn shown(on: &Switches, me: u8, h: u8) -> bool {
    on.on(if (h < 5) == (me < 5) { OWN } else { FOES })
}
/// `open`: the one whose tooltip is.
pub fn chips(r: &Replay, m: &Meta, painter: &Painter, open: Option<(u8, u8)>, (me, fights): (u8, [bool; 10]), h: u8, t: Ms) -> Vec<Chip> {
    let file = |slot: u8| m.players.get(usize::from(h))?.spells.get(usize::from(slot)).filter(|f| !m.icons.is_empty() && !f.is_empty());
    let chip = |a: ovr_player::above::Above| Chip {
        of: (h, a.slot),
        open: open == Some((h, a.slot)),
        picture: file(a.slot).and_then(|f| painter.pictures.get(&format!("{}/{}/img/spell/{f}", painter.icons, m.icons))),
        letter: ["Q", "W", "E", "R", "D", "F"][usize::from(a.slot).min(5)],
        says: if a.known { r.cooldown_words(a.left, false, a.sure) } else { String::new() },
        dim: !a.known,
        part: a.part,
    };
    r.above(me, h, t, fights.get(usize::from(h)).is_some_and(|f| *f)).into_iter().map(chip).collect()
}
