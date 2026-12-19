//! What goes into a slot before it is compressed and aligned (Rose's build.py, "payload
//! makers"): BINs padded or split to fit, banks padded and renamed, meshes trimmed, paths
//! rewritten.

use std::collections::HashMap;

use anyhow::{anyhow, bail, Result};

use super::propbin::{dummy_entry_cost, PropBin, DUMMY_STRING_MAX};

fn u16_at(b: &[u8], o: usize) -> Result<u16> {
    b.get(o..o + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| anyhow!("truncated at {o}"))
}

fn u32_at(b: &[u8], o: usize) -> Result<u32> {
    b.get(o..o + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| anyhow!("truncated at {o}"))
}

/// A PROP v3 file padded to exactly `target_size` bytes with harmless dummy objects. Their paths
/// start at `dummy_index`: BINs loaded together (a stub and the parts it links) take different
/// ranges, so no two share an object.
pub fn pad_prop_exact(raw: &[u8], target_size: usize, dummy_index: u32) -> Result<Vec<u8>> {
    if raw.len() == target_size {
        return Ok(raw.to_vec());
    }
    if raw.len() > target_size {
        bail!(
            "PROP bin ({} B) exceeds slot usz ({target_size} B)",
            raw.len()
        );
    }
    let mut pb = PropBin::parse(raw)?;
    let need = target_size - pb.to_bytes()?.len();
    let overhead = dummy_entry_cost(0);
    if need < overhead {
        bail!("PROP bin needs {need} B pad (min dummy is {overhead} B)");
    }
    let max_per = overhead + DUMMY_STRING_MAX;
    let k = need.div_ceil(max_per);
    let mut rem = need - overhead * k;
    for i in 0..k {
        let slen = DUMMY_STRING_MAX.min(rem);
        rem -= slen;
        pb.append_dummy(slen, dummy_index + i as u32)?;
    }
    let out = pb.to_bytes()?;
    if out.len() != target_size {
        bail!("padded PROP is {} B, expected {target_size} B", out.len());
    }
    PropBin::parse(&out)?;
    Ok(out)
}

/// `raw` as `parts` PROP files holding its objects in order, balanced by size. The first keeps
/// the dependencies; a stub linking the parts in order loads the same objects in the same order.
pub fn split_prop(raw: &[u8], parts: usize) -> Result<Vec<Vec<u8>>> {
    if parts == 1 {
        return Ok(vec![raw.to_vec()]);
    }
    let pb = PropBin::parse(raw)?;
    let count = pb.object_count();
    if count < parts {
        bail!("{count} objects cannot make {parts} parts");
    }
    let sizes: Vec<usize> = pb.objects.iter().map(|o| o.len() + 8).collect();
    let total: usize = sizes.iter().sum();
    let mut cuts = vec![0usize];
    let (mut run, mut k) = (0usize, 1usize);
    for (i, s) in sizes.iter().enumerate() {
        if k < parts
            && (run as f64) >= total as f64 * k as f64 / parts as f64
            && i > *cuts.last().unwrap()
        {
            cuts.push(i);
            k += 1;
        }
        run += s;
    }
    while cuts.len() < parts {
        let next = (cuts.last().unwrap() + 1).max(count - (parts - cuts.len()));
        cuts.push(next);
    }
    cuts.push(count);
    let mut out = Vec::with_capacity(parts);
    for (n, w) in cuts.windows(2).enumerate() {
        let part = PropBin {
            version: pb.version,
            dependencies: if n == 0 {
                pb.dependencies.clone()
            } else {
                Vec::new()
            },
            classes: pb.classes[w[0]..w[1]].to_vec(),
            objects: pb.objects[w[0]..w[1]].to_vec(),
        };
        out.push(part.to_bytes()?);
    }
    let mut merged = PropBin::parse(&out[0])?;
    for extra in &out[1..] {
        let p = PropBin::parse(extra)?;
        merged.classes.extend(p.classes);
        merged.objects.extend(p.objects);
    }
    if merged.to_bytes()? != raw {
        bail!("split parts do not add back up to the BIN");
    }
    Ok(out)
}

/// A small PROP file whose dependencies are `links`, in order, and that holds nothing else.
pub fn link_stub(links: &[String]) -> Vec<u8> {
    let mut stub = b"PROP".to_vec();
    stub.extend_from_slice(&3u32.to_le_bytes());
    stub.extend_from_slice(&(links.len() as u32).to_le_bytes());
    for link in links {
        let b = latin1(link);
        stub.extend_from_slice(&(b.len() as u16).to_le_bytes());
        stub.extend_from_slice(&b);
    }
    stub.extend_from_slice(&0u32.to_le_bytes());
    stub
}

