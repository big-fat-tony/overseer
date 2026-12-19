//! Closed-form suffix solver for XXH3_64 (unseeded, length > 240), from Rose's
//! injection/wadalign/xxh3_align.py (WadAlign).
//!
//! Given a prefix, a total length and a target XXH3_64, it rewrites 32 bytes after the prefix so
//! the whole buffer hashes to the target:
//!
//! - `tail`: the four lane words at the start of the last partial block are solved directly
//!   (only additive stripe updates follow them);
//! - `block`: the same four words sit in the last full block and the solution is pushed back
//!   through that block's scramble by inverting it;
//! - `last32`: the final 32 bytes (lanes 4..7 of the overlapping end stripe) are solved.

use anyhow::{bail, Result};

const M32: u64 = 0xFFFF_FFFF;
const PRIME32_1: u64 = 0x9E37_79B1;
const PRIME32_2: u64 = 0x85EB_CA77;
const PRIME32_3: u64 = 0xC2B2_AE3D;
const PRIME64_1: u64 = 0x9E37_79B1_85EB_CA87;
const PRIME64_2: u64 = 0xC2B2_AE3D_27D4_EB4F;
const PRIME64_3: u64 = 0x1656_67B1_9E37_79F9;
const PRIME64_4: u64 = 0x85EB_CA77_C2B2_AE63;
const PRIME64_5: u64 = 0x27D4_EB2F_1656_67C5;
const AVALANCHE_PRIME: u64 = 0x1656_6791_9E37_79F9;

const SECRET: [u8; 192] = [
    0xB8, 0xFE, 0x6C, 0x39, 0x23, 0xA4, 0x4B, 0xBE, 0x7C, 0x01, 0x81, 0x2C, 0xF7, 0x21, 0xAD, 0x1C,
    0xDE, 0xD4, 0x6D, 0xE9, 0x83, 0x90, 0x97, 0xDB, 0x72, 0x40, 0xA4, 0xA4, 0xB7, 0xB3, 0x67, 0x1F,
    0xCB, 0x79, 0xE6, 0x4E, 0xCC, 0xC0, 0xE5, 0x78, 0x82, 0x5A, 0xD0, 0x7D, 0xCC, 0xFF, 0x72, 0x21,
    0xB8, 0x08, 0x46, 0x74, 0xF7, 0x43, 0x24, 0x8E, 0xE0, 0x35, 0x90, 0xE6, 0x81, 0x3A, 0x26, 0x4C,
    0x3C, 0x28, 0x52, 0xBB, 0x91, 0xC3, 0x00, 0xCB, 0x88, 0xD0, 0x65, 0x8B, 0x1B, 0x53, 0x2E, 0xA3,
    0x71, 0x64, 0x48, 0x97, 0xA2, 0x0D, 0xF9, 0x4E, 0x38, 0x19, 0xEF, 0x46, 0xA9, 0xDE, 0xAC, 0xD8,
    0xA8, 0xFA, 0x76, 0x3F, 0xE3, 0x9C, 0x34, 0x3F, 0xF9, 0xDC, 0xBB, 0xC7, 0xC7, 0x0B, 0x4F, 0x1D,
    0x8A, 0x51, 0xE0, 0x4B, 0xCD, 0xB4, 0x59, 0x31, 0xC8, 0x9F, 0x7E, 0xC9, 0xD9, 0x78, 0x73, 0x64,
    0xEA, 0xC5, 0xAC, 0x83, 0x34, 0xD3, 0xEB, 0xC3, 0xC5, 0x81, 0xA0, 0xFF, 0xFA, 0x13, 0x63, 0xEB,
    0x17, 0x0D, 0xDD, 0x51, 0xB7, 0xF0, 0xDA, 0x49, 0xD3, 0x16, 0x55, 0x26, 0x29, 0xD4, 0x68, 0x9E,
    0x2B, 0x16, 0xBE, 0x58, 0x7D, 0x47, 0xA1, 0xFC, 0x8F, 0xF8, 0xB8, 0xD1, 0x7A, 0xD0, 0x31, 0xCE,
    0x45, 0xCB, 0x3A, 0x8F, 0x95, 0x16, 0x04, 0x28, 0xAF, 0xD7, 0xFB, 0xCA, 0xBB, 0x4B, 0x40, 0x7E,
];

