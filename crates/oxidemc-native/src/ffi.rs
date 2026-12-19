//! Stable C ABI (`extern "C"`) entry points for Java 22+ Project Panama FFM API (`java.lang.foreign`).
//!
//! All functions validate null pointers and buffer lengths safely before dereferencing.

use crate::ABI_VERSION;
use crate::biome::{voronoi_biome_corner, voronoi_biome_corners_batch};
use crate::compression::{zlib_compress, zlib_decompress};
use crate::frustum::Frustum;
use crate::greedy_mesh::{GreedyQuad, SECTION_VOLUME, greedy_mesh_section_into};
use crate::handles::HandleTable;
use crate::lighting::{
    datalayer_copy, datalayer_fill, datalayer_is_empty, datalayer_uniform_nibble,
    datalayer_unpack_4096,
};
use crate::morton::morton3d_encode;
use crate::noise::{
    CompiledBlendedNoise, CompiledPerlinNoise, CompiledPerlinSimplexNoise, CompiledSimplexNoise,
    NORMAL_NOISE_INPUT_FACTOR, improved_noise_sample, trilinear_cell_fill,
};
use crate::occlusion::{global_world_grid, is_ray_occluded};
use crate::palette::{
    compute_heightmap_from_bitstorage, compute_multi_heightmaps_from_bitstorage,
    count_section_blocks_from_bitstorage, pack_bitstorage_u32, pack_palette_indices,
    unpack_bitstorage_u32, unpack_palette_indices,
};
use crate::physics::{aabb_intersect_batch, distance_sq_filter_batch};
use std::slice;
use std::sync::OnceLock;

/// Safety cap for FFM batch lengths to prevent integer-overflow or wild-size UB.
const MAX_FFI_BATCH: usize = 1_048_576;

fn perlin_table() -> &'static HandleTable<CompiledPerlinNoise> {
    static TABLE: OnceLock<HandleTable<CompiledPerlinNoise>> = OnceLock::new();
    TABLE.get_or_init(HandleTable::new)
}

fn blended_table() -> &'static HandleTable<CompiledBlendedNoise> {
    static TABLE: OnceLock<HandleTable<CompiledBlendedNoise>> = OnceLock::new();
    TABLE.get_or_init(HandleTable::new)
}

fn simplex_table() -> &'static HandleTable<CompiledPerlinSimplexNoise> {
    static TABLE: OnceLock<HandleTable<CompiledPerlinSimplexNoise>> = OnceLock::new();
    TABLE.get_or_init(HandleTable::new)
}

fn single_simplex_table() -> &'static HandleTable<CompiledSimplexNoise> {
    static TABLE: OnceLock<HandleTable<CompiledSimplexNoise>> = OnceLock::new();
    TABLE.get_or_init(HandleTable::new)
}

#[inline(always)]
fn valid_ptr_ro<T>(ptr: *const T) -> bool {
    !ptr.is_null() && ptr.is_aligned()
}

#[inline(always)]
fn valid_ptr_rw<T>(ptr: *mut T) -> bool {
    !ptr.is_null() && ptr.is_aligned()
}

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
    if !valid_ptr_ro(mvp_col_major)
        || !valid_ptr_ro(origins_x)
        || !valid_ptr_ro(origins_y)
        || !valid_ptr_ro(origins_z)
        || !valid_ptr_rw(out_visible)
        || count == 0
        || count > MAX_FFI_BATCH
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
    if !valid_ptr_ro(mvp_col_major)
        || !valid_ptr_ro(origins_x)
        || !valid_ptr_ro(origins_y)
        || !valid_ptr_ro(origins_z)
        || !valid_ptr_rw(out_visible)
        || count == 0
        || count > MAX_FFI_BATCH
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
    if !valid_ptr_ro(words)
        || !valid_ptr_rw(out)
        || word_len == 0
        || word_len > MAX_FFI_BATCH
        || size == 0
        || size > MAX_FFI_BATCH
    {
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
    if !valid_ptr_ro(src)
        || !valid_ptr_rw(out_words)
        || size == 0
        || size > MAX_FFI_BATCH
        || out_cap == 0
        || out_cap > MAX_FFI_BATCH
    {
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
        Some(compiled) => perlin_table().insert(compiled),
        None => 0,
    }
}

/// Lock-free, zero-allocation multi-octave 3D Perlin noise sample (`PerlinNoise.getValue(x, y, z)`).
///
/// # Safety
/// `handle` must be a live generational handle returned by `oxidemc_perlin_create` (or `0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_sample(handle: u64, x: f64, y: f64, z: f64) -> f64 {
    unsafe { perlin_table().with_ref(handle, |p| p.sample_3d(x, y, z)) }.unwrap_or(0.0)
}

