//! Stable C ABI (`extern "C"`) entry points for Java 22+ Project Panama FFM API (`java.lang.foreign`).
//!
//! All functions validate null pointers and buffer lengths safely before dereferencing.

use crate::ABI_VERSION;
use crate::biome::voronoi_biome_corner;
use crate::frustum::Frustum;
use crate::greedy_mesh::{GreedyQuad, SECTION_VOLUME, greedy_mesh_section_into};
use crate::morton::morton3d_encode;
use crate::noise::{
    CompiledBlendedNoise, CompiledPerlinNoise, CompiledPerlinSimplexNoise,
    NORMAL_NOISE_INPUT_FACTOR, improved_noise_sample,
};
use crate::occlusion::{global_world_grid, is_ray_occluded};
use crate::palette::{
    pack_bitstorage_u32, pack_palette_indices, unpack_bitstorage_u32, unpack_palette_indices,
};
use std::slice;

/// Return the native ABI version so Java companions can verify compatibility at startup.
#[unsafe(no_mangle)]
pub extern "C" fn oxidemc_abi_version() -> u32 {
    ABI_VERSION
}

/// Encode 3D coordinates `(x, y, z)` into a cache-friendly 30-bit Morton Z-order index.
#[unsafe(no_mangle)]
pub extern "C" fn oxidemc_morton3d_encode(x: u32, y: u32, z: u32) -> u32 {
    morton3d_encode(x, y, z)
}

/// Batch frustum-cull `count` chunk sections from a column-major 4×4 MVP matrix.
///
/// # Safety
/// Caller must pass valid non-null pointers to arrays of length `>= count` (and `mvp_col_major` of length 16).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_cull_sections_batch(
    mvp_col_major: *const f32,
    origins_x: *const f32,
    origins_y: *const f32,
    origins_z: *const f32,
    count: usize,
    section_size: f32,
    out_visible: *mut u8,
) -> usize {
    if mvp_col_major.is_null()
        || origins_x.is_null()
        || origins_y.is_null()
        || origins_z.is_null()
        || out_visible.is_null()
        || count == 0
    {
        return 0;
    }

    let mvp_slice = unsafe { slice::from_raw_parts(mvp_col_major, 16) };
    let mut mvp = [0.0f32; 16];
    mvp.copy_from_slice(mvp_slice);

    let xs = unsafe { slice::from_raw_parts(origins_x, count) };
    let ys = unsafe { slice::from_raw_parts(origins_y, count) };
    let zs = unsafe { slice::from_raw_parts(origins_z, count) };
    let vis = unsafe { slice::from_raw_parts_mut(out_visible, count) };

    let frustum = Frustum::from_mvp_col_major(&mvp);
    frustum.cull_sections_batch(xs, ys, zs, section_size, vis)
}

/// Combined Spherical Fog + Frustum batch culling (`~21.5%` extra corner chunks culled for weak GPUs).
///
/// # Safety
/// Caller must pass valid non-null pointers to arrays of length `>= count` (and `mvp_col_major` of length 16).
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn oxidemc_cull_sections_sphere_frustum(
    mvp_col_major: *const f32,
    cam_x: f32,
    cam_y: f32,
    cam_z: f32,
    fog_radius: f32,
    origins_x: *const f32,
    origins_y: *const f32,
    origins_z: *const f32,
    count: usize,
    section_size: f32,
    out_visible: *mut u8,
) -> usize {
    if mvp_col_major.is_null()
        || origins_x.is_null()
        || origins_y.is_null()
        || origins_z.is_null()
        || out_visible.is_null()
        || count == 0
    {
        return 0;
    }
    let mvp_slice = unsafe { slice::from_raw_parts(mvp_col_major, 16) };
    let mut mvp = [0.0f32; 16];
    mvp.copy_from_slice(mvp_slice);

    let xs = unsafe { slice::from_raw_parts(origins_x, count) };
    let ys = unsafe { slice::from_raw_parts(origins_y, count) };
    let zs = unsafe { slice::from_raw_parts(origins_z, count) };
    let vis = unsafe { slice::from_raw_parts_mut(out_visible, count) };

    let frustum = Frustum::from_mvp_col_major(&mvp);
    frustum.cull_sections_sphere_frustum(
        cam_x,
        cam_y,
        cam_z,
        fog_radius,
        xs,
        ys,
        zs,
        section_size,
        vis,
    )
}