fn u64_at(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(b[off..off + 8].try_into().unwrap())
}

fn sec(off: usize) -> u64 {
    u64_at(&SECRET, off)
}

fn inv64(a: u64) -> u64 {
    // Newton's iteration for the inverse of an odd number modulo 2^64
    let mut x = a;
    for _ in 0..6 {
        x = x.wrapping_mul(2u64.wrapping_sub(a.wrapping_mul(x)));
    }
    x
}

type Acc = [u64; 8];

fn acc_init() -> Acc {
    [
        PRIME32_3, PRIME64_1, PRIME64_2, PRIME64_3, PRIME64_4, PRIME32_2, PRIME64_5, PRIME32_1,
    ]
}

/// One 64-byte stripe at `data[at..]` with the secret from `sec_off`, from lane `start_lane` on.
fn acc_512(acc: &mut Acc, data: &[u8], at: usize, sec_off: usize, start_lane: usize) {
    for i in start_lane..8 {
        let dv = u64_at(data, at + i * 8);
        let dk = dv ^ sec(sec_off + i * 8);
        acc[i ^ 1] = acc[i ^ 1].wrapping_add(dv);
        acc[i] = acc[i].wrapping_add((dk & M32).wrapping_mul(dk >> 32));
    }
}

fn scramble(acc: &mut Acc) {
    for (i, a) in acc.iter_mut().enumerate() {
        *a = scramble_lane(*a, sec(128 + i * 8));
    }
}

fn scramble_lane(mut x: u64, sk: u64) -> u64 {
    x ^= x >> 47;
    x ^= sk;
    x.wrapping_mul(PRIME32_1)
}

fn inv_scramble_lane(x: u64, sk: u64) -> u64 {
    let x = x.wrapping_mul(inv64(PRIME32_1)) ^ sk;
    x ^ (x >> 47)
}

fn inv_avalanche(out: u64) -> u64 {
    let h2 = out ^ (out >> 32);
    let h1 = h2.wrapping_mul(inv64(AVALANCHE_PRIME));
    h1 ^ (h1 >> 37)
}

fn mul128_fold64(a: u64, b: u64) -> u64 {
    let p = a as u128 * b as u128;
    (p as u64) ^ ((p >> 64) as u64)
}

/// Run the full blocks [first, last) through `acc`: their 16 stripes, then the scramble.
fn accumulate_blocks(acc: &mut Acc, buf: &[u8], first: usize, last: usize) {
    for b in first..last {
        for s in 0..16 {
            acc_512(acc, buf, b * 1024 + s * 64, s * 8, 0);
        }
        scramble(acc);
    }
}

/// Value the (acc[0], acc[1]) merge term must produce, given the others.
fn target_mix(target_hash: u64, total_len: usize, acc: &Acc) -> u64 {
    let target_res = inv_avalanche(target_hash);
    let mut other = (total_len as u64).wrapping_mul(PRIME64_1);
    for i in 1..4 {
        let (s0, s1) = (sec(11 + i * 16), sec(11 + i * 16 + 8));
        other = other.wrapping_add(mul128_fold64(acc[2 * i] ^ s0, acc[2 * i + 1] ^ s1));
    }
    target_res.wrapping_sub(other)
}