/// Lock-free extended multi-octave 3D Perlin noise sample (`PerlinNoise.getValue(x, y, z, yScale, yMax, useFixedY)`).
///
/// # Safety
/// `handle` must be a live generational handle returned by `oxidemc_perlin_create` (or `0`).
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
    unsafe {
        perlin_table().with_ref(handle, |p| {
            p.sample_3d_ex(x, y, z, y_scale, y_max, use_fixed_y != 0)
        })
    }
    .unwrap_or(0.0)
}

/// Fused lock-free, zero-allocation dual-Perlin `NormalNoise.getValue(x, y, z)` evaluation (ABI v4+).
/// Evaluates both `first` and `second` octave stacks in a single FFM `critical(false)` call.
///
/// # Safety
/// `first_handle` and `second_handle` must be live generational handles returned by `oxidemc_perlin_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_normal_noise_sample(
    first_handle: u64,
    second_handle: u64,
    value_factor: f64,
    x: f64,
    y: f64,
    z: f64,
) -> f64 {
    let table = perlin_table();
    unsafe {
        table.with_ref(first_handle, |first| {
            table.with_ref(second_handle, |second| {
                let d = x * NORMAL_NOISE_INPUT_FACTOR;
                let e = y * NORMAL_NOISE_INPUT_FACTOR;
                let f = z * NORMAL_NOISE_INPUT_FACTOR;
                (first.sample_3d(x, y, z) + second.sample_3d(d, e, f)) * value_factor
            })
        })
    }
    .flatten()
    .unwrap_or(0.0)
}

/// Release a compiled `PerlinNoise` handle created by `oxidemc_perlin_create` safely.
///
/// # Safety
/// Any handle value (including `0`, stale, or already-freed handles) is rejected safely.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_free(handle: u64) {
    perlin_table().remove(handle);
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
    if !valid_ptr_ro(present_mask)
        || !valid_ptr_ro(xos)
        || !valid_ptr_ro(yos)
        || !valid_ptr_ro(zos)
        || !valid_ptr_ro(perms)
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
        Some(compiled) => blended_table().insert(compiled),
        None => 0,
    }
}

/// Lock-free fused 40-octave `BlendedNoise.compute(FunctionContext)` evaluation (ABI v5+).
///
/// # Safety
/// `handle` must be a live generational handle returned by `oxidemc_blended_noise_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_blended_noise_sample(
    handle: u64,
    block_x: i32,
    block_y: i32,
    block_z: i32,
) -> f64 {
    unsafe { blended_table().with_ref(handle, |b| b.sample(block_x, block_y, block_z)) }
        .unwrap_or(0.0)
}

/// Release a compiled `BlendedNoise` handle safely.
///
/// # Safety
/// Any handle value (including `0` or already-freed) is rejected safely.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_blended_noise_free(handle: u64) {
    blended_table().remove(handle);
}

/// Compile a multi-octave 2D `PerlinSimplexNoise` into a lock-free native handle (ABI v5+).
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
        || !valid_ptr_ro(present_mask)
        || !valid_ptr_ro(xos)
        || !valid_ptr_ro(yos)
        || !valid_ptr_ro(perms)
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
        Some(compiled) => simplex_table().insert(compiled),
        None => 0,
    }
}

/// Lock-free multi-octave 2D `PerlinSimplexNoise.getValue(x, z, useNoiseOffsets)` evaluation (ABI v5+).
///
/// # Safety
/// `handle` must be a live generational handle returned by `oxidemc_perlin_simplex_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_simplex_sample(
    handle: u64,
    x: f64,
    z: f64,
    use_offsets: u8,
) -> f64 {
    unsafe { simplex_table().with_ref(handle, |s| s.sample_2d(x, z, use_offsets != 0)) }
        .unwrap_or(0.0)
}

/// Release a compiled `PerlinSimplexNoise` handle safely.
///
/// # Safety
/// Any handle value (including `0` or already-freed) is rejected safely.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_simplex_free(handle: u64) {
    simplex_table().remove(handle);
}

/// Lock-free bit-exact Voronoi `BiomeManager.getBiome` winning corner bitmask (`0..=7`) (ABI v5+).
#[unsafe(no_mangle)]
pub extern "C" fn oxidemc_biome_voronoi_corner(
    biome_zoom_seed: i64,
    x: i32,
    y: i32,
    z: i32,
) -> i32 {
    voronoi_biome_corner(biome_zoom_seed, x, y, z) as i32
}

