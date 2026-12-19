//! WAD v3 archives (Rose's injection/wadalign/wad.py).
//!
//! An archive is a 272-byte header, then its table of contents: 32 bytes per entry (path hash
//! u64, data offset u32, compressed size u32, uncompressed size u32, type and flags, then the
//! XXH3_64 checksum of the stored bytes).

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

use super::xxh3_align::tail_plan;

pub const HEADER_SIZE: usize = 272;
pub const ENTRY_SIZE: usize = 32;
pub const SKIP_MAGIC: u32 = 0x184D_2A50;
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

/// One table of contents entry: where a file's stored bytes are, and their checksum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Slot {
    pub idx: u32,
    pub off: u32,
    pub csz: u32,
    pub usz: u32,
    pub ck: u64,
    pub kind: u8,
    pub dup: u8,
}

pub type Toc = HashMap<u64, Slot>;

pub fn xx3(b: &[u8]) -> u64 {
    xxhash_rust::xxh3::xxh3_64(b)
}

/// The archive's key for a game path: XXH64 of the lowercased path.
pub fn path_hash(path: &str) -> u64 {
    xxhash_rust::xxh64::xxh64(path.to_lowercase().as_bytes(), 0)
}

/// Every zstd frame of `buf`, decompressed and joined (skippable frames are skipped).
pub fn decompress(buf: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    zstd::stream::read::Decoder::new(buf)?
        .read_to_end(&mut out)
        .context("decompressing a zstd chunk")?;
    Ok(out)
}

/// `data` as one zstd frame with its content size and no checksum.
pub fn make_frame(data: &[u8], level: i32) -> Result<Vec<u8>> {
    let mut c = zstd::bulk::Compressor::new(level)?;
    c.include_checksum(false)?;
    c.include_contentsize(true)?;
    Ok(c.compress(data)?)
}

/// Where the zstd frame `chunk` starts with ends, or None when it does not start with a whole
/// one. Nothing is decompressed: the frame's header says how long it is, then each block's does.
pub fn zstd_frame_end(chunk: &[u8]) -> Option<usize> {
    let n = chunk.len();
    if n < 6 || chunk[..4] != ZSTD_MAGIC {
        return None;
    }
    let descriptor = chunk[4];
    if descriptor & 0x08 != 0 {
        return None;
    }
    let single_segment = descriptor & 0x20 != 0;
    let mut at = 5 + usize::from(!single_segment) + [0, 1, 2, 4][(descriptor & 3) as usize];
    at += if single_segment {
        [1, 2, 4, 8]
    } else {
        [0, 2, 4, 8]
    }[(descriptor >> 6) as usize];
    loop {
        if at + 3 > n {
            return None;
        }
        let header =
            chunk[at] as usize | (chunk[at + 1] as usize) << 8 | (chunk[at + 2] as usize) << 16;
        let kind = header >> 1 & 3;
        if kind == 3 {
            return None;
        }
        at += 3 + if kind == 1 { 1 } else { header >> 3 };
        if header & 1 != 0 {
            break;
        }
    }
    if descriptor & 0x04 != 0 {
        at += 4;
    }
    (at <= n).then_some(at)
}

/// Whether a stored zstd chunk is one a patch wrote: a zstd frame followed by the skippable
/// frame that carries the alignment (the game's own chunks are one frame and nothing after).
pub fn holds_patch(chunk: &[u8]) -> bool {
    match zstd_frame_end(chunk) {
        Some(end) if chunk.len() - end >= 8 => {
            let magic = u32::from_le_bytes(chunk[end..end + 4].try_into().unwrap());
            (0x184D_2A50..=0x184D_2A5F).contains(&magic)
        }
        _ => false,
    }
}

/// Reproducible filler: a SHA-256 counter stream, so builds are bit-stable.
pub fn det_filler(key: &str, n: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(n + 32);
    let mut i = 0u64;
    while out.len() < n {
        out.extend_from_slice(&Sha256::digest(format!("{key}|{i}").as_bytes()));
        i += 1;
    }
    out.truncate(n);
    out
}

