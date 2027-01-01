//! Which decoder made each decoded game, as the number for what its games have in them
//! (`decoder_update.rs`): a list beside the games. Games from before a number can be made again.
//!
//! What the list says of a game counts for that very file only. A file that came from somewhere
//! else is read once, and says by what is in it whether it has at least all that number 1 stands
//! for.

use std::collections::{BTreeMap, HashSet};
use std::mem::{discriminant, Discriminant};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use ovr_format::Section;
use serde::{Deserialize, Serialize};

use super::decode::sections;

const LIST: &str = "made.json";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
struct Made {
    data: u32,
    bytes: u64,
    /// Milliseconds since 1970
    written: u64,
}

impl Made {
    fn now(data: u32, file: &Path) -> Option<Self> {
        let file = file.metadata().ok()?;
        let written = file.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(Made {
            data,
            bytes: file.len(),
            written: u64::try_from(written.as_millis()).ok()?,
        })
    }
}

pub(super) struct List {
    folder: PathBuf,
    all: BTreeMap<i64, Made>,
}

/// What is to be done about the older games.
#[derive(Debug, PartialEq)]
pub(super) enum Older {
    /// This one can be made again.
    Game(i64, PathBuf),
    /// One was read and is fine: there may be more.
    Look,
    None,
}

/// Why an older game keeps its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Stays {
    NotDecoded,
    LessInIt,
    NotSaved,
}

/// What became of the older games since overseer started, for its log: only how many, never which.
#[derive(Default)]
pub(super) struct Round {
    begun: bool,
    /// The number that all was done for.
    told: Option<u32>,
    no_room: bool,
    made: usize,
    stay: BTreeMap<Stays, usize>,
}

impl Round {
    pub fn begins(&mut self, with_replay: usize, without: usize, data: u32) {
        self.no_room = false;
        if !std::mem::replace(&mut self.begun, true) {
            log::info!("older games are made again for number {data}: {with_replay} decoded games have a replay, {without} have none and stay as they are");
        }
    }
    pub fn made(&mut self) {
        self.made += 1;
    }
    pub fn stays(&mut self, why: Stays) {
        *self.stay.entry(why).or_default() += 1;
    }
    /// Said once until there is room again.
    pub fn no_room(&mut self) {
        if !std::mem::replace(&mut self.no_room, true) {
            log::warn!("older games wait: too little room on the drive");
        }
    }
    /// Nothing is left to do. Said once for each number.
    pub fn over(&mut self, with_replay: usize, without: usize, data: u32) {
        if self.told == Some(data) && !self.begun {
            return;
        }
        log::info!("{}", self.summary(with_replay, without, data));
        *self = Round {
            told: Some(data),
            ..Round::default()
        };
    }
    fn summary(&self, with_replay: usize, without: usize, data: u32) -> String {
        let stay = |why| self.stay.get(&why).copied().unwrap_or(0);
        format!(
            "older games are done for number {data}: {} made again, {} kept as they were (not decoded {}, less in the new one {}, not saved {}); {with_replay} decoded games have a replay, {without} have none",
            self.made,
            self.stay.values().sum::<usize>(),
            stay(Stays::NotDecoded),
            stay(Stays::LessInIt),
            stay(Stays::NotSaved),
        )
    }
}

/// How many decoded games are in this folder.
pub(super) fn decoded(folder: &Path) -> usize {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let game = |name: &str| {
        let id = name.strip_suffix(".ovr");
        id.is_some_and(|id| id.parse::<i64>().is_ok())
    };
    (files.filter(|f| f.file_name().to_str().is_some_and(game))).count()
}

impl List {
    /// One that is missing or can't be read is empty: the files are read again.
    pub fn read(folder: &Path) -> Self {
        let file = std::fs::read(folder.join(LIST)).ok();
        List {
            folder: folder.into(),
            all: (file.and_then(|b| serde_json::from_slice(&b).ok())).unwrap_or_default(),
        }
    }

