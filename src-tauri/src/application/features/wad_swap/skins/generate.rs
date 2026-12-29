//! Skin packages made from the game's own files, the way Rose's library (LeagueSkins) packages
//! are: no texture or mesh is copied, since the game has them all.
//!
//! For skin N of a champion, the package's `skin0.bin` is the game's `SkinN.bin` cut down to its
//! two root objects (the skin's `SkinCharacterDataProperties` and its `ResourceResolver`), whose
//! own paths become skin 0's. Their contents stay byte for byte, links to skin N's objects
//! included, and `DATA/Characters/<Champion>/Skins/SkinN.bin` becomes a dependency: loading skin
//! 0 loads the real skin N. A sub-character (Lulu's Pix, Nunu's snowball, Shaco's box) that has
//! a skin N gets the same treatment at its own `skin0.bin`.
//!
//! The other way round, `defaults` makes every skin of a champion load skin 0: each `SkinN.bin`
//! becomes skin 0's root objects renamed as skin N's, with `Skin0.bin` as a dependency, written
//! into SkinN.bin's own slot. A few old skins have a slot too small for that: their renamed roots
//! go into a bigger skin's BIN of the same WAD as extra objects, and their own slot gets a small
//! BIN linking to that one.
//!
//! Checked against LeagueSkins packages (Ahri 103001, Lulu 117009, Nunu 20030, Shaco 35048): the
//! same objects, renamed the same way. Skins that rewrite more than this (Kayn's forms change his
//! animations, Rose's custom 999 skins bring their own files) are not made here.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use anyhow::{anyhow, bail, Result};
use regex::bytes::Regex;

use super::super::swap::BuiltWad;
use super::builder::Package;
use super::chunks::aligned;
use super::payload::{from_latin1, latin1, link_stub, pad_prop_exact};
use super::propbin::PropBin;
use super::wad::{decompress, path_hash, read_slot, toc_of_file, Slot, Toc};

/// Riot's FNV-1a 32-bit hash of an object path (lowercased).
pub fn fnv1a_32(text: &str) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for b in text.to_lowercase().bytes() {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    h
}

/// The paths of skin N's root objects: the skin itself and its resources.
pub fn skin_roots(character: &str, n: u32) -> (u32, u32) {
    let base = format!("Characters/{character}/Skins/Skin{n}");
    (fnv1a_32(&base), fnv1a_32(&format!("{base}/Resources")))
}

fn skin_bin_hash(character: &str, n: u32) -> u64 {
    path_hash(&format!(
        "data/characters/{}/skins/skin{n}.bin",
        character.to_lowercase()
    ))
}

/// The game's `SkinN.bin` of `character` made skin 0's, as a LeagueSkins package holds it.
pub fn skin0_from(skin_n_bin: &[u8], character: &str, n: u32) -> Result<Vec<u8>> {
    skin_as(skin_n_bin, character, n, 0)
}

/// The game's `Skin<from>.bin` of `character` cut down to its root objects, renamed as skin
/// `to`'s, with `Skin<from>.bin` as a dependency: loading skin `to` loads skin `from`.
pub fn skin_as(bin: &[u8], character: &str, from: u32, to: u32) -> Result<Vec<u8>> {
    let src = PropBin::parse(bin)?;
    let (root, resources) = skin_roots(character, from);
    let (root0, resources0) = skin_roots(character, to);
    let mut out = PropBin {
        version: src.version,
        dependencies: src.dependencies.clone(),
        classes: Vec::new(),
        objects: Vec::new(),
    };
    for (i, blob) in src.objects.iter().enumerate() {
        let new_path = match src.object_path(i) {
            p if p == root => root0,
            p if p == resources => resources0,
            _ => continue,
        };
        let mut blob = blob.clone();
        blob[..4].copy_from_slice(&new_path.to_le_bytes());
        out.classes.push(src.classes[i]);
        out.objects.push(blob);
    }
    if out.objects.is_empty() {
        bail!("Skin{from}.bin of {character} has no root object for skin {from}");
    }
    let dep = latin1(&format!("DATA/Characters/{character}/Skins/Skin{from}.bin"));
    if !out.dependencies.contains(&dep) {
        out.dependencies.push(dep);
    }
    out.to_bytes()
}

/// The value of the first string property named `field` in `bin`, found by its name's hash.
fn string_field(bin: &[u8], field: &str) -> Option<String> {
    let h = fnv1a_32(field).to_le_bytes();
    let at = bin.windows(4).position(|w| w == h)?;
    if *bin.get(at + 4)? != 0x10 {
        return None; // not a string
    }
    let len = u16::from_le_bytes([*bin.get(at + 5)?, *bin.get(at + 6)?]) as usize;
    Some(String::from_utf8_lossy(bin.get(at + 7..at + 7 + len)?).into_owned())
}

/// The `u32` items (hashes or links) of the list property `field` with items of type `item`,
/// found by its name's hash in `blob`.
fn u32_list(blob: &[u8], field: &str, item: u8) -> Option<Vec<u32>> {
    let h = fnv1a_32(field).to_le_bytes();
    let at = blob.windows(4).position(|w| w == h)?;
    let head = blob.get(at + 4..at + 14)?;
    if !matches!(head[0], 0x80 | 0x81) || head[1] != item {
        return None;
    }
    let count = u32::from_le_bytes(head[6..10].try_into().ok()?) as usize;
    (0..count)
        .map(|i| {
            let o = at + 14 + 4 * i;
            Some(u32::from_le_bytes(blob.get(o..o + 4)?.try_into().ok()?))
        })
        .collect()
}

