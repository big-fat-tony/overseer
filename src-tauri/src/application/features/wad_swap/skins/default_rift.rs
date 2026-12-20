//! Summoner's Rift's usual ground while an event map skin (Snowdown's `Milkshake_SRS`) is on,
//! worked out from the game's own files each patch. The rules are those of TheKillerey's
//! "Default Summoner Rift" mod, read from its 16.23.2 release (tools/replay/FOLLOW_CAM.md,
//! "Normal map: how it works"):
//!
//! 1. The event container: of the map skins with the Default skin's objects CFG and navgrid
//!    (the same playable map), the one whose container uses the most static materials the
//!    Default container lacks. Every map skin drawing its mesh or using any of those materials
//!    links to the Default container (and takes its grass tint) in map11.bin.
//! 2. The event container places objects the Default one lacks, and the game (a replay too)
//!    expects them: without them it crashes at spawn. Every chunk item of the event container
//!    that no chunk of the Default container has goes into the Default `SRS_Shop` chunk:
//!    - an item with a `Character` and its own skin field (the shopkeepers) gets the character's
//!      Skin0;
//!    - an item that only places a point (transform and name) stays as it is;
//!    - every other item (meshes, characters such as the train, effects, sounds) moves 20000
//!      under the map; an effect also plays an existing Default effect, a sound no event.
//! 3. The Default container's materials BIN is too small a slot for that, so it becomes a stub
//!    loading the event container's materials BIN path, and that slot (no map skin links to it
//!    now) holds the Default BIN with the items.
//!
//! 4. The characters only the event's placeables name (the Snowdown train, poros) are still
//!    spawned as units: their skin BINs in the map WAD hide every submesh of their mesh, as the
//!    mod does for the train, and lose their effects (which frees the room the longer BIN needs).
//!
//! 5. The event map skins' character skin lists (turrets, inhibitors, nexus, camps, epic
//!    monsters, shopkeepers in their Snowdown skins) get skin 0 for every character, in
//!    map11.bin (the mod swaps those skin BINs for the base ones instead).
//!
//! Every file keeps its slot's size and checksum (the game checks both).

use std::collections::HashSet;
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};

use super::chunks::aligned;
use super::fields::{fields_at, object_fields};
use super::generate::fnv1a_32;
use super::payload::{link_stub, pad_prop_exact};
use super::propbin::PropBin;
use super::wad::{decompress, holds_patch, path_hash, read_slot, toc_of_file, xx3, Slot, Toc};
use crate::application::features::wad_swap::swap::BuiltWad;

pub const MAP_WAD: &str = "Maps/Shipping/Map11.wad.client";
const MAP_BIN: &str = "data/maps/shipping/map11/map11.bin";
const MAP_SKIN_CLASS: u32 = 0xcd19_ef3c;
const CHUNK_CLASS: u32 = 0xb25c_0a3f;
const STATIC_MATERIAL_CLASS: u32 = 0xff9d_3409;
const MAP_SKIN_NAME: u32 = 0x8d39_bde6;
const CONTAINER_LINK: u32 = 0x960e_fd81;
const OBJECTS_CFG: u32 = 0xe128_1da0;
const NAVGRID: u32 = 0x6324_2493;
const GRASS_TINT: u32 = 0xbac3_a0fa;
/// A map skin's list of {character name hash, skin number}: which skin each map character
/// (turret, inhibitor, nexus, camps, monsters, minions) wears with that map skin.
const CHARACTER_SKINS: u32 = 0x2d32_85eb;
const CHARACTER_SKIN_ID: u32 = 0x7b34_fa25;
/// A chunk's `items` map: hash -> placeable.
const ITEMS: u32 = 0x3a79_338f;
/// The shopkeepers' own skin field, next to their `Character`.
const OWN_SKIN: u32 = 0xa847_e0a9;
const SHOP_CHUNK: &str = "Maps/MapGeometry/Map11/Chunks/SRS_Shop";
/// The Default effect hidden effects play (the mod's choice).
const QUIET_EFFECT: &str = "Maps/Shipping/Map11/Particles/Default/SR_InfernalRift_MeepOrbit";
/// A skin's `skinMeshProperties` and its mesh scale (f32).
const SKIN_MESH: u32 = 0x45ff_5904;
/// In `skinMeshProperties` (whose mesh is its `.skn` string): the submeshes hidden from the
/// start (names separated by spaces), and a bool the mod sets false with them (shadows, it
/// seems).
const SUBMESH_HIDE: u32 = 0x80b7_f78f;
const CASTS_SHADOW: u32 = 0xb0db_b527;
/// A particle effect definition.
const EFFECT_CLASS: u32 = 0x45cd_899f;
/// Under the map: where hidden placeables go.
const HIDDEN_Y: f32 = -20000.0;

