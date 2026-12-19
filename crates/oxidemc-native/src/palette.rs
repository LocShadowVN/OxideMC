//! Cache-Friendly Non-Spanning Bit-Packed Blockstate Palette Storage.
//!
//! Matches Minecraft 1.16+ / 26.x `SimpleBitStorage` (entries never cross 64-bit word boundaries),
//! enabling zero-branch vectorized packing/unpacking of `4096` blockstate indices per 16×16×16 section.

use crate::greedy_mesh::SECTION_VOLUME;

/// Compute minimum bits per entry (`4..=12`) needed for a section palette of `palette_len` states.
#[inline]
pub const fn optimal_bits_per_entry(palette_len: usize) -> u8 {
    if palette_len <= 16 {
        4
    } else {
        let bits = (usize::BITS - (palette_len - 1).leading_zeros()) as u8;
        if bits < 4 {
            4
        } else if bits > 12 {
            12
        } else {
            bits
        }
    }
}

/// Number of `u64` words required to store `SECTION_VOLUME` (4096) entries without word spanning.
#[inline]
pub const fn packed_word_count(bits_per_entry: u8) -> usize {
    let b = if bits_per_entry < 1 {
        1
    } else if bits_per_entry > 16 {
        16
    } else {
        bits_per_entry as usize
    };
    let values_per_word = 64 / b;
    SECTION_VOLUME.div_ceil(values_per_word)
}

/// Pack 4096 `u16` palette indices into non-spanning `u64` words. Returns words written.
pub fn pack_palette_indices(
    indices: &[u16; SECTION_VOLUME],
    bits_per_entry: u8,
    out_words: &mut [u64],
) -> usize {
    let b = bits_per_entry.clamp(1, 16) as usize;
    let values_per_word = 64 / b;
    let needed = SECTION_VOLUME.div_ceil(values_per_word);
    if out_words.len() < needed {
        return 0;
    }
    let mask = (1u64 << b) - 1;

    for (w_idx, word_slot) in out_words.iter_mut().take(needed).enumerate() {
        let base = w_idx * values_per_word;
        let end = (base + values_per_word).min(SECTION_VOLUME);
        let mut word = 0u64;
        for (slot, &val) in indices[base..end].iter().enumerate() {
            word |= ((val as u64) & mask) << (slot * b);
        }
        *word_slot = word;
    }
    needed
}

/// Unpack non-spanning `u64` words back into 4096 `u16` blockstate palette indices.
pub fn unpack_palette_indices(
    words: &[u64],
    bits_per_entry: u8,
    out_indices: &mut [u16; SECTION_VOLUME],
) -> bool {
    let b = bits_per_entry.clamp(1, 16) as usize;
    let values_per_word = 64 / b;
    let needed = SECTION_VOLUME.div_ceil(values_per_word);
    if words.len() < needed {
        return false;
    }
    let mask = (1u64 << b) - 1;

    for (w_idx, &word) in words.iter().take(needed).enumerate() {
        let base = w_idx * values_per_word;
        let end = (base + values_per_word).min(SECTION_VOLUME);
        for (slot, dst) in out_indices[base..end].iter_mut().enumerate() {
            *dst = ((word >> (slot * b)) & mask) as u16;
        }
    }
    true
}

/// Const-generic monomorphized fast unpacker for Minecraft `SimpleBitStorage` (`1..=16` bits).
/// Zero division, zero bounds checks in the hot loop, fully unrolled per `u64` word.
#[inline(always)]
fn unpack_bitstorage_fixed<const BITS: u32>(words: &[u64], size: usize, out: &mut [u32]) -> usize {
    let values_per_word = 64usize / (BITS as usize);
    let mask = (1u64 << BITS) - 1;
    let total = size.min(out.len());
    let needed_words = total.div_ceil(values_per_word);
    if words.len() < needed_words {
        return 0;
    }

    let full_words = total / values_per_word;
    let (full_out, tail_out) = out[..total].split_at_mut(full_words * values_per_word);

    for (&word, chunk) in words[..full_words]
        .iter()
        .zip(full_out.chunks_exact_mut(values_per_word))
    {
        let mut w = word;
        for slot in chunk.iter_mut() {
            *slot = (w & mask) as u32;
            w >>= BITS;
        }
    }

    if !tail_out.is_empty() {
        let mut w = words[full_words];
        for slot in tail_out.iter_mut() {
            *slot = (w & mask) as u32;
            w >>= BITS;
        }
    }
    total
}

