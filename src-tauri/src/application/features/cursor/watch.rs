//! What is worth saving. Knows neither Windows nor files: `World` tells it what there is to see,
//! and it hands out blocks.

use std::io::{self, Write};

use super::format::{self, Action, Gap, Key, Record, Sample, Setting, Tick, Why, Window};
use super::keys::Keys;

/// So much is lost at most if everything stops at once.
const SAVE_MS: u32 = 5000;
/// Longer between two looks, and it is not known what happened meanwhile.
const STALLED_MS: u32 = 500;
/// The game is asked for its time once a second. Without an answer for so long it is lost.
const CLOCK_LOST_MS: u32 = 5000;

/// What one look says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    /// The game is in front; the mouse, from the upper left corner of its picture.
    Here(i32, i32, Window),
    Not(Why),
}

/// What it says about a mouse at `x`, `y` of the desktop while the game is in front.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn place(x: i32, y: i32, window: Window) -> Look {
    let (x, y) = (x.saturating_sub(window.x), y.saturating_sub(window.y));
    let inside = |v: i32, size: u32| u32::try_from(v).is_ok_and(|v| v < size);
    if inside(x, window.w) && inside(y, window.h) {
        Look::Here(x, y, window)
    } else {
        Look::Not(Why::Outside)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Tick(Tick),
    Match(u64),
    Settings(Vec<(Setting, i32)>),
    /// For whoever looks: these are the camera's keys.
    Keys(Keys),
    Stop,
}

pub trait World {
    /// Waits for the next look and says when it is: milliseconds since the run began.
    fn next(&mut self) -> u32;
    fn look(&mut self) -> Look;
    /// The camera's keys that were down at that look; none while the game is not in front.
    fn held(&mut self) -> Vec<Action>;
    /// What came in since it was last asked, one by one.
    fn heard(&mut self) -> Option<Heard>;
}

/// Is the game running, by its own clock?
#[derive(Default)]
struct GameClock {
    last: Option<Tick>,
    runs: Option<bool>,
}

impl GameClock {
    fn hear(&mut self, c: Tick) {
        if let Some(was) = self.last.filter(|w| c.t > w.t) {
            let runs = c.game_ms.saturating_sub(was.game_ms) * 2 > c.t - was.t;
            // while loading, the clock stands still at some number: nothing has begun yet
            if runs || self.runs.is_some() {
                self.runs = Some(runs);
            }
        }
        self.last = Some(c);
    }
    /// `Err(None)`: the game has not begun.
    fn state(&self, now: u32) -> Result<(), Option<Why>> {
        let runs = self.runs.ok_or(None)?;
        let heard = self.last.map_or(0, |c| c.t);
        if now.saturating_sub(heard) > CLOCK_LOST_MS {
            Err(Some(Why::ClockLost))
        } else if runs {
            Ok(())
        } else {
            Err(Some(Why::Pause))
        }
    }
}

/// Turns looks into records.
#[derive(Default)]
struct Watcher {
    clock: GameClock,
    window: Option<Window>,
    moves: Vec<Sample>,
    /// Where the mouse has been lying since the last of `moves`.
    rests: Option<Sample>,
    gap: Option<(u32, Why)>,
    /// The camera's keys that are down.
    held: Vec<Action>,
    last: Option<u32>,
    /// Ready to be saved.
    done: Vec<Record>,
}

impl Watcher {
    fn hear(&mut self, now: u32, h: Heard) {
        match h {
            Heard::Tick(c) => {
                self.clock.hear(c);
                self.done.push(Record::Tick(c));
            }
            Heard::Match(id) => self.done.push(Record::Match(id)),
            Heard::Settings(all) => self.done.push(Record::Settings(all)),
            Heard::Keys(k) => self.done.push(Record::Watched(now, k.known)),
            Heard::Stop => {}
        }
    }

    fn look(&mut self, now: u32, look: Look) {
        let look = match self.clock.state(now) {
            Ok(()) => look,
            Err(Some(why)) => Look::Not(why),
            Err(None) => return,
        };
        if let Some(was) = self.last.replace(now) {
            if now.saturating_sub(was) > STALLED_MS && self.gap.is_none() {
                self.close_moves();
                self.gap = Some((was + 1, Why::Stalled));
            }
        }
        match look {
            Look::Not(why) => {
                if self.gap.is_some_and(|g| g.1 == why) {
                    return;
                }
                self.close_moves();
                self.close_gap(now);
                self.gap = Some((now, why));
            }
            Look::Here(x, y, window) => {
                self.close_gap(now);
                if self.window != Some(window) {
                    self.close_moves();
                    self.window = Some(window);
                    self.done.push(Record::Window(now, window));
                }
                self.at(Sample { t: now, x, y });
            }
        }
    }

    fn keys(&mut self, now: u32, held: Vec<Action>) {
        // before the game has begun, or while it stands still, no key moves anything worth saving
        let held = if self.clock.state(now).is_ok() {
            held
        } else {
            Vec::new()
        };
        let was = std::mem::replace(&mut self.held, held);
        let mut tell = |action, down| {
            self.done.push(Record::Key(Key {
                t: now,
                action,
                down,
            }))
        };
        was.iter()
            .filter(|a| !self.held.contains(a))
            .for_each(|a| tell(*a, false));
        self.held
            .iter()
            .filter(|a| !was.contains(a))
            .for_each(|a| tell(*a, true));
    }

    fn at(&mut self, s: Sample) {
        if let Some(l) = self.moves.last() {
            if (l.x, l.y) == (s.x, s.y) {
                self.rests = Some(s);
                return;
            }
        }
        // it lay still until just now: without this the reader would see it glide
        self.moves.extend(self.rests.take());
        self.moves.push(s);
    }

    fn close_moves(&mut self) {
        self.moves.extend(self.rests.take());
        if !self.moves.is_empty() {
            self.done
                .push(Record::Moves(std::mem::take(&mut self.moves)));
        }
    }

    fn close_gap(&mut self, now: u32) {
        if let Some((from, why)) = self.gap.take() {
            self.done.push(Record::Gap(Gap { from, to: now, why }));
        }
    }

    /// What there is so far. A gap that is still open comes once it is over.
    fn take(&mut self) -> Vec<Record> {
        // the next block goes on from where this one ends
        let end = self.rests.or(self.moves.last().copied());
        self.close_moves();
        self.moves.extend(end);
        std::mem::take(&mut self.done)
    }
}

/// Looks until it is told to stop. Each write is one whole block.
pub fn run(world: &mut dyn World, started: u64, out: &mut dyn Write) -> io::Result<()> {
    let mut w = Watcher::default();
    out.write_all(&format::head())?;
    out.write_all(&format::block(&[Record::Run(started)]))?;
    let mut saved = 0;
    loop {
        let now = world.next();
        let mut stop = false;
        while let Some(h) = world.heard() {
            stop |= h == Heard::Stop;
            w.hear(now, h);
        }
        if stop {
            w.close_gap(now);
            w.keys(now, Vec::new());
        } else {
            let look = world.look();
            w.look(now, look);
            w.keys(now, world.held());
        }
        if stop || now.saturating_sub(saved) >= SAVE_MS {
            saved = now;
            let records = w.take();
            if !records.is_empty() {
                out.write_all(&format::block(&records))?;
            }
        }
        if stop {
            return out.flush();
        }
    }
}