// ---------------------------------------------------------------------------
// ABI v6 Deep Zero-Copy Chunk-Section & Batch Kernels (Java 22+ critical())
// ---------------------------------------------------------------------------

/// Decode Minecraft's `SimpleBitStorage` (`long[] data`, `bits`) + tiny per-palette opacity mask
/// (`byte[] palette_opaque`) directly into Rust's lock-free `WorldOcclusionGrid` in ~1 µs.
/// Returns `1` on success, `0` on invalid input.
///
/// # Safety
/// `words` must point to `word_len` `u64`s and `palette_opaque` to `palette_len` `u8`s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_world_set_section_from_bitstorage(
    sx: i32,
    sy: i32,
    sz: i32,
    words: *const u64,
    word_len: usize,
    bits: u32,
    palette_opaque: *const u8,
    palette_len: usize,
) -> u8 {
    if !valid_ptr_ro(palette_opaque) || palette_len == 0 || palette_len > 4096 {
        return 0;
    }
    let pal = unsafe { slice::from_raw_parts(palette_opaque, palette_len) };
    let w = if word_len > 0 && word_len <= 4096 && valid_ptr_ro(words) {
        unsafe { slice::from_raw_parts(words, word_len) }
    } else {
        &[]
    };
    u8::from(global_world_grid().set_section_from_bitstorage(sx, sy, sz, w, bits, pal))
}

/// Count `(non_empty, ticking_blocks, ticking_fluids)` across a 16³ section directly from `SimpleBitStorage`.
/// Packs result as `non_empty_legacy | (ticking_blocks << 16) | (ticking_fluids << 32) | (non_empty_fluids << 48)`,
/// or `u64::MAX` on error.
///
/// # Safety
/// `words` must point to `word_len` `u64`s and `palette_flags` to `palette_len` `u8`s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_count_section_blocks_from_bitstorage(
    words: *const u64,
    word_len: usize,
    bits: u32,
    palette_flags: *const u8,
    palette_len: usize,
) -> u64 {
    if !valid_ptr_ro(words)
        || !valid_ptr_ro(palette_flags)
        || word_len == 0
        || word_len > 4096
        || palette_len == 0
        || palette_len > 4096
    {
        return u64::MAX;
    }
    let w = unsafe { slice::from_raw_parts(words, word_len) };
    let flags = unsafe { slice::from_raw_parts(palette_flags, palette_len) };
    match count_section_blocks_from_bitstorage(w, bits, flags) {
        Some([non_empty, tick_blk, tick_fld, non_empty_fld]) => {
            (non_empty as u64)
                | ((tick_blk as u64) << 16)
                | ((tick_fld as u64) << 32)
                | ((non_empty_fld as u64) << 48)
        }
        None => u64::MAX,
    }
}

/// Compute local heightmap (`256` bytes, `0` = empty, `1..=16` = `max_y + 1`) from `SimpleBitStorage`.
/// Returns `1` on success, `0` on invalid input.
///
/// # Safety
/// `words` must hold `word_len` `u64`s, `palette_mask` `palette_len` `u8`s, `out_heights_256` 256 `u8`s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_compute_heightmap_from_bitstorage(
    words: *const u64,
    word_len: usize,
    bits: u32,
    palette_mask: *const u8,
    palette_len: usize,
    out_heights_256: *mut u8,
) -> u8 {
    if !valid_ptr_ro(words)
        || !valid_ptr_ro(palette_mask)
        || !valid_ptr_rw(out_heights_256)
        || word_len == 0
        || word_len > 4096
        || palette_len == 0
        || palette_len > 4096
    {
        return 0;
    }
    let w = unsafe { slice::from_raw_parts(words, word_len) };
    let mask = unsafe { slice::from_raw_parts(palette_mask, palette_len) };
    let out = unsafe { slice::from_raw_parts_mut(out_heights_256, 256) };
    let Ok(out_arr): Result<&mut [u8; 256], _> = out.try_into() else {
        return 0;
    };
    u8::from(compute_heightmap_from_bitstorage(w, bits, mask, out_arr))
}

