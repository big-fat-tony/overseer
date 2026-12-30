//! What a floating health bar shows besides the health: its lines, and what was just lost.
use crate::replay::Replay;
use ovr_format::{Ms, Team, Who, PLAYERS, SEGMENT_MS};

/// How many lines stand between two thousands in a champion's bar, by how much health it holds at least.
const BETWEEN: [(i32, u32); 9] = [(0, 9), (3000, 7), (3500, 6), (4000, 5), (5000, 4), (6000, 3), (7000, 2), (9000, 1), (10000, 0)];

/// The lines in a champion's bar that holds `all`: where, 0-1, and whether it is one of a thousand.
pub fn lines(all: i32) -> impl Iterator<Item = (f64, bool)> {
    let each = BETWEEN.iter().rev().find(|l| l.0 <= all).map_or(10, |l| l.1 + 1);
    (1..).map(move |i: u32| (f64::from(i) * 1000. / f64::from(each) / f64::from(all), i.is_multiple_of(each))).take_while(|l| l.0 < 1.)
}

/// Lost health stays so long in the bar, and then runs out of it in so long. Both judged by eye.
const WAITS_MS: f64 = 450.;
const RUNS_MS: f64 = 450.;
const LOST_MS: Ms = (WAITS_MS + RUNS_MS) as Ms;

/// How far a bar still reaches, in health, that holds `now`. `had`: what it held before, each with how many milliseconds ago that ended.
pub fn reaches(now: i32, had: impl IntoIterator<Item = (i32, f64)>) -> f64 {
    let left = |ago: f64| {
        let x = (1. - (ago - WAITS_MS) / RUNS_MS).clamp(0., 1.);
        // (slower at its end)
        x * x * (3. - 2. * x)
    };
    had.into_iter().map(|(h, ago)| f64::from(now) + f64::from(h - now) * left(ago)).fold(f64::from(now), f64::max)
}
/// How large the game draws floating bars on a page of this size, in the page's pixels: 1 is the size in its own files, made for a screen 1200 high. On a larger screen they grow with
/// it, on a smaller one they stay as they are (`disableResolutionDownscale`), whatever the interface's own size is set to (`ignoreGlobalScale`). `ratio`: the screen's pixels in one of
/// the page. Below 720, for which there is no picture of the game, they get smaller with the page, but stay readable.
pub fn scale([w, h]: [f64; 2], ratio: f64) -> f64 {
    let high = h.min(w * 9. / 16.) * ratio;
    ((high / 1200.).max(1.) * (high / 720.).min(1.) / ratio).max(0.72)
}

/// Measured in 40 recorded frames 720 pixels high: the upper edge of a turret's health is never higher than this while the bar is held, in pixels of the bar (its frame ends at 20).
const EDGE: f64 = 26.;
/// So far down from its place over the turret it is held at most, in pixels of a picture 720 high: in eight frames where it leaves the picture 118 to 125.
const HELD: f64 = 123.;
/// Between the frame and what lies at the top of the page.
const GAP: f64 = 3.;
/// Where the upper edge of a turret's health is, `top` by its place, in a picture so `high`: at the picture's upper edge it stays, as in the game, until the turret itself is nearly out.
/// `unit`: a pixel of the bar, `above`: how far its frame stands out. `line`: down to where something of our own lies there; the bar stays below it, and is gone (None) when it no
/// longer can. Bars of champions, monsters and minions are not held.
pub fn held(top: f64, unit: f64, above: f64, high: f64, line: Option<f64>) -> Option<f64> {
    let least = line.map_or(f64::MIN, |l| l + GAP + above);
    let at = top.max((EDGE * unit).max(least).min(top + HELD * high / 720.));
    (at >= least).then_some(at)
}

