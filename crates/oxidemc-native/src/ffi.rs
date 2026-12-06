//! Stable C ABI (`extern "C"`) entry points for Java 25 Project Panama FFM API (`java.lang.foreign`).
//!
//! All functions validate null pointers and buffer lengths safely before dereferencing.

use crate::ABI_VERSION;
use crate::frustum::Frustum;
use crate::greedy_mesh::{GreedyQuad, SECTION_VOLUME, greedy_mesh_section};
use crate::morton::morton3d_encode;
use crate::occlusion::is_ray_occluded;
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

    let mut temp = Vec::with_capacity(out_capacity.min(1024));
    greedy_mesh_section(voxel_arr, &mut temp);

    let to_copy = temp.len().min(out_capacity);
    let out_slice = unsafe { slice::from_raw_parts_mut(out_quads, to_copy) };
    out_slice.copy_from_slice(&temp[..to_copy]);
    to_copy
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