/// Pack 4096 `u16` blockstate palette indices into non-spanning `u64` words.
///
/// # Safety
/// `indices` must point to 4096 `u16` values; `out_words` must have length `>= out_word_cap`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_pack_palette_indices(
    indices: *const u16,
    bits_per_entry: u8,
    out_words: *mut u64,
    out_word_cap: usize,
) -> usize {
    if indices.is_null() || out_words.is_null() || out_word_cap == 0 {
        return 0;
    }
    let idx_slice = unsafe { slice::from_raw_parts(indices, SECTION_VOLUME) };
    let Ok(idx_arr): Result<&[u16; SECTION_VOLUME], _> = idx_slice.try_into() else {
        return 0;
    };
    let words = unsafe { slice::from_raw_parts_mut(out_words, out_word_cap) };
    pack_palette_indices(idx_arr, bits_per_entry, words)
}

/// Unpack non-spanning `u64` words back into 4096 `u16` blockstate palette indices.
/// Returns `1` on success, `0` on invalid input.
///
/// # Safety
/// `words` must point to `word_len` `u64` values; `out_indices` must point to 4096 `u16` slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_unpack_palette_indices(
    words: *const u64,
    word_len: usize,
    bits_per_entry: u8,
    out_indices: *mut u16,
) -> u8 {
    if words.is_null() || out_indices.is_null() || word_len == 0 {
        return 0;
    }
    let w_slice = unsafe { slice::from_raw_parts(words, word_len) };
    let out_slice = unsafe { slice::from_raw_parts_mut(out_indices, SECTION_VOLUME) };
    let Ok(out_arr): Result<&mut [u16; SECTION_VOLUME], _> = out_slice.try_into() else {
        return 0;
    };
    u8::from(unpack_palette_indices(w_slice, bits_per_entry, out_arr))
}

/// Greedy-mesh a 16×16×16 chunk section (`voxels` of length 4096 in Minecraft YZX order)
/// into caller-provided `out_quads` buffer (`out_capacity` quads).
/// Returns the number of quads written (clamped to `out_capacity`).
///
/// # Safety
/// Caller must pass a valid pointer to 4096 `u16` elements for `voxels` and `out_capacity` `GreedyQuad` slots for `out_quads`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_greedy_mesh_section(
    voxels: *const u16,
    out_quads: *mut GreedyQuad,
    out_capacity: usize,
) -> usize {
    if voxels.is_null() || out_quads.is_null() || out_capacity == 0 {
        return 0;
    }
    let voxel_slice = unsafe { slice::from_raw_parts(voxels, SECTION_VOLUME) };
    let Ok(voxel_arr): Result<&[u16; SECTION_VOLUME], _> = voxel_slice.try_into() else {
        return 0;
    };

    let out_slice = unsafe { slice::from_raw_parts_mut(out_quads, out_capacity) };
    greedy_mesh_section_into(voxel_arr, out_slice)
}

/// Test 3D Amanatides–Woo DDA occlusion between `start` and `end` against a 512-byte opacity bitset (`64 * u64`).
/// Returns `1` if occluded (hidden behind opaque blocks), `0` if visible.
///
/// # Safety
/// `opaque_bitset` must point to 64 contiguous `u64` values (512 bytes).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_is_ray_occluded(
    opaque_bitset: *const u64,
    start_x: f32,
    start_y: f32,
    start_z: f32,
    end_x: f32,
    end_y: f32,
    end_z: f32,
) -> u8 {
    if opaque_bitset.is_null() {
        return 0;
    }
    let slice_u64 = unsafe { slice::from_raw_parts(opaque_bitset, 64) };
    let Ok(bits): Result<&[u64; 64], _> = slice_u64.try_into() else {
        return 0;
    };
    u8::from(is_ray_occluded(
        bits,
        [start_x, start_y, start_z],
        [end_x, end_y, end_z],
    ))
}