fn materials_path(container: &str) -> String {
    format!("data/{}.materials.bin", container.to_lowercase())
}

fn mesh_path(container: &str) -> String {
    format!("data/{}.mapgeo", container.to_lowercase())
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// A struct value (class, size, count, fields) with the field at `path` (names, nested
/// structs first) replaced by `new(kind, value)`; the sizes on the way rewritten. None when the
/// field is not there.
fn edit_struct(value: &[u8], path: &[u32], new: &dyn Fn(u8, &[u8]) -> Vec<u8>) -> Option<Vec<u8>> {
    let class = u32_at(value, 0);
    if class == 0 {
        return None;
    }
    let count = u16::from_le_bytes(value.get(8..10)?.try_into().ok()?) as usize;
    let fields = fields_at(value, 10, count)?;
    let mut found = false;
    let mut body = Vec::new();
    for f in &fields {
        let v = f.value(value);
        if !found && f.name == path[0] {
            let nv = if path.len() == 1 {
                new(f.kind, v)
            } else if matches!(f.kind, 0x82 | 0x83) {
                edit_struct(v, &path[1..], new)?
            } else {
                return None;
            };
            body.extend_from_slice(&f.name.to_le_bytes());
            body.push(f.kind);
            body.extend_from_slice(&nv);
            found = true;
        } else {
            body.extend_from_slice(f.bytes(value));
        }
    }
    if !found {
        return None;
    }
    let mut out = class.to_le_bytes().to_vec();
    out.extend_from_slice(&((2 + body.len()) as u32).to_le_bytes());
    out.extend_from_slice(&(fields.len() as u16).to_le_bytes());
    out.extend_from_slice(&body);
    Some(out)
}

/// The (key, placeable) pairs of an `items` map value.
fn items_of(map: &[u8]) -> Result<Vec<(u32, Vec<u8>)>> {
    if map.len() < 10 || map[0] != 0x11 || map[1] != 0x82 {
        bail!("not a hash -> placeable map");
    }
    let count = u32_at(map, 6) as usize;
    let mut at = 10;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let key = u32_at(map, at);
        let class = u32_at(map, at + 4);
        let len = if class == 0 {
            4
        } else {
            8 + u32_at(map, at + 8) as usize
        };
        out.push((
            key,
            map.get(at + 4..at + 4 + len)
                .context("truncated map")?
                .to_vec(),
        ));
        at += 4 + len;
    }
    Ok(out)
}

fn items_map(items: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let body: usize = items.iter().map(|(_, v)| 4 + v.len()).sum();
    let mut m = vec![0x11, 0x82];
    m.extend_from_slice(&((4 + body) as u32).to_le_bytes());
    m.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for (k, v) in items {
        m.extend_from_slice(&k.to_le_bytes());
        m.extend_from_slice(v);
    }
    m
}