/// A Wwise bank padded to exactly `target_size` by growing its BKHD chunk with zeros (Wwise skips
/// extra bytes inside BKHD; unknown trailing chunks are rejected).
pub fn pad_bnk_exact(raw: &[u8], target_size: usize) -> Result<Vec<u8>> {
    if raw.len() == target_size {
        return Ok(raw.to_vec());
    }
    if raw.len() > target_size {
        bail!("BNK ({} B) exceeds slot usz ({target_size} B)", raw.len());
    }
    if raw.len() < 8 || &raw[..4] != b"BKHD" {
        bail!("invalid Wwise .bnk header (expected BKHD)");
    }
    let need = target_size - raw.len();
    let bkhd_size = u32_at(raw, 4)? as usize;
    let bkhd_end = 8 + bkhd_size;
    if bkhd_end > raw.len() {
        bail!("truncated BKHD chunk ({bkhd_end} > {})", raw.len());
    }
    let mut out = Vec::with_capacity(target_size);
    out.extend_from_slice(b"BKHD");
    out.extend_from_slice(&((bkhd_size + need) as u32).to_le_bytes());
    out.extend_from_slice(&raw[8..bkhd_end]);
    out.resize(out.len() + need, 0);
    out.extend_from_slice(&raw[bkhd_end..]);
    Ok(out)
}

