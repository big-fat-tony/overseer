//! The file: `MAGIC`, a version byte, then blocks. A block is its length (u32), the low half of the
//! XXH3 of its content (u32), and its content: records one after another, each a tag byte and
//! numbers of seven bits a byte (from tag 6 on with its length in between). A block is written at
//! once, every few seconds, and says everything
//! it needs itself. One that was cut off by a crash is not read, nor is anything after it.
//!
//! Local times are milliseconds since the run began (a clock that never jumps). A run is one
//! stretch of recording; a match that Overseer or the game left and came back to has several.

pub const MAGIC: &[u8; 8] = b"OVRMOUSE";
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
    Reconnect,
}
const WHYS: [Why; 7] = [Why::OtherWindow, Why::Outside, Why::NoWindow, Why::Pause, Why::ClockLost, Why::NotTold, Why::Stalled];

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
    /// The game's own settings that say where the minimap and the HUD stand and how the camera is set, as they were when the run began: what was found of them, in
    /// ten-thousandths ("0.3300" is 3300).
    Settings(Vec<(Setting, i32)>),
    /// From this time on, a press of any of these is saved: none saved means none pressed.
    Watched(u32, Vec<Action>),
    Key(Key),
}

/// A key of the camera went down or up. It also ends when the game is no longer in front or stands
/// still. Typed into the game's chat it counts too: nothing tells the two apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub t: u32,
    pub action: Action,
    pub down: bool,
}

/// What a key does to the camera, never which key it is. The number of each is its place here;
/// never another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// On the own champion.
    Centre,
    SelectSelf,
    Ally1,
    Ally2,
    Ally3,
    Ally4,
    Lock,
}
pub const ACTIONS: [Action; 7] = [Action::Centre, Action::SelectSelf, Action::Ally1, Action::Ally2, Action::Ally3, Action::Ally4, Action::Lock];

/// The number of each is its place here; never another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    MinimapScale,
    /// 1: the minimap is on the left.
    MinimapFlipped,
    HudScale,
    Width,
    Height,
    WindowMode,
    CameraLockMode,
    CameraMode,
    DynamicCameraLockMode,
    /// How fast the camera moves while the mouse is at the edge of the screen.
    ScrollSpeed,
}
pub const SETTINGS: [Setting; 10] = [
    Setting::MinimapScale,
    Setting::MinimapFlipped,
    Setting::HudScale,
    Setting::Width,
    Setting::Height,
    Setting::WindowMode,
    Setting::CameraLockMode,
    Setting::CameraMode,
    Setting::DynamicCameraLockMode,
    Setting::ScrollSpeed,
];
/// Records from this tag on have their length after it, so that an Overseer that does not know one goes on after it.
const WITH_LENGTH: u64 = 6;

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
        Record::Settings(all) => {
            let mut inside = Vec::new();
            for (what, v) in all {
                number(&mut inside, *what as u64);
                signed(&mut inside, (*v).into());
            }
            with_length(out, 6, inside);
        }
        Record::Watched(t, all) => {
            let mut inside = Vec::new();
            number(&mut inside, (*t).into());
            all.iter().for_each(|a| number(&mut inside, *a as u64));
            with_length(out, 7, inside);
        }
        Record::Key(k) => {
            let mut inside = Vec::new();
            for v in [k.t, k.action as u32, k.down.into()] {
                number(&mut inside, v.into());
            }
            with_length(out, 8, inside);
        }
    }
}

fn with_length(out: &mut Vec<u8>, tag: u8, inside: Vec<u8>) {
    out.push(tag);
    number(out, inside.len() as u64);
    out.extend(inside);
}

/// What a file begins with.
pub fn head() -> Vec<u8> {
    let mut v = MAGIC.to_vec();
    v.push(VERSION);
    v
}

pub fn block(records: &[Record]) -> Vec<u8> {
    let mut content = Vec::new();
    records.iter().for_each(|r| record(&mut content, r));
    framed(&content)
}

fn framed(content: &[u8]) -> Vec<u8> {
    let mut v = vec![0; 8];
    v.extend(content);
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
    /// `Some(None)`: of a kind that only a newer Overseer knows.
    fn record(&mut self) -> Option<Option<Record>> {
        let tag = self.number()?;
        if tag >= WITH_LENGTH {
            let len = self.number()?.try_into().ok()?;
            let (inside, rest) = self.0.split_at_checked(len)?;
            self.0 = rest;
            let mut inside = Bytes(inside);
            return Some(match tag {
                6 => Some(Record::Settings(inside.settings()?)),
                7 => Some(Record::Watched(inside.small()?, inside.actions()?)),
                8 => {
                    let (t, action, down) = (inside.small()?, inside.action()?, inside.number()? != 0);
                    action.map(|action| Record::Key(Key { t, action, down }))
                }
                _ => None,
            });
        }
        Some(Some(match tag {
            0 => Record::Run(self.number()?),
            1 => Record::Match(self.number()?),
            2 => Record::Window(self.small()?, Window { x: self.signed(0)?, y: self.signed(0)?, w: self.small()?, h: self.small()?, dpi: self.small()? }),
            3 => Record::Tick(Tick { t: self.small()?, game_ms: self.small()?, took: self.small()? }),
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
            5 => Record::Gap(Gap { from: self.small()?, to: self.small()?, why: *WHYS.get(self.small()? as usize)? }),
            _ => return None,
        }))
    }
    /// `Some(None)`: one that only a newer Overseer knows.
    fn action(&mut self) -> Option<Option<Action>> {
        Some(ACTIONS.get(usize::try_from(self.number()?).ok()?).copied())
    }
    fn actions(&mut self) -> Option<Vec<Action>> {
        let mut all = Vec::new();
        while !self.0.is_empty() {
            all.extend(self.action()?);
        }
        Some(all)
    }
    fn settings(&mut self) -> Option<Vec<(Setting, i32)>> {
        let mut all = Vec::new();
        while !self.0.is_empty() {
            let (what, v) = (self.number()?, self.signed(0)?);
            // (one that is not known here is left out)
            all.extend(usize::try_from(what).ok().and_then(|i| SETTINGS.get(i)).map(|s| (*s, v)));
        }
        Some(all)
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
                Some(r) => records.extend(r),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes are the contract: this is how every newer kind has to be written.
    #[test]
    fn a_kind_from_a_newer_overseer_is_left_out_and_nothing_else() {
        // match 42; kind 99 of three bytes; the minimap's scale 1.5 and a setting nobody knows yet; match 43
        let content = [1, 42, 99, 3, 200, 200, 200, 6, 6, 0, 176, 234, 1, 90, 2, 1, 43];
        let file = [head(), framed(&content)].concat();
        let known = vec![Record::Match(42), Record::Settings(vec![(Setting::MinimapScale, 15_000)]), Record::Match(43)];
        assert_eq!(read(&file), Ok((known, file.len())));
        // one that says it is longer than its block is damage
        let file = [head(), framed(&[1, 42, 99, 3, 0])].concat();
        assert_eq!(read(&file), Ok((vec![], head().len())));
    }
    #[test]
    fn every_setting_and_action_keeps_its_number() {
        assert!(ACTIONS.iter().enumerate().all(|(i, a)| *a as usize == i));
        assert!(SETTINGS.iter().enumerate().all(|(i, s)| *s as usize == i));
    }
}