/// A placeable as the rules leave it (None: as it is).
fn adjusted(v: &[u8]) -> Vec<u8> {
    let class = u32_at(v, 0);
    if class == 0 {
        return v.to_vec();
    }
    let count = u16::from_le_bytes([v[8], v[9]]) as usize;
    let Some(fields) = fields_at(v, 10, count) else {
        return v.to_vec();
    };
    let has = |n: &str| fields.iter().any(|f| f.name == fnv1a_32(n));
    let character = fnv1a_32("Character");
    if fields.iter().any(|f| f.name == character) && fields.iter().any(|f| f.name == OWN_SKIN) {
        // a shopkeeper: its usual skin
        return edit_struct(v, &[character, fnv1a_32("Skin")], &|_, old| {
            let s = String::from_utf8_lossy(&old[2..]).into_owned();
            let s = match s.rfind("/Skin") {
                Some(i) => format!("{}/Skin0", &s[..i]),
                None => s,
            };
            let mut out = (s.len() as u16).to_le_bytes().to_vec();
            out.extend_from_slice(s.as_bytes());
            out
        })
        .unwrap_or_else(|| v.to_vec());
    }
    let marker = fields
        .iter()
        .all(|f| f.name == fnv1a_32("transform") || f.name == fnv1a_32("name"));
    if marker {
        return v.to_vec();
    }
    let mut v = edit_struct(v, &[fnv1a_32("transform")], &|kind, m| {
        let mut m = m.to_vec();
        if kind == 14 && m.len() == 64 {
            m[52..56].copy_from_slice(&HIDDEN_Y.to_le_bytes());
        }
        m
    })
    .unwrap_or_else(|| v.to_vec());
    if has("system") {
        let quiet = fnv1a_32(QUIET_EFFECT).to_le_bytes().to_vec();
        v = edit_struct(&v, &[fnv1a_32("system")], &|_, _| quiet.clone()).unwrap_or(v);
    }
    if has("EventName") {
        v = edit_struct(&v, &[fnv1a_32("EventName")], &|_, _| vec![0, 0]).unwrap_or(v);
    }
    v
}

/// The characters a placeable names (`Characters/<name>/CharacterRecords/Root`).
fn characters_in(v: &[u8]) -> Vec<String> {
    let re = regex::bytes::Regex::new(r"Characters/([A-Za-z0-9_]+)/CharacterRecords/Root").unwrap();
    re.captures_iter(v)
        .map(|c| String::from_utf8_lossy(&c[1]).to_lowercase())
        .collect()
}

/// A character's skin BIN with every submesh hidden and its effects dropped (rule 4): the unit
/// stays, unseen.
fn unseen_skin(
    bin: &[u8],
    submeshes: &dyn Fn(&str) -> Option<Vec<String>>,
) -> Result<Option<Vec<u8>>> {
    let mut b = PropBin::parse(bin)?;
    let mut changed = false;
    for i in 0..b.objects.len() {
        let blob = b.objects[i].clone();
        let Some(fs) = object_fields(&blob) else {
            continue;
        };
        let Some(mesh) = fs
            .iter()
            .find(|f| f.name == SKIN_MESH && matches!(f.kind, 0x82 | 0x83))
        else {
            continue;
        };
        // every submesh of its mesh hidden from the start, as the mod hides the train's
        let mv = mesh.value(&blob);
        let Some(skn) =
            fields_at(mv, 10, u16::from_le_bytes([mv[8], mv[9]]) as usize).and_then(|fs| {
                fs.into_iter()
                    .filter(|f| f.kind == 16)
                    .map(|f| String::from_utf8_lossy(&f.value(mv)[2..]).into_owned())
                    .find(|s| s.to_lowercase().ends_with(".skn"))
            })
        else {
            continue;
        };
        let Some(names) = submeshes(&skn) else {
            continue;
        };
        let count = u16::from_le_bytes([mv[8], mv[9]]) as usize;
        let Some(mfs) = fields_at(mv, 10, count) else {
            continue;
        };
        let mut body = Vec::new();
        let mut n = 0u16;
        for f in &mfs {
            if f.name != SUBMESH_HIDE && f.name != CASTS_SHADOW {
                body.extend_from_slice(f.bytes(mv));
                n += 1;
            }
        }
        body.extend_from_slice(&CASTS_SHADOW.to_le_bytes());
        body.extend_from_slice(&[1, 0]);
        let hide = names.join(" ");
        body.extend_from_slice(&SUBMESH_HIDE.to_le_bytes());
        body.push(16);
        body.extend_from_slice(&(hide.len() as u16).to_le_bytes());
        body.extend_from_slice(hide.as_bytes());
        n += 2;
        let mut v = mv[..4].to_vec();
        v.extend_from_slice(&((2 + body.len()) as u32).to_le_bytes());
        v.extend_from_slice(&n.to_le_bytes());
        v.extend_from_slice(&body);
        let mut out = blob[..6].to_vec();
        for f in &fs {
            if f.name == SKIN_MESH {
                out.extend_from_slice(&f.name.to_le_bytes());
                out.push(f.kind);
                out.extend_from_slice(&v);
            } else {
                out.extend_from_slice(f.bytes(&blob));
            }
        }
        b.objects[i] = out;
        changed = true;
    }
    if !changed {
        return Ok(None);
    }
    // its effects go too (a steaming, glowing nothing otherwise); that also frees the room the
    // checksum solver needs in a slot the game's own compression fills
    let keep: Vec<bool> = b.classes.iter().map(|c| *c != EFFECT_CLASS).collect();
    let mut k = keep.iter();
    b.objects.retain(|_| *k.next().unwrap());
    let mut k = keep.iter();
    b.classes.retain(|_| *k.next().unwrap());
    Ok(Some(b.to_bytes()?))
}

