//! Skins for replays: League's replay viewer loads a champion's WAD like a game does, so the
//! patched WAD (a skin built in as skin 0) shows every unit of that champion in that skin,
//! whatever the replay recorded. Driven from the command line through ignored tests; uses the
//! app's own swap state (`%APPDATA%/bigfatlp.overseer/wad-swap.json`), so the app puts the
//! originals back after a crash too.
//!
//! ```text
//! # build skin N of a champion (kept in skins-built, reused per patch) and swap it in
//! RS_CHAMPION=MissFortune RS_SKIN=9 [RS_GEAR=0] [RS_DEFAULTS=1] [RS_NORMAL_MAP=0] \
//!     cargo test --lib replay_skin_in -- --ignored --nocapture
//! # ... launch the replay directly, capture ...
//! cargo test --lib replay_skin_out -- --ignored --nocapture
//! ```
//!
//! `RS_MIRROR=<dir>` (same volume as the game) leaves the game's folder alone: it makes a
//! copy of the Game folder there with the WADs hard-linked and the patched ones written, to
//! launch the replay from (works while other replays hold the game's WADs open).
//!
//! The usual Summoner's Rift is built in by default (`RS_NORMAL_MAP=0`: the game's event map), as
//! the app's switch builds it (usual minions,
//! and the usual ground under the event map skin: skins/default_rift.rs). `RS_DEFAULT_MAP`,
//! `RS_MAP_GEO`: failed experiments (they crash the replay), kept for the record. `RS_SKIN` unset: no champion skin. `RS_LIST=1`: list the champion's skins.
//!
//! `RS_DEFAULTS=1` also makes every other skin of the champion load skin 0 (for a replay whose
//! player wore a skin).

use std::path::PathBuf;
use std::time::Instant;

use super::skins::{builder, generate, normal_map, store};
use super::swap::{BuiltWad, Swapper};

const MAP: u32 = 11;

fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").expect("APPDATA")).join("bigfatlp.overseer")
}

fn final_dir() -> PathBuf {
    let f = std::env::var("RS_FINAL")
        .unwrap_or_else(|_| r"C:\Riot Games\League of Legends\Game\DATA\FINAL".into());
    PathBuf::from(f)
}

fn swapper() -> Swapper {
    Swapper::new(final_dir(), data_dir().join("wad-swap.json"))
}

/// A WAD build's chunks, cached by name and the game build (`RS_WAD_CACHE`, default
/// tools/replay/mirrors/_wadcache): the same champion in default skins and the usual map give the same
/// bytes in every replay copy, so only a new champion or a new game build is generated (about 0.7 s a
/// champion and 7 s for the map otherwise).
fn cached(name: &str, gen: impl FnOnce() -> Vec<BuiltWad>) -> Vec<BuiltWad> {
    use std::io::{Read, Write};
    let fd = final_dir();
    let exe = fd
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("League of Legends.exe");
    let stamp = std::fs::metadata(&exe).ok().and_then(|m| {
        Some((
            m.len(),
            m.modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_secs(),
        ))
    });
    let Some((len, secs)) = stamp else {
        return gen();
    };
    let dir = std::env::var("RS_WAD_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join("tools")
                .join("replay")
                .join("mirrors")
                .join("_wadcache")
        });
    let f = dir.join(format!("{name}_{len}_{secs}.bin"));
    let rd = |b: &[u8], i: &mut usize| -> Option<u64> {
        let v = u64::from_le_bytes(b.get(*i..*i + 8)?.try_into().ok()?);
        *i += 8;
        Some(v)
    };
    if let Ok(mut fh) = std::fs::File::open(&f) {
        let mut b = Vec::new();
        if fh.read_to_end(&mut b).is_ok() {
            let parse = || -> Option<Vec<BuiltWad>> {
                let mut i = 0;
                let mut out = Vec::new();
                for _ in 0..rd(&b, &mut i)? {
                    let n = rd(&b, &mut i)? as usize;
                    let rel = String::from_utf8(b.get(i..i + n)?.to_vec()).ok()?;
                    i += n;
                    let mut chunks = Vec::new();
                    for _ in 0..rd(&b, &mut i)? {
                        let off = rd(&b, &mut i)?;
                        let n = rd(&b, &mut i)? as usize;
                        chunks.push((off, b.get(i..i + n)?.to_vec()));
                        i += n;
                    }
                    out.push((rel, chunks));
                }
                (i == b.len()).then_some(out)
            };
            if let Some(v) = parse() {
                return v;
            }
        }
    }
    let v = gen();
    let mut b: Vec<u8> = Vec::new();
    b.extend((v.len() as u64).to_le_bytes());
    for (rel, chunks) in &v {
        b.extend((rel.len() as u64).to_le_bytes());
        b.extend(rel.as_bytes());
        b.extend((chunks.len() as u64).to_le_bytes());
        for (off, d) in chunks {
            b.extend(off.to_le_bytes());
            b.extend((d.len() as u64).to_le_bytes());
            b.extend(d);
        }
    }
    let tmp = f.with_extension(format!("tmp{}", std::process::id()));
    if std::fs::create_dir_all(&dir).is_ok()
        && std::fs::File::create(&tmp)
            .and_then(|mut h| h.write_all(&b))
            .is_ok()
    {
        let _ = std::fs::rename(&tmp, &f);
    }
    v
}

