//! Lane badge: play to your jungler's position (overseer-training coach/jgcover.py, jgcover_badge.py).
//!
//! On top of the movement model's second (jungle_track.rs `TrackOut`):
//! - green "Jungle cover: <ours> N s": our jungler within `cover_s` of walking, or within `cover_approach_s` and
//!   coming (`approach_units` closer than 3 s ago);
//! - red "2v3: <ours> N s away, <theirs> unseen": ours over `exposed_s` away, the gank model's risk over `risk`, their jungler
//!   not on the minimap for over `unseen_s` (and alive), and the lane forward: our wave pushing or crashing into
//!   their tower (waves.rs, read within `wave_fresh_s`), or with waves fighting or unread, the player past bot
//!   lane's middle;
//! - nothing otherwise (a seen jungler is the jungle layer's own "near" warning).
//!
//! WTL: "if your jungler is near, it's not a 2v3" (Early game fundamentals: Win 2v2 survive); "if you can get
//! ganked and can't survive, and your jungler is not there to counter gank, drop pressure" (Managing waves
//! around junglers). Replay check over 26 games (red badge): 2.3 shows per 10 min, ~8 s each; their jungler
//! arrives within 15 s in 19 % of its seconds vs 6 % with no badge (14 % when "forward" is the player's spot,
//! as here, instead of the wave).
//!
//! A badge shows after `rise_s` seconds of its state, stays at least `hold_s`, and goes after `fall_s` without it.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::jungle_track::TrackOut;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct BadgeSettings {
    /// our jungler's walking speed (units/s): the 90th percentile of his minimap moves over 26 games
    pub speed: f64,
    pub cover_s: f64,
    pub cover_approach_s: f64,
    pub approach_units: f64,
    pub exposed_s: f64,
    /// the gank model's held risk for red: its own level, not the warning's (tuned on Overseer's detections over
    /// 22 games, overseer-training coach/jgcover_badge_live.py: their jungler arrives within 15 s in 15 % of red
    /// seconds vs 6 % with no badge, 1.4 shows per 10 min; the warning's 0.24 gives 11 %, 1.0 per 10 min)
    pub risk: f64,
    pub unseen_s: f64,
    /// x + y in our frame past which the player stands forward (bot lane's middle is 15000)
    pub forward: f64,
    /// a wave state older than this (game s) is not used
    pub wave_fresh_s: f64,
    pub rise_s: u32,
    pub hold_s: u32,
    pub fall_s: u32,
}

