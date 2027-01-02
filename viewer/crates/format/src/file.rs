//! The container: a head, then sections that can be read one by one while the rest is still on its way.
use crate::aims::Aims;
use crate::assumed::Assumed;
use crate::bounce::Bounces;
use crate::breakdown::{Breakdown, Inputs};
use crate::fight::*;
use crate::heights::Heights;
use crate::ways::FastWays;
use crate::gear::Gear;
use crate::lasting::Lasting;
use crate::orders::Orders;
use crate::own::Own;
use crate::purse::Purses;
use crate::ranks::Ranks;
use crate::spoken::Spoken;
use crate::stats::{MoreStats, Stats};
use crate::told::Told;
use crate::types::*;
use serde::{de::DeserializeOwned, Serialize};
use std::{cell::Cell, format, string::String, vec::Vec};

pub const MAGIC: [u8; 4] = *b"OVRP";
pub const VERSION: u16 = 4;
const HEAD: usize = 6;
const SECTION_HEAD: usize = 10;
/// No section of a real game comes near this; a broken length must not eat the memory.
const MOST: usize = 64 << 20;
const META: u8 = 1;
const TABLES: u8 = 2;
const SEGMENT: u8 = 3;
const COACH: u8 = 4;
const SHOWN: u8 = 5;
const HELPERS: u8 = 6;
const FOLLOWED: u8 = 7;
const BOUNCES: u8 = 8;
const FIGHTS: u8 = 9;
// (10 is given out)
const RANGES: u8 = 11;
const SOLDIERS: u8 = 12;
const TOLD: u8 = 13;
const REST: u8 = 14;
const SPOKEN: u8 = 15;
const RANKS: u8 = 16;
const AIMS: u8 = 17;
const PURSES: u8 = 18;
const ASSUMED: u8 = 19;
const LASTING: u8 = 20;
const BREAKDOWN: u8 = 21;
const INPUTS: u8 = 22;
const OWN: u8 = 23;
const ORDERS: u8 = 24;
const STRUCTURES: u8 = 25;
const STATS: u8 = 26;
const MORE_STATS: u8 = 27;
const GEAR: u8 = 28;
const HEIGHTS: u8 = 29;
const FAST_WAYS: u8 = 30;

#[derive(Clone, Debug, PartialEq)]
pub enum Section {
    Meta(Meta),
    Tables(Tables),
    Segment(Segment),
    Coach(Coach),
    Shown(Shown),
    Helpers(Helpers),
    Followed(Followed),
    Bounces(Bounces),
    Fights(Fights),
    Ranges(Ranges),
    Soldiers(Soldiers),
    Told(Told),
    Rest(Rest),
    Spoken(Spoken),
    Ranks(Ranks),
    Aims(Aims),
    Purses(Purses),
    Assumed(Assumed),
    Lasting(Lasting),
    Own(Own),
    Orders(Orders),
    Breakdown(Breakdown),
    Inputs(Inputs),
    Structures(Structures),
    Stats(Stats),
    MoreStats(MoreStats),
    Gear(Gear),
    Heights(Heights),
    FastWays(FastWays),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    NotAReplay,
    Version(u16),
    Broken(String),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::NotAReplay => write!(f, "this is not a replay viewer file"),
            Error::Version(v) => write!(f, "this file has format version {v}, this viewer reads version {VERSION}: export the game again or update the viewer"),
            Error::Broken(w) => write!(f, "the file is broken: {w}"),
        }
    }
}
impl std::error::Error for Error {}

std::thread_local! {
    static PRESSED: Cell<bool> = const { Cell::new(true) };
}
/// What `make` writes on this thread is not pressed smaller: larger files with the same sections, read the same way. For checks that write a game many
/// times and read it once.
pub fn stored<T>(make: impl FnOnce() -> T) -> T {
    let was = PRESSED.replace(false);
    let made = make();
    PRESSED.set(was);
    made
}
/// `plain` as a deflate stream of stored blocks.
fn as_it_is(plain: &[u8]) -> Vec<u8> {
    const BLOCK: usize = u16::MAX as usize;
    let mut out = Vec::with_capacity(plain.len() + 5 * (plain.len() / BLOCK + 1));
    let mut left = plain;
    loop {
        let (now, then) = left.split_at(left.len().min(BLOCK));
        out.push(u8::from(then.is_empty()));
        out.extend((now.len() as u16).to_le_bytes());
        out.extend((!(now.len() as u16)).to_le_bytes());
        out.extend(now);
        if then.is_empty() {
            return out;
        }
        left = then;
    }
}

