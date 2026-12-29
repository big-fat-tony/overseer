//! Which sounds of champions begin at what moment, and from where: their attacks (when one begins, leaves and lands) and what they cast. Of the other
//! team only what the followed one sees at that moment, as `visible_to` has it: a sound out of the dark would tell of somebody.
use crate::effects::attack;
use ovr_league::sounds::Kind;
use ovr_player::format::*;
use ovr_player::more::team_of;
use ovr_player::Replay;
use ovr_scene::Timings;

/// The summoner spell that has a sound.
pub const FLASH: &str = "summonerflash";

/// One sound that begins.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub t: f64,
    pub by: u8,
    /// Whom it hits, if it is a hit; of the others nothing is said.
    pub on: Option<Who>,
    pub kind: Kind,
    /// Lower case: "jinxbasicattack2", "jinxw", "summonerflash".
    pub spell: String,
    /// Where it comes from.
    pub at: [f64; 2],
}
/// What begins after `since`, until `t`; for a moment of playing, not for a jump: at most three seconds. `view`: with the eyes of this team; None: everybody's.
pub fn heard(r: &Replay, timings: &Timings, view: Option<Team>, since: f64, t: f64) -> Vec<Heard> {
    let mut out = vec![];
    let Some(meta) = r.meta().filter(|_| t > since) else { return out };
    let new = |x: Ms| f64::from(x) > since && f64::from(x) <= t;
    let sees = |h: u8, x: Ms| in_sight(r, view, h, x);
    for (h, p) in (0u8..).zip(&meta.players) {
        let Some(b) = r.champion_body(h, t) else { continue };
        let recent = b.c.attacks.iter().filter(|a| [Some(a.t), a.fired, a.hit].into_iter().flatten().any(new));
        for a in recent {
            let Some(spell) = attack(timings, &p.champion.to_lowercase(), a.slot, a.spell) else { continue };
            let mut put = |kind, x: Option<Ms>, on: Option<Who>| {
                // (a blow is heard where it lands, but never without the one who strikes)
                if let Some(x) = x.filter(|x| new(*x) && sees(h, *x) && on.is_none_or(|w| hit_is_seen(r, view, w, *x))) {
                    let at = r.place_of(on.unwrap_or(h.into()), x.into());
                    out.extend(at.map(|at| Heard { t: x.into(), by: h, on, kind, spell: spell.clone(), at }));
                }
            };
            put(Kind::Cast, Some(a.t), None);
            put(Kind::Flight, a.fired, None);
            put(Kind::Hit, a.hit, a.target);
        }
    }
    // (a part of a spell has its own sound, by its own name; if it is a blow it is among the attacks)
    let back = (t - since).ceil() as Ms;
    let casts = r.casts(t, back).chain(r.cast_parts(t, back).filter(|c| !c.spell.to_lowercase().contains("attack")));
    for c in casts.filter(|c| new(c.t) && sees(c.by, c.t)) {
        let at = r.place_of(c.by.into(), c.t.into());
        out.extend(at.map(|at| Heard { t: c.t.into(), by: c.by, on: None, kind: Kind::Cast, spell: c.spell.to_lowercase(), at }));
    }
    out
}
/// Whether `view` sees this champion just then. Not as `visible_to`: whoever does something while they lie dead is not heard because they fell in sight.
fn in_sight(r: &Replay, view: Option<Team>, h: u8, t: Ms) -> bool {
    view.is_none_or(|v| v == team_of(h)) || r.champion_body(h, t.into()).is_some_and(|b| b.c.seen.iter().any(|s| (s.0..s.1).contains(&t)))
}
/// The blow that kills lands a hair after the death: it is heard if they fell in sight.
const FALLS: Ms = 500;
fn hit_is_seen(r: &Replay, view: Option<Team>, who: Who, t: Ms) -> bool {
    if who >= PLAYERS as Who {
        return r.visible_to(view, who, t.into());
    }
    let h = who as u8;
    let died = || r.tables()?.players.get(who as usize)?.dead.iter().map(|d| d.0).filter(|d| *d <= t).max();
    in_sight(r, view, h, t) || died().is_some_and(|d| t - d <= FALLS && r.fell_seen(h, t))
}