/// The submesh names of a mesh (.skn) in the map WAD.
fn skn_submeshes(wad: &Path, toc: &Toc, skn: &str) -> Option<Vec<String>> {
    let slot = toc.get(&path_hash(skn))?;
    let raw = read_slot(wad, slot).ok()?;
    let d = if slot.kind == 3 {
        decompress(&raw).ok()?
    } else {
        raw
    };
    if d.get(..4)? != [0x33, 0x22, 0x11, 0x00] {
        return None;
    }
    let count = u32_at(&d, 8) as usize;
    (0..count)
        .map(|i| {
            let name = d.get(12 + i * 80..12 + i * 80 + 64)?;
            let end = name.iter().position(|b| *b == 0).unwrap_or(64);
            Some(String::from_utf8_lossy(&name[..end]).into_owned())
        })
        .collect()
}

/// Every chunk item of a materials BIN: (key, placeable).
fn chunk_items(bin: &PropBin) -> Result<Vec<(u32, Vec<u8>)>> {
    let mut out = Vec::new();
    for (c, blob) in bin.classes.iter().zip(&bin.objects) {
        if *c != CHUNK_CLASS {
            continue;
        }
        if let Some(f) = object_fields(blob).and_then(|fs| fs.into_iter().find(|f| f.name == ITEMS))
        {
            out.extend(items_of(f.value(blob))?);
        }
    }
    Ok(out)
}

fn static_materials(bin: &PropBin) -> HashSet<u32> {
    (0..bin.objects.len())
        .filter(|&i| bin.classes[i] == STATIC_MATERIAL_CLASS)
        .map(|i| bin.object_path(i))
        .collect()
}

/// The Default materials BIN with the event container's own placeables (rule 2). Returns the
/// BIN and how many placeables went in.
pub fn usual_materials(
    event_bin: &[u8],
    usual_bin: &[u8],
) -> Result<(Vec<u8>, usize, Vec<String>)> {
    let event = PropBin::parse(event_bin)?;
    let mut usual = PropBin::parse(usual_bin)?;
    let usual_items = chunk_items(&usual)?;
    let have: HashSet<u32> = usual_items.iter().map(|(k, _)| *k).collect();
    let mut seen = HashSet::new();
    let own: Vec<(u32, Vec<u8>)> = chunk_items(&event)?
        .into_iter()
        .filter(|(k, _)| !have.contains(k) && seen.insert(*k))
        .collect();
    // the characters only the event places (the train): rule 4
    let usual_chars: HashSet<String> = usual_items
        .iter()
        .flat_map(|(_, v)| characters_in(v))
        .collect();
    let mut chars: Vec<String> = own
        .iter()
        .flat_map(|(_, v)| characters_in(v))
        .filter(|c| !usual_chars.contains(c))
        .collect();
    chars.sort();
    chars.dedup();
    let added: Vec<(u32, Vec<u8>)> = own.into_iter().map(|(k, v)| (k, adjusted(&v))).collect();
    let shop = fnv1a_32(SHOP_CHUNK);
    let i = (0..usual.objects.len())
        .find(|&i| usual.object_path(i) == shop)
        .ok_or_else(|| anyhow!("no SRS_Shop chunk in the Default container"))?;
    let blob = usual.objects[i].clone();
    let fs = object_fields(&blob).ok_or_else(|| anyhow!("bad SRS_Shop chunk"))?;
    let mut out = blob[..6].to_vec();
    for f in &fs {
        if f.name == ITEMS {
            let mut items = items_of(f.value(&blob))?;
            items.extend(added.iter().cloned());
            out.extend_from_slice(&f.name.to_le_bytes());
            out.push(f.kind);
            out.extend_from_slice(&items_map(&items));
        } else {
            out.extend_from_slice(f.bytes(&blob));
        }
    }
    usual.objects[i] = out;
    Ok((usual.to_bytes()?, added.len(), chars))
}

