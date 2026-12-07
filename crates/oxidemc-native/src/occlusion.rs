//! Amanatides–Woo Exact 3D Voxel DDA Occlusion Culling on an L1-Cache Bitset.
//!
//! A `16×16×16` chunk opacity mask requires only `4096 bits = 512 bytes` (`[u64; 64]`),
//! fitting comfortably inside CPU L1 cache. Casting rays from the camera toward an entity's
//! bounding box detects completely hidden mobs/chests behind walls in tens of nanoseconds.

use crate::greedy_mesh::{SECTION_DIM, SECTION_VOLUME, voxel_index};
use std::sync::{OnceLock, RwLock};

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

/// Direct-mapped 16×8×16 chunk-section opacity ring buffer (~1.08 MB, L3-cache resident).
/// Covers a 256×128×256-block box around the camera with O(1) bitmask indexing and zero HashMap lookups.
const WORLD_GRID_SLOTS: usize = 16 * 8 * 16;

#[derive(Clone, Copy)]
struct SectionSlot {
    sx: i32,
    sy: i32,
    sz: i32,
    epoch: u32,
    /// `0` = mixed bitset, `1` = all transparent (air), `2` = all solid opaque
    uniform_state: u8,
    bits: [u64; 64],
}

impl Default for SectionSlot {
    fn default() -> Self {
        Self {
            sx: 0,
            sy: 0,
            sz: 0,
            epoch: 0,
            uniform_state: 1,
            bits: [0u64; 64],
        }
    }
}

pub struct WorldOcclusionGrid {
    epoch: u32,
    slots: Box<[SectionSlot]>,
}

impl Default for WorldOcclusionGrid {
    fn default() -> Self {
        Self {
            epoch: 1,
            slots: vec![SectionSlot::default(); WORLD_GRID_SLOTS].into_boxed_slice(),
        }
    }
}

impl WorldOcclusionGrid {
    #[inline(always)]
    fn slot_index(sx: i32, sy: i32, sz: i32) -> usize {
        ((sx & 15) as usize) | (((sy & 7) as usize) << 4) | (((sz & 15) as usize) << 7)
    }