/// Write the four lane words that add `delta0` to acc[0] and `delta1` to acc[1]: each word
/// zeroes one 32-bit half once XORed with its lane key, so the product term vanishes.
fn write_window(
    buf: &mut [u8],
    off_a: usize,
    off_b: usize,
    delta0: u64,
    delta1: u64,
    sa: usize,
    sb: usize,
) {
    let (k0_a, k1_a) = (sec(8 * sa), sec(8 * sa + 8));
    let (k0_b, k1_b) = (sec(8 * sb), sec(8 * sb + 8));
    let t0 = delta0
        .wrapping_sub(k1_a & M32)
        .wrapping_sub((k1_b >> 32) << 32);
    let d1_a = ((t0 >> 32) << 32) | (k1_a & M32);
    let d1_b = (k1_b & 0xFFFF_FFFF_0000_0000) | (t0 & M32);
    let t1 = delta1
        .wrapping_sub(k0_a & M32)
        .wrapping_sub((k0_b >> 32) << 32);
    let d0_a = ((t1 >> 32) << 32) | (k0_a & M32);
    let d0_b = (k0_b & 0xFFFF_FFFF_0000_0000) | (t1 & M32);
    buf[off_a..off_a + 8].copy_from_slice(&d0_a.to_le_bytes());
    buf[off_a + 8..off_a + 16].copy_from_slice(&d1_a.to_le_bytes());
    buf[off_b..off_b + 8].copy_from_slice(&d0_b.to_le_bytes());
    buf[off_b + 8..off_b + 16].copy_from_slice(&d1_b.to_le_bytes());
}

/// Two consecutive stripes in the last partial block, after the prefix.
pub fn tail_plan(total_len: usize, last_start: usize, prefix_len: usize) -> Option<(usize, usize)> {
    let nb_stripes = ((total_len - 1) - last_start) / 64;
    let s0 = (prefix_len as i64 - last_start as i64 + 63)
        .div_euclid(64)
        .max(0) as usize;
    let s1 = s0 + 1;
    if s1 >= nb_stripes || last_start + s1 * 64 + 16 > total_len - 64 {
        return None;
    }
    Some((s0, s1))
}

fn tail_stripes(
    acc: &mut Acc,
    buf: &[u8],
    total_len: usize,
    last_start: usize,
    skip: Option<(usize, usize)>,
) {
    let nb_stripes = ((total_len - 1) - last_start) / 64;
    for s in 0..nb_stripes {
        let start_lane = match skip {
            Some((a, b)) if s == a || s == b => 2,
            _ => 0,
        };
        acc_512(acc, buf, last_start + s * 64, s * 8, start_lane);
    }
    acc_512(acc, buf, total_len - 64, 121, 0);
}

fn solve_tail(
    buf: &mut [u8],
    total_len: usize,
    target: u64,
    nb_blocks: usize,
    last_start: usize,
    plan: (usize, usize),
) {
    let mut acc = acc_init();
    accumulate_blocks(&mut acc, buf, 0, nb_blocks);
    tail_stripes(&mut acc, buf, total_len, last_start, Some(plan));
    let mix0 = target_mix(target, total_len, &acc);
    let d0 = (mix0 ^ sec(11)).wrapping_sub(acc[0]);
    let d1 = (1 ^ sec(19)).wrapping_sub(acc[1]);
    let (s0, s1) = plan;
    write_window(
        buf,
        last_start + s0 * 64,
        last_start + s1 * 64,
        d0,
        d1,
        s0,
        s1,
    );
}

fn block_s0(base: usize, prefix_len: usize) -> usize {
    let mut s0 = 0;
    while base + s0 * 64 < prefix_len {
        s0 += 2;
    }
    s0
}

fn block_ok(total_len: usize, nb_blocks: usize, prefix_len: usize) -> bool {
    if nb_blocks < 1 {
        return false;
    }
    let base = (nb_blocks - 1) * 1024;
    let s0 = block_s0(base, prefix_len);
    s0 + 1 < 16 && base + (s0 + 1) * 64 + 16 <= total_len - 64
}