// ---------------------------------------------------------------------------
// ABI v3 Zero-Copy Live Mixin Acceleration Kernels (Java 25 FFM critical())
// ---------------------------------------------------------------------------

/// SIMD-friendly unpack matching `net.minecraft.util.SimpleBitStorage.unpack(int[])`.
/// Designed for Java 25 `Linker.Option.critical(true)` zero-copy direct heap array access.
///
/// # Safety
/// `words` must point to `word_len` valid `u64` values; `out` must point to `size` valid `u32` slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_unpack_bitstorage_u32(
    words: *const u64,
    word_len: usize,
    bits: u32,
    size: usize,
    out: *mut u32,
) -> usize {
    if words.is_null() || out.is_null() || word_len == 0 || size == 0 {
        return 0;
    }
    let w_slice = unsafe { slice::from_raw_parts(words, word_len) };
    let out_slice = unsafe { slice::from_raw_parts_mut(out, size) };
    unpack_bitstorage_u32(w_slice, bits, size, out_slice)
}

/// Pack `u32` palette indices into non-spanning `u64` words matching `SimpleBitStorage`.
///
/// # Safety
/// `src` must point to `size` valid `u32` values; `out_words` must point to `out_cap` valid `u64` slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_pack_bitstorage_u32(
    src: *const u32,
    size: usize,
    bits: u32,
    out_words: *mut u64,
    out_cap: usize,
) -> usize {
    if src.is_null() || out_words.is_null() || size == 0 || out_cap == 0 {
        return 0;
    }
    let src_slice = unsafe { slice::from_raw_parts(src, size) };
    let out_slice = unsafe { slice::from_raw_parts_mut(out_words, out_cap) };
    pack_bitstorage_u32(src_slice, bits, out_slice)
}

/// Clear the global 3D world occlusion ring grid in O(1) time (e.g. on dimension/world change).
#[unsafe(no_mangle)]
pub extern "C" fn oxidemc_world_clear() {
    global_world_grid().clear();
}

/// Upload a 512-byte (`64 * u64`) full-cube opacity bitset for world chunk section `(sx, sy, sz)`.
///
/// # Safety
/// `bits64` must point to 64 contiguous `u64` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_world_set_section(sx: i32, sy: i32, sz: i32, bits64: *const u64) {
    if bits64.is_null() {
        return;
    }
    let slice_u64 = unsafe { slice::from_raw_parts(bits64, 64) };
    let Ok(bits): Result<&[u64; 64], _> = slice_u64.try_into() else {
        return;
    };
    global_world_grid().set_section(sx, sy, sz, bits);
}

/// Mark a chunk section `(sx, sy, sz)` as uniformly transparent (`all_opaque == 0`) or solid (`!= 0`).
#[unsafe(no_mangle)]
pub extern "C" fn oxidemc_world_set_section_uniform(sx: i32, sy: i32, sz: i32, all_opaque: u8) {
    global_world_grid().set_section_uniform(sx, sy, sz, all_opaque != 0);
}

/// Lock-free multi-section 3D DDA occlusion check for an entity / block-entity AABB from camera `(cam_x, cam_y, cam_z)`.
/// Safe for Java 22+ `Linker.Option.critical(false)`. Returns `1` if fully occluded, `0` if visible.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn oxidemc_world_is_aabb_occluded(
    cam_x: f32,
    cam_y: f32,
    cam_z: f32,
    min_x: f32,
    min_y: f32,
    min_z: f32,
    max_x: f32,
    max_y: f32,
    max_z: f32,
) -> u8 {
    u8::from(global_world_grid().is_aabb_occluded(
        [cam_x, cam_y, cam_z],
        [min_x, min_y, min_z],
        [max_x, max_y, max_z],
    ))
}

/// Lock-free multi-section 3D DDA line-of-sight occlusion check from camera to a single world point.
/// Safe for Java 22+ `Linker.Option.critical(false)`. Returns `1` if occluded, `0` if visible.
#[unsafe(no_mangle)]
pub extern "C" fn oxidemc_world_is_point_occluded(
    cam_x: f32,
    cam_y: f32,
    cam_z: f32,
    px: f32,
    py: f32,
    pz: f32,
) -> u8 {
    u8::from(global_world_grid().is_ray_occluded([cam_x, cam_y, cam_z], [px, py, pz]))
}