impl Default for BadgeSettings {
    fn default() -> Self {
        Self {
            speed: 485.0,
            cover_s: 8.0,
            cover_approach_s: 13.0,
            approach_units: 600.0,
            exposed_s: 15.0,
            risk: 0.15,
            unseen_s: 1.0,
            forward: 15000.0,
            wave_fresh_s: 3.0,
            rise_s: 2,
            hold_s: 4,
            fall_s: 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeKind {
    Cover,
    TwoVThree,
}

impl BadgeKind {
    pub fn color(self) -> &'static str {
        match self {
            BadgeKind::Cover => "#30a46c",
            BadgeKind::TwoVThree => "#e5484d",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            BadgeKind::Cover => "cover",
            BadgeKind::TwoVThree => "2v3",
        }
    }
}

/// The badge shown this second, with our jungler's walking time (None: not on the minimap).
#[derive(Clone, Debug, PartialEq)]
pub struct Badge {
    pub kind: BadgeKind,
    pub eta: Option<f64>,
}

impl Badge {
    pub fn text(&self, ours: &str, theirs: &str) -> String {
        let eta = self.eta.map_or("?".to_string(), |e| format!("{e:.0}"));
        match self.kind {
            BadgeKind::Cover => format!("Jungle cover: {ours} {eta} s"),
            BadgeKind::TwoVThree => format!("2v3: {ours} {eta} s away, {theirs} unseen"),
        }
    }
}

pub struct LaneBadge {
    pub settings: BadgeSettings,
    /// (game s, walking distance to our jungler)
    hist: VecDeque<(f64, f64)>,
    cand: Option<BadgeKind>,
    cand_n: u32,
    cur: Option<BadgeKind>,
    since: u32,
    off_n: u32,
}

impl LaneBadge {
    pub fn new(settings: BadgeSettings) -> Self {
        Self {
            settings,
            hist: VecDeque::new(),
            cand: None,
            cand_n: 0,
            cur: None,
            since: 0,
            off_n: 0,
        }
    }

    /// The raw state of one model second.
    fn raw(
        &mut self,
        o: &TrackOut,
        wave: Option<(i64, usize)>,
    ) -> (Option<BadgeKind>, Option<f64>) {
        let st = self.settings;
        while self
            .hist
            .front()
            .is_some_and(|h| o.t - h.0 > 3.0 || h.0 > o.t)
        {
            self.hist.pop_front();
        }
        let eta = o.my_jg_walk.map(|d| d / st.speed);
        // 3 s ago: the oldest kept distance at least 3 s old
        let approach = match (o.my_jg_walk, self.hist.front()) {
            (Some(d), Some(&(t0, d0))) if o.t - t0 >= 3.0 => d0 - d > st.approach_units,
            _ => false,
        };
        if let Some(d) = o.my_jg_walk {
            self.hist.push_back((o.t, d));
        }
        let e = eta.unwrap_or(99.0);
        if e <= st.cover_s || (approach && e <= st.cover_approach_s) {
            return (Some(BadgeKind::Cover), eta);
        }
        let spot = o.me.0 + o.me.1 > st.forward;
        // waves.rs STATES: 0 crash_enemy, 2 push_ally = our wave forward; 1 crash_own, 3 push_enemy = back
        let forward = match wave.filter(|(s, _)| (o.t - *s as f64).abs() <= st.wave_fresh_s) {
            Some((_, 0 | 2)) => true,
            Some((_, 1 | 3)) => false,
            _ => spot,
        };
        if e > st.exposed_s && o.held >= st.risk && !o.dead && o.sage > st.unseen_s && forward {
            return (Some(BadgeKind::TwoVThree), eta);
        }
        (None, eta)
    }

    /// One model second in, with the newest wave state (game s, waves::STATES index) if any; the badge to show.
    pub fn step(&mut self, o: &TrackOut, wave: Option<(i64, usize)>) -> Option<Badge> {
        let st = self.settings;
        let (r, eta) = self.raw(o, wave);
        if r == self.cand {
            self.cand_n += 1;
        } else {
            self.cand = r;
            self.cand_n = 1;
        }
        match self.cur {
            None => {
                if r.is_some() && self.cand_n >= st.rise_s {
                    self.cur = r;
                    self.since = 0;
                    self.off_n = 0;
                }
            }
            Some(cur) => {
                self.since += 1;
                self.off_n = if r != Some(cur) { self.off_n + 1 } else { 0 };
                if self.since >= st.hold_s && self.off_n >= st.fall_s {
                    self.cur = if r.is_some() && self.cand_n >= st.rise_s {
                        r
                    } else {
                        None
                    };
                    self.since = 0;
                    self.off_n = 0;
                }
            }
        }
        self.cur.map(|kind| Badge { kind, eta })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(t: f64, d: Option<f64>, warn: bool, sage: f64, me: (f64, f64)) -> TrackOut {
        TrackOut {
            t,
            risk: 0.0,
            held: if warn { 0.5 } else { 0.0 },
            warn,
            heat: vec![],
            x: vec![],
            dead: false,
            me,
            my_jg_walk: d,
            sage,
        }
    }

    #[test]
    fn cover_shows_after_two_seconds_and_holds() {
        let mut b = LaneBadge::new(BadgeSettings::default());
        let fwd = (13000.0, 3000.0);
        assert_eq!(
            b.step(&out(100.0, Some(2000.0), false, 999.0, fwd), None),
            None
        );
        let s = b
            .step(&out(101.0, Some(2000.0), false, 999.0, fwd), None)
            .unwrap();
        assert_eq!(s.kind, BadgeKind::Cover);
        assert_eq!(s.text("Lee Sin", "Ekko"), "Jungle cover: Lee Sin 4 s");
        // he walks off: the badge stays for its hold, then goes after 3 s without cover
        for k in 0..3 {
            assert!(b
                .step(
                    &out(102.0 + k as f64, Some(12000.0), false, 999.0, fwd),
                    None
                )
                .is_some());
        }
        assert_eq!(
            b.step(&out(105.0, Some(12000.0), false, 999.0, fwd), None),
            None
        );
    }

    #[test]
    fn two_v_three_needs_the_warning_forward_and_unseen() {
        let mut b = LaneBadge::new(BadgeSettings::default());
        let fwd = (13000.0, 3000.0);
        let back = (8000.0, 1000.0);
        for k in 0..4 {
            assert_eq!(
                b.step(
                    &out(200.0 + k as f64, Some(12000.0), true, 999.0, back),
                    None
                ),
                None
            );
        }
        for k in 0..4 {
            assert_eq!(
                b.step(&out(210.0 + k as f64, Some(12000.0), true, 0.5, fwd), None),
                None
            );
        }
        b.step(&out(220.0, Some(12000.0), true, 30.0, fwd), None);
        let s = b
            .step(&out(221.0, Some(12000.0), true, 31.0, fwd), None)
            .unwrap();
        assert_eq!(s.kind, BadgeKind::TwoVThree);
        assert_eq!(
            s.text("Lee Sin", "Ekko"),
            "2v3: Lee Sin 25 s away, Ekko unseen"
        );
    }

    #[test]
    fn the_wave_decides_forward_when_read() {
        let mut b = LaneBadge::new(BadgeSettings::default());
        let back = (8000.0, 1000.0);
        // the player stands back, but our wave pushes: red
        b.step(&out(400.0, Some(12000.0), true, 30.0, back), Some((400, 2)));
        let s = b.step(&out(401.0, Some(12000.0), true, 31.0, back), Some((401, 2)));
        assert_eq!(s.map(|s| s.kind), Some(BadgeKind::TwoVThree));
        // the player stands forward, but their wave pushes to us (a stale read is ignored)
        let mut b = LaneBadge::new(BadgeSettings::default());
        let fwd = (13000.0, 3000.0);
        b.step(&out(500.0, Some(12000.0), true, 30.0, fwd), Some((500, 3)));
        assert_eq!(
            b.step(&out(501.0, Some(12000.0), true, 31.0, fwd), Some((501, 3))),
            None
        );
        b.step(&out(510.0, Some(12000.0), true, 40.0, fwd), Some((501, 3)));
        assert!(b
            .step(&out(511.0, Some(12000.0), true, 41.0, fwd), Some((501, 3)))
            .is_some());
    }

    #[test]
    fn a_jungler_walking_in_counts_as_cover_sooner() {
        let mut b = LaneBadge::new(BadgeSettings::default());
        let fwd = (13000.0, 3000.0);
        let mut last = None;
        for (k, d) in [8000.0, 7500.0, 7000.0, 6000.0, 5800.0, 5600.0]
            .iter()
            .enumerate()
        {
            last = b.step(&out(300.0 + k as f64, Some(*d), false, 999.0, fwd), None);
        }
        // 5600 units = 11.5 s: not cover by distance alone, but he came 1400 closer in 3 s
        assert_eq!(last.map(|s| s.kind), Some(BadgeKind::Cover));
    }
}