fn solve_block(
    buf: &mut [u8],
    total_len: usize,
    target: u64,
    nb_blocks: usize,
    last_start: usize,
    prefix_len: usize,
) -> Result<()> {
    let base = (nb_blocks - 1) * 1024;
    let s0 = block_s0(base, prefix_len);
    if s0 + 1 >= 16 {
        bail!("prefix reaches too far into the last full block to solve");
    }
    let s1 = s0 + 1;
    let mut acc = acc_init();
    accumulate_blocks(&mut acc, buf, 0, nb_blocks - 1);
    for s in 0..16 {
        let start_lane = if s == s0 || s == s1 { 2 } else { 0 };
        acc_512(&mut acc, buf, base + s * 64, s * 8, start_lane);
    }
    let pre = acc;
    scramble(&mut acc);
    tail_stripes(&mut acc, buf, total_len, last_start, None);

    let mix0 = target_mix(target, total_len, &acc);
    let want0 = mix0 ^ sec(11);
    let want1 = 1 ^ sec(19);
    let (sk0, sk1) = (sec(128), sec(136));
    let d0 = want0.wrapping_sub(acc[0]);
    let d1 = want1.wrapping_sub(acc[1]);
    let pre0 = inv_scramble_lane(scramble_lane(pre[0], sk0).wrapping_add(d0), sk0);
    let pre1 = inv_scramble_lane(scramble_lane(pre[1], sk1).wrapping_add(d1), sk1);
    write_window(
        buf,
        base + s0 * 64,
        base + s1 * 64,
        pre0.wrapping_sub(pre[0]),
        pre1.wrapping_sub(pre[1]),
        s0,
        s1,
    );
    Ok(())
}

fn last32_ok(total_len: usize, prefix_len: usize) -> bool {
    (total_len - 1) % 64 >= 31 && prefix_len <= total_len - 32
}

