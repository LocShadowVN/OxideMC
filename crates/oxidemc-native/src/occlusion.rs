//! Amanatides–Woo Exact 3D Voxel DDA Occlusion Culling on an L1-Cache Bitset.
//!
//! A `16×16×16` chunk opacity mask requires only `4096 bits = 512 bytes` (`[u64; 64]`),
//! fitting comfortably inside CPU L1 cache. Casting rays from the camera toward an entity's
//! bounding box detects completely hidden mobs/chests behind walls in tens of nanoseconds.

use crate::greedy_mesh::{SECTION_DIM, SECTION_VOLUME, voxel_index};

/// Pack a 16×16×16 voxel array (`0` = transparent, non-zero = opaque) into a 512-byte bitset.
pub fn pack_opaque_bitset(voxels: &[u16; SECTION_VOLUME]) -> [u64; 64] {
    let mut bits = [0u64; 64];
    for (idx, &v) in voxels.iter().enumerate() {
        if v != 0 {
            bits[idx >> 6] |= 1u64 << (idx & 63);
        }
    }
    bits
}

#[inline]
pub fn is_voxel_opaque(bits: &[u64; 64], x: i32, y: i32, z: i32) -> bool {
    if !(0..SECTION_DIM as i32).contains(&x)
        || !(0..SECTION_DIM as i32).contains(&y)
        || !(0..SECTION_DIM as i32).contains(&z)
    {
        return false;
    }
    let idx = voxel_index(x as usize, y as usize, z as usize);
    ((bits[idx >> 6] >> (idx & 63)) & 1) != 0
}

/// Fast 3D Amanatides–Woo Digital Differential Analyzer (DDA) line-of-sight ray test inside a 16³ section.
/// Returns `true` if a solid opaque voxel strictly blocks the ray between `start` and `end`.
pub fn is_ray_occluded(bits: &[u64; 64], start: [f32; 3], end: [f32; 3]) -> bool {
    let dx = end[0] - start[0];
    let dy = end[1] - start[1];
    let dz = end[2] - start[2];
    let dist_sq = dx * dx + dy * dy + dz * dz;
    if dist_sq < 1e-6 {
        return false;
    }

    let mut x = start[0].floor() as i32;
    let mut y = start[1].floor() as i32;
    let mut z = start[2].floor() as i32;

    let end_x = end[0].floor() as i32;
    let end_y = end[1].floor() as i32;
    let end_z = end[2].floor() as i32;

    let step_x = if dx > 0.0 {
        1
    } else if dx < 0.0 {
        -1
    } else {
        0
    };
    let step_y = if dy > 0.0 {
        1
    } else if dy < 0.0 {
        -1
    } else {
        0
    };
    let step_z = if dz > 0.0 {
        1
    } else if dz < 0.0 {
        -1
    } else {
        0
    };

    let t_delta_x = if step_x != 0 {
        (1.0 / dx).abs()
    } else {
        f32::INFINITY
    };
    let t_delta_y = if step_y != 0 {
        (1.0 / dy).abs()
    } else {
        f32::INFINITY
    };
    let t_delta_z = if step_z != 0 {
        (1.0 / dz).abs()
    } else {
        f32::INFINITY
    };

    let mut t_max_x = if step_x > 0 {
        ((x as f32 + 1.0) - start[0]) * t_delta_x
    } else if step_x < 0 {
        (start[0] - x as f32) * t_delta_x
    } else {
        f32::INFINITY
    };

    let mut t_max_y = if step_y > 0 {
        ((y as f32 + 1.0) - start[1]) * t_delta_y
    } else if step_y < 0 {
        (start[1] - y as f32) * t_delta_y
    } else {
        f32::INFINITY
    };

    let mut t_max_z = if step_z > 0 {
        ((z as f32 + 1.0) - start[2]) * t_delta_z
    } else if step_z < 0 {
        (start[2] - z as f32) * t_delta_z
    } else {
        f32::INFINITY
    };

    // Maximum Manhattan traversal across a 16x16x16 section is 48 steps
    for _ in 0..64 {
        if x == end_x && y == end_y && z == end_z {
            return false;
        }
        if t_max_x < t_max_y {
            if t_max_x < t_max_z {
                x += step_x;
                if t_max_x > 1.0 {
                    return false;
                }
                t_max_x += t_delta_x;
            } else {
                z += step_z;
                if t_max_z > 1.0 {
                    return false;
                }
                t_max_z += t_delta_z;
            }
        } else if t_max_y < t_max_z {
            y += step_y;
            if t_max_y > 1.0 {
                return false;
            }
            t_max_y += t_delta_y;
        } else {
            z += step_z;
            if t_max_z > 1.0 {
                return false;
            }
            t_max_z += t_delta_z;
        }

        if x == end_x && y == end_y && z == end_z {
            return false;
        }
        if is_voxel_opaque(bits, x, y, z) {
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dda_ray_detects_solid_wall_and_open_window() {
        let mut voxels = [0u16; SECTION_VOLUME];
        // Build a solid wall at x = 8 across all y, z
        for y in 0..16 {
            for z in 0..16 {
                voxels[voxel_index(8, y, z)] = 1;
            }
        }
        // Carve a 1x1 window at (8, 5, 5)
        voxels[voxel_index(8, 5, 5)] = 0;

        let bits = pack_opaque_bitset(&voxels);

        // Ray hitting solid wall -> occluded
        assert!(is_ray_occluded(&bits, [1.5, 2.5, 2.5], [14.5, 2.5, 2.5]));
        // Ray passing cleanly through the window -> visible
        assert!(!is_ray_occluded(&bits, [1.5, 5.5, 5.5], [14.5, 5.5, 5.5]));
    }
}
