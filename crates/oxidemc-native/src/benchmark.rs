//! Deterministic Micro-Benchmark Suite for `oxidemc-native` Kernels.
//!
//! Runs directly on the user's host CPU so OxideMC UI can report real measured numbers for:
//! - 3D Greedy Meshing quad reduction & throughput
//! - Spherical Fog + Frustum batch culling throughput
//! - Amanatides–Woo 3D Voxel DDA ray occlusion speed
//! - Bit-packed palette compression bandwidth

use crate::biome::voronoi_biome_corner;
use crate::compression::{zlib_compress, zlib_decompress};
use crate::frustum::Frustum;
use crate::greedy_mesh::{SECTION_VOLUME, greedy_mesh_section, voxel_index};
use crate::lighting::{
    DATA_LAYER_BYTES, datalayer_fill, datalayer_is_empty, datalayer_uniform_nibble,
};
use crate::noise::{CompiledBlendedNoise, CompiledPerlinNoise};
use crate::occlusion::{is_ray_occluded, pack_opaque_bitset};
use crate::palette::{
    FLAG_NON_EMPTY, FLAG_TICKING_BLOCK, count_section_blocks_from_bitstorage, pack_bitstorage_u32,
    pack_palette_indices, packed_word_count, unpack_bitstorage_u32, unpack_palette_indices,
};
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
    pub bitstorage_unpack_ksections_per_sec: f64,
    pub perlin_msamples_per_sec: f64,
    pub blended_noise_ksamples_per_sec: f64,
    pub voronoi_biome_msamples_per_sec: f64,
    pub section_scan_ksections_per_sec: f64,
    pub datalayer_mlayers_per_sec: f64,
    pub zlib_mb_per_sec: f64,
}