/// Generalized SIMD-friendly unpack matching Minecraft `net.minecraft.util.SimpleBitStorage.unpack(int[])`.
/// Supports any bit width `1..=32` and arbitrary element count (`64` biomes, `4096` blocks, etc.).
/// Returns number of unpacked elements (`0` on invalid input).
pub fn unpack_bitstorage_u32(words: &[u64], bits: u32, size: usize, out: &mut [u32]) -> usize {
    if bits == 0 || bits > 32 || size == 0 || out.len() < size {
        return 0;
    }
    match bits {
        1 => unpack_bitstorage_fixed::<1>(words, size, out),
        2 => unpack_bitstorage_fixed::<2>(words, size, out),
        3 => unpack_bitstorage_fixed::<3>(words, size, out),
        4 => unpack_bitstorage_fixed::<4>(words, size, out),
        5 => unpack_bitstorage_fixed::<5>(words, size, out),
        6 => unpack_bitstorage_fixed::<6>(words, size, out),
        7 => unpack_bitstorage_fixed::<7>(words, size, out),
        8 => unpack_bitstorage_fixed::<8>(words, size, out),
        9 => unpack_bitstorage_fixed::<9>(words, size, out),
        10 => unpack_bitstorage_fixed::<10>(words, size, out),
        11 => unpack_bitstorage_fixed::<11>(words, size, out),
        12 => unpack_bitstorage_fixed::<12>(words, size, out),
        13 => unpack_bitstorage_fixed::<13>(words, size, out),
        14 => unpack_bitstorage_fixed::<14>(words, size, out),
        15 => unpack_bitstorage_fixed::<15>(words, size, out),
        16 => unpack_bitstorage_fixed::<16>(words, size, out),
        _ => {
            let values_per_word = 64usize / (bits as usize);
            let mask = if bits == 32 {
                u32::MAX as u64
            } else {
                (1u64 << bits) - 1
            };
            let needed = size.div_ceil(values_per_word);
            if words.len() < needed {
                return 0;
            }
            for (w_idx, &word) in words.iter().take(needed).enumerate() {
                let base = w_idx * values_per_word;
                let end = (base + values_per_word).min(size);
                let mut w = word;
                for dst in &mut out[base..end] {
                    *dst = (w & mask) as u32;
                    w >>= bits;
                }
            }
            size
        }
    }
}

/// Pack `u32` values into non-spanning `u64` words matching Minecraft `SimpleBitStorage`.
/// Returns number of `u64` words written (`0` on invalid input).
pub fn pack_bitstorage_u32(src: &[u32], bits: u32, out_words: &mut [u64]) -> usize {
    if bits == 0 || bits > 32 || src.is_empty() {
        return 0;
    }
    let values_per_word = 64usize / (bits as usize);
    let needed = src.len().div_ceil(values_per_word);
    if out_words.len() < needed {
        return 0;
    }
    let mask = if bits == 32 {
        u32::MAX as u64
    } else {
        (1u64 << bits) - 1
    };
    for (w_idx, word_slot) in out_words.iter_mut().take(needed).enumerate() {
        let base = w_idx * values_per_word;
        let end = (base + values_per_word).min(src.len());
        let mut word = 0u64;
        for (slot, &val) in src[base..end].iter().enumerate() {
            word |= ((val as u64) & mask) << (slot * bits as usize);
        }
        *word_slot = word;
    }
    needed
}

/// Bitflags for `palette_flags` passed into `count_section_blocks_from_bitstorage`:
/// - bit 0 (`1`): non-air block
/// - bit 1 (`2`): randomly ticking block
/// - bit 2 (`4`): randomly ticking fluid
/// - bit 3 (`8`): non-empty fluid (matches vanilla `LevelChunkSection` incrementing `nonEmptyBlockCount` for fluids too)
pub const FLAG_NON_EMPTY: u8 = 1;
pub const FLAG_TICKING_BLOCK: u8 = 2;
pub const FLAG_TICKING_FLUID: u8 = 4;
pub const FLAG_NON_EMPTY_FLUID: u8 = 8;

