//! From game time to local time. The game says its time once a second, a little early or late each
//! time, and stands still in a pause: between pauses the middle of the answers around is right.

use super::format::Tick;

/// Two answers that differ from the local clock by more are not of one stretch.
const JUMP_MS: i64 = 250;
/// An answer that took longer says too little about when it was true.
const SLOW_MS: u32 = 400;
/// So many answers to each side count.
const AROUND: usize = 10;
/// So far before the first and after the last answer of a stretch the game ran on as before.
const BEYOND_MS: i64 = 1500;

/// Where the game ran without a pause: (local time, game time) of every answer, evened out.
pub struct Stretch(Vec<(i64, i64)>);

pub fn stretches(ticks: &[Tick]) -> Vec<Stretch> {
    let ticks: Vec<_> = ticks.iter().filter(|c| c.took <= SLOW_MS).collect();
    let off = |c: &Tick| i64::from(c.game_ms) - i64::from(c.t);
    ticks
        .chunk_by(|a, b| b.t > a.t && (off(b) - off(a)).abs() < JUMP_MS)
        .filter(|s| s.len() > 1)
        .map(|s| {
            let even = (0..s.len()).map(|i| {
                let near = &s[i.saturating_sub(AROUND)..s.len().min(i + AROUND + 1)];
                let mut off: Vec<_> = near.iter().map(|c| off(c)).collect();
                off.sort_unstable();
                let t = i64::from(s[i].t);
                (t, t + off[off.len() / 2])
            });
            Stretch(even.collect())
        })
        .collect()
}

impl Stretch {
    fn local(&self, game: i64, beyond: i64) -> Option<i64> {
        let (first, last) = (self.0.first()?, self.0.last()?);
        if game < first.1 - beyond || game > last.1 + beyond {
            return None;
        }
        let i = self.0.partition_point(|k| k.1 <= game);
        Some(match (i.checked_sub(1).map(|i| self.0[i]), self.0.get(i)) {
            (Some(a), Some(b)) => a.0 + (game - a.1) * (b.0 - a.0) / (b.1 - a.1).max(1),
            (Some(k), None) | (None, Some(&k)) => k.0 + game - k.1,
            (None, None) => return None,
        })
    }
}

/// The local time at which the game's clock said `game`; None: nobody knows.
pub fn local(all: &[Stretch], game: u32) -> Option<u32> {
    let find = |beyond| all.iter().find_map(|s| s.local(game.into(), beyond));
    find(0).or_else(|| find(BEYOND_MS))?.try_into().ok()
}
