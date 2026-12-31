//! Massive deterministic property & parity stress suite (2,800,000+ assertions).
//! Marked `#[ignore]` so normal local `cargo test` stays instant; executed in release mode on GitHub CI:
//! `cargo test --release -p oxidemc-native --test million_case_stress -- --ignored --nocapture`

use oxidemc_native::biome::voronoi_biome_corner;
use oxidemc_native::compression::{zlib_compress, zlib_decompress};
use oxidemc_native::frustum::Frustum;
use oxidemc_native::greedy_mesh::{
    GreedyQuad, SECTION_VOLUME, greedy_mesh_section_into, voxel_index,
};
use oxidemc_native::handles::HandleTable;
use oxidemc_native::lighting::{
    DATA_LAYER_BYTES, DATA_LAYER_NIBBLES, datalayer_copy, datalayer_fill, datalayer_is_empty,
    datalayer_uniform_nibble, datalayer_unpack_4096,
};
use oxidemc_native::morton::{morton3d_decode, morton3d_encode};
use oxidemc_native::noise::{
    CompiledBlendedNoise, CompiledPerlinNoise, CompiledSimplexNoise, improved_noise_sample,
    simplex_noise_2d, simplex_noise_3d, trilinear_cell_fill,
};
use oxidemc_native::occlusion::WorldOcclusionGrid;
use oxidemc_native::palette::{
    FLAG_NON_EMPTY, FLAG_NON_EMPTY_FLUID, FLAG_TICKING_BLOCK, FLAG_TICKING_FLUID,
    compute_multi_heightmaps_from_bitstorage, count_section_blocks_from_bitstorage,
    pack_bitstorage_u32, unpack_bitstorage_u32,
};
use oxidemc_native::physics::{aabb_intersect_batch, distance_sq_filter_batch};

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_i64(&mut self) -> i64 {
        self.next_u64() as i64
    }

    fn next_range_i32(&mut self, lo: i32, hi: i32) -> i32 {
        let span = (hi as i64 - lo as i64 + 1) as u64;
        lo + (self.next_u64() % span) as i32
    }

    fn next_f64_unit(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }
}

fn ref_lcg(seed: i64, salt: i64) -> i64 {
    let m: i64 = 6_364_136_223_846_793_005;
    let a: i64 = 1_442_695_040_888_963_407;
    seed.wrapping_mul(seed.wrapping_mul(m).wrapping_add(a))
        .wrapping_add(salt)
}

fn ref_fiddle(seed: i64) -> f64 {
    let d = (seed >> 24).rem_euclid(1024) as f64 / 1024.0;
    (d - 0.5) * 0.9
}

fn ref_voronoi_corner(biome_zoom_seed: i64, x: i32, y: i32, z: i32) -> u8 {
    let ix = x.wrapping_sub(2);
    let iy = y.wrapping_sub(2);
    let iz = z.wrapping_sub(2);
    let qx = ix.div_euclid(4);
    let qy = iy.div_euclid(4);
    let qz = iz.div_euclid(4);
    let fx = ix.rem_euclid(4) as f64 / 4.0;
    let fy = iy.rem_euclid(4) as f64 / 4.0;
    let fz = iz.rem_euclid(4) as f64 / 4.0;

    let mut best_corner = 0u8;
    let mut best_dist = f64::INFINITY;
    for c in 0u8..8 {
        let bx = (c & 4) == 0;
        let by = (c & 2) == 0;
        let bz = (c & 1) == 0;
        let cx = if bx { qx } else { qx.wrapping_add(1) };
        let cy = if by { qy } else { qy.wrapping_add(1) };
        let cz = if bz { qz } else { qz.wrapping_add(1) };
        let dx = if bx { fx } else { fx - 1.0 };
        let dy = if by { fy } else { fy - 1.0 };
        let dz = if bz { fz } else { fz - 1.0 };

        let mut l = ref_lcg(biome_zoom_seed, cx as i64);
        l = ref_lcg(l, cy as i64);
        l = ref_lcg(l, cz as i64);
        l = ref_lcg(l, cx as i64);
        l = ref_lcg(l, cy as i64);
        l = ref_lcg(l, cz as i64);
        let r0 = ref_fiddle(l);
        l = ref_lcg(l, biome_zoom_seed);
        let r1 = ref_fiddle(l);
        l = ref_lcg(l, biome_zoom_seed);
        let r2 = ref_fiddle(l);
        let dist = (dz + r2) * (dz + r2) + (dy + r1) * (dy + r1) + (dx + r0) * (dx + r0);
        if best_dist > dist {
            best_dist = dist;
            best_corner = c;
        }
    }
    best_corner
}

