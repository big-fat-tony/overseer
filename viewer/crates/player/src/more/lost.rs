//! Enemies out of sight: where they were seen last, and how far they can have walked since.
use super::{foes, team_of};
use crate::Replay;
use ovr_format::*;

/// Units a second nearly everybody stays below on foot, with boots; and the first seconds from the fountain, where all run. In 41 games 19 of 20
/// enemies out of sight for up to 8 seconds were within this.
pub const WALK: f64 = 450.;
const RUN: f64 = 750.;
const RUNS_MS: f64 = 8000.;
/// How far from the middle of the fountain they come back to life.
const PLATFORM: f64 = 400.;

/// An enemy nobody of the team sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lost {
    pub player: u8,
    /// Seen last then, there.
    pub t: Ms,
    pub at: [f64; 2],
    /// Not seen since they came back to life: they began at their fountain.
    pub home: bool,
}
impl Lost {
    pub fn ago(&self, t: f64) -> f64 {
        (t - self.t as f64).max(0.)
    }
    /// As far as they can have walked, in map units.
    pub fn reach(&self, t: f64) -> f64 {
        let (from, run) = if self.home { (PLATFORM, self.ago(t).min(RUNS_MS)) } else { (0., 0.) };
        from + (run * RUN + (self.ago(t) - run) * WALK) / 1000.
    }
}
#[test]
fn how_far_they_came() {
    let l = |home| Lost { player: 6, t: 1000, at: [0., 0.], home };
    assert_eq!([l(false).reach(500.), l(false).reach(3000.), l(true).reach(3000.), l(true).reach(11_000.)], [0., 900., 1900., 7300.]);
}

impl Replay {
    /// None: in sight, dead, or never seen.
    pub fn lost(&self, h: u8, t: Ms) -> Option<Lost> {
        if self.in_sight(h, t) {
            return None;
        }
        let dead = &self.tables()?.players.get(h as usize)?.dead;
        let death = dead.iter().rev().find(|d| d.0 <= t);
        let back = match death {
            Some((_, None)) => return None,
            Some((_, Some(b))) if *b > t => return None,
            Some((_, b)) => *b,
            None => None,
        };
        let last = self.last_sight(h, t);
        if let Some(b) = back.filter(|b| last.is_none_or(|l| l <= *b)) {
            let at = self.tables()?.buildings.iter().find(|x| x.kind == BuildingKind::Fountain && x.team == team_of(h))?.at;
            return Some(Lost { player: h, t: b, at: at.map(f64::from), home: true });
        }
        // (a moment before the end: they may have gone by a jump)
        let end = last?;
        let at = self.whereabouts(h as Who, end.saturating_sub(1) as f64)?;
        Some(Lost { player: h, t: end, at, home: false })
    }
    /// Every enemy of `me` out of sight.
    pub fn all_lost(&self, me: u8, t: Ms) -> Vec<Lost> {
        foes(me).filter_map(|h| self.lost(h, t)).collect()
    }
}