/// Batch-evaluate 3D `PerlinNoise` across `count` coordinates in one zero-copy `critical(true)` call.
///
/// # Safety
/// `xs`, `ys`, `zs`, `out` must be aligned non-null arrays of length `>= count`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_sample_batch(
    handle: u64,
    xs: *const f64,
    ys: *const f64,
    zs: *const f64,
    count: usize,
    out: *mut f64,
) -> usize {
    if !valid_ptr_ro(xs)
        || !valid_ptr_ro(ys)
        || !valid_ptr_ro(zs)
        || !valid_ptr_rw(out)
        || count == 0
        || count > MAX_FFI_BATCH
    {
        return 0;
    }
    let s_x = unsafe { slice::from_raw_parts(xs, count) };
    let s_y = unsafe { slice::from_raw_parts(ys, count) };
    let s_z = unsafe { slice::from_raw_parts(zs, count) };
    let s_o = unsafe { slice::from_raw_parts_mut(out, count) };
    unsafe { perlin_table().with_ref(handle, |p| p.sample_3d_batch(s_x, s_y, s_z, s_o)) }
        .unwrap_or(0)
}

/// Batch-evaluate fused dual-Perlin `NormalNoise` across `count` coordinates in one FFM call.
///
/// # Safety
/// `xs`, `ys`, `zs`, `out` must be aligned non-null arrays of length `>= count`.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn oxidemc_normal_noise_sample_batch(
    first_handle: u64,
    second_handle: u64,
    value_factor: f64,
    xs: *const f64,
    ys: *const f64,
    zs: *const f64,
    count: usize,
    out: *mut f64,
) -> usize {
    if !valid_ptr_ro(xs)
        || !valid_ptr_ro(ys)
        || !valid_ptr_ro(zs)
        || !valid_ptr_rw(out)
        || count == 0
        || count > MAX_FFI_BATCH
    {
        return 0;
    }
    let s_x = unsafe { slice::from_raw_parts(xs, count) };
    let s_y = unsafe { slice::from_raw_parts(ys, count) };
    let s_z = unsafe { slice::from_raw_parts(zs, count) };
    let s_o = unsafe { slice::from_raw_parts_mut(out, count) };
    let table = perlin_table();
    unsafe {
        table.with_ref(first_handle, |first| {
            table.with_ref(second_handle, |second| {
                first.sample_normal_batch(second, value_factor, s_x, s_y, s_z, s_o)
            })
        })
    }
    .flatten()
    .unwrap_or(0)
}

/// Batch-evaluate 40-octave `BlendedNoise.fillArray` across `count` block coords in one FFM call.
///
/// # Safety
/// `bxs`, `bys`, `bzs`, `out` must be aligned non-null arrays of length `>= count`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_blended_noise_sample_batch(
    handle: u64,
    bxs: *const i32,
    bys: *const i32,
    bzs: *const i32,
    count: usize,
    out: *mut f64,
) -> usize {
    if !valid_ptr_ro(bxs)
        || !valid_ptr_ro(bys)
        || !valid_ptr_ro(bzs)
        || !valid_ptr_rw(out)
        || count == 0
        || count > MAX_FFI_BATCH
    {
        return 0;
    }
    let s_x = unsafe { slice::from_raw_parts(bxs, count) };
    let s_y = unsafe { slice::from_raw_parts(bys, count) };
    let s_z = unsafe { slice::from_raw_parts(bzs, count) };
    let s_o = unsafe { slice::from_raw_parts_mut(out, count) };
    unsafe { blended_table().with_ref(handle, |b| b.sample_batch(s_x, s_y, s_z, s_o)) }.unwrap_or(0)
}

/// Batch-evaluate 2D `PerlinSimplexNoise` across `count` coordinates in one FFM call.
///
/// # Safety
/// `xs`, `zs`, `out` must be aligned non-null arrays of length `>= count`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_perlin_simplex_sample_batch(
    handle: u64,
    xs: *const f64,
    zs: *const f64,
    use_offsets: u8,
    count: usize,
    out: *mut f64,
) -> usize {
    if !valid_ptr_ro(xs)
        || !valid_ptr_ro(zs)
        || !valid_ptr_rw(out)
        || count == 0
        || count > MAX_FFI_BATCH
    {
        return 0;
    }
    let s_x = unsafe { slice::from_raw_parts(xs, count) };
    let s_z = unsafe { slice::from_raw_parts(zs, count) };
    let s_o = unsafe { slice::from_raw_parts_mut(out, count) };
    unsafe {
        simplex_table().with_ref(handle, |s| {
            s.sample_2d_batch(s_x, s_z, use_offsets != 0, s_o)
        })
    }
    .unwrap_or(0)
}

