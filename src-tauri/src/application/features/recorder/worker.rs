//! A recorder on a thread of its own, as its answers may never come: it is a process, spoken to
//! through a pipe.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};

use super::keeper::{Answer, Recorder};

/// The process that records. All of this may wait, or never return.
pub trait Process: Send + 'static {
    fn is_recording(&mut self) -> Result<bool>;
    /// Err: it was dead already, or died before its file was closed.
    fn stop(self) -> Result<()>;
}

/// How a recording ends, one step after another.
pub trait Steps {
    fn stop_recording(&mut self) -> Result<()>;
    /// Lets the game go, which may be played on.
    fn let_go(&mut self) -> Result<()>;
    /// Whether the video is whole. May wait a few seconds for it.
    fn file_closed(&self) -> bool;
    /// Ends the process as it is.
    fn end(&self) -> Result<()>;
    /// Has it clean up and leave.
    fn shut_down(self) -> Result<()>;
}

/// The process crashes when it cleans up: OBS frees sources whose plugin has shut down before. So
/// once the video is safe it is ended instead. In any doubt it gets to clean up, crash or not.
pub fn stop(mut steps: impl Steps) -> Result<()> {
    steps.stop_recording()?;
    if let Err(e) = steps.let_go() {
        log::info!("recorder: letting the game go: {e:#}");
    }
    if steps.file_closed() {
        match steps.end() {
            Ok(()) => {
                log::info!("recorder: the file is closed, its process ended");
                return Ok(());
            }
            Err(e) => log::warn!("recorder: {e:#}"),
        }
    }
    if let Err(e) = steps.shut_down() {
        // (the process is often gone before it answers: harmless)
        log::info!("recorder: shutdown: {e:#}");
    }
    Ok(())
}

/// The recorder seen from outside, without a word to it. None of this waits for it.
pub trait Outside: Send + 'static {
    /// Its process has ended. False too when that is not known.
    fn gone(&self) -> bool;
    fn size(&self) -> Option<u64>;
    /// Whether the video is whole. May wait a few seconds for it.
    fn file_closed(&self) -> bool;
    /// Ends the process, so that who waits for it goes on. False: that is not certain.
    fn kill(&self) -> bool;
}

enum Order {
    Ask,
    Stop(Sender<Result<()>>),
}

enum Said {
    Began(Instant),
    Is(Answer),
}

pub struct Worker {
    orders: Sender<Order>,
    said: Receiver<Said>,
    outside: Box<dyn Outside>,
}

impl Worker {
    pub fn spawn<P: Process>(
        start: impl FnOnce() -> Result<P> + Send + 'static,
        outside: impl Outside,
    ) -> Self {
        let (orders, todo) = mpsc::channel();
        let (say, said) = mpsc::channel();
        let work = move || {
            let mut process = match start() {
                Ok(p) => p,
                Err(e) => {
                    let _ = say.send(Said::Is(Answer::Failed(format!("{e:#}"))));
                    return;
                }
            };
            let _ = say.send(Said::Began(Instant::now()));
            while let Ok(order) = todo.recv() {
                match order {
                    Order::Ask => {
                        let answer = match process.is_recording() {
                            Ok(true) => Answer::Records,
                            Ok(false) => Answer::Stopped,
                            Err(e) => Answer::Failed(format!("{e:#}")),
                        };
                        let _ = say.send(Said::Is(answer));
                    }
                    Order::Stop(done) => {
                        let _ = done.send(process.stop());
                        return;
                    }
                }
            }
            // nobody wants it any more: dropping it ends the process
        };
        if let Err(e) = std::thread::Builder::new().spawn(work) {
            // (`said` has nobody left who could say something: that is an answer too)
            log::error!("recorder: no thread for it: {e}");
        }
        Self {
            orders,
            said,
            outside: Box::new(outside),
        }
    }

    /// Waits until it records. Err: why it doesn't.
    pub fn begun(&mut self) -> Result<Instant> {
        match self.said.recv() {
            Ok(Said::Began(at)) => Ok(at),
            Ok(Said::Is(Answer::Failed(why))) => Err(anyhow!(why)),
            _ => Err(anyhow!("the recorder's thread ended")),
        }
    }

    /// Waits until its file is closed, at most so long. (It may wait behind a question that never
    /// gets its answer.)
    pub fn stop(self, most: Duration) -> Result<()> {
        let (done, ended) = mpsc::channel();
        let _ = self.orders.send(Order::Stop(done));
        ended.recv_timeout(most).unwrap_or_else(|e| {
            let hangs = e == mpsc::RecvTimeoutError::Timeout;
            let whole = hangs && self.outside.file_closed();
            if hangs {
                self.outside.kill();
            }
            match whole {
                true => Ok(()),
                false => Err(anyhow!("it does not answer any more")),
            }
        })
    }
}

impl Recorder for Worker {
    fn gone(&self) -> bool {
        self.outside.gone()
    }

    fn size(&self) -> Option<u64> {
        self.outside.size()
    }

    fn ask(&mut self) {
        let _ = self.orders.send(Order::Ask);
    }

