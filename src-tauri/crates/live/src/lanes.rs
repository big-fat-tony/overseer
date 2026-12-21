//! Lane turns from the screen (overseer-training coach/turn_model.py, the video form): in a 2v2 lane
//! each side takes turns; whose turn it is follows from the four laners' levels and HP and the
//! matchup. A logistic model fitted on his clean 2v2 all-ins (25 games, the opener's view: did the
//! side that went in win?) gives P(we win | we go in) and P(they win | they go in); either one past
//! `hi` makes it that side's turn.
//!
//! HP is each laner's health bar when last seen (`stale_s` unseen: full again, he recalled or
//! regenerated), levels come from the game's level source, the matchup from pick_knowledge.json
//! (his champion vs their ADC). Spell cooldowns are not in it yet: enemy casts are not read from the
//! screen, and without them the model with goals is no better on video (coach/video_bars.py).
//!
//! Out: one warning flag per analysed frame while it is a side's turn ("your_turn" / "their_turn").

use std::collections::HashMap;

use serde_json::Value;

use super::abilities::LevelSource;
use super::livecore::Lane;

/// turn_model.py's level + HP + matchup fit on his all-ins and 28 other players' games (430 clean 2v2 all-ins).
/// Each of his games held out in turn: AUC 0.665 on his 199 all-ins (0.653 trained on his alone), p >= 0.62 won 72%.
#[derive(Clone, Copy, Debug)]
pub struct TurnSettings {
    /// per level of the summed lane-level difference
    pub w_level: f64,
    /// per unit of the summed HP-fraction difference
    pub w_hp: f64,
    /// per 30 points of pick_knowledge's matchup score
    pub w_matchup: f64,
    /// the opener's edge (the data is symmetric: this is going in first)
    pub bias: f64,
    /// a side's turn from this win chance on
    pub hi: f64,
    /// a laner unseen this long counts as full HP again
    pub stale_s: f64,
    /// only in the lane phase (game seconds)
    pub from_s: f64,
    pub until_s: f64,
    /// only while an enemy laner was seen this recently
    pub seen_s: f64,
    /// the model's input is smoothed over about this long, so one bar misread or a single hit
    /// doesn't flip the call for a moment (a 45 s check flipped for 2 s without it)
    pub smooth_s: f64,
}