    /// O(1) clear when switching worlds/dimensions (no memset needed).
    pub fn clear(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.epoch = 1;
            for s in self.slots.iter_mut() {
                s.epoch = 0;
            }
        }
    }

    /// Upload a 512-byte (`64 * u64`) full-cube opacity bitset for section `(sx, sy, sz)`.
    pub fn set_section(&mut self, sx: i32, sy: i32, sz: i32, bits: &[u64; 64]) {
        let mut all_zero = true;
        let mut all_ones = true;
        for &w in bits {
            if w != 0 {
                all_zero = false;
            }
            if w != u64::MAX {
                all_ones = false;
            }
        }
        let idx = Self::slot_index(sx, sy, sz);
        let slot = &mut self.slots[idx];
        slot.sx = sx;
        slot.sy = sy;
        slot.sz = sz;
        slot.epoch = self.epoch;
        if all_zero {
            slot.uniform_state = 1;
        } else if all_ones {
            slot.uniform_state = 2;
        } else {
            slot.uniform_state = 0;
            slot.bits = *bits;
        }
    }

    /// Fast uniform section update (`all_opaque = false` for air-only sections, `true` for solid sections).
    pub fn set_section_uniform(&mut self, sx: i32, sy: i32, sz: i32, all_opaque: bool) {
        let idx = Self::slot_index(sx, sy, sz);
        let slot = &mut self.slots[idx];
        slot.sx = sx;
        slot.sy = sy;
        slot.sz = sz;
        slot.epoch = self.epoch;
        slot.uniform_state = if all_opaque { 2 } else { 1 };
    }

    /// Multi-section 3D Amanatides–Woo DDA ray occlusion test in world coordinates.
    /// Conservative: any uncached chunk section is treated as transparent (zero false culling).
    pub fn is_ray_occluded(&self, start: [f32; 3], end: [f32; 3]) -> bool {
        let dx = end[0] - start[0];
        let dy = end[1] - start[1];
        let dz = end[2] - start[2];
        let dist_sq = dx * dx + dy * dy + dz * dz;
        if dist_sq < 1e-4 {
            return false;
        }

        let mut x = start[0].floor() as i32;
        let mut y = start[1].floor() as i32;
        let mut z = start[2].floor() as i32;

        let end_x = end[0].floor() as i32;
        let end_y = end[1].floor() as i32;
        let end_z = end[2].floor() as i32;

        if x == end_x && y == end_y && z == end_z {
            return false;
        }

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

        // Cache active section pointer across consecutive steps inside the same 16³ section
        let mut cur_sx = i32::MIN;
        let mut cur_sy = i32::MIN;
        let mut cur_sz = i32::MIN;
        let mut cur_slot: Option<&SectionSlot> = None;

        for _ in 0..256 {
            if t_max_x < t_max_y {
                if t_max_x < t_max_z {
                    if t_max_x > 1.0 {
                        return false;
                    }
                    x += step_x;
                    t_max_x += t_delta_x;
                } else {
                    if t_max_z > 1.0 {
                        return false;
                    }
                    z += step_z;
                    t_max_z += t_delta_z;
                }
            } else if t_max_y < t_max_z {
                if t_max_y > 1.0 {
                    return false;
                }
                y += step_y;
                t_max_y += t_delta_y;
            } else {
                if t_max_z > 1.0 {
                    return false;
                }
                z += step_z;
                t_max_z += t_delta_z;
            }

            if x == end_x && y == end_y && z == end_z {
                return false;
            }

            let sx = x >> 4;
            let sy = y >> 4;
            let sz = z >> 4;
            if sx != cur_sx || sy != cur_sy || sz != cur_sz {
                cur_sx = sx;
                cur_sy = sy;
                cur_sz = sz;
                let candidate = &self.slots[Self::slot_index(sx, sy, sz)];
                cur_slot = if candidate.epoch == self.epoch
                    && candidate.sx == sx
                    && candidate.sy == sy
                    && candidate.sz == sz
                {
                    Some(candidate)
                } else {
                    None
                };
            }

            if let Some(slot) = cur_slot {
                match slot.uniform_state {
                    1 => {}
                    2 => return true,
                    _ => {
                        let idx =
                            voxel_index((x & 15) as usize, (y & 15) as usize, (z & 15) as usize);
                        if ((slot.bits[idx >> 6] >> (idx & 63)) & 1) != 0 {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// Test if an entire AABB `[min, max]` is occluded behind opaque blocks from `cam`.
    /// Checks center first (fast-exit for visible entities in 1 ray), then all 8 corners.
    /// Returns `true` ONLY when center AND every corner is blocked.
    pub fn is_aabb_occluded(&self, cam: [f32; 3], min: [f32; 3], max: [f32; 3]) -> bool {
        // Never cull if camera is inside or immediately touching the AABB
        if cam[0] >= min[0] - 0.5
            && cam[0] <= max[0] + 0.5
            && cam[1] >= min[1] - 0.5
            && cam[1] <= max[1] + 0.5
            && cam[2] >= min[2] - 0.5
            && cam[2] <= max[2] + 0.5
        {
            return false;
        }
        let cx = (min[0] + max[0]) * 0.5;
        let cy = (min[1] + max[1]) * 0.5;
        let cz = (min[2] + max[2]) * 0.5;
        if !self.is_ray_occluded(cam, [cx, cy, cz]) {
            return false;
        }
        let corners = [
            [min[0], min[1], min[2]],
            [max[0], min[1], min[2]],
            [min[0], max[1], min[2]],
            [max[0], max[1], min[2]],
            [min[0], min[1], max[2]],
            [max[0], min[1], max[2]],
            [min[0], max[1], max[2]],
            [max[0], max[1], max[2]],
        ];
        for c in corners {
            if !self.is_ray_occluded(cam, c) {
                return false;
            }
        }
        true
    }
}

/// Global process-wide world occlusion grid shared between the background section scanner and render thread.
pub fn global_world_grid() -> &'static RwLock<WorldOcclusionGrid> {
    static GRID: OnceLock<RwLock<WorldOcclusionGrid>> = OnceLock::new();
    GRID.get_or_init(|| RwLock::new(WorldOcclusionGrid::default()))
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

    #[test]
    fn world_grid_handles_negative_coords_and_aabb_corners() {
        let mut grid = WorldOcclusionGrid::default();
        // Solid wall section at chunk (-1, 0, 0) covering world x in [-16, -1], y in [0, 15], z in [0, 15]
        grid.set_section_uniform(-1, 0, 0, true);
        // Open air sections on both sides
        grid.set_section_uniform(0, 0, 0, false);
        grid.set_section_uniform(-2, 0, 0, false);

        // Camera at (+5, 5, 5), entity hidden behind solid section at (-25, 5, 5)
        assert!(grid.is_aabb_occluded([5.5, 5.5, 5.5], [-26.0, 4.0, 4.0], [-24.0, 6.0, 6.0]));
        // Entity on same side of wall -> visible
        assert!(!grid.is_aabb_occluded([5.5, 5.5, 5.5], [10.0, 4.0, 4.0], [11.0, 6.0, 6.0]));
        // Clear epoch makes previously occluded entity conservatively visible
        grid.clear();
        assert!(!grid.is_aabb_occluded([5.5, 5.5, 5.5], [-26.0, 4.0, 4.0], [-24.0, 6.0, 6.0]));
    }
}
