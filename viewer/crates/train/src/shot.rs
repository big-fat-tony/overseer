//! One skill shot on its way: where it is, when it is where, and whether somebody who walks is hit.
use crate::book::{lands_after, Shot};
use crate::{ahead, far, At, BODY};

/// Steps, in milliseconds, in which a way is looked at beforehand.
const LOOK: f64 = 10.;

/// A cast shot. Times are milliseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Live {
    pub shot: Shot,
    /// When the windup begins, when it goes off, and when it is over if it hits nobody.
    pub begins: f64,
    pub goes: f64,
    pub ends: f64,
    pub from: At,
    /// The end of a line's way, the middle of a circle.
    pub to: At,
}
impl Live {
    pub fn new(shot: Shot, begins: f64, from: At, aim: At) -> Live {
        let goes = begins + shot.cast;
        let range = shot.range();
        let (to, long) = if shot.round() {
            let long = far(from, aim).min(range);
            (ahead(from, aim, long), lands_after(&shot.area, long as f32))
        } else {
            // (at one's own feet: some way it has to go)
            let aim = if far(from, aim) < 1. { [from[0], from[1] + 1.] } else { aim };
            (ahead(from, aim, range), shot.area.takes(range as f32).unwrap_or(0.) + shot.area.delay.unwrap_or(0.))
        };
        Live { begins, goes, ends: goes + f64::from(long) * 1000., from, to, shot }
    }
    /// It flies; else it hits at one moment, `ends`.
    pub fn flies(&self) -> bool {
        !self.shot.round() && self.shot.area.speed.is_some()
    }
    /// When a flying one leaves.
    pub fn leaves(&self) -> f64 {
        self.goes + if self.flies() { f64::from(self.shot.area.delay.unwrap_or(0.)) * 1000. } else { 0. }
    }
    /// Where a flying one is; None: not in the air.
    pub fn at(&self, t: f64) -> Option<At> {
        if !self.flies() || t < self.leaves() || t > self.ends {
            return None;
        }
        let flown = self.shot.area.flown(((t - self.leaves()) / 1000.) as f32)?;
        Some(ahead(self.from, self.to, f64::from(flown).min(far(self.from, self.to))))
    }
    /// Units between its edge and somebody at `p` at that moment, below 0: it hits; None: it hits nobody at that moment.
    fn gap(&self, t: f64, p: At) -> Option<f64> {
        Some(far(self.at(t)?, p) - self.shot.size() - BODY)
    }
    /// The same for one that hits at `ends`.
    fn gap_at_end(&self, p: At) -> f64 {
        let off = if self.shot.round() { far(self.to, p) } else { off_line(self.from, self.to, p) };
        off - self.shot.size() - BODY
    }
    /// The gap between two moments not far apart; None: it cannot hit in between.
    pub fn gap_between(&self, was: f64, now: f64, p: At) -> Option<f64> {
        if self.flies() {
            return self.gap(now, p);
        }
        (was < self.ends && self.ends <= now).then(|| self.gap_at_end(p))
    }
    /// When it hits somebody whose way is `walk`, from `since` on.
    pub fn hits(&self, since: f64, walk: impl Fn(f64) -> At) -> Option<f64> {
        if !self.flies() {
            return (self.ends >= since && self.gap_at_end(walk(self.ends)) < 0.).then_some(self.ends);
        }
        let from = since.max(self.leaves());
        let n = ((self.ends - from) / LOOK).max(0.) as usize;
        (0..=n).map(|i| from + i as f64 * LOOK).find(|t| self.gap(*t, walk(*t)).is_some_and(|g| g < 0.))
    }
    /// How much time there is: the last moment at which somebody who until then goes on as `walk` can still step out of it at `speed`, before `hit`.
    /// None: there is no way out, even at once.
    pub fn latest(&self, since: f64, hit: f64, walk: impl Fn(f64) -> At, speed: f64, open: &dyn Fn(At, At) -> bool) -> Option<f64> {
        const STEP: f64 = 20.;
        let out = |t: f64| {
            let p = walk(t);
            (0..8).any(|i| {
                let (s, c) = (f64::from(i) * std::f64::consts::FRAC_PI_4 + self.turn()).sin_cos();
                let go = |x: f64| [p[0] + s * speed * (x - t).max(0.) / 1000., p[1] + c * speed * (x - t).max(0.) / 1000.];
                self.hits(t, go).is_none() && open(p, go(hit))
            })
        };
        let n = ((hit - since) / STEP).max(0.) as usize;
        (0..=n).rev().map(|i| since + i as f64 * STEP).find(|t| out(*t))
    }
    /// The way it goes, from north to the east; radians.
    pub fn turn(&self) -> f64 {
        (self.to[0] - self.from[0]).atan2(self.to[1] - self.from[1])
    }
    /// How far `p` is to the right of its way, and along it.
    pub fn beside(&self, p: At) -> (f64, f64) {
        let (s, c) = self.turn().sin_cos();
        let d = [p[0] - self.from[0], p[1] - self.from[1]];
        (d[0] * c - d[1] * s, d[0] * s + d[1] * c)
    }
}
fn off_line(a: At, b: At, p: At) -> f64 {
    let l = far(a, b).max(1e-6);
    let k = (((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / l).clamp(0., l);
    far(ahead(a, b, k), p)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ovr_scene::{Area, Kind};

    /// Made-up ones, as none is in the game.
    pub fn named(what: &str) -> Shot {
        let line = |half: f32, speed: f32, range: f32| Area { kind: Kind::Line, range: vec![range], half: vec![half], speed: (speed > 0.).then_some(speed), ..Default::default() };
        let (champion, cast, area) = match what {
            "ball" => ("Lux", 250., line(75., 1000., 1200.)),
            "flash" => ("Lux", 900., line(110., 0., 3000.)),
            "slow" => ("Zoe", 250., line(75., 1100., 1200.)),
            "bolt" => ("Zed", 250., line(55., 2100., 1100.)),
            "dart" => ("Brand", 250., line(55., 1700., 1000.)),
            "hook" => ("Thresh", 250., line(75., 1900., 1000.)),
            "snipe" => ("Jinx", 600., line(55., 3100., 1400.)),
            "beam" => ("Jhin", 800., line(50., 0., 2400.)),
            "blast" => ("Brand", 250., Area { kind: Kind::Circle, range: vec![900.], radius: vec![250.], delay: Some(0.65), ..Default::default() }),
            _ => panic!("no shot {what}"),
        };
        Shot { champion, name: what_static(what), slot: 0, spell: what.into(), missile: what.into(), part: None, cast, area, made_up: true }
    }
    fn what_static(what: &str) -> &'static str {
        ["ball", "flash", "slow", "bolt", "dart", "hook", "snipe", "beam", "blast"].into_iter().find(|x| *x == what).unwrap()
    }
    fn free(_: At, _: At) -> bool {
        true
    }
    /// Cast at the origin to the north: 250 ms, then 1000 a second, 150 wide.
    fn ball() -> Live {
        Live::new(named("ball"), 1000., [0., 0.], [0., 600.])
    }

    #[test]
    fn flies_as_fast_as_it_should() {
        let l = ball();
        assert_eq!((l.goes, l.to), (1250., [0., 1200.]));
        assert!(l.at(1249.).is_none() && l.at(1250.) == Some([0., 0.]));
        assert!((l.at(1850.).unwrap()[1] - 600.).abs() < 0.1);
        assert!((l.ends - 1250. - 1200.).abs() < 0.1 && l.at(l.ends + 1.).is_none());
    }
    #[test]
    fn hits_whom_its_edge_touches() {
        let l = ball();
        let hit = l.hits(1000., |_| [0., 740.]).unwrap();
        assert!((hit - 1850.).abs() <= 10., "600 units flown, 140 before the middle: {hit}");
        assert!(l.hits(1000., |_| [139., 700.]).is_some() && l.hits(1000., |_| [141., 700.]).is_none());
        assert!(l.hits(1000., |_| [0., 1400.]).is_none(), "out of its range");
        assert!(l.hits(1000., |_| [0., -200.]).is_none(), "behind her");
    }
    #[test]
    fn a_circle_hits_when_it_lands() {
        let l = Live::new(named("blast"), 0., [0., 0.], [0., 2000.]);
        assert_eq!(l.to, [0., 900.], "no farther than its range");
        assert!((l.ends - 900.).abs() < 0.1 && !l.flies() && l.at(500.).is_none());
        assert_eq!(l.hits(0., |t| if t < 800. { [0., 900.] } else { [330., 900.] }), None, "gone in time");
        assert_eq!(l.hits(0., |_| [310., 900.]), Some(l.ends));
        assert!(l.gap_between(0., 100., [0., 900.]).is_none() && l.gap_between(890., 910., [0., 900.]).unwrap() < 0.);
    }
    #[test]
    fn a_line_without_a_speed_hits_all_along_it() {
        let l = Live::new(named("beam"), 0., [0., 0.], [0., 500.]);
        assert_eq!((l.goes, l.ends), (800., 800.));
        assert_eq!(l.hits(0., |_| [110., 2000.]), Some(800.));
        assert_eq!(l.hits(0., |_| [116., 2000.]), None);
    }
    #[test]
    fn says_how_much_time_there_was() {
        let l = ball();
        let stands = |_: f64| [0., 740.];
        let hit = l.hits(1000., stands).unwrap();
        // 140 units to the side at 350 a second are 400 ms; the round front of the shot gives a little more
        let last = l.latest(1000., hit, stands, 350., &free).unwrap();
        assert!((hit - 420. ..=hit - 270.).contains(&last), "{last} of {hit}");
        // who stands at her feet has no way out
        let near = |_: f64| [0., 150.];
        assert_eq!(l.latest(1000., l.hits(1000., near).unwrap(), near, 350., &free), None);
        // nor who has a wall on each side
        assert_eq!(l.latest(1000., hit, stands, 350., &|_, _| false), None);
    }
    #[test]
    fn knows_left_from_right() {
        let l = ball();
        assert!(l.beside([50., 100.]).0 > 49. && l.beside([-50., 100.]).0 < -49.);
        let east = Live::new(named("ball"), 0., [0., 0.], [100., 0.]);
        let (right, along) = east.beside([200., -30.]);
        assert!((right - 30.).abs() < 1e-6 && (along - 200.).abs() < 1e-6);
    }
}