/// What a building loses at one blow is cream white at first if it is so much of its whole health (`burstTriggerPercent`), and is yellow after so long. The time is judged by eye.
const BURST: f64 = 0.1;
const BURST_MS: f64 = 250.;
/// A piece of the bar that was lost at one blow: from where to where, in health, and how white it still is, 0-1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    pub from: i32,
    pub to: i32,
    pub white: f64,
}
/// A change of its health: before, after, and how many milliseconds ago.
type Change = (i32, i32, f64);
/// The last such blow of the changes, which come in their order.
pub fn burst(full: i32, changes: impl IntoIterator<Item = Change>) -> Option<Burst> {
    let great = |&(had, has, ago): &Change| f64::from(had - has) >= f64::from(full) * BURST && (0. ..BURST_MS).contains(&ago);
    changes.into_iter().filter(great).last().map(|(to, from, ago)| Burst { from, to, white: 1. - ago / BURST_MS })
}
/// Since when `t` is in one of the spans.
fn since(spans: &[(Ms, Ms)], t: Ms) -> Option<Ms> {
    spans.iter().find(|s| s.0 <= t && t < s.1).map(|s| s.0)
}

impl Replay {
    /// How far the health bar of somebody still reaches, in health, while what was just lost waits and runs out. `team`: whose eyes; what was lost before they saw it is not told. None: its
    /// health is not known.
    pub fn reaches(&self, who: Who, t: f64, team: Option<Team>) -> Option<f64> {
        let (now, all) = self.health_changes(who, t, team)?;
        Some(reaches(now, all.into_iter().map(|l| (l.0, l.2))))
    }
    /// What a building that holds `full` just lost at one blow.
    pub fn burst(&self, who: Who, t: f64, team: Option<Team>, full: i32) -> Option<Burst> {
        burst(full, self.health_changes(who, t, team)?.1)
    }
    /// The health it has, and its last changes.
    fn health_changes(&self, who: Who, t: f64, team: Option<Team>) -> Option<(i32, Vec<Change>)> {
        let ms = t.max(0.) as Ms;
        let from = ms.saturating_sub(LOST_MS).max(team.map_or(Some(0), |x| self.seen_since(who, ms, x))?);
        let mut rows = self.healths(who, from);
        if from / SEGMENT_MS != ms / SEGMENT_MS {
            rows.extend(self.healths(who, ms));
        }
        rows.retain(|r| r.0 <= ms);
        let now = rows.last()?.1;
        Some((now, rows.windows(2).filter(|w| w[1].0 > from).map(|w| (w[0].1, w[1].1, t - f64::from(w[1].0))).collect()))
    }
    /// Every change of its health in the part of the game around `t`.
    fn healths(&self, who: Who, t: Ms) -> Vec<(Ms, i32)> {
        if let Some(rows) = self.building_healths(who) {
            return rows.to_vec();
        }
        let rows = |p: &crate::replay::Part| if (who as usize) < PLAYERS { p.champions.get(who as usize).map(|c| c.hp.to_vec()) } else { p.unit.get(&who).map(|i| p.units[*i][0].to_vec()) };
        self.part(t).and_then(rows).unwrap_or_default()
    }
    /// Since when a team sees somebody without a break, as far as the last part of the game tells; 0: always. None: it doesn't now.
    fn seen_since(&self, who: Who, t: Ms, team: Team) -> Option<Ms> {
        let of = |t: Ms| {
            let p = self.part(t)?;
            if (who as usize) < PLAYERS {
                let own = (who < 5) == (team == Team::Blue);
                return if own { Some(0) } else { since(&p.s.champions.get(who as usize)?.seen, t) };
            }
            let Some(u) = p.unit.get(&who).map(|i| &p.s.units[*i]) else { return self.building_healths(who).map(|_| 0) };
            if u.team == team { Some(0) } else { since(&u.seen[(team == Team::Red) as usize], t) }
        };
        let at = of(t)?;
        let began = t / SEGMENT_MS * SEGMENT_MS;
        Some(if at == began && at > 0 { of(at - 1).unwrap_or(at) } else { at })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_every_hundred_and_fewer_in_a_long_bar() {
        let of = |all| (lines(all).filter(|l| !l.1).count(), lines(all).filter(|l| l.1).count());
        assert_eq!([600, 1000, 2100, 3000, 5000, 9500, 12000].map(of), [(5, 0), (9, 0), (18, 2), (21, 2), (20, 4), (9, 9), (0, 11)]);
        let v: Vec<_> = lines(2000).collect();
        assert_eq!((v[0], v[9], v.len()), ((0.05, false), (0.5, true), 19));
        assert_eq!(lines(1).count(), 0);
    }
    #[test]
    fn lost_health_waits_and_then_runs_out() {
        let at = |ago| reaches(400, [(600, ago)]);
        assert_eq!((at(0.), at(WAITS_MS), at(WAITS_MS + RUNS_MS)), (600., 600., 400.));
        assert!(at(WAITS_MS + RUNS_MS / 2.) == 500. && at(5000.) == 400.);
        // a second blow: the first part runs out, the new one waits
        assert_eq!(reaches(300, [(600, 5000.), (400, 10.)]), 400.);
        // healed: nothing is lost
        assert_eq!(reaches(700, [(600, 0.)]), 700.);
    }
    #[test]
    fn a_turrets_bar_stays_at_the_edge_until_the_turret_is_nearly_out() {
        let of = |top, line| held(top, 1., 7., 720., line);
        assert_eq!([60., 26., 0., -90., -97.].map(|t| of(t, None)), [60., 26., 26., 26., 26.].map(Some));
        assert_eq!([-103., -123., -160.].map(|t| of(t, None)), [20., 0., -37.].map(Some), "then it leaves as fast as the turret");
        // under our own line it stays lower, and never lies on it
        assert_eq!([60., 0., -85., -88.].map(|t| of(t, Some(28.))), [Some(60.), Some(38.), Some(38.), None]);
        assert_eq!(held(0., 1.5, 10.5, 1440., None), Some(39.));
    }
    #[test]
    fn a_great_blow_is_white_at_first() {
        let of = |had, has, ago| burst(1000, [(had, has, ago)]);
        assert_eq!(of(600, 500, 0.), Some(Burst { from: 500, to: 600, white: 1. }));
        assert_eq!(of(600, 500, BURST_MS / 2.).map(|b| b.white), Some(0.5));
        assert_eq!([of(600, 501, 0.), of(600, 500, BURST_MS), of(500, 900, 0.)], [None; 3], "too little, too long ago, healed");
        assert_eq!(burst(1000, [(900, 700, 50.), (700, 680, 10.)]).map(|b| (b.from, b.to)), Some((700, 900)), "a small one after it changes nothing");
    }
    #[test]
    fn bars_grow_with_the_screen_but_never_shrink() {
        let of = |w, h, ratio| (scale([w, h], ratio) * 100.).round();
        assert_eq!([of(2560., 1440., 1.), of(1920., 1080., 1.), of(1280., 720., 1.)], [120., 100., 100.]);
        assert_eq!([of(1280., 720., 2.), of(1280., 1440., 1.), of(640., 360., 1.)], [72., 100., 72.], "a fine screen, a narrow page, a small one");
    }
    #[test]
    fn seen_since_the_span_began() {
        assert_eq!([5, 10, 19, 20].map(|t| since(&[(10, 20)], t)), [None, Some(10), Some(10), None]);
    }
    #[test]
    fn what_was_lost_out_of_sight_is_not_told() {
        use ovr_format::*;
        let mut champions = vec![Champion::default(); 10];
        champions[5].hp = Steps::new([(0, 1000), (5000, 600), (5200, 500)]);
        champions[5].seen = vec![(5100, 9000)];
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &tables, None, None, &[Segment { champions, ..Default::default() }])).unwrap();
        let at = |t, team| r.reaches(5, t, team);
        assert_eq!([at(5150., None), at(5150., Some(Team::Red)), at(5150., Some(Team::Blue))], [Some(1000.), Some(1000.), Some(600.)]);
        assert_eq!((at(5250., Some(Team::Blue)), at(5050., Some(Team::Blue)), at(9000., None)), (Some(600.), None, Some(500.)));
    }
}