/// The `u32 -> u32` pairs (hash -> link) of the map property `field`, found by its name's hash.
fn u32_map(blob: &[u8], field: &str) -> Option<Vec<(u32, u32)>> {
    let h = fnv1a_32(field).to_le_bytes();
    let at = blob.windows(4).position(|w| w == h)?;
    let head = blob.get(at + 4..at + 15)?;
    if head[0] != 0x86 || head[1] != 0x11 || head[2] != 0x84 {
        return None;
    }
    let count = u32::from_le_bytes(head[7..11].try_into().ok()?) as usize;
    (0..count)
        .map(|i| {
            let o = at + 15 + 8 * i;
            let k = u32::from_le_bytes(blob.get(o..o + 4)?.try_into().ok()?);
            let v = u32::from_le_bytes(blob.get(o + 4..o + 8)?.try_into().ok()?);
            Some((k, v))
        })
        .collect()
}

/// The skin's BIN and the BINs it depends on, as the champion's WAD has them.
fn skin_and_deps(wad: &Path, toc: &Toc, skin_n: &[u8]) -> Vec<Vec<u8>> {
    let mut bins = vec![skin_n.to_vec()];
    for dep in PropBin::parse(skin_n)
        .map(|p| p.dependencies)
        .unwrap_or_default()
    {
        let path = String::from_utf8_lossy(&dep).to_lowercase();
        if let Some(slot) = toc.get(&path_hash(&path)) {
            if let Ok(b) = read_slot(wad, slot).and_then(|c| decompress(&c)) {
                bins.push(b);
            }
        }
    }
    bins
}

/// The object at `path` in any of `bins`.
fn object_in(bins: &[Vec<u8>], path: u32) -> Option<Vec<u8>> {
    bins.iter().find_map(|b| {
        let prop = PropBin::parse(b).ok()?;
        let i = (0..prop.object_count()).find(|&i| prop.object_path(i) == path)?;
        Some(prop.objects[i].clone())
    })
}

/// `bin` (`Skin<n>.bin` of `character`) holding both of its root objects. Newer champions share a
/// list of effects between skins in a BIN the skin depends on (Mel's skin 0): left there, the
/// skins made from it had no list under their own name, and none of her spells were seen.
/// `others`: the BINs it depends on, read only when they are needed.
fn with_own_resources(
    bin: &[u8],
    character: &str,
    n: u32,
    others: impl FnOnce() -> Vec<Vec<u8>>,
) -> Result<Vec<u8>> {
    let (root, resources) = skin_roots(character, n);
    let mut out = PropBin::parse(bin)?;
    let has = |b: &PropBin, path| (0..b.object_count()).find(|&i| b.object_path(i) == path);
    if has(&out, root).is_none() || has(&out, resources).is_some() {
        return Ok(bin.to_vec());
    }
    for other in others().iter().filter_map(|b| PropBin::parse(b).ok()) {
        if let Some(i) = has(&other, resources) {
            out.classes.push(other.classes[i]);
            out.objects.push(other.objects[i].clone());
            return out.to_bytes();
        }
    }
    Ok(bin.to_vec())
}

/// The gears of a skin (MVP Miss Fortune: a choice of three guns), in the game's order: each
/// gear's object (`GearData`) and its name, the folder its effects are in (`Gear/Gun2025`), or
/// "Base" (the first) or "Gear 2" when they name none. Empty for a skin without gear.
fn gears_of(
    bins: &[Vec<u8>],
    skin_bin: &[u8],
    names: &HashMap<u32, String>,
) -> Vec<(Vec<u8>, String)> {
    let folder = Regex::new(r"(?-u)/Gear/([A-Za-z0-9_]+)/").unwrap();
    let Some(links) = u32_list(skin_bin, "mGearSkinUpgrades", 0x84) else {
        return Vec::new();
    };
    links
        .iter()
        .enumerate()
        .filter_map(|(i, &link)| {
            let gear = object_in(bins, link)?;
            let name = u32_map(&gear, "resourceMap")
                .unwrap_or_default()
                .iter()
                .filter_map(|&(_, effect)| object_in(bins, effect))
                .find_map(|e| {
                    let c = folder.captures(&e)?;
                    Some(String::from_utf8_lossy(&c[1]).into_owned())
                })
                .or_else(|| {
                    let shown = u32_list(&gear, "mCharacterSubmeshesToShow", 0x11)?;
                    shared_name(shown.iter().filter_map(|h| names.get(h)))
                })
                .unwrap_or_else(|| match i {
                    0 => "Base".into(),
                    _ => format!("Gear {}", i + 1),
                });
            Some((gear, name))
        })
        .collect()
}

/// What a gear's submeshes have in common, as its name: "Transform" for `Transform_Mat`,
/// `TransformCape_Mat`...; None when they share too little.
fn shared_name<'a>(mut names: impl Iterator<Item = &'a String>) -> Option<String> {
    let first = names.next()?.trim_end_matches("_Mat").to_string();
    let common = names.fold(first, |acc, n| {
        acc.chars()
            .zip(n.chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a)
            .collect()
    });
    let common = common.trim_end_matches(['_', ' ']).to_string();
    (common.len() >= 3).then_some(common)
}

/// Submesh name hash -> name, from the model (`.skn`) at `skn_path` in the champion's WAD.
fn submesh_names(wad: &Path, toc: &Toc, skn_path: Option<String>) -> HashMap<u32, String> {
    let re = Regex::new(r"(?-u)[A-Za-z][A-Za-z0-9_]{1,63}").unwrap();
    let Some(skn) = skn_path
        .and_then(|p| toc.get(&path_hash(&p.to_lowercase())))
        .and_then(|slot| read_slot(wad, slot).ok())
        .and_then(|c| decompress(&c).ok())
    else {
        return HashMap::new();
    };
    // the names are near the start, before the vertices
    let head = &skn[..skn.len().min(64 * 1024)];
    re.find_iter(head)
        .map(|m| String::from_utf8_lossy(m.as_bytes()).into_owned())
        .map(|n| (fnv1a_32(&n), n))
        .collect()
}