    fn answer(&mut self) -> Option<Answer> {
        let said = match self.said.try_recv() {
            Ok(said) => said,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Said::Is(Answer::Failed("the recorder's thread ended".into())),
        };
        Some(match said {
            Said::Began(at) => Answer::Began {
                ago: at.elapsed().as_secs_f64(),
            },
            Said::Is(answer) => answer,
        })
    }

    fn end(&self) -> bool {
        self.outside.gone() || self.outside.kill()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Mutex;

    /// Says what comes through its channel, and hangs until then. When nobody can say anything
    /// more, it is dead.
    struct Fake(Receiver<bool>);
    impl Process for Fake {
        fn is_recording(&mut self) -> Result<bool> {
            self.0.recv().map_err(|_| anyhow!("EOF"))
        }
        fn stop(mut self) -> Result<()> {
            self.is_recording().map(|_| ())
        }
    }
    /// Whether the file is whole, and what ends the process. None: nobody may.
    struct Around(bool, Option<fn()>);
    impl Outside for Around {
        fn gone(&self) -> bool {
            false
        }
        fn size(&self) -> Option<u64> {
            None
        }
        fn file_closed(&self) -> bool {
            self.0
        }
        fn kill(&self) -> bool {
            self.1.expect("killed for nothing")();
            true
        }
    }
    const ALONE: Around = Around(false, None);
    fn answer(w: &mut Worker) -> Answer {
        loop {
            match w.answer() {
                Some(a) => return a,
                None => std::thread::yield_now(),
            }
        }
    }

    #[test]
    fn it_asks_stops_and_says_when_the_process_is_dead() {
        let (say, hears) = mpsc::channel();
        let mut w = Worker::spawn(move || Ok(Fake(hears)), ALONE);
        w.begun().unwrap();
        w.ask();
        assert_eq!(w.answer(), None, "it does not wait");
        say.send(true).unwrap();
        assert_eq!(answer(&mut w), Answer::Records);
        say.send(true).unwrap();
        assert!(w.stop(Duration::from_secs(5)).is_ok());

        let (say, hears) = mpsc::channel();
        let mut w = Worker::spawn(move || Ok(Fake(hears)), ALONE);
        assert!(matches!(answer(&mut w), Answer::Began { .. }));
        drop(say);
        w.ask();
        assert_eq!(answer(&mut w), Answer::Failed("EOF".into()));
        let dead = w.stop(Duration::from_secs(5)).unwrap_err();
        assert_eq!(dead.to_string(), "EOF");

        let mut w = Worker::spawn(|| Err::<Fake, _>(anyhow!("no libobs")), ALONE);
        assert_eq!(w.begun().unwrap_err().to_string(), "no libobs");
    }

    #[test]
    fn the_process_is_ended_only_once_its_video_is_safe() {
        /// Which steps go wrong, and what was done.
        struct Steps<'a>(&'static str, &'a Mutex<Vec<&'static str>>);
        impl Steps<'_> {
            fn does(&self, step: &'static str) -> Result<()> {
                self.1.lock().unwrap().push(step);
                match self.0.contains(step) {
                    true => Err(anyhow!("no {step}")),
                    false => Ok(()),
                }
            }
        }
        impl super::Steps for Steps<'_> {
            fn stop_recording(&mut self) -> Result<()> {
                self.does("stop")
            }
            fn let_go(&mut self) -> Result<()> {
                self.does("let go")
            }
            fn file_closed(&self) -> bool {
                self.does("file").is_ok()
            }
            fn end(&self) -> Result<()> {
                self.does("end")
            }
            fn shut_down(self) -> Result<()> {
                self.does("shutdown")
            }
        }
        for (wrong, does, good) in [
            ("", &["stop", "let go", "file", "end"][..], true),
            ("let go", &["stop", "let go", "file", "end"], true),
            ("stop", &["stop"], false),
            ("file", &["stop", "let go", "file", "shutdown"], true),
            (
                "end shutdown",
                &["stop", "let go", "file", "end", "shutdown"],
                true,
            ),
        ] {
            let done = Mutex::new(vec![]);
            assert_eq!(stop(Steps(wrong, &done)).is_ok(), good, "{wrong}");
            assert_eq!(*done.lock().unwrap(), does, "{wrong}");
        }
    }

    #[test]
    fn one_that_hangs_is_ended_from_outside() {
        static KILLED: AtomicU32 = AtomicU32::new(0);
        static PIPE: Mutex<Option<Sender<bool>>> = Mutex::new(None);
        fn kill() {
            KILLED.fetch_add(1, Ordering::SeqCst);
            PIPE.lock().unwrap().take();
        }
        let hanging = |whole| {
            let (say, hears) = mpsc::channel();
            *PIPE.lock().unwrap() = Some(say);
            let mut w = Worker::spawn(move || Ok(Fake(hears)), Around(whole, Some(kill)));
            w.begun().unwrap();
            w
        };
        let mut w = hanging(false);
        w.ask();
        assert!(w.end());
        drop(w);
        assert_eq!(KILLED.load(Ordering::SeqCst), 1);
        assert!(hanging(false).stop(Duration::from_millis(5)).is_err());
        assert_eq!(KILLED.load(Ordering::SeqCst), 2);
        // its answer never came, but the video is whole
        assert!(hanging(true).stop(Duration::from_millis(5)).is_ok());
        assert_eq!(KILLED.load(Ordering::SeqCst), 3);
    }
}