struct MapSkin {
    index: usize,
    name: String,
    link: String,
}

fn string_of(blob: &[u8], name: u32) -> Option<String> {
    let f = object_fields(blob)?
        .into_iter()
        .find(|f| f.name == name && f.kind == 16)?;
    Some(String::from_utf8_lossy(&f.value(blob)[2..]).into_owned())
}

fn field_bytes(blob: &[u8], name: u32) -> Option<Vec<u8>> {
    let f = object_fields(blob)?.into_iter().find(|f| f.name == name)?;
    Some(f.bytes(blob).to_vec())
}

/// The plan of rule 1: the Default container, the event container, and the map skins to link
/// to the Default one.
struct Plan {
    usual: String,
    event: String,
    relink: Vec<MapSkin>,
}

fn plan(map: &PropBin, wad: &Path, toc: &Toc) -> Result<Plan> {
    let skins: Vec<MapSkin> = (0..map.objects.len())
        .filter(|&i| map.classes[i] == MAP_SKIN_CLASS)
        .filter_map(|i| {
            let b = &map.objects[i];
            Some(MapSkin {
                index: i,
                name: string_of(b, MAP_SKIN_NAME)?,
                link: string_of(b, CONTAINER_LINK)?,
            })
        })
        .collect();
    let default = skins
        .iter()
        .find(|s| s.name == "Default")
        .ok_or_else(|| anyhow!("no Default map skin"))?;
    let dblob = &map.objects[default.index];
    let same_map = |b: &[u8]| {
        field_bytes(b, OBJECTS_CFG) == field_bytes(dblob, OBJECTS_CFG)
            && field_bytes(b, NAVGRID) == field_bytes(dblob, NAVGRID)
    };
    let cache: std::cell::RefCell<std::collections::HashMap<String, Option<HashSet<u32>>>> =
        Default::default();
    // a container's static materials (each materials BIN read once)
    let mats_of = |container: &str| -> Option<HashSet<u32>> {
        if let Some(m) = cache.borrow().get(container) {
            return m.clone();
        }
        let m = (|| {
            let slot = toc.get(&path_hash(&materials_path(container)))?;
            let bin = PropBin::parse(&decompress(&read_slot(wad, slot).ok()?).ok()?).ok()?;
            Some(static_materials(&bin))
        })();
        cache.borrow_mut().insert(container.to_string(), m.clone());
        m
    };
    let usual_mats = mats_of(&default.link).ok_or_else(|| anyhow!("no Default materials"))?;
    let mut best: Option<(usize, String)> = None;
    let mut seen = HashSet::new();
    for s in &skins {
        if s.link == default.link
            || !seen.insert(s.link.clone())
            || !same_map(&map.objects[s.index])
        {
            continue;
        }
        let Some(mats) = mats_of(&s.link) else {
            continue;
        };
        let own = mats.difference(&usual_mats).count();
        if own > 0 && best.as_ref().is_none_or(|(n, _)| own > *n) {
            best = Some((own, s.link.clone()));
        }
    }
    let (_, event) = best.ok_or_else(|| anyhow!("no event map skin: the map is the usual one"))?;
    let mesh = |c: &str| toc.get(&path_hash(&mesh_path(c))).map(|s| s.off);
    let event_mesh = mesh(&event);
    let usual = default.link.clone();
    // the event's own materials: a skin whose container uses any of them shows the event too
    let event_mats: HashSet<u32> = mats_of(&event)
        .ok_or_else(|| anyhow!("no materials for {event}"))?
        .difference(&usual_mats)
        .copied()
        .collect();
    let relink = skins
        .into_iter()
        .filter(|s| {
            s.link != usual
                && (mesh(&s.link) == event_mesh
                    || mats_of(&s.link).is_some_and(|m| !m.is_disjoint(&event_mats)))
        })
        .collect();
    Ok(Plan {
        usual,
        event,
        relink,
    })
}