fn section(out: &mut Vec<u8>, kind: u8, v: &impl Serialize) {
    put(out, [kind, 0], &postcard::to_allocvec(v).expect("plain data always serializes"));
}
fn put(out: &mut Vec<u8>, kind: [u8; 2], plain: &[u8]) {
    let packed = if PRESSED.get() { miniz_oxide::deflate::compress_to_vec(plain, 9) } else { as_it_is(plain) };
    out.extend(kind);
    out.extend((packed.len() as u32).to_le_bytes());
    out.extend((plain.len() as u32).to_le_bytes());
    out.extend(packed);
}
/// `file` with what is in its sections laid open, of any version and with kinds nobody knows here: two files of one game are almost the same this way, while
/// packed nearly every byte after the first other one differs.
pub fn unpacked(file: &[u8]) -> Result<Vec<u8>, Error> {
    let mut left = file.get(HEAD..).filter(|_| file.starts_with(&MAGIC)).ok_or(Error::NotAReplay)?;
    let mut out = file[..HEAD].to_vec();
    while !left.is_empty() {
        let cut = || Error::Broken("it ends within a section".into());
        let (head, then) = left.split_at_checked(SECTION_HEAD).ok_or_else(cut)?;
        let (packed, plain) = (u32_at(head, 2), u32_at(head, 6));
        if plain > MOST {
            return Err(Error::Broken(format!("section {} says it is {plain} bytes long", head[0])));
        }
        let (d, then) = then.split_at_checked(packed).ok_or_else(cut)?;
        out.extend(&head[..2]);
        out.extend(&head[6..]);
        out.extend(unpack(head[0], d, plain)?);
        left = then;
    }
    Ok(out)
}
/// The file that `unpacked` made this of, byte for byte, if it was packed as files are here.
pub fn packed(open: &[u8]) -> Result<Vec<u8>, Error> {
    let mut left = open.get(HEAD..).filter(|_| open.starts_with(&MAGIC)).ok_or(Error::NotAReplay)?;
    let mut out = open[..HEAD].to_vec();
    while !left.is_empty() {
        let part = left.split_at_checked(HEAD).and_then(|(head, then)| Some((head, then.split_at_checked(u32_at(head, 2))?)));
        let Some((head, (plain, then))) = part else { return Err(Error::Broken("it ends within a section".into())) };
        put(&mut out, [head[0], head[1]], plain);
        left = then;
    }
    Ok(out)
}
fn u32_at(b: &[u8], o: usize) -> usize {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize
}
/// `segments` by time.
pub fn write(meta: &Meta, tables: &Tables, coach: Option<&Coach>, shown: Option<&Shown>, segments: &[Segment]) -> Vec<u8> {
    let mut v = MAGIC.to_vec();
    v.extend(VERSION.to_le_bytes());
    section(&mut v, META, meta);
    section(&mut v, TABLES, tables);
    if let Some(c) = coach {
        section(&mut v, COACH, c);
    }
    if let Some(s) = shown {
        section(&mut v, SHOWN, s);
    }
    for s in segments {
        section(&mut v, SEGMENT, s);
    }
    v
}
/// `file` with this section at its end; an empty one gets its head.
pub fn with(mut file: Vec<u8>, s: &Section) -> Vec<u8> {
    if file.is_empty() {
        file.extend(MAGIC);
        file.extend(VERSION.to_le_bytes());
    }
    let f = &mut file;
    match s {
        Section::Meta(x) => section(f, META, x),
        Section::Tables(x) => section(f, TABLES, x),
        Section::Segment(x) => section(f, SEGMENT, x),
        Section::Coach(x) => section(f, COACH, x),
        Section::Shown(x) => section(f, SHOWN, x),
        Section::Helpers(x) => section(f, HELPERS, x),
        Section::Followed(x) => section(f, FOLLOWED, x),
        Section::Bounces(x) => section(f, BOUNCES, x),
        Section::Fights(x) => section(f, FIGHTS, x),
        Section::Ranges(x) => section(f, RANGES, x),
        Section::Soldiers(x) => section(f, SOLDIERS, x),
        Section::Told(x) => section(f, TOLD, x),
        Section::Rest(x) => section(f, REST, x),
        Section::Spoken(x) => section(f, SPOKEN, x),
        Section::Ranks(x) => section(f, RANKS, x),
        Section::Aims(x) => section(f, AIMS, x),
        Section::Purses(x) => section(f, PURSES, x),
        Section::Assumed(x) => section(f, ASSUMED, x),
        Section::Lasting(x) => section(f, LASTING, x),
        Section::Own(x) => section(f, OWN, x),
        Section::Orders(x) => section(f, ORDERS, x),
        Section::Breakdown(x) => section(f, BREAKDOWN, x),
        Section::Inputs(x) => section(f, INPUTS, x),
        Section::Structures(x) => section(f, STRUCTURES, x),
        Section::Stats(x) => section(f, STATS, x),
        Section::MoreStats(x) => section(f, MORE_STATS, x),
        Section::Gear(x) => section(f, GEAR, x),
        Section::Heights(x) => section(f, HEIGHTS, x),
        Section::FastWays(x) => section(f, FAST_WAYS, x),
    }
    file
}
/// `file` with these helpers after everything else, so that the game can be played before they are there.
pub fn with_helpers(mut file: Vec<u8>, h: &Helpers) -> Vec<u8> {
    section(&mut file, HELPERS, h);
    file
}
/// The same for who wins the fights.
pub fn with_fights(mut file: Vec<u8>, f: &Fights) -> Vec<u8> {
    section(&mut file, FIGHTS, f);
    file
}
/// The same for Miss Fortune's bounces.
pub fn with_bounces(mut file: Vec<u8>, b: &Bounces) -> Vec<u8> {
    section(&mut file, BOUNCES, b);
    file
}

/// `file`, which has its helpers, with those of the other players after them.
pub fn with_followed(mut file: Vec<u8>, all: &[Followed]) -> Vec<u8> {
    all.iter().for_each(|f| section(&mut file, FOLLOWED, f));
    file
}

/// `file` with these ranges at its end.
pub fn with_ranges(mut file: Vec<u8>, r: &Ranges) -> Vec<u8> {
    section(&mut file, RANGES, r);
    file
}

/// `file` with what can be told of any player at its end.
pub fn with_told(mut file: Vec<u8>, t: &Told) -> Vec<u8> {
    section(&mut file, TOLD, t);
    file
}

/// `file` with the fights of all others at its end.
pub fn with_rest(mut file: Vec<u8>, r: &Rest) -> Vec<u8> {
    section(&mut file, REST, r);
    file
}

/// `file` with the coach's words for all others at its end.
pub fn with_spoken(mut file: Vec<u8>, s: &Spoken) -> Vec<u8> {
    section(&mut file, SPOKEN, s);
    file
}

/// `file` with what the camera should show at its end.
pub fn with_aims(mut file: Vec<u8>, a: &Aims) -> Vec<u8> {
    section(&mut file, AIMS, a);
    file
}

