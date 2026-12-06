//! 3D Morton (Z-Order) Curve Encoding for Cache-Friendly Spatial Hashing.
//!
//! Maps 3D block/chunk coordinates `(x, y, z)` into a single 1D Morton code so spatially nearby
//! voxels occupy adjacent slots in CPU L1/L2 cache lines.

#[inline]
const fn part1_by2(mut n: u32) -> u32 {
    n &= 0x0000_03ff; // 10-bit coordinate (0..1023)
    n = (n ^ (n << 16)) & 0x0300_00ff;
    n = (n ^ (n << 8)) & 0x0300_f00f;
    n = (n ^ (n << 4)) & 0x030c_30c3;
    n = (n ^ (n << 2)) & 0x0924_9249;
    n
}

#[inline]
const fn compact1_by2(mut n: u32) -> u32 {
    n &= 0x0924_9249;
    n = (n ^ (n >> 2)) & 0x030c_30c3;
    n = (n ^ (n >> 4)) & 0x0300_f00f;
    n = (n ^ (n >> 8)) & 0x0300_00ff;
    n = (n ^ (n >> 16)) & 0x0000_03ff;
    n
}

/// Encode `(x, y, z)` (each 10 bits, 0..=1023) into a 30-bit Morton Z-order index.
#[inline]
pub const fn morton3d_encode(x: u32, y: u32, z: u32) -> u32 {
    part1_by2(x) | (part1_by2(y) << 1) | (part1_by2(z) << 2)
}

/// Decode a 30-bit Morton Z-order index back to `(x, y, z)`.
#[inline]
pub const fn morton3d_decode(code: u32) -> (u32, u32, u32) {
    (
        compact1_by2(code),
        compact1_by2(code >> 1),
        compact1_by2(code >> 2),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn morton_roundtrip_is_exact() {
        for &(x, y, z) in &[(0, 0, 0), (15, 15, 15), (123, 456, 789), (1023, 0, 512)] {
            let code = morton3d_encode(x, y, z);
            assert_eq!(morton3d_decode(code), (x, y, z));
        }
    }
}
