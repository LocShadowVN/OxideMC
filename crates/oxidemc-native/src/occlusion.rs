//! Amanatides–Woo Exact 3D Voxel DDA Occlusion Culling on an L1-Cache Bitset.
//!
//! A `16×16×16` chunk opacity mask requires only `4096 bits = 512 bytes` (`[u64; 64]`),
//! fitting comfortably inside CPU L1 cache. Casting rays from the camera toward an entity's
//! bounding box detects completely hidden mobs/chests behind walls in tens of nanoseconds.

use crate::greedy_mesh::{SECTION_DIM, SECTION_VOLUME, voxel_index};
use std::sync::atomic::{AtomicI32, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Mutex, OnceLock};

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

/// Direct-mapped 16×8×16 chunk-section lock-free seqlock opacity ring buffer (~1.08 MB, L3-cache resident).
/// Covers a 256×128×256-block box around the camera with O(1) bitmask indexing, zero reader locks
/// (safe for Java 22+ FFM `Linker.Option.critical(false)`), and zero HashMap lookups.
const WORLD_GRID_SLOTS: usize = 16 * 8 * 16;

struct AtomicSectionSlot {
    /// Even = quiescent readable state, odd = background scanner currently updating this slot.
    seq: AtomicU32,
    sx: AtomicI32,
    sy: AtomicI32,
    sz: AtomicI32,
    epoch: AtomicU32,
    /// `0` = mixed bitset, `1` = all transparent (air), `2` = all solid opaque
    uniform_state: AtomicU8,
    bits: [AtomicU64; 64],
}

impl Default for AtomicSectionSlot {
    fn default() -> Self {
        Self {
            seq: AtomicU32::new(0),
            sx: AtomicI32::new(0),
            sy: AtomicI32::new(0),
            sz: AtomicI32::new(0),
            epoch: AtomicU32::new(0),
            uniform_state: AtomicU8::new(1),
            bits: std::array::from_fn(|_| AtomicU64::new(0)),
        }
    }
}

pub struct WorldOcclusionGrid {
    epoch: AtomicU32,
    /// Serializes background scanner mutations ONLY; render-thread DDA readers never acquire any lock.
    write_lock: Mutex<()>,
    slots: Box<[AtomicSectionSlot]>,
}

impl Default for WorldOcclusionGrid {
    fn default() -> Self {
        let mut v = Vec::with_capacity(WORLD_GRID_SLOTS);
        for _ in 0..WORLD_GRID_SLOTS {
            v.push(AtomicSectionSlot::default());
        }
        Self {
            epoch: AtomicU32::new(1),
            write_lock: Mutex::new(()),
            slots: v.into_boxed_slice(),
        }
    }
}

impl WorldOcclusionGrid {
    #[inline(always)]
    fn slot_index(sx: i32, sy: i32, sz: i32) -> usize {
        ((sx & 15) as usize) | (((sy & 7) as usize) << 4) | (((sz & 15) as usize) << 7)
    }

    /// O(1) clear when switching worlds/dimensions (no memset needed).
    pub fn clear(&self) {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let next = self.epoch.load(Ordering::Relaxed).wrapping_add(1);
        if next == 0 {
            for s in self.slots.iter() {
                s.epoch.store(0, Ordering::Relaxed);
            }
            self.epoch.store(1, Ordering::Release);
        } else {
            self.epoch.store(next, Ordering::Release);
        }
    }

    /// Upload a 512-byte (`64 * u64`) full-cube opacity bitset for section `(sx, sy, sz)`.
    pub fn set_section(&self, sx: i32, sy: i32, sz: i32, bits: &[u64; 64]) {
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
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let cur_epoch = self.epoch.load(Ordering::Relaxed);
        let slot = &self.slots[Self::slot_index(sx, sy, sz)];

        // Seqlock begin write (odd sequence)
        let seq = slot.seq.load(Ordering::Relaxed).wrapping_add(1) | 1;
        slot.seq.store(seq, Ordering::Release);
        fence(Ordering::Release);

        slot.sx.store(sx, Ordering::Relaxed);
        slot.sy.store(sy, Ordering::Relaxed);
        slot.sz.store(sz, Ordering::Relaxed);
        slot.epoch.store(cur_epoch, Ordering::Relaxed);
        if all_zero {
            slot.uniform_state.store(1, Ordering::Relaxed);
        } else if all_ones {
            slot.uniform_state.store(2, Ordering::Relaxed);
        } else {
            for (dst, &src) in slot.bits.iter().zip(bits.iter()) {
                dst.store(src, Ordering::Relaxed);
            }
            slot.uniform_state.store(0, Ordering::Relaxed);
        }

        // Seqlock finish write (even sequence)
        slot.seq.store(seq.wrapping_add(1), Ordering::Release);
    }

