//! Deterministic Micro-Benchmark Suite for `oxidemc-native` Kernels.
//!
//! Runs directly on the user's host CPU so OxideMC UI can report real measured numbers for:
//! - 3D Greedy Meshing quad reduction & throughput
//! - Spherical Fog + Frustum batch culling throughput
//! - Amanatides–Woo 3D Voxel DDA ray occlusion speed
//! - Bit-packed palette compression bandwidth

use crate::frustum::Frustum;
use crate::greedy_mesh::{SECTION_VOLUME, greedy_mesh_section, voxel_index};
use crate::occlusion::{is_ray_occluded, pack_opaque_bitset};
use crate::palette::{pack_palette_indices, packed_word_count, unpack_palette_indices};
use std::hint::black_box;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct NativeBenchmarkReport {
    pub naive_quads: usize,
    pub greedy_quads: usize,
    pub quad_reduction_pct: f64,
    pub greedy_us_per_section: f64,
    pub frustum_fog_mchunks_per_sec: f64,
    pub dda_mrays_per_sec: f64,
    pub palette_sections_per_sec: f64,
}

impl NativeBenchmarkReport {
    pub fn summary_line(&self) -> String {
        format!(
            "Greedy Mesh: {}→{} quads (-{:.1}%, {:.1} µs/chunk) • Frustum+Fog: {:.1}M chunks/s • 3D DDA: {:.1}M rays/s • Palette Pack: {:.0}k chunks/s",
            self.naive_quads,
            self.greedy_quads,
            self.quad_reduction_pct,
            self.greedy_us_per_section,
            self.frustum_fog_mchunks_per_sec,
            self.dda_mrays_per_sec,
            self.palette_sections_per_sec / 1000.0
        )
    }
}

/// Run a fast (~30–80ms) real benchmark of all Rust rendering & math kernels on the current CPU.
pub fn run_self_benchmark() -> NativeBenchmarkReport {
    // 1. Realistic layered terrain chunk section (bedrock + stone + dirt + grass + cave pocket)
    let mut section = [0u16; SECTION_VOLUME];
    for y in 0..10 {
        let mat = match y {
            0 => 1,     // bedrock
            1..=6 => 2, // stone
            7..=8 => 3, // dirt
            _ => 4,     // grass
        };
        for z in 0..16 {
            for x in 0..16 {
                // Carve a small cave tunnel to test interior exposed faces too
                if (3..=5).contains(&y) && (5..=10).contains(&x) && (4..=11).contains(&z) {
                    continue;
                }
                section[voxel_index(x, y, z)] = mat;
            }
        }
    }

    // Count naive exposed faces for accurate comparison
    let mut naive_quads = 0usize;
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                if section[voxel_index(x, y, z)] == 0 {
                    continue;
                }
                let neighbors: [(isize, isize, isize); 6] = [
                    (1, 0, 0),
                    (-1, 0, 0),
                    (0, 1, 0),
                    (0, -1, 0),
                    (0, 0, 1),
                    (0, 0, -1),
                ];
                for (dx, dy, dz) in neighbors {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    let nz = z as isize + dz;
                    let air = !(0..16).contains(&nx)
                        || !(0..16).contains(&ny)
                        || !(0..16).contains(&nz)
                        || section[voxel_index(nx as usize, ny as usize, nz as usize)] == 0;
                    if air {
                        naive_quads += 1;
                    }
                }
            }
        }
    }

    let mut quads = Vec::with_capacity(256);
    let mesh_iters = 200usize;
    let t0 = Instant::now();
    for _ in 0..mesh_iters {
        quads.clear();
        black_box(greedy_mesh_section(black_box(&section), &mut quads));
    }
    let mesh_elapsed = t0.elapsed().as_secs_f64().max(1e-9);
    let greedy_quads = quads.len();
    let quad_reduction_pct = if naive_quads > 0 {
        (1.0 - (greedy_quads as f64 / naive_quads as f64)) * 100.0
    } else {
        0.0
    };
    let greedy_us_per_section = (mesh_elapsed * 1_000_000.0) / mesh_iters as f64;

    // 2. Spherical Fog + Frustum Culling benchmark (4096 sections x 200 frames)
    let n_chunks = 4096usize;
    let mut xs = Vec::with_capacity(n_chunks);
    let mut ys = Vec::with_capacity(n_chunks);
    let mut zs = Vec::with_capacity(n_chunks);
    for i in 0..n_chunks {
        xs.push(((i & 31) as f32 - 16.0) * 16.0);
        ys.push((((i >> 5) & 7) as f32 - 4.0) * 16.0);
        zs.push(((i >> 8) as f32 - 8.0) * 16.0);
    }
    let mut vis = vec![0u8; n_chunks];
    let s = 0.004_f32;
    let mvp: [f32; 16] = [
        s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let frustum = Frustum::from_mvp_col_major(&mvp);

    let cull_iters = 200usize;
    let t1 = Instant::now();
    for _ in 0..cull_iters {
        black_box(
            frustum
                .cull_sections_sphere_frustum(0.0, 0.0, 0.0, 192.0, &xs, &ys, &zs, 16.0, &mut vis),
        );
    }
    let cull_elapsed = t1.elapsed().as_secs_f64().max(1e-9);
    let frustum_fog_mchunks_per_sec = ((n_chunks * cull_iters) as f64 / cull_elapsed) / 1_000_000.0;

    // 3. 3D Amanatides–Woo DDA Occlusion benchmark
    let bitset = pack_opaque_bitset(&section);
    let dda_iters = 50_000usize;
    let t2 = Instant::now();
    let mut occluded_hits = 0usize;
    for i in 0..dda_iters {
        let z = ((i & 15) as f32) + 0.5;
        let hit = is_ray_occluded(black_box(&bitset), [1.5, 12.5, z], [14.5, 2.5, 15.5 - z]);
        occluded_hits += usize::from(hit);
    }
    black_box(occluded_hits);
    let dda_elapsed = t2.elapsed().as_secs_f64().max(1e-9);
    let dda_mrays_per_sec = (dda_iters as f64 / dda_elapsed) / 1_000_000.0;

    // 4. Bit-Packed Palette Pack+Unpack benchmark
    let mut packed = vec![0u64; packed_word_count(5)];
    let mut unpacked = [0u16; SECTION_VOLUME];
    let pal_iters = 2000usize;
    let t3 = Instant::now();
    for _ in 0..pal_iters {
        black_box(pack_palette_indices(black_box(&section), 5, &mut packed));
        black_box(unpack_palette_indices(&packed, 5, &mut unpacked));
    }
    let pal_elapsed = t3.elapsed().as_secs_f64().max(1e-9);
    let palette_sections_per_sec = pal_iters as f64 / pal_elapsed;

    NativeBenchmarkReport {
        naive_quads,
        greedy_quads,
        quad_reduction_pct,
        greedy_us_per_section,
        frustum_fog_mchunks_per_sec,
        dda_mrays_per_sec,
        palette_sections_per_sec,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_benchmark_reports_major_quad_reduction() {
        let rep = run_self_benchmark();
        assert!(rep.greedy_quads < rep.naive_quads);
        assert!(rep.quad_reduction_pct > 75.0);
        assert!(rep.frustum_fog_mchunks_per_sec > 0.0);
        assert!(rep.dda_mrays_per_sec > 0.0);
    }
}