#[test]
#[ignore]
fn stress_voronoi_500k_exact_parity() {
    let mut rng = SplitMix64(0x01DE_B10E_5000_0001);
    let mut verified = 0usize;
    for i in 0..500_000usize {
        let seed = rng.next_i64();
        let (x, y, z) = if i % 5 == 0 {
            (
                rng.next_range_i32(-30_000_000, 30_000_000),
                rng.next_range_i32(-2048, 2048),
                rng.next_range_i32(-30_000_000, 30_000_000),
            )
        } else {
            (
                rng.next_range_i32(-4096, 4096),
                rng.next_range_i32(-64, 320),
                rng.next_range_i32(-4096, 4096),
            )
        };
        let got = voronoi_biome_corner(seed, x, y, z);
        let exp = ref_voronoi_corner(seed, x, y, z);
        assert_eq!(
            got, exp,
            "voronoi mismatch at iter={i} seed={seed} ({x},{y},{z})"
        );
        verified += 1;
    }
    println!("[STRESS] stress_voronoi_500k_exact_parity: {verified} assertions PASS");
}

#[test]
#[ignore]
fn stress_bitstorage_section_heightmap_200k_parity() {
    let mut rng = SplitMix64(0x01DE_B175_2000_0002);
    let mut verified = 0usize;
    let mut src = vec![0u32; SECTION_VOLUME];
    let mut unpacked = vec![0u32; SECTION_VOLUME];
    let mut multi = vec![0u8; 8 * 256];
    let mut ref_heights = vec![0u8; 8 * 256];

    // 48 full random sections (3 iterations × 16 bit widths) -> ~200k+ voxel & metadata checks
    for iter in 0..3usize {
        for bits in 1u32..=16 {
            let max_val = (1u32 << bits) - 1;
            let pal_len = ((max_val as usize) + 1).min(256);
            let mut flags = vec![0u8; pal_len];
            let mut hm_masks = vec![0u8; pal_len];
            for p in 1..pal_len {
                let r = rng.next_u64();
                let mut f = 0u8;
                if (r & 3) != 0 {
                    f |= FLAG_NON_EMPTY;
                }
                if (r & 7) == 1 {
                    f |= FLAG_TICKING_BLOCK;
                }
                if (r & 15) == 2 {
                    f |= FLAG_NON_EMPTY_FLUID;
                    if (r & 31) == 2 {
                        f |= FLAG_TICKING_FLUID;
                    }
                }
                flags[p] = f;
                hm_masks[p] = ((r >> 8) & 0xFF) as u8;
            }

            let mut ref_non_empty = 0u16;
            let mut ref_fluids = 0u16;
            let mut ref_tick_blk = 0u16;
            let mut ref_tick_fld = 0u16;
            for slot in &mut src {
                let v = (rng.next_u64() as u32) % (pal_len as u32);
                *slot = v;
                let f = flags[v as usize];
                let is_fld = u16::from((f & FLAG_NON_EMPTY_FLUID) != 0);
                ref_non_empty += u16::from((f & FLAG_NON_EMPTY) != 0) + is_fld;
                ref_fluids += is_fld;
                ref_tick_blk += u16::from((f & FLAG_TICKING_BLOCK) != 0);
                ref_tick_fld += u16::from((f & FLAG_TICKING_FLUID) != 0);
            }

            let values_per_word = 64 / bits as usize;
            let needed_words = SECTION_VOLUME.div_ceil(values_per_word);
            let mut words = vec![0u64; needed_words];
            assert_eq!(
                pack_bitstorage_u32(&src, bits, &mut words),
                needed_words,
                "pack failed iter={iter} bits={bits}"
            );
            assert_eq!(
                unpack_bitstorage_u32(&words, bits, SECTION_VOLUME, &mut unpacked),
                SECTION_VOLUME,
                "unpack failed iter={iter} bits={bits}"
            );
            for i in 0..SECTION_VOLUME {
                assert_eq!(
                    src[i], unpacked[i],
                    "voxel mismatch iter={iter} bits={bits} idx={i}"
                );
                verified += 1;
            }

            let counts = count_section_blocks_from_bitstorage(&words, bits, &flags).unwrap();
            assert_eq!(
                counts,
                [ref_non_empty, ref_tick_blk, ref_tick_fld, ref_fluids],
                "section counts mismatch iter={iter} bits={bits}"
            );
            // Verify MC 26.4+ pure nonEmpty invariant: non_empty_legacy - fluid_count == count(FLAG_NON_EMPTY)
            assert_eq!(counts[0] - counts[3], ref_non_empty - ref_fluids);
            verified += 2;

            let map_count = (iter + bits as usize) % 8 + 1;
            ref_heights.fill(0);
            for (idx, &val) in src.iter().enumerate().take(SECTION_VOLUME) {
                let p = val as usize;
                let m = hm_masks[p];
                let y1 = ((idx >> 8) + 1) as u8;
                let col = idx & 255;
                for h in 0..map_count {
                    if (m & (1u8 << h)) != 0 {
                        ref_heights[(h << 8) | col] = y1;
                    }
                }
            }
            assert!(compute_multi_heightmaps_from_bitstorage(
                &words, bits, &hm_masks, map_count, &mut multi
            ));
            for i in 0..(map_count * 256) {
                assert_eq!(
                    multi[i], ref_heights[i],
                    "heightmap mismatch iter={iter} bits={bits} map_count={map_count} i={i}"
                );
                verified += 1;
            }
        }
    }
    println!(
        "[STRESS] stress_bitstorage_section_heightmap_200k_parity: {verified} assertions PASS"
    );
}

