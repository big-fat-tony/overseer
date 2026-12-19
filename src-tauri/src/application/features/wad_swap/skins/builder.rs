//! Skin packages placed in the game's WADs (Rose's build.py, the skin rules: PatchBuilder._place).
//!
//! A package is a .fantome holding the champion's WAD with the skin as skin 0
//! (`data/characters/<champion>/skins/skin0.bin`) and the files it changes. Nothing in an
//! archive's table of contents changes, so each file goes into an existing zstd slot, aligned to
//! that slot's size and checksum:
//!
//! - skin0.bin is too big for the champion's own skin0 slot once rewritten, so it goes into unused
//!   slots of Global.wad.client (`GLOBAL_BORROW_SLOTS`), and the champion's skin0 slot gets a small
//!   BIN linking to them;
//! - an extra BIN (the animations BIN) goes into a Global slot too;
//! - a mesh goes back into its own slot, trimmed to fit when it has to;
//! - an events bank goes into its own slot, an `_events.bnk` slot of the champion's WAD the skin
//!   does not use, or one of the map's `MAP_EVENTS_DONORS`;
//! - a shared bank (Common.wad.client's) goes into its own slot or one of the map's
//!   `SHARED_BANK_DONORS`, and the map's BIN is pointed at it;
//! - another character's BIN the package changes (Zyra's plants) goes in its own slot, and the
//!   map's copies of it, or in Global slots they link to.
//!
//! Several packages share one build: a package that cannot be placed is left out and the others
//! are kept. Not ported from Rose: GameData edits, and its general rules for custom mods.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use regex::bytes::Regex;

use super::chunks::{aligned, aligned_bnk};
use super::payload::{
    from_latin1, latin1, link_stub, pad_prop_exact, replace_prop_string_values, split_prop,
    trim_skn_to_fit,
};
use super::propbin::PropBin;
use super::wad::{
    decompress, holds_patch, make_frame, path_hash, prefix_budget, read_entry, read_slot,
    toc_of_bytes, toc_of_file, xx3, Slot, Toc,
};

/// Unused TFT / Loot zstd slots in Global.wad.client with known plaintext paths.
pub const GLOBAL_BORROW_SLOTS: [&str; 14] = [
    "ASSETS/UX/TFT/Mograph/Playbooks/Champions/Legend_FullScreen_AurelionSol_2048.tex",
    "ASSETS/UX/TFT/Mograph/Playbooks/Champions/Legend_FullScreen_TwistedFate_2048.tex",
    "ASSETS/UX/TFT/Mograph/Playbooks/Champions/Legend_FullScreen_TahmKench_2048.tex",
    "ASSETS/UX/TFT/Mograph/Playbooks/Champions/Legend_FullScreen_LeeSin_2048.tex",
    "ASSETS/UX/TFT/Mograph/Playbooks/Champions/Legend_FullScreen_Caitlyn_2048.tex",
    "ASSETS/Maps/Particles/TFT/Booms/UnboundLeblanc_Coven/PetStyleTwoLeblanc_Coven_Boom_AlterEgo.skn",
    "ASSETS/Maps/Particles/TFT/Booms/Chibi_Leesin_DragonFist/PetChibiLeeSin_DragonFist_Boom_ANM2.skn",
    "ASSETS/Maps/Particles/TFT/Zooms/Portal2_Worlds2025/TFT_Portal2_Worlds2025_Yunara_Ani_ZoomArrive.skn",
    "ASSETS/Loot/Companions/Ghosty/Loot_Ghosty_Sentinel_Sentinel1_Tier1.tex",
    "ASSETS/Loot/Companions/Buglet/Loot_Buglet_Sentinel_Sentinel1_Tier1.tex",
    "ASSETS/Loot/Companions/Gargoyle/Loot_Gargoyle_Sentinel_Sentinel1_Tier1.tex",
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Lovestruck_Tier3.tex",
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Firecracker_Tier3.tex",
    "ASSETS/Loot/Companions/SGPig/Loot_SGPig_Fuwa_Tier3.tex",
];

/// Per map, `_events.bnk` slots of its WAD that a normal game there does not play, lent to the
/// skin's events banks no slot of the champion's own WAD can hold. Relative to DATA/FINAL.
fn map_events_donors(map_id: Option<u32>) -> &'static [(&'static str, &'static str)] {
    const SR: &str = "Maps/Shipping/Map11.wad.client";
    const HA: &str = "Maps/Shipping/Map12.wad.client";
    match map_id {
        Some(11) => &[
            (
                SR,
                "assets/sounds/wwise2016/sfx/shared/mode_ruby_global_sfx_events.bnk",
            ),
            (
                SR,
                "assets/sounds/wwise2016/sfx/shared/items_sightward_skin09_events.bnk",
            ),
            (
                SR,
                "assets/sounds/wwise2016/sfx/shared/env_map11_bloom2025_events.bnk",
            ),
        ],
        Some(12) => &[
            (
                HA,
                "assets/sounds/wwise2016/sfx/shared/mode_jade_sfx_events.bnk",
            ),
            (
                HA,
                "assets/sounds/wwise2016/sfx/shared/mode_slime2018_sfx_events.bnk",
            ),
            (
                HA,
                "assets/sounds/wwise2016/sfx/shared/items_sightward_skin09_events.bnk",
            ),
            (
                HA,
                "assets/sounds/wwise2016/sfx/shared/env_map11_bloom2025_events.bnk",
            ),
            (
                HA,
                "assets/sounds/wwise2016/sfx/shared/env_map14_sfx_events.bnk",
            ),
        ],
        _ => &[],
    }
}

