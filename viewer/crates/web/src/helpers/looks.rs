//! The switch of the effects; `sparks` shows them.
use super::Helper;

pub const LIST: &[Helper] = &[Helper {
    id: "effects",
    group: "Picture",
    name: "Spell effects",
    tip: "Shots, hits and casts look as in the game, where the pack has their look. Off: plain streaks",
    on: true,
}, Helper {
    id: super::OWN_GREEN,
    group: "Picture",
    name: "Your own bar in green",
    tip: "The champion you follow: their bar, their mark on the small map and their name in the lists. Off: yellow",
    on: false,
}];
