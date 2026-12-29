//! From game time to local time. The game says its time once a second, a little early or late each
//! time, and stands still in a pause: between pauses the middle of the answers around is right.

use crate::format::Tick;

/// Two answers that differ from the local clock by more are not of one stretch.
const JUMP_MS: i64 = 250;
/// An answer that took longer says too little about when it was true.
const SLOW_MS: u32 = 400;
/// So many answers to each side count.
const AROUND: usize = 10;
/// So far before the first and after the last answer of a stretch the game ran on as before.
const BEYOND_MS: i64 = 1500;

/// Where the game ran without a pause.
pub struct Stretch {
    /// (local time, game time) of every answer, evened out.
    knots: Vec<(i64, i64)>,
    /// What the game's clock said before and after it: this stretch has no other time than between them. In a pause it stood at one of them.
    between: (i64, i64),
}

pub fn stretches(ticks: &[Tick]) -> Vec<Stretch> {
    let ticks: Vec<_> = ticks.iter().filter(|c| c.took <= SLOW_MS).collect();
    let off = |c: &Tick| i64::from(c.game_ms) - i64::from(c.t);
    let game = |i: Option<usize>, or: i64| i.and_then(|i| ticks.get(i)).map_or(or, |c| i64::from(c.game_ms));
    let (mut from, mut all) = (0usize, vec![]);
    for s in ticks.chunk_by(|a, b| b.t > a.t && (off(b) - off(a)).abs() < JUMP_MS) {
        let between = (game(from.checked_sub(1), i64::MIN), game(Some(from + s.len()), i64::MAX));
        // (before the game begins its clock may stand at a later time than 0: that is no limit)
        let (first, last) = (i64::from(s[0].game_ms), i64::from(s[s.len() - 1].game_ms));
        let between = (if between.0 > first { i64::MIN } else { between.0 }, if between.1 < last { i64::MAX } else { between.1 });
        from += s.len();
        if s.len() < 2 {
            continue;
        }
        let even = (0..s.len()).map(|i| {
            let near = &s[i.saturating_sub(AROUND)..s.len().min(i + AROUND + 1)];
            let mut off: Vec<_> = near.iter().map(|c| off(c)).collect();
            off.sort_unstable();
            let t = i64::from(s[i].t);
            (t, t + off[off.len() / 2])
        });
        all.push(Stretch { knots: even.collect(), between });
    }
    all
}

impl Stretch {
    fn local(&self, game: i64, beyond: i64) -> Option<i64> {
        let (first, last) = (self.knots.first()?, self.knots.last()?);
        if game < (first.1 - beyond).max(self.between.0) || game > (last.1 + beyond).min(self.between.1) {
            return None;
        }
        let i = self.knots.partition_point(|k| k.1 <= game);
        Some(match (i.checked_sub(1).map(|i| self.knots[i]), self.knots.get(i)) {
            (Some(a), Some(b)) => a.0 + (game - a.1) * (b.0 - a.0) / (b.1 - a.1).max(1),
            (Some(k), None) | (None, Some(&k)) => k.0 + game - k.1,
            (None, None) => return None,
        })
    }
}

/// What the game's clock said at a local time; None: nobody knows, or it stood still.
pub fn game(all: &[Stretch], t: u32) -> Option<u32> {
    let t = i64::from(t);
    let one = |s: &Stretch| {
        let (first, last) = (s.knots.first()?, s.knots.last()?);
        let i = s.knots.partition_point(|k| k.0 <= t).clamp(1, s.knots.len() - 1);
        let (a, b) = (s.knots[i - 1], s.knots[i]);
        let game = if t < last.0 && t > first.0 { a.1 + (t - a.0) * (b.1 - a.1) / (b.0 - a.0).max(1) } else { t + if t <= first.0 { first.1 - first.0 } else { last.1 - last.0 } };
        (t >= first.0 - BEYOND_MS && t <= last.0 + BEYOND_MS && game >= s.between.0 && game <= s.between.1).then_some(game)
    };
    all.iter().find_map(one)?.try_into().ok()
}

/// The local time at which the game's clock said `game`; None: nobody knows.
pub fn local(all: &[Stretch], game: u32) -> Option<u32> {
    let find = |beyond| all.iter().find_map(|s| s.local(game.into(), beyond));
    find(0).or_else(|| find(BEYOND_MS))?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A pause anywhere between two answers, which come late by up to 90 ms: right to a tenth of a second on both sides of it.
    #[test]
    fn right_to_a_tenth_around_a_pause() {
        for (pause, long) in [(20_000, 30_000), (20_150, 7_300), (20_499, 61_020), (20_800, 3_940), (20_990, 12_345)] {
            let game = |t: u32| if t < pause { t } else { t.max(pause + long) - long };
            let ticks: Vec<_> = (1..120).map(|s| Tick { t: s * 1000 + s * 37 % 90, game_ms: game(s * 1000 + s * 37 % 90), took: 5 }).collect();
            let all = stretches(&ticks);
            for g in (1000..40_000).step_by(10).filter(|g| *g != pause) {
                let t = if g < pause { g } else { g + long };
                let found = local(&all, g).unwrap_or_else(|| panic!("{pause} {long}: nothing at {g}"));
                assert!(super::game(&all, t).is_some_and(|x| x.abs_diff(g) <= 100), "{pause} {long}: back from {t}");
                assert!(found.abs_diff(t) <= 100, "{pause} {long}: {g} is at {t}, not {found}");
            }
        }
    }
}