/// Per map, unused `_events.bnk` slots for the package's shared banks (Common.wad.client's). Only
/// the map BIN points at the lent slot, so a lent path must be exactly as long as the bank's own.
/// `{locale}` is the game's locale.
fn shared_bank_donors(map_id: Option<u32>) -> &'static [(&'static str, &'static str)] {
    match map_id {
        Some(11) => &[(
            "Maps/Shipping/Map11.wad.client",
            "assets/sounds/wwise2016/sfx/shared/mus_map11_seasonal_25s1_boba_events.bnk",
        )],
        Some(12) => &[(
            "Maps/Shipping/Map12.{locale}.wad.client",
            "assets/sounds/wwise2016/vo/en_us/shared/npc_map12_bilgewater_vo_events.bnk",
        )],
        _ => &[],
    }
}

const VO_LOCALES: [&str; 11] = [
    "fr_FR", "de_DE", "es_ES", "it_IT", "ko_KR", "ja_JP", "zh_CN", "pt_BR", "ru_RU", "pl_PL",
    "tr_TR",
];
const SKN_MAGIC: &[u8; 4] = b"\x33\x22\x11\x00";
/// What a custom skin brings of its own: textures, static meshes, skeletons, animations.
const CUSTOM_SKIN_ASSETS: [&[u8]; 6] = [
    b"DDS ",
    b"TEX\x00",
    b"r3d2Mesh",
    b"r3d2sklt",
    b"r3d2anmd",
    b"r3d2canm",
];

/// A game WAD path as a key (Windows paths ignore case).
fn wkey(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The files of a skin package and the champion whose skin 0 it is.
pub struct Package {
    pub champion: String,
    /// Path hash -> (WAD name, decompressed bytes).
    pub files: HashMap<u64, (String, Vec<u8>)>,
}

/// Read a skin package (.fantome / .zip). Fails when no WAD in it holds a champion's skin0.bin.
pub fn read_package(path: &Path) -> Result<Package> {
    let name = file_name(path);
    let mut zip = zip::ZipArchive::new(fs::File::open(path)?)
        .with_context(|| format!("{name}: not a readable skin package"))?;
    // Each layer's rank: the base layer first, then by priority, then by name (META/info.json)
    let mut rank: HashMap<String, usize> = HashMap::new();
    if let Ok(mut meta) = zip.by_name("META/info.json") {
        let mut text = String::new();
        if meta.read_to_string(&mut text).is_ok() {
            if let Ok(json) =
                serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
            {
                if let Some(layers) = json.get("Layers").and_then(|l| l.as_object()) {
                    let mut ordered: Vec<(&String, i64)> = layers
                        .iter()
                        .map(|(k, v)| (k, v.get("Priority").and_then(|p| p.as_i64()).unwrap_or(0)))
                        .collect();
                    ordered.sort_by(|a, b| {
                        (a.0.to_lowercase() != "base", a.1, a.0).cmp(&(
                            b.0.to_lowercase() != "base",
                            b.1,
                            b.0,
                        ))
                    });
                    for (i, (k, _)) in ordered.iter().enumerate() {
                        rank.insert(k.to_lowercase(), i);
                    }
                }
            }
        }
    }
    let mut found = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index(i)?;
        let fname = entry.name().to_string();
        if !fname.to_lowercase().ends_with(".wad.client") {
            continue;
        }
        let parts: Vec<&str> = fname.split(['/', '\\']).collect();
        let folder = if parts.len() > 1 {
            parts[0].to_lowercase()
        } else {
            "wad".into()
        };
        let layer = if folder == "wad" {
            "base".to_string()
        } else if let Some(rest) = folder.strip_prefix("wad_") {
            rest.to_string()
        } else {
            folder
        };
        let r =
            rank.get(&layer)
                .copied()
                .unwrap_or(if layer == "base" { 0 } else { rank.len() + 1 });
        found.push((r, layer, fname));
    }
    found.sort();
    let mut wads: Vec<(String, Vec<u8>, Toc)> = Vec::new();
    for (_, _, fname) in &found {
        let mut raw = Vec::new();
        zip.by_name(fname)?.read_to_end(&mut raw)?;
        let toc =
            toc_of_bytes(&raw).with_context(|| format!("{name}: not a readable skin package"))?;
        let base = fname
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(fname)
            .to_string();
        wads.push((base, raw, toc));
    }
    let hashes: HashSet<u64> = wads
        .iter()
        .flat_map(|(_, _, t)| t.keys().copied())
        .collect();
    let champion = wads
        .iter()
        .map(|(w, _, _)| w.split('.').next().unwrap_or("").to_string())
        .find(|c| hashes.contains(&path_hash(&format!("data/characters/{c}/skins/skin0.bin"))))
        .ok_or_else(|| anyhow!("{name}: no champion's skin0.bin in it (not a skin package)"))?;
    let mut files = HashMap::new();
    for (wname, raw, toc) in &wads {
        for (ph, slot) in toc {
            files.insert(
                *ph,
                (
                    wname.clone(),
                    read_entry(raw, slot).with_context(|| format!("{name}: a damaged file"))?,
                ),
            );
        }
    }
    Ok(Package { champion, files })
}

/// The new stored bytes of one game WAD's changed slots: (offset, bytes).
pub type WadChunks = Vec<(u64, Vec<u8>)>;
type SlotRows = (PathBuf, Vec<(Slot, Vec<u8>)>);