/// Count `(non_empty_legacy, ticking_blocks, ticking_fluids, non_empty_fluids)` across all 4096 voxels of a
/// `LevelChunkSection` directly from `SimpleBitStorage` + tiny per-palette flags table (~0.9 µs).
///
/// - `non_empty_legacy` = `count(FLAG_NON_EMPTY) + count(FLAG_NON_EMPTY_FLUID)` (MC 26.1–26.3 invariant)
/// - `non_empty_fluids` = `count(FLAG_NON_EMPTY_FLUID)` (MC 26.4+ `fluidCount`; pure non-air blocks = `non_empty_legacy - non_empty_fluids`)
pub fn count_section_blocks_from_bitstorage(
    words: &[u64],
    bits: u32,
    palette_flags: &[u8],
) -> Option<[u16; 4]> {
    if bits == 0 || bits > 16 || palette_flags.is_empty() {
        return None;
    }
    let values_per_word = 64usize / (bits as usize);
    let needed = SECTION_VOLUME.div_ceil(values_per_word);
    if words.len() < needed {
        return None;
    }
    let mask = (1u64 << bits) - 1;
    let pal_len = palette_flags.len();
    let mut non_empty = 0u16;
    let mut ticking_blocks = 0u16;
    let mut ticking_fluids = 0u16;
    let mut non_empty_fluids = 0u16;
    let mut idx = 0usize;

    for &word in words.iter().take(needed) {
        let mut w = word;
        let count = (SECTION_VOLUME - idx).min(values_per_word);
        for _ in 0..count {
            let p_idx = (w & mask) as usize;
            w >>= bits;
            if p_idx < pal_len {
                let flags = palette_flags[p_idx];
                let is_fluid = u16::from((flags & FLAG_NON_EMPTY_FLUID) != 0);
                non_empty += u16::from((flags & FLAG_NON_EMPTY) != 0) + is_fluid;
                non_empty_fluids += is_fluid;
                ticking_blocks += u16::from((flags & FLAG_TICKING_BLOCK) != 0);
                ticking_fluids += u16::from((flags & FLAG_TICKING_FLUID) != 0);
            }
            idx += 1;
        }
    }
    Some([non_empty, ticking_blocks, ticking_fluids, non_empty_fluids])
}

/// Compute local heightmap (`0` = empty column, `1..=16` = `max_y + 1`) for all 256 `(x, z)` columns
/// of a 16×16×16 section (`z * 16 + x` layout) directly from `SimpleBitStorage` + palette predicate.
pub fn compute_heightmap_from_bitstorage(
    words: &[u64],
    bits: u32,
    palette_blocks_height: &[u8],
    out_heights_256: &mut [u8; 256],
) -> bool {
    out_heights_256.fill(0);
    if bits == 0 || bits > 16 || palette_blocks_height.is_empty() {
        return false;
    }
    let values_per_word = 64usize / (bits as usize);
    let needed = SECTION_VOLUME.div_ceil(values_per_word);
    if words.len() < needed {
        return false;
    }
    let mask = (1u64 << bits) - 1;
    let pal_len = palette_blocks_height.len();
    let mut idx = 0usize;

    for &word in words.iter().take(needed) {
        let mut w = word;
        let count = (SECTION_VOLUME - idx).min(values_per_word);
        for _ in 0..count {
            let p_idx = (w & mask) as usize;
            w >>= bits;
            if p_idx < pal_len && palette_blocks_height[p_idx] != 0 {
                let y_plus_1 = ((idx >> 8) + 1) as u8;
                out_heights_256[idx & 255] = y_plus_1;
            }
            idx += 1;
        }
    }
    true
}