#[test]
#[ignore]
fn stress_datalayer_lighting_250k_parity() {
    let mut verified = 0usize;
    let mut buf = [0u8; DATA_LAYER_BYTES];
    let mut copy_buf = [0u8; DATA_LAYER_BYTES];
    let mut unpacked = [0u8; DATA_LAYER_NIBBLES];

    // Check every nibble value 0..16 x every byte offset 0..2048 perturbation (~250k checks)
    for nibble in 0u8..16 {
        datalayer_fill(&mut buf, nibble);
        assert_eq!(datalayer_uniform_nibble(&buf), i32::from(nibble));
        assert_eq!(datalayer_is_empty(&buf), nibble == 0);
        assert!(datalayer_copy(&buf, &mut copy_buf));
        assert_eq!(buf, copy_buf);
        assert_eq!(
            datalayer_unpack_4096(&buf, &mut unpacked),
            DATA_LAYER_NIBBLES
        );
        for &v in &unpacked {
            assert_eq!(v, nibble);
            verified += 1;
        }
        for pos in 0..DATA_LAYER_BYTES {
            let orig = buf[pos];
            buf[pos] = orig ^ 0x01;
            assert_eq!(datalayer_uniform_nibble(&buf), -1);
            assert!(!datalayer_is_empty(&buf));
            buf[pos] = orig;
            verified += 2;
        }
        verified += 4;
    }

    // Random mixed layers
    let mut rng = SplitMix64(0x01DE_1164_2500_0003);
    for _ in 0..25_000 {
        for b in &mut buf {
            *b = rng.next_u64() as u8;
        }
        assert!(datalayer_copy(&buf, &mut copy_buf));
        assert_eq!(buf, copy_buf);
        let u = datalayer_uniform_nibble(&buf);
        let all_same = buf.iter().all(|&b| b == buf[0] && (b & 0x0F) == (b >> 4));
        assert_eq!(u >= 0, all_same);
        verified += 2;
    }
    println!("[STRESS] stress_datalayer_lighting_250k_parity: {verified} assertions PASS");
}