/// The new stored bytes of each changed slot, per game WAD.
#[derive(Default)]
pub struct Build {
    /// Relative path under DATA/FINAL (with `/`) and its chunks, hosts before champions.
    pub wads: Vec<(String, WadChunks)>,
    pub skins: Vec<String>,
}

type Chunk = (PathBuf, Slot, Vec<u8>);

/// What placing one package takes, on copies: a package that fails leaves the build as it was.
#[derive(Clone)]
struct Taken {
    used_pool: HashSet<u64>,
    used_slots: HashSet<(String, u64)>,
    /// (map WAD, slot, the game's BIN, the BIN as the packages so far leave it)
    map_bin: Option<(PathBuf, Slot, Vec<u8>, Vec<u8>)>,
}

pub struct Builder {
    final_dir: PathBuf,
    map_id: Option<u32>,
    champions_dir: PathBuf,
    global_wad: PathBuf,
    pool: Vec<(&'static str, u64, Slot)>,
    taken: Taken,
    chunks: Vec<Chunk>,
    skins: Vec<String>,
    slots: HashMap<String, (Toc, HashSet<u32>)>,
}

impl Builder {
    pub fn new(final_dir: &Path, map_id: Option<u32>) -> Result<Builder> {
        let global_wad = final_dir.join("Global.wad.client");
        let global = toc_of_file(&global_wad)?;
        let pool = GLOBAL_BORROW_SLOTS
            .iter()
            .filter_map(|p| {
                let ph = path_hash(p);
                global
                    .get(&ph)
                    .filter(|e| e.kind == 3 && e.dup == 0)
                    .map(|e| (*p, ph, *e))
            })
            .collect();
        Ok(Builder {
            final_dir: final_dir.to_path_buf(),
            map_id,
            champions_dir: final_dir.join("Champions"),
            global_wad,
            pool,
            taken: Taken {
                used_pool: HashSet::new(),
                used_slots: HashSet::new(),
                map_bin: None,
            },
            chunks: Vec::new(),
            skins: Vec::new(),
            slots: HashMap::new(),
        })
    }

    /// The table of the WAD at `path`, and the data offsets more than one entry shares (writing
    /// such a slot would change them all).
    fn wad_slots(&mut self, path: &Path) -> Result<&(Toc, HashSet<u32>)> {
        let key = wkey(path);
        if !self.slots.contains_key(&key) {
            let ents = toc_of_file(path)?;
            let mut seen: HashMap<u32, u32> = HashMap::new();
            for e in ents.values() {
                *seen.entry(e.off).or_default() += 1;
            }
            let shared = seen
                .into_iter()
                .filter(|(_, n)| *n > 1)
                .map(|(o, _)| o)
                .collect();
            self.slots.insert(key.clone(), (ents, shared));
        }
        Ok(&self.slots[&key])
    }

    /// Place one package file; false (and the build unchanged) when it cannot be placed.
    pub fn add(&mut self, package: &Path) -> bool {
        let label = file_name(package);
        match read_package(package) {
            Ok(pkg) => self.add_package(&pkg, &label),
            Err(e) => {
                log::warn!("[SKINS] Left out {label}: {e:#}");
                false
            }
        }
    }

    /// Place one package already read (or made from the game's files: generate.rs).
    pub fn add_package(&mut self, pkg: &Package, label: &str) -> bool {
        let label = label.to_string();
        let result = self.place(pkg, &label);
        match result {
            Ok((chunks, taken)) => {
                self.chunks.extend(chunks);
                self.taken = taken;
                self.skins.push(label);
                true
            }
            Err(e) => {
                log::warn!("[SKINS] Left out {label}: {e:#}");
                false
            }
        }
    }

    fn free_slot(&mut self, taken: &Taken, path: &Path, ph: u64, size: usize) -> Option<Slot> {
        if !path.exists() {
            return None;
        }
        let used = taken.used_slots.contains(&(wkey(path), ph));
        let (ents, shared) = self.wad_slots(path).ok()?;
        let e = ents.get(&ph)?;
        (e.kind == 3 && e.dup == 0 && !shared.contains(&e.off) && !used && e.usz as usize >= size)
            .then_some(*e)
    }

    fn alloc_global_slot(
        &self,
        taken: &mut Taken,
        min_usz: usize,
        min_csz: usize,
    ) -> Result<(String, Slot)> {
        let mut cands: Vec<_> = self
            .pool
            .iter()
            .filter(|(_, ph, e)| {
                !taken.used_pool.contains(ph)
                    && e.usz as usize >= min_usz
                    && prefix_budget(e.csz as usize) >= min_csz
            })
            .collect();
        if cands.is_empty() {
            bail!("no unused Global.wad.client slot fits usz>={min_usz}, csz>={min_csz}");
        }
        // The smallest that fits: the big slots stay for the big files
        cands.sort_by_key(|(p, _, e)| (e.usz, e.csz, *p));
        let (p, ph, e) = cands[0];
        taken.used_pool.insert(*ph);
        Ok((p.to_string(), *e))
    }

