//! Summoner's Rift without its seasonal look: the lane minions in their usual skin while an
//! event (Snowdown's winter minions) runs.
//!
//! Each lane minion's BIN (in Map11.wad.client) maps event names to the skin the minion wears
//! while that event runs: `SnowdownMinions` -> the winter skin. Every such event name is renamed
//! in place to one no event has, as long as the original, so no event matches and the minions
//! wear their usual skin. The BIN keeps its size and every other byte; the new names are runs of
//! `_` (with a number, to keep them apart), which compress better than the game's.
//!
//! The chunk must keep its slot's size and checksum, and the checksum solver needs room after
//! the zstd frame. Where the renamed BIN's frame leaves too little, the BIN goes into an unused
//! Global.wad.client slot of its own (`GLOBAL_HOSTS`, TFT loot textures no Summoner's Rift game
//! loads, and none the skins borrow), and the minion's slot gets a small BIN linking to it, as
//! the skins do.
//!
//! The ground: the event map skin's mesh and placeables are swapped for the usual ones by
//! `default_rift.rs`, whose chunks join these.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{bail, Context, Result};

use super::chunks::aligned;
use super::payload::{link_stub, pad_prop_exact};
use super::wad::{decompress, holds_patch, path_hash, read_slot, toc_of_file, xx3, Slot, Toc};
use crate::application::features::wad_swap::swap::BuiltWad;

/// The map WAD, relative to DATA/FINAL.
pub const MAP_WAD: &str = "Maps/Shipping/Map11.wad.client";
const GLOBAL_WAD: &str = "Global.wad.client";

/// The lane minions' BINs in the map WAD.
pub const MINION_BINS: [&str; 8] = [
    "data/characters/sru_orderminionmelee/sru_orderminionmelee.bin",
    "data/characters/sru_orderminionranged/sru_orderminionranged.bin",
    "data/characters/sru_orderminionsiege/sru_orderminionsiege.bin",
    "data/characters/sru_orderminionsuper/sru_orderminionsuper.bin",
    "data/characters/sru_chaosminionmelee/sru_chaosminionmelee.bin",
    "data/characters/sru_chaosminionranged/sru_chaosminionranged.bin",
    "data/characters/sru_chaosminionsiege/sru_chaosminionsiege.bin",
    "data/characters/sru_chaosminionsuper/sru_chaosminionsuper.bin",
];

/// Unused zstd slots of Global.wad.client for minion BINs that don't fit their own slot: TFT
/// loot textures, not among the skins' `GLOBAL_BORROW_SLOTS`, so a skin never takes them.
pub const GLOBAL_HOSTS: [&str; 6] = [
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Lovestruck_Tier1.tex",
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Lovestruck_Tier2.tex",
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Firecracker_Tier1.tex",
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Firecracker_Tier2.tex",
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Fuwa_Tier1.tex",
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Fuwa_Tier2.tex",
];

/// The winter minions' event.
pub const WINTER_MINIONS: &str = "SnowdownMinions";

/// The property holding an event's name in a minion's event -> skin entries.
const EVENT_NAME_FIELD: u32 = 0x95f7_2993;
/// BIN type of a string value: a u16 length, then the bytes.
const STRING_TYPE: u8 = 0x10;