fn env_u32(key: &str, default: u32) -> u32 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// The build of one skin, kept per patch in the app's `skins-built` (shared with the app).
fn skin_build(champion: &str, n: u32, gear: u32) -> anyhow::Result<Vec<BuiltWad>> {
    let fd = final_dir();
    let path = store::path_of(
        &data_dir().join("skins-built"),
        champion,
        n,
        gear,
        Some(MAP),
    );
    if let Some(wads) = store::load(&path, &fd) {
        println!(
            "{champion} skin {n} g{gear}: kept build reused ({})",
            path.display()
        );
        return Ok(wads);
    }
    let started = Instant::now();
    let mut b = builder::Builder::new(&fd, Some(MAP))?;
    let pkg = generate::skin_package(&fd, champion, n, gear as usize)?;
    b.add_package(&pkg, &format!("{champion} skin {n}"));
    let build = b.finish()?;
    anyhow::ensure!(!build.skins.is_empty(), "the skin could not be placed");
    println!(
        "{champion} skin {n} g{gear}: built in {:.1} s",
        started.elapsed().as_secs_f32()
    );
    let mut read: Vec<String> = build.wads.iter().map(|(r, _)| r.clone()).collect();
    if let Ok(p) = generate::champion_wad(&fd, champion) {
        if let Ok(r) = p.strip_prefix(&fd) {
            read.push(r.to_string_lossy().replace('\\', "/"));
        }
    }
    read.push("Global.wad.client".into());
    read.push(format!("Maps/Shipping/Map{MAP}.wad.client"));
    read.sort();
    read.dedup();
    if let Some(set) = store::read_set(&fd, &read) {
        store::save(&path, &set, &build.wads)?;
    }
    Ok(build.wads)
}

