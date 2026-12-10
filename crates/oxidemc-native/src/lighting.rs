//! SIMD-friendly 4-bit Chunk Lighting `DataLayer` (2,048 bytes / 4,096 nibbles) Rust kernels.
//!
//! Directly accelerates `net.minecraft.world.level.chunk.DataLayer` (`isEmpty`, `fill`, `copy`,
//! and nibble unpacking) via Java 22+ `Linker.Option.critical(true)` zero-copy array access.

pub const DATA_LAYER_BYTES: usize = 2048;
pub const DATA_LAYER_NIBBLES: usize = 4096;

/// Returns `true` if every byte in `data` is zero, scanning 8 bytes per step in an
/// auto-vectorizable `u64` OR-reduction loop (~15 ns for a 2,048-byte light section).
#[inline]
pub fn datalayer_is_empty(data: &[u8]) -> bool {
    let (chunks, remainder) = data.as_chunks::<8>();
    let mut acc = 0u64;
    for chunk in chunks {
        acc |= u64::from_ne_bytes(*chunk);
    }
    if acc != 0 {
        return false;
    }
    remainder.iter().all(|&b| b == 0)
}

/// Fast check whether every 4-bit nibble in `data` has the exact same value (`0..=15`).
///
/// Returns `0..=15` when uniform (allowing `DataLayer.copy()` to collapse dead 2 KiB arrays back
/// into zero-allocation uniform light layers), or `-1` when mixed or empty (~15 ns SIMD scan).
#[inline]
pub fn datalayer_uniform_nibble(data: &[u8]) -> i32 {
    let Some(&first) = data.first() else {
        return -1;
    };
    let lo = first & 0x0F;
    if lo != (first >> 4) {
        return -1;
    }
    let expected = u64::from_ne_bytes([first; 8]);
    let (chunks, remainder) = data.as_chunks::<8>();
    for chunk in chunks {
        if u64::from_ne_bytes(*chunk) != expected {
            return -1;
        }
    }
    if remainder.iter().any(|&b| b != first) {
        return -1;
    }
    i32::from(lo)
}

/// Fill an entire 4-bit `DataLayer` with a uniform light level (`0..=15`).
#[inline]
pub fn datalayer_fill(data: &mut [u8], nibble: u8) {
    let n = nibble & 0x0F;
    let packed = n | (n << 4);
    data.fill(packed);
}

/// Fast slice copy between equal-sized `DataLayer` buffers.
#[inline]
pub fn datalayer_copy(src: &[u8], dst: &mut [u8]) -> bool {
    if src.is_empty() || src.len() != dst.len() {
        return false;
    }
    dst.copy_from_slice(src);
    true
}

/// Unpack a 4-bit packed `DataLayer` (`src.len()` bytes) into `src.len() * 2` individual nibble bytes.
#[inline]
pub fn datalayer_unpack_4096(src: &[u8], dst: &mut [u8]) -> usize {
    let pairs = src.len().min(dst.len() / 2);
    for i in 0..pairs {
        let b = src[i];
        dst[i * 2] = b & 0x0F;
        dst[i * 2 + 1] = b >> 4;
    }
    pairs * 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datalayer_empty_fill_copy_and_unpack_work() {
        let mut buf = [0u8; DATA_LAYER_BYTES];
        assert!(datalayer_is_empty(&buf));
        assert_eq!(datalayer_uniform_nibble(&buf), 0);

        buf[1337] = 0x0F;
        assert!(!datalayer_is_empty(&buf));
        assert_eq!(datalayer_uniform_nibble(&buf), -1);

        datalayer_fill(&mut buf, 12);
        assert!(!datalayer_is_empty(&buf));
        assert_eq!(datalayer_uniform_nibble(&buf), 12);
        assert!(buf.iter().all(|&b| b == 0xCC));

        let mut dst = [0u8; DATA_LAYER_BYTES];
        assert!(datalayer_copy(&buf, &mut dst));
        assert_eq!(dst, buf);

        let mut unpacked = [0u8; DATA_LAYER_NIBBLES];
        let count = datalayer_unpack_4096(&dst, &mut unpacked);
        assert_eq!(count, DATA_LAYER_NIBBLES);
        assert!(unpacked.iter().all(|&v| v == 12));

        datalayer_fill(&mut buf, 0);
        assert!(datalayer_is_empty(&buf));
    }
}