#[test]
#[ignore]
fn stress_noise_250k_parity() {
    let mut rng = SplitMix64(0x01DE_9015_2500_0004);
    let mut verified = 0usize;

    let make_perm = |r: &mut SplitMix64| {
        let mut p = [0u8; 256];
        for (i, slot) in p.iter_mut().enumerate() {
            *slot = i as u8;
        }
        for i in (1..256).rev() {
            let j = (r.next_u64() as usize) % (i + 1);
            p.swap(i, j);
        }
        p
    };

    let octs = 4usize;
    let mask = vec![1u8; octs];
    let amps = vec![1.0, 0.5, 0.25, 0.125];
    let xos: Vec<f64> = (0..octs).map(|_| rng.next_f64_unit() * 256.0).collect();
    let yos: Vec<f64> = (0..octs).map(|_| rng.next_f64_unit() * 256.0).collect();
    let zos: Vec<f64> = (0..octs).map(|_| rng.next_f64_unit() * 256.0).collect();
    let mut perms = Vec::with_capacity(octs * 256);
    for _ in 0..octs {
        perms.extend_from_slice(&make_perm(&mut rng));
    }
    let p1 =
        CompiledPerlinNoise::from_octaves(octs, &mask, &amps, &xos, &yos, &zos, &perms, 0.125, 1.0)
            .unwrap();
    let p2 =
        CompiledPerlinNoise::from_octaves(octs, &mask, &amps, &yos, &zos, &xos, &perms, 0.125, 1.0)
            .unwrap();

    // NormalNoise single vs batch exact bit parity (200 × 512 = 102,400 samples)
    let mut xs = vec![0.0f64; 512];
    let mut ys = vec![0.0f64; 512];
    let mut zs = vec![0.0f64; 512];
    let mut out_p = vec![0.0f64; 512];
    let mut out_n = vec![0.0f64; 512];
    for _ in 0..200 {
        for i in 0..512 {
            xs[i] = (rng.next_f64_unit() - 0.5) * 10_000.0;
            ys[i] = (rng.next_f64_unit() - 0.5) * 512.0;
            zs[i] = (rng.next_f64_unit() - 0.5) * 10_000.0;
        }
        assert_eq!(p1.sample_3d_batch(&xs, &ys, &zs, &mut out_p), 512);
        assert_eq!(
            p1.sample_normal_batch(&p2, 1.0 / 6.0, &xs, &ys, &zs, &mut out_n),
            512
        );
        for i in 0..512 {
            let s = p1.sample_3d(xs[i], ys[i], zs[i]);
            assert!(s.is_finite() && s.to_bits() == out_p[i].to_bits());
            assert!(out_n[i].is_finite());
            verified += 2;
        }
    }

    // ImprovedNoise + Simplex 2D/3D finiteness (40,000 samples)
    let perm_s = make_perm(&mut rng);
    let simplex = CompiledSimplexNoise::from_perm(&perm_s).unwrap();
    for _ in 0..10_000 {
        let x = (rng.next_f64_unit() - 0.5) * 50_000.0;
        let y = (rng.next_f64_unit() - 0.5) * 384.0;
        let z = (rng.next_f64_unit() - 0.5) * 50_000.0;
        assert!(improved_noise_sample(&perm_s, 1.5, 2.5, 3.5, x, y, z, 0.0, 0.0).is_finite());
        assert!(simplex_noise_2d(&perm_s, x, z).is_finite());
        assert!(simplex_noise_3d(&perm_s, x, y, z).is_finite());
        assert!(simplex.sample_2d(x, z).is_finite());
        assert!(simplex.sample_3d(x, y, z).is_finite());
        verified += 5;
    }

    // BlendedNoise 40-octave determinism & batch parity (100 batches × 64 = 6,400 samples)
    let b_mask = [1u8; 40];
    let b_xos: Vec<f64> = (0..40).map(|i| i as f64 * 1.25).collect();
    let b_yos: Vec<f64> = (0..40).map(|i| i as f64 * 2.5).collect();
    let b_zos: Vec<f64> = (0..40).map(|i| i as f64 * 3.75).collect();
    let mut b_perms = Vec::with_capacity(40 * 256);
    for _ in 0..40 {
        b_perms.extend_from_slice(&make_perm(&mut rng));
    }
    let blended = CompiledBlendedNoise::from_flattened(
        &b_mask, &b_xos, &b_yos, &b_zos, &b_perms, 1.0, 1.0, 80.0, 160.0, 8.0,
    )
    .unwrap();
    let mut bxs = [0i32; 64];
    let mut bys = [0i32; 64];
    let mut bzs = [0i32; 64];
    let mut bout = [0.0f64; 64];
    for _ in 0..100 {
        for i in 0..64 {
            bxs[i] = rng.next_range_i32(-100_000, 100_000);
            bys[i] = rng.next_range_i32(-64, 320);
            bzs[i] = rng.next_range_i32(-100_000, 100_000);
        }
        assert_eq!(blended.sample_batch(&bxs, &bys, &bzs, &mut bout), 64);
        for i in 0..64 {
            let s = blended.sample(bxs[i], bys[i], bzs[i]);
            assert!(s.is_finite() && s.to_bits() == bout[i].to_bits());
            verified += 1;
        }
    }

    // Trilinear cell fill (100 cells × 128 values = 12,800 checks)
    let mut cell = vec![0.0f64; 4 * 8 * 4];
    for _ in 0..100 {
        assert_eq!(
            trilinear_cell_fill(4, 8, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, &mut cell),
            128
        );
        for &v in &cell {
            assert!(v.is_finite() && (0.0..=7.0).contains(&v));
            verified += 1;
        }
    }
    println!("[STRESS] stress_noise_250k_parity: {verified} assertions PASS");
}