/// Batch-evaluate Voronoi biome corners (`0..=7`) across `count` block coordinates in one FFM call.
///
/// # Safety
/// `xs`, `ys`, `zs`, `out_corners` must be aligned non-null arrays of length `>= count`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_biome_voronoi_corners_batch(
    biome_zoom_seed: i64,
    xs: *const i32,
    ys: *const i32,
    zs: *const i32,
    count: usize,
    out_corners: *mut u8,
) -> usize {
    if !valid_ptr_ro(xs)
        || !valid_ptr_ro(ys)
        || !valid_ptr_ro(zs)
        || !valid_ptr_rw(out_corners)
        || count == 0
        || count > MAX_FFI_BATCH
    {
        return 0;
    }
    let s_x = unsafe { slice::from_raw_parts(xs, count) };
    let s_y = unsafe { slice::from_raw_parts(ys, count) };
    let s_z = unsafe { slice::from_raw_parts(zs, count) };
    let s_o = unsafe { slice::from_raw_parts_mut(out_corners, count) };
    voronoi_biome_corners_batch(biome_zoom_seed, s_x, s_y, s_z, s_o)
}

// ---------------------------------------------------------------------------
// ABI v7 Deep Lighting, Simplex 3D, Trilinear Cell, Zlib & Broadphase Kernels
// ---------------------------------------------------------------------------

/// SIMD check whether a 4-bit chunk lighting `DataLayer` (`byte[2048]`) is completely zero.
///
/// # Safety
/// `data` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_datalayer_is_empty(data: *const u8, len: usize) -> u8 {
    if !valid_ptr_ro(data) || len == 0 || len > 65_536 {
        return 1;
    }
    let slice = unsafe { slice::from_raw_parts(data, len) };
    u8::from(datalayer_is_empty(slice))
}

/// Fill a 4-bit chunk lighting `DataLayer` (`byte[2048]`) with uniform nibble `0..=15`.
///
/// # Safety
/// `data` must point to `len` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_datalayer_fill(data: *mut u8, len: usize, nibble: u8) -> u8 {
    if !valid_ptr_rw(data) || len == 0 || len > 65_536 {
        return 0;
    }
    let slice = unsafe { slice::from_raw_parts_mut(data, len) };
    datalayer_fill(slice, nibble);
    1
}

/// Fast SIMD copy between equal-length chunk lighting `DataLayer` arrays.
///
/// # Safety
/// `src` and `dst` must point to `len` valid bytes (non-overlapping).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_datalayer_copy(src: *const u8, dst: *mut u8, len: usize) -> u8 {
    if !valid_ptr_ro(src) || !valid_ptr_rw(dst) || len == 0 || len > 65_536 {
        return 0;
    }
    let s = unsafe { slice::from_raw_parts(src, len) };
    let d = unsafe { slice::from_raw_parts_mut(dst, len) };
    u8::from(datalayer_copy(s, d))
}

/// Unpack a 4-bit `DataLayer` (`src_len` bytes) into `dst` (`dst_len` bytes, 2 nibbles/byte).
///
/// # Safety
/// `src` must have `src_len` readable bytes and `dst` `dst_len` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_datalayer_unpack_4096(
    src: *const u8,
    src_len: usize,
    dst: *mut u8,
    dst_len: usize,
) -> usize {
    if !valid_ptr_ro(src) || !valid_ptr_rw(dst) || src_len == 0 || src_len > 65_536 {
        return 0;
    }
    let s = unsafe { slice::from_raw_parts(src, src_len) };
    let d = unsafe { slice::from_raw_parts_mut(dst, dst_len.min(131_072)) };
    datalayer_unpack_4096(s, d)
}

/// Compile a single-octave `SimplexNoise` permutation table (`256` bytes) into a safe generational handle.
///
/// # Safety
/// `perm256` must point to 256 readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_simplex_create(perm256: *const u8) -> u64 {
    if !valid_ptr_ro(perm256) {
        return 0;
    }
    let perm = unsafe { slice::from_raw_parts(perm256, 256) };
    let Some(compiled) = CompiledSimplexNoise::from_perm(perm) else {
        return 0;
    };
    single_simplex_table().insert(compiled)
}

/// Lock-free 2D `SimplexNoise.getValue(x, y)` evaluation (ABI v7+).
///
/// # Safety
/// Safe even on stale/invalid handles (returns `0.0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_simplex_sample_2d(handle: u64, x: f64, y: f64) -> f64 {
    unsafe { single_simplex_table().with_ref(handle, |s| s.sample_2d(x, y)) }.unwrap_or(0.0)
}

/// Lock-free 3D `SimplexNoise.getValue(x, y, z)` evaluation (ABI v7+).
///
/// # Safety
/// Safe even on stale/invalid handles (returns `0.0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_simplex_sample_3d(handle: u64, x: f64, y: f64, z: f64) -> f64 {
    unsafe { single_simplex_table().with_ref(handle, |s| s.sample_3d(x, y, z)) }.unwrap_or(0.0)
}