/// The gears skin `n` of `champion` has, by name, in the game's order (empty: none).
#[cfg(test)]
pub fn skin_gears(final_dir: &Path, champion: &str, n: u32) -> Result<Vec<String>> {
    Ok(skins_gears(final_dir, champion, &[n])?
        .remove(&n)
        .unwrap_or_default())
}

/// The gears of each of `numbers` that has any, reading the champion's WAD once.
pub fn skins_gears(
    final_dir: &Path,
    champion: &str,
    numbers: &[u32],
) -> Result<HashMap<u32, Vec<String>>> {
    let wad = champion_wad(final_dir, champion)?;
    let toc = toc_of_file(&wad)?;
    let wad_name = wad.file_name().unwrap().to_string_lossy().into_owned();
    let champion = wad_name.split('.').next().unwrap_or(champion).to_string();
    Ok(numbers
        .iter()
        .filter_map(|&n| {
            let g = gears_in(&wad, &toc, &champion, n).ok()?;
            (!g.is_empty()).then_some((n, g))
        })
        .collect())
}

fn gears_in(wad: &Path, toc: &Toc, champion: &str, n: u32) -> Result<Vec<String>> {
    let Some(slot) = toc.get(&skin_bin_hash(champion, n)) else {
        return Ok(Vec::new());
    };
    let skin_n = decompress(&read_slot(wad, slot)?)?;
    if u32_list(&skin_n, "mGearSkinUpgrades", 0x84).is_none() {
        return Ok(Vec::new());
    }
    let bins = skin_and_deps(wad, toc, &skin_n);
    let names = submesh_names(wad, toc, string_field(&skin_n, "simpleSkin"));
    Ok(gears_of(&bins, &skin_n, &names)
        .into_iter()
        .map(|(_, n)| n)
        .collect())
}

/// `bin` (skin 0 made from a skin with gears) with `gear` (a gear object, `GearData` in its
/// `mGearData`) built in, as the game applies a gear: the gear's mesh properties (model,
/// skeleton, texture...) over the skin's, its idle effects for the skin's when it overrides them,
/// its effects in the skin's resource map, its submeshes shown and hidden in the skin's
/// `initialSubmeshToHide` (`names`: submesh names by hash, as the model has them), and no
/// `SkinUpgradeData` left. Returns how many effects went in.
fn gear_built_in(
    bin: &[u8],
    gear: &[u8],
    names: &HashMap<u32, String>,
) -> Result<(Vec<u8>, usize)> {
    use super::fields::{field, hash_link_map, object, object_fields, struct_fields, struct_value};
    let h = fnv1a_32;
    let gf = object_fields(gear).ok_or_else(|| anyhow!("the gear does not parse"))?;
    let data = gf
        .iter()
        .find(|f| f.name == h("mGearData") && matches!(f.kind, 0x82 | 0x83))
        .ok_or_else(|| anyhow!("the gear has no mGearData"))?;
    let data_v = data.value(gear);
    let (_, df) = struct_fields(data_v).ok_or_else(|| anyhow!("mGearData does not parse"))?;
    let of = |name: &str| df.iter().find(|f| f.name == h(name));
    let mesh = of("skinMeshProperties");
    let hashes = |name: &str| {
        of(name)
            .and_then(|f| u32_list(f.bytes(data_v), name, 0x11))
            .unwrap_or_default()
    };
    let (shows, hides) = (
        hashes("mCharacterSubmeshesToShow"),
        hashes("mCharacterSubmeshesToHide"),
    );
    // the skin's hidden submeshes less the gear's shown ones, plus its hidden ones
    let hidden_after = |hidden: &str| -> String {
        let mut out: Vec<String> = hidden
            .split(' ')
            .filter(|n| !n.is_empty() && !shows.contains(&fnv1a_32(n)))
            .map(str::to_string)
            .collect();
        for h in &hides {
            if let Some(n) = names.get(h) {
                if !out.iter().any(|o| fnv1a_32(o) == *h) {
                    out.push(n.clone());
                }
            }
        }
        out.join(" ")
    };
    let overrides_idle = of("EnableOverrideIdleEffects").is_some_and(|f| f.value(data_v) == [1]);
    let idle = of("OverrideIdleEffects").filter(|_| overrides_idle);
    let effects = of("mVFXResourceResolver")
        .and_then(|r| struct_fields(r.value(data_v)).map(|(_, rf)| (r, rf)))
        .and_then(|(r, rf)| {
            let rv = r.value(data_v);
            rf.iter()
                .find(|f| f.name == h("resourceMap"))
                .and_then(|m| u32_map(m.bytes(rv), "resourceMap"))
        })
        .unwrap_or_default();

    let mut prop = PropBin::parse(bin)?;
    let mut set = 0;
    for blob in prop.objects.iter_mut() {
        let Some(fs) = object_fields(blob) else {
            continue;
        };
        let path = u32::from_le_bytes(blob[..4].try_into()?);
        let is_root = fs.iter().any(|f| f.name == h("SkinUpgradeData"));
        let map = fs
            .iter()
            .find(|f| f.name == h("resourceMap") && f.kind == 0x86);
        if is_root {
            let mut out: Vec<Vec<u8>> = Vec::new();
            let mut had_idle = false;
            for f in &fs {
                if f.name == h("SkinUpgradeData") {
                    continue;
                }
                if f.name == h("skinMeshProperties") && f.kind == 0x83 {
                    if let Some((class, rf)) = struct_fields(f.value(blob)) {
                        let mv = mesh.map(|m| m.value(data_v)).unwrap_or(&[]);
                        let (_, mf) = struct_fields(mv).unwrap_or((0, Vec::new()));
                        let rv = f.value(blob);
                        // the gear's mesh properties over the skin's; its hidden submeshes stay the
                        // skin's (the shown ones are applied to those)
                        let theirs: Vec<_> = mf
                            .iter()
                            .filter(|g| g.name != h("initialSubmeshToHide"))
                            .collect();
                        let mut merged: Vec<Vec<u8>> = rf
                            .iter()
                            .map(|r| match theirs.iter().find(|g| g.name == r.name) {
                                Some(g) => g.bytes(mv).to_vec(),
                                None => r.bytes(rv).to_vec(),
                            })
                            .collect();
                        for g in &theirs {
                            if !rf.iter().any(|r| r.name == g.name) {
                                merged.push(g.bytes(mv).to_vec());
                            }
                        }
                        // the hidden submeshes, as a string property
                        let key = h("initialSubmeshToHide");
                        let before = rf
                            .iter()
                            .find(|r| r.name == key && r.kind == 0x10)
                            .map(|r| from_latin1(&r.value(rv)[2..]))
                            .unwrap_or_default();
                        let after = latin1(&hidden_after(&before));
                        let mut v = (after.len() as u16).to_le_bytes().to_vec();
                        v.extend_from_slice(&after);
                        let hide = field(key, 0x10, &v);
                        match rf.iter().position(|r| r.name == key) {
                            Some(i) => merged[i] = hide,
                            None => merged.push(hide),
                        }
                        out.push(field(f.name, f.kind, &struct_value(class, &merged)));
                        continue;
                    }
                }
                if f.name == h("idleParticlesEffects") {
                    had_idle = true;
                    if let Some(i) = idle {
                        out.push(field(f.name, i.kind, i.value(data_v)));
                        continue;
                    }
                }
                out.push(f.bytes(blob).to_vec());
            }
            if let (Some(i), false) = (idle, had_idle) {
                out.push(field(h("idleParticlesEffects"), i.kind, i.value(data_v)));
            }
            *blob = object(path, &out);
        } else if let (Some(m), false) = (map, effects.is_empty()) {
            // the gear's effects over the skin's (an empty slot or another effect)
            let mut pairs = u32_map(m.bytes(blob), "resourceMap").unwrap_or_default();
            for &(k, l) in &effects {
                match pairs.iter_mut().find(|(pk, _)| *pk == k) {
                    Some(p) => p.1 = l,
                    None => pairs.push((k, l)),
                }
                set += 1;
            }
            let out: Vec<Vec<u8>> = fs
                .iter()
                .map(|f| {
                    if f.start == m.start {
                        field(f.name, 0x86, &hash_link_map(&pairs))
                    } else {
                        f.bytes(blob).to_vec()
                    }
                })
                .collect();
            *blob = object(path, &out);
        }
    }
    Ok((prop.to_bytes()?, set))
}