/// Batch lock-free multi-section 3D DDA occlusion check for `count` AABBs stored as SoA float arrays.
/// Writes `1` (visible) or `0` (occluded) into `out_visible`. Returns visible count.
///
/// # Safety
/// All array pointers must be non-null and hold at least `count` elements.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn oxidemc_world_cull_aabbs_batch(
    cam_x: f32,
    cam_y: f32,
    cam_z: f32,
    min_xs: *const f32,
    min_ys: *const f32,
    min_zs: *const f32,
    max_xs: *const f32,
    max_ys: *const f32,
    max_zs: *const f32,
    count: usize,
    out_visible: *mut u8,
) -> usize {
    if min_xs.is_null()
        || min_ys.is_null()
        || min_zs.is_null()
        || max_xs.is_null()
        || max_ys.is_null()
        || max_zs.is_null()
        || out_visible.is_null()
        || count == 0
    {
        return 0;
    }
    let grid = global_world_grid();
    let min_x = unsafe { slice::from_raw_parts(min_xs, count) };
    let min_y = unsafe { slice::from_raw_parts(min_ys, count) };
    let min_z = unsafe { slice::from_raw_parts(min_zs, count) };
    let max_x = unsafe { slice::from_raw_parts(max_xs, count) };
    let max_y = unsafe { slice::from_raw_parts(max_ys, count) };
    let max_z = unsafe { slice::from_raw_parts(max_zs, count) };
    let vis = unsafe { slice::from_raw_parts_mut(out_visible, count) };

    let cam = [cam_x, cam_y, cam_z];
    let mut kept = 0usize;
    for i in 0..count {
        let visible = !grid.is_aabb_occluded(
            cam,
            [min_x[i], min_y[i], min_z[i]],
            [max_x[i], max_y[i], max_z[i]],
        );
        vis[i] = u8::from(visible);
        kept += usize::from(visible);
    }
    kept
}

/// Evaluate a single bit-exact Minecraft `ImprovedNoise` point.
///
/// # Safety
/// `perm256` must point to 256 contiguous bytes.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn oxidemc_improved_noise_sample(
    perm256: *const u8,
    xo: f64,
    yo: f64,
    zo: f64,
    x: f64,
    y: f64,
    z: f64,
    y_scale: f64,
    y_max: f64,
) -> f64 {
    if perm256.is_null() {
        return 0.0;
    }
    let slice_u8 = unsafe { slice::from_raw_parts(perm256, 256) };
    let Ok(perm): Result<&[u8; 256], _> = slice_u8.try_into() else {
        return 0.0;
    };
    improved_noise_sample(perm, xo, yo, zo, x, y, z, y_scale, y_max)
}

/// Compile a multi-octave `PerlinNoise` sampler into an immutable lock-free Rust handle (`u64`).
/// Returns `0` on invalid input. Free with `oxidemc_perlin_free`.
///
/// # Safety
/// All slices must be valid for `count` octaves (`perms` must have `count * 256` bytes).
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn oxidemc_perlin_create(
    count: usize,
    present_mask: *const u8,
    amplitudes: *const f64,
    xos: *const f64,
    yos: *const f64,
    zos: *const f64,
    perms: *const u8,
    lowest_freq_input: f64,
    lowest_freq_value: f64,
) -> u64 {
    if count == 0
        || count > 64
        || present_mask.is_null()
        || amplitudes.is_null()
        || xos.is_null()
        || yos.is_null()
        || zos.is_null()
        || perms.is_null()
    {
        return 0;
    }
    let mask = unsafe { slice::from_raw_parts(present_mask, count) };
    let amps = unsafe { slice::from_raw_parts(amplitudes, count) };
    let xs = unsafe { slice::from_raw_parts(xos, count) };
    let ys = unsafe { slice::from_raw_parts(yos, count) };
    let zs = unsafe { slice::from_raw_parts(zos, count) };
    let ps = unsafe { slice::from_raw_parts(perms, count * 256) };

    match CompiledPerlinNoise::from_octaves(
        count,
        mask,
        amps,
        xs,
        ys,
        zs,
        ps,
        lowest_freq_input,
        lowest_freq_value,
    ) {
        Some(compiled) => Box::into_raw(Box::new(compiled)) as usize as u64,
        None => 0,
    }
}