/// A copy of the game folder at `dir` for a replay with the skin: the game's WADs hard-linked
/// (nothing written to them), the other files copied, the built WADs written as new files.
/// The game install is only read, so this works while other games or replays run.
fn mirror(dir: &std::path::Path, built: &[BuiltWad]) -> anyhow::Result<()> {
    let fd = final_dir();
    anyhow::ensure!(
        !swapper().is_swapped_in()?,
        "a patched WAD is in the game's folder"
    );
    let game = fd.parent().unwrap().parent().unwrap().to_path_buf();
    if dir.exists() {
        let ps = dir.join("Config").join("PersistedSettings.json");
        if let Ok(m) = std::fs::metadata(&ps) {
            let mut perm = m.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            std::fs::set_permissions(&ps, perm)?;
        }
        std::fs::remove_dir_all(dir)?;
    }
    let keys: Vec<String> = built.iter().map(|(r, _)| r.to_lowercase()).collect();
    let mut stack = vec![game.clone()];
    let (mut links, mut copies) = (0, 0u64);
    while let Some(d) = stack.pop() {
        let rel_dir = d.strip_prefix(&game)?.to_path_buf();
        if rel_dir.as_os_str() == "Logs" {
            continue;
        }
        std::fs::create_dir_all(dir.join(&rel_dir))?;
        for e in std::fs::read_dir(&d)? {
            let e = e?;
            let p = e.path();
            if e.file_type()?.is_dir() {
                stack.push(p);
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if name.contains(".overseer-") {
                continue;
            }
            let rel = p.strip_prefix(&game)?;
            let dst = dir.join(rel);
            let under_final = p
                .strip_prefix(&fd)
                .map(|r| r.to_string_lossy().replace('\\', "/").to_lowercase())
                .ok();
            if under_final.as_ref().is_some_and(|r| keys.contains(r)) {
                continue; // written below
            }
            // the exe and dlls are only read: linked like the WADs (a copy cost ~0.5 GB and a hash)
            let lname = name.to_lowercase();
            if lname.ends_with(".wad.client")
                || (rel_dir.as_os_str() != "Config"
                    && (lname.ends_with(".exe") || lname.ends_with(".dll"))
                    && std::fs::hard_link(&p, &dst).is_ok())
            {
                if lname.ends_with(".wad.client") {
                    std::fs::hard_link(&p, &dst)?;
                }
                links += 1;
            } else {
                copies += std::fs::copy(&p, &dst)?;
            }
        }
    }
    // the replay settings (RS_CONFIG: a folder with game.cfg and PersistedSettings.json; a direct
    // launch reads them from Game/Config): window, sound, frame cap, replay API, director off
    if let Ok(cfg) = std::env::var("RS_CONFIG") {
        for name in ["game.cfg", "PersistedSettings.json"] {
            let dst = dir.join("Config").join(name);
            if let Ok(m) = std::fs::metadata(&dst) {
                let mut perm = m.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                perm.set_readonly(false);
                std::fs::set_permissions(&dst, perm)?;
            }
            std::fs::copy(std::path::Path::new(&cfg).join(name), &dst)?;
            if name == "PersistedSettings.json" {
                let mut perm = std::fs::metadata(&dst)?.permissions();
                perm.set_readonly(true);
                std::fs::set_permissions(&dst, perm)?;
            }
        }
    }
    let t = Instant::now();
    // a patched WAD is the same bytes in every copy with the same source file and patch, so it is
    // written once into the pool (RS_PATCHED_POOL, default <copies>/_pool, same volume) and
    // hard-linked into each copy; never when a later step writes into a patched WAD
    let pool = std::env::var("RS_PATCHED_POOL")
        .map(PathBuf::from)
        .unwrap_or_else(|_| dir.parent().unwrap_or(dir).join("_pool"));
    let shareable = env_u32("RS_MAP_GEO", 0) == 0 && env_u32("RS_DEFAULT_MAP", 0) == 0;
    let mut pooled = 0;
    for (rel, chunks) in built {
        let dst = dir.join("DATA").join("FINAL").join(rel);
        if shareable && link_patched(&fd, rel, chunks, &pool, &dst).is_ok() {
            pooled += 1;
            continue;
        }
        let _ = std::fs::remove_file(&dst);
        write_patched(&fd.join(rel), chunks, &dst)?;
    }
    println!(
        "mirror {}: {links} files linked, {:.0} MB of other files copied, {} patched WAD(s) ({pooled} linked from the pool) in {:.1} s",
        dir.display(),
        copies as f64 / 1e6,
        built.len(),
        t.elapsed().as_secs_f32()
    );
    Ok(())
}

/// `src` with `chunks` written over it, at `dst`.
fn write_patched(
    src: &std::path::Path,
    chunks: &[(u64, Vec<u8>)],
    dst: &std::path::Path,
) -> anyhow::Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    std::fs::copy(src, dst)?;
    let mut f = std::fs::OpenOptions::new().write(true).open(dst)?;
    for (off, data) in chunks {
        f.seek(SeekFrom::Start(*off))?;
        f.write_all(data)?;
    }
    f.sync_all()?;
    Ok(())
}

/// The patched WAD hard-linked from the pool, written there first when it is not yet. Its name
/// keys the source file (path, size, modified time) and the patch bytes and offsets.
fn link_patched(
    fd: &std::path::Path,
    rel: &str,
    chunks: &[(u64, Vec<u8>)],
    pool: &std::path::Path,
    dst: &std::path::Path,
) -> anyhow::Result<()> {
    use super::skins::wad::xx3;
    let src = fd.join(rel);
    let m = std::fs::metadata(&src)?;
    let mtime = m
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    let mut key = format!("{}|{}|{mtime}", rel.to_lowercase(), m.len()).into_bytes();
    for (off, data) in chunks {
        key.extend_from_slice(&off.to_le_bytes());
        key.extend_from_slice(&xx3(data).to_le_bytes());
        key.extend_from_slice(&(data.len() as u64).to_le_bytes());
    }
    let file = std::path::Path::new(rel)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let pp = pool.join(format!("patched_{:016x}_{file}", xx3(&key)));
    if !pp.exists() {
        std::fs::create_dir_all(pool)?;
        let tmp = pool.join(format!(
            "{}.tmp{}",
            pp.file_name().unwrap().to_string_lossy(),
            std::process::id()
        ));
        write_patched(&src, chunks, &tmp)?;
        if std::fs::rename(&tmp, &pp).is_err() {
            let _ = std::fs::remove_file(&tmp); // another build pooled it just now
        }
    }
    let _ = std::fs::remove_file(dst);
    std::fs::hard_link(&pp, dst)?;
    Ok(())
}