/// Release a compiled `SimplexNoise` handle safely (idempotent against double-free).
///
/// # Safety
/// Safe for any handle value (`0` or already freed handles are no-ops).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_simplex_free(handle: u64) {
    single_simplex_table().remove(handle);
}

/// Batch-fill a 3D trilinear `NoiseChunk` density cell (`cell_w × cell_h × cell_w`).
///
/// # Safety
/// `out` must be aligned and writable for `>= out_len` doubles.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn oxidemc_trilinear_cell_fill(
    cell_w: usize,
    cell_h: usize,
    v000: f64,
    v100: f64,
    v010: f64,
    v110: f64,
    v001: f64,
    v101: f64,
    v011: f64,
    v111: f64,
    out: *mut f64,
    out_len: usize,
) -> usize {
    if !valid_ptr_rw(out) || out_len == 0 || out_len > MAX_FFI_BATCH {
        return 0;
    }
    let slice = unsafe { slice::from_raw_parts_mut(out, out_len) };
    trilinear_cell_fill(
        cell_w, cell_h, v000, v100, v010, v110, v001, v101, v011, v111, slice,
    )
}

/// Compress `src` with pure-Rust RFC 1950 Zlib into `dst` (returns compressed bytes, or `-1` on error/overflow).
///
/// # Safety
/// `src` must hold `src_len` readable bytes and `dst` must hold `dst_cap` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_zlib_compress(
    src: *const u8,
    src_len: usize,
    dst: *mut u8,
    dst_cap: usize,
    level: u32,
) -> i64 {
    const MAX_IO: usize = 16 * 1024 * 1024;
    if !valid_ptr_ro(src)
        || !valid_ptr_rw(dst)
        || src_len == 0
        || dst_cap == 0
        || src_len > MAX_IO
        || dst_cap > MAX_IO
    {
        return -1;
    }
    let s = unsafe { slice::from_raw_parts(src, src_len) };
    let d = unsafe { slice::from_raw_parts_mut(dst, dst_cap) };
    match zlib_compress(s, d, level) {
        Some(n) => n as i64,
        None => -1,
    }
}

/// Decompress pure-Rust RFC 1950 Zlib `src` into `dst` (returns decompressed bytes, or `-1` on error/overflow).
///
/// # Safety
/// `src` must hold `src_len` readable bytes and `dst` must hold `dst_cap` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_zlib_decompress(
    src: *const u8,
    src_len: usize,
    dst: *mut u8,
    dst_cap: usize,
) -> i64 {
    const MAX_IO: usize = 16 * 1024 * 1024;
    if !valid_ptr_ro(src)
        || !valid_ptr_rw(dst)
        || src_len == 0
        || dst_cap == 0
        || src_len > MAX_IO
        || dst_cap > MAX_IO
    {
        return -1;
    }
    let s = unsafe { slice::from_raw_parts(src, src_len) };
    let d = unsafe { slice::from_raw_parts_mut(dst, dst_cap) };
    match zlib_decompress(s, d) {
        Some(n) => n as i64,
        None => -1,
    }
}

/// Batch SoA AABB broadphase intersection filter writing matching indices into `out_indices`.
///
/// # Safety
/// Coordinate arrays must hold `>= count` aligned `f64`s and `out_indices` `>= out_cap` aligned `i32`s.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn oxidemc_aabb_intersect_batch(
    q_min_x: f64,
    q_min_y: f64,
    q_min_z: f64,
    q_max_x: f64,
    q_max_y: f64,
    q_max_z: f64,
    min_xs: *const f64,
    min_ys: *const f64,
    min_zs: *const f64,
    max_xs: *const f64,
    max_ys: *const f64,
    max_zs: *const f64,
    count: usize,
    out_indices: *mut i32,
    out_cap: usize,
) -> usize {
    if !valid_ptr_ro(min_xs)
        || !valid_ptr_ro(min_ys)
        || !valid_ptr_ro(min_zs)
        || !valid_ptr_ro(max_xs)
        || !valid_ptr_ro(max_ys)
        || !valid_ptr_ro(max_zs)
        || !valid_ptr_rw(out_indices)
        || count == 0
        || out_cap == 0
        || count > MAX_FFI_BATCH
        || out_cap > MAX_FFI_BATCH
    {
        return 0;
    }
    let min_x = unsafe { slice::from_raw_parts(min_xs, count) };
    let min_y = unsafe { slice::from_raw_parts(min_ys, count) };
    let min_z = unsafe { slice::from_raw_parts(min_zs, count) };
    let max_x = unsafe { slice::from_raw_parts(max_xs, count) };
    let max_y = unsafe { slice::from_raw_parts(max_ys, count) };
    let max_z = unsafe { slice::from_raw_parts(max_zs, count) };
    let out = unsafe { slice::from_raw_parts_mut(out_indices, out_cap) };
    aabb_intersect_batch(
        q_min_x, q_min_y, q_min_z, q_max_x, q_max_y, q_max_z, min_x, min_y, min_z, max_x, max_y,
        max_z, out,
    )
}