/// map11.bin with the planned map skins linking to the Default container, with its grass tint.
fn relinked(map: &PropBin, plan: &Plan) -> Result<Vec<u8>> {
    let mut map = map.clone();
    let default = (0..map.objects.len())
        .find(|&i| {
            map.classes[i] == MAP_SKIN_CLASS
                && string_of(&map.objects[i], MAP_SKIN_NAME).as_deref() == Some("Default")
        })
        .ok_or_else(|| anyhow!("no Default map skin"))?;
    let dblob = map.objects[default].clone();
    for s in &plan.relink {
        let blob = map.objects[s.index].clone();
        let fs = object_fields(&blob).ok_or_else(|| anyhow!("bad map skin {}", s.name))?;
        let mut out = blob[..6].to_vec();
        for f in &fs {
            if f.name == CHARACTER_SKINS && f.kind == 0x81 {
                out.extend_from_slice(&f.name.to_le_bytes());
                out.push(f.kind);
                out.extend_from_slice(&usual_character_skins(f.value(&blob))?);
                continue;
            }
            match (f.name == CONTAINER_LINK || f.name == GRASS_TINT)
                .then(|| field_bytes(&dblob, f.name))
                .flatten()
            {
                Some(v) => out.extend_from_slice(&v),
                None => out.extend_from_slice(f.bytes(&blob)),
            }
        }
        map.objects[s.index] = out;
    }
    map.to_bytes()
}

/// A map skin's character skin list (character -> skin number: the event's turrets, inhibitors,
/// nexus, monsters...) with every skin number 0, the characters' usual skin (rule 5). The same
/// size: the list keeps its bytes but those numbers.
fn usual_character_skins(list: &[u8]) -> Result<Vec<u8>> {
    if list.len() < 9 || !matches!(list[0], 0x82 | 0x83) {
        bail!("not a list of structs");
    }
    let count = u32_at(list, 5) as usize;
    let mut out = list[..9].to_vec();
    let mut at = 9;
    for _ in 0..count {
        let class = u32_at(list, at);
        let len = if class == 0 {
            4
        } else {
            8 + u32_at(list, at + 4) as usize
        };
        let item = list
            .get(at..at + len)
            .context("truncated character skin list")?;
        let usual = edit_struct(item, &[CHARACTER_SKIN_ID], &|kind, old| {
            if kind == 7 {
                vec![0; 4]
            } else {
                old.to_vec()
            }
        })
        .unwrap_or_else(|| item.to_vec());
        out.extend_from_slice(&usual);
        at += len;
    }
    if at != list.len() || out.len() != list.len() {
        bail!("the character skin list did not keep its size");
    }
    Ok(out)
}

/// The game's own stored file at `path` of the map WAD, decompressed, and its slot.
fn game_file(wad: &Path, toc: &Toc, path: &str) -> Result<(Slot, Vec<u8>)> {
    let slot = *toc
        .get(&path_hash(path))
        .ok_or_else(|| anyhow!("no {path}"))?;
    let stored = read_slot(wad, &slot)?;
    if slot.kind != 3 || xx3(&stored) != slot.ck || holds_patch(&stored) {
        bail!("{path} doesn't hold the game's own file: repair the game");
    }
    Ok((slot, decompress(&stored)?))
}

