//! Keeps a game recorded: when the recorder's process is gone, or its file no longer grows and it
//! does not say that all is well, another one is started, into a file of its own. The first file is
//! never touched again until the game is over.
//!
//! One that records is only watched from outside. A question goes through the pipe that its log
//! lines come through too, and an answer that gets mixed up with one of them is lost: so an answer,
//! or none, counts for nothing as long as the file grows.

use std::path::PathBuf;

use chrono::{DateTime, Local, TimeDelta};

/// What a recorder says, when it says something.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// It began to record, so many seconds ago.
    Began {
        ago: f64,
    },
    Records,
    Stopped,
    /// It could not start, or can't be asked any more.
    Failed(String),
}

/// A recorder at work. Nothing here waits for it.
pub trait Recorder {
    /// Its process has ended. False too when that is not known.
    fn gone(&self) -> bool;
    /// How large its file is. None: not there, or not to be read.
    fn size(&self) -> Option<u64>;
    /// Asks whether it records.
    fn ask(&mut self);
    /// The first answer is how its start went.
    fn answer(&mut self) -> Option<Answer>;
    /// Sees to it that its process has ended. False: that is not certain, so it may record still.
    fn end(&self) -> bool;
}

/// All in looks (`Keeper::look`), one a second: a PC that slept or stalled has not looked either,
/// so its recorder isn't taken for a dead one.
/// So long the file may stay as it is before anybody asks: what is recorded is collected before it
/// is written, and a picture that stands still is little.
const NO_GROWTH: u32 = 120;
const NO_ANSWER: u32 = 30;
const NO_START: u32 = 30;
/// Before each new try of a game.
const PAUSES: [u32; 3] = [0, 10, 60];

/// One file of a game.
#[derive(Debug)]
pub struct Part {
    pub path: PathBuf,
    /// Seconds since the game's recording began.
    pub from: f64,
    pub began: DateTime<Local>,
    /// It surely still recorded then.
    pub seen: f64,
    /// Why it ended by itself.
    pub lost: Option<String>,
}

/// What is seen of the file that is written now.
#[derive(Default)]
struct File {
    size: u64,
    /// The looks since it last grew, or since the recorder last said that it records.
    still: u32,
    /// The looks since it was asked, while it is not known what to think of it.
    asked: Option<u32>,
    /// What it answered, when that wasn't good.
    bad: Option<String>,
}

enum Now<R> {
    Records {
        recorder: R,
        file: File,
    },
    Starts {
        recorder: R,
        path: PathBuf,
        since: u32,
    },
    Waits {
        since: u32,
    },
    GaveUp,
}

/// `start` begins another recorder and says into which file.
pub struct Keeper<R, S> {
    start: S,
    now: Now<R>,
    looks: u32,
    tries: usize,
    /// It is not asked again in this game: its file grew while it said something else.
    mute: bool,
    parts: Vec<Part>,
}

impl<R: Recorder, S: FnMut(&[Part]) -> (R, PathBuf)> Keeper<R, S> {
    /// With a recorder that just began.
    pub fn new(recorder: R, path: PathBuf, start: S) -> Self {
        let first = Part {
            path,
            from: 0.0,
            began: Local::now(),
            seen: 0.0,
            lost: None,
        };
        Self {
            start,
            now: Now::Records {
                recorder,
                file: File::default(),
            },
            looks: 0,
            tries: 0,
            mute: false,
            parts: vec![first],
        }
    }

    /// Once a second: `at` seconds since the recording began. With `game` over nothing new starts.
    pub fn look(&mut self, at: f64, game: bool) {
        self.looks += 1;
        let looks = self.looks;
        self.now = match std::mem::replace(&mut self.now, Now::GaveUp) {
            Now::Records {
                mut recorder,
                mut file,
            } => match self.why_lost(&mut recorder, &mut file, at) {
                // two at once would fight over the game's picture
                Some(why) if !recorder.end() => {
                    log::warn!("recorder: {why}, but it can't be ended: left as it is");
                    self.mute = true;
                    let size = file.size;
                    file = File {
                        size,
                        ..File::default()
                    };
                    Now::Records { recorder, file }
                }
                Some(why) => {
                    log::error!("recorder: lost after {at:.0} s: {why}");
                    if let Some(part) = self.parts.last_mut() {
                        part.lost = Some(why);
                    }
                    self.again()
                }
                None => Now::Records { recorder, file },
            },
            Now::Starts {
                mut recorder,
                path,
                since,
            } => match recorder.answer() {
                Some(Answer::Began { ago }) => {
                    self.begins(path, at, ago);
                    Now::Records {
                        recorder,
                        file: File::default(),
                    }
                }
                None if looks.saturating_sub(since) < NO_START => Now::Starts {
                    recorder,
                    path,
                    since,
                },
                none => {
                    let ended = recorder.end();
                    // (one that says why it failed has cleaned up)
                    let (why, over) = match none {
                        Some(Answer::Failed(why)) => (why, true),
                        _ => ("it does not answer".into(), ended),
                    };
                    log::error!("recorder: try {} failed: {why}", self.tries);
                    match over {
                        true => self.again(),
                        false => Now::GaveUp,
                    }
                }
            },
            now => now,
        };
        if let Now::Waits { since } = self.now {
            let pause = PAUSES.get(self.tries);
            if game && pause.is_some_and(|p| looks.saturating_sub(since) >= *p) {
                self.tries += 1;
                let (recorder, path) = (self.start)(&self.parts);
                self.now = Now::Starts {
                    recorder,
                    path,
                    since: looks,
                };
            }
        }
    }

