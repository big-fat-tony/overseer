//! Talks with the recorder's process: commands go in as lines of JSON, and answers come out as such
//! lines, among whatever libobs logs.
//!
//! What it writes is read all the time, and not only when somebody waits for an answer. A pipe holds
//! 64 KB, and libobs logs from the thread that makes the picture: once the pipe is full, the
//! recording stands still.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, BufWriter, ErrorKind, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde::de::DeserializeOwned;
use serde::Serialize;

pub struct Link<A> {
    child: Child,
    commands: BufWriter<ChildStdin>,
    /// All answers in the order they came, also those nobody waits for.
    answers: Receiver<A>,
    /// A question was given up, and its answer may still come.
    owed: bool,
}

impl<A: DeserializeOwned + Send + 'static> Link<A> {
    /// `log` gets the lines that are no answers, to the last one: nobody waits for it, and it may
    /// go on for a moment after the process has ended.
    pub fn start(program: &mut Command, log: impl FnMut(String) + Send + 'static) -> Result<Self> {
        let piped = program.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = piped.spawn()?;
        let (Some(commands), Some(out)) = (child.stdin.take(), child.stdout.take()) else {
            bail!("no pipe to it");
        };
        // (the one that reads must never wait, so another one logs)
        let (line, lines) = mpsc::sync_channel(1000);
        let (say, answers) = mpsc::channel();
        let thread = std::thread::Builder::new;
        let started = thread()
            .spawn(move || write_log(&lines, log))
            .and_then(|_| thread().spawn(move || read(out, &line, |a| drop(say.send(a)))));
        if let Err(e) = started {
            let _ = child.kill();
            return Err(e).context("no thread to read what it writes");
        }
        Ok(Self {
            child,
            commands: BufWriter::new(commands),
            answers,
            owed: false,
        })
    }

    pub fn tell(&mut self, command: &impl Serialize) -> Result<()> {
        serde_json::to_writer(&mut self.commands, command)?;
        self.commands.write_all(b"\n")?;
        Ok(self.commands.flush()?)
    }

    /// Waits for the answer, for ever without a limit. `fits` says whether one is for this question;
    /// when it is told that another answer is still owed, one that could be either isn't. (Answers
    /// have no numbers, so one that comes too late is known by its kind only.)
    pub fn ask(
        &mut self,
        command: &impl Serialize,
        limit: Option<Duration>,
        fits: impl Fn(&A, bool) -> bool,
    ) -> Result<A> {
        while self.answers.try_recv().is_ok() {
            self.owed = false;
        }
        if self.owed && limit.is_some() {
            bail!("it still owes an answer");
        }
        self.tell(command)?;
        let asked = Instant::now();
        loop {
            let answer = match limit {
                Some(most) => {
                    let left = most.saturating_sub(asked.elapsed());
                    self.answers.recv_timeout(left)
                }
                None => (self.answers.recv()).map_err(|_| RecvTimeoutError::Disconnected),
            };
            match answer {
                Ok(answer) if fits(&answer, self.owed) => return Ok(answer),
                // the one it owed
                Ok(_) => self.owed = false,
                Err(RecvTimeoutError::Timeout) => {
                    self.owed = true;
                    bail!("it does not answer");
                }
                Err(RecvTimeoutError::Disconnected) => bail!("it is gone"),
            }
        }
    }

    /// Gives it so long to end by itself, and ends it then.
    pub fn leave(&mut self, most: Duration) {
        let since = Instant::now();
        while let Ok(None) = self.child.try_wait() {
            if since.elapsed() >= most {
                let _ = self.child.kill();
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Longer ones are taken in pieces.
const LINE: usize = 64 * 1024;

/// Reads until the process has ended, whatever comes. Nothing in here waits for anybody else.
fn read<A: DeserializeOwned>(out: impl Read, log: &SyncSender<String>, mut say: impl FnMut(A)) {
    let mut out = BufReader::with_capacity(LINE, out);
    let mut line = Vec::new();
    loop {
        line.clear();
        let got = (&mut out).take(LINE as u64).read_until(b'\n', &mut line);
        match got {
            Err(e) if e.kind() != ErrorKind::Interrupted => return,
            Ok(0) => return,
            _ => {}
        }
        // (it isn't always UTF-8)
        let (answer, rest) = sort(&String::from_utf8_lossy(&line));
        if let Some(answer) = answer {
            say(answer);
        }
        if !rest.is_empty() {
            // no room, or nobody there: then this line is lost, and not the picture
            let _ = log.try_send(rest);
        }
    }
}

/// The answer in a line, and what is there besides: it may stand in the middle of the log.
fn sort<A: DeserializeOwned>(line: &str) -> (Option<A>, String) {
    let line = line.trim();
    for (at, _) in line.match_indices(['"', '{']) {
        let mut found = serde_json::Deserializer::from_str(&line[at..]).into_iter::<A>();
        if let Some(Ok(answer)) = found.next() {
            let end = at + found.byte_offset();
            let rest = format!("{}{}", &line[..at], &line[end..]);
            return (Some(answer), rest.trim().into());
        }
    }
    (None, line.into())
}

fn write_log(lines: &Receiver<String>, mut log: impl FnMut(String)) {
    let mut seen = Seen::default();
    while let Ok(line) = lines.recv() {
        if let Some(line) = seen.line(line) {
            log(line);
        }
    }
    seen.rest().into_iter().for_each(log);
}

/// So many lines of one recorder at most: the file holds a megabyte, for others too.
const LINES: usize = 1500;

/// Keeps the log short: a line that comes again and again is written the first time, and then how
/// often it came.
#[derive(Default)]
struct Seen {
    /// How often, and how often it had come when that was last written.
    lines: HashMap<String, (u32, u32)>,
    more: u32,
}

impl Seen {
    /// What to write, if anything.
    fn line(&mut self, line: String) -> Option<String> {
        if let Some((times, told)) = self.lines.get_mut(&line) {
            *times = times.saturating_add(1);
            if *times < told.saturating_mul(10) {
                return None;
            }
            *told = *times;
            return Some(format!("({times} times by now) {line}"));
        }
        if self.lines.len() >= LINES {
            self.more = self.more.saturating_add(1);
            return (self.more == 1).then(|| "(too many lines: only counted from here)".into());
        }
        let short = line.chars().take(1000).collect();
        self.lines.insert(line, (1, 1));
        Some(short)
    }

    /// At the end: what was counted since it was last written.
    fn rest(self) -> Vec<String> {
        let open = self.lines.into_iter().filter(|(_, (n, told))| n > told);
        let mut rest: Vec<_> = open
            .map(|(line, (n, _))| format!("({n} times in all) {line}"))
            .collect();
        rest.sort();
        if self.more > 0 {
            rest.push(format!("({} more lines were not written)", self.more));
        }
        rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[derive(Debug, PartialEq, serde::Deserialize)]
    enum Answer {
        Ok,
        Recording(bool),
        Err(String),
    }
    const LONG: Option<Duration> = Some(Duration::from_secs(20));
    const SHORT: Option<Duration> = Some(Duration::from_millis(50));

    const PLAY: &str = "OVERSEER_TEST_PLAYS_THE_RECORDER";

    /// Not a test: what `fake` starts. It does what it is told.
    #[test]
    fn plays_the_recorder() {
        let Some(file) = std::env::var_os(PLAY) else {
            return;
        };
        let mut out = std::io::stdout();
        // (what the test program said before may have left a line open)
        out.write_all(b"\n").unwrap();
        for command in std::io::stdin().lines() {
            let command: String = serde_json::from_str(&command.unwrap()).unwrap();
            let says: &[u8] = match &*command {
                "stop" => b"\"Ok\"\n",
                "is it" => b"{\"Recording\":true}\n",
                "in a line" => b"info: hooking {\"Recording\":true}[game] \"x\"\n",
                "broken" => b"\xff\xfe info: \xc3\n\xffwarning: \"Ok\"\n",
                "silent" => b"info: hm\n",
                "late" => {
                    std::thread::sleep(Duration::from_millis(700));
                    b"{\"Recording\":false}\n"
                }
                "much" => {
                    out.write_all(b"\"Ok\"\n").unwrap();
                    for n in 0..20_000 {
                        writeln!(out, "info: attempting to hook a process, number {n:06}").unwrap();
                    }
                    std::fs::write(&file, "").unwrap();
                    b""
                }
                _ => b"info: and th",
            };
            out.write_all(says).unwrap();
            out.flush().unwrap();
            if command == "die" {
                std::process::exit(1);
            }
        }
    }

    /// This test program itself, as the recorder. It writes the file once it has written much.
    fn fake(file: &Path) -> (Link<Answer>, Receiver<String>) {
        let name = module_path!().split_once("::").unwrap().1;
        let mut program = Command::new(std::env::current_exe().unwrap());
        program
            .args([&format!("{name}::plays_the_recorder"), "--exact"])
            .arg("--nocapture")
            .env(PLAY, file);
        let (log, lines) = mpsc::channel();
        let link = Link::start(&mut program, move |line| drop(log.send(line)));
        (link.unwrap(), lines)
    }
    fn ok(a: &Answer, _: bool) -> bool {
        *a == Answer::Ok
    }
    fn says(a: &Answer, _: bool) -> bool {
        matches!(a, Answer::Recording(_))
    }

    #[test]
    fn it_never_waits_for_somebody_to_read() {
        let file = std::env::temp_dir().join(format!("overseer-pipe-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let (mut link, _) = fake(&file);
        link.ask(&"much", LONG, ok).unwrap();
        // it writes a megabyte, and nobody asks it anything (or takes a line for the log)
        let since = Instant::now();
        while !file.exists() {
            assert!(since.elapsed().as_secs() < 10, "the full pipe holds it up");
            std::thread::sleep(Duration::from_millis(5));
        }
        let still = link.ask(&"is it", LONG, says).unwrap();
        assert_eq!(still, Answer::Recording(true));
        std::fs::remove_file(&file).unwrap();
        link.leave(Duration::ZERO);
    }

    #[test]
    fn an_answer_is_found_whatever_is_around_it() {
        let (mut link, lines) = fake(Path::new(""));
        let there = link.ask(&"in a line", LONG, says).unwrap();
        assert_eq!(there, Answer::Recording(true));
        assert_eq!(link.ask(&"broken", LONG, ok).unwrap(), Answer::Ok);
        // it dies in the middle of a line
        let gone = link.ask(&"die", None, ok).unwrap_err();
        assert_eq!(gone.to_string(), "it is gone");
        assert!(link.ask(&"stop", None, ok).is_err());
        // what it wrote last is in the log all the same
        let log: Vec<String> = lines.iter().collect();
        assert!(
            log.contains(&"info: hooking [game] \"x\"".into()),
            "{log:?}"
        );
        assert_eq!(log.last().unwrap(), "info: and th");
        link.leave(Duration::from_secs(10));
        assert!(!link.child.wait().unwrap().success());

        let (answer, rest) = sort::<Answer>("info: a \"b\" {\"Recording\":false}c\r\n");
        assert_eq!(answer, Some(Answer::Recording(false)));
        assert_eq!(rest, "info: a \"b\" c");
        let (answer, rest) = sort::<Answer>("{\"Err\":\"no \\\"Ok\\\"\"}\n");
        assert_eq!(answer, Some(Answer::Err("no \"Ok\"".into())));
        assert_eq!(rest, "");
        assert_eq!(sort::<Answer>("info: \"Ok").0, None);
    }

    #[test]
    fn its_last_words_do_not_hold_up_the_end() {
        let (mut link, lines) = fake(Path::new(""));
        link.ask(&"silent", SHORT, ok).unwrap_err();
        link.tell(&"let go").unwrap();
        // it stays, and is ended once its time is over
        let since = Instant::now();
        link.leave(Duration::from_millis(100));
        assert!(since.elapsed() < Duration::from_secs(5));
        let log: Vec<String> = lines.iter().collect();
        assert_eq!(log.last().unwrap(), "info: and th");
    }

    #[test]
    fn a_late_answer_is_not_the_next_questions() {
        let (mut link, _) = fake(Path::new(""));
        // given up, and then its answer comes while another question waits
        link.ask(&"late", SHORT, says).unwrap_err();
        assert!(link.ask(&"is it", SHORT, says).is_err(), "not asked twice");
        assert_eq!(link.ask(&"stop", None, ok).unwrap(), Answer::Ok);
        let now = link.ask(&"is it", LONG, says).unwrap();
        assert_eq!(now, Answer::Recording(true));
        // one that never comes does not stand in the way of the end
        link.ask(&"silent", SHORT, says).unwrap_err();
        assert_eq!(link.ask(&"stop", None, ok).unwrap(), Answer::Ok);
        link.leave(Duration::ZERO);
    }

    #[test]
    fn a_line_that_comes_again_is_counted() {
        let mut seen = Seen::default();
        let said: Vec<_> = (0..250).filter_map(|_| seen.line("hook".into())).collect();
        let by_now = ["hook", "(10 times by now) hook", "(100 times by now) hook"];
        assert_eq!(said, by_now);
        assert_eq!(seen.line("other".into()).as_deref(), Some("other"));
        assert_eq!(seen.rest(), ["(250 times in all) hook"]);

        let mut seen = Seen::default();
        let written = (0..5000).filter_map(|n| seen.line(n.to_string())).count();
        assert_eq!(written, LINES + 1);
        assert_eq!(seen.rest(), ["(3500 more lines were not written)"]);
    }
}
