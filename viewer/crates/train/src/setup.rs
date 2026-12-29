//! What the player chose, and the best rounds: kept as one line of words.
use crate::book::{Shot, PLAYED};
use crate::game::{cast_of_five, Mode, Settings, LEVELS};

/// Units a second: without boots, with boots, with the fast ones.
pub const SPEEDS: [(f64, &str); 3] = [(330., "No boots"), (355., "Boots"), (380., "Upgraded boots")];

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub survive: bool,
    /// Of a practice without an end.
    pub level: u32,
    /// Data Dragon's id.
    pub me: String,
    /// Which of [`SPEEDS`].
    pub speed: usize,
    /// Who shoots; empty: five thrown ones.
    pub foes: Vec<String>,
    /// Shows where a shot will go. Not as in the game.
    pub ways: bool,
    pub locked: bool,
    /// Milliseconds and shots dodged of the best round.
    pub best: (u32, u32),
}
impl Default for Setup {
    fn default() -> Setup {
        Setup { survive: true, level: 3, me: "Ashe".into(), speed: 1, foes: vec![], ways: false, locked: true, best: (0, 0) }
    }
}
impl Setup {
    pub fn words(&self) -> String {
        let flag = |b: bool| u8::from(b);
        let Setup { level, me, speed, best, .. } = self;
        format!("survive={} level={level} me={me} speed={speed} foes={} ways={} locked={} time={} dodged={}", flag(self.survive), self.foes.join(","), flag(self.ways), flag(self.locked), best.0, best.1)
    }
    /// What cannot be read stays as usual.
    pub fn parse(s: &str) -> Setup {
        let mut x = Setup::default();
        for (k, v) in s.split(' ').filter_map(|p| p.split_once('=')) {
            let n = v.parse::<u32>().ok();
            let flag = |was: bool| n.map_or(was, |n| n == 1);
            match k {
                "survive" => x.survive = flag(x.survive),
                "ways" => x.ways = flag(x.ways),
                "locked" => x.locked = flag(x.locked),
                "level" => x.level = n.unwrap_or(x.level).clamp(1, LEVELS),
                "speed" => x.speed = n.map_or(x.speed, |n| n as usize).min(SPEEDS.len() - 1),
                "me" if PLAYED.iter().any(|p| p.0 == v) => x.me = v.into(),
                "foes" => x.foes = v.split(',').filter(|f| !f.is_empty()).take(5).map(String::from).collect(),
                "time" => x.best.0 = n.unwrap_or(0),
                "dodged" => x.best.1 = n.unwrap_or(0),
                _ => {}
            }
        }
        x
    }
    /// The champion played, id and name.
    pub fn played(&self) -> (&'static str, &'static str) {
        PLAYED.iter().find(|p| p.0 == self.me).copied().unwrap_or(PLAYED[0])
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
        let shots = cast_of_five(if chosen.is_empty() { book } else { &chosen }, seed);
        let mode = if self.survive { Mode::Survive } else { Mode::Practice(self.level) };
        Settings { mode, speed: SPEEDS[self.speed].0, shots, seed }
    }
    /// Notes a round of [`Mode::Survive`]; true: it was the longest so far.
    pub fn note(&mut self, ms: u32, dodged: u32) -> bool {
        let better = ms > self.best.0;
        if better {
            self.best = (ms, dodged);
        }
        better
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::book;
    #[test]
    fn is_the_same_after_a_restart() {
        let x = Setup { survive: false, level: 7, me: "Jhin".into(), speed: 2, foes: vec!["Lux".into(), "Leona".into()], ways: true, locked: false, best: (61_000, 40) };
        assert_eq!(Setup::parse(&x.words()), x);
        assert_eq!(Setup::parse(&Setup::default().words()), Setup::default());
    }
    #[test]
    fn nonsense_is_the_usual() {
        assert_eq!(Setup::parse("level=x me=Nobody speed=99 what"), Setup { speed: 2, ..Default::default() });
        assert_eq!(Setup::parse("level=99").level, LEVELS);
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
    #[test]
    fn keeps_the_longest_round() {
        let mut x = Setup::default();
        assert!(x.note(30_000, 9) && !x.note(20_000, 12));
        assert_eq!(x.best, (30_000, 9));
    }
}
