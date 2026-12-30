//! A recording read back: where was the mouse at this game time? One that is not whole is not read at all.

use crate::clock::{self, Stretch};
use crate::format::{self, Action, Gap, Key, Record, Sample, Setting, Tick, Why, Window};

/// Where the mouse was, in physical pixels from the upper left corner of the game's picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub window: Window,
}

#[derive(Default)]
struct Run {
    windows: Vec<(u32, Window)>,
    ticks: Vec<Tick>,
    moves: Vec<Vec<Sample>>,
    gaps: Vec<Gap>,
    clock: Vec<Stretch>,
    settings: Vec<(Setting, i32)>,
    watched: Vec<(u32, Vec<Action>)>,
    keys: Vec<Key>,
}

/// The mouse of one match.
pub struct Track {
    runs: Vec<Run>,
}

impl Track {
    pub fn read(file: &[u8]) -> Result<Track, &'static str> {
        let (records, whole) = format::read(file)?;
        if whole < file.len() {
            return Err("damaged, or cut off");
        }
        let mut runs: Vec<Run> = Vec::new();
        for r in records {
            if let Record::Run(_) = r {
                runs.push(Run::default());
            }
            let Some(run) = runs.last_mut() else {
                continue;
            };
            match r {
                Record::Run(_) | Record::Match(_) => {}
                Record::Settings(s) => run.settings = s,
                Record::Watched(t, all) => run.watched.push((t, all)),
                Record::Key(k) => run.keys.push(k),
                Record::Window(t, w) => run.windows.push((t, w)),
                Record::Tick(c) => run.ticks.push(c),
                Record::Moves(m) if m.is_empty() => {}
                Record::Moves(m) => run.moves.push(m),
                Record::Gap(g) => run.gaps.push(g),
            }
        }
        for r in &mut runs {
            r.clock = clock::stretches(&r.ticks);
        }
        Ok(Track { runs })
    }

    /// Width over height of the game's picture; the first one, where it changed.
    pub fn shape(&self) -> Option<f64> {
        let w = self.runs.iter().find_map(|r| r.windows.first())?.1;
        (w.w > 0 && w.h > 0).then(|| f64::from(w.w) / f64::from(w.h))
    }

    /// So high the game's picture was at that time, in pixels of the screen: what Windows said, else the game's settings, else as most screens are.
    pub fn screen_height(&self, game_ms: u32) -> f64 {
        let fits = |h: &f64| (400. ..=8000.).contains(h);
        let window = self.at(game_ms).ok().map(|s| f64::from(s.window.h)).filter(fits);
        // (settings are in ten-thousandths)
        window.or_else(|| self.setting(Setting::Height).map(|h| f64::from(h) / 10_000.).filter(fits)).unwrap_or(1080.)
    }
    /// The game's own, in ten-thousandths, as they were when the last run began.
    pub fn setting(&self, s: Setting) -> Option<i32> {
        self.runs.iter().rev().find_map(|r| r.settings.iter().find(|x| x.0 == s)).map(|x| x.1)
    }
    /// Since when every press of this is saved, by game time. (The first run says it for all: what a later one can't read is rare.)
    pub fn watched(&self, a: Action) -> Option<u32> {
        let since = |r: &Run| clock::game(&r.clock, r.watched.iter().find(|w| w.1.contains(&a))?.0.max(r.ticks.first()?.t));
        let all: Vec<_> = self.runs.iter().map(since).collect();
        // (a run that does not say: from the next one that does)
        let from = all.iter().rposition(Option::is_none).map_or(0, |i| i + 1);
        *all.get(from)?
    }
    /// All presses by game time: (down, up, which).
    pub fn presses(&self) -> Vec<(u32, u32, Action)> {
        let mut all = vec![];
        for r in &self.runs {
            for (i, k) in r.keys.iter().enumerate().filter(|k| k.1.down) {
                let up = r.keys[i + 1..].iter().find(|u| u.action == k.action).map_or(k.t, |u| u.t);
                if let Some(from) = clock::game(&r.clock, k.t) {
                    all.push((from, clock::game(&r.clock, up).unwrap_or(from).max(from), k.action));
                }
            }
        }
        all.sort_by_key(|k| k.0);
        all
    }

    /// `Err`: nothing was saved then, and why; without a reason before the first and after the last.
    pub fn at(&self, game_ms: u32) -> Result<Spot, Option<Why>> {
        let mut known = self.runs.iter().filter_map(|r| Some((r, clock::local(&r.clock, game_ms)?))).map(|(r, t)| r.at(t));
        let Some(first) = known.next() else {
            return Err(self.between(game_ms));
        };
        // where two runs meet, the one that knows more
        first.or_else(|e| known.find_map(Result::ok).ok_or(e))
    }

    /// Why no clock knows this time.
    fn between(&self, game_ms: u32) -> Option<Why> {
        let around = |r: &Run| {
            let before = r.ticks.iter().any(|c| c.game_ms <= game_ms);
            (before, r.ticks.iter().any(|c| c.game_ms > game_ms))
        };
        let runs: Vec<_> = self.runs.iter().map(around).collect();
        if runs.contains(&(true, true)) {
            Some(Why::ClockLost)
        } else {
            (runs.iter().any(|r| r.0) && runs.iter().any(|r| r.1)).then_some(Why::Reconnect)
        }
    }
}

impl Run {
    fn at(&self, t: u32) -> Result<Spot, Option<Why>> {
        if let Some(g) = self.gaps.iter().find(|g| g.from <= t && t < g.to) {
            return Err(Some(g.why));
        }
        let i = self.moves.partition_point(|m| m[0].t <= t);
        let m = &self.moves[i.checked_sub(1).ok_or(None)?];
        let i = m.partition_point(|s| s.t <= t);
        let a = m[i - 1];
        let b = m.get(i).copied().unwrap_or(a);
        // past the last one nothing is known, but within a look or two it is still there
        if i == m.len() && t > a.t + 50 {
            return Err(None);
        }
        let k = (t - a.t) as f32 / (b.t - a.t).max(1) as f32;
        let window = self.windows.iter().rev().find(|w| w.0 <= t).ok_or(None)?.1;
        Ok(Spot { x: a.x as f32 + (b.x - a.x) as f32 * k, y: a.y as f32 + (b.y - a.y) as f32 * k, window })
    }
}