impl NativeBenchmarkReport {
    pub fn summary_line(&self) -> String {
        format!(
            "Greedy Mesh: {}→{} quads (-{:.1}%, {:.1} µs) • Frustum+Fog: {:.1}M/s • 3D DDA: {:.1}M rays/s • BitStorage: {:.0}k/s • SectionScan: {:.0}k/s • LightLayer: {:.1}M/s • Zlib: {:.0} MB/s • Perlin: {:.1}M/s • Blended40: {:.0}k/s • Voronoi: {:.1}M/s",
            self.naive_quads,
            self.greedy_quads,
            self.quad_reduction_pct,
            self.greedy_us_per_section,
            self.frustum_fog_mchunks_per_sec,
            self.dda_mrays_per_sec,
            self.bitstorage_unpack_ksections_per_sec,
            self.section_scan_ksections_per_sec,
            self.datalayer_mlayers_per_sec,
            self.zlib_mb_per_sec,
            self.perlin_msamples_per_sec,
            self.blended_noise_ksamples_per_sec,
            self.voronoi_biome_msamples_per_sec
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

    // 5. ABI v3 Zero-Copy SimpleBitStorage.unpack(int[4096]) benchmark (5-bit section)
    let src_u32: Vec<u32> = section.iter().map(|&v| v as u32).collect();
    let mut words_u32 = vec![0u64; SECTION_VOLUME.div_ceil(64 / 5)];
    pack_bitstorage_u32(&src_u32, 5, &mut words_u32);
    let mut dst_u32 = vec![0u32; SECTION_VOLUME];
    let bs_iters = 4000usize;
    let t4 = Instant::now();
    for _ in 0..bs_iters {
        black_box(unpack_bitstorage_u32(
            black_box(&words_u32),
            5,
            SECTION_VOLUME,
            &mut dst_u32,
        ));
    }
    let bs_elapsed = t4.elapsed().as_secs_f64().max(1e-9);
    let bitstorage_unpack_ksections_per_sec = (bs_iters as f64 / bs_elapsed) / 1000.0;

    // 6. ABI v3 Multi-Octave 3D Perlin Noise benchmark (4 octaves)
    let mut perms = vec![0u8; 4 * 256];
    for (i, slot) in perms.iter_mut().enumerate() {
        *slot = ((i * 53 + 17) & 255) as u8;
    }
    let perlin = CompiledPerlinNoise::from_octaves(
        4,
        &[1, 1, 1, 1],
        &[1.0, 0.5, 0.25, 0.125],
        &[11.3, 47.2, 83.9, 129.4],
        &[5.1, 22.8, 61.4, 99.7],
        &[19.6, 38.1, 77.5, 141.2],
        &perms,
        0.125,
        0.5,
    )
    .unwrap();
    let noise_iters = 40_000usize;
    let t5 = Instant::now();
    let mut acc = 0.0f64;
    for i in 0..noise_iters {
        let v = i as f64 * 0.37;
        acc += perlin.sample_3d(v, 64.0, -v * 0.5);
    }
    black_box(acc);
    let noise_elapsed = t5.elapsed().as_secs_f64().max(1e-9);
    let perlin_msamples_per_sec = (noise_iters as f64 / noise_elapsed) / 1_000_000.0;

    // 7. ABI v5 Fused 40-Octave BlendedNoise benchmark
    let bmask = [1u8; 40];
    let bxos = [12.5; 40];
    let byos = [24.5; 40];
    let bzos = [36.5; 40];
    let mut bperms = vec![0u8; 40 * 256];
    for (i, slot) in bperms.iter_mut().enumerate() {
        *slot = ((i * 37 + 19) & 255) as u8;
    }
    let blended = CompiledBlendedNoise::from_flattened(
        &bmask, &bxos, &byos, &bzos, &bperms, 684.412, 684.412, 80.0, 160.0, 8.0,
    )
    .unwrap();
    let blended_iters = 5_000usize;
    let t6 = Instant::now();
    let mut b_acc = 0.0f64;
    for i in 0..blended_iters {
        let p = i as i32;
        b_acc += blended.sample(p * 4, 64 + (p & 31), -p * 4);
    }
    black_box(b_acc);
    let blended_elapsed = t6.elapsed().as_secs_f64().max(1e-9);
    let blended_noise_ksamples_per_sec = (blended_iters as f64 / blended_elapsed) / 1_000.0;

    // 8. ABI v5 Voronoi Biome Zoom benchmark
    let voronoi_iters = 80_000usize;
    let t7 = Instant::now();
    let mut v_acc = 0u64;
    for i in 0..voronoi_iters {
        let p = i as i32;
        v_acc += voronoi_biome_corner(0x5A17_BEEF_CAFE_1234, p, 64, -p) as u64;
    }
    black_box(v_acc);
    let voronoi_elapsed = t7.elapsed().as_secs_f64().max(1e-9);
    let voronoi_biome_msamples_per_sec = (voronoi_iters as f64 / voronoi_elapsed) / 1_000_000.0;

    // 9. ABI v6 Direct BitStorage Chunk-Section Scan + Block Count benchmark
    let scan_flags = [
        0u8,
        FLAG_NON_EMPTY,
        FLAG_NON_EMPTY,
        FLAG_NON_EMPTY,
        FLAG_NON_EMPTY | FLAG_TICKING_BLOCK,
    ];
    let scan_iters = 4000usize;
    let t8 = Instant::now();
    let mut s_acc = 0u64;
    for _ in 0..scan_iters {
        if let Some(c) = count_section_blocks_from_bitstorage(black_box(&words_u32), 5, &scan_flags)
        {
            s_acc += c[0] as u64;
        }
    }
    black_box(s_acc);
    let scan_elapsed = t8.elapsed().as_secs_f64().max(1e-9);
    let section_scan_ksections_per_sec = (scan_iters as f64 / scan_elapsed) / 1000.0;

    // 10. ABI v8 SIMD 4-bit Chunk Lighting DataLayer benchmark (fill + uniform/empty check)
    let mut light_buf = [0u8; DATA_LAYER_BYTES];
    let light_iters = 50_000usize;
    let t9 = Instant::now();
    let mut l_acc = 0i64;
    for i in 0..light_iters {
        datalayer_fill(&mut light_buf, (i & 15) as u8);
        l_acc += i64::from(datalayer_uniform_nibble(black_box(&light_buf)));
        l_acc += i64::from(datalayer_is_empty(black_box(&light_buf)));
    }
    black_box(l_acc);
    let light_elapsed = t9.elapsed().as_secs_f64().max(1e-9);
    let datalayer_mlayers_per_sec = (light_iters as f64 / light_elapsed) / 1_000_000.0;

    // 11. ABI v7 Pure-Rust Zlib Chunk Packet Codec benchmark (8 KiB terrain payload)
    let mut raw_chunk = vec![0u8; 8192];
    for (i, b) in raw_chunk.iter_mut().enumerate() {
        *b = ((i / 12) & 63) as u8;
    }
    let mut z_comp = vec![0u8; 8192];
    let mut z_out = vec![0u8; 8192];
    let z_iters = 150usize;
    let t10 = Instant::now();
    let mut z_bytes = 0usize;
    for _ in 0..z_iters {
        if let Some(cn) = zlib_compress(black_box(&raw_chunk), &mut z_comp, 3)
            && let Some(dn) = zlib_decompress(&z_comp[..cn], &mut z_out)
        {
            z_bytes += dn;
        }
    }
    black_box(z_bytes);
    let z_elapsed = t10.elapsed().as_secs_f64().max(1e-9);
    let zlib_mb_per_sec = (z_bytes as f64 / (1024.0 * 1024.0)) / z_elapsed;

    NativeBenchmarkReport {
        naive_quads,
        greedy_quads,
        quad_reduction_pct,
        greedy_us_per_section,
        frustum_fog_mchunks_per_sec,
        dda_mrays_per_sec,
        palette_sections_per_sec,
        bitstorage_unpack_ksections_per_sec,
        perlin_msamples_per_sec,
        blended_noise_ksamples_per_sec,
        voronoi_biome_msamples_per_sec,
        section_scan_ksections_per_sec,
        datalayer_mlayers_per_sec,
        zlib_mb_per_sec,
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
        assert!(rep.bitstorage_unpack_ksections_per_sec > 0.0);
        assert!(rep.perlin_msamples_per_sec > 0.0);
        assert!(rep.blended_noise_ksamples_per_sec > 0.0);
        assert!(rep.voronoi_biome_msamples_per_sec > 0.0);
        assert!(rep.section_scan_ksections_per_sec > 0.0);
        assert!(rep.datalayer_mlayers_per_sec > 0.0);
        assert!(rep.zlib_mb_per_sec > 0.0);
    }
}