    /// `bin` hosted in as few Global slots as hold it (up to 4 parts): the slots' paths, in order.
    fn host_in_global(
        &self,
        taken: &mut Taken,
        bin: &[u8],
        max_parts: usize,
        chunks: &mut Vec<Chunk>,
        key: &str,
    ) -> Result<Vec<String>> {
        for n in 1..=max_parts {
            let parts = split_prop(bin, n)?;
            let before = taken.used_pool.clone();
            let hosts: Result<Vec<_>> = parts
                .iter()
                .map(|part| {
                    let est = make_frame(part, 3)?.len() + 64;
                    self.alloc_global_slot(taken, part.len() + 21, est)
                        .map(|h| (part, h))
                })
                .collect();
            match hosts {
                Ok(hosts) => {
                    let mut links = Vec::new();
                    for (part, (gpath, gslot)) in hosts {
                        let padded = pad_prop_exact(part, gslot.usz as usize, 100)?;
                        let (data, _) = aligned(
                            &padded,
                            &gslot,
                            &format!("Global|{key}|{}", path_hash(&gpath)),
                            3,
                        )?;
                        chunks.push((self.global_wad.clone(), gslot, data));
                        links.push(gpath);
                    }
                    return Ok(links);
                }
                Err(_) => taken.used_pool = before,
            }
        }
        bail!(
            "{} B does not fit Global's slots, even in {max_parts} parts",
            bin.len()
        )
    }

