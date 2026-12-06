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
}