/// MapSkin objects of a map BIN, and the property naming the skin.
const MAP_SKIN_CLASS: u32 = 0xcd19_ef3c;
const MAP_SKIN_NAME: u32 = 0x8d39_bde6;
/// A map skin's setup paths: map container (geometry), objects CFG, navgrid, cubemap,
/// particles INI, grass tint.
const MAP_SETUP_FIELDS: [u32; 6] = [
    0x960e_fd81,
    0xe128_1da0,
    0x6324_2493,
    0xd0a4_e40b,
    0x9e14_bd6f,
    0xbac3_a0fa,
];

/// `map_bin` with MapSkins given the `Default` skin's properties (their own name kept), so the
/// usual map loads whichever skin the game picks (Snowdown's `Milkshake_SRS`...). The BIN must
/// stay within `budget` bytes (its slot): the skins that grow it least go first, and a skin
/// that does not fit is left as it is. Returns the new BIN, the skins changed and those left.
pub fn map_skins_default(
    map_bin: &[u8],
    budget: usize,
) -> anyhow::Result<(Vec<u8>, Vec<String>, Vec<String>)> {
    use super::skins::fields::object_fields;
    use super::skins::propbin::PropBin;
    let mut bin = PropBin::parse(map_bin)?;
    let name_of = |blob: &[u8]| -> String {
        object_fields(blob)
            .and_then(|fs| {
                fs.into_iter()
                    .find(|f| f.name == MAP_SKIN_NAME && f.kind == 16)
            })
            .map(|f| String::from_utf8_lossy(&f.value(blob)[2..]).into_owned())
            .unwrap_or_else(|| format!("{:08x}", u32::from_le_bytes(blob[..4].try_into().unwrap())))
    };
    let default = (0..bin.objects.len())
        .find(|&i| bin.classes[i] == MAP_SKIN_CLASS && name_of(&bin.objects[i]) == "Default")
        .ok_or_else(|| anyhow::anyhow!("no Default map skin"))?;
    let dblob = bin.objects[default].clone();
    let dfields = object_fields(&dblob).ok_or_else(|| anyhow::anyhow!("bad Default skin"))?;
    // RS_MAP_FIELDS=all: every property Default's (crashed the replay); else only the setup's
    // paths (as the community map mods do): geometry, objects, navgrid, cubemap, particles,
    // grass tint. A path the skin lacks is added.
    // RS_MAP_FIELDS=<hex,hex>: those properties only (bisecting)
    let picked: Vec<u32> = std::env::var("RS_MAP_FIELDS")
        .ok()
        .filter(|v| v != "all")
        .map(|v| {
            v.split(',')
                .filter_map(|h| u32::from_str_radix(h.trim(), 16).ok())
                .collect()
        })
        .unwrap_or_default();
    let only: Option<&[u32]> = if std::env::var("RS_MAP_FIELDS").as_deref() == Ok("all") {
        None
    } else if !picked.is_empty() {
        Some(&picked)
    } else {
        Some(&MAP_SETUP_FIELDS)
    };
    // RS_MAP_SKINS=<name,name>: those map skins only (bisecting)
    let skins: Option<Vec<String>> = std::env::var("RS_MAP_SKINS")
        .ok()
        .map(|v| v.split(',').map(|n| n.trim().to_string()).collect());
    let as_default = |blob: &[u8]| -> Vec<u8> {
        let own = object_fields(blob).unwrap_or_default();
        let mut parts: Vec<Vec<u8>> = Vec::new();
        match only {
            None => {
                for f in &dfields {
                    match own
                        .iter()
                        .find(|o| o.name == MAP_SKIN_NAME && f.name == MAP_SKIN_NAME)
                    {
                        Some(o) => parts.push(o.bytes(blob).to_vec()),
                        None => parts.push(f.bytes(&dblob).to_vec()),
                    }
                }
            }
            Some(names) => {
                for o in &own {
                    match dfields
                        .iter()
                        .find(|d| d.name == o.name && names.contains(&o.name))
                    {
                        Some(d) => parts.push(d.bytes(&dblob).to_vec()),
                        None => parts.push(o.bytes(blob).to_vec()),
                    }
                }
                for d in &dfields {
                    if names.contains(&d.name) && !own.iter().any(|o| o.name == d.name) {
                        parts.push(d.bytes(&dblob).to_vec());
                    }
                }
            }
        }
        let mut out = blob[..4].to_vec(); // its own path
        out.extend_from_slice(&(parts.len() as u16).to_le_bytes());
        for p in parts {
            out.extend_from_slice(&p);
        }
        out
    };
    let mut cands: Vec<(i64, usize, Vec<u8>)> = (0..bin.objects.len())
        .filter(|&i| bin.classes[i] == MAP_SKIN_CLASS && i != default)
        .filter(|&i| {
            skins
                .as_ref()
                .is_none_or(|s| s.contains(&name_of(&bin.objects[i])))
        })
        .map(|i| {
            let new = as_default(&bin.objects[i]);
            (new.len() as i64 - bin.objects[i].len() as i64, i, new)
        })
        .collect();
    cands.sort_by_key(|c| c.0);
    let mut size = map_bin.len() as i64;
    let (mut changed, mut left) = (Vec::new(), Vec::new());
    for (delta, i, new) in cands {
        let name = name_of(&bin.objects[i]);
        // the skins that free room all go in; one that takes room only while it fits
        if delta > 0 && size + delta > budget as i64 {
            left.push(name);
            continue;
        }
        size += delta;
        bin.objects[i] = new;
        changed.push(name);
    }
    anyhow::ensure!(
        size <= budget as i64 || size == map_bin.len() as i64,
        "the map BIN frees only {} bytes, {} needed",
        map_bin.len() as i64 - size,
        map_bin.len() - budget
    );
    Ok((bin.to_bytes()?, changed, left))
}