    /// None: it records, as far as anybody can tell.
    fn why_lost(&mut self, recorder: &mut R, file: &mut File, at: f64) -> Option<String> {
        if recorder.gone() {
            return Some("its process ended".into());
        }
        if let Some(size) = recorder.size().filter(|s| *s > file.size) {
            if file.asked.is_some() {
                let said = file.bad.as_deref().unwrap_or("nothing");
                log::warn!("recorder: its file grows, though it said: {said}. Not asked again");
                self.mute = true;
            }
            *file = File {
                size,
                ..File::default()
            };
            if let Some(part) = self.parts.last_mut() {
                part.seen = at;
            }
            return None;
        }
        file.still = file.still.saturating_add(1);
        let Some(asked) = file.asked.as_mut() else {
            if file.still >= NO_GROWTH && !self.mute {
                log::warn!("recorder: its file has not grown for {} looks", file.still);
                recorder.ask();
                file.asked = Some(0);
            }
            return None;
        };
        *asked += 1;
        let asked = *asked;
        match recorder.answer() {
            Some(Answer::Records | Answer::Began { .. }) => {
                (file.still, file.asked, file.bad) = (0, None, None);
                return None;
            }
            Some(Answer::Stopped) => file.bad = Some("it stopped recording".into()),
            Some(Answer::Failed(why)) => file.bad = Some(why),
            None => {}
        }
        let why = || file.bad.take().unwrap_or("it does not answer".into());
        (asked >= NO_ANSWER).then(why)
    }