/// `bin` with the value of every event name property (`...Minions`) renamed in place to a run of
/// `_` ending in its number (as long, so the BIN keeps its size and every other byte). Returns
/// the new BIN and the names it renamed.
pub fn neutral_event_names(bin: &[u8]) -> Result<(Vec<u8>, Vec<String>)> {
    if bin.len() < 4 || &bin[..4] != b"PROP" {
        bail!("not a PROP BIN");
    }
    let mut head = EVENT_NAME_FIELD.to_le_bytes().to_vec();
    head.push(STRING_TYPE);
    let mut out = bin.to_vec();
    let mut renamed = Vec::new();
    let mut i = 0;
    while i + head.len() + 2 <= out.len() {
        if !out[i..].starts_with(&head) {
            i += 1;
            continue;
        }
        let at = i + head.len() + 2;
        let len = u16::from_le_bytes([out[at - 2], out[at - 1]]) as usize;
        let Some(name) = out.get(at..at + len) else {
            break;
        };
        let name = String::from_utf8_lossy(name).into_owned();
        // an event's name, long enough for a number of two digits after the run
        if name.ends_with("Minions") && len >= 3 && renamed.len() < 100 {
            let new = format!("{}{:02}", "_".repeat(len - 2), renamed.len());
            out[at..at + len].copy_from_slice(new.as_bytes());
            renamed.push(name);
        }
        i = at + len;
    }
    Ok((out, renamed))
}

/// Free zstd slots of a WAD, by path: one entry's own data, never a slot shared with another.
struct Slots {
    toc: Toc,
    shared: HashSet<u32>,
}

impl Slots {
    fn of(wad: &Path) -> Result<Slots> {
        let toc = toc_of_file(wad).with_context(|| format!("reading {}", wad.display()))?;
        let mut seen = HashSet::new();
        let shared = toc
            .values()
            .filter(|e| !seen.insert(e.off))
            .map(|e| e.off)
            .collect();
        Ok(Slots { toc, shared })
    }

    fn own(&self, path: &str) -> Option<Slot> {
        let e = *self.toc.get(&path_hash(path))?;
        (e.kind == 3 && e.dup == 0 && !self.shared.contains(&e.off)).then_some(e)
    }
}

/// The game's own stored bytes of `slot`, decompressed (an error when a patch is in it).
fn game_file(wad: &Path, rel: &str, slot: &Slot) -> Result<Vec<u8>> {
    let stored = read_slot(wad, slot)?;
    if xx3(&stored) != slot.ck || holds_patch(&stored) {
        bail!("{rel} doesn't hold the game's own files: repair the game");
    }
    decompress(&stored)
}

/// The chunks with the event minions turned off: the map WAD's, and Global's when a minion had
/// to go there. Fails when no minion could be changed.
pub fn build(final_dir: &Path) -> Result<Vec<BuiltWad>> {
    let map_wad = final_dir.join(MAP_WAD);
    let global_wad = final_dir.join(GLOBAL_WAD);
    let map = Slots::of(&map_wad)?;
    let mut global: Option<Slots> = None;
    let mut hosts = GLOBAL_HOSTS.iter();
    let (mut map_chunks, mut global_chunks) = (Vec::new(), Vec::new());
    let mut last_error = None;
    for path in MINION_BINS {
        let Some(slot) = map.own(path) else {
            log::warn!("[MAP] {path}: not in the game, or shares its data: left as it is");
            continue;
        };
        let bin = game_file(&map_wad, MAP_WAD, &slot)?;
        let (neutral, renamed) = neutral_event_names(&bin)?;
        if !renamed.iter().any(|n| n == WINTER_MINIONS) {
            log::info!("[MAP] {path} names no {WINTER_MINIONS}: left as it is");
            continue;
        }
        let key = format!("Map11|normal|{}", path_hash(path));
        let own_slot_err = match aligned(&neutral, &slot, &key, 3) {
            Ok((data, _)) => {
                map_chunks.push((slot.off as u64, data));
                continue;
            }
            Err(e) => e,
        };
        // too big for its own slot: in a Global slot, the minion's slot linking to it
        let hosted = (|| -> Result<()> {
            if global.is_none() {
                global = Some(Slots::of(&global_wad)?);
            }
            let g = global.as_ref().unwrap();
            let (host, hslot) = hosts
                .by_ref()
                .find_map(|h| g.own(h).map(|s| (*h, s)))
                .ok_or_else(|| anyhow::anyhow!("no unused Global slot left ({own_slot_err})"))?;
            game_file(&global_wad, GLOBAL_WAD, &hslot)?;
            let padded = pad_prop_exact(&neutral, hslot.usz as usize, 100)?;
            let (hdata, _) = aligned(
                &padded,
                &hslot,
                &format!("Global|normal|{}", path_hash(host)),
                3,
            )?;
            let stub = pad_prop_exact(&link_stub(&[host.to_string()]), slot.usz as usize, 100)?;
            let (sdata, _) = aligned(&stub, &slot, &format!("{key}|stub"), 3)?;
            global_chunks.push((hslot.off as u64, hdata));
            map_chunks.push((slot.off as u64, sdata));
            log::info!("[MAP] {path}: too big for its slot once renamed, put in Global's {host}");
            Ok(())
        })();
        if let Err(e) = hosted {
            log::warn!("[MAP] {path} stays the game's: {e:#}");
            last_error = Some(e);
        }
    }
    // the usual ground under an event map skin (default_rift.rs), in other slots of the map WAD
    let ground = match super::default_rift::build(final_dir) {
        Ok((_, chunks)) => chunks,
        Err(e) => {
            log::warn!("[MAP] The ground stays as the game has it: {e:#}");
            Vec::new()
        }
    };
    if map_chunks.is_empty() && ground.is_empty() {
        match last_error {
            Some(e) => bail!("no minion could be changed: {e:#}"),
            None => bail!("no minion names {WINTER_MINIONS}, and the ground is the usual one"),
        }
    }
    map_chunks.extend(ground);
    let mut out = Vec::new();
    if !global_chunks.is_empty() {
        global_chunks.sort_by_key(|(off, _)| *off);
        out.push((GLOBAL_WAD.to_string(), global_chunks));
    }
    map_chunks.sort_by_key(|(off, _)| *off);
    out.push((MAP_WAD.to_string(), map_chunks));
    Ok(out)
}