/// Skins with gear list their gears in `SkinUpgradeData`, and the game applies the gear the
/// server says was chosen. For skin 0 it says none: MVP Miss Fortune had no guns and no throne
/// at homeguard, Elementalist Lux stayed in her base form. So skin 0 gets gear `gear` (the first,
/// if it has no such gear) built in (`gear_built_in`) and its `mCharacterSubmeshesToShow` shown
/// (by name hash). LeagueSkins' packages do the like with the first gear.
fn with_gear(
    wad: &Path,
    toc: &Toc,
    skin_n: &[u8],
    bin: Vec<u8>,
    gear: usize,
    label: &str,
) -> Vec<u8> {
    if u32_list(&bin, "mGearSkinUpgrades", 0x84).is_none() {
        return bin;
    }
    let bins = skin_and_deps(wad, toc, skin_n);
    let names = submesh_names(wad, toc, string_field(skin_n, "simpleSkin"));
    let gears = gears_of(&bins, skin_n, &names);
    let Some((chosen, name)) = gears.get(gear).or(gears.first()) else {
        log::warn!("[SKINS] {label}: its gears were not found; left as the game has them");
        return bin;
    };
    let shown = u32_list(chosen, "mCharacterSubmeshesToShow", 0x11).unwrap_or_default();
    // a gear with its own model (Elementalist Lux's forms) names its own submeshes
    let names = match string_field(chosen, "simpleSkin") {
        Some(own) => submesh_names(wad, toc, Some(own)),
        None => names,
    };
    let out = gear_built_in(&bin, chosen, &names);
    match out {
        Ok((out, effects)) => {
            log::info!(
                "[SKINS] {label}: gear {name} built in ({} part(s) shown, {effects} effect(s))",
                shown.len()
            );
            out
        }
        Err(e) => {
            log::warn!("[SKINS] {label}: its gear stays as the game has it: {e:#}");
            bin
        }
    }
}

/// A skin's own animations BIN (`Animations/SkinN.bin`) made skin 0's: its graph object renamed.
/// Some of the game looks the animations up by skin number (homeguard: skin 0's clips on skin N's
/// skeleton left MVP Miss Fortune in a T-pose with no throne), so skin 0's must be skin N's.
fn anim0_from(anim_n: &[u8], character: &str, n: u32) -> Result<Vec<u8>> {
    let mut bin = PropBin::parse(anim_n)?;
    let from = fnv1a_32(&format!("Characters/{character}/Animations/Skin{n}"));
    let to = fnv1a_32(&format!("Characters/{character}/Animations/Skin0"));
    let mut renamed = false;
    for i in 0..bin.objects.len() {
        if bin.object_path(i) == from {
            bin.objects[i][..4].copy_from_slice(&to.to_le_bytes());
            renamed = true;
        }
    }
    if !renamed {
        bail!("Animations/Skin{n}.bin of {character} has no Skin{n} graph");
    }
    bin.to_bytes()
}