/// In the mirror at `dir`: Map11's map BIN rebuilt by [`map_skins_default`] and written into its
/// own slot of the mirror's copy of the map WAD, keeping the slot's size and checksum (the game
/// crashes at start when a WAD's table of contents changes).
fn default_map(dir: &std::path::Path, built: &[BuiltWad]) -> anyhow::Result<()> {
    use super::skins::chunks::aligned;
    use super::skins::payload::pad_prop_exact;
    use super::skins::wad::{decompress, path_hash, read_slot, toc_of_file, xx3};
    use std::io::{Seek, SeekFrom, Write};
    let rel = normal_map::MAP_WAD;
    let wad = dir.join("DATA").join("FINAL").join(rel);
    if !built.iter().any(|(r, _)| r.eq_ignore_ascii_case(rel)) {
        // a hard link to the game's file: never write through it
        std::fs::remove_file(&wad)?;
        std::fs::copy(final_dir().join(rel), &wad)?;
    }
    let path = "data/maps/shipping/map11/map11.bin";
    let slot = *toc_of_file(&wad)?
        .get(&path_hash(path))
        .ok_or_else(|| anyhow::anyhow!("no map11.bin"))?;
    let stored = read_slot(&wad, &slot)?;
    anyhow::ensure!(
        slot.kind == 3 && xx3(&stored) == slot.ck,
        "map11.bin is not the game's"
    );
    let t = Instant::now();
    // the BIN keeps its slot's size: what the skins free is filled with a padding object
    // (21 bytes at least), so the changes must free that much in all
    let budget = slot.usz as usize - super::skins::propbin::dummy_entry_cost(0);
    let (new_bin, changed, left) = if let Ok(r) = std::env::var("RS_MAP_REPLACE") {
        // "from|to", same length, once: one content change with the TOC left as the game's
        let (from, to) = r
            .split_once('|')
            .ok_or_else(|| anyhow::anyhow!("from|to"))?;
        anyhow::ensure!(
            from.len() == to.len(),
            "RS_MAP_REPLACE must keep the length"
        );
        let mut b = decompress(&stored)?;
        let at = b
            .windows(from.len())
            .position(|w| w == from.as_bytes())
            .ok_or_else(|| anyhow::anyhow!("{from} not in map11.bin"))?;
        b[at..at + to.len()].copy_from_slice(to.as_bytes());
        (b, vec![format!("{from} -> {to} at {at}")], Vec::new())
    } else if env_u32("RS_MAP_NOOP", 0) == 1 {
        (decompress(&stored)?, Vec::new(), Vec::new()) // the game's BIN re-stored: a control
    } else {
        map_skins_default(&decompress(&stored)?, budget)?
    };
    let padded = pad_prop_exact(&new_bin, slot.usz as usize, 100)?;
    let (data, level) = aligned(&padded, &slot, "Map11|default-map", 19)?;
    let mut f = std::fs::OpenOptions::new().write(true).open(&wad)?;
    f.seek(SeekFrom::Start(slot.off as u64))?;
    f.write_all(&data)?;
    f.sync_all()?;
    println!(
        "map11.bin: {} map skins given Default's setup in {:.1} s (zstd {level}): {changed:?}; left: {left:?}",
        changed.len(),
        t.elapsed().as_secs_f32()
    );
    Ok(())
}

