//! Triangle state in the 2v2 lane, from the screen (overseer-training coach/spacing.py, the replay
//! detector, and coach/video_spacing.py, its video form). The WTL triangle: in a 2v2 lane he and
//! his support stand so that at most one enemy can hit him while both of them can hit his target
//! ("one ... can hit me, but we have two that can hit my target").
//!
//! Each analysed frame, from the named laners' ground positions (camera.rs) and ranges:
//! - an enemy *threatens* him when he is within its auto reach (range + hitbox) plus one step, or
//!   within the range of one of its key abilities that is up (abilities.rs);
//! - his support threatens an enemy the same way (auto + step, or a key ability that is up);
//! - `good`: at most one enemy threatens him and both he (auto + step) and his support reach his
//!   target; `one_v_two`: both enemies threaten him and his support reaches neither; `alone`: one
//!   does and his support reaches neither; `sup_away`: his support is over 1800 units away.
//!   A support off screen counts as out of reach (the screen is ~2900 units wide).
//!
//! Scored against the replay over his 24 games, the video form agrees with the replay on 70% of
//! engaged lane samples. Out: a warning flag once `one_v_two`, `alone` or `sup_away` has held for
//! `hold_s` (the replay detector's shortest moment, 0.7 s).

use super::abilities::KeyState;
use super::livecore::{Champ, Lane, HITBOX};

#[derive(Clone, Copy, Debug)]
pub struct SpacingSettings {
    /// one step (units) added to auto reach: a laner can walk this far into reach in a moment
    pub step: f64,
    /// his support farther than this is away (walking back, roaming)
    pub sup_away: f64,
    /// a state is flagged once it held this long (game seconds)
    pub hold_s: f64,
    /// only in the lane phase (game seconds)
    pub from_s: f64,
    pub until_s: f64,
}

impl Default for SpacingSettings {
    fn default() -> Self {
        Self {
            step: 150.0,
            sup_away: 1800.0,
            hold_s: 0.7,
            from_s: 90.0,
            until_s: 840.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Good,
    OneVTwo,
    Alone,
    SupAway,
    Neutral,
}

/// One frame's triangle: the state, the enemies that threaten him and his target.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub state: State,
    pub threats: Vec<String>,
    pub target: Option<String>,
}

fn dist(a: &Champ, b: &Champ) -> f64 {
    (a.ground[0] - b.ground[0]).hypot(a.ground[1] - b.ground[1])
}

/// The longest key-ability reach of `name` among its abilities that are up (0 without one).
fn spell_reach(ab: &[(String, Vec<KeyState>)], name: &str) -> f64 {
    ab.iter()
        .find(|(c, _)| c == name)
        .map(|(_, ks)| {
            ks.iter()
                .filter(|k| k.status == "up" && k.range > 0.0 && k.range <= 1500.0)
                .map(|k| k.range + HITBOX)
                .fold(0.0, f64::max)
        })
        .unwrap_or(0.0)
}

/// This frame's triangle, None when he is not engaged (no enemy laner threatens him and he can't
/// reach one with a step) or is not on screen.
pub fn read(
    dets: &[Champ],
    lane: &Lane,
    ab: &[(String, Vec<KeyState>)],
    cfg: &SpacingSettings,
) -> Option<Read> {
    let by = |n: &str| dets.iter().find(|d| d.sure && d.name == n);
    let p = dets.iter().find(|d| d.name == lane.player)?;
    let sup = lane.support.as_deref().and_then(by);
    let theirs: Vec<&Champ> = [&lane.enemy_adc, &lane.enemy_sup]
        .into_iter()
        .filter_map(|n| n.as_deref().and_then(by))
        .collect();
    if theirs.is_empty() {
        return None;
    }
    let auto = |x: &Champ| x.range as f64 + HITBOX;
    let threat = |x: &Champ| (auto(x) + cfg.step).max(spell_reach(ab, &x.name));
    let my_r = auto(p);
    let threats: Vec<&Champ> = theirs
        .iter()
        .copied()
        .filter(|e| dist(e, p) <= threat(e))
        .collect();
    let i_reach = theirs.iter().any(|e| dist(p, e) <= my_r + cfg.step);
    if threats.is_empty() && !i_reach {
        return None;
    }
    let names = |v: &[&Champ]| v.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
    let target = theirs
        .iter()
        .copied()
        .min_by(|a, b| (dist(p, a) - my_r).total_cmp(&(dist(p, b) - my_r)));
    let mk = |state| Read {
        state,
        threats: names(&threats),
        target: target.map(|t| t.name.clone()),
    };
    if let Some(s) = sup {
        if dist(s, p) > cfg.sup_away {
            return Some(mk(State::SupAway));
        }
    }
    let sup_reaches = |e: &Champ| sup.is_some_and(|s| dist(s, e) <= threat(s));
    let sup_any = theirs.iter().any(|e| sup_reaches(e));
    let t = target?;
    let ours = (dist(p, t) <= my_r + cfg.step) as u8 + sup_reaches(t) as u8;
    let state = if threats.len() <= 1 && ours == 2 {
        State::Good
    } else if threats.len() == 2 && !sup_any {
        State::OneVTwo
    } else if !threats.is_empty() && !sup_any {
        State::Alone
    } else {
        State::Neutral
    };
    Some(mk(state))
}

/// Flags a bad triangle once it held `hold_s`.
pub struct Spacing {
    pub cfg: SpacingSettings,
    lane: Lane,
    /// the current state and the game second it started
    run: Option<(State, f64)>,
}

impl Spacing {
    /// None without a full 2v2 lane (both supports known).
    pub fn new(lane: &Lane) -> Option<Self> {
        Self::with(lane, SpacingSettings::default())
    }