    fn begins(&mut self, path: PathBuf, at: f64, ago: f64) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        log::warn!("recorder: goes on in {name} (try {})", self.tries);
        self.parts.push(Part {
            path,
            from: (at - ago).max(0.0),
            began: TimeDelta::try_milliseconds((ago * 1000.0) as i64)
                .and_then(|ago| Local::now().checked_sub_signed(ago))
                .unwrap_or_else(Local::now),
            seen: at,
            lost: None,
        });
    }

    fn again(&self) -> Now<R> {
        if self.tries < PAUSES.len() {
            return Now::Waits { since: self.looks };
        }
        log::error!("recorder: given up for this game");
        Now::GaveUp
    }

    /// The file that is written now, or was last.
    pub fn file(&self) -> Option<&PathBuf> {
        self.parts.last().map(|p| &p.path)
    }

    /// For the player while the game goes on. None: all is well.
    pub fn trouble(&self) -> Option<String> {
        let broke = "The recorder stopped by itself.";
        match &self.now {
            Now::Records { .. } if self.parts.len() == 1 => None,
            Now::Records { .. } => Some(format!(
                "{broke} It records again, and this game gets {} videos.",
                self.parts.len()
            )),
            Now::GaveUp => Some(format!(
                "{broke} {} new tries did not help: the rest of this game is not recorded.",
                self.tries
            )),
            _ => Some(format!("{broke} Overseer starts it again.")),
        }
    }

    /// The game is over: its files, and the recorder if one still has to be stopped.
    pub fn finish(mut self, at: f64) -> (Vec<Part>, Option<R>) {
        let recorder = match std::mem::replace(&mut self.now, Now::GaveUp) {
            Now::Records { recorder, .. } => Some(recorder),
            Now::Starts {
                mut recorder, path, ..
            } => match recorder.answer() {
                Some(Answer::Began { ago }) => {
                    self.begins(path, at, ago);
                    Some(recorder)
                }
                _ => {
                    recorder.end();
                    None
                }
            },
            _ => None,
        };
        (self.parts, recorder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// What happens at a look, counted from when the recorder began.
    #[derive(Clone, Copy, PartialEq)]
    enum At {
        /// Its process ends.
        Gone(u32),
        /// Nobody can end it.
        Stuck,
        /// The file stays as it is from here to there.
        Still(u32, u32),
    }
    use At::*;

    /// How it answers a question, and after how many looks. It says no more than this list.
    type Says = Vec<(u32, Answer)>;

    struct Fake {
        began: Option<Answer>,
        does: Vec<At>,
        says: Says,
        /// Its looks so far, and when the open question will be answered.
        age: Cell<u32>,
        open: Option<(u32, Answer)>,
        seen: Rc<Seen>,
    }
    #[derive(Default)]
    struct Seen {
        asked: Cell<u32>,
        closed: Cell<u32>,
        starts: RefCell<Vec<u32>>,
        now: Cell<u32>,
    }
    impl Recorder for Fake {
        fn gone(&self) -> bool {
            self.age.set(self.age.get() + 1);
            self.does
                .iter()
                .any(|d| matches!(d, Gone(at) if self.age.get() >= *at))
        }
        fn size(&self) -> Option<u64> {
            let mut size = u64::from(self.age.get());
            for does in &self.does {
                match does {
                    Still(from, to) if (*from..*to).contains(&self.age.get()) => {
                        size = u64::from(*from) - 1;
                    }
                    _ => {}
                }
            }
            (size > 0).then_some(size)
        }
        fn ask(&mut self) {
            self.seen.asked.set(self.seen.asked.get() + 1);
            if !self.says.is_empty() {
                let (after, answer) = self.says.remove(0);
                self.open = Some((self.age.get() + after, answer));
            }
        }
        fn answer(&mut self) -> Option<Answer> {
            if let Some(began) = self.began.take() {
                return Some(began);
            }
            self.open
                .take_if(|(at, _)| self.age.get() >= *at)
                .map(|(_, a)| a)
        }
        fn end(&self) -> bool {
            let ends = !self.does.contains(&Stuck);
            self.seen
                .closed
                .set(self.seen.closed.get() + u32::from(ends));
            ends
        }
    }

    const BEGAN: Option<Answer> = Some(Answer::Began { ago: 0.5 });
    fn failed() -> Answer {
        Answer::Failed("EOF".into())
    }
    type Life = (Option<Answer>, Vec<At>, Says);

    struct Game {
        parts: Vec<Part>,
        /// A recorder was left to be stopped.
        left: bool,
        trouble: Option<String>,
        starts: Vec<u32>,
        asked: u32,
        closed: u32,
    }

    /// A game of `s` seconds, in which the recorders live like this.
    fn game(s: u32, lives: Vec<Life>) -> Game {
        let seen = Rc::new(Seen::default());
        let (mut lives, its) = (lives.into_iter(), seen.clone());
        let mut next = move |parts: &[Part]| {
            let (began, does, says) = lives.next().expect("no more tries than that");
            its.starts.borrow_mut().push(its.now.get());
            let fake = Fake {
                began,
                does,
                says,
                age: Cell::new(0),
                open: None,
                seen: its.clone(),
            };
            (fake, PathBuf::from(format!("{}.mp4", parts.len() + 1)))
        };
        let (mut first, path) = next(&[]);
        first.answer();
        let mut keeper = Keeper::new(first, path, next);
        for at in 1..=s {
            seen.now.set(at);
            keeper.look(f64::from(at), true);
        }
        let trouble = keeper.trouble();
        let (parts, left) = keeper.finish(f64::from(s));
        let starts = seen.starts.borrow()[1..].to_vec();
        Game {
            parts,
            left: left.is_some(),
            trouble,
            starts,
            asked: seen.asked.get(),
            closed: seen.closed.get(),
        }
    }
    fn alone(s: u32, does: Vec<At>, says: Says) -> Game {
        let g = game(s, vec![(BEGAN, does, says)]);
        assert_eq!((g.parts.len(), g.left, g.closed), (1, true, 0));
        assert_eq!((&g.parts[0].lost, &g.trouble), (&None, &None));
        g
    }

    #[test]
    fn one_that_records_is_never_asked() {
        let g = alone(3 * 3600, vec![], vec![]);
        assert_eq!((g.asked, g.parts[0].seen), (0, 10_800.0));
        // the picture stands still, or the file is not there yet
        assert_eq!(alone(900, vec![Still(300, 419)], vec![]).asked, 0);
        assert_eq!(alone(900, vec![Still(1, 119)], vec![]).asked, 0);
        // a longer time, but it says that it records
        let still = vec![Still(300, 700)];
        let says = vec![
            (2, Answer::Records),
            (20, Answer::Records),
            (1, Answer::Records),
        ];
        assert_eq!(alone(900, still, says).asked, 3);
    }

    #[test]
    fn while_its_file_grows_no_answer_counts() {
        for (after, wrong) in [
            (1, Answer::Stopped),
            (1, failed()),
            (99, failed()),
            (25, Answer::Records),
        ] {
            // it grows again after the question, and later stands still for longer than ever
            let does = vec![Still(300, 440), Still(500, 1500)];
            let g = alone(2000, does, vec![(after, wrong)]);
            assert_eq!(g.asked, 1, "and it is not asked again");
        }
    }

    #[test]
    fn a_process_that_ended_goes_on_at_once_in_a_second_file() {
        let g = game(
            200,
            vec![(BEGAN, vec![Gone(24)], vec![]), (BEGAN, vec![], vec![])],
        );
        assert_eq!((g.parts.len(), g.left, g.closed, g.asked), (2, true, 1, 0));
        assert_eq!((g.starts, g.parts[0].seen), (vec![24], 23.0));
        assert!(g.parts[0].lost.is_some() && g.parts[1].lost.is_none());
        assert_eq!(
            g.parts[1].from, 24.5,
            "as it says, not when it was looked at"
        );
        assert_ne!(g.parts[0].path, g.parts[1].path);
        assert!(g.trouble.unwrap().contains("2 videos"));
    }

    #[test]
    fn one_that_hangs_is_lost_only_after_the_question() {
        let forever = || vec![Still(100, 9999)];
        for says in [
            vec![],
            vec![(1, Answer::Stopped)],
            vec![(5, failed())],
            vec![(40, Answer::Records)],
        ] {
            let g = game(400, vec![(BEGAN, forever(), says), (BEGAN, vec![], vec![])]);
            assert_eq!((g.parts.len(), g.left, g.closed, g.asked), (2, true, 1, 1));
            assert_eq!((g.starts, g.parts[0].seen), (vec![99 + 120 + 30], 99.0));
        }
        // one that hangs while it starts, too
        let lives = vec![
            (BEGAN, vec![Gone(6)], vec![]),
            (None, vec![], vec![]),
            (BEGAN, vec![], vec![]),
        ];
        let g = game(100, lives);
        assert_eq!((g.parts.len(), g.left, g.closed), (2, true, 2));
        assert_eq!(g.starts, [6, 46]);
    }

    #[test]
    fn no_second_one_starts_beside_one_that_may_still_record() {
        for says in [vec![], vec![(1, Answer::Stopped)], vec![(1, failed())]] {
            let g = alone(900, vec![Still(100, 500), Stuck], says);
            assert_eq!((g.asked, g.starts.len(), g.parts[0].seen), (1, 0, 900.0));
        }
        // nor beside one that hangs while it starts
        let lives = vec![(BEGAN, vec![Gone(6)], vec![]), (None, vec![Stuck], vec![])];
        let g = game(900, lives);
        assert_eq!((g.parts.len(), g.left, g.starts), (1, false, vec![6]));
    }

    #[test]
    fn after_three_new_tries_it_gives_up() {
        let die = || (BEGAN, vec![Gone(5)], vec![]);
        let g = game(900, vec![die(), die(), die(), die()]);
        assert_eq!((g.parts.len(), g.left, g.closed), (4, false, 4));
        assert!(g.parts.iter().all(|p| p.lost.is_some()));
        assert!(g.starts[1] - g.starts[0] >= 10 && g.starts[2] - g.starts[1] >= 60);
        assert!(g.trouble.unwrap().contains("not recorded"));
        // tries that never begin make no file
        let none = || (Some(failed()), vec![], vec![]);
        let g = game(900, vec![die(), none(), none(), none()]);
        assert_eq!((g.parts.len(), g.left, g.starts.len()), (1, false, 3));
    }

    #[test]
    fn nothing_starts_once_the_game_is_over() {
        let seen = Rc::new(Seen::default());
        let first = Fake {
            began: None,
            does: vec![Gone(6)],
            says: vec![],
            age: Cell::new(0),
            open: None,
            seen: seen.clone(),
        };
        let start = |_: &[Part]| -> (Fake, PathBuf) { panic!("the game is over") };
        let mut keeper = Keeper::new(first, "1.mp4".into(), start);
        (1..100).for_each(|at| keeper.look(f64::from(at), at < 6));
        let (parts, left) = keeper.finish(100.0);
        assert_eq!((parts.len(), left.is_some()), (1, false));
        assert_eq!(seen.closed.get(), 1);
    }
}