fn anim_bin_hash(character: &str, n: u32) -> u64 {
    path_hash(&format!(
        "data/characters/{}/animations/skin{n}.bin",
        character.to_lowercase()
    ))
}

/// The champion's WAD under the game's DATA/FINAL, by its name as the game writes it
/// (`MonkeyKing` for Wukong), case ignored.
pub fn champion_wad(final_dir: &Path, champion: &str) -> Result<std::path::PathBuf> {
    let dir = final_dir.join("Champions");
    let want = format!("{}.wad.client", champion.to_lowercase());
    std::fs::read_dir(&dir)?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase() == want)
                .unwrap_or(false)
        })
        .ok_or_else(|| anyhow!("the game has no {champion}.wad.client"))
}

/// The skin numbers the game has a `SkinN.bin` of for this champion (chromas included).
pub fn skin_numbers(final_dir: &Path, champion: &str) -> Result<Vec<u32>> {
    let toc = toc_of_file(&champion_wad(final_dir, champion)?)?;
    Ok((1..1000)
        .filter(|n| toc.contains_key(&skin_bin_hash(champion, *n)))
        .collect())
}

/// The other characters the champion's WAD has skin BINs of (Lulu: lulufaerie,
/// lulupolymorphcritter), lowercase: the names come from the `Characters/<name>/` paths its
/// small BINs write, kept when the WAD has that character's skin0.bin.
fn sub_characters(wad: &Path, toc: &Toc, champion: &str) -> Result<Vec<String>> {
    let re = Regex::new(r"(?i-u)characters/([a-z0-9_]{2,64})/").unwrap();
    let mut names = BTreeSet::new();
    for slot in toc.values() {
        // BINs are small zstd entries; textures and meshes are skipped by size
        if slot.kind != 3 || slot.usz > 1 << 20 {
            continue;
        }
        let Ok(chunk) = read_slot(wad, slot) else {
            continue;
        };
        let Ok(data) = decompress(&chunk) else {
            continue;
        };
        if !data.starts_with(b"PROP") {
            continue;
        }
        for m in re.captures_iter(&data) {
            names.insert(String::from_utf8_lossy(&m[1]).to_lowercase());
        }
    }
    let me = champion.to_lowercase();
    Ok(names
        .into_iter()
        .filter(|n| *n != me && toc.contains_key(&skin_bin_hash(n, 0)))
        .collect())
}

/// Skin `n` of `champion` as a skin package, made from the game's files under `final_dir`, with
/// gear `gear` built in when the skin has gears.
pub fn skin_package(final_dir: &Path, champion: &str, n: u32, gear: usize) -> Result<Package> {
    if n == 0 {
        bail!("skin 0 is the champion's own: nothing to change");
    }
    let wad = champion_wad(final_dir, champion)?;
    let toc = toc_of_file(&wad)?;
    let wad_name = wad.file_name().unwrap().to_string_lossy().into_owned();
    let champion = wad_name.split('.').next().unwrap_or(champion).to_string();
    let read = |character: &str, n: u32| -> Result<Option<Vec<u8>>> {
        let Some(slot) = toc.get(&skin_bin_hash(character, n)) else {
            return Ok(None);
        };
        let bin = decompress(&read_slot(&wad, slot)?)?;
        with_own_resources(&bin, character, n, || skin_and_deps(&wad, &toc, &bin)).map(Some)
    };
    let skin_n =
        read(&champion, n)?.ok_or_else(|| anyhow!("the game has no skin {n} of {champion}"))?;
    let mut files: HashMap<u64, (String, Vec<u8>)> = HashMap::new();
    let skin0 = skin0_from(&skin_n, &champion, n)?;
    let skin0 = with_gear(
        &wad,
        &toc,
        &skin_n,
        skin0,
        gear,
        &format!("{champion} skin {n}"),
    );
    files.insert(skin_bin_hash(&champion, 0), (wad_name.clone(), skin0));
    // the skin's own animations as skin 0's (skins that share skin 0's have none of their own)
    if let Some(slot) = toc.get(&anim_bin_hash(&champion, n)) {
        let anim = decompress(&read_slot(&wad, slot)?)?;
        match anim0_from(&anim, &champion, n) {
            Ok(bin) => {
                files.insert(anim_bin_hash(&champion, 0), (wad_name.clone(), bin));
            }
            Err(e) => log::debug!("[SKINS] {champion} skin {n}: animations left as they are ({e})"),
        }
    }
    for sub in sub_characters(&wad, &toc, &champion)? {
        let Some(sub_n) = read(&sub, n)? else {
            continue;
        };
        match skin0_from(&sub_n, &sub, n) {
            Ok(bin) => {
                files.insert(skin_bin_hash(&sub, 0), (wad_name.clone(), bin));
            }
            Err(e) => log::debug!("[SKINS] {champion} skin {n}: {sub} left as it is ({e})"),
        }
    }
    Ok(Package { champion, files })
}

/// `bin` padded to the slot's size and compressed to fill it exactly, as the game's TOC says.
fn fit(bin: &[u8], slot: &Slot, key: &str) -> Result<Vec<u8>> {
    let padded = pad_prop_exact(bin, slot.usz as usize, 100)?;
    Ok(aligned(&padded, slot, key, 3)?.0)
}