/// `file` with the ranks the coach's words are for at its end.
pub fn with_ranks(mut file: Vec<u8>, r: &Ranks) -> Vec<u8> {
    section(&mut file, RANKS, r);
    file
}

/// `file` with the gold in everybody's hand at its end.
pub fn with_purses(mut file: Vec<u8>, p: &Purses) -> Vec<u8> {
    section(&mut file, PURSES, p);
    file
}

/// `file` with what its fights were calculated with at its end.
pub fn with_inputs(mut file: Vec<u8>, i: &Inputs) -> Vec<u8> {
    section(&mut file, INPUTS, i);
    file
}
/// Only that section of a whole file, without opening the others. None: there is none.
pub fn inputs_of(file: &[u8]) -> Result<Option<Inputs>, Error> {
    let mut left = file.get(HEAD..).filter(|_| file.starts_with(&MAGIC)).ok_or(Error::NotAReplay)?;
    let version = u16::from_le_bytes([file[4], file[5]]);
    if version != VERSION {
        return Err(Error::Version(version));
    }
    while !left.is_empty() {
        let cut = || Error::Broken("it ends within a section".into());
        let (head, then) = left.split_at_checked(SECTION_HEAD).ok_or_else(cut)?;
        let (d, then) = then.split_at_checked(u32_at(head, 2)).ok_or_else(cut)?;
        if head[0] == INPUTS {
            let plain = u32_at(head, 6);
            return if plain > MOST { Err(Error::Broken(format!("section {INPUTS} says it is {plain} bytes long"))) } else { open(INPUTS, d, plain).map(Some) };
        }
        left = then;
    }
    Ok(None)
}
/// `file` with what its fights are made of at its end.
pub fn with_breakdown(mut file: Vec<u8>, b: &Breakdown) -> Vec<u8> {
    section(&mut file, BREAKDOWN, b);
    file
}

/// `file` with how many to count on in the bottom lane at its end.
pub fn with_assumed(mut file: Vec<u8>, a: &Assumed) -> Vec<u8> {
    section(&mut file, ASSUMED, a);
    file
}

/// `file` with what is known of the inhibitors and the nexuses at its end.
pub fn with_structures(mut file: Vec<u8>, n: &Structures) -> Vec<u8> {
    section(&mut file, STRUCTURES, n);
    file
}

/// `file` with everybody's stats at its end.
pub fn with_stats(mut file: Vec<u8>, s: &Stats) -> Vec<u8> {
    section(&mut file, STATS, s);
    file
}
/// The same for more of them.
pub fn with_more_stats(mut file: Vec<u8>, s: &MoreStats) -> Vec<u8> {
    section(&mut file, MORE_STATS, s);
    file
}

/// `file` with what items and runes do at its end.
pub fn with_gear(mut file: Vec<u8>, g: &Gear) -> Vec<u8> {
    section(&mut file, GEAR, g);
    file
}

/// `file` with which ways home are fast at its end.
pub fn with_fast_ways(mut file: Vec<u8>, x: &FastWays) -> Vec<u8> {
    section(&mut file, FAST_WAYS, x);
    file
}

/// `file` with how high the moves go at its end.
pub fn with_heights(mut file: Vec<u8>, x: &Heights) -> Vec<u8> {
    section(&mut file, HEIGHTS, x);
    file
}

/// `file` with the effects that last at its end.
pub fn with_lasting(mut file: Vec<u8>, l: &Lasting) -> Vec<u8> {
    section(&mut file, LASTING, l);
    file
}

/// `file` with the followed player's own bar at its end.
pub fn with_own(mut file: Vec<u8>, o: &Own) -> Vec<u8> {
    section(&mut file, OWN, o);
    file
}

/// `file` with the followed player's own orders at its end.
pub fn with_orders(mut file: Vec<u8>, o: &Orders) -> Vec<u8> {
    section(&mut file, ORDERS, o);
    file
}

/// `file` with what Azir's soldiers reach at its end.
pub fn with_soldiers(mut file: Vec<u8>, s: &Soldiers) -> Vec<u8> {
    section(&mut file, SOLDIERS, s);
    file
}