    pub fn with(lane: &Lane, cfg: SpacingSettings) -> Option<Self> {
        lane.support.as_ref()?;
        lane.enemy_adc.as_ref()?;
        lane.enemy_sup.as_ref()?;
        Some(Self {
            cfg,
            lane: lane.clone(),
            run: None,
        })
    }

    /// The warning for game second `t` (type, text), if a bad triangle has held long enough.
    /// Called once per analysed frame, in time order.
    pub fn flag(
        &mut self,
        t: f64,
        dets: &[Champ],
        ab: &[(String, Vec<KeyState>)],
    ) -> Option<(&'static str, String)> {
        let c = self.cfg;
        let r = if t < c.from_s || t > c.until_s {
            None
        } else {
            read(dets, &self.lane, ab, &c)
        };
        let Some(r) = r else {
            self.run = None;
            return None;
        };
        let since = match self.run {
            Some((s, t0)) if s == r.state && t >= t0 => t0,
            _ => t,
        };
        self.run = Some((r.state, since));
        if t - since < c.hold_s {
            return None;
        }
        let sup = self.lane.support.clone().unwrap_or_default();
        match r.state {
            State::OneVTwo => Some((
                "spacing_1v2",
                format!(
                    "1v2: {} both reach you, {sup} reaches neither",
                    r.threats.join(" + ")
                ),
            )),
            State::Alone => Some((
                "spacing_alone",
                format!(
                    "Alone: {} reaches you, {sup} can't reach them",
                    r.threats.join(" + ")
                ),
            )),
            State::SupAway if !r.threats.is_empty() => Some((
                "spacing_sup_away",
                format!("{} reaches you, {sup} is far away", r.threats.join(" + ")),
            )),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hb::Team;
    use serde_json::json;

    fn lane() -> Lane {
        crate::livecore::lane_of(
            &json!({"champion": "Ashe", "position": "BOTTOM", "gameStartS": 0.0,
            "allies": [{"champion": "Ashe", "position": "BOTTOM"}, {"champion": "Braum", "position": "UTILITY"}],
            "enemies": [{"champion": "Caitlyn", "position": "BOTTOM"}, {"champion": "Thresh", "position": "UTILITY"}]}),
        )
    }

    fn champ(name: &str, team: Team, x: f64, y: f64, range: i64) -> Champ {
        Champ {
            id: -1,
            team,
            bbox: [0.0; 4],
            feet: (0.0, 0.0),
            ground: [x, y],
            name: name.into(),
            sure: true,
            range,
            vel: None,
        }
    }

    fn cfg() -> SpacingSettings {
        SpacingSettings::default()
    }

    #[test]
    fn good_one_threat_both_reach_the_target() {
        // Ashe at 0, Braum beside her; Caitlyn 700 away (reaches Ashe: 650+65+150), Thresh far
        let d = [
            champ("Ashe", Team::Me, 0.0, 0.0, 600),
            champ("Braum", Team::Ally, 300.0, 0.0, 125),
            champ("Caitlyn", Team::Enemy, 700.0, 0.0, 650),
            champ("Thresh", Team::Enemy, 0.0, 2000.0, 450),
        ];
        let r = read(&d, &lane(), &[], &cfg()).unwrap();
        // Braum: 125+65+150 = 340 >= 400? no -> his support does not reach: alone
        assert_eq!(r.state, State::Alone);
        let mut d2 = d.clone();
        d2[1].ground = [450.0, 0.0];
        assert_eq!(read(&d2, &lane(), &[], &cfg()).unwrap().state, State::Good);
    }

    #[test]
    fn one_v_two_and_spells_count_while_up() {
        let d = [
            champ("Ashe", Team::Me, 0.0, 0.0, 600),
            champ("Braum", Team::Ally, -900.0, 0.0, 125),
            champ("Caitlyn", Team::Enemy, 700.0, 0.0, 650),
            champ("Thresh", Team::Enemy, 900.0, 300.0, 450),
        ];
        // Thresh at ~949: auto 450+65+150 = 665, out of reach without a spell
        assert_eq!(read(&d, &lane(), &[], &cfg()).unwrap().state, State::Alone);
        let q = KeyState {
            key: "Q".into(),
            status: "up".into(),
            range: 1100.0,
            ..Default::default()
        };
        let ab = vec![("Thresh".to_string(), vec![q.clone()])];
        let r = read(&d, &lane(), &ab, &cfg()).unwrap();
        assert_eq!(r.state, State::OneVTwo);
        assert_eq!(r.threats, vec!["Caitlyn", "Thresh"]);
        // the hook on cooldown: Thresh does not threaten
        let ab = vec![(
            "Thresh".to_string(),
            vec![KeyState {
                status: "cooldown".into(),
                ..q
            }],
        )];
        assert_eq!(read(&d, &lane(), &ab, &cfg()).unwrap().state, State::Alone);
    }

    #[test]
    fn support_far_or_off_screen() {
        let mut d = vec![
            champ("Ashe", Team::Me, 0.0, 0.0, 600),
            champ("Braum", Team::Ally, -2500.0, 0.0, 125),
            champ("Caitlyn", Team::Enemy, 700.0, 0.0, 650),
        ];
        assert_eq!(
            read(&d, &lane(), &[], &cfg()).unwrap().state,
            State::SupAway
        );
        // off screen: out of reach, not away
        d.remove(1);
        assert_eq!(read(&d, &lane(), &[], &cfg()).unwrap().state, State::Alone);
        // not engaged: no read
        d[1].ground = [3000.0, 0.0];
        assert_eq!(read(&d, &lane(), &[], &cfg()), None);
    }

    #[test]
    fn flag_only_after_the_state_held() {
        let mut sp = Spacing::new(&lane()).unwrap();
        let d = [
            champ("Ashe", Team::Me, 0.0, 0.0, 600),
            champ("Caitlyn", Team::Enemy, 700.0, 0.0, 650),
        ];
        assert_eq!(sp.flag(200.0, &d, &[]), None);
        assert_eq!(sp.flag(200.5, &d, &[]), None);
        let (kind, text) = sp.flag(200.8, &d, &[]).unwrap();
        assert_eq!(kind, "spacing_alone");
        assert!(text.contains("Caitlyn") && text.contains("Braum"));
        // out of the lane phase: nothing
        assert_eq!(sp.flag(900.0, &d, &[]), None);
    }

    #[test]
    fn no_spacing_without_a_full_lane() {
        let solo = crate::livecore::lane_of(&json!({"champion": "Ashe", "position": "BOTTOM",
            "allies": [{"champion": "Ashe", "position": "BOTTOM"}], "enemies": []}));
        assert!(Spacing::new(&solo).is_none());
    }
}
