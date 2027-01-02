//! What the player chose: kept as one line of words.
use crate::book::{Shot, PLAYED};
use crate::farm;
use crate::lane::{five, one, shuffled, Lane, LANES};
use crate::game::{Mode, Settings, LEVELS};
use crate::manner::Style;
use ovr_scene::Timings;

/// Units a second: without boots, with boots, with the fast ones.
pub const SPEEDS: [(f64, &str); 3] = [(330., "No boots"), (355., "Boots"), (380., "Upgraded boots")];

/// How loud it is, next to [`volume`].
pub const LOUD: [(f64, &str); 4] = [(0., "Off"), (0.5, "Quiet"), (1., "Normal"), (2., "Loud")];
/// The volume (0 to 1) that the trainer begins with. `game`: the game's own, if known.
/// The trainer has its own switch, so a game that is muted or hardly heard does not make it silent.
pub fn volume(game: Option<f64>) -> f64 {
    const USUAL: f64 = 0.3;
    const LEAST: f64 = 0.15;
    game.filter(|v| *v > 0.).map_or(USUAL, |v| v.clamp(LEAST, 1.))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    /// Last hitting, not dodging.
    pub farm: bool,
    pub survive: bool,
    pub lane: Lane,
    /// Of a practice without an end.
    pub level: u32,
    /// Data Dragon's id.
    pub me: String,
    /// Which of [`SPEEDS`].
    pub speed: usize,
    /// Who shoots; empty: five thrown ones.
    pub foes: Vec<String>,
    /// Who harasses while the player last hits; None: a thrown one.
    pub against: Option<String>,
    /// The rank that the enemy plays like while last hitting without an end.
    pub step: u32,
    /// And whether it is one of those who attack a lot.
    pub style: Style,
    /// Shows how long the enemy's spells still take, while last hitting.
    pub cooldowns: bool,
    /// Shows where a shot will go. Not as in the game.
    pub ways: bool,
    pub locked: bool,
    /// Which of [`LOUD`].
    pub sound: usize,
    /// Champions played in another skin than the usual one, and its number.
    pub skins: Vec<(String, u32)>,
}
impl Default for Setup {
    fn default() -> Setup {
        Setup { farm: false, survive: true, against: None, step: 2, style: Style::Typical, lane: Lane::Mid, level: 3, me: "Ashe".into(), speed: 1, foes: vec![], cooldowns: true, ways: false, locked: true, sound: 2, skins: vec![] }
    }
}
impl Setup {
    pub fn words(&self) -> String {
        let flag = |b: bool| u8::from(b);
        let lane = LANES.iter().position(|l| l.0 == self.lane).unwrap_or(0);
        let Setup { level, me, speed, sound, step, style, .. } = self;
        let skins: Vec<String> = self.skins.iter().map(|(c, n)| format!("{c}:{n}")).collect();
        let last_hit = format!("farm={} step={step} aggressive={} against={}", flag(self.farm), flag(*style == Style::Aggressive), self.against.as_deref().unwrap_or(""));
        format!("{last_hit} survive={} lane={lane} level={level} me={me} speed={speed} foes={} cooldowns={} ways={} locked={} sound={sound} skins={}", flag(self.survive), self.foes.join(","), flag(self.cooldowns), flag(self.ways), flag(self.locked), skins.join(","))
    }
    /// What cannot be read stays as usual.
    pub fn parse(s: &str) -> Setup {
        let mut x = Setup::default();
        for (k, v) in s.split(' ').filter_map(|p| p.split_once('=')) {
            let n = v.parse::<u32>().ok();
            let flag = |was: bool| n.map_or(was, |n| n == 1);
            match k {
                "farm" => x.farm = flag(x.farm),
                "step" => x.step = n.unwrap_or(x.step).clamp(1, crate::manner::LEVELS),
                "aggressive" => x.style = if flag(false) { Style::Aggressive } else { Style::Typical },
                "against" => x.against = Some(v.to_string()).filter(|v| !v.is_empty()),
                "survive" => x.survive = flag(x.survive),
                "lane" => x.lane = n.and_then(|n| LANES.get(n as usize)).map_or(x.lane, |l| l.0),
                "cooldowns" => x.cooldowns = flag(x.cooldowns),
                "ways" => x.ways = flag(x.ways),
                "locked" => x.locked = flag(x.locked),
                "level" => x.level = n.unwrap_or(x.level).clamp(1, LEVELS),
                "speed" => x.speed = n.map_or(x.speed, |n| n as usize).min(SPEEDS.len() - 1),
                "sound" => x.sound = n.map_or(x.sound, |n| n as usize).min(LOUD.len() - 1),
                "me" if PLAYED.iter().any(|p| p.0 == v) => x.me = v.into(),
                "skins" => x.skins = v.split(',').filter_map(|s| s.split_once(':')).filter_map(|(c, n)| Some((c.into(), n.parse().ok()?))).collect(),
                "foes" => x.foes = v.split(',').filter(|f| !f.is_empty()).take(5).map(String::from).collect(),
                _ => {}
            }
        }
        x
    }
    /// The champion played, id and name.
    pub fn played(&self) -> (&'static str, &'static str) {
        PLAYED.iter().find(|p| p.0 == self.me).copied().unwrap_or(PLAYED[0])
    }
    /// The number of the skin the champion played wears.
    pub fn skin(&self) -> u32 {
        self.skins.iter().find(|s| s.0 == self.me).map_or(0, |s| s.1)
    }
    pub fn wear(&mut self, skin: u32) {
        self.skins.retain(|s| s.0 != self.me);
        if skin > 0 {
            self.skins.push((self.me.clone(), skin));
        }
    }
    /// Another lane: whoever does not come there is chosen no longer.
    pub fn go_to(&mut self, lane: Lane) {
        self.lane = lane;
        self.foes.retain(|f| lane.has(f));
    }
    /// Chooses one more who shoots, or no longer; false: there are five already.
    pub fn toggle(&mut self, foe: &str) -> bool {
        if let Some(i) = self.foes.iter().position(|f| f == foe) {
            self.foes.remove(i);
        } else if self.foes.len() < 5 {
            self.foes.push(foe.into());
        } else {
            return false;
        }
        true
    }
    pub fn settings(&self, book: &[Shot], seed: u64) -> Settings {
        let chosen: Vec<Shot> = book.iter().filter(|s| self.foes.iter().any(|f| f == s.champion)).cloned().collect();
        let shots = if chosen.is_empty() { five(book, self.lane, seed) } else { shuffled(&chosen, seed) };
        let mode = if self.survive { Mode::Survive } else { Mode::Practice(self.level) };
        Settings { mode, speed: SPEEDS[self.speed].0, middle: self.lane.middle(), shots, seed }
    }
    /// The same for last hitting.
    pub fn farming<'a>(&self, book: &[Shot], timings: &'a Timings, seed: u64) -> farm::Settings<'a> {
        let mode = if self.survive { Mode::Survive } else { Mode::Practice(self.step) };
        farm::Settings { mode, style: self.style, me: self.played(), speed: SPEEDS[self.speed].0, shots: one(book, self.against.as_deref(), seed), timings, seed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::book;
    #[test]
    fn a_muted_game_does_not_silence_the_trainer() {
        assert_eq!([None, Some(0.), Some(0.02), Some(0.5), Some(7.)].map(volume), [0.3, 0.3, 0.15, 0.5, 1.]);
    }
    #[test]
    fn is_the_same_after_a_restart() {
        let x = Setup { farm: true, against: Some("Ezreal".into()), step: 4, style: Style::Aggressive, survive: false, lane: Lane::Bot, level: 7, me: "Jhin".into(), speed: 2, foes: vec!["Lux".into(), "Leona".into()], cooldowns: false, ways: true, locked: false, sound: 0, skins: vec![("Jhin".into(), 4), ("Ashe".into(), 43)] };
        assert_eq!(Setup::parse(&x.words()), x);
        assert_eq!(Setup::parse(&Setup::default().words()), Setup::default());
    }
    #[test]
    fn one_of_the_lane_harasses() {
        let (book, t) = (book(&Default::default()), Timings::default());
        let x = Setup { farm: true, against: Some("Ezreal".into()), survive: false, step: 4, ..Default::default() };
        let s = x.farming(&book, &t, 1);
        assert!(!s.shots.is_empty() && s.shots.iter().all(|s| s.champion == "Ezreal"));
        assert_eq!((s.mode, s.me), (Mode::Practice(4), ("Ashe", "Ashe")));
        let nobody = Setup { against: Some("Nobody".into()), ..x };
        assert!(!nobody.farming(&book, &t, 1).shots.is_empty(), "somebody else then");
    }
    #[test]
    fn nonsense_is_the_usual() {
        assert_eq!(Setup::parse("level=x me=Nobody speed=99 what"), Setup { speed: 2, ..Default::default() });
        assert_eq!(Setup::parse("level=99").level, LEVELS);
    }
    #[test]
    fn every_champion_keeps_their_skin() {
        let mut x = Setup::default();
        x.wear(43);
        x.me = "Jinx".into();
        assert_eq!(x.skin(), 0);
        x.wear(4);
        x.wear(37);
        x.me = "Ashe".into();
        assert_eq!((x.skin(), x.skins.len()), (43, 2));
        x.wear(0);
        assert_eq!((x.skin(), x.skins.len()), (0, 1));
    }
    #[test]
    fn another_lane_has_others() {
        let mut x = Setup { foes: vec!["Lux".into(), "Zed".into(), "LeeSin".into()], ..Default::default() };
        x.go_to(Lane::Bot);
        assert_eq!(x.foes, ["Lux", "LeeSin"]);
        assert_eq!(x.settings(&book(&Default::default()), 1).middle, Lane::Bot.middle());
        assert_eq!(Setup::parse("lane=9").lane, Lane::Mid);
    }
    #[test]
    fn at_most_five_enemies() {
        let mut x = Setup::default();
        assert!(["Lux", "Ezreal", "Jhin", "Brand", "Karthus"].iter().all(|f| x.toggle(f)) && !x.toggle("Ashe"));
        assert!(x.toggle("Ezreal") && x.foes.len() == 4);
        let s = x.settings(&book(&Default::default()), 1);
        assert!(s.shots.iter().all(|s| x.foes.iter().any(|f| f == s.champion)) && s.shots.len() == 4);
        assert!(Setup::default().settings(&book(&Default::default()), 1).shots.len() == 5);
    }
}
