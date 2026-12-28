//! The file: `MAGIC`, a version byte, then blocks. A block is its length (u32), the low half of the
//! XXH3 of its content (u32), and its content: records one after another, each a tag byte and
//! numbers of seven bits a byte. A block is written at once, every few seconds, and says everything
//! it needs itself. One that was cut off by a crash is not read, nor is anything after it.
//!
//! Local times are milliseconds since the run began (a clock that never jumps). A run is one
//! stretch of recording; a match that Overseer or the game left and came back to has several.

const MAGIC: &[u8; 8] = b"OVRMOUSE";
pub const VERSION: u8 = 1;
/// No block is ever this long: a length above it is damage.
const LONGEST: usize = 1 << 20;

/// Why there is no position for a while.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Another window was in front.
    OtherWindow,
    /// The mouse was outside of the game's picture.
    Outside,
    /// The game's window was gone or minimized.
    NoWindow,
    /// The game clock stood still.
    Pause,
    /// The game did not say its time.
    ClockLost,
    /// Windows did not say where the mouse is.
    NotTold,
    /// The computer had no time for it, or slept.
    Stalled,
    /// Between two runs: the game or Overseer was closed. Never written, the reader finds out.
    #[cfg_attr(not(test), allow(dead_code))]
    Reconnect,
}
const WHYS: [Why; 7] = [
    Why::OtherWindow,
    Why::Outside,
    Why::NoWindow,
    Why::Pause,
    Why::ClockLost,
    Why::NotTold,
    Why::Stalled,
];

/// The inside of the game's window, in physical pixels of the screen (what Windows says to a
/// program that is "per monitor aware v2", whatever the scaling).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// Its upper left corner on the desktop; negative on a screen to the left of the main one.
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// The scaling of its screen: 96 is 100 %, 144 is 150 %.
    pub dpi: u32,
}

/// Where the mouse was, in physical pixels from the upper left corner of `Window`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub t: u32,
    pub x: i32,
    pub y: i32,
}

/// What the game said its time was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    /// Halfway between asking and the answer.
    pub t: u32,
    pub game_ms: u32,
    /// From asking to the answer.
    pub took: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    pub from: u32,
    pub to: u32,
    pub why: Why,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Record {
    /// Begins a run: when, in milliseconds since 1970.
    Run(u64),
    /// The match it belongs to, as soon as it is known.
    Match(u64),
    /// From this time on.
    Window(u32, Window),
    Tick(Tick),
    /// Between two of them the mouse moved evenly, or not at all.
    Moves(Vec<Sample>),
    Gap(Gap),
}

fn number(out: &mut Vec<u8>, mut v: u64) {
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

fn signed(out: &mut Vec<u8>, v: i64) {
    number(out, ((v << 1) ^ (v >> 63)) as u64);
}

fn record(out: &mut Vec<u8>, r: &Record) {
    match r {
        Record::Run(at) => {
            out.push(0);
            number(out, *at);
        }
        Record::Match(id) => {
            out.push(1);
            number(out, *id);
        }
        Record::Window(t, w) => {
            out.push(2);
            number(out, (*t).into());
            signed(out, w.x.into());
            signed(out, w.y.into());
            for v in [w.w, w.h, w.dpi] {
                number(out, v.into());
            }
        }
        Record::Tick(c) => {
            out.push(3);
            for v in [c.t, c.game_ms, c.took] {
                number(out, v.into());
            }
        }
        Record::Moves(all) => {
            out.push(4);
            number(out, all.len() as u64);
            let mut was = Sample { t: 0, x: 0, y: 0 };
            for s in all {
                number(out, s.t.saturating_sub(was.t).into());
                signed(out, i64::from(s.x) - i64::from(was.x));
                signed(out, i64::from(s.y) - i64::from(was.y));
                was = *s;
            }
        }
        Record::Gap(g) => {
            out.push(5);
            for v in [g.from, g.to, g.why as u32] {
                number(out, v.into());
            }
        }
    }
}

/// What a file begins with.
pub fn head() -> Vec<u8> {
    let mut v = MAGIC.to_vec();
    v.push(VERSION);
    v
}

pub fn block(records: &[Record]) -> Vec<u8> {
    let mut v = vec![0; 8];
    records.iter().for_each(|r| record(&mut v, r));
    let (len, sum) = ((v.len() - 8) as u32, checksum(&v[8..]));
    v[..4].copy_from_slice(&len.to_le_bytes());
    v[4..8].copy_from_slice(&sum.to_le_bytes());
    v
}

fn checksum(b: &[u8]) -> u32 {
    xxhash_rust::xxh3::xxh3_64(b) as u32
}

/// Takes numbers off the front. `None`: it ends too early, or a number is too large.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn number(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let (&b, rest) = self.0.split_first()?;
            self.0 = rest;
            v |= u64::from(b & 127) << shift;
            if b < 128 {
                return Some(v);
            }
        }
        None
    }
    fn small(&mut self) -> Option<u32> {
        self.number()?.try_into().ok()
    }
    /// So much more than `was`.
    fn signed(&mut self, was: i32) -> Option<i32> {
        let v = self.number()?;
        let v = (v >> 1) as i64 ^ -((v & 1) as i64);
        v.checked_add(was.into())?.try_into().ok()
    }
    fn record(&mut self) -> Option<Record> {
        Some(match self.number()? {
            0 => Record::Run(self.number()?),
            1 => Record::Match(self.number()?),
            2 => Record::Window(
                self.small()?,
                Window {
                    x: self.signed(0)?,
                    y: self.signed(0)?,
                    w: self.small()?,
                    h: self.small()?,
                    dpi: self.small()?,
                },
            ),
            3 => Record::Tick(Tick {
                t: self.small()?,
                game_ms: self.small()?,
                took: self.small()?,
            }),
            4 => {
                let (n, mut was) = (self.number()?, Sample { t: 0, x: 0, y: 0 });
                let mut all = Vec::new();
                for _ in 0..n {
                    was.t = was.t.checked_add(self.small()?)?;
                    was.x = self.signed(was.x)?;
                    was.y = self.signed(was.y)?;
                    all.push(was);
                }
                Record::Moves(all)
            }
            5 => Record::Gap(Gap {
                from: self.small()?,
                to: self.small()?,
                why: *WHYS.get(self.small()? as usize)?,
            }),
            _ => return None,
        })
    }
}

/// Every record up to the first block that is not whole, and how many bytes that is.
pub fn read(file: &[u8]) -> Result<(Vec<Record>, usize), &'static str> {
    let start = MAGIC.len() + 1;
    if file.len() < start || !file.starts_with(MAGIC) {
        return Err("not a mouse recording");
    }
    if file[start - 1] != VERSION {
        return Err("a mouse recording of another version of Overseer");
    }
    let (mut all, mut at) = (Vec::new(), start);
    while let Some((content, end)) = whole(file, at) {
        let (mut bytes, mut records) = (Bytes(content), Vec::new());
        while !bytes.0.is_empty() {
            match bytes.record() {
                Some(r) => records.push(r),
                None => return Ok((all, at)),
            }
        }
        all.append(&mut records);
        at = end;
    }
    Ok((all, at))
}

/// The content of the block at `at`, and where it ends.
fn whole(file: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let four = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let len = four(at)? as usize;
    let end = at + 8 + len;
    let content = file.get(at + 8..end).filter(|_| len <= LONGEST)?;
    (checksum(content) == four(at + 4)?).then_some((content, end))
}
