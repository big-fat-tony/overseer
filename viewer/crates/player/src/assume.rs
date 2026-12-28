//! How many of the other team a marksman should count on right now, in the words of the in-game review.
use crate::Replay;
use ovr_format::*;

/// So many of those who may come are named.
const NAMED: usize = 2;

impl Replay {
    /// For whoever is followed, else the file's own player. None: no marksman, not in the lane, nobody to count on, or an older file.
    pub fn assume(&self, follow: Option<u8>, t: Ms) -> Option<&Assume> {
        let me = self.helped(follow)?;
        let all = &self.assumed.of.iter().find(|x| x.0 == me)?.1;
        all[..all.partition_point(|a| a.t <= t)].last().filter(|a| t < a.t1 && a.them > 0)
    }
    /// The same in words, and whether they are more than his side.
    pub fn assume_words(&self, follow: Option<u8>, t: Ms) -> Option<(String, bool)> {
        let a = self.assume(follow, t)?;
        let name = |p: u8| self.meta().and_then(|m| m.players.get(usize::from(p))).map_or("somebody", |p| &p.name);
        let who: Vec<String> = a.more.iter().take(NAMED).map(|x| match (x.here, x.seen) {
            (true, _) => format!("{} is here", name(x.player)),
            (_, Some(s)) => format!("{} last seen {} s ago", name(x.player), ((t.saturating_sub(s) + 500) / 1000).max(1)),
            _ => format!("nobody has seen {}", name(x.player)),
        }).collect();
        let sep = if who.is_empty() { "" } else { ": " };
        Some((format!("Assume {}v{}{sep}{}", a.us, a.them, who.join(", ")), a.them > a.us))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Player 3 is a marksman with something to count on from 10 s to 20 s; 8 is the other one.
    fn game() -> Replay {
        let extra = |player, here, seen| Extra { player, here, seen };
        let a = |t, t1, them, more| Assume { t, t1, us: 2, them, more };
        let list = vec![
            a(10_000, 12_000, 3, vec![extra(6, false, Some(4000))]),
            a(12_000, 14_000, 5, vec![extra(6, true, Some(12_000)), extra(7, false, None), extra(5, true, Some(12_000))]),
            a(14_000, 16_000, 2, vec![]),
            a(16_000, 18_000, 0, vec![]),
        ];
        let assumed = Assumed { of: vec![(3, list), (8, vec![a(10_000, 12_000, 1, vec![])])] };
        let meta = Meta { end: 30_000, pov: Some(3), players: (0..10).map(|i| Player { name: format!("P{i}"), ..Default::default() }).collect(), ..Default::default() };
        let mut r = Replay::default();
        r.push(&with_assumed(write(&meta, &Tables::default(), None, None, &[]), &assumed)).unwrap();
        r
    }
    #[test]
    fn the_words_of_the_in_game_review() {
        let r = game();
        let at = |t| r.assume_words(None, t);
        assert_eq!(at(11_600), Some(("Assume 2v3: P6 last seen 8 s ago".into(), true)));
        assert_eq!(at(12_000), Some(("Assume 2v5: P6 is here, nobody has seen P7".into(), true)));
        assert_eq!(at(15_000), Some(("Assume 2v2".into(), false)));
        assert_eq!([9999, 16_000, 18_000].map(at), [None, None, None]);
        assert_eq!(r.assume_words(Some(8), 10_000), Some(("Assume 2v1".into(), false)));
        assert_eq!(r.assume_words(Some(4), 10_000), None);
    }
    #[test]
    fn not_with_the_other_teams_eyes_and_not_in_older_files() {
        let mut r = game();
        r.look_with(Some(Team::Red));
        assert_eq!(r.assume_words(Some(3), 11_000), None);
        assert!(r.assume_words(Some(8), 11_000).is_some());
        assert_eq!(Replay::default().assume_words(Some(3), 11_000), None);
    }
}