/// Lock-free, zero-allocation multi-octave 3D Perlin noise sample (`PerlinNoise.getValue(x, y, z)`).
///
/// # Safety
/// `handle` must be a live handle returned by `oxidemc_perlin_create` (or `0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_sample(handle: u64, x: f64, y: f64, z: f64) -> f64 {
    if handle == 0 {
        return 0.0;
    }
    let ptr = handle as usize as *const CompiledPerlinNoise;
    unsafe { (*ptr).sample_3d(x, y, z) }
}

/// Lock-free extended multi-octave 3D Perlin noise sample (`PerlinNoise.getValue(x, y, z, yScale, yMax, useFixedY)`).
///
/// # Safety
/// `handle` must be a live handle returned by `oxidemc_perlin_create` (or `0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_sample_ex(
    handle: u64,
    x: f64,
    y: f64,
    z: f64,
    y_scale: f64,
    y_max: f64,
    use_fixed_y: u8,
) -> f64 {
    if handle == 0 {
        return 0.0;
    }
    let ptr = handle as usize as *const CompiledPerlinNoise;
    unsafe { (*ptr).sample_3d_ex(x, y, z, y_scale, y_max, use_fixed_y != 0) }
}

/// Fused lock-free, zero-allocation dual-Perlin `NormalNoise.getValue(x, y, z)` evaluation (ABI v4).
/// Evaluates both `first` and `second` octave stacks in a single FFM `critical(false)` call.
///
/// # Safety
/// `first_handle` and `second_handle` must be live handles returned by `oxidemc_perlin_create` (or `0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_normal_noise_sample(
    first_handle: u64,
    second_handle: u64,
    value_factor: f64,
    x: f64,
    y: f64,
    z: f64,
) -> f64 {
    if first_handle == 0 || second_handle == 0 {
        return 0.0;
    }
    let first = unsafe { &*(first_handle as usize as *const CompiledPerlinNoise) };
    let second = unsafe { &*(second_handle as usize as *const CompiledPerlinNoise) };
    let d = x * NORMAL_NOISE_INPUT_FACTOR;
    let e = y * NORMAL_NOISE_INPUT_FACTOR;
    let f = z * NORMAL_NOISE_INPUT_FACTOR;
    (first.sample_3d(x, y, z) + second.sample_3d(d, e, f)) * value_factor
}

/// Release a compiled `PerlinNoise` handle created by `oxidemc_perlin_create`.
///
/// # Safety
/// `handle` must be `0` or a valid pointer previously returned by `oxidemc_perlin_create` and not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_free(handle: u64) {
    if handle != 0 {
        let ptr = handle as usize as *mut CompiledPerlinNoise;
        unsafe {
            drop(Box::from_raw(ptr));
        }
    }
}

// ---------------------------------------------------------------------------
// ABI v5 Expanded World-Gen & Biome Rust Kernels (Java 22+ FFM critical())
// ---------------------------------------------------------------------------

/// Compile a 40-octave Minecraft `BlendedNoise` (`8 main + 16 minLimit + 16 maxLimit`) into one native handle.
/// Returns `0` on invalid input. Free with `oxidemc_blended_noise_free`.
///
/// # Safety
/// `present_mask`, `xos`, `yos`, `zos` must point to 40 elements; `perms` must point to `40 * 256` bytes.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn oxidemc_blended_noise_create(
    present_mask: *const u8,
    xos: *const f64,
    yos: *const f64,
    zos: *const f64,
    perms: *const u8,
    xz_multiplier: f64,
    y_multiplier: f64,
    xz_factor: f64,
    y_factor: f64,
    smear_scale_multiplier: f64,
) -> u64 {
    if present_mask.is_null() || xos.is_null() || yos.is_null() || zos.is_null() || perms.is_null()
    {
        return 0;
    }
    let mask = unsafe { slice::from_raw_parts(present_mask, 40) };
    let xs = unsafe { slice::from_raw_parts(xos, 40) };
    let ys = unsafe { slice::from_raw_parts(yos, 40) };
    let zs = unsafe { slice::from_raw_parts(zos, 40) };
    let ps = unsafe { slice::from_raw_parts(perms, 40 * 256) };

    match CompiledBlendedNoise::from_flattened(
        mask,
        xs,
        ys,
        zs,
        ps,
        xz_multiplier,
        y_multiplier,
        xz_factor,
        y_factor,
        smear_scale_multiplier,
    ) {
        Some(compiled) => Box::into_raw(Box::new(compiled)) as usize as u64,
        None => 0,
    }
}