    /// Fast uniform section update (`all_opaque = false` for air-only sections, `true` for solid sections).
    pub fn set_section_uniform(&self, sx: i32, sy: i32, sz: i32, all_opaque: bool) {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let cur_epoch = self.epoch.load(Ordering::Relaxed);
        let slot = &self.slots[Self::slot_index(sx, sy, sz)];

        let seq = slot.seq.load(Ordering::Relaxed).wrapping_add(1) | 1;
        slot.seq.store(seq, Ordering::Release);
        fence(Ordering::Release);

        slot.sx.store(sx, Ordering::Relaxed);
        slot.sy.store(sy, Ordering::Relaxed);
        slot.sz.store(sz, Ordering::Relaxed);
        slot.epoch.store(cur_epoch, Ordering::Relaxed);
        slot.uniform_state
            .store(if all_opaque { 2 } else { 1 }, Ordering::Relaxed);

        slot.seq.store(seq.wrapping_add(1), Ordering::Release);
    }

    /// Upload a section directly from Minecraft's `SimpleBitStorage` (`long[] data`, `bits`)
    /// plus a tiny per-palette-entry opacity table (`palette_opaque[p] != 0` means full opaque cube).
    ///
    /// Eliminates 4,096 Java `getBlockState` / `MethodHandle` calls per section (~500x faster scanning).
    pub fn set_section_from_bitstorage(
        &self,
        sx: i32,
        sy: i32,
        sz: i32,
        words: &[u64],
        bits: u32,
        palette_opaque: &[u8],
    ) -> bool {
        if palette_opaque.is_empty() {
            self.set_section_uniform(sx, sy, sz, false);
            return true;
        }
        // Ultra-fast O(palette) short-circuit for sections with zero or all opaque palette entries
        let mut any_opaque = false;
        let mut all_opaque = true;
        for &flag in palette_opaque {
            if flag != 0 {
                any_opaque = true;
            } else {
                all_opaque = false;
            }
        }
        if !any_opaque {
            self.set_section_uniform(sx, sy, sz, false);
            return true;
        }
        if all_opaque {
            self.set_section_uniform(sx, sy, sz, true);
            return true;
        }
        if bits == 0 || bits > 16 {
            return false;
        }
        let values_per_word = 64usize / (bits as usize);
        let needed_words = SECTION_VOLUME.div_ceil(values_per_word);
        if words.len() < needed_words {
            return false;
        }

        let mut bits_out = [0u64; 64];
        let mask = (1u64 << bits) - 1;
        let pal_len = palette_opaque.len();

        let mut v_idx = 0usize;
        for &word in words.iter().take(needed_words) {
            let mut w = word;
            let count = (SECTION_VOLUME - v_idx).min(values_per_word);
            for _ in 0..count {
                let p_idx = (w & mask) as usize;
                w >>= bits;
                if p_idx < pal_len && palette_opaque[p_idx] != 0 {
                    bits_out[v_idx >> 6] |= 1u64 << (v_idx & 63);
                }
                v_idx += 1;
            }
        }

        self.set_section(sx, sy, sz, &bits_out);
        true
    }

