//! A payload as a slot's exact stored bytes (Rose's build.py, ChunkMaker): a zstd frame, then a
//! skippable frame whose filler is solved so the chunk keeps the slot's size and XXH3_64. The
//! table of contents then stays the game's, byte for byte.

use anyhow::{anyhow, bail, Result};

use super::payload::{pad_bnk_exact, retarget_play_actions, wwise_hash};
use super::wad::{decompress, det_filler, make_frame, prefix_budget, xx3, Slot, SKIP_MAGIC};
use super::xxh3_align::{choose_construction, solve_suffix};

/// `payload` as exactly the slot's stored bytes. Compression levels from `min_level` to 22 are
/// tried until the frame leaves the solver room; the filler is a SHA-256 stream of `key`, so
/// a build gives the same bytes every time. Fails when the payload does not fit the slot.
pub fn aligned(payload: &[u8], slot: &Slot, key: &str, min_level: i32) -> Result<(Vec<u8>, i32)> {
    let csz = slot.csz as usize;
    let budget = prefix_budget(csz);
    let mut found = None;
    let mut last_len = 0;
    for lv in min_level..=22 {
        let cand = make_frame(payload, lv)?;
        last_len = cand.len();
        if cand.len() + 8 <= budget {
            found = Some((cand, lv));
            break;
        }
    }
    let Some((frame, lv)) = found else {
        bail!(
            "{key}: compressed payload ({} B at lv22) exceeds slot budget {budget} B (csz {csz})",
            last_len + 8
        );
    };
    let mut prefix = frame;
    let skip_len = (csz - prefix.len() - 8) as u32;
    prefix.extend_from_slice(&SKIP_MAGIC.to_le_bytes());
    prefix.extend_from_slice(&skip_len.to_le_bytes());
    if choose_construction(prefix.len(), csz).is_none() {
        bail!("{key}: no closed-form window for csz {csz}");
    }
    let filler = det_filler(key, csz - prefix.len());
    let out = solve_suffix(&prefix, csz, slot.ck, &filler)?;
    if xx3(&out) != slot.ck {
        bail!("{key}: aligned digest mismatch");
    }
    if decompress(&out)? != payload {
        bail!("{key}: aligned chunk decompression mismatch");
    }
    Ok((out, lv))
}

/// A Wwise bank in the zstd `.bnk` slot named `target_path`. Under another name than its own,
/// the bank is renamed as Wwise would have built it there: its ID, in BKHD and in each of its
/// Play actions, becomes the hash of the new file stem. BKHD padding brings it to the slot's size.
pub fn aligned_bnk(
    raw: &[u8],
    slot: &Slot,
    target_path: &str,
    key: &str,
) -> Result<(Vec<u8>, i32)> {
    if slot.kind != 3 {
        bail!("{key}: expected a zstd (type 3) slot");
    }
    let mut bnk = raw.to_vec();
    if bnk.len() < 16 || &bnk[..4] != b"BKHD" {
        bail!("{key}: invalid Wwise .bnk header");
    }
    let bkhd_end = 8 + u32::from_le_bytes(bnk[4..8].try_into().unwrap()) as usize;
    if bkhd_end > bnk.len() {
        bail!("{key}: truncated BKHD chunk ({bkhd_end} > {})", bnk.len());
    }
    let stem = target_path
        .rsplit('/')
        .next()
        .and_then(|n| n.rsplit_once('.').map(|(s, _)| s))
        .ok_or_else(|| anyhow!("{key}: no file name in {target_path}"))?;
    let new_id = wwise_hash(stem);
    let old_id = u32::from_le_bytes(bnk[12..16].try_into().unwrap());
    if new_id != old_id {
        bnk[12..16].copy_from_slice(&new_id.to_le_bytes());
        retarget_play_actions(&mut bnk, bkhd_end, old_id, new_id)?;
    }
    let padded = pad_bnk_exact(&bnk, slot.usz as usize)?;
    aligned(&padded, slot, key, 3)
}