fn solve_last32(
    buf: &mut [u8],
    total_len: usize,
    target: u64,
    nb_blocks: usize,
    last_start: usize,
) {
    let mut acc = acc_init();
    accumulate_blocks(&mut acc, buf, 0, nb_blocks);
    let nb_stripes = ((total_len - 1) - last_start) / 64;
    for s in 0..nb_stripes {
        acc_512(&mut acc, buf, last_start + s * 64, s * 8, 0);
    }
    let off = total_len - 64;
    for i in 0..4 {
        let dv = u64_at(buf, off + i * 8);
        let dk = dv ^ sec(121 + i * 8);
        acc[i ^ 1] = acc[i ^ 1].wrapping_add(dv);
        acc[i] = acc[i].wrapping_add((dk & M32).wrapping_mul(dk >> 32));
    }
    let k: Vec<u64> = (0..8).map(|i| sec(11 + i * 8)).collect();
    let head_mix = mul128_fold64(acc[0] ^ k[0], acc[1] ^ k[1])
        .wrapping_add(mul128_fold64(acc[2] ^ k[2], acc[3] ^ k[3]));
    let want_sum = inv_avalanche(target).wrapping_sub((total_len as u64).wrapping_mul(PRIME64_1));
    let want_45_67 = want_sum.wrapping_sub(head_mix);

    let (sk4, sk5, sk6, sk7) = (sec(121 + 32), sec(121 + 40), sec(121 + 48), sec(121 + 56));
    let dv4 = (1 ^ k[5]).wrapping_sub(acc[5]);
    let dv6 = ((1u64 << 32) ^ k[7]).wrapping_sub(acc[7]);
    let d4 = dv4 ^ sk4;
    let d6 = dv6 ^ sk6;
    let (sk5_lo, sk7_lo) = (sk5 & M32, sk7 & M32);
    let acc4_base = acc[4]
        .wrapping_add(sk5_lo)
        .wrapping_add((d4 & M32).wrapping_mul(d4 >> 32));
    let acc6_base = acc[6]
        .wrapping_add(sk7_lo)
        .wrapping_add((d6 & M32).wrapping_mul(d6 >> 32));

    let x6_lo = (acc6_base ^ k[6]) & M32;
    let m45_lo = (acc4_base ^ k[4]) & M32;
    let want_m67_lo = want_45_67.wrapping_sub(m45_lo) & M32;
    let dv7_hi = (want_m67_lo ^ (k[6] >> 32)).wrapping_sub(acc6_base >> 32) & M32;
    let mix67 = (x6_lo << 32) | want_m67_lo;
    let want_m45 = want_45_67.wrapping_sub(mix67);
    let want_acc4_hi = (want_m45 ^ k[4]) >> 32;
    let dv5_hi = want_acc4_hi.wrapping_sub(acc4_base >> 32) & M32;
    let dv5 = (dv5_hi << 32) | sk5_lo;
    let dv7 = (dv7_hi << 32) | sk7_lo;
    for (i, v) in [dv4, dv5, dv6, dv7].iter().enumerate() {
        let at = off + 32 + i * 8;
        buf[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Construction {
    Tail,
    Block,
    Last32,
}

impl Construction {
    pub fn name(self) -> &'static str {
        match self {
            Construction::Tail => "tail",
            Construction::Block => "block",
            Construction::Last32 => "last32",
        }
    }
}

pub fn choose_construction(prefix_len: usize, total_len: usize) -> Option<Construction> {
    if total_len <= 240 {
        return None;
    }
    let nb_blocks = (total_len - 1) / 1024;
    let last_start = nb_blocks * 1024;
    if tail_plan(total_len, last_start, prefix_len).is_some() {
        Some(Construction::Tail)
    } else if block_ok(total_len, nb_blocks, prefix_len) {
        Some(Construction::Block)
    } else if last32_ok(total_len, prefix_len) {
        Some(Construction::Last32)
    } else {
        None
    }
}

/// A `total_len`-byte buffer starting with `prefix`, then `filler` with 32 of its bytes solved,
/// whose XXH3_64 is `target`.
pub fn solve_suffix(
    prefix: &[u8],
    total_len: usize,
    target: u64,
    filler: &[u8],
) -> Result<Vec<u8>> {
    if total_len <= 240 {
        bail!("total_len must be > 240 bytes");
    }
    if prefix.len() + filler.len() != total_len {
        bail!("prefix and filler must make total_len");
    }
    let nb_blocks = (total_len - 1) / 1024;
    let last_start = nb_blocks * 1024;
    let mut buf = Vec::with_capacity(total_len);
    buf.extend_from_slice(prefix);
    buf.extend_from_slice(filler);
    match choose_construction(prefix.len(), total_len) {
        Some(Construction::Tail) => {
            let plan = tail_plan(total_len, last_start, prefix.len()).unwrap();
            solve_tail(&mut buf, total_len, target, nb_blocks, last_start, plan);
        }
        Some(Construction::Block) => solve_block(
            &mut buf,
            total_len,
            target,
            nb_blocks,
            last_start,
            prefix.len(),
        )?,
        Some(Construction::Last32) => {
            solve_last32(&mut buf, total_len, target, nb_blocks, last_start)
        }
        None => bail!(
            "no closed-form window fits a {total_len}-byte chunk with a {}-byte prefix",
            prefix.len()
        ),
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(n: usize, seed: u64) -> Vec<u8> {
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

    #[test]
    fn every_construction_hits_the_target() {
        let mut seen = std::collections::HashSet::new();
        for (i, total) in [
            241usize, 300, 1023, 1024, 1025, 1100, 2047, 2048, 4000, 70_001,
        ]
        .into_iter()
        .enumerate()
        {
            for prefix_len in [
                0,
                1,
                100,
                total / 2,
                total.saturating_sub(200),
                total - 40,
                total - 32,
            ] {
                let Some(mode) = choose_construction(prefix_len, total) else {
                    continue;
                };
                seen.insert(mode);
                let target = xxhash_rust::xxh3::xxh3_64(&bytes(64, i as u64 + 99));
                let prefix = bytes(prefix_len, i as u64);
                let out =
                    solve_suffix(&prefix, total, target, &bytes(total - prefix_len, 7)).unwrap();
                assert_eq!(out.len(), total);
                assert_eq!(&out[..prefix_len], &prefix[..]);
                assert_eq!(
                    xxhash_rust::xxh3::xxh3_64(&out),
                    target,
                    "{mode:?} {total} {prefix_len}"
                );
            }
        }
        assert_eq!(seen.len(), 3, "{seen:?}");
    }
}