/// Class of a map container (in `<container>.materials.bin`), of a static material, and the
/// container's geometry path property.
const MAP_CONTAINER_CLASS: u32 = 0xdde8_c114;
const STATIC_MATERIAL_CLASS: u32 = 0xff9d_3409;
const CONTAINER_MAP_PATH: u32 = 0xcc5e_808a;

/// `active` container's materials BIN drawing `geometry`'s mesh: its container object's geometry
/// path made `geometry`'s, the static materials only its own mesh used dropped, and those of
/// `geometry` it lacks added. Everything else (the event's placeables: Snowdown's train, base
/// doors, aurora; the replay crashes without them) stays.
fn container_with_geometry_of(active_bin: &[u8], geometry_bin: &[u8]) -> anyhow::Result<Vec<u8>> {
    use super::skins::fields::object_fields;
    use super::skins::propbin::PropBin;
    use std::collections::HashSet;
    let mut act = PropBin::parse(active_bin)?;
    let geo = PropBin::parse(geometry_bin)?;
    let paths =
        |b: &PropBin| -> HashSet<u32> { (0..b.objects.len()).map(|i| b.object_path(i)).collect() };
    let (act_paths, geo_paths) = (paths(&act), paths(&geo));
    let gi = (0..geo.objects.len())
        .find(|&i| geo.classes[i] == MAP_CONTAINER_CLASS)
        .ok_or_else(|| anyhow::anyhow!("no container in the geometry's BIN"))?;
    let gblob = &geo.objects[gi];
    let gpath = object_fields(gblob)
        .and_then(|fs| fs.into_iter().find(|f| f.name == CONTAINER_MAP_PATH))
        .map(|f| f.bytes(gblob).to_vec())
        .ok_or_else(|| anyhow::anyhow!("the geometry's container has no geometry path"))?;
    let mut classes = Vec::new();
    let mut objects = Vec::new();
    let (mut dropped, mut added) = (0, 0);
    // RS_MAP_DROP_BYTES: drop only about this many bytes of the active mesh's own materials
    // (default: all of them)
    let mut drop_left = std::env::var("RS_MAP_DROP_BYTES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(usize::MAX);
    for (c, blob) in act.classes.iter().zip(&act.objects) {
        let path = u32::from_le_bytes(blob[..4].try_into().unwrap());
        if *c == STATIC_MATERIAL_CLASS && !geo_paths.contains(&path) && drop_left > 0 {
            drop_left = drop_left.saturating_sub(blob.len() + 8);
            dropped += 1;
            continue;
        }
        let blob = if *c == MAP_CONTAINER_CLASS {
            let fs = object_fields(blob).ok_or_else(|| anyhow::anyhow!("bad container"))?;
            let mut out = blob[..6].to_vec();
            for f in &fs {
                if f.name == CONTAINER_MAP_PATH {
                    out.extend_from_slice(&gpath);
                } else {
                    out.extend_from_slice(f.bytes(blob));
                }
            }
            out
        } else {
            blob.clone()
        };
        classes.push(*c);
        objects.push(blob);
    }
    for (c, blob) in geo.classes.iter().zip(&geo.objects) {
        let path = u32::from_le_bytes(blob[..4].try_into().unwrap());
        if *c == STATIC_MATERIAL_CLASS && !act_paths.contains(&path) {
            classes.push(*c);
            objects.push(blob.clone());
            added += 1;
        }
    }
    println!(
        "container: geometry {:?}, {dropped} materials dropped, {added} added",
        String::from_utf8_lossy(&gpath[7..])
    );
    act.classes = classes;
    act.objects = objects;
    // RS_MAP_DEP=1: instead of copying the geometry's materials, load its whole BIN as a
    // dependency (its cubemap probes and other objects the mesh may need come with it)
    if env_u32("RS_MAP_DEP", 0) == 1 {
        let geo_name = String::from_utf8_lossy(&gpath[7..]).to_lowercase();
        let dep = format!("data/{geo_name}.materials.bin");
        act.dependencies.push(dep.clone().into_bytes());
        let added_paths: HashSet<u32> = geo
            .objects
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                geo.classes[*i] == STATIC_MATERIAL_CLASS
                    && !act_paths.contains(&geo.object_path(*i))
            })
            .map(|(i, _)| geo.object_path(i))
            .collect();
        let keep: Vec<bool> = (0..act.objects.len())
            .map(|i| !added_paths.contains(&act.object_path(i)))
            .collect();
        let mut k = keep.iter();
        act.classes.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        act.objects.retain(|_| *k.next().unwrap());
        println!("container: {dep} loaded as a dependency instead");
    }
    act.to_bytes()
}