    fn place(&mut self, pkg: &Package, label: &str) -> Result<(Vec<Chunk>, Taken)> {
        let champion = pkg.champion.clone();
        let mut taken = self.taken.clone();
        let mut chunks: Vec<Chunk> = Vec::new();
        let champ_wad = self.champions_dir.join(format!("{champion}.wad.client"));
        if !champ_wad.exists() {
            bail!("the game has no {champion}.wad.client");
        }
        let champ_ents = self.wad_slots(&champ_wad)?.0.clone();
        let champ_key = wkey(&champ_wad);
        // The game's locale: that of the champion's one locale WAD
        let prefix = format!("{}.", champion.to_lowercase());
        let locales: Vec<String> = fs::read_dir(&self.champions_dir)?
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .filter(|n| {
                let l = n.to_lowercase();
                l.starts_with(&prefix)
                    && l.ends_with(".wad.client")
                    && l != format!("{}.wad.client", champion.to_lowercase())
            })
            .map(|n| n[champion.len() + 1..n.len() - ".wad.client".len()].to_string())
            .collect();
        let locale = (locales.len() == 1).then(|| locales[0].clone());

        let take = |taken: &mut Taken, key: &str, ph: u64| -> Result<()> {
            if !taken.used_slots.insert((key.to_string(), ph)) {
                bail!("another skin in this game already uses the slot {ph:#018x} of {key}");
            }
            Ok(())
        };

        let skin0_path = format!(
            "data/characters/{}/skins/skin0.bin",
            champion.to_lowercase()
        );
        let skin0_ph = path_hash(&skin0_path);
        let anim0_ph = path_hash(&format!(
            "data/characters/{}/animations/skin0.bin",
            champion.to_lowercase()
        ));
        let mut replacements: HashMap<String, String> = HashMap::new();

        let foreign = pkg
            .files
            .values()
            .filter(|(w, d)| {
                w.to_lowercase().starts_with(&prefix)
                    && CUSTOM_SKIN_ASSETS.iter().any(|m| d.starts_with(m))
            })
            .count();
        if foreign > 0 {
            bail!("{foreign} of its files are not a skin's (its own textures, meshes or effects): not supported here");
        }

        let skin0_raw = &pkg
            .files
            .get(&skin0_ph)
            .ok_or_else(|| anyhow!("no skin0.bin"))?
            .1;
        // Plaintext paths named in skin0.bin, to match a hash back to its path
        let mut hash_to_path: HashMap<u64, String> = HashMap::new();
        hash_to_path.insert(
            anim0_ph,
            format!("DATA/Characters/{champion}/Animations/Skin0.bin"),
        );
        let re =
            Regex::new(r"(?i-u)[A-Za-z0-9_/.\-]{8,180}\.(?:bin|skn|skl|bnk|wpk|tex|dds)").unwrap();
        for m in re.find_iter(skin0_raw) {
            let s = from_latin1(m.as_bytes());
            hash_to_path.insert(path_hash(&s), s.clone());
            if s.to_lowercase().contains("/vo/en_us/") {
                for loc in VO_LOCALES {
                    let ls = s
                        .to_lowercase()
                        .replace("/vo/en_us/", &format!("/vo/{}/", loc.to_lowercase()));
                    hash_to_path.insert(path_hash(&ls), s.clone());
                }
            }
        }

        let mut banks: Vec<(String, u64, &Vec<u8>, Option<String>)> = Vec::new();
        let mut shared_banks: Vec<(String, u64, &Vec<u8>)> = Vec::new();
        let mut own_bins: Vec<(u64, &Vec<u8>)> = Vec::new();
        // In a stable order: the same package gives the same bytes every time
        let ordered: BTreeMap<u64, &(String, Vec<u8>)> =
            pkg.files.iter().map(|(k, v)| (*k, v)).collect();
        for (&ph, (wname, dec)) in &ordered {
            if ph == skin0_ph {
                continue;
            }
            let magic = &dec[..dec.len().min(4)];
            let orig_path = hash_to_path.get(&ph).cloned();
            if !wname.to_lowercase().starts_with(&prefix) {
                if magic == b"BKHD" {
                    shared_banks.push((wname.clone(), ph, dec));
                } else {
                    log::debug!("[SKINS] {label}: skipped {wname} {ph:#x}: only banks of shared WADs are applied");
                }
                continue;
            }
            if magic == SKN_MAGIC {
                let slot = *champ_ents.get(&ph).ok_or_else(|| {
                    anyhow!(
                        "mesh {} has no slot in {champion}.wad.client",
                        orig_path.clone().unwrap_or(format!("{ph:#x}"))
                    )
                })?;
                take(&mut taken, &champ_key, ph)?;
                let trimmed = trim_skn_to_fit(dec, slot.usz as usize)?;
                let (data, _) = aligned(&trimmed, &slot, &format!("{champion}|skn|{ph}"), 19)?;
                chunks.push((champ_wad.clone(), slot, data));
            } else if magic == b"PROP"
                && orig_path.is_none()
                && ph != anim0_ph
                && champ_ents.contains_key(&ph)
            {
                own_bins.push((ph, dec));
            } else if magic == b"PROP" {
                // animations/skin0.bin: hosted in a Global slot, skin0.bin pointed at it
                let est = make_frame(dec, 3)?.len() + 64;
                let (gpath, gslot) = self.alloc_global_slot(&mut taken, dec.len() + 21, est)?;
                let padded = pad_prop_exact(dec, gslot.usz as usize, 100)?;
                let (data, _) = aligned(
                    &padded,
                    &gslot,
                    &format!("Global|prop|{}", path_hash(&gpath)),
                    3,
                )?;
                chunks.push((self.global_wad.clone(), gslot, data));
                if let Some(orig) = &orig_path {
                    replacements.insert(orig.clone(), gpath.clone());
                    replacements.insert(
                        format!(
                            "DATA/Characters/{}/Animations/Skin0.bin",
                            champion.to_lowercase()
                        ),
                        gpath,
                    );
                }
            } else if magic == b"BKHD" {
                banks.push((wname.clone(), ph, dec, orig_path));
            } else {
                log::debug!("[SKINS] {label}: skipped {ph:#x} ({} B)", dec.len());
            }
        }

        // The skin's events banks, largest first
        let mut moved_out: HashSet<String> = HashSet::new();
        let referenced = skin0_raw.to_ascii_lowercase();
        let champ_events: Vec<String> = std::iter::once("Base".to_string())
            .chain((1..100).map(|n| format!("Skin{n}")))
            .flat_map(|s| {
                let c = champion.clone();
                ["SFX", "MUS"].map(move |kind| format!("ASSETS/Sounds/Wwise2016/SFX/Characters/{c}/Skins/{s}/{c}_{s}_{kind}_events.bnk"))
            })
            .collect();
        banks.sort_by_key(|b| std::cmp::Reverse(b.2.len()));
        for (wname, ph, dec, orig_path) in banks {
            let orig_path = orig_path.ok_or_else(|| {
                anyhow!("bank {ph:#018x}: skin0.bin does not name it, so nothing would load it")
            })?;
            let mut tiers: Vec<Vec<(PathBuf, String)>> = Vec::new();
            tiers.push(
                if wname.to_lowercase() == file_name(&champ_wad).to_lowercase() {
                    vec![(champ_wad.clone(), orig_path.clone())]
                } else {
                    vec![]
                },
            );
            tiers.push(
                champ_events
                    .iter()
                    .filter(|p| {
                        p.to_lowercase() != orig_path.to_lowercase()
                            && (!contains(&referenced, &latin1(&p.to_lowercase()))
                                || moved_out.contains(&p.to_lowercase()))
                    })
                    .map(|p| (champ_wad.clone(), p.clone()))
                    .collect(),
            );
            tiers.push(
                map_events_donors(self.map_id)
                    .iter()
                    .map(|(rel, p)| (self.final_dir.join(rel), p.to_string()))
                    .collect(),
            );
            let mut candidates = Vec::new();
            for tier in tiers {
                let mut rows = Vec::new();
                for (wad, p) in tier {
                    let sph = path_hash(&p);
                    if let Some(e) = self.free_slot(&taken, &wad, sph, dec.len()) {
                        rows.push((e.usz, wad, p, sph, e));
                    }
                }
                rows.sort_by_key(|r| r.0);
                candidates.extend(rows.into_iter().map(|(_, w, p, sph, e)| (w, p, sph, e)));
            }
            let mut placed = false;
            for (wad, target, sph, slot) in candidates {
                let Ok((data, _)) = aligned_bnk(
                    dec,
                    &slot,
                    &target,
                    &format!("{}|bnk|{sph}", file_name(&wad)),
                ) else {
                    continue; // the frame does not fit this slot's budget
                };
                taken.used_slots.insert((wkey(&wad), sph));
                chunks.push((wad, slot, data));
                if target.to_lowercase() != orig_path.to_lowercase() {
                    replacements.insert(orig_path.clone(), target.clone());
                    moved_out.insert(orig_path.to_lowercase());
                }
                placed = true;
                break;
            }
            if !placed {
                log::warn!("[SKINS] {label}: left out bank {orig_path}: no _events.bnk slot holds its {} B (the game's own sound plays)", dec.len());
            }
        }

        // Shared banks: back in their own slot, else in a donor slot whose path is exactly as
        // long, which the map's BIN is pointed at by swapping the string in place
        if !shared_banks.is_empty() {
            match self.map_id {
                None => log::warn!(
                    "[SKINS] {label}: left out its shared banks: the game's map is not known"
                ),
                Some(map_id) => self.place_shared_banks(
                    &mut taken,
                    &mut chunks,
                    &shared_banks,
                    map_id,
                    locale.as_deref(),
                    label,
                )?,
            }
        }

        // skin0.bin with its paths rewritten, in Global (whole, or split in up to 4 parts)
        let rewritten = replace_prop_string_values(skin0_raw, &replacements)?;
        let links = self
            .host_in_global(&mut taken, &rewritten, 4, &mut chunks, "skin0")
            .with_context(|| format!("{skin0_path} ({} B)", rewritten.len()))?;
        // The champion's own skin0.bin slot: a small BIN linking the Global part(s) in order
        let s0_slot = *champ_ents
            .get(&skin0_ph)
            .ok_or_else(|| anyhow!("the game has no {skin0_path}"))?;
        take(&mut taken, &champ_key, skin0_ph)?;
        let stub = pad_prop_exact(&link_stub(&links), s0_slot.usz as usize, 100)?;
        let (data, _) = aligned(&stub, &s0_slot, &format!("{champion}|stub|{skin0_ph}"), 3)?;
        chunks.push((champ_wad.clone(), s0_slot, data));

        // Other characters' BINs, at their own paths (and the map's copies of them)
        for (ph, dec) in own_bins {
            let before = (taken.clone(), chunks.len());
            let mut targets = vec![(champ_wad.clone(), *champ_ents.get(&ph).unwrap())];
            targets.extend(self.map_twins(&taken, ph));
            if let Err(e) =
                self.place_own_bin(&mut taken, &mut chunks, ph, dec, &champion, &targets, label)
            {
                taken = before.0;
                chunks.truncate(before.1);
                log::warn!("[SKINS] {label}: left out BIN {ph:#018x} (another character's): {e:#}");
            }
        }

        log::info!("[SKINS] Placed {label} ({champion}): skin0.bin in {} Global slot(s), {} slot(s) in all", links.len(), chunks.len());
        Ok((chunks, taken))
    }

