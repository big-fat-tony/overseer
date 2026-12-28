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
    fn a_game_must_not_lose_anything() {
        let dir = folder("lost");
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::write(&a, game(&[Section::Ranks(Default::default())])).unwrap();
        std::fs::write(&b, full()).unwrap();
        assert!(nothing_lost(&a, &b) && nothing_lost(&a, &a) && !nothing_lost(&b, &a));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