/// In the mirror at `dir`: the `active` container (`RS_MAP_ACTIVE`, Snowdown's Milkshake_SRS)
/// drawn with `geometry`'s mesh (`RS_MAP_GEOMETRY`, Base_SRX), in place in its slot.
fn geometry_map(dir: &std::path::Path, built: &[BuiltWad]) -> anyhow::Result<()> {
    use super::skins::chunks::aligned;
    use super::skins::payload::pad_prop_exact;
    use super::skins::wad::{decompress, path_hash, read_slot, toc_of_file, xx3};
    use std::io::{Seek, SeekFrom, Write};
    let active = std::env::var("RS_MAP_ACTIVE").unwrap_or_else(|_| "Milkshake_SRS".into());
    let geometry = std::env::var("RS_MAP_GEOMETRY").unwrap_or_else(|_| "Base_SRX".into());
    let rel = normal_map::MAP_WAD;
    let wad = dir.join("DATA").join("FINAL").join(rel);
    if !built.iter().any(|(r, _)| r.eq_ignore_ascii_case(rel)) {
        std::fs::remove_file(&wad)?; // a hard link to the game's file: never write through it
        std::fs::copy(final_dir().join(rel), &wad)?;
    }
    let toc = toc_of_file(&wad)?;
    let read = |name: &str| -> anyhow::Result<(super::skins::wad::Slot, Vec<u8>)> {
        let p = format!(
            "data/maps/mapgeometry/map11/{}.materials.bin",
            name.to_lowercase()
        );
        let slot = *toc
            .get(&path_hash(&p))
            .ok_or_else(|| anyhow::anyhow!("no {p}"))?;
        let stored = read_slot(&wad, &slot)?;
        anyhow::ensure!(
            slot.kind == 3 && xx3(&stored) == slot.ck,
            "{p} is not the game's"
        );
        Ok((slot, decompress(&stored)?))
    };
    let (slot, act) = read(&active)?;
    let (_, geo) = read(&geometry)?;
    let t = Instant::now();
    let new_bin = container_with_geometry_of(&act, &geo)?;
    let padded = pad_prop_exact(&new_bin, slot.usz as usize, 100)?;
    let (data, level) = aligned(&padded, &slot, &format!("Map11|{active}|as|{geometry}"), 3)?;
    let mut f = std::fs::OpenOptions::new().write(true).open(&wad)?;
    f.seek(SeekFrom::Start(slot.off as u64))?;
    f.write_all(&data)?;
    f.sync_all()?;
    println!(
        "{active}.materials.bin: drawn with {geometry}'s mesh ({} -> {} bytes, zstd {level}) in {:.1} s",
        act.len(),
        new_bin.len(),
        t.elapsed().as_secs_f32()
    );
    Ok(())
}

