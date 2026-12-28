//! What can be told of whoever is followed, and in plain words what can not. Each word only from the moment on from which it is known.
use crate::against::{says, Box};
use crate::ranges::{apart, Hit};
use crate::{ChampionNow, Replay};
use ovr_format::*;

/// So long it is said how a free hit went, and that there was one.
const AFTER: Ms = 1500;
const JUST: Ms = 700;
/// So long what an ultimate did.
const ULTIMATE: Ms = 4000;

impl Replay {
    fn free_of(&self, me: u8) -> Option<&Offers> {
        self.said()?.free.iter().find(|o| o.player == me)
    }
    /// Whom the free hits of `me` are on at `t`: the one with something to say, else the nearest across the lane; and what there is to say.
    pub(crate) fn offered(&self, all: &[ChampionNow], me: u8, t: Ms) -> Option<(u8, Option<Hit>)> {
        let o = self.free_of(me).filter(|o| o.why_not.is_empty())?;
        // (what the box "What to do now" speaks against, then or by now, is not told of: go away, and shoot)
        let away = self.sent_away(me, t);
        let fits = |t0: Ms| !away && !self.sent_away(me, t0);
        let last = o.open[..o.open.partition_point(|x| x.t <= t)].last().filter(|x| fits(x.t));
        if let Some(x) = last.filter(|x| t < x.t1) {
            return Some((x.on, Some(Hit::Open)));
        }
        if let Some(x) = o.went[..o.went.partition_point(|x| x.t <= t)].last().filter(|x| t < x.t + AFTER && fits(x.t)) {
            return Some((x.on, Some(Hit::Over(x.mark))));
        }
        if let Some(x) = last.filter(|x| t < x.t1 + JUST) {
            return Some((x.on, Some(Hit::Just)));
        }
        let at = |p: u8| all.iter().find(|c| c.player == p && !c.dead);
        let m = at(me)?;
        let near = o.foes.iter().filter_map(|p| at(*p)).filter(|c| c.seen_by_enemy).min_by(|a, b| apart(a.at, m.at).total_cmp(&apart(b.at, m.at)))?;
        Some((near.player, None))
    }
    /// The box tells `me` to go away: back off, get out, go home.
    fn sent_away(&self, me: u8, t: Ms) -> bool {
        self.advice(Some(me), t).and_then(says).is_some_and(|b| matches!(b, Box::Out | Box::Home))
    }
    /// What the last ultimate of `me` did, for a while.
    pub fn ultimate(&self, me: u8, t: Ms) -> Option<&Ultimate> {
        self.said()?.ultimates.iter().rev().find(|u| u.by == me && u.t <= t && t < u.t + ULTIMATE)
    }
    pub fn name(&self, p: u8) -> &str {
        self.meta().and_then(|m| m.players.get(usize::from(p))).map_or("this player", |p| &p.name)
    }
    /// Why the free hits have nothing for `me` at any time.
    pub fn no_free_hits(&self, me: u8) -> Option<String> {
        match self.free_of(me) {
            Some(o) if o.why_not.is_empty() => None,
            Some(o) => Some(format!("Free hits: none for {}, {}", self.name(me), o.why_not)),
            None => Some("Free hits: this file does not have them for this player".into()),
        }
    }
    /// The same for what ultimates did. There is a rule for two champions.
    pub fn no_ultimates(&self, me: u8) -> Option<String> {
        let champion = &self.meta()?.players.get(usize::from(me))?.champion;
        let known = ["Ashe", "MissFortune"].iter().any(|c| c.eq_ignore_ascii_case(champion));
        match self.said() {
            None => Some("Ultimates: this file does not have them".into()),
            Some(_) => (!known).then(|| format!("Ultimates: only for Ashe and Miss Fortune, not {}", self.name(me))),
        }
    }
    /// All that the helpers which are on have nothing to say about for `me`, in one line: why, if it is one thing, else only what.
    pub fn nothing_for(&self, me: u8, on: impl Fn(&str) -> bool) -> Option<String> {
        let fight = || self.fight(Some(me), 0).err().map(|why| format!("If you go in, who'd win: {}{}", why[..1].to_lowercase(), &why[1..]));
        let all = [
            ("fight", "who'd win if you go in", fight()),
            ("free", "free hits", self.no_free_hits(me)),
            ("strip", "go in or back off", self.no_strip(me)),
            ("ultimate", "what the ultimate did", self.no_ultimates(me)),
        ];
        let mut not: Vec<_> = all.into_iter().filter(|x| on(x.0)).filter_map(|x| Some((x.1, x.2?))).collect();
        if not.len() < 2 {
            return not.pop().map(|x| x.1);
        }
        let what: Vec<_> = not.iter().map(|x| x.0).collect();
        Some(format!("Nothing for {}: {}", self.name(me), what.join(", ")))
    }
    /// The same for the strip of when to go in: it is about a lane. Worked out and never clear is an empty strip: words would tell that from the start.
    pub fn no_strip(&self, me: u8) -> Option<String> {
        if !self.stretches(me).is_empty() || me % 5 != 1 && self.rest.has(me) {
            return None;
        }
        let ours = self.helpers().and_then(|h| h.me);
        Some(match ours {
            _ if me % 5 == 1 => format!("Go in or back off: only for those with a lane, not {}", self.name(me)),
            Some(p) if p != me => format!("Go in or back off: only worked out for {}", self.name(p)),
            _ => "Go in or back off: nothing worked out for this lane".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ashe 0 at 0; across from her 5 at 600 and 6 at 900, both seen until 20 s.
    fn game(told: Option<Told>, own: Option<Helpers>) -> Replay {
        advised(told, own, None)
    }
    /// With this in the box of 0.
    fn advised(told: Option<Told>, own: Option<Helpers>, line: Option<Advice>) -> Replay {
        let n = (SEGMENT_MS / PLACE_MS) as usize + 1;
        let at = |x: i16| Champion { places: Places::new(&vec![[x, 0]; n]), seen: vec![(0, 20_000)], ..Default::default() };
        let mut champions = vec![Champion::default(); 10];
        (champions[0], champions[5], champions[6]) = (at(0), at(600), at(900));
        let players = (0..10).map(|i| Player { champion: if i == 0 { "Ashe" } else { "Zac" }.into(), name: format!("P{i}"), ..Default::default() }).collect();
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        let mut b = write(&Meta { end: 30_000, players, pov: line.as_ref().map(|_| 0), ..Default::default() }, &tables, line.map(|l| Coach { plan: vec![l], ..Default::default() }).as_ref(), None, &[Segment { t0: 0, champions, ..Default::default() }]);
        b = with_ranges(b, &Ranges { from: vec![Steps::new([(0, 700)]); 10], body: vec![Steps::new([(0, 50)]); 10], marked: vec![] });
        b = own.map_or(b.clone(), |h| with_helpers(b, &h));
        let mut r = Replay::default();
        r.push(&told.map_or(b.clone(), |t| with_told(b, &t))).unwrap();
        r
    }
    fn told() -> Told {
        let offers = Offers {
            player: 0,
            foes: vec![5, 6],
            open: vec![Offer { t: 2000, t1: 2400, on: 6 }, Offer { t: 9000, t1: 9200, on: 5 }],
            went: vec![Outcome { t: 4000, on: 6, mark: Mark::Good }],
            ..Default::default()
        };
        let none = Offers { player: 1, why_not: "a reason".into(), ..Default::default() };
        Told { free: vec![offers, none], ultimates: vec![Ultimate { t: 5000, by: 0, mark: Mark::Good, words: "Arrow hit P5".into() }] }
    }

    #[test]
    fn nothing_is_said_before_it_is_known() {
        let r = game(Some(told()), None);
        let at = |t: Ms| r.duel(&r.champions(f64::from(t)), 0, t).map(|d| (d.on, d.hit));
        assert_eq!(at(1999), Some((5, None)), "the nearest, and no word of what comes");
        assert_eq!([2000, 2399].map(at), [Some((6, Some(Hit::Open))); 2]);
        assert_eq!((at(2400), at(3100)), (Some((6, Some(Hit::Just))), Some((5, None))));
        assert_eq!((at(3999), at(4000), at(5500)), (Some((5, None)), Some((6, Some(Hit::Over(Mark::Good)))), Some((5, None))));
        assert_eq!(at(21_000), None, "nobody sees them");
        assert_eq!([4999, 5000, 8999, 9000].map(|t| r.ultimate(0, t).is_some()), [false, true, true, false]);
        assert!(r.ultimate(1, 5000).is_none());
    }
    #[test]
    fn no_shot_while_the_box_says_go_away() {
        // the first offer comes while the box speaks, the second does not
        let at = |now: &str, from: Ms| {
            let line = Advice { t: from, t1: 2300, now: now.into(), why: String::new(), next: None, mark: Mark::None, did: None };
            let r = advised(Some(told()), None, Some(line));
            [2100, 2350, 2500, 4100, 9100].map(|t| r.duel(&r.champions(f64::from(t)), 0, t).unwrap().hit.is_some())
        };
        assert_eq!(at("Back off", 1900), [false, false, false, true, true]);
        assert_eq!(at("Back off", 2050), [false, true, true, true, true], "it changes its mind meanwhile");
        assert_eq!(at("Go home", 1900), at("Back off", 1900));
        assert_eq!(at("Keep your distance", 1900), [true; 5], "one shot from out of their reach is no fight");
    }
    #[test]
    fn the_review_afterwards_is_not_for_the_moment() {
        let free = vec![Free { t: 3000, t1: 3300, on: 5, mark: Mark::Good }];
        let at = |told, t: Ms| {
            let r = game(told, Some(Helpers { me: Some(0), free: free.clone(), ..Default::default() }));
            r.duel(&r.champions(f64::from(t)), 0, t).map(|d| d.hit)
        };
        assert_eq!((at(Some(told()), 2300), at(Some(told()), 3150)), (Some(Some(Hit::Open)), Some(None)));
        assert_eq!(at(None, 3100), None, "an older file");
    }
    #[test]
    fn says_what_there_is_not() {
        let r = game(Some(told()), None);
        assert_eq!((r.no_free_hits(0), r.no_free_hits(1)), (None, Some("Free hits: none for P1, a reason".into())));
        assert_eq!((r.no_ultimates(0), r.no_ultimates(1)), (None, Some("Ultimates: only for Ashe and Miss Fortune, not P1".into())));
        assert!(r.no_strip(1).unwrap().contains("only for those with a lane"));
        assert_eq!(r.nothing_for(0, |id| id != "strip" && id != "fight"), None);
        assert_eq!(r.nothing_for(1, |id| id == "free"), r.no_free_hits(1), "one thing: with its reason");
        assert_eq!(r.nothing_for(1, |id| id != "fight").unwrap(), "Nothing for P1: free hits, go in or back off, what the ultimate did");
        let old = game(None, None);
        assert!(old.no_free_hits(0).is_some() && old.no_ultimates(0).is_some() && old.duel(&old.champions(2100.), 0, 2100).is_none());
    }
}