impl Default for TurnSettings {
    fn default() -> Self {
        Self {
            w_level: 0.503,
            w_hp: 0.437,
            w_matchup: 0.230,
            bias: 0.439,
            hi: 0.62,
            stale_s: 10.0,
            from_s: 90.0,
            until_s: 840.0,
            seen_s: 3.0,
            smooth_s: 1.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Ours,
    Theirs,
}

/// The call at one moment: whose turn, and that side's chance to win an all-in it starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call {
    pub side: Side,
    pub p: f64,
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// pick_knowledge.json's score for `me` against `them` (0 when it has none).
pub fn matchup(pk: &Value, me: &str, them: &str) -> f64 {
    let (me, them) = (norm(me), norm(them));
    pk["champions"]
        .as_object()
        .and_then(|cs| cs.iter().find(|(k, _)| norm(k) == me))
        .and_then(|(_, row)| row["vs"].as_object())
        .and_then(|vs| vs.iter().find(|(k, _)| norm(k) == them))
        .and_then(|(_, v)| v.as_f64())
        .unwrap_or(0.0)
}

/// the shortest fill read as HP (hb.py: bw < 32 of 126 px at 1440p)
pub const MIN_READ: f64 = 0.25;

const PICK_KNOWLEDGE: &str =
    include_str!("../../../src/application/features/auto_pick_ban/pick_knowledge.json");

pub struct LaneTurn {
    pub cfg: TurnSettings,
    us: [String; 2],
    them: [String; 2],
    matchup: f64,
    /// champion -> (HP fraction, game second) when its bar was last read
    hp: HashMap<String, (f64, f64)>,
    /// the smoothed model input and the game second it was last updated
    smoothed: Option<(f64, f64)>,
}

impl LaneTurn {
    /// None without a full 2v2 lane (both supports known).
    pub fn new(lane: &Lane) -> Option<Self> {
        let pk: Value = serde_json::from_str(PICK_KNOWLEDGE).unwrap_or(Value::Null);
        Self::with(lane, &pk, TurnSettings::default())
    }

    pub fn with(lane: &Lane, pk: &Value, cfg: TurnSettings) -> Option<Self> {
        let us = [lane.player.clone(), lane.support.clone()?];
        let them = [lane.enemy_adc.clone()?, lane.enemy_sup.clone()?];
        let matchup = matchup(pk, &us[0], &them[0]);
        Some(Self {
            cfg,
            us,
            them,
            matchup,
            hp: HashMap::new(),
            smoothed: None,
        })
    }

    /// A laner's bar read at game second `t`. A fill under `MIN_READ` is not taken (hb.py's rule:
    /// short fills are mostly false hits; on a 45 s check they read 8-20% on full-HP laners and
    /// flipped the call): the last good read stands.
    pub fn see(&mut self, champ: &str, hp: f64, t: f64) {
        if hp < MIN_READ {
            return;
        }
        if self.us.iter().chain(&self.them).any(|c| c == champ) {
            self.hp.insert(champ.to_string(), (hp.clamp(0.0, 1.0), t));
        }
    }

    fn hp_now(&self, champ: &str, t: f64) -> f64 {
        match self.hp.get(champ) {
            Some(&(h, seen)) if t - seen <= self.cfg.stale_s => h,
            _ => 1.0,
        }
    }

    /// Whose turn it is at game second `t`, if anyone's. Called once per analysed frame, in time
    /// order: it smooths the model input over `smooth_s`.
    pub fn call(&mut self, t: f64, levels: &dyn LevelSource) -> Option<Call> {
        let c = self.cfg;
        if t < c.from_s || t > c.until_s {
            self.smoothed = None;
            return None;
        }
        let near = self
            .them
            .iter()
            .any(|e| self.hp.get(e).is_some_and(|&(_, s)| t - s <= c.seen_s));
        if !near {
            self.smoothed = None;
            return None;
        }
        let lvl = |cs: &[String; 2]| cs.iter().map(|x| levels.level(x, t) as f64).sum::<f64>();
        let hp = |cs: &[String; 2]| cs.iter().map(|x| self.hp_now(x, t)).sum::<f64>();
        let x = c.w_level * (lvl(&self.us) - lvl(&self.them))
            + c.w_hp * (hp(&self.us) - hp(&self.them))
            + c.w_matchup * self.matchup / 30.0;
        let x = match self.smoothed {
            Some((xs, ts)) if t >= ts && t - ts <= c.seen_s => {
                xs + (x - xs) * ((t - ts) / c.smooth_s.max(1e-6)).min(1.0)
            }
            _ => x,
        };
        self.smoothed = Some((x, t));
        let sig = |z: f64| 1.0 / (1.0 + (-z).exp());
        let (ours, theirs) = (sig(c.bias + x), sig(c.bias - x));
        if ours >= c.hi {
            Some(Call {
                side: Side::Ours,
                p: ours,
            })
        } else if theirs >= c.hi {
            Some(Call {
                side: Side::Theirs,
                p: theirs,
            })
        } else {
            None
        }
    }
}

/// The warning for a call: type and text. Spans are one per text, so the text names a band of the
/// win chance (62-70, 70-80, 80+: his all-ins at p >= 0.62 won 79%), not the changing percentage.
pub fn flag_text(c: Call) -> (&'static str, String) {
    let band = if c.p >= 0.8 {
        "80%+"
    } else if c.p >= 0.7 {
        "70-80%"
    } else {
        "62-70%"
    };
    match c.side {
        Side::Ours => ("your_turn", format!("Your turn: an all-in wins {band}")),
        Side::Theirs => (
            "their_turn",
            format!("Their turn: their all-in wins {band}, hold back"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Lv(HashMap<&'static str, i64>);

    impl LevelSource for Lv {
        fn level(&self, champ: &str, _t: f64) -> i64 {
            self.0.get(champ).copied().unwrap_or(1)
        }
    }

    fn lane() -> Lane {
        crate::livecore::lane_of(
            &json!({"champion": "Ashe", "position": "BOTTOM", "gameStartS": 0.0,
            "allies": [{"champion": "Ashe", "position": "BOTTOM"}, {"champion": "Braum", "position": "UTILITY"}],
            "enemies": [{"champion": "Caitlyn", "position": "BOTTOM"}, {"champion": "Thresh", "position": "UTILITY"}]}),
        )
    }

    fn levels(us: i64, them: i64) -> Lv {
        Lv(HashMap::from([
            ("Ashe", us),
            ("Braum", us),
            ("Caitlyn", them),
            ("Thresh", them),
        ]))
    }

    #[test]
    fn matchup_reads_pick_knowledge_by_loose_name() {
        let pk = json!({"champions": {"Miss Fortune": {"vs": {"Kai'Sa": 30}}}});
        assert_eq!(matchup(&pk, "MissFortune", "Kaisa"), 30.0);
        assert_eq!(matchup(&pk, "MissFortune", "Jinx"), 0.0);
        // the file the app ships parses
        let real: Value = serde_json::from_str(PICK_KNOWLEDGE).unwrap();
        assert!(real["champions"].is_object());
    }

    #[test]
    fn levels_and_hp_decide_whose_turn() {
        // each case a fresh lane (the call smooths over time)
        let at = |us_hp: f64, lv: Lv| {
            let mut lt = LaneTurn::with(&lane(), &json!({}), TurnSettings::default()).unwrap();
            for c in ["Caitlyn", "Thresh"] {
                lt.see(c, 1.0, 200.0);
            }
            for c in ["Ashe", "Braum"] {
                lt.see(c, us_hp, 200.0);
            }
            lt.call(200.0, &lv)
        };
        // even: the opener's edge alone (59%) is no one's turn
        assert_eq!(at(1.0, levels(3, 3)), None);
        // a level up on both: ours
        let c = at(1.0, levels(4, 3)).unwrap();
        assert_eq!(c.side, Side::Ours);
        assert!(c.p > 0.75);
        // they are a level up each and we are half HP: theirs
        assert_eq!(at(0.5, levels(3, 4)).unwrap().side, Side::Theirs);
    }

    #[test]
    fn stale_hp_is_full_and_no_call_without_the_enemy_in_view() {
        let mut lt = LaneTurn::with(&lane(), &json!({}), TurnSettings::default()).unwrap();
        lt.see("Caitlyn", 0.3, 100.0);
        lt.see("Thresh", 0.3, 100.0);
        assert_eq!(lt.call(101.0, &levels(3, 3)).unwrap().side, Side::Ours);
        // not seen for 3 s: no call
        assert_eq!(lt.call(104.0, &levels(3, 3)), None);
        // seen again, the low bars long stale: back to full, even
        lt.see("Ashe", 1.0, 120.0);
        lt.hp.insert("Thresh".into(), (0.3, 100.0));
        lt.see("Caitlyn", 1.0, 120.0);
        assert_eq!(lt.call(120.0, &levels(3, 3)), None);
        // lane phase only
        assert_eq!(lt.call(60.0, &levels(9, 1)), None);
    }

    #[test]
    fn one_odd_frame_does_not_flip_the_call() {
        let mut lt = LaneTurn::with(&lane(), &json!({}), TurnSettings::default()).unwrap();
        for c in ["Ashe", "Braum", "Caitlyn", "Thresh"] {
            lt.see(c, 1.0, 200.0);
        }
        assert_eq!(lt.call(200.0, &levels(4, 3)).unwrap().side, Side::Ours);
        // a fill under MIN_READ is not taken
        lt.see("Ashe", 0.1, 200.05);
        assert_eq!(lt.hp["Ashe"].0, 1.0);
        // one frame of theirs (we are low, they are up a level): still ours
        let low = |lt: &mut LaneTurn, t: f64| {
            lt.see("Ashe", 0.3, t);
            lt.see("Braum", 0.3, t);
            lt.see("Caitlyn", 1.0, t);
        };
        low(&mut lt, 200.1);
        assert_eq!(lt.call(200.1, &levels(3, 4)).unwrap().side, Side::Ours);
        // held for a few seconds: theirs
        for k in 2..=40 {
            let t = 200.0 + k as f64 * 0.1;
            low(&mut lt, t);
            let _ = lt.call(t, &levels(3, 4));
        }
        low(&mut lt, 204.1);
        assert_eq!(lt.call(204.1, &levels(3, 4)).unwrap().side, Side::Theirs);
    }

    #[test]
    fn flag_text_changes_only_between_bands() {
        let t = |p| {
            flag_text(Call {
                side: Side::Ours,
                p,
            })
            .1
        };
        assert_eq!(t(0.71), t(0.79));
        assert_ne!(t(0.69), t(0.71));
        assert_eq!(
            flag_text(Call {
                side: Side::Theirs,
                p: 0.9
            })
            .0,
            "their_turn"
        );
    }

    #[test]
    fn no_turns_without_a_full_lane() {
        let solo = crate::livecore::lane_of(&json!({"champion": "Ashe", "position": "BOTTOM",
            "allies": [{"champion": "Ashe", "position": "BOTTOM"}], "enemies": []}));
        assert!(LaneTurn::with(&solo, &json!({}), TurnSettings::default()).is_none());
    }
}