    /// The file of this game has this number now, or can't get it: it is not tried again.
    pub fn set(&mut self, id: i64, data: u32) {
        let Some(made) = Made::now(data, &self.folder.join(format!("{id}.ovr"))) else {
            return;
        };
        self.all.insert(id, made);
        let (new, list) = (self.folder.join("made.json.new"), self.folder.join(LIST));
        let text = serde_json::to_vec(&self.all).unwrap_or_default();
        if let Err(e) = std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, &list)) {
            log::warn!("replays: the list of decoded games can't be saved: {e}");
        }
    }

    /// The first of these games from before this number. Reads at most one file that the list
    /// doesn't know.
    pub fn older(&mut self, replays: Vec<(i64, PathBuf)>, data: u32) -> Older {
        for (id, replay) in replays {
            let file = self.folder.join(format!("{id}.ovr"));
            let Some(now) = Made::now(data, &file) else {
                continue;
            };
            let known = self.all.get(&id).filter(|m| Made { data, ..**m } == now);
            let looked = known.is_none();
            let made = known.map_or_else(|| u32::from(has_all(&file)), |m| m.data);
            if looked {
                self.set(id, made);
            }
            if made < data {
                return Older::Game(id, replay);
            }
            if looked {
                return Older::Look;
            }
        }
        Older::None
    }
}

/// All that number 1 stands for.
fn has_all(file: &Path) -> bool {
    let mut has = [false; 3];
    let read = sections(file, |s| match s {
        Section::Ranks(_) => has[0] = true,
        Section::Aims(_) => has[1] = true,
        Section::Purses(_) => has[2] = true,
        _ => {}
    });
    read.is_ok() && has == [true; 3]
}

fn kinds(file: &Path) -> HashSet<Discriminant<Section>> {
    let mut all = HashSet::new();
    let _ = sections(file, |s| {
        all.insert(discriminant(s));
    });
    all
}

/// Whether the new file has every kind of thing that the old one has.
pub(super) fn nothing_lost(old: &Path, new: &Path) -> bool {
    kinds(old).is_subset(&kinds(new))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let name = format!("overseer-made-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn game(more: &[Section]) -> Vec<u8> {
        let empty = ovr_format::write(&Default::default(), &Default::default(), None, None, &[]);
        more.iter().fold(empty, ovr_format::with)
    }
    fn full() -> Vec<u8> {
        game(&[
            Section::Ranks(Default::default()),
            Section::Aims(Default::default()),
            Section::Purses(Default::default()),
        ])
    }

    #[test]
    fn games_from_before_a_number_are_found_newest_first() {
        let dir = folder("older");
        let put = |id: i64, b: &[u8]| std::fs::write(dir.join(format!("{id}.ovr")), b).unwrap();
        put(9, &full());
        put(8, &game(&[Section::Ranks(Default::default())]));
        put(7, b"broken");
        let replays = || [10, 9, 8, 7].map(|id| (id, PathBuf::from("r"))).to_vec();
        let older = |data| List::read(&dir).older(replays(), data);
        let game = |id| Older::Game(id, "r".into());

        // (10 is not decoded at all: that is a new one's business)
        assert_eq!(
            (older(1), older(1), older(1)),
            (Older::Look, game(8), game(8))
        );
        // made again, or in vain: not once more
        put(8, &full());
        List::read(&dir).set(8, 1);
        assert_eq!(older(1), game(7));
        List::read(&dir).set(7, 1);
        assert_eq!(older(1), Older::None);
        // the next number begins at the top, and an older decoder has nothing to do
        assert_eq!((older(2), older(0)), (game(9), Older::None));
        // another file in its place is looked at anew
        put(9, b"something else");
        assert_eq!(older(1), game(9));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_log_says_how_many_and_why() {
        let mut round = Round::default();
        round.begins(5, 2, 7);
        round.made();
        round.made();
        round.stays(Stays::NotDecoded);
        round.stays(Stays::LessInIt);
        round.stays(Stays::LessInIt);
        assert_eq!(
            round.summary(5, 2, 7),
            "older games are done for number 7: 2 made again, 3 kept as they were (not decoded 1, less in the new one 2, not saved 0); 5 decoded games have a replay, 2 have none"
        );
        round.over(5, 2, 7);
        assert!(round.told == Some(7) && !round.begun && round.made == 0);
    }

    #[test]
    fn only_decoded_games_are_counted() {
        let dir = folder("count");
        for name in ["1.ovr", "23.ovr", "made.json", "x.ovr", "4.rofl"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        assert_eq!(decoded(&dir), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_game_must_not_lose_anything() {
        let dir = folder("lost");
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::write(&a, game(&[Section::Ranks(Default::default())])).unwrap();
        std::fs::write(&b, full()).unwrap();
        assert!(nothing_lost(&a, &b) && nothing_lost(&a, &a) && !nothing_lost(&b, &a));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