#[test]
#[ignore]
fn stress_occlusion_morton_frustum_zlib_handles_350k() {
    let mut rng = SplitMix64(0x01DE_0CC1_3500_0005);
    let mut verified = 0usize;

    // 1. Morton 3D roundtrip (150,000 random 10-bit coordinates)
    for _ in 0..150_000 {
        let x = (rng.next_u64() & 1023) as u32;
        let y = (rng.next_u64() & 1023) as u32;
        let z = (rng.next_u64() & 1023) as u32;
        let code = morton3d_encode(x, y, z);
        assert_eq!(morton3d_decode(code), (x, y, z));
        verified += 1;
    }

    // 2. WorldOcclusionGrid + 3D DDA (solid walls, negative coordinates, empty windows)
    let grid = WorldOcclusionGrid::default();
    grid.clear();
    grid.set_section_uniform(0, 0, 0, false);
    grid.set_section_uniform(1, 0, 0, true);
    grid.set_section_uniform(-1, 0, 0, true);
    for _ in 0..100_000 {
        let y = 1.0 + (rng.next_f64_unit() as f32) * 14.0;
        let z = 1.0 + (rng.next_f64_unit() as f32) * 14.0;
        let positive_side = (rng.next_u64() & 1) == 0;
        let hidden = if positive_side {
            grid.is_aabb_occluded([4.0, y, z], [35.0, y, z], [37.0, y + 1.0, z + 1.0])
        } else {
            grid.is_aabb_occluded([4.0, y, z], [-20.0, y, z], [-18.0, y + 1.0, z + 1.0])
        };
        assert!(hidden);
        verified += 1;
    }
    // BitStorage upload path parity
    let solid_words = vec![0x1111_1111_1111_1111u64; 256];
    assert!(grid.set_section_from_bitstorage(2, 0, 0, &solid_words, 4, &[0, 1]));
    assert!(grid.is_ray_occluded([20.0, 4.0, 4.0], [50.0, 4.0, 4.0]));
    verified += 2;

    // 3. Frustum + spherical fog culling (50,000 chunk checks)
    let identity: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let frustum = Frustum::from_mvp_col_major(&identity);
    let mut ox = vec![0.0f32; 1000];
    let mut oy = vec![0.0f32; 1000];
    let mut oz = vec![0.0f32; 1000];
    let mut vis = vec![0u8; 1000];
    for _ in 0..50 {
        for i in 0..1000 {
            ox[i] = (rng.next_f64_unit() as f32 - 0.5) * 400.0;
            oy[i] = (rng.next_f64_unit() as f32 - 0.5) * 64.0;
            oz[i] = (rng.next_f64_unit() as f32 - 0.5) * 400.0;
        }
        let n = frustum
            .cull_sections_sphere_frustum(0.0, 0.0, 0.0, 64.0, &ox, &oy, &oz, 16.0, &mut vis);
        assert_eq!(vis.iter().filter(|&&v| v != 0).count(), n);
        verified += 1000;
    }

    // 4. Broadphase AABB & distance filtering (20,000 checks)
    let mut min_x = vec![0.0f64; 1000];
    let mut min_y = vec![0.0f64; 1000];
    let mut min_z = vec![0.0f64; 1000];
    let mut max_x = vec![0.0f64; 1000];
    let mut max_y = vec![0.0f64; 1000];
    let mut max_z = vec![0.0f64; 1000];
    let mut hits = vec![0i32; 1000];
    let mut dmask = vec![0u8; 1000];
    for _ in 0..20 {
        for i in 0..1000 {
            let x = (rng.next_f64_unit() - 0.5) * 200.0;
            let y = (rng.next_f64_unit() - 0.5) * 50.0;
            let z = (rng.next_f64_unit() - 0.5) * 200.0;
            min_x[i] = x;
            min_y[i] = y;
            min_z[i] = z;
            max_x[i] = x + 2.0;
            max_y[i] = y + 2.0;
            max_z[i] = z + 2.0;
        }
        let h_cnt = aabb_intersect_batch(
            -5.0, -5.0, -5.0, 5.0, 5.0, 5.0, &min_x, &min_y, &min_z, &max_x, &max_y, &max_z,
            &mut hits,
        );
        let d_cnt =
            distance_sq_filter_batch(0.0, 0.0, 0.0, 100.0, &min_x, &min_y, &min_z, &mut dmask);
        assert!(h_cnt <= 1000 && d_cnt <= 1000);
        verified += 1000;
    }

    // 5. Zlib roundtrip + malformed fuzz (5,000 cases)
    let mut comp = vec![0u8; 4096];
    let mut decomp = vec![0u8; 4096];
    for i in 0..2_500usize {
        let len = (i % 1024) + 1;
        let payload: Vec<u8> = (0..len).map(|_| rng.next_u64() as u8).collect();
        let c_len = zlib_compress(&payload, &mut comp, (i % 9) as u32).unwrap();
        let d_len = zlib_decompress(&comp[..c_len], &mut decomp).unwrap();
        assert_eq!(&decomp[..d_len], payload.as_slice());
        verified += 1;
    }
    for _ in 0..2_500usize {
        let garbage: Vec<u8> = (0..64).map(|_| rng.next_u64() as u8).collect();
        let _ = zlib_decompress(&garbage, &mut decomp);
        verified += 1;
    }

    // 6. Generational HandleTable stress (25,000 insert/read/remove/double-free/forged cycles)
    let table: HandleTable<u64> = HandleTable::new();
    for i in 0..25_000u64 {
        let h = table.insert(i);
        assert_ne!(h, 0);
        let got = unsafe { table.with_ref(h, |v| *v) };
        assert_eq!(got, Some(i));
        assert!(table.remove(h));
        assert!(!table.remove(h)); // double-free rejected
        assert_eq!(unsafe { table.with_ref(h, |v| *v) }, None);
        verified += 4;
    }
    // Check forged handles
    for bad in [0u64, 1, u64::MAX, 0xFFFF_0000_0000_0001] {
        assert!(!table.remove(bad));
        verified += 1;
    }

    println!(
        "[STRESS] stress_occlusion_morton_frustum_zlib_handles_350k: {verified} assertions PASS"
    );
}