    /// Lock-free multi-section 3D Amanatides–Woo DDA ray occlusion test in world coordinates.
    /// Conservative: any uncached or mid-write chunk section is treated as transparent (zero false culling).
    pub fn is_ray_occluded(&self, start: [f32; 3], end: [f32; 3]) -> bool {
        if !start[0].is_finite()
            || !start[1].is_finite()
            || !start[2].is_finite()
            || !end[0].is_finite()
            || !end[1].is_finite()
            || !end[2].is_finite()
        {
            return false;
        }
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

        let cur_epoch = self.epoch.load(Ordering::Acquire);
        let start_sx = x >> 4;
        let start_sy = y >> 4;
        let start_sz = z >> 4;
        let max_steps = end_x
            .saturating_sub(x)
            .saturating_abs()
            .saturating_add(end_y.saturating_sub(y).saturating_abs())
            .saturating_add(end_z.saturating_sub(z).saturating_abs())
            .saturating_add(2)
            .min(192);

        // Cache active section pointer + seqlock snapshot across consecutive steps inside the same 16³ section
        let mut cur_sx = i32::MIN;
        let mut cur_sy = i32::MIN;
        let mut cur_sz = i32::MIN;
        // `cur_mixed = Some((slot, seq1))` ONLY when inside a mixed bitset section;
        // `None` skips all memory loads for uniform-air/uncached sections!
        let mut cur_mixed: Option<(&AtomicSectionSlot, u32)> = None;

        for _ in 0..max_steps {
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
                if sx.saturating_sub(start_sx).saturating_abs() > 8
                    || sz.saturating_sub(start_sz).saturating_abs() > 8
                    || sy.saturating_sub(start_sy).saturating_abs() > 4
                {
                    return false;
                }
                cur_sx = sx;
                cur_sy = sy;
                cur_sz = sz;
                cur_mixed = None;
                let candidate = &self.slots[Self::slot_index(sx, sy, sz)];
                let seq1 = candidate.seq.load(Ordering::Acquire);
                if (seq1 & 1) == 0
                    && candidate.epoch.load(Ordering::Relaxed) == cur_epoch
                    && candidate.sx.load(Ordering::Relaxed) == sx
                    && candidate.sy.load(Ordering::Relaxed) == sy
                    && candidate.sz.load(Ordering::Relaxed) == sz
                {
                    let state = candidate.uniform_state.load(Ordering::Relaxed);
                    fence(Ordering::Acquire);
                    if candidate.seq.load(Ordering::Relaxed) == seq1 {
                        match state {
                            2 => return true,
                            0 => cur_mixed = Some((candidate, seq1)),
                            _ => {}
                        }
                    }
                }
            }

            if let Some((slot, seq1)) = cur_mixed {
                let idx = voxel_index((x & 15) as usize, (y & 15) as usize, (z & 15) as usize);
                let word = slot.bits[idx >> 6].load(Ordering::Relaxed);
                if ((word >> (idx & 63)) & 1) != 0 {
                    fence(Ordering::Acquire);
                    if slot.seq.load(Ordering::Relaxed) == seq1 {
                        return true;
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
        // Check top corners first so entities peeking over a wall fast-exit as visible.
        let corners = [
            [min[0], max[1], min[2]],
            [max[0], max[1], min[2]],
            [min[0], max[1], max[2]],
            [max[0], max[1], max[2]],
            [min[0], min[1], min[2]],
            [max[0], min[1], min[2]],
            [min[0], min[1], max[2]],
            [max[0], min[1], max[2]],
        ];
        for c in corners {
            if !self.is_ray_occluded(cam, c) {
                return false;
            }
        }
        true
    }
}

/// Global process-wide lock-free world occlusion grid shared between the background scanner and render thread.
pub fn global_world_grid() -> &'static WorldOcclusionGrid {
    static GRID: OnceLock<WorldOcclusionGrid> = OnceLock::new();
    GRID.get_or_init(WorldOcclusionGrid::default)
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
        let grid = WorldOcclusionGrid::default();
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

    #[test]
    fn set_section_from_bitstorage_builds_exact_occlusion_wall() {
        let grid = WorldOcclusionGrid::default();
        let mut src = vec![0u32; SECTION_VOLUME];
        for y in 0..16 {
            for z in 0..16 {
                src[voxel_index(4, y, z)] = 1;
            }
        }
        let mut words = vec![0u64; SECTION_VOLUME.div_ceil(64 / 4)];
        crate::palette::pack_bitstorage_u32(&src, 4, &mut words);
        let palette_opaque = [0u8, 1u8];

        assert!(grid.set_section_from_bitstorage(0, 0, 0, &words, 4, &palette_opaque));
        assert!(grid.is_ray_occluded([1.5, 8.5, 8.5], [10.5, 8.5, 8.5]));
        assert!(!grid.is_ray_occluded([1.5, 8.5, 2.5], [2.5, 8.5, 12.5]));
        assert!(!grid.is_ray_occluded([f32::NAN, 8.5, 8.5], [10.5, 8.5, 8.5]));
    }

    #[test]
    fn aabb_top_corner_fast_exit_and_out_of_range_ray_safety() {
        let grid = WorldOcclusionGrid::default();
        // Low wall at chunk (-1, 0, 0) y in [0, 15], clear sky above at y in [16, 31]
        grid.set_section_uniform(-1, 0, 0, true);
        grid.set_section_uniform(-1, 1, 0, false);
        grid.set_section_uniform(0, 0, 0, false);
        grid.set_section_uniform(0, 1, 0, false);
        grid.set_section_uniform(-2, 0, 0, false);
        grid.set_section_uniform(-2, 1, 0, false);

        // Entity's center is hidden behind y=15 wall, while its top corners rise into y=19.5 -> visible
        assert!(grid.is_ray_occluded([5.5, 15.9, 5.5], [-24.0, 13.75, 6.0]));
        assert!(!grid.is_aabb_occluded([5.5, 15.9, 5.5], [-25.0, 10.0, 5.0], [-23.0, 19.5, 7.0]));
        // Out-of-grid-range ray (>8 chunks horizontally) returns false cleanly without panicking
        assert!(!grid.is_ray_occluded([5.5, 5.5, 5.5], [500.5, 5.5, 5.5]));
    }
}