    fn place_shared_banks(
        &mut self,
        taken: &mut Taken,
        chunks: &mut Vec<Chunk>,
        shared_banks: &[(String, u64, &Vec<u8>)],
        map_id: u32,
        locale: Option<&str>,
        label: &str,
    ) -> Result<()> {
        let map_wad = self
            .final_dir
            .join("Maps")
            .join("Shipping")
            .join(format!("Map{map_id}.wad.client"));
        let map_bin_name = format!("data/maps/shipping/map{map_id}/map{map_id}.bin");
        if taken.map_bin.is_none() {
            let slot = *self
                .wad_slots(&map_wad)?
                .0
                .get(&path_hash(&map_bin_name))
                .ok_or_else(|| anyhow!("the game has no {map_bin_name}"))?;
            let game_bin = decompress(&read_slot(&map_wad, &slot)?)?;
            taken.map_bin = Some((map_wad.clone(), slot, game_bin.clone(), game_bin));
        }
        let (mw, mslot, game_bin, current) = taken.map_bin.clone().unwrap();
        let low = current.to_ascii_lowercase();
        let re = Regex::new(r"(?-u)[A-Za-z0-9_/.\-]{8,200}\.bnk").unwrap();
        let bin_paths: HashMap<u64, Vec<u8>> = re
            .find_iter(&game_bin)
            .map(|m| (path_hash(&from_latin1(m.as_bytes())), m.as_bytes().to_vec()))
            .collect();
        // `path` with its folder written as the map BIN writes it (it compresses better)
        let as_written = |path: &str| -> Vec<u8> {
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            let needle = latin1(&format!("{}/", folder.to_lowercase()));
            match find(&low, &needle) {
                Some(at) => {
                    let mut v = current[at..at + folder.len() + 1].to_vec();
                    v.extend_from_slice(&latin1(name));
                    v
                }
                None => latin1(&format!("{folder}/{name}")),
            }
        };
        let mut new_bin = current.clone();
        for (wname, ph, dec) in shared_banks {
            let orig = bin_paths.get(ph).cloned().ok_or_else(|| {
                anyhow!("{wname} bank {ph:#018x}: {map_bin_name} does not name it")
            })?;
            let orig_s = from_latin1(&orig);
            let mut hosted = None;
            for folder in [
                self.final_dir.join("Maps").join("Shipping"),
                self.final_dir.clone(),
                self.champions_dir.clone(),
            ] {
                let own_wad = folder.join(wname);
                if let Some(own) = self.free_slot(taken, &own_wad, *ph, dec.len()) {
                    if let Ok((data, _)) =
                        aligned_bnk(dec, &own, &orig_s, &format!("{wname}|bnk|{ph}"))
                    {
                        hosted = Some((own_wad, *ph, own, orig.clone(), data));
                    }
                    break;
                }
            }
            if hosted.is_none() {
                for (rel, p) in shared_bank_donors(Some(map_id)) {
                    let rel = if rel.contains("{locale}") {
                        match locale {
                            Some(l) => rel.replace("{locale}", l),
                            None => continue,
                        }
                    } else {
                        rel.to_string()
                    };
                    let target = as_written(p);
                    let wad = self.final_dir.join(&rel);
                    let sph = path_hash(p);
                    if target.len() != orig.len() {
                        continue;
                    }
                    let Some(slot) = self.free_slot(taken, &wad, sph, dec.len()) else {
                        continue;
                    };
                    if let Ok((data, _)) =
                        aligned_bnk(dec, &slot, p, &format!("{}|bnk|{sph}", file_name(&wad)))
                    {
                        hosted = Some((wad, sph, slot, target, data));
                        break;
                    }
                }
            }
            let Some((wad, sph, slot, target, data)) = hosted else {
                log::warn!("[SKINS] {label}: left out shared bank {orig_s}: no slot holds its {} B on map {map_id}", dec.len());
                continue;
            };
            taken.used_slots.insert((wkey(&wad), sph));
            chunks.push((wad, slot, data));
            if target != orig {
                new_bin = replace_all(&new_bin, &orig, &target);
            }
        }
        taken.map_bin = Some((mw, mslot, game_bin, new_bin));
        Ok(())
    }