#[test]
#[ignore = "changes the game's WADs (restorably): run by hand"]
fn replay_skin_in() {
    let champion = std::env::var("RS_CHAMPION").unwrap_or_else(|_| "MissFortune".into());
    let n = env_u32("RS_SKIN", 0);
    let gear = env_u32("RS_GEAR", 0);
    let fd = final_dir();
    let sw = swapper();
    assert!(!sw.is_swapped_in().unwrap(), "an earlier swap is still in");
    if env_u32("RS_LIST", 0) == 1 {
        println!(
            "skins of {champion}: {:?}",
            generate::skin_numbers(&fd, &champion).unwrap()
        );
        return;
    }
    let started = Instant::now();
    // RS_ALL=1: every skin slot of the champion loads skin n (its own, unchanged BIN): only the
    // champion's WAD changes, whatever skin the replay's player wore. Else: skin n as skin 0
    // through Global (the app's build), which shows only when the player wore skin 0.
    let mut built = if n == 0 {
        Vec::new()
    } else if env_u32("RS_ALL", 0) == 1 {
        let t = Instant::now();
        let (wad, changed, left) = generate::all_as(&fd, &champion, n).unwrap();
        println!(
            "{champion}: {changed} skin slots load skin {n} ({left} too small, left) in {:.1} s",
            t.elapsed().as_secs_f32()
        );
        vec![wad]
    } else {
        skin_build(&champion, n, gear).unwrap()
    };
    if env_u32("RS_DEFAULTS", 0) == 1 {
        let (wad, changed, left) = generate::defaults(&fd, &champion).unwrap();
        println!("defaults: {changed} skins load skin 0, {left} left");
        normal_map::merge_into(&mut built, vec![wad]);
    }
    // RS_DEFAULTS_ALL=Ahri,Garen,...: every skin of each listed champion loads skin 0 (a whole
    // replay's roster in default skins, one mirror; tools/replay/capture.py)
    if let Ok(list) = std::env::var("RS_DEFAULTS_ALL") {
        for c in list.split(',').map(str::trim).filter(|c| !c.is_empty()) {
            // RS_DEFAULTS_LENIENT=1 (the one copy with every champion): a WAD that is no champion (TFTChampion) is
            // left as the game's; a replay roster's champion must always build
            if env_u32("RS_DEFAULTS_LENIENT", 0) == 1 {
                if let Err(e) = generate::all_as(&fd, c, 0) {
                    println!("{c}: left as the game's ({e})");
                    continue;
                }
            }
            let wads = cached(&format!("default_{c}"), || {
                let (wad, changed, left) = generate::all_as(&fd, c, 0).unwrap();
                println!("{c}: {changed} skin slots load skin 0 ({left} left)");
                vec![wad]
            });
            normal_map::merge_into(&mut built, wads);
        }
    }
    // the usual Summoner's Rift (usual ground and minions) unless RS_NORMAL_MAP=0: the default
    // for every replay copy, so labels never see the event map
    if env_u32("RS_NORMAL_MAP", 1) == 1 {
        normal_map::merge_into(
            &mut built,
            cached("normal_map", || normal_map::build(&fd).unwrap()),
        );
    }
    for (rel, chunks) in &built {
        let bytes: usize = chunks.iter().map(|(_, d)| d.len()).sum();
        let size = std::fs::metadata(fd.join(rel))
            .map(|m| m.len())
            .unwrap_or(0);
        println!(
            "  {rel}: {} slot(s), {bytes} bytes written into a copy of {:.2} GB",
            chunks.len(),
            size as f64 / 1e9
        );
    }
    if let Ok(dir) = std::env::var("RS_MIRROR") {
        let dir = std::path::Path::new(&dir);
        mirror(dir, &built).unwrap();
        if env_u32("RS_MAP_GEO", 0) == 1 {
            geometry_map(dir, &built).unwrap();
        }
        if env_u32("RS_DEFAULT_MAP", 0) == 1 {
            default_map(dir, &built).unwrap();
        }
        println!("total {:.1} s", started.elapsed().as_secs_f32());
        return;
    }
    let t = Instant::now();
    let ready = sw.prepare(&built).unwrap();
    println!("prepared {ready:?} in {:.1} s", t.elapsed().as_secs_f32());
    sw.swap_in(&ready).unwrap();
    println!(
        "swapped in; total {:.1} s. Run replay_skin_out when done.",
        started.elapsed().as_secs_f32()
    );
}

#[test]
#[ignore = "changes the game's WADs (restorably): run by hand"]
fn replay_skin_out() {
    let sw = swapper();
    let left = sw.put_back(&super::service::game_running).unwrap();
    println!("all originals back: {} {left:?}", left.nothing());
}