/// Takes the file in pieces of any size and gives out sections as they are complete.
#[derive(Default)]
pub struct Reader {
    buf: Vec<u8>,
    at: usize,
    started: bool,
}
impl Reader {
    pub fn push(&mut self, b: &[u8]) {
        if self.at > 0 {
            self.buf.drain(..self.at);
            self.at = 0;
        }
        self.buf.extend_from_slice(b);
    }
    /// The next whole section; None: more bytes are needed.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<Option<Section>, Error> {
        if !self.started {
            let b = &self.buf[self.at..];
            let n = b.len().min(4);
            if b[..n] != MAGIC[..n] {
                return Err(Error::NotAReplay);
            }
            if b.len() < HEAD {
                return Ok(None);
            }
            let v = u16::from_le_bytes([b[4], b[5]]);
            if v != VERSION {
                return Err(Error::Version(v));
            }
            self.at += HEAD;
            self.started = true;
        }
        loop {
            let b = &self.buf[self.at..];
            if b.len() < SECTION_HEAD {
                if b.is_empty() {
                    // (nothing waits: what is over is not kept)
                    (self.buf, self.at) = (vec![], 0);
                }
                return Ok(None);
            }
            let (kind, packed, plain) = (b[0], u32_at(b, 2), u32_at(b, 6));
            if packed > MOST || plain > MOST {
                return Err(Error::Broken(format!("section {kind} says it is {plain} bytes long")));
            }
            let Some(d) = b.get(SECTION_HEAD..SECTION_HEAD + packed) else { return Ok(None) };
            let s = match kind {
                META => Some(Section::Meta(open(kind, d, plain)?)),
                TABLES => Some(Section::Tables(open(kind, d, plain)?)),
                SEGMENT => Some(Section::Segment(open(kind, d, plain)?)),
                COACH => Some(Section::Coach(open(kind, d, plain)?)),
                SHOWN => Some(Section::Shown(open(kind, d, plain)?)),
                HELPERS => Some(Section::Helpers(open(kind, d, plain)?)),
                FOLLOWED => Some(Section::Followed(open(kind, d, plain)?)),
                RANGES => Some(Section::Ranges(open(kind, d, plain)?)),
                TOLD => Some(Section::Told(open(kind, d, plain)?)),
                REST => Some(Section::Rest(open(kind, d, plain)?)),
                SPOKEN => Some(Section::Spoken(open(kind, d, plain)?)),
                AIMS => Some(Section::Aims(open(kind, d, plain)?)),
                RANKS => Some(Section::Ranks(open(kind, d, plain)?)),
                PURSES => Some(Section::Purses(open(kind, d, plain)?)),
                ASSUMED => Some(Section::Assumed(open(kind, d, plain)?)),
                LASTING => Some(Section::Lasting(open(kind, d, plain)?)),
                OWN => Some(Section::Own(open(kind, d, plain)?)),
                ORDERS => Some(Section::Orders(open(kind, d, plain)?)),
                BREAKDOWN => Some(Section::Breakdown(open(kind, d, plain)?)),
                STRUCTURES => Some(Section::Structures(open(kind, d, plain)?)),
                MORE_STATS => Some(Section::MoreStats(open(kind, d, plain)?)),
                STATS => Some(Section::Stats(open(kind, d, plain)?)),
                GEAR => Some(Section::Gear(open(kind, d, plain)?)),
                HEIGHTS => Some(Section::Heights(open(kind, d, plain)?)),
                FAST_WAYS => Some(Section::FastWays(open(kind, d, plain)?)),
                INPUTS => Some(Section::Inputs(open(kind, d, plain)?)),
                SOLDIERS => Some(Section::Soldiers(open(kind, d, plain)?)),
                FIGHTS => Some(Section::Fights(open(kind, d, plain)?)),
                BOUNCES => Some(Section::Bounces(open(kind, d, plain)?)),
                _ => None,
            };
            self.at += SECTION_HEAD + packed;
            if s.is_some() {
                return Ok(s);
            }
        }
    }
    /// Bytes that wait for the rest of their section: more than 0 at the end means the file was cut off.
    pub fn rest(&self) -> usize {
        self.buf.len() - self.at
    }
}
fn unpack(kind: u8, d: &[u8], plain: usize) -> Result<Vec<u8>, Error> {
    let p = miniz_oxide::inflate::decompress_to_vec_with_limit(d, plain).map_err(|e| Error::Broken(format!("section {kind} does not unpack: {e}")))?;
    if p.len() != plain {
        return Err(Error::Broken(format!("section {kind} has {} bytes, not {plain}", p.len())));
    }
    Ok(p)
}
fn open<T: DeserializeOwned>(kind: u8, d: &[u8], plain: usize) -> Result<T, Error> {
    let p = unpack(kind, d, plain)?;
    postcard::from_bytes(&p).map_err(|e| Error::Broken(format!("section {kind} does not read: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gear::{Used, Worn};
    use crate::{Aim, Marks, Notes, Offer, Offers, Outcome, Places, Ricochet, Second, Steps, Ultimate, Went};

    fn game() -> (Meta, Tables, Coach, Vec<Segment>) {
        let meta = Meta {
            game: "1".into(),
            patch: "16.24".into(),
            end: 60_000,
            pov: Some(3),
            winner: Some(Team::Red),
            players: vec![Player {
                champion: "MonkeyKing".into(),
                name: "Wukong".into(),
                summoner: None,
                spells: vec!["MonkeyKingDoubleAttack.png".into()],
                skin: Some(4),
            }],
            missing: vec![Missing { what: "wards".into(), why: "é".into() }],
            ..Default::default()
        };
        let tables = Tables {
            players: vec![PlayerTable {
                level: Steps::new([(0, 1), (90, 2)]),
                items: vec![(3, 6, Some(3340), 1), (9, 6, None, 0)],
                dead: vec![(5, None)],
                ..Default::default()
            }],
            events: vec![Event { t: 5, at: Some([-1, 9]), what: What::Kill { victim: 0, killer: None, assists: vec![7, 8] } }],
            ..Default::default()
        };
        let coach = Coach {
            moments: vec![Moment { t: 1, t1: 2, name: "a".into(), detail: "b".into(), ask: Some("c".into()), mark: Mark::Unsure, tool: "ideas".into() }],
            plan: vec![],
            draws: vec![Draw { t: 1, t1: 2, shape: Shape::Line { from: [1, 2], to: [3, 4], half: 45 }, tone: Tone::Go, text: String::new() }],
        };
        let seg = |t0| Segment {
            t0,
            champions: vec![Champion { places: Places::new(&[[1, 2], [3, 4]]), jumps: vec![1], ..Default::default() }],
            units: vec![Unit {
                id: 0x4000_0200,
                kind: UnitKind::Siege,
                team: Team::Blue,
                name: None,
                owner: None,
                born: 4,
                gone: None,
                killer: Some(3),
                legs: vec![Leg { t: 4, speed: 350, path: vec![[0, 0], [9, 9]], dash: false }],
                walked: 0,
                strikes: Marks::new([(9, 3), (9, 3)]),
                starts: Marks::new([(8, 3)]),
                slots: vec![65],
                windups: vec![534],
                hp: Steps::new([(4, 835)]),
                hp_max: Steps::new([(4, 835)]),
                seen: [vec![], vec![(4, 9)]],
            }],
            ..Default::default()
        };
        (meta, tables, coach, vec![seg(0), seg(30_000)])
    }
    fn all(r: &mut Reader, out: &mut Vec<Section>) {
        while let Some(s) = r.next().unwrap() {
            out.push(s)
        }
    }

    #[test]
    fn comes_back_whole_and_in_any_pieces() {
        let (m, t, c, s) = game();
        let n = Shown {
            gold: vec![vec![Gold { t: 5, on: 0x4000_0200, tenths: 140 }, Gold { t: 6, on: 0, tenths: -200 }]],
            hits: vec![Hit { t: 5, by: 0, to: 0x4000_0200, amount: 88, kind: Hurt::Magic, crit: true }],
            camps: vec![Camp { name: "baron".into(), at: [5000, 10400], up: 9, cleared: None, next: None }],
            boons: vec![(5, 9, 12, 3, Boon::Red)],
            ..Default::default()
        };
        let b = write(&m, &t, Some(&c), Some(&n), &s);
        let want =
            vec![Section::Meta(m), Section::Tables(t), Section::Coach(c), Section::Shown(n), Section::Segment(s[0].clone()), Section::Segment(s[1].clone())];
        for n in [1, 7, 1000, b.len()] {
            let (mut r, mut got) = (Reader::default(), vec![]);
            for p in b.chunks(n) {
                r.push(p);
                all(&mut r, &mut got);
            }
            assert_eq!(got, want, "in pieces of {n}");
            assert_eq!(r.rest(), 0);
        }
    }
    #[test]
    fn stored_it_reads_the_same() {
        let (m, t, c, s) = game();
        let read = |b: &[u8]| {
            let (mut r, mut got) = (Reader::default(), vec![]);
            r.push(b);
            all(&mut r, &mut got);
            got
        };
        let make = || write(&m, &t, Some(&c), None, &s);
        let (pressed, plain) = (make(), stored(make));
        assert!(plain != pressed && read(&plain) == read(&pressed));
        assert_eq!(make(), pressed, "only what is made in it");
        assert_eq!(read(&pressed).iter().fold(vec![], with), pressed, "and section by section");
        // around the length of a block
        for n in [0, 1, 65_534, 65_535, 65_536, 200_000] {
            let v: Vec<u8> = (0..n).map(|i| (i * i % 251) as u8).collect();
            assert_eq!(miniz_oxide::inflate::decompress_to_vec_with_limit(&as_it_is(&v), n).unwrap(), v, "{n} bytes");
        }
    }
    #[test]
    fn laid_open_and_packed_again_it_is_the_same_file() {
        let (m, t, c, s) = game();
        let mut file = write(&m, &t, Some(&c), None, &s);
        section(&mut file, 200, &"from the future");
        file[4] = 99; // (nor does the version matter)
        let open = unpacked(&file).unwrap();
        assert!(open.windows(15).any(|w| w == b"from the future"));
        assert_eq!(packed(&open).unwrap(), file);
        for n in [0, 5, HEAD + 3, file.len() - 1] {
            assert!(unpacked(&file[..n]).is_err() && packed(&open[..n.min(open.len() - 1)]).is_err(), "cut off at {n}");
        }
    }
    #[test]
    fn a_game_cut_off_in_the_middle_comes_back() {
        let (m, mut t, _, s) = game();
        t.events.clear();
        t.players.iter_mut().for_each(|p| (p.level, p.gold) = (Steps::default(), Steps::default()));
        // the last part ends early: the champions stand still, nothing else has begun, one has no places at all
        let mut last = s[1].clone();
        (last.units, last.projectiles, last.casts, last.pings) = (vec![], vec![], vec![], vec![]);
        for (i, c) in last.champions.iter_mut().enumerate() {
            let mut p = c.places.rows();
            let n = p.len() / 2;
            if let Some(at) = p.get(n).copied() {
                p[n..].fill(at);
            }
            *c = Champion { places: if i == 0 { Places::default() } else { Places::new(&p) }, ..Default::default() };
        }
        let whole = [
            Section::Meta(Meta { end: s[1].t0 + 1000, winner: None, ..m }),
            Section::Tables(t),
            Section::Shown(Shown::default()),
            Section::Segment(s[0].clone()),
            Section::Segment(last),
            Section::Purses(Purses::default()),
            Section::Assumed(Assumed::default()),
            Section::Lasting(Lasting::default()),
            Section::Own(Own::default()),
            Section::Orders(Orders { player: 3, to: vec![(90_000, [1274, 13_256]), (230, [-4, 0])] }),
            Section::Breakdown(Breakdown::default()),
            Section::Inputs(Inputs::default()),
            Section::Aims(Aims::default()),
        ];
        for n in 1..=whole.len() {
            for file in [whole[..n].iter().fold(vec![], with), stored(|| whole[..n].iter().fold(vec![], with))] {
                let (mut r, mut got) = (Reader::default(), vec![]);
                r.push(&file);
                all(&mut r, &mut got);
                assert_eq!((got.as_slice(), r.rest()), (&whole[..n], 0));
            }
        }
    }
    #[test]
    fn helpers_come_last() {
        let (m, t, _, s) = game();
        let h = Helpers {
            me: Some(3),
            reach: vec![Steps::new([(0, 680), (9, 730)])],
            farm: Farm { next: vec![Next { t: 1, t1: 2, hits: vec![(0x4000_0200, 5, true)] }], ..Default::default() },
            dodge: vec![Dodge {
                t: 1,
                t1: 2,
                by: Some(8),
                slot: Some(0),
                way: Way::Walk,
                from: [1, 2],
                to: Some([3, 4]),
                shapes: vec![([0, 0], [9, 9], 60)],
                detail: "a".into(),
            }],
            ..Default::default()
        };
        let (mut r, mut got) = (Reader::default(), vec![]);
        let other = |player| Followed { player, farm: h.farm.clone(), dodge: vec![] };
        r.push(&with_followed(with_helpers(write(&m, &t, None, None, &s), &h), &[other(4), other(9)]));
        all(&mut r, &mut got);
        assert_eq!(got[got.len() - 3..], [Section::Helpers(h.clone()), Section::Followed(other(4)), Section::Followed(other(9))]);
    }
    /// Sections 19 and 20 as they were first written: a later program has to read the files of today. Change nothing here, add a section instead.
    #[test]
    fn who_to_count_on_and_what_lasts_have_sections_of_their_own() {
        let more = vec![crate::Extra { player: 6, here: false, seen: Some(300) }, crate::Extra { player: 7, here: true, seen: None }];
        let a = Assumed { of: vec![(3, vec![crate::Assume { t: 5, t1: 9, us: 2, them: 4, more }])] };
        let l = Lasting { names: vec!["burns".into()], on: vec![vec![], vec![crate::Effect { t: 5, t1: 200, name: 0, by: Some(7) }]] };
        let (m, t, _, s) = game();
        let plain = write(&m, &t, None, None, &s);
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&with_lasting(with_assumed(plain, &a), &l));
        all(&mut r, &mut got);
        assert_eq!(got[got.len() - 2..], [Section::Assumed(a.clone()), Section::Lasting(l.clone())]);
        assert_eq!(postcard::to_allocvec(&a).unwrap(), ASSUMED_BYTES);
        assert_eq!(postcard::to_allocvec(&l).unwrap(), LASTING_BYTES);
    }
    #[test]
    fn the_structures_have_a_section_of_their_own_and_a_game_without_it_opens() {
        let core = Building {
            id: 106,
            team: Team::Red,
            kind: BuildingKind::Core,
            lane: Lane::Base,
            at: [1, 2],
            hp: Steps::new([(0, 5500), (90, 0)]),
            hp_max: Some(5500),
            standing: vec![(90, false)],
            target: vec![],
            strikes: Marks::default(),
            starts: Marks::default(),
            windups: vec![],
        };
        let (n, (m, t, _, s)) = (Structures { nexuses: vec![core], open: vec![(106, vec![(80, true)])] }, game());
        let plain = write(&m, &t, None, None, &s);
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&with_structures(plain.clone(), &n));
        all(&mut r, &mut got);
        assert_eq!(got.last(), Some(&Section::Structures(n)));
        // (the kind that is new must not change what a file had before)
        assert_eq!(postcard::to_allocvec(&BuildingKind::Crystal).unwrap(), [5]);
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&plain);
        all(&mut r, &mut got);
        assert!(!got.iter().any(|s| matches!(s, Section::Structures(_))));
    }
    #[test]
    fn the_stats_have_a_section_of_their_own_and_a_game_without_them_opens() {
        let (m, t, _, s) = game();
        let plain = write(&m, &t, None, None, &s);
        let x = Stats { ability_power: vec![Steps::new([(0, 0), (90, 45_500)])], ..Default::default() };
        let more = MoreStats { crit_damage: vec![Steps::new([(0, 2000)])], ..Default::default() };
        for (file, there) in [(with_more_stats(with_stats(plain.clone(), &x), &more), true), (plain, false)] {
            let (mut r, mut got) = (Reader::default(), vec![]);
            r.push(&file);
            all(&mut r, &mut got);
            assert_eq!((got.contains(&Section::Stats(x.clone())), got.contains(&Section::MoreStats(more.clone()))), (there, there));
        }
    }
    /// Section 23 as it was first written: a later program has to read the files of today. Change nothing here, add a section instead.
    #[test]
    fn the_own_bar_has_a_section_of_its_own_and_a_game_without_it_opens() {
        let said = vec![crate::Said { t: 5, until: Some(90), count: 1 }, crate::Said { t: 60, until: None, count: 2 }];
        let on = vec![crate::OnBar { t: 5, t1: 200, kind: 0, by: Some(7), said, blocks: Some(true) }];
        let o = Own { player: 3, kinds: vec![crate::Kind { name: "Slow".into(), good: false }], on, xp: Steps::new([(0, 0), (90, 61)]), levels: vec![0, 280] };
        let (m, t, _, s) = game();
        let old = write(&m, &t, None, None, &s);
        let read = |f: &[u8]| {
            let (mut r, mut got) = (Reader::default(), vec![]);
            r.push(f);
            all(&mut r, &mut got);
            got
        };
        // (a game whose labels have no changes)
        let bare = Own { on: vec![crate::OnBar { said: vec![], blocks: None, ..o.on[0].clone() }], ..o.clone() };
        assert_eq!(read(&with_own(old.clone(), &bare)).pop(), Some(Section::Own(bare.clone())));
        assert_eq!(postcard::to_allocvec(&bare.on[0]).unwrap(), [5, 200, 1, 0, 1, 7, 0, 0]);
        let mut got = read(&with_own(old.clone(), &o));
        assert_eq!(got.pop(), Some(Section::Own(o.clone())));
        assert_eq!(got, read(&old), "the rest is as it was");
        assert_eq!(postcard::to_allocvec(&o).unwrap(), OWN_BYTES);
    }
    const OWN_BYTES: [u8; 35] = [3, 1, 4, b'S', b'l', b'o', b'w', 0, 1, 5, 200, 1, 0, 1, 7, 2, 5, 1, 90, 1, 60, 0, 2, 1, 1, 2, 0, 90, 2, 0, 122, 2, 0, 176, 4];
    const ASSUMED_BYTES: [u8; 16] = [1, 3, 1, 5, 9, 2, 4, 2, 6, 0, 1, 172, 2, 7, 1, 0];
    const LASTING_BYTES: [u8; 16] = [1, 5, b'b', b'u', b'r', b'n', b's', 2, 0, 1, 5, 200, 1, 0, 1, 7];
    /// Sections 21 and 22 as they were first written: change nothing here either.
    #[test]
    fn what_a_fight_is_made_of_has_sections_of_its_own() {
        let blow = crate::Blow { what: "Q".into(), kind: crate::Hurt::Magic, times: 150, damage: 240, raw: 160, sure: true, back: Some(300), says: None, how: 0, notes: vec![1] };
        let one = crate::Part { player: 3, hp: 5, hp_max: 6, shield: 1, whole: 7, armor: 40, resist: -3, lost: 2, dies: Some(42), joins: None, guards: vec![1], notes: vec![], blows: vec![blow], more: Some((25, 8, 0)) };
        let ours = crate::Side { sure: Some((61, 8)), cut: 35, people: vec![one] };
        let b = Breakdown { words: vec!["a".into(), "b".into()], moments: vec![crate::Parts { t: 5, sides: [ours, crate::Side::default()] }] };
        let i = Inputs { bytes: vec![1, 0, 0, 0, 255] };
        let (m, t, _, s) = game();
        let plain = write(&m, &t, None, None, &s);
        let file = with_inputs(with_breakdown(plain.clone(), &b), &i);
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&file);
        all(&mut r, &mut got);
        assert_eq!(got[got.len() - 2..], [Section::Breakdown(b.clone()), Section::Inputs(i.clone())]);
        assert_eq!((inputs_of(&file), inputs_of(&plain)), (Ok(Some(i.clone())), Ok(None)));
        assert!(inputs_of(&file[..file.len() - 1]).is_err());
        assert_eq!(postcard::to_allocvec(&b).unwrap(), BREAKDOWN_BYTES);
        assert_eq!(postcard::to_allocvec(&i).unwrap(), [5, 1, 0, 0, 0, 255]);
    }
    const BREAKDOWN_BYTES: [u8; 51] = [
        2, 1, 97, 1, 98, 1, 5, 1, 61, 8, 35, 1, 3, 5, 6, 1, 7, 80, 5, 2, 1, 42, 0, 1, 1, 0, 1, 1, 81, 1, 150, 1, 240, 1, 160, 1, 1, 1, 172, 2, 0, 0, 1, 1, 1, 25, 8, 0, 0, 0, 0,
    ];
    #[test]
    fn ranges_have_a_section_of_their_own() {
        let (m, t, _, s) = game();
        let v = Ranges {
            from: vec![Steps::new([(0, 615), (9, 0)])],
            body: vec![Steps::new([(0, 65)])],
            marked: vec![Marked { t: 1, t1: 2, by: 3, on: 7, from: 1400 }],
        };
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&with_ranges(write(&m, &t, None, None, &s), &v));
        all(&mut r, &mut got);
        assert_eq!(got.last(), Some(&Section::Ranges(v)));
    }
    #[test]
    fn what_is_told_comes_back() {
        let (m, t, _, s) = game();
        let offers = Offers {
            player: 4,
            foes: vec![8, 9],
            open: vec![Offer { t: 1, t1: 2, on: 9 }],
            went: vec![Outcome { t: 3, on: 9, mark: Mark::Bad }],
            ..Default::default()
        };
        let v = Told { free: vec![offers], ultimates: vec![Ultimate { t: 5, by: 8, mark: Mark::Good, words: "a".into() }] };
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&with_told(write(&m, &t, None, None, &s), &v));
        all(&mut r, &mut got);
        assert_eq!(got.last(), Some(&Section::Told(v)));
    }
    #[test]
    fn what_the_camera_shows_comes_back() {
        let (m, t, _, s) = game();
        let one = Aim {
            player: 9,
            x: Steps::new([(0, 620), (900, -450)]),
            as_was: Steps::new([(0, 0), (1200, 1)]),
            show: vec![(0, vec![]), (400, vec![(3, None), (1, Some(1400))])],
            ..Default::default()
        };
        let v = Aims { of: vec![Aim::default(), one] };
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&with_aims(write(&m, &t, None, None, &s), &v));
        all(&mut r, &mut got);
        assert_eq!(got.last(), Some(&Section::Aims(v)));
    }
    #[test]
    fn the_words_for_the_others_come_back() {
        let (m, t, c, s) = game();
        let v = Spoken { of: vec![Notes { player: 7, coach: c.clone(), why_not: "a".into() }, Notes::default()] };
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&with_spoken(write(&m, &t, Some(&c), None, &s), &v));
        all(&mut r, &mut got);
        assert_eq!((&got[2], got.last()), (&Section::Coach(c), Some(&Section::Spoken(v))));
    }
    #[test]
    fn soldiers_have_a_section_of_their_own() {
        let (m, t, _, s) = game();
        let old = with_ranges(write(&m, &t, None, None, &s), &Ranges::default());
        let v = Soldiers { stab: 300, command: 700 };
        let read = |b: &[u8]| {
            let (mut r, mut got) = (Reader::default(), vec![]);
            r.push(b);
            all(&mut r, &mut got);
            got
        };
        let mut got = read(&with_soldiers(old.clone(), &v));
        assert_eq!(got.pop(), Some(Section::Soldiers(v)));
        assert_eq!(got, read(&old), "the rest is as it was");
    }
    #[test]
    fn fights_come_back() {
        let (m, t, _, s) = game();
        let one = Fighter {
            player: 3,
            hp: 700,
            hp_max: 900,
            damage: 512,
            does: Does::Fights,
            ready: vec![(Tool::Q, Up::Ready), (Tool::R, Up::Back(9000)), (Tool::Flash, Up::NoMana)],
        };
        let x = Fight {
            t: 1000,
            t1: 1250,
            says: Says::Ahead,
            lead: -31,
            kill: 42,
            die: 300,
            falls: [Some(8), None],
            why: "a".into(),
            back: Some(4000),
            turret: Some(true),
            sides: [vec![one], vec![]],
            unseen: vec![8],
            gone: vec![],
        };
        let f = Fights { me: Some(3), why_not: String::new(), list: vec![x] };
        let old = write(&m, &t, None, None, &s);
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&with_fights(old.clone(), &f));
        all(&mut r, &mut got);
        assert_eq!(got.pop(), Some(Section::Fights(f.clone())));
        let span = Span { t: 1, t1: 2, kind: "go in".into(), mark: Mark::Good, words: "a".into(), detail: "b".into() };
        let v = Rest { of: vec![7], cards: vec![(7, f.list[0].clone())], strips: vec![(7, span)] };
        let mut r = Reader::default();
        r.push(&with_rest(old.clone(), &v));
        let mut fresh = vec![];
        all(&mut r, &mut fresh);
        assert_eq!(fresh.pop(), Some(Section::Rest(v)));
        let v = Purses { of: vec![Steps::new([(0, 500), (90, 50)]), Steps::default()] };
        let mut r = Reader::default();
        r.push(&with_purses(old.clone(), &v));
        let mut fresh = vec![];
        all(&mut r, &mut fresh);
        assert_eq!(fresh.pop(), Some(Section::Purses(v)));
        let (mut r, mut before) = (Reader::default(), vec![]);
        r.push(&old);
        all(&mut r, &mut before);
        assert_eq!(got, before, "the rest is as it was");
    }
    #[test]
    fn bounces_have_a_section_of_their_own() {
        let (m, t, _, s) = game();
        let second = Second { hit: 9, from: [1, 2], at: [3, 4], to: [5, 6], went: Went::Champion(7) };
        let b = Bounces {
            of: vec![(3, Some(8))],
            shots: vec![Ricochet { by: 3, t: 1, fired: 2, target: Some(0x4000_0200), ready: 7000, damage: None, then: Some(second) }],
            ..Default::default()
        };
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&with_bounces(write(&m, &t, None, None, &s), &b));
        all(&mut r, &mut got);
        assert_eq!(got.last(), Some(&Section::Bounces(b)));
    }
    #[test]
    fn what_items_and_runes_do_comes_back_as_it_was() {
        let (m, t, _, s) = game();
        let on = vec![vec![Worn { t: 5, lasts: 9, name: 0, by: Some(3), counts: vec![(0, 2), (4, 3)] }], vec![]];
        let uses = vec![Used { t: 7, by: 1, name: 0, target: Some(0x4000_0001), aim: Some([-5, 9]) }];
        let g = Gear { names: vec!["hourglass".into()], on, uses, size: vec![Steps::new([(0, 1000), (900, 1200)])] };
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&with_gear(write(&m, &t, None, None, &s), &g));
        all(&mut r, &mut got);
        assert_eq!(got.last(), Some(&Section::Gear(g)));
    }
    /// Section 30 as it was first written: a later program has to read the files of today. Change nothing here, add a section instead.
    #[test]
    fn which_ways_home_are_fast_has_a_section_of_its_own() {
        let (m, t, _, s) = game();
        let x = FastWays { of: vec![vec![], vec![5, 200]] };
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&with_fast_ways(write(&m, &t, None, None, &s), &x));
        all(&mut r, &mut got);
        assert_eq!(got.last(), Some(&Section::FastWays(x.clone())));
        assert_eq!(postcard::to_allocvec(&x).unwrap(), [2, 0, 2, 5, 200, 1]);
    }
    /// Section 29 as it was first written: a later program has to read the files of today. Change nothing here, add a section instead.
    #[test]
    fn how_high_the_moves_go_has_a_section_of_its_own() {
        let (m, t, _, s) = game();
        let x = Heights { of: vec![vec![], vec![crate::Height { t: 5, whole: 200, pull: 300 }]] };
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&with_heights(write(&m, &t, None, None, &s), &x));
        all(&mut r, &mut got);
        assert_eq!(got.last(), Some(&Section::Heights(x.clone())));
        assert_eq!(postcard::to_allocvec(&x).unwrap(), [2, 0, 1, 5, 200, 1, 172, 2]);
    }
    #[test]
    fn skips_kinds_it_does_not_know() {
        let (m, t, _, s) = game();
        let mut b = write(&m, &t, None, None, &[]);
        section(&mut b, 200, &"from the future");
        section(&mut b, SEGMENT, &s[0]);
        let (mut r, mut got) = (Reader::default(), vec![]);
        r.push(&b);
        all(&mut r, &mut got);
        assert_eq!(got.len(), 3);
    }
    #[test]
    fn says_what_is_wrong() {
        let (m, t, c, s) = game();
        let good = write(&m, &t, Some(&c), None, &s);
        let first = |b: &[u8]| {
            let mut r = Reader::default();
            r.push(b);
            r.next()
        };
        assert_eq!(first(b"RIOT...."), Err(Error::NotAReplay));
        let mut b = good.clone();
        b[4] = 99;
        assert_eq!(first(&b), Err(Error::Version(99)));
        let mut b = good.clone();
        b[HEAD + 5] = 0xff;
        assert!(matches!(first(&b), Err(Error::Broken(_))));
        // any single broken byte: an error or other content, never a crash
        for i in 0..good.len() {
            let mut b = good.clone();
            b[i] ^= 0x55;
            let mut r = Reader::default();
            r.push(&b);
            while let Ok(Some(_)) = r.next() {}
        }
        let mut r = Reader::default();
        r.push(&good[..good.len() - 1]);
        while r.next().unwrap().is_some() {}
        assert!(r.rest() > 0);
    }
}
