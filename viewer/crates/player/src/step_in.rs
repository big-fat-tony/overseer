//! A piece of a game in which somebody else walks as one of the champions: all the others do what they did.
use crate::replay::{far, STEPS};
use crate::Replay;
use ovr_format::*;
use std::sync::Arc;

type At = [f64; 2];

pub struct StepIn {
    pub replay: Replay,
    who: u8,
    /// From then on they walk as told.
    since: Ms,
}
fn point(p: At) -> Point {
    p.map(|x| x.round().clamp(-32000., 32000.) as i16)
}
impl StepIn {
    /// `who` is somebody else's from `since` to `until`. What `shots` has a speed and an end for flies on with them instead of ending where it hit.
    pub fn new(of: &Replay, who: u8, since: Ms, until: Ms, shots: impl Fn(&Projectile) -> Option<(u16, Ms)>) -> StepIn {
        let mut r = Replay::default();
        r.take(Section::Meta(of.meta().cloned().unwrap_or_default()));
        r.take(Section::Tables(of.tables().cloned().unwrap_or_default()));
        // (who is dead lies where they fell, and what lasts began long before)
        (r.lasting, r.heights, r.fast_ways, r.soldiers) = (of.lasting.clone(), of.heights.clone(), of.fast_ways.clone(), of.soldiers);
        for k in 0..=until / SEGMENT_MS + 1 {
            r.share(of, k * SEGMENT_MS);
        }
        for p in r.parts.values_mut().filter(|p| p.s.projectiles.iter().any(|x| shots(x).is_some())) {
            let p = Arc::make_mut(p);
            for x in &mut p.s.projectiles {
                if let Some((speed, end)) = shots(x) {
                    (x.speed, x.end) = (speed, Some(end));
                }
            }
        }
        StepIn { replay: r, who, since }
    }
    /// From now on they do nothing of what they did: no blink, no spell, no blow, and nothing done to them.
    fn free(&mut self) {
        let since = self.since;
        if let Some(p) = self.replay.tables.as_mut().and_then(|t| t.t.players.get_mut(self.who as usize)) {
            p.dead.retain(|d| d.0 < since);
        }
        let before = |v: &mut Vec<(Ms, Ms)>| {
            v.retain(|x| x.0 < since);
            v.iter_mut().for_each(|x| x.1 = x.1.min(since));
        };
        if let Some(v) = self.replay.lasting.on.get_mut(self.who as usize) {
            v.retain(|e| e.t < since);
            v.iter_mut().for_each(|e| e.t1 = e.t1.min(since));
        }
        for p in self.replay.parts.range_mut((since / SEGMENT_MS).saturating_sub(1)..).map(|p| Arc::make_mut(p.1)) {
            p.s.casts.retain(|c| c.by != self.who || c.t < since);
            p.s.projectiles.retain(|x| x.by != self.who || x.t < since);
            let (t0, Some(c), Some(rows)) = (p.s.t0, p.s.champions.get_mut(self.who as usize), p.champions.get_mut(self.who as usize)) else { continue };
            c.jumps.retain(|j| t0 + *j as Ms * PLACE_MS <= since);
            c.attacks.retain(|a| a.t < since);
            c.dealt.retain(|d| d.t < since);
            c.control.retain(|x| x.0 < since);
            c.control.iter_mut().for_each(|x| x.1 = x.1.min(since));
            c.dashes.retain(|x| x.0 < since);
            c.dashes.iter_mut().for_each(|x| x.1 = x.1.min(since));
            c.recall.retain(|x| x.0 < since);
            before(&mut c.frozen);
            rows.look.retain(|x| x.0 <= since);
        }
    }
    /// They take over at this moment.
    pub fn take_over(&mut self, t: Ms) {
        self.since = t;
        self.free();
    }
    /// They are at `at` at `t`, and `ahead` says where they will be so many milliseconds later.
    pub fn walk(&mut self, t: f64, at: At, ahead: impl Fn(f64) -> At) {
        let step = f64::from(PLACE_MS);
        let now = (t / step) as usize;
        let gone = t - now as f64 * step;
        // on a straight line from the last known place through where they are now
        let last = self.replay.step(self.who, now).map_or(at, |p| p.map(f64::from));
        let next = if gone < 1. { ahead(step) } else { [0, 1].map(|i| last[i] + (at[i] - last[i]) * step / gone) };
        if gone < 1. {
            self.put(now, at);
        }
        self.put(now + 1, next);
        for i in 2..12 {
            self.put(now + i, ahead(i as f64 * step - gone));
        }
        let to = ahead(200.);
        if (to[0] - at[0]).hypot(to[1] - at[1]) > 1. {
            let turn = ((to[0] - at[0]).atan2(to[1] - at[1]).to_degrees() * 10.).round() as i32;
            for (k, p) in self.replay.parts.iter_mut().filter(|(k, _)| **k >= t as Ms / SEGMENT_MS) {
                let look = &mut Arc::make_mut(p).champions[self.who as usize].look;
                let from = (t as Ms).max((k * SEGMENT_MS).saturating_sub(AROUND_MS));
                if look.last().is_none_or(|l| l.1 != turn && l.0 <= from) {
                    look.push((from, turn));
                }
            }
        }
    }
    fn put(&mut self, step: usize, at: At) {
        let put = |r: &mut Replay, k: usize, i: usize| {
            let Some(rows) = r.parts.get_mut(&(k as u32)).and_then(|p| Arc::make_mut(p).champions.get_mut(self.who as usize)) else { return };
            if i >= rows.places.len() {
                return;
            }
            rows.places[i] = point(at);
            if i > 0 {
                rows.walked[i] = rows.walked[i - 1] + far(rows.places[i - 1], rows.places[i]);
            }
        };
        let (k, i) = (step / STEPS, step % STEPS);
        put(&mut self.replay, k, i);
        // (a segment also has the first place of the next one)
        if i == 0 && k > 0 {
            put(&mut self.replay, k - 1, STEPS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Replay {
        // two of them walk to the east, 30 units a step
        let part = |k: u32| {
            let places: Vec<Point> = (0..=STEPS).map(|i| [((k as usize * STEPS + i) * 30) as i16, 5]).collect();
            let c = Champion { places: Places::new(&places), jumps: vec![40], control: vec![(k * SEGMENT_MS + 3000, k * SEGMENT_MS + 9000, "stun".into())], ..Default::default() };
            Segment { t0: k * SEGMENT_MS, champions: vec![c; 10], ..Default::default() }
        };
        let mut r = Replay::default();
        r.take(Section::Meta(Meta { end: 3 * SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() }));
        (0..3).for_each(|k| r.take(Section::Segment(part(k))));
        r
    }
    fn at(r: &Replay, who: u8, t: f64) -> [f64; 2] {
        r.whereabouts(who as Who, t).unwrap()
    }

    #[test]
    fn only_one_of_them_goes_another_way() {
        let r = game();
        let mut s = StepIn::new(&r, 2, 3500, 6000, |_| None);
        assert_eq!(at(&s.replay, 2, 3500.), at(&r, 2, 3500.), "as it was until somebody else takes over");
        s.take_over(3500);
        // to the north from there, 300 units a second, in steps that are no steps of the replay
        let start = at(&r, 2, 3500.);
        let north = |t: f64| [start[0], start[1] + 0.3 * (t - 3500.)];
        let mut t = 3500.;
        while t < 5000. {
            s.walk(t, north(t), |ms| north(t + ms));
            let p = at(&s.replay, 2, t);
            assert!((p[0] - north(t)[0]).abs() < 2. && (p[1] - north(t)[1]).abs() < 2., "{p:?} at {t}");
            t += 17.;
        }
        assert_eq!(at(&s.replay, 3, 4000.), at(&r, 3, 4000.));
        assert_eq!(at(&r, 2, 4000.), [1200., 5.], "the game itself stays");
        assert!(s.replay.champions(4500.)[2].control.is_empty() && !s.replay.champions(4500.)[3].control.is_empty());
        assert!(!s.replay.champions(3200.)[2].control.is_empty(), "what was before stays");
    }
    #[test]
    fn it_goes_on_over_the_border_of_two_segments() {
        let r = game();
        let t0 = f64::from(SEGMENT_MS) - 250.;
        let mut s = StepIn::new(&r, 0, t0 as Ms, t0 as Ms + 2000, |_| None);
        s.take_over(t0 as Ms);
        for i in 0..40 {
            let t = t0 + 25. * f64::from(i);
            s.walk(t, [100., 100. + t - t0], |ms| [100., 100. + t - t0 + ms]);
            let p = at(&s.replay, 0, t);
            assert!((p[0] - 100.).abs() < 2. && (p[1] - 100. - (t - t0)).abs() < 2., "{p:?} at {t}");
        }
    }
    #[test]
    fn who_is_out_of_the_way_does_not_die_of_it() {
        let mut r = game();
        let dead = PlayerTable { dead: vec![(1000, Some(2000)), (4000, None)], ..Default::default() };
        r.take(Section::Tables(Tables { players: vec![dead; 10], ..Default::default() }));
        let mut s = StepIn::new(&r, 2, 3500, 6000, |_| None);
        assert!(s.replay.champions(4500.)[2].dead, "who does nothing dies again");
        s.take_over(3500);
        let now = s.replay.champions(4500.);
        assert!(!now[2].dead && now[3].dead);
        assert!(s.replay.champions(1500.)[2].dead, "what was before stays");
    }
    #[test]
    fn what_began_long_before_is_there() {
        let mut r = game();
        // number 4 fell in the first part, and something lies on 2 and on 3 since then
        let mut t = Tables { players: vec![PlayerTable::default(); PLAYERS], ..Default::default() };
        t.players[4].dead = vec![(1000, None)];
        r.take(Section::Tables(t));
        let lasts = || vec![Effect { t: 2000, t1: 3 * SEGMENT_MS, name: 0, by: None }];
        r.take(Section::Lasting(Lasting { names: vec!["burns".into()], on: (0..PLAYERS).map(|h| if h == 2 || h == 3 { lasts() } else { vec![] }).collect() }));
        let since = 2 * SEGMENT_MS + 5000;
        let mut s = StepIn::new(&r, 2, since, since + 2000, |_| None);
        let t = since + 500;
        assert_eq!(at(&s.replay, 4, t.into()), at(&r, 4, t.into()), "a body lies where it fell");
        assert_eq!([2, 3].map(|h| s.replay.lasting(None, h, t).len()), [1, 1]);
        s.take_over(since);
        assert_eq!([2, 3].map(|h| s.replay.lasting(None, h, t).len()), [0, 1], "it is off who walks another way");
    }
    #[test]
    fn a_shot_flies_on() {
        let mut r = game();
        let hook = |by| Projectile { by, slot: 0, t: 61_000, from: [0, 0], to: [1000, 0], speed: 1000, end: Some(61_300), spell: String::new() };
        r.take(Section::Segment(Segment { t0: 2 * SEGMENT_MS, projectiles: vec![hook(7), hook(8)], champions: vec![Champion::default(); 10], ..Default::default() }));
        let s = StepIn::new(&r, 0, 60_500, 63_000, |p| (p.by == 7).then_some((500, 63_000)));
        assert_eq!(s.replay.shots(61_500.).map(|x| (x.shot.by, x.at)).collect::<Vec<_>>(), [(7, [250., 0.])]);
    }
}