/// `roots` depending on `Skin<n>.bin` alone.
fn only_dep(roots: &[u8], character: &str, n: u32) -> Result<Vec<u8>> {
    let mut bin = PropBin::parse(roots)?;
    bin.dependencies = vec![latin1(&format!(
        "DATA/Characters/{character}/Skins/Skin{n}.bin"
    ))];
    bin.to_bytes()
}

/// `a` with `b`'s objects (and dependencies) added.
fn merged(a: &[u8], b: &[u8]) -> Result<Vec<u8>> {
    let mut out = PropBin::parse(a)?;
    let more = PropBin::parse(b)?;
    for dep in more.dependencies {
        if !out.dependencies.contains(&dep) {
            out.dependencies.push(dep);
        }
    }
    out.classes.extend(more.classes);
    out.objects.extend(more.objects);
    out.to_bytes()
}

/// A skin BIN written into its slot as skin 0's, which can host other skins' roots.
struct Host {
    path: String,
    ph: u64,
    slot: Slot,
    bin: Vec<u8>,
    data: Vec<u8>,
}

/// Every skin of `champion` (and of its sub-characters) made to load skin 0, as the new chunks of
/// its WAD: (path under DATA/FINAL, [(offset, bytes)]), and how many skins were changed and left.
pub fn defaults(final_dir: &Path, champion: &str) -> Result<(BuiltWad, usize, usize)> {
    all_as(final_dir, champion, 0)
}