/// The chunks of Map11.wad.client that turn the event ground into the usual one (rules 1-3).
pub fn build(final_dir: &Path) -> Result<BuiltWad> {
    let wad = final_dir.join(MAP_WAD);
    let toc = toc_of_file(&wad)?;
    let (map_slot, map_bin) = game_file(&wad, &toc, MAP_BIN)?;
    let map = PropBin::parse(&map_bin)?;
    let plan = plan(&map, &wad, &toc)?;
    let (host, event) = game_file(&wad, &toc, &materials_path(&plan.event))?;
    let (stub_slot, usual) = game_file(&wad, &toc, &materials_path(&plan.usual))?;
    let (bin, placed, chars) = usual_materials(&event, &usual)?;
    let padded = pad_prop_exact(&bin, host.usz as usize, 100)?;
    let (host_data, _) = aligned(&padded, &host, "Map11|usual-ground|host", 3)?;
    let stub = link_stub(&[format!("DATA/{}.materials.bin", plan.event)]);
    let stub = pad_prop_exact(&stub, stub_slot.usz as usize, 100)?;
    let (stub_data, _) = aligned(&stub, &stub_slot, "Map11|usual-ground|stub", 3)?;
    let map = pad_prop_exact(&relinked(&map, &plan)?, map_slot.usz as usize, 100)?;
    let (map_data, _) = aligned(&map, &map_slot, "Map11|usual-ground|map", 19)?;
    let names: Vec<&str> = plan.relink.iter().map(|s| s.name.as_str()).collect();
    log::info!(
        "[MAP] Usual ground: {names:?} ({}) link to {}, {placed} of its placeables kept",
        plan.event,
        plan.usual
    );
    let mut chunks = vec![
        (host.off as u64, host_data),
        (stub_slot.off as u64, stub_data),
        (map_slot.off as u64, map_data),
    ];
    // rule 4: the event's own characters (the train) keep their units, unseen
    let submeshes = |skn: &str| skn_submeshes(&wad, &toc, skn);
    let mut hidden = Vec::new();
    for c in &chars {
        for n in 0..100 {
            let p = format!("data/characters/{c}/skins/skin{n}.bin");
            let Some(slot) = toc.get(&path_hash(&p)).copied() else {
                continue;
            };
            let Ok((_, bin)) = game_file(&wad, &toc, &p) else {
                continue;
            };
            let Some(new) = unseen_skin(&bin, &submeshes)? else {
                continue;
            };
            match pad_prop_exact(&new, slot.usz as usize, 100).and_then(|b| {
                aligned(&b, &slot, &format!("Map11|usual-ground|{p}"), 3).map(|(d, _)| d)
            }) {
                Ok(d) => {
                    chunks.push((slot.off as u64, d));
                    hidden.push(format!("{c} skin {n}"));
                }
                Err(e) => log::warn!("[MAP] {p} stays seen: {e:#}"),
            }
        }
    }
    log::info!("[MAP] Unseen: {hidden:?}");
    chunks.sort_by_key(|(o, _)| *o);
    Ok((MAP_WAD.to_string(), chunks))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against the installed game: what the rules find (reads only).
    /// `cargo test --lib usual_ground_on_this_install -- --ignored --nocapture`
    #[test]
    #[ignore = "needs League installed"]
    fn usual_ground_on_this_install() {
        let fd = std::path::PathBuf::from(r"C:\Riot Games\League of Legends\Game\DATA\FINAL");
        let wad = fd.join(MAP_WAD);
        let toc = toc_of_file(&wad).unwrap();
        let (_, map_bin) = game_file(&wad, &toc, MAP_BIN).unwrap();
        let p = plan(&PropBin::parse(&map_bin).unwrap(), &wad, &toc).unwrap();
        let names: Vec<&str> = p.relink.iter().map(|s| s.name.as_str()).collect();
        println!("usual {} event {} relink {names:?}", p.usual, p.event);
        let (_, event) = game_file(&wad, &toc, &materials_path(&p.event)).unwrap();
        let (_, usual) = game_file(&wad, &toc, &materials_path(&p.usual)).unwrap();
        let (_, placed, chars) = usual_materials(&event, &usual).unwrap();
        println!("placed {placed}, event characters {chars:?}");
        for c in &chars {
            for n in 0..100 {
                let p = format!("data/characters/{c}/skins/skin{n}.bin");
                if toc.contains_key(&path_hash(&p)) {
                    let (_, bin) = game_file(&wad, &toc, &p).unwrap();
                    let sub = |skn: &str| skn_submeshes(&wad, &toc, skn);
                    println!(
                        "  {p}: unseen {}",
                        unseen_skin(&bin, &sub).unwrap().is_some()
                    );
                }
            }
        }
        let built = build(&fd).unwrap();
        let offs: HashSet<u64> = built.1.iter().map(|(o, _)| *o).collect();
        for n in 0..2 {
            let p = format!("data/characters/sru_train/skins/skin{n}.bin");
            let slot = toc[&path_hash(&p)];
            println!("{p} in the build: {}", offs.contains(&(slot.off as u64)));
        }
        println!("{} chunks", built.1.len());
    }
}