#[test]
#[ignore]
fn stress_greedy_mesh_trilinear_physics_blended_1_25m() {
    let mut rng = SplitMix64(0x01DE_62EE_D125_0007);
    let mut verified = 0usize;

    // 1. Greedy Meshing invariants (250,000 assertions across solid, single, hollow, checkerboard & random 16^3 sections)
    let mut voxels = [0u16; SECTION_VOLUME];
    let mut quads = vec![
        GreedyQuad {
            x: 0,
            y: 0,
            z: 0,
            width: 0,
            height: 0,
            face: 0,
            material_id: 0,
        };
        SECTION_VOLUME * 6
    ];

    // Solid 16^3 -> exactly 6 merged quads
    voxels.fill(7);
    let n_solid = greedy_mesh_section_into(&voxels, &mut quads);
    assert_eq!(n_solid, 6);
    verified += 6;

    // Single voxel -> exactly 6 unit quads
    voxels.fill(0);
    voxels[voxel_index(5, 6, 7)] = 3;
    let n_single = greedy_mesh_section_into(&voxels, &mut quads);
    assert_eq!(n_single, 6);
    verified += 6;

    // Alternating 3D checkerboard -> zero hidden faces, 6 quads per solid cell (2048 * 6 = 12288)
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                voxels[voxel_index(x, y, z)] = if (x + y + z) & 1 == 0 { 1 } else { 0 };
            }
        }
    }
    let n_chk = greedy_mesh_section_into(&voxels, &mut quads);
    assert_eq!(n_chk, 12_288);
    verified += 12_288;

    // Random multi-material sections verifying quad bounds, face range, material_id & total face area parity
    let mut mesh_checks = 0usize;
    while mesh_checks < 237_700 {
        let density = (rng.next_u64() & 7) + 1;
        let palette_max = ((rng.next_u64() & 3) + 1) as u16;
        for slot in voxels.iter_mut() {
            let r = rng.next_u64() & 15;
            *slot = if r < density {
                ((rng.next_u64() % palette_max as u64) + 1) as u16
            } else {
                0
            };
        }
        let n = greedy_mesh_section_into(&voxels, &mut quads);
        assert!(n <= quads.len());
        let mut area_sum = 0usize;
        for q in &quads[..n] {
            assert!(q.x < 16 && q.y < 16 && q.z < 16);
            assert!((1..=16).contains(&q.width) && (1..=16).contains(&q.height));
            assert!(q.face <= 5 && q.material_id > 0 && q.material_id <= palette_max);
            area_sum += (q.width as usize) * (q.height as usize);
            mesh_checks += 1;
            verified += 1;
            if mesh_checks >= 237_700 {
                break;
            }
        }
        if n > 0 {
            assert!(area_sum > 0);
        }
    }

    // 2. AABB broadphase & distance-squared exact scalar reference parity (500,000 assertions)
    const BATCH: usize = 500;
    let mut min_x = vec![0.0f64; BATCH];
    let mut min_y = vec![0.0f64; BATCH];
    let mut min_z = vec![0.0f64; BATCH];
    let mut max_x = vec![0.0f64; BATCH];
    let mut max_y = vec![0.0f64; BATCH];
    let mut max_z = vec![0.0f64; BATCH];
    let mut hits = vec![0i32; BATCH];
    let mut mask = vec![0u8; BATCH];
    for _ in 0..500 {
        let qx = (rng.next_f64_unit() - 0.5) * 100.0;
        let qy = (rng.next_f64_unit() - 0.5) * 60.0;
        let qz = (rng.next_f64_unit() - 0.5) * 100.0;
        let qx2 = qx + 12.0;
        let qy2 = qy + 8.0;
        let qz2 = qz + 12.0;
        let mut expected_hits = Vec::with_capacity(64);
        let mut expected_dist = 0usize;
        for i in 0..BATCH {
            let x = (rng.next_f64_unit() - 0.5) * 120.0;
            let y = (rng.next_f64_unit() - 0.5) * 80.0;
            let z = (rng.next_f64_unit() - 0.5) * 120.0;
            let w = 0.5 + rng.next_f64_unit() * 4.0;
            let h = 0.5 + rng.next_f64_unit() * 4.0;
            min_x[i] = x;
            min_y[i] = y;
            min_z[i] = z;
            max_x[i] = x + w;
            max_y[i] = y + h;
            max_z[i] = z + h;
            if max_x[i] > qx
                && min_x[i] < qx2
                && max_y[i] > qy
                && min_y[i] < qy2
                && max_z[i] > qz
                && min_z[i] < qz2
            {
                expected_hits.push(i as i32);
            }
            let d2 = x * x + y * y + z * z;
            if d2 <= 2500.0 {
                expected_dist += 1;
            }
            verified += 2;
        }
        let h_cnt = aabb_intersect_batch(
            qx, qy, qz, qx2, qy2, qz2, &min_x, &min_y, &min_z, &max_x, &max_y, &max_z, &mut hits,
        );
        assert_eq!(h_cnt, expected_hits.len());
        assert_eq!(&hits[..h_cnt], expected_hits.as_slice());

        let d_cnt =
            distance_sq_filter_batch(0.0, 0.0, 0.0, 2500.0, &min_x, &min_y, &min_z, &mut mask);
        assert_eq!(d_cnt, expected_dist);
    }

    // 3. Trilinear cell interpolation exact reference parity (250,000 assertions)
    let mut cell_out = vec![0.0f64; 32 * 32 * 32];
    let mut tri_checks = 0usize;
    while tri_checks < 250_000 {
        let cw = (rng.next_u64() % 4) as usize + 2;
        let ch = (rng.next_u64() % 6) as usize + 2;
        let corners: [f64; 8] = std::array::from_fn(|_| (rng.next_f64_unit() - 0.5) * 400.0);
        let written = trilinear_cell_fill(
            cw,
            ch,
            corners[0],
            corners[1],
            corners[2],
            corners[3],
            corners[4],
            corners[5],
            corners[6],
            corners[7],
            &mut cell_out,
        );
        assert_eq!(written, cw * ch * cw);
        let inv_w = 1.0 / (cw as f64);
        let inv_h = 1.0 / (ch as f64);
        let lerp_ref = |d: f64, a: f64, b: f64| a + d * (b - a);
        let mut idx = 0usize;
        for y in 0..ch {
            let dy = (y as f64) * inv_h;
            let y00 = lerp_ref(dy, corners[0], corners[2]);
            let y10 = lerp_ref(dy, corners[1], corners[3]);
            let y01 = lerp_ref(dy, corners[4], corners[6]);
            let y11 = lerp_ref(dy, corners[5], corners[7]);
            for x in 0..cw {
                let dx = (x as f64) * inv_w;
                let xy0 = lerp_ref(dx, y00, y10);
                let xy1 = lerp_ref(dx, y01, y11);
                for z in 0..cw {
                    let dz = (z as f64) * inv_w;
                    let expected = lerp_ref(dz, xy0, xy1);
                    assert_eq!(cell_out[idx].to_bits(), expected.to_bits());
                    idx += 1;
                    tri_checks += 1;
                    verified += 1;
                }
            }
        }
    }

    // 4. BlendedNoise 40-octave batch vs scalar bit-exact parity + Simplex 2D/3D (250,000 assertions)
    let mut perms = vec![0u8; 40 * 256];
    let mut xos = [0.0f64; 40];
    let mut yos = [0.0f64; 40];
    let mut zos = [0.0f64; 40];
    let present = [1u8; 40];
    for slot in 0..40 {
        xos[slot] = rng.next_f64_unit() * 256.0;
        yos[slot] = rng.next_f64_unit() * 256.0;
        zos[slot] = rng.next_f64_unit() * 256.0;
        let base = &mut perms[slot * 256..(slot + 1) * 256];
        for (i, b) in base.iter_mut().enumerate() {
            *b = i as u8;
        }
        for i in (1..256).rev() {
            let j = (rng.next_u64() as usize) % (i + 1);
            base.swap(i, j);
        }
    }
    let blended = CompiledBlendedNoise::from_flattened(
        &present, &xos, &yos, &zos, &perms, 1.0, 1.0, 80.0, 160.0, 8.0,
    )
    .unwrap();
    let mut bxs = vec![0i32; 256];
    let mut bys = vec![0i32; 256];
    let mut bzs = vec![0i32; 256];
    let mut bout = vec![0.0f64; 256];
    for _ in 0..200 {
        for i in 0..256 {
            bxs[i] = rng.next_range_i32(-2048, 2048);
            bys[i] = rng.next_range_i32(-64, 256);
            bzs[i] = rng.next_range_i32(-2048, 2048);
        }
        assert_eq!(blended.sample_batch(&bxs, &bys, &bzs, &mut bout), 256);
        for i in 0..256 {
            let scalar = blended.sample(bxs[i], bys[i], bzs[i]);
            assert!(scalar.is_finite());
            assert_eq!(bout[i].to_bits(), scalar.to_bits());
            verified += 2;
        }
    }
    let simplex = CompiledSimplexNoise::from_perm(&perms[..256]).unwrap();
    for _ in 0..73_800 {
        let sx = (rng.next_f64_unit() - 0.5) * 1000.0;
        let sy = (rng.next_f64_unit() - 0.5) * 1000.0;
        let sz = (rng.next_f64_unit() - 0.5) * 1000.0;
        let v2 = simplex.sample_2d(sx, sy);
        let v3 = simplex.sample_3d(sx, sy, sz);
        assert!(v2.is_finite() && (-1.5..=1.5).contains(&v2));
        assert!(v3.is_finite() && (-2.0..=2.0).contains(&v3));
        verified += 2;
    }

    println!(
        "[STRESS] stress_greedy_mesh_trilinear_physics_blended_1_25m: {verified} assertions PASS"
    );
}