    /// The free zstd slots of path `ph` in this map's WADs (every map's when it is not known):
    /// the game ships some sub-characters' BINs there too, and reads the map's copy.
    fn map_twins(&mut self, taken: &Taken, ph: u64) -> Vec<(PathBuf, Slot)> {
        let maps_dir = self.final_dir.join("Maps").join("Shipping");
        let Ok(rd) = fs::read_dir(&maps_dir) else {
            return Vec::new();
        };
        let mut names: Vec<String> = rd
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect();
        names.sort();
        let this_map = self
            .map_id
            .map(|m| format!("map{m}."))
            .unwrap_or_else(|| "map".into());
        let mut out = Vec::new();
        for name in names {
            let low = name.to_lowercase();
            if !(low.starts_with("map") && low.ends_with(".wad.client"))
                || !low.starts_with(&this_map)
            {
                continue;
            }
            let path = maps_dir.join(&name);
            let used = taken.used_slots.contains(&(wkey(&path), ph));
            let Ok((ents, shared)) = self.wad_slots(&path) else {
                continue;
            };
            if let Some(e) = ents.get(&ph) {
                if e.kind == 3 && e.dup == 0 && !shared.contains(&e.off) && !used {
                    out.push((path, *e));
                }
            }
        }
        out
    }

    /// Another character's BIN at its own path, in each slot of `targets` (the champion's, then
    /// the map's copies): in the slot when it fits, else in Global slots the slot links to.
    #[allow(clippy::too_many_arguments)]
    fn place_own_bin(
        &mut self,
        taken: &mut Taken,
        chunks: &mut Vec<Chunk>,
        ph: u64,
        dec: &[u8],
        champion: &str,
        targets: &[(PathBuf, Slot)],
        label: &str,
    ) -> Result<()> {
        let own_wad = targets[0].0.clone();
        if !taken.used_slots.insert((wkey(&own_wad), ph)) {
            bail!("another skin already uses this slot");
        }
        let mut pending = Vec::new();
        for (wad, slot) in targets {
            let key = if *wad == own_wad {
                champion.to_string()
            } else {
                file_name(wad)
            };
            let fit = pad_prop_exact(dec, slot.usz as usize, 100)
                .and_then(|p| aligned(&p, slot, &format!("{key}|bin|{ph}"), 3));
            match fit {
                Ok((data, _)) => {
                    if *wad != own_wad {
                        taken.used_slots.insert((wkey(wad), ph));
                    }
                    chunks.push((wad.clone(), *slot, data));
                }
                Err(_) => pending.push((wad.clone(), *slot, key)),
            }
        }
        if pending.is_empty() {
            return Ok(());
        }
        let parts = PropBin::parse(dec)?.object_count().clamp(1, 4);
        let links = match self.host_in_global(taken, dec, parts, chunks, "bin") {
            Ok(l) => l,
            Err(e) => {
                if pending[0].0 == own_wad {
                    bail!("{} B fit neither its slot nor Global's: {e}", dec.len());
                }
                log::warn!("[SKINS] {label}: BIN {ph:#018x} stays the game's in the map: {e}");
                return Ok(());
            }
        };
        let stub = link_stub(&links);
        for (wad, slot, key) in pending {
            match pad_prop_exact(&stub, slot.usz as usize, 100)
                .and_then(|p| aligned(&p, &slot, &format!("{key}|stub|{ph}"), 3))
            {
                Ok((data, _)) => {
                    if wad != own_wad {
                        taken.used_slots.insert((wkey(&wad), ph));
                    }
                    chunks.push((wad, slot, data));
                }
                Err(e) if wad == own_wad => return Err(e),
                Err(e) => log::warn!(
                    "[SKINS] {label}: BIN {ph:#018x} stays the game's in {}: {e}",
                    file_name(&wad)
                ),
            }
        }
        Ok(())
    }