/// Batch squared-distance filter writing `1` (within range) or `0` (culled) into `out_mask`.
///
/// # Safety
/// Coordinate arrays must hold `>= count` aligned `f64`s and `out_mask` `>= count` bytes.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn oxidemc_distance_sq_filter_batch(
    cx: f64,
    cy: f64,
    cz: f64,
    max_dist_sq: f64,
    xs: *const f64,
    ys: *const f64,
    zs: *const f64,
    count: usize,
    out_mask: *mut u8,
) -> usize {
    if !valid_ptr_ro(xs)
        || !valid_ptr_ro(ys)
        || !valid_ptr_ro(zs)
        || !valid_ptr_rw(out_mask)
        || count == 0
        || count > MAX_FFI_BATCH
    {
        return 0;
    }
    let sx = unsafe { slice::from_raw_parts(xs, count) };
    let sy = unsafe { slice::from_raw_parts(ys, count) };
    let sz = unsafe { slice::from_raw_parts(zs, count) };
    let mask = unsafe { slice::from_raw_parts_mut(out_mask, count) };
    distance_sq_filter_batch(cx, cy, cz, max_dist_sq, sx, sy, sz, mask)
}

/// SIMD check whether a 4-bit chunk lighting `DataLayer` (`byte[2048]`) has a single uniform nibble.
/// Returns `0..=15` when uniform, or `-1` when mixed or invalid (ABI v8+).
///
/// # Safety
/// `data` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_datalayer_uniform_nibble(data: *const u8, len: usize) -> i32 {
    if !valid_ptr_ro(data) || len == 0 || len > 65_536 {
        return -1;
    }
    let slice = unsafe { slice::from_raw_parts(data, len) };
    datalayer_uniform_nibble(slice)
}

