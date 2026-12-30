//! Two who fight in the death realm (Mordekaiser's R) see each other there, and nobody else does. The recording counts what the team sees from outside:
//! of 64 of them it lost the other one 58 times as they went in, 16 times until the end. What is seen besides is worked out by whoever has the walls
//! and the brush, see `ovr_motion::realm`; from here on it counts as seen everywhere.
use crate::more::team_of;
use crate::Replay;
use ovr_format::*;
use std::sync::Arc;

/// What lasts on both of them as long as they are in there.
const REALM: &str = "mordekaiserr_insidespiritrealm";

/// Whose sight counts, how much of the file was there, and how much of the map.
pub type For = (Option<u8>, Option<Team>, Ms, usize);
type Spans = Vec<(Ms, Ms)>;
/// What is seen besides what the recording says.
#[derive(Default)]
pub(crate) struct Besides {
    of: Option<For>,
    /// Who, from when to when.
    spans: Vec<(u8, Ms, Ms)>,
    /// What the recording has where something was added: segment, who.
    before: Vec<(u32, u8, Spans)>,
    changes: u32,
}

impl Replay {
    /// Two of the two teams who are in the death realm together: who looks, at whom, from when to when. In files without these effects nobody is.
    pub fn realms(&self) -> Vec<(u8, u8, Ms, Ms)> {
        let Some(name) = self.lasting_names().iter().position(|n| n == REALM) else { return vec![] };
        let of = |h: u8| self.lasting.on.get(usize::from(h)).into_iter().flatten().filter(move |e| usize::from(e.name) == name);
        let with = |h: u8, e: &Effect| (0..PLAYERS as u8).find(|o| team_of(*o) != team_of(h) && of(*o).any(|x| x.t == e.t));
        (0..PLAYERS as u8).flat_map(|h| of(h).filter_map(move |e| Some((h, with(h, e)?, e.t, e.t1)))).collect()
    }
    /// Whether a champion is hidden by itself, wherever one looks from.
    pub fn stealthy(&self, h: u8, t: Ms) -> bool {
        self.champion_part(h, t).is_some_and(|c| c.stealth.iter().any(|s| s.0 <= t && t < s.1))
    }
    /// Whether `sees_besides` was told for these already.
    pub fn besides_for(&self, of: For) -> bool {
        self.besides.of == Some(of)
    }
    /// The other team sees these besides what the recording says, and nobody else any more: (who, from when to when).
    pub fn sees_besides(&mut self, of: For, spans: Vec<(u8, Ms, Ms)>) {
        if self.besides.spans != spans {
            self.as_recorded();
        }
        self.besides.of = Some(of);
        if self.besides.spans == spans {
            return;
        }
        self.besides.changes += 1;
        self.waits.take();
        for (h, from, to) in &spans {
            for k in from / SEGMENT_MS..=to.saturating_sub(1) / SEGMENT_MS {
                let Some(c) = self.parts.get_mut(&k).and_then(|p| Arc::make_mut(p).s.champions.get_mut(usize::from(*h))) else { continue };
                if !self.besides.before.iter().any(|b| (b.0, b.1) == (k, *h)) {
                    self.besides.before.push((k, *h, c.seen.clone()));
                }
                c.seen = with(&c.seen, (*from.max(&(k * SEGMENT_MS)), *to.min(&((k + 1) * SEGMENT_MS))));
            }
        }
        self.besides.spans = spans;
    }
    /// The same besides as in `r`.
    pub fn sees_besides_as(&mut self, r: &Replay) {
        if let Some(of) = r.besides.of {
            self.sees_besides(of, r.besides.spans.clone());
        }
    }
    /// Only what the recording says, until it is told again.
    pub(crate) fn as_recorded(&mut self) {
        self.besides.of = None;
        if self.besides.spans.is_empty() {
            return;
        }
        (self.besides.spans, self.besides.changes) = (vec![], self.besides.changes + 1);
        self.waits.take();
        for (k, h, seen) in std::mem::take(&mut self.besides.before) {
            if let Some(c) = self.parts.get_mut(&k).and_then(|p| Arc::make_mut(p).s.champions.get_mut(usize::from(h))) {
                c.seen = seen;
            }
        }
    }
    /// Another number each time somebody is seen at other times than before: for whoever keeps what they worked out from it.
    pub fn sights(&self) -> u32 {
        self.besides.changes
    }
}
/// These spans and one more, those that touch as one.
fn with(all: &[(Ms, Ms)], one: (Ms, Ms)) -> Spans {
    let (mut out, touch): (Spans, Spans) = all.iter().partition(|s| s.1 < one.0 || one.1 < s.0);
    out.push(touch.iter().fold(one, |a, s| (a.0.min(s.0), a.1.max(s.1))));
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 5 and 0 go in at 28 s and come out at 32 s; the recording loses 0 there, and has 5 seen all the time.
    fn game(names: &[&str]) -> Replay {
        let seen = |t0: Ms| if t0 == 0 { vec![(0, 28_000)] } else { vec![(32_000, 60_000)] };
        let part = |t0: Ms| {
            let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
            (champions[0].seen, champions[5].seen) = (seen(t0), vec![(t0, t0 + SEGMENT_MS)]);
            Segment { t0, champions, ..Default::default() }
        };
        let meta = Meta { end: 2 * SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables::default(), None, None, &[part(0), part(SEGMENT_MS)])).unwrap();
        let mut on = vec![vec![]; 10];
        (on[0], on[5]) = (vec![Effect { t: 28_000, t1: 32_000, name: 0, by: Some(5) }], vec![Effect { t: 28_000, t1: 32_000, name: 0, by: Some(5) }]);
        if !names.is_empty() {
            r.take(Section::Lasting(Lasting { names: names.iter().map(|n| n.to_string()).collect(), on }));
        }
        r
    }
    #[test]
    fn who_is_in_there_with_whom() {
        assert_eq!(game(&[REALM]).realms(), [(0, 5, 28_000, 32_000), (5, 0, 28_000, 32_000)]);
        assert!(game(&["mordekaiserr"]).realms().is_empty() && game(&[]).realms().is_empty(), "another effect, or a file without any");
    }
    #[test]
    fn what_is_seen_besides_counts_everywhere_and_goes_again() {
        let (mut r, key) = (game(&[REALM]), |p| (Some(p), None, 0, 0));
        let sees = |r: &Replay| [27_900., 28_500., 29_999., 30_000., 31_400., 31_600., 32_000.].map(|t| (r.visible_to(Some(Team::Red), 0, t), r.champions(t)[0].seen_by_enemy));
        let plain = [true, false, false, false, false, false, true].map(|x| (x, x));
        assert_eq!(sees(&r), plain);
        r.sees_besides(key(5), vec![(0, 28_000, 31_500)]);
        assert_eq!(sees(&r), [true, true, true, true, true, false, true].map(|x| (x, x)));
        assert_eq!((r.last_sight(0, 29_000), r.last_sight(0, 31_800), r.sights()), (Some(29_000), Some(31_500), 1));
        r.sees_besides(key(5), vec![(0, 28_000, 31_500)]);
        assert!(r.sights() == 1 && r.besides_for(key(5)) && !r.besides_for(key(6)));
        r.sees_besides(key(6), vec![]);
        assert_eq!(sees(&r), plain, "somebody outside is followed now");
        r.sees_besides(key(5), vec![(0, 28_000, 31_500)]);
        r.share(&game(&[]), 0);
        assert!(!r.besides_for(key(5)) && sees(&r) == plain, "more has arrived: it is asked anew");
    }
    #[test]
    fn spans_that_touch_are_one() {
        assert_eq!(with(&[(0, 10), (20, 30), (50, 60)], (10, 25)), [(0, 30), (50, 60)]);
        assert_eq!(with(&[(50, 60)], (10, 25)), [(10, 25), (50, 60)]);
    }
}
