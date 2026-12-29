//! Puts the sounds of all skill shots and the cursor into a private pack, from the files of an installed game:
//! `cargo run --release -p ovr-league --example export -- <Game/DATA/FINAL> <pack's timings-9.ova or timings.ova> <pack>`
//! They are the game's, so the pack stays where it is.
use ovr_league::{files, sounds::unpack, sounds_file, CURSOR, FLASH};
use std::cell::RefCell;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

type Problem = Box<dyn std::error::Error>;

/// An archive: 32 bytes for each file, sorted by nothing we need (its name's number, where it is, how long it is there, how it is packed).
struct Archive(PathBuf, Vec<[u8; 32]>);
impl Archive {
    fn open(path: PathBuf) -> Option<Archive> {
        let mut f = File::open(&path).ok()?;
        let mut head = [0; 272];
        f.read_exact(&mut head).ok()?;
        let n = u32::from_le_bytes(head[268..].try_into().ok()?);
        let mut list = vec![[0; 32]; n as usize];
        list.iter_mut().try_for_each(|e| f.read_exact(e)).ok()?;
        (head[..2] == *b"RW").then_some(Archive(path, list))
    }
    fn file(&self, name: &str) -> Option<Vec<u8>> {
        let key = xxhash_rust::xxh64::xxh64(name.to_lowercase().as_bytes(), 0).to_le_bytes();
        let e = self.1.iter().find(|e| e[..8] == key)?;
        let of = |at: usize| u32::from_le_bytes([e[at], e[at + 1], e[at + 2], e[at + 3]]);
        let mut f = File::open(&self.0).ok()?;
        f.seek(SeekFrom::Start(of(8).into())).ok()?;
        let mut stored = vec![0; of(12) as usize];
        f.read_exact(&mut stored).ok()?;
        if e[20] & 15 == 0 { Some(stored) } else { zstd::decode_all(&stored[..]).ok() }
    }
}

fn main() -> Result<(), Problem> {
    let v: Vec<String> = std::env::args().skip(1).collect();
    let [game, timings, pack] = &v[..] else { return Err("which game's DATA/FINAL, which timings, which pack?".into()) };
    let (game, pack) = (Path::new(game), Path::new(pack));
    let last = RefCell::new(None::<Archive>);
    let file = |archive: &str, name: &str| {
        let path = game.join(archive);
        let mut last = last.borrow_mut();
        if last.as_ref().is_none_or(|a| a.0 != path) {
            *last = Archive::open(path);
        }
        last.as_ref()?.file(name)
    };
    fs::create_dir_all(pack.join("trainer"))?;
    let mut bytes = 0;
    let mut put = |name: &str, b: &[u8]| {
        bytes += b.len();
        fs::write(pack.join(name), b)
    };
    put(CURSOR, &files::cursor(&file).ok_or("no cursor")?)?;
    put(FLASH, &files::flash(&file).ok_or("no sound of Flash")?)?;
    for s in ovr_train::book::book(&ovr_scene::Timings::read(&fs::read(timings)?)?) {
        let Some(b) = files::sounds(&file, s.champion, &s.spell, &s.missile) else {
            println!("{}: no banks", s.title());
            continue;
        };
        let kinds: Vec<_> = unpack(&b).unwrap_or_default().iter().map(|k| k.0).collect();
        println!("{}: {kinds:?}", s.title());
        put(&sounds_file(s.champion, &s.spell, &s.missile), &b)?;
    }
    println!("{} MB", bytes / 1_000_000);
    Ok(())
}