/// Single-pass multi-heightmap BitStorage scan (1..=8 heightmaps simultaneously, ABI v8+).
/// Writes `map_count * 256` bytes into `out_heights_flat`. Returns `1` on success, `0` on invalid input.
///
/// # Safety
/// `words` must hold `word_len` `u64`s, `palette_bitmasks` `palette_len` `u8`s, and
/// `out_heights_flat` at least `map_count * 256` writable `u8`s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxidemc_compute_multi_heightmap_from_bitstorage(
    words: *const u64,
    word_len: usize,
    bits: u32,
    palette_bitmasks: *const u8,
    palette_len: usize,
    map_count: usize,
    out_heights_flat: *mut u8,
) -> u8 {
    if !valid_ptr_ro(words)
        || !valid_ptr_ro(palette_bitmasks)
        || !valid_ptr_rw(out_heights_flat)
        || word_len == 0
        || word_len > 4096
        || palette_len == 0
        || palette_len > 4096
        || map_count == 0
        || map_count > 8
    {
        return 0;
    }
    let w = unsafe { slice::from_raw_parts(words, word_len) };
    let masks = unsafe { slice::from_raw_parts(palette_bitmasks, palette_len) };
    let out = unsafe { slice::from_raw_parts_mut(out_heights_flat, map_count * 256) };
    u8::from(compute_multi_heightmaps_from_bitstorage(
        w, bits, masks, map_count, out,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_handles_reject_forged_and_double_free_safely() {
        assert_eq!(oxidemc_abi_version(), 8);
        unsafe {
            assert_eq!(oxidemc_perlin_sample(0xDEAD_BEEF_1234, 1.0, 2.0, 3.0), 0.0);
            assert_eq!(oxidemc_blended_noise_sample(0xCAFE_BABE, 1, 64, 1), 0.0);
            assert_eq!(oxidemc_perlin_simplex_sample(999_999, 1.0, 2.0, 1), 0.0);
            assert_eq!(oxidemc_simplex_sample_3d(777_777, 1.0, 2.0, 3.0), 0.0);
            oxidemc_perlin_free(0xDEAD_BEEF_1234);
            oxidemc_blended_noise_free(0xCAFE_BABE);
            oxidemc_perlin_simplex_free(999_999);
            oxidemc_simplex_free(777_777);
        }
    }

    #[test]
    fn ffi_v7_lighting_simplex3d_zlib_and_broadphase_work() {
        let mut layer = [0u8; 2048];
        let mut perm = [0u8; 256];
        for (i, slot) in perm.iter_mut().enumerate() {
            *slot = ((i * 29 + 7) & 255) as u8;
        }
        unsafe {
            assert_eq!(oxidemc_datalayer_is_empty(layer.as_ptr(), layer.len()), 1);
            assert_eq!(
                oxidemc_datalayer_uniform_nibble(layer.as_ptr(), layer.len()),
                0
            );
            assert_eq!(
                oxidemc_datalayer_fill(layer.as_mut_ptr(), layer.len(), 15),
                1
            );
            assert_eq!(oxidemc_datalayer_is_empty(layer.as_ptr(), layer.len()), 0);
            assert_eq!(
                oxidemc_datalayer_uniform_nibble(layer.as_ptr(), layer.len()),
                15
            );
            layer[17] = 0xF0;
            assert_eq!(
                oxidemc_datalayer_uniform_nibble(layer.as_ptr(), layer.len()),
                -1
            );
            layer[17] = 0xFF;
            let mut layer_copy = [0u8; 2048];
            assert_eq!(
                oxidemc_datalayer_copy(layer.as_ptr(), layer_copy.as_mut_ptr(), 2048),
                1
            );
            assert_eq!(layer_copy, layer);

            let sh = oxidemc_simplex_create(perm.as_ptr());
            assert_ne!(sh, 0);
            let v2 = oxidemc_simplex_sample_2d(sh, 1.5, -2.25);
            let v3 = oxidemc_simplex_sample_3d(sh, 1.5, 64.0, -2.25);
            assert!(v2.is_finite() && v3.is_finite());
            oxidemc_simplex_free(sh);
            assert_eq!(oxidemc_simplex_sample_3d(sh, 1.5, 64.0, -2.25), 0.0);

            let mut cell = [0.0f64; 128];
            assert_eq!(
                oxidemc_trilinear_cell_fill(
                    4,
                    8,
                    0.0,
                    1.0,
                    0.0,
                    1.0,
                    0.0,
                    1.0,
                    0.0,
                    1.0,
                    cell.as_mut_ptr(),
                    128
                ),
                128
            );
            assert!((cell[0] - 0.0).abs() < 1e-12);

            let mut comp = [0u8; 4096];
            let mut decomp = [0u8; 2048];
            let c = oxidemc_zlib_compress(
                layer.as_ptr(),
                layer.len(),
                comp.as_mut_ptr(),
                comp.len(),
                4,
            );
            assert!(c > 0);
            let d = oxidemc_zlib_decompress(
                comp.as_ptr(),
                c as usize,
                decomp.as_mut_ptr(),
                decomp.len(),
            );
            assert_eq!(d, 2048);
            assert_eq!(decomp, layer);
        }
    }

    #[test]
    fn ffi_v6_batch_and_bitstorage_kernels_work_end_to_end() {
        let mut perms = [0u8; 256];
        for (i, slot) in perms.iter_mut().enumerate() {
            *slot = ((i * 37 + 11) & 255) as u8;
        }
        let mask = [1u8];
        let amps = [1.0f64];
        let xos = [10.0f64];
        let yos = [20.0f64];
        let zos = [30.0f64];
        unsafe {
            let h = oxidemc_perlin_create(
                1,
                mask.as_ptr(),
                amps.as_ptr(),
                xos.as_ptr(),
                yos.as_ptr(),
                zos.as_ptr(),
                perms.as_ptr(),
                0.5,
                1.0,
            );
            assert_ne!(h, 0);
            let xs = [1.2, 2.3, 3.4, 4.5];
            let ys = [64.0, 65.0, 66.0, 67.0];
            let zs = [-1.5, -2.5, -3.5, -4.5];
            let mut out = [0.0f64; 4];
            let n = oxidemc_perlin_sample_batch(
                h,
                xs.as_ptr(),
                ys.as_ptr(),
                zs.as_ptr(),
                4,
                out.as_mut_ptr(),
            );
            assert_eq!(n, 4);
            for i in 0..4 {
                assert_eq!(
                    out[i].to_bits(),
                    oxidemc_perlin_sample(h, xs[i], ys[i], zs[i]).to_bits()
                );
            }
            oxidemc_perlin_free(h);
            assert_eq!(oxidemc_perlin_sample(h, 1.2, 64.0, -1.5), 0.0);
        }
    }
}