/// Every other skin of `champion` (and of its sub-characters) made to load skin `src`, skin 0
/// included: whatever skin a game or replay asks for, `src` is shown. Same result as
/// [`defaults`] for `src` 0.
pub fn all_as(final_dir: &Path, champion: &str, src: u32) -> Result<(BuiltWad, usize, usize)> {
    let wad = champion_wad(final_dir, champion)?;
    let toc = toc_of_file(&wad)?;
    let wad_name = wad.file_name().unwrap().to_string_lossy().into_owned();
    let champion = wad_name.split('.').next().unwrap_or(champion).to_string();
    let mut characters = vec![champion.clone()];
    characters.extend(sub_characters(&wad, &toc, &champion)?);
    let mut hosts: Vec<Host> = Vec::new();
    // skins whose slot is too small for their roots: (their path hash, slot, roots)
    let mut small: Vec<(u64, Slot, Vec<u8>, String)> = Vec::new();
    for character in &characters {
        let Some(slot0) = toc.get(&skin_bin_hash(character, src)) else {
            continue;
        };
        let skin0 = decompress(&read_slot(&wad, slot0)?)?;
        let skin0 =
            with_own_resources(&skin0, character, src, || skin_and_deps(&wad, &toc, &skin0))?;
        for n in 0..1000 {
            if n == src {
                continue;
            }
            let ph = skin_bin_hash(character, n);
            let Some(slot) = toc.get(&ph) else {
                continue;
            };
            let roots = match skin_as(&skin0, character, src, n)
                .and_then(|r| only_dep(&r, character, src))
            {
                Ok(r) => r,
                Err(e) => {
                    log::debug!("[SKINS] {character} skin {n} stays as it is: {e:#}");
                    continue;
                }
            };
            match fit(&roots, slot, &format!("{character}|default|{ph}")) {
                Ok(data) => hosts.push(Host {
                    path: format!("DATA/Characters/{character}/Skins/Skin{n}.bin"),
                    ph,
                    slot: *slot,
                    bin: roots,
                    data,
                }),
                Err(_) => small.push((ph, *slot, roots, format!("{character} skin {n}"))),
            }
        }
    }
    // the biggest slots first: they have the most room to spare
    hosts.sort_by_key(|h| std::cmp::Reverse(h.slot.csz));
    let mut stubs = Vec::new();
    let mut left = 0;
    for (ph, slot, roots, name) in small {
        let mut placed = false;
        for host in hosts.iter_mut() {
            let Ok(bin) = merged(&host.bin, &roots) else {
                continue;
            };
            let Ok(data) = fit(&bin, &host.slot, &format!("default|host|{}", host.ph)) else {
                continue;
            };
            let Ok(stub) = fit(
                &link_stub(std::slice::from_ref(&host.path)),
                &slot,
                &format!("default|link|{ph}"),
            ) else {
                break; // not even a link fits this slot
            };
            host.bin = bin;
            host.data = data;
            stubs.push((slot.off as u64, stub));
            placed = true;
            break;
        }
        if !placed {
            left += 1;
            log::debug!(
                "[SKINS] {name} stays as it is: its slot ({} B) is too small even for a link",
                slot.csz
            );
        }
    }
    let mut chunks: Vec<(u64, Vec<u8>)> = hosts
        .into_iter()
        .map(|h| (h.slot.off as u64, h.data))
        .chain(stubs)
        .collect();
    if chunks.is_empty() {
        bail!("no skin of {champion} could be made its default");
    }
    chunks.sort_by_key(|(off, _)| *off);
    let changed = chunks.len();
    Ok(((format!("Champions/{wad_name}"), chunks), changed, left))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn object(path: u32, extra: &[u8]) -> Vec<u8> {
        let mut blob = path.to_le_bytes().to_vec();
        blob.extend_from_slice(&1u16.to_le_bytes());
        // One link property (0x84) to the skin's own resources, kept as it is
        blob.extend_from_slice(&0x6228_6E7Eu32.to_le_bytes());
        blob.push(0x84);
        blob.extend_from_slice(extra);
        blob
    }

    #[test]
    fn hashes_match_riots() {
        // From LeagueSkins' Lulu 117009 package: Pix's skin 0 objects
        assert_eq!(skin_roots("lulufaerie", 0), (0xFC52_10CF, 0x735C_E245));
        assert_eq!(skin_roots("shacobox", 0), (0x5136_6706, 0xFD5D_A0DC));
        assert_eq!(
            path_hash("data/characters/lulufaerie/skins/skin0.bin"),
            0xF8E1_5A4D_1B7D_2C39
        );
    }

    #[test]
    fn skin_n_is_cut_down_to_its_roots_and_renamed() {
        let (root1, res1) = skin_roots("Ahri", 1);
        let (root0, res0) = skin_roots("Ahri", 0);
        let src = PropBin {
            version: 3,
            dependencies: vec![],
            classes: vec![0x9B67_E9F6, 0x1234_5678, 0xEF3A_0F33],
            objects: vec![
                object(root1, &res1.to_le_bytes()),
                object(0x5555, &[1, 2, 3, 4]),
                object(res1, &[9, 9, 9, 9]),
            ],
        }
        .to_bytes()
        .unwrap();
        let out = PropBin::parse(&skin0_from(&src, "Ahri", 1).unwrap()).unwrap();
        assert_eq!(
            out.dependencies,
            vec![b"DATA/Characters/Ahri/Skins/Skin1.bin".to_vec()]
        );
        assert_eq!(out.classes, vec![0x9B67_E9F6, 0xEF3A_0F33]);
        // Only the objects' own paths change: the link to skin 1's resources stays
        assert_eq!(out.objects[0], object(root0, &res1.to_le_bytes()));
        assert_eq!(out.objects[1], object(res0, &[9, 9, 9, 9]));
    }

    /// Mel's skin 0 keeps its list of effects in a shared BIN: the skins made from it get it too.
    #[test]
    fn effects_kept_in_a_shared_bin_come_along() {
        let ((root0, res0), (root1, res1)) = (skin_roots("Mel", 0), skin_roots("Mel", 1));
        let bin = |path, class, extra: &[u8]| {
            PropBin {
                version: 3,
                dependencies: vec![],
                classes: vec![class],
                objects: vec![object(path, extra)],
            }
            .to_bytes()
            .unwrap()
        };
        let own = bin(root0, 0x9B67_E9F6, &res0.to_le_bytes());
        let shared = bin(res0, 0xEF3A_0F33, &[9, 9, 9, 9]);
        let whole = with_own_resources(&own, "Mel", 0, || vec![own.clone(), shared]).unwrap();
        let out = PropBin::parse(&skin_as(&whole, "Mel", 0, 1).unwrap()).unwrap();
        assert_eq!(out.classes, vec![0x9B67_E9F6, 0xEF3A_0F33]);
        assert_eq!(out.objects[0], object(root1, &res0.to_le_bytes()));
        assert_eq!(out.objects[1], object(res1, &[9, 9, 9, 9]));
        // a skin with its own list is left alone, and nothing else is read
        let same = with_own_resources(&whole, "Mel", 0, || unreachable!()).unwrap();
        assert_eq!(same, whole);
    }

    #[test]
    fn a_bin_without_the_skins_roots_is_refused() {
        let src = PropBin {
            version: 3,
            dependencies: vec![],
            classes: vec![1],
            objects: vec![object(0x5555, &[0; 4])],
        }
        .to_bytes()
        .unwrap();
        assert!(skin0_from(&src, "Ahri", 1).is_err());
    }

    /// Against the League installed here: every skin of a few champions made their default.
    /// `cargo test --lib real_defaults -- --ignored --nocapture`
    #[test]
    #[ignore = "needs League installed"]
    fn real_defaults_change_every_skin() {
        let final_dir =
            PathBuf::from("/Applications/League of Legends.app/Contents/LoL/Game/DATA/FINAL");
        // LEAGUE_ALL_CHAMPIONS=1: every champion the game has
        let champions: Vec<String> = if std::env::var("LEAGUE_ALL_CHAMPIONS").is_ok() {
            std::fs::read_dir(final_dir.join("Champions"))
                .unwrap()
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let stem = name.strip_suffix(".wad.client")?;
                    (!stem.contains('.') && !stem.contains('_')).then(|| stem.to_string())
                })
                .collect()
        } else {
            ["Ashe", "Lux", "Lulu", "Yasuo", "Jinx"]
                .map(String::from)
                .to_vec()
        };
        let (mut skins, mut total_left) = (0, 0);
        for champ in &champions {
            let started = std::time::Instant::now();
            let ((rel, chunks), changed, left) = match defaults(&final_dir, champ) {
                Ok(d) => d,
                // not a champion (TFTChampion): no skins
                Err(e) if champ.starts_with("TFT") => {
                    println!("{champ}: {e}");
                    continue;
                }
                Err(e) => panic!("{champ}: {e:#}"),
            };
            let bytes: usize = chunks.iter().map(|(_, d)| d.len()).sum();
            println!(
                "{rel}: {changed} skins changed, {left} left, {} KB, {:.1} s",
                bytes / 1024,
                started.elapsed().as_secs_f32()
            );
            skins += changed;
            // only BINs too tiny for even a link stay (a few of Jinx's side character)
            assert!(left <= 10, "{rel}: {left} skins stay as they are");
            total_left += left;
            assert!(changed > 0);
            // what the game checks: each chunk fills its slot, matches its checksum and
            // decompresses to the slot's size, as a readable BIN
            let toc = toc_of_file(&final_dir.join(&rel)).unwrap();
            let by_off: HashMap<u64, &Slot> = toc.values().map(|s| (s.off as u64, s)).collect();
            for (off, data) in &chunks {
                let slot = by_off[off];
                assert_eq!(data.len(), slot.csz as usize);
                assert_eq!(super::super::wad::xx3(data), slot.ck);
                let bin = decompress(data).unwrap();
                assert_eq!(bin.len(), slot.usz as usize);
                PropBin::parse(&bin).unwrap();
            }
            // each new chunk is exactly its slot's size and the slots don't overlap
            assert!(chunks
                .windows(2)
                .all(|w| w[0].0 + w[0].1.len() as u64 <= w[1].0));
        }
        println!(
            "{} WADs: {skins} skins changed, {total_left} left",
            champions.len()
        );
    }

    /// MVP T1 Miss Fortune (skin 69) has gear: made skin 0, the first gear's guns show.
    #[test]
    #[ignore = "needs League installed"]
    fn real_gear_skins_show_their_first_gear() {
        let final_dir =
            PathBuf::from("/Applications/League of Legends.app/Contents/LoL/Game/DATA/FINAL");
        assert_eq!(
            skin_gears(&final_dir, "MissFortune", 69).unwrap(),
            ["Gun2025", "Gun2023", "Gun2024"]
        );
        assert!(skin_gears(&final_dir, "MissFortune", 1).unwrap().is_empty());
        // her chromas have the same gears
        assert_eq!(skin_gears(&final_dir, "MissFortune", 70).unwrap().len(), 3);
        // the second gear: C_Gun23 and its wings shown, gear A's gun hidden
        let pkg = skin_package(&final_dir, "MissFortune", 69, 1).unwrap();
        let (_, bin) = &pkg.files[&skin_bin_hash("MissFortune", 0)];
        let hidden = string_field(bin, "initialSubmeshToHide").unwrap();
        assert!(!hidden
            .split(' ')
            .any(|n| n == "C_Gun23" || n == "C_Gun23_Wings"));
        assert!(hidden.split(' ').any(|n| n == "A_Gun25"));
        let pkg = skin_package(&final_dir, "MissFortune", 69, 0).unwrap();
        let (_, bin) = &pkg.files[&skin_bin_hash("MissFortune", 0)];
        let hidden = string_field(bin, "initialSubmeshToHide").unwrap();
        println!("hidden now: {hidden}");
        assert!(!hidden
            .split(' ')
            .any(|n| n == "A_Gun25" || n == "A_Gun25_Gem"));
        for still in [
            "A_Gun24",
            "B_Gun24",
            "C_Gun23",
            "C_Gun23_Wings",
            "Throne",
            "Stairs",
        ] {
            assert!(hidden.split(' ').any(|n| n == still), "{still} shown");
        }
        // the first gear's effects in the skin's resource map, as in LeagueSkins' package
        let resolver = PropBin::parse(bin).unwrap();
        let map = (0..resolver.object_count())
            .find_map(|i| u32_map(&resolver.objects[i], "resourceMap"))
            .unwrap();
        for (k, v) in [
            (0xc2fc29a7u32, 0x121a043du32),
            (0x73512415, 0xc94f187f),
            (0xe9c55893, 0x1e488775),
        ] {
            assert!(map.contains(&(k, v)), "{k:08x} not {v:08x}");
        }
        // no gear data left, as in LeagueSkins' package
        assert!(u32_list(bin, "mGearSkinUpgrades", 0x84).is_none());
        PropBin::parse(bin).unwrap();
        // its own animations go in as skin 0's
        let (_, anim) = &pkg.files[&anim_bin_hash("MissFortune", 0)];
        let anim = PropBin::parse(anim).unwrap();
        assert_eq!(
            anim.object_path(0),
            fnv1a_32("Characters/MissFortune/Animations/Skin0")
        );
        // and the whole skin is placed
        let mut b = super::super::builder::Builder::new(&final_dir, Some(11)).unwrap();
        assert!(b.add_package(&pkg, "MissFortune skin 69"));
        let build = b.finish().unwrap();
        println!(
            "built into {:?}",
            build
                .wads
                .iter()
                .map(|(r, c)| (r.as_str(), c.len()))
                .collect::<Vec<_>>()
        );
        // High Noon Ashe: her gears named by the parts they show; the second hides her usual body
        assert_eq!(
            skin_gears(&final_dir, "Ashe", 17).unwrap(),
            ["Base", "Transform"]
        );
        let pkg = skin_package(&final_dir, "Ashe", 17, 1).unwrap();
        let (_, bin) = &pkg.files[&skin_bin_hash("Ashe", 0)];
        let hidden = string_field(bin, "initialSubmeshToHide").unwrap();
        println!("Ashe transform hides: {hidden}");
        assert!(!hidden.split(' ').any(|n| n == "Transform_Mat"));
        assert!(hidden.split(' ').any(|n| n == "Horse_Mat"));
        // Elementalist Lux: a gear is a whole form, her model and texture with it
        assert_eq!(skin_gears(&final_dir, "Lux", 7).unwrap()[3], "LuxFire");
        let pkg = skin_package(&final_dir, "Lux", 7, 3).unwrap();
        let (_, bin) = &pkg.files[&skin_bin_hash("Lux", 0)];
        PropBin::parse(bin).unwrap();
        assert!(
            string_field(bin, "simpleSkin").unwrap().contains("LuxFire"),
            "not her Fire model"
        );
        assert!(u32_list(bin, "mGearSkinUpgrades", 0x84).is_none());
        let mut b = super::super::builder::Builder::new(&final_dir, Some(11)).unwrap();
        assert!(b.add_package(&pkg, "Lux skin 7"));
        b.finish().unwrap();
        // a skin without gear is left as it is
        let pkg = skin_package(&final_dir, "MissFortune", 1, 0).unwrap();
        assert!(!pkg.files.is_empty());
    }
}
