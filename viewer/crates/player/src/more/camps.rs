//! How many camps the junglers took. A camp is whose blow ended its big monster; the other team's count is the one of the last look at them, as on the
//! game's scoreboard.
use crate::Replay;
use ovr_format::*;

/// The big monster stands this close to the middle of its camp, and comes this soon after it.
const NEAR: f64 = 900.;
const SOON: Ms = 3000;
/// The camps that count: no scuttle crabs, nothing of the river.
pub const CAMPS: [&str; 6] = ["red", "blue", "gromp", "krug", "razorbeak", "murkwolf"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Camps {
    pub player: u8,
    pub n: usize,
    /// When that was known; the moment asked for: now.
    pub known: Ms,
}

impl Replay {
    /// Camps `h` really took until `t`.
    pub fn camps_taken(&self, h: u8, t: Ms) -> usize {
        let camps = self.shown().into_iter().flat_map(|s| &s.camps).filter(|c| CAMPS.contains(&c.name.as_str()) && c.cleared.is_some_and(|x| x <= t));
        camps
            .filter(|c| {
                let far = |at: Point| (at[0] as f64 - c.at[0] as f64).hypot(at[1] as f64 - c.at[1] as f64);
                self.big
                    .values()
                    .any(|(born, gone, by, at)| *by == h && born.abs_diff(c.up) <= SOON && c.cleared.is_some_and(|x| *gone <= x) && far(*at) < NEAR)
            })
            .count()
    }
    /// The junglers of both sides, as the team of `me` knows it.
    pub fn camp_counts(&self, me: u8, t: Ms) -> Vec<Camps> {
        let ours = self.jungler(me, false).map(|p| Camps { player: p, n: self.camps_taken(p, t), known: t });
        let theirs = self.jungler(me, true).and_then(|p| {
            let known = if self.in_sight(p, t) { t } else { self.last_sight(p, t)? };
            Some(Camps { player: p, n: self.camps_taken(p, known), known })
        });
        ours.into_iter().chain(theirs).collect()
    }
}