/// Longest prefix (frame + skippable header) the solver can still place its window after.
pub fn prefix_budget(csz: usize) -> usize {
    if csz <= 240 {
        return 0;
    }
    let nb_blocks = (csz - 1) / 1024;
    let last_start = nb_blocks * 1024;
    let mut tail = 0;
    if tail_plan(csz, last_start, 1).is_some() {
        let (mut lo, mut hi) = (1, csz);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if tail_plan(csz, last_start, mid).is_some() {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        tail = lo;
    }
    let mut block = 0;
    if nb_blocks >= 1 {
        let base = (nb_blocks - 1) * 1024;
        let mut s0 = (csz as i64 - base as i64 - 80).div_euclid(64) - 1;
        s0 = s0.min(14);
        s0 -= s0.rem_euclid(2);
        if s0 >= 0 {
            block = base + s0 as usize * 64;
        }
    }
    let last32 = if (csz - 1) % 64 >= 31 { csz - 32 } else { 0 };
    tail.max(block).max(last32)
}

fn parse_toc(toc: &[u8], count: usize) -> Toc {
    let mut entries = Toc::with_capacity(count);
    for i in 0..count {
        let e = &toc[i * ENTRY_SIZE..(i + 1) * ENTRY_SIZE];
        let u32_at = |o: usize| u32::from_le_bytes(e[o..o + 4].try_into().unwrap());
        let ph = u64::from_le_bytes(e[0..8].try_into().unwrap());
        entries.insert(
            ph,
            Slot {
                idx: i as u32,
                off: u32_at(8),
                csz: u32_at(12),
                usz: u32_at(16),
                kind: e[20] & 0xF,
                dup: e[21],
                ck: u64::from_le_bytes(e[24..32].try_into().unwrap()),
            },
        );
    }
    entries
}

fn entry_count(head: &[u8]) -> usize {
    u32::from_le_bytes(head[268..272].try_into().unwrap()) as usize
}

/// The table of contents of an archive held in memory.
pub fn toc_of_bytes(data: &[u8]) -> Result<Toc> {
    if data.len() < HEADER_SIZE || &data[..2] != b"RW" {
        bail!("not a RW archive");
    }
    let n = entry_count(data);
    let end = HEADER_SIZE + n * ENTRY_SIZE;
    if data.len() < end {
        bail!("truncated table of contents");
    }
    Ok(parse_toc(&data[HEADER_SIZE..end], n))
}

/// The archive's header and raw table of contents, as stored.
pub fn read_head_and_toc(path: &Path) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut f = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut head = vec![0u8; HEADER_SIZE];
    f.read_exact(&mut head)?;
    if &head[..2] != b"RW" {
        bail!("{}: not a RW archive", path.display());
    }
    let mut toc = vec![0u8; entry_count(&head) * ENTRY_SIZE];
    f.read_exact(&mut toc)
        .with_context(|| format!("{}: truncated table of contents", path.display()))?;
    Ok((head, toc))
}

pub fn toc_of_file(path: &Path) -> Result<Toc> {
    let (head, toc) = read_head_and_toc(path)?;
    Ok(parse_toc(&toc, entry_count(&head)))
}

/// The stored bytes of `slot` in the archive at `path`.
pub fn read_slot(path: &Path, slot: &Slot) -> Result<Vec<u8>> {
    let mut f = File::open(path)?;
    f.seek(SeekFrom::Start(slot.off as u64))?;
    let mut out = vec![0u8; slot.csz as usize];
    f.read_exact(&mut out)?;
    Ok(out)
}

/// The bytes of `slot` of the archive held in memory (decompressed when zstd).
pub fn read_entry(raw: &[u8], slot: &Slot) -> Result<Vec<u8>> {
    let (a, b) = (slot.off as usize, slot.off as usize + slot.csz as usize);
    if b > raw.len() {
        bail!("an entry runs past the archive's end");
    }
    let chunk = &raw[a..b];
    Ok(if matches!(slot.kind, 3 | 4) {
        decompress(chunk)?
    } else {
        chunk.to_vec()
    })
}