/// `extra` added to the build's chunks of the same WADs (a WAD of its own when the build has
/// none). A chunk at a slot the build writes already is left out: the build's stays.
pub fn merge_into(built: &mut Vec<BuiltWad>, extra: Vec<BuiltWad>) {
    for (rel, chunks) in extra {
        match built.iter_mut().find(|(r, _)| r.eq_ignore_ascii_case(&rel)) {
            Some((_, have)) => {
                let taken: Vec<(u64, u64)> =
                    have.iter().map(|(o, d)| (*o, o + d.len() as u64)).collect();
                for (off, data) in chunks {
                    let end = off + data.len() as u64;
                    if taken.iter().any(|(s, e)| off < *e && *s < end) {
                        log::warn!(
                            "[MAP] A skin writes the slot at {off} of {rel}: the skin's stays"
                        );
                        continue;
                    }
                    have.push((off, data));
                }
                have.sort_by_key(|(off, _)| *off);
            }
            None => built.push((rel, chunks)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::builder::GLOBAL_BORROW_SLOTS;
    use super::super::fields::{field, object, object_fields, struct_value};
    use super::super::propbin::PropBin;
    use super::super::wad::make_frame;
    use super::*;

    /// The game's event names of a minion, as its BIN lists them.
    const EVENTS: [&str; 11] = [
        "PoolPartyMinions",
        "ProjectMinions",
        WINTER_MINIONS,
        "DravenMinions",
        "StarGuardianMinions",
        "ArcadeMinions",
        "OdysseyMinions",
        "AprilFools2019Minions",
        "TrueshotMinions",
        "SRSMinions",
        "BloomMinions",
    ];

    fn string(s: &str) -> Vec<u8> {
        let mut v = (s.len() as u16).to_le_bytes().to_vec();
        v.extend_from_slice(s.as_bytes());
        v
    }

    /// A minion BIN as the game writes it: an object with its event -> skin entries (a list of
    /// structs: the event's name, the skin number) and `noise` bytes of other data (letters, or
    /// any byte when `random`).
    fn bin_with(events: &[(&str, u32)], noise: usize, random: bool) -> Vec<u8> {
        let mut items = Vec::new();
        for (name, skin) in events {
            items.extend(struct_value(
                0x530b_4b47,
                &[
                    field(EVENT_NAME_FIELD, STRING_TYPE, &string(name)),
                    field(0x14c8_d3ca, 0x07, &skin.to_le_bytes()),
                ],
            ));
        }
        let mut list = vec![0x83];
        list.extend_from_slice(&((4 + items.len()) as u32).to_le_bytes());
        list.extend_from_slice(&(events.len() as u32).to_le_bytes());
        list.extend_from_slice(&items);
        // other data, hard to compress
        let mut x = 0x9E37_79B9_7F4A_7C15u64 ^ noise as u64;
        let other: Vec<u8> = (0..noise)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                if random {
                    x as u8
                } else {
                    b'a' + (x % 26) as u8
                }
            })
            .collect();
        PropBin {
            version: 3,
            dependencies: vec![],
            classes: vec![0x1111],
            objects: vec![object(
                0x2222,
                &[
                    field(0xcb47_df8f, 0x80, &list),
                    field(
                        0x3333,
                        STRING_TYPE,
                        &[&(noise as u16).to_le_bytes()[..], &other].concat(),
                    ),
                ],
            )],
        }
        .to_bytes()
        .unwrap()
    }

    fn minion_bin(events: &[(&str, u32)], noise: usize) -> Vec<u8> {
        bin_with(events, noise, false)
    }

    fn game_events() -> Vec<(&'static str, u32)> {
        EVENTS
            .iter()
            .enumerate()
            .map(|(i, n)| (*n, 2 * i as u32))
            .collect()
    }

    #[test]
    fn event_names_are_renamed_in_place() {
        let bin = minion_bin(
            &[
                ("PoolPartyMinions", 2),
                (WINTER_MINIONS, 14),
                ("DravenMinions", 8),
            ],
            50,
        );
        let (out, renamed) = neutral_event_names(&bin).unwrap();
        assert_eq!(
            renamed,
            ["PoolPartyMinions", WINTER_MINIONS, "DravenMinions"]
        );
        assert_eq!(
            out,
            minion_bin(
                &[
                    ("______________00", 2),
                    ("_____________01", 14),
                    ("___________02", 8),
                ],
                50,
            )
        );
        // only the names' bytes changed: the skin numbers and everything else stay
        let changed = (0..bin.len()).filter(|&i| bin[i] != out[i]).count();
        assert!(changed <= 16 + 15 + 13);
    }

    #[test]
    fn other_strings_stay() {
        // a name that is no event's, and the event's name as another property's value
        let mut bin = minion_bin(&[("Tooltip", 1)], 20);
        bin.extend_from_slice(&field(0xdead_beef, STRING_TYPE, &string(WINTER_MINIONS)));
        let (out, renamed) = neutral_event_names(&bin).unwrap();
        assert!(renamed.is_empty(), "{renamed:?}");
        assert_eq!(out, bin);
        assert!(neutral_event_names(b"not a bin").is_err());
    }

    #[test]
    fn a_cut_short_name_is_left_as_it_is() {
        let bin = minion_bin(&[(WINTER_MINIONS, 14)], 0);
        let at = bin
            .windows(WINTER_MINIONS.len())
            .position(|w| w == WINTER_MINIONS.as_bytes())
            .unwrap();
        let short = &bin[..at + 4];
        let (out, renamed) = neutral_event_names(short).unwrap();
        assert!(renamed.is_empty());
        assert_eq!(out, short);
    }

    #[test]
    fn the_hosts_are_none_the_skins_borrow() {
        for h in GLOBAL_HOSTS {
            assert!(!GLOBAL_BORROW_SLOTS.contains(&h), "{h}");
        }
    }

    /// A WAD v3 archive holding `files` (path, stored zstd chunk).
    fn wad_bytes(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut head = vec![0u8; 272];
        head[..4].copy_from_slice(b"RW\x03\x04");
        head[268..272].copy_from_slice(&(files.len() as u32).to_le_bytes());
        let mut off = 272 + 32 * files.len();
        let (mut toc, mut data) = (Vec::new(), Vec::new());
        for (p, chunk) in files {
            let usz = decompress(chunk).unwrap().len();
            toc.extend_from_slice(&path_hash(p).to_le_bytes());
            toc.extend_from_slice(&(off as u32).to_le_bytes());
            toc.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
            toc.extend_from_slice(&(usz as u32).to_le_bytes());
            toc.extend_from_slice(&[3, 0, 0, 0]);
            toc.extend_from_slice(&xx3(chunk).to_le_bytes());
            data.extend_from_slice(chunk);
            off += chunk.len();
        }
        [head, toc, data].concat()
    }

    /// The chunks of `built` for `rel`, read back as the game would: (path, decompressed).
    fn read_back(
        built: &[BuiltWad],
        rel: &str,
        wad: &[u8],
        paths: &[&str],
    ) -> Vec<(String, Vec<u8>)> {
        let toc = super::super::wad::toc_of_bytes(wad).unwrap();
        let chunks = &built.iter().find(|(r, _)| r == rel).unwrap().1;
        chunks
            .iter()
            .map(|(off, data)| {
                let p = paths
                    .iter()
                    .find(|p| toc.get(&path_hash(p)).is_some_and(|s| s.off as u64 == *off))
                    .unwrap();
                let slot = toc[&path_hash(p)];
                // the chunk is the slot's size and checksum exactly
                assert_eq!(data.len(), slot.csz as usize);
                assert_eq!(xx3(data), slot.ck);
                let bin = decompress(data).unwrap();
                assert_eq!(bin.len(), slot.usz as usize);
                (p.to_string(), bin)
            })
            .collect()
    }

    #[test]
    fn minions_are_built_in_their_slot_or_hosted_in_global() {
        let dir = std::env::temp_dir().join(format!("overseer-normal-map-{}", std::process::id()));
        let final_dir = dir.join("FINAL");
        std::fs::create_dir_all(final_dir.join("Maps/Shipping")).unwrap();
        let events = game_events();
        // order melee: stored with room to spare, so the renamed BIN fits; chaos melee:
        // stored as tightly as it gets, at a size where the checksum solver needs more room than
        // renaming frees, so it can't; order ranged: no winter event
        let loose = minion_bin(&events, 1500);
        let tight = (600..2000)
            .map(|n| bin_with(&events, n, true))
            .find(|b| {
                let csz = make_frame(b, 22).unwrap().len();
                let renamed = make_frame(&neutral_event_names(b).unwrap().0, 22).unwrap();
                renamed.len() + 8 > super::super::wad::prefix_budget(csz)
            })
            .unwrap();
        // as a negative (fastest) level leaves it: nearly as big as the BIN
        let roomy = |bin: &[u8]| make_frame(bin, -1000).unwrap();
        let plain = minion_bin(&[("BloomMinions", 24)], 300);
        let map_files = vec![
            (MINION_BINS[0], roomy(&loose)),
            (MINION_BINS[4], make_frame(&tight, 22).unwrap()),
            (MINION_BINS[1], make_frame(&plain, 3).unwrap()),
        ];
        let map = wad_bytes(&map_files);
        std::fs::write(final_dir.join(MAP_WAD), &map).unwrap();
        let texture = |seed: u64| {
            let mut x = seed | 1;
            let t: Vec<u8> = (0..20_000)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    x as u8
                })
                .collect();
            make_frame(&t, 3).unwrap()
        };
        let global_files = vec![
            (GLOBAL_BORROW_SLOTS[0], texture(1)),
            (GLOBAL_HOSTS[0], texture(2)),
            (GLOBAL_HOSTS[1], texture(3)),
        ];
        let global = wad_bytes(&global_files);
        std::fs::write(final_dir.join(GLOBAL_WAD), &global).unwrap();

        let built = build(&final_dir).unwrap();
        let rels: Vec<&str> = built.iter().map(|(r, _)| r.as_str()).collect();
        assert_eq!(rels, [GLOBAL_WAD, MAP_WAD]);

        let in_map = read_back(&built, MAP_WAD, &map, &MINION_BINS);
        assert_eq!(in_map.len(), 2, "the minion with no winter event stays");
        let (neutral, _) = neutral_event_names(&loose).unwrap();
        assert!(in_map.contains(&(MINION_BINS[0].to_string(), neutral)));
        // chaos melee: a link to the first host
        let (_, stub) = in_map.iter().find(|(p, _)| p == MINION_BINS[4]).unwrap();
        let stub = PropBin::parse(stub).unwrap();
        assert_eq!(stub.dependencies, [GLOBAL_HOSTS[0].as_bytes().to_vec()]);
        // and the host holds it, renamed, padded with a harmless object
        let in_global = read_back(&built, GLOBAL_WAD, &global, &GLOBAL_HOSTS);
        assert_eq!(in_global.len(), 1);
        let hosted = PropBin::parse(&in_global[0].1).unwrap();
        let (neutral, _) = neutral_event_names(&tight).unwrap();
        let orig = PropBin::parse(&neutral).unwrap();
        assert_eq!(hosted.objects[0], orig.objects[0]);
        assert!(object_fields(&hosted.objects[0]).is_some());
        assert!(!in_global[0]
            .1
            .windows(WINTER_MINIONS.len())
            .any(|w| w == WINTER_MINIONS.as_bytes()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn map_chunks_join_a_skin_build_of_the_same_wads() {
        let mut built: Vec<BuiltWad> = vec![
            (GLOBAL_WAD.into(), vec![(10, vec![1; 4])]),
            (MAP_WAD.into(), vec![(500, vec![2; 10])]),
        ];
        merge_into(
            &mut built,
            vec![
                (GLOBAL_WAD.into(), vec![(50, vec![5; 5])]),
                (
                    "maps/shipping/map11.wad.client".into(),
                    vec![(100, vec![3; 5]), (505, vec![4; 5])],
                ),
            ],
        );
        assert_eq!(built.len(), 2);
        assert_eq!(built[0].1, vec![(10, vec![1; 4]), (50, vec![5; 5])]);
        // the one at 505 overlaps the skin's slot at 500: the skin's stays
        assert_eq!(built[1].1, vec![(100, vec![3; 5]), (500, vec![2; 10])]);

        let mut no_skin: Vec<BuiltWad> = Vec::new();
        merge_into(
            &mut no_skin,
            vec![(MAP_WAD.into(), vec![(100, vec![3; 5])])],
        );
        assert_eq!(
            no_skin,
            vec![(MAP_WAD.to_string(), vec![(100, vec![3; 5])])]
        );
    }

    /// Against the League installed on this computer: builds the chunks (reads the game's files,
    /// writes nothing). `cargo test --lib normal_map_real -- --ignored --nocapture`
    #[test]
    #[ignore = "needs League installed"]
    fn normal_map_real_install() {
        let final_dir = Path::new("C:/Riot Games/League of Legends/Game/DATA/FINAL");
        let started = std::time::Instant::now();
        let built = build(final_dir).unwrap();
        for (rel, chunks) in &built {
            println!("{rel}: {} chunk(s)", chunks.len());
        }
        println!("in {:.1} s", started.elapsed().as_secs_f32());
        let map = built.iter().find(|(r, _)| r == MAP_WAD).unwrap();
        assert_eq!(map.1.len(), MINION_BINS.len());
    }
}