/// Single-pass multi-heightmap scan (up to 8 heightmap predicates simultaneously) directly from
/// `SimpleBitStorage` + per-palette bitmask (`bit h` = 1 if palette entry blocks heightmap `h`).
///
/// Writes `map_count * 256` bytes into `out_heights_flat` (`h * 256 + (z << 4) + x`, where `0` = empty
/// column and `1..=16` = `max_local_y + 1`), decoding `words` only ONCE for all heightmaps (~1.1 µs).
pub fn compute_multi_heightmaps_from_bitstorage(
    words: &[u64],
    bits: u32,
    palette_bitmasks: &[u8],
    map_count: usize,
    out_heights_flat: &mut [u8],
) -> bool {
    if bits == 0
        || bits > 16
        || palette_bitmasks.is_empty()
        || map_count == 0
        || map_count > 8
        || out_heights_flat.len() < map_count * 256
    {
        return false;
    }
    let values_per_word = 64usize / (bits as usize);
    let needed = SECTION_VOLUME.div_ceil(values_per_word);
    if words.len() < needed {
        return false;
    }
    let total_out = map_count * 256;
    out_heights_flat[..total_out].fill(0);

    let mask = (1u64 << bits) - 1;
    let pal_len = palette_bitmasks.len();
    let valid_map_bits = if map_count == 8 {
        0xFFu8
    } else {
        (1u8 << map_count) - 1
    };
    let mut idx = 0usize;

    for &word in words.iter().take(needed) {
        let mut w = word;
        let count = (SECTION_VOLUME - idx).min(values_per_word);
        for _ in 0..count {
            let p_idx = (w & mask) as usize;
            w >>= bits;
            if p_idx < pal_len {
                let mut m = palette_bitmasks[p_idx] & valid_map_bits;
                if m != 0 {
                    let y_plus_1 = ((idx >> 8) + 1) as u8;
                    let col = idx & 255;
                    while m != 0 {
                        let h = m.trailing_zeros() as usize;
                        m &= m - 1;
                        out_heights_flat[(h << 8) | col] = y_plus_1;
                    }
                }
            }
            idx += 1;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_and_unpack_roundtrip_all_bit_widths() {
        for bits in [4u8, 5, 6, 8, 10, 12] {
            let max_val = (1u16 << bits) - 1;
            let mut src = [0u16; SECTION_VOLUME];
            for (i, slot) in src.iter_mut().enumerate() {
                *slot = (i as u16).wrapping_mul(37) & max_val;
            }
            let words_needed = packed_word_count(bits);
            let mut packed = vec![0u64; words_needed];
            let written = pack_palette_indices(&src, bits, &mut packed);
            assert_eq!(written, words_needed);

            let mut unpacked = [0u16; SECTION_VOLUME];
            assert!(unpack_palette_indices(&packed, bits, &mut unpacked));
            assert_eq!(src, unpacked);
        }
    }

    #[test]
    fn optimal_bits_calculation() {
        assert_eq!(optimal_bits_per_entry(8), 4);
        assert_eq!(optimal_bits_per_entry(16), 4);
        assert_eq!(optimal_bits_per_entry(17), 5);
        assert_eq!(optimal_bits_per_entry(64), 6);
        assert_eq!(optimal_bits_per_entry(300), 9);
    }

    #[test]
    fn bitstorage_u32_roundtrip_all_widths_and_sizes() {
        for size in [64usize, 100, 4096] {
            for bits in 1u32..=32 {
                let mask: u32 = if bits == 32 {
                    u32::MAX
                } else {
                    (1u32 << bits) - 1
                };
                let src: Vec<u32> = (0..size)
                    .map(|i| ((i as u32).wrapping_mul(2654435761)) & mask)
                    .collect();
                let words_needed = size.div_ceil(64 / bits as usize);
                let mut words = vec![0u64; words_needed];
                let written = pack_bitstorage_u32(&src, bits, &mut words);
                assert_eq!(written, words_needed);

                let mut unpacked = vec![0u32; size];
                let count = unpack_bitstorage_u32(&words, bits, size, &mut unpacked);
                assert_eq!(count, size);
                assert_eq!(src, unpacked, "mismatch at bits={bits} size={size}");
            }
        }
    }

    #[test]
    fn section_block_counts_and_heightmap_match_reference() {
        let mut src = vec![0u32; SECTION_VOLUME];
        for y in 0..4 {
            for z in 0..16 {
                for x in 0..16 {
                    src[(y << 8) | (z << 4) | x] = 1;
                }
            }
        }
        src[(7 << 8) | (9 << 4) | 5] = 2;
        src[(11 << 8) | (3 << 4) | 2] = 3;

        let mut words = vec![0u64; SECTION_VOLUME.div_ceil(64 / 4)];
        pack_bitstorage_u32(&src, 4, &mut words);

        let flags = [
            0u8,
            FLAG_NON_EMPTY,
            FLAG_NON_EMPTY | FLAG_TICKING_BLOCK,
            FLAG_NON_EMPTY | FLAG_NON_EMPTY_FLUID | FLAG_TICKING_FLUID,
        ];
        let counts = count_section_blocks_from_bitstorage(&words, 4, &flags).unwrap();
        // Legacy non_empty includes +1 for FLAG_NON_EMPTY_FLUID; pure MC 26.4+ non_empty = counts[0] - counts[3]
        assert_eq!(counts, [4 * 256 + 3, 1, 1, 1]);
        assert_eq!(counts[0] - counts[3], 4 * 256 + 2);

        let mut heights = [0u8; 256];
        let solid_mask = [0u8, 1u8, 1u8, 0u8];
        assert!(compute_heightmap_from_bitstorage(
            &words,
            4,
            &solid_mask,
            &mut heights
        ));
        assert_eq!(heights[(9 << 4) | 5], 8);
        assert_eq!(heights[(3 << 4) | 2], 4);
        assert_eq!(heights[0], 4);

        // Multi-heightmap single-pass check: map 0 = solid (1,2), map 1 = solid+fluid (1,2,3)
        let mut multi = [0u8; 512];
        let bitmasks = [0b00u8, 0b11u8, 0b11u8, 0b10u8];
        assert!(compute_multi_heightmaps_from_bitstorage(
            &words, 4, &bitmasks, 2, &mut multi
        ));
        assert_eq!(&multi[..256], &heights[..]);
        assert_eq!(multi[256 + ((3 << 4) | 2)], 12);
        assert_eq!(multi[256 + ((9 << 4) | 5)], 8);
    }
}