    /// Everything placed, checked against the game's WADs: hosts first, champions last (the
    /// game never finds a champion's link before the files it links to).
    pub fn finish(mut self) -> Result<Build> {
        if let Some((map_wad, slot, game_bin, new_bin)) = self.taken.map_bin.clone() {
            if new_bin != game_bin {
                let key = format!("Map{}|bin", self.map_id.unwrap_or(0));
                match aligned(&new_bin, &slot, &key, 19) {
                    Ok((data, _)) => self.chunks.push((map_wad, slot, data)),
                    Err(e) => log::warn!("[SKINS] Left out the map BIN's bank paths: {e}"),
                }
            }
        }
        let mut by_wad: BTreeMap<String, SlotRows> = BTreeMap::new();
        for (wad, slot, data) in self.chunks {
            by_wad
                .entry(wkey(&wad))
                .or_insert_with(|| (wad.clone(), Vec::new()))
                .1
                .push((slot, data));
        }
        let global = wkey(&self.global_wad);
        let champions = format!("{}/", wkey(&self.champions_dir));
        let mut ordered: Vec<(String, SlotRows)> = by_wad.into_iter().collect();
        ordered.sort_by_key(|(k, _)| {
            (
                if *k == global {
                    0
                } else if k.starts_with(&champions) {
                    2
                } else {
                    1
                },
                k.clone(),
            )
        });
        let mut build = Build {
            wads: Vec::new(),
            skins: self.skins,
        };
        for (_, (wad, mut rows)) in ordered {
            rows.sort_by_key(|(s, _)| s.off);
            for w in rows.windows(2) {
                if w[0].0.off + w[0].0.csz > w[1].0.off {
                    bail!("{}: two chunks overlap at {}", wad.display(), w[1].0.off);
                }
            }
            let mut out = Vec::new();
            for (slot, data) in rows {
                if data.len() != slot.csz as usize || xx3(&data) != slot.ck {
                    bail!(
                        "{}: the chunk at {} does not match its slot",
                        wad.display(),
                        slot.off
                    );
                }
                let orig = read_slot(&wad, &slot)?;
                if xx3(&orig) != slot.ck {
                    bail!(
                        "{}: the slot at {} does not hold the game's data",
                        wad.display(),
                        slot.off
                    );
                }
                if orig == data || holds_patch(&orig) {
                    bail!(
                        "{} still holds a patch (slot at {}): repair the game",
                        file_name(&wad),
                        slot.off
                    );
                }
                out.push((slot.off as u64, data));
            }
            let rel = wad
                .strip_prefix(&self.final_dir)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .map_err(|_| anyhow!("{} is not under the game's folder", wad.display()))?;
            build.wads.push((rel, out));
        }
        Ok(build)
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    find(hay, needle).is_some()
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

fn replace_all(hay: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(hay.len());
    let mut i = 0;
    while i < hay.len() {
        if hay[i..].starts_with(from) {
            out.extend_from_slice(to);
            i += from.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out
}

/// One build of every package that can be placed; the skins left out are logged.
pub fn build(final_dir: &Path, map_id: Option<u32>, packages: &[PathBuf]) -> Result<Build> {
    let mut b = Builder::new(final_dir, map_id)?;
    for p in packages {
        b.add(p);
    }
    b.finish()
}

#[cfg(test)]
mod tests {
    use super::super::wad::{decompress, make_frame};
    use super::*;
    use std::io::Write;

    fn noise(n: usize, seed: u64) -> Vec<u8> {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x as u8
            })
            .collect()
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

    fn string_object(path: u32, value: &str) -> Vec<u8> {
        let mut blob = path.to_le_bytes().to_vec();
        blob.extend_from_slice(&1u16.to_le_bytes());
        blob.extend_from_slice(&0x1000u32.to_le_bytes());
        blob.push(0x10);
        blob.extend_from_slice(&(value.len() as u16).to_le_bytes());
        blob.extend_from_slice(value.as_bytes());
        blob
    }

    #[test]
    fn a_skin_goes_into_global_and_the_champion_links_to_it() {
        let dir = std::env::temp_dir().join(format!("overseer-skins-{}", std::process::id()));
        let final_dir = dir.join("FINAL");
        fs::create_dir_all(final_dir.join("Champions")).unwrap();
        let skin0 = "data/characters/annie/skins/skin0.bin";
        let global: Vec<(&str, Vec<u8>)> = GLOBAL_BORROW_SLOTS[..3]
            .iter()
            .enumerate()
            .map(|(i, p)| (*p, make_frame(&noise(8000, i as u64), 3).unwrap()))
            .collect();
        fs::write(final_dir.join("Global.wad.client"), wad_bytes(&global)).unwrap();
        let annie = wad_bytes(&[(skin0, make_frame(&noise(2000, 100), 3).unwrap())]);
        fs::write(final_dir.join("Champions/Annie.wad.client"), &annie).unwrap();

        let bin = PropBin {
            version: 3,
            dependencies: vec![],
            classes: vec![0x11],
            objects: vec![string_object(1, &"skin".repeat(200))],
        }
        .to_bytes()
        .unwrap();
        let package = dir.join("1001.fantome");
        let mut zip = zip::ZipWriter::new(fs::File::create(&package).unwrap());
        zip.start_file(
            "WAD/Annie.wad.client",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(&wad_bytes(&[(skin0, make_frame(&bin, 3).unwrap())]))
            .unwrap();
        zip.finish().unwrap();

        let build = build(&final_dir, Some(11), &[package]).unwrap();
        assert_eq!(build.skins, vec!["1001.fantome"]);
        let rels: Vec<&str> = build.wads.iter().map(|(r, _)| r.as_str()).collect();
        assert_eq!(
            rels,
            vec!["Global.wad.client", "Champions/Annie.wad.client"]
        );

        // The champion's skin0.bin is a stub linking to a Global slot holding the skin's BIN
        let toc = toc_of_bytes(&annie).unwrap();
        let slot = toc[&path_hash(skin0)];
        let (off, stub) = &build.wads[1].1[0];
        assert_eq!(*off, slot.off as u64);
        assert_eq!(stub.len(), slot.csz as usize);
        assert_eq!(xx3(stub), slot.ck);
        assert!(holds_patch(stub));
        let stub = PropBin::parse(&decompress(stub).unwrap()).unwrap();
        assert_eq!(stub.dependencies.len(), 1);
        let link = from_latin1(&stub.dependencies[0]);
        assert!(GLOBAL_BORROW_SLOTS.contains(&link.as_str()));
        let hosted = PropBin::parse(&decompress(&build.wads[0].1[0].1).unwrap()).unwrap();
        assert_eq!(hosted.objects[0], string_object(1, &"skin".repeat(200)));
        let _ = fs::remove_dir_all(&dir);
    }
}