/// An SKN v4.x mesh brought to exactly `target_usz`: zeros after it when it fits, else its last
/// geometry submesh emptied (the others, and the marker submeshes, stay as they are).
pub fn trim_skn_to_fit(skn: &[u8], target_usz: usize) -> Result<Vec<u8>> {
    if skn.len() <= target_usz {
        let mut out = skn.to_vec();
        out.resize(target_usz, 0);
        return Ok(out);
    }
    let magic = u32_at(skn, 0)?;
    let (major, minor) = (u16_at(skn, 4)?, u16_at(skn, 6)?);
    if magic != 0x0011_2233 || major < 4 {
        bail!("unsupported SKN version {major}.{minor} ({magic:#x})");
    }
    let nsub = u32_at(skn, 8)? as usize;
    let mut subs: Vec<([u8; 64], [u32; 4])> = Vec::with_capacity(nsub);
    let mut pos = 12;
    for _ in 0..nsub {
        let name: [u8; 64] = skn
            .get(pos..pos + 64)
            .ok_or_else(|| anyhow!("truncated SKN"))?
            .try_into()
            .unwrap();
        let v = [
            u32_at(skn, pos + 64)?,
            u32_at(skn, pos + 68)?,
            u32_at(skn, pos + 72)?,
            u32_at(skn, pos + 76)?,
        ];
        subs.push((name, v));
        pos += 80;
    }
    let flags = u32_at(skn, pos)?;
    let nidx = u32_at(skn, pos + 4)? as usize;
    let nvert = u32_at(skn, pos + 8)? as usize;
    let vtx_size = u32_at(skn, pos + 12)? as usize;
    let vtx_type = u32_at(skn, pos + 16)?;
    let bbox = skn
        .get(pos + 20..pos + 60)
        .ok_or_else(|| anyhow!("truncated SKN"))?;
    let data_off = pos + 60;
    let (idx_bytes, vtx_bytes) = (nidx * 2, nvert * vtx_size);
    if data_off + idx_bytes + vtx_bytes > skn.len() {
        bail!("SKN buffer layout mismatch");
    }
    let tail = &skn[data_off + idx_bytes + vtx_bytes..];
    let last_geo = (0..nsub)
        .rev()
        .find(|&i| subs[i].1[1] > 0)
        .ok_or_else(|| anyhow!("SKN has no geometry submesh to trim"))?;
    let [sv, nv, si, ni] = subs[last_geo].1;
    if (sv + nv) as usize != nvert || (si + ni) as usize != nidx {
        bail!("last geometry submesh {last_geo} is not at buffer end");
    }
    subs[last_geo].1 = [0; 4];
    let (new_nidx, new_nvert) = (si as usize, sv as usize);

    let mut out = Vec::with_capacity(target_usz);
    out.extend_from_slice(&magic.to_le_bytes());
    out.extend_from_slice(&major.to_le_bytes());
    out.extend_from_slice(&minor.to_le_bytes());
    out.extend_from_slice(&(nsub as u32).to_le_bytes());
    for (name, v) in &subs {
        out.extend_from_slice(name);
        for x in v {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
    for x in [
        flags,
        new_nidx as u32,
        new_nvert as u32,
        vtx_size as u32,
        vtx_type,
    ] {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.extend_from_slice(bbox);
    out.extend_from_slice(&skn[data_off..data_off + new_nidx * 2]);
    out.extend_from_slice(&skn[data_off + idx_bytes..data_off + idx_bytes + new_nvert * vtx_size]);
    out.extend_from_slice(tail);
    if out.len() > target_usz {
        bail!(
            "SKN still {} B after trimming submesh {last_geo} (target {target_usz} B)",
            out.len()
        );
    }
    out.resize(target_usz, 0);
    Ok(out)
}

pub fn latin1(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}

pub fn from_latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

fn lower(s: &str) -> String {
    s.to_lowercase()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// `raw` with every string value (and dependency) equal to a key of `replacements`, case
/// ignored, replaced by its value; the sizes around each string follow.
pub fn replace_prop_string_values(
    raw: &[u8],
    replacements: &HashMap<String, String>,
) -> Result<Vec<u8>> {
    let mut pb = PropBin::parse(raw)?;
    let low: HashMap<String, String> = replacements
        .iter()
        .map(|(k, v)| (lower(k), v.clone()))
        .collect();
    for dep in pb.dependencies.iter_mut() {
        let ds = from_latin1(dep);
        if let Some(rep) = low.get(&lower(&ds)) {
            *dep = latin1(rep);
        }
    }
    let keys: Vec<Vec<u8>> = low.keys().map(|k| latin1(k)).collect();
    for i in 0..pb.objects.len() {
        let low_blob = pb.objects[i].to_ascii_lowercase();
        if keys.iter().any(|k| contains(&low_blob, k)) {
            pb.objects[i] = patch_blob_strings(&pb.objects[i], pb.classes[i], &low)?;
        }
    }
    let out = pb.to_bytes()?;
    PropBin::parse(&out)?;
    Ok(out)
}

fn patch_blob_strings(
    blob: &[u8],
    cls_hash: u32,
    low: &HashMap<String, String>,
) -> Result<Vec<u8>> {
    let mut out = blob[..6].to_vec();
    let prop_count = u16_at(blob, 4)?;
    let mut pos = 6;
    for _ in 0..prop_count {
        let nh = u32_at(blob, pos)?;
        let tid = *blob
            .get(pos + 4)
            .ok_or_else(|| anyhow!("truncated property"))?;
        out.extend_from_slice(&blob[pos..pos + 5]);
        pos += 5;
        let eff = if tid == 17 && cls_hash == 0xFF9D_3409 && nh == 0x8D39_BDE6 {
            18
        } else {
            tid
        };
        let (val, end) = patch_value(blob, pos, eff, low)?;
        out.extend_from_slice(&val);
        pos = end;
    }
    if pos != blob.len() {
        bail!("string walker ended at {pos}, expected {}", blob.len());
    }
    Ok(out)
}

fn fixed_size(tid: u8) -> Option<usize> {
    Some(match tid {
        0 => 0,
        1..=3 => 1,
        4 | 5 => 2,
        6 | 7 | 10 | 15 | 17 | 0x84 => 4,
        8 | 9 | 11 | 18 => 8,
        12 => 12,
        13 => 16,
        14 => 64,
        0x87 => 1,
        _ => return None,
    })
}

fn slice(blob: &[u8], a: usize, b: usize) -> Result<&[u8]> {
    blob.get(a..b)
        .ok_or_else(|| anyhow!("value runs past the object at {a}"))
}

fn patch_value(
    blob: &[u8],
    pos: usize,
    tid: u8,
    low: &HashMap<String, String>,
) -> Result<(Vec<u8>, usize)> {
    if let Some(n) = fixed_size(tid) {
        return Ok((slice(blob, pos, pos + n)?.to_vec(), pos + n));
    }
    match tid {
        0x10 => {
            let ln = u16_at(blob, pos)? as usize;
            let s = from_latin1(slice(blob, pos + 2, pos + 2 + ln)?);
            if let Some(rep) = low.get(&lower(&s)) {
                let rb = latin1(rep);
                let mut v = (rb.len() as u16).to_le_bytes().to_vec();
                v.extend_from_slice(&rb);
                return Ok((v, pos + 2 + ln));
            }
            Ok((slice(blob, pos, pos + 2 + ln)?.to_vec(), pos + 2 + ln))
        }
        0x80 | 0x81 => {
            let elem = *blob.get(pos).ok_or_else(|| anyhow!("truncated list"))?;
            let sz = u32_at(blob, pos + 1)? as usize;
            let cnt = u32_at(blob, pos + 5)?;
            let end = pos + 5 + sz;
            let mut cur = pos + 9;
            let mut body = cnt.to_le_bytes().to_vec();
            for _ in 0..cnt {
                let (eb, next) = patch_value(blob, cur, elem, low)?;
                body.extend_from_slice(&eb);
                cur = next;
            }
            if cur != end {
                bail!("list walk mismatch {cur} != {end}");
            }
            let mut v = vec![elem];
            v.extend_from_slice(&(body.len() as u32).to_le_bytes());
            v.extend_from_slice(&body);
            Ok((v, end))
        }
        0x82 | 0x83 => {
            let cls = u32_at(blob, pos)?;
            if tid == 0x82 && cls == 0 {
                return Ok((slice(blob, pos, pos + 4)?.to_vec(), pos + 4));
            }
            let sz = u32_at(blob, pos + 4)? as usize;
            let fcnt = u16_at(blob, pos + 8)?;
            let end = pos + 8 + sz;
            let mut cur = pos + 10;
            let mut body = fcnt.to_le_bytes().to_vec();
            for _ in 0..fcnt {
                let head = slice(blob, cur, cur + 5)?;
                let ft = head[4];
                body.extend_from_slice(head);
                let (vb, next) = patch_value(blob, cur + 5, ft, low)?;
                body.extend_from_slice(&vb);
                cur = next;
            }
            if cur != end {
                bail!("struct walk mismatch {cur} != {end}");
            }
            let mut v = cls.to_le_bytes().to_vec();
            v.extend_from_slice(&(body.len() as u32).to_le_bytes());
            v.extend_from_slice(&body);
            Ok((v, end))
        }
        0x85 => {
            let head = slice(blob, pos, pos + 2)?;
            let (elem, present) = (head[0], head[1]);
            if present == 0 {
                return Ok((head.to_vec(), pos + 2));
            }
            let (vb, end) = patch_value(blob, pos + 2, elem, low)?;
            let mut v = vec![elem, present];
            v.extend_from_slice(&vb);
            Ok((v, end))
        }
        0x86 => {
            let head = slice(blob, pos, pos + 2)?;
            let (kt, vt) = (head[0], head[1]);
            let sz = u32_at(blob, pos + 2)? as usize;
            let cnt = u32_at(blob, pos + 6)?;
            let end = pos + 6 + sz;
            let mut cur = pos + 10;
            let mut body = cnt.to_le_bytes().to_vec();
            for _ in 0..cnt {
                let (kb, next) = patch_value(blob, cur, kt, low)?;
                let (vb, next) = patch_value(blob, next, vt, low)?;
                body.extend_from_slice(&kb);
                body.extend_from_slice(&vb);
                cur = next;
            }
            if cur != end {
                bail!("map walk mismatch {cur} != {end}");
            }
            let mut v = vec![kt, vt];
            v.extend_from_slice(&(body.len() as u32).to_le_bytes());
            v.extend_from_slice(&body);
            Ok((v, end))
        }
        _ => bail!("unsupported PROP type {tid:#x} at {pos}"),
    }
}

/// Wwise's 32-bit FNV-1 hash of a lowercase bank stem.
pub fn wwise_hash(name: &str) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for b in name.to_ascii_lowercase().bytes() {
        h = h.wrapping_mul(16_777_619) ^ b as u32;
    }
    h
}

/// Point the bank's Play actions that name `old_id` at `new_id`; how many changed. A game bank's
/// Play action body ends [fade curve u8][bank id u32][u32 0]. `start` is where the sections after
/// BKHD begin.
pub fn retarget_play_actions(
    bnk: &mut [u8],
    start: usize,
    old_id: u32,
    new_id: u32,
) -> Result<usize> {
    let old = old_id.to_le_bytes();
    let mut renamed = 0;
    let mut q = start;
    while q + 8 <= bnk.len() {
        let size = u32_at(bnk, q + 4)? as usize;
        if &bnk[q..q + 4] == b"HIRC" {
            let end = q + 8 + size;
            let mut p = q + 12;
            for _ in 0..u32_at(bnk, q + 8)? {
                let obj_type = *bnk.get(p).ok_or_else(|| anyhow!("truncated HIRC"))?;
                let body_size = u32_at(bnk, p + 1)? as usize;
                let body = p + 5;
                if obj_type == 3
                    && body_size >= 14
                    && bnk.get(body + 4..body + 6) == Some(&[3, 4][..])
                    && bnk.get(body + body_size - 8..body + body_size - 4) == Some(&old[..])
                {
                    bnk[body + body_size - 8..body + body_size - 4]
                        .copy_from_slice(&new_id.to_le_bytes());
                    renamed += 1;
                }
                p = body + body_size;
            }
            if p != end {
                bail!("HIRC objects end at {p}, chunk at {end}");
            }
        }
        q += 8 + size;
    }
    if q != bnk.len() {
        bail!("bank sections end at {q}, file at {}", bnk.len());
    }
    Ok(renamed)
}
