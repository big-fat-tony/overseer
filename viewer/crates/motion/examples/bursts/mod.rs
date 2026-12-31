//! What lasts on somebody and bursts, as Zilean's bomb: whoever sees who wears it sees it go, and knows by that of the hit, wherever the one is who put it
//! there. Worked out from the recording alone and not asked of the picture. All other hits of somebody out of sight stay unknown.
use ovr_player::format::*;
use ovr_player::Replay;
use ovr_scene::Timings;

/// It is over at most so long before or after its hit (ms).
const SAME: Ms = 40;

/// As a control: no team knows of any of them. Then their looks have to differ.
pub fn control() -> bool {
    static CONTROL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CONTROL.get_or_init(|| std::env::var("BURSTS").is_ok())
}
/// Does `team` know of this hit of `by` by what burst on whom it hurt?
pub fn known(r: &Replay, timings: &Timings, team: Team, by: u8, d: &Dealt) -> bool {
    let (Some(spell), true) = (&d.spell, d.to < PLAYERS as Who && r.visible_to(Some(team), d.to, d.t.into())) else { return false };
    let of = r.meta().and_then(|m| timings.of(&m.players.get(usize::from(by))?.champion.to_lowercase()));
    // (it is called after the ability of its spell)
    let root = of.and_then(|x| x.spell(spell)).map(|s| s.root.to_lowercase()).filter(|x| !x.is_empty()).unwrap_or_else(|| spell.to_lowercase());
    !control()
        && r.lasted(None, d.to as u8, d.t + SAME, 2 * SAME)
            .into_iter()
            .any(|(x, gone)| x.by == Some(by.into()) && gone.is_some_and(|e| e.abs_diff(d.t) <= SAME) && x.name.to_lowercase().starts_with(&root))
}