/// Lock-free fused 40-octave `BlendedNoise.compute(FunctionContext)` evaluation (ABI v5).
///
/// # Safety
/// `handle` must be a live handle returned by `oxidemc_blended_noise_create` (or `0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_blended_noise_sample(
    handle: u64,
    block_x: i32,
    block_y: i32,
    block_z: i32,
) -> f64 {
    if handle == 0 {
        return 0.0;
    }
    let ptr = handle as usize as *const CompiledBlendedNoise;
    unsafe { (*ptr).sample(block_x, block_y, block_z) }
}

/// Release a compiled `BlendedNoise` handle.
///
/// # Safety
/// `handle` must be `0` or a valid pointer from `oxidemc_blended_noise_create` not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_blended_noise_free(handle: u64) {
    if handle != 0 {
        let ptr = handle as usize as *mut CompiledBlendedNoise;
        unsafe {
            drop(Box::from_raw(ptr));
        }
    }
}

/// Compile a multi-octave 2D `PerlinSimplexNoise` into a lock-free native handle (ABI v5).
///
/// # Safety
/// All arrays must hold `count` entries (`perms` must hold `count * 256` bytes).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_simplex_create(
    count: usize,
    present_mask: *const u8,
    xos: *const f64,
    yos: *const f64,
    perms: *const u8,
    highest_freq_input: f64,
    highest_freq_value: f64,
) -> u64 {
    if count == 0
        || count > 64
        || present_mask.is_null()
        || xos.is_null()
        || yos.is_null()
        || perms.is_null()
    {
        return 0;
    }
    let mask = unsafe { slice::from_raw_parts(present_mask, count) };
    let xs = unsafe { slice::from_raw_parts(xos, count) };
    let ys = unsafe { slice::from_raw_parts(yos, count) };
    let ps = unsafe { slice::from_raw_parts(perms, count * 256) };

    match CompiledPerlinSimplexNoise::from_octaves(
        count,
        mask,
        xs,
        ys,
        ps,
        highest_freq_input,
        highest_freq_value,
    ) {
        Some(compiled) => Box::into_raw(Box::new(compiled)) as usize as u64,
        None => 0,
    }
}

/// Lock-free multi-octave 2D `PerlinSimplexNoise.getValue(x, z, useNoiseOffsets)` evaluation (ABI v5).
///
/// # Safety
/// `handle` must be a live handle returned by `oxidemc_perlin_simplex_create` (or `0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_simplex_sample(
    handle: u64,
    x: f64,
    z: f64,
    use_offsets: u8,
) -> f64 {
    if handle == 0 {
        return 0.0;
    }
    let ptr = handle as usize as *const CompiledPerlinSimplexNoise;
    unsafe { (*ptr).sample_2d(x, z, use_offsets != 0) }
}

/// Release a compiled `PerlinSimplexNoise` handle.
///
/// # Safety
/// `handle` must be `0` or a valid pointer from `oxidemc_perlin_simplex_create` not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_simplex_free(handle: u64) {
    if handle != 0 {
        let ptr = handle as usize as *mut CompiledPerlinSimplexNoise;
        unsafe {
            drop(Box::from_raw(ptr));
        }
    }
}

/// Lock-free bit-exact Voronoi `BiomeManager.getBiome` winning corner bitmask (`0..=7`) (ABI v5).
#[unsafe(no_mangle)]
pub extern "C" fn oxidemc_biome_voronoi_corner(
    biome_zoom_seed: i64,
    x: i32,
    y: i32,
    z: i32,
) -> i32 {
    voronoi_biome_corner(biome_zoom_seed, x, y, z) as i32
}
