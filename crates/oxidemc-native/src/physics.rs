//! SIMD-friendly Structure-of-Arrays (SoA) AABB broadphase & distance-squared batch filtering.
//!
//! Designed for entity collision broadphase, particle culling, and block-entity range checks.

/// Test a query AABB `(q_min, q_max)` against `count` SoA AABBs and write intersecting indices into `out_indices`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn aabb_intersect_batch(
    q_min_x: f64,
    q_min_y: f64,
    q_min_z: f64,
    q_max_x: f64,
    q_max_y: f64,
    q_max_z: f64,
    min_xs: &[f64],
    min_ys: &[f64],
    min_zs: &[f64],
    max_xs: &[f64],
    max_ys: &[f64],
    max_zs: &[f64],
    out_indices: &mut [i32],
) -> usize {
    let count = min_xs
        .len()
        .min(min_ys.len())
        .min(min_zs.len())
        .min(max_xs.len())
        .min(max_ys.len())
        .min(max_zs.len());
    let cap = out_indices.len();
    let mut hits = 0usize;

    for i in 0..count {
        let overlaps = max_xs[i] > q_min_x
            && min_xs[i] < q_max_x
            && max_ys[i] > q_min_y
            && min_ys[i] < q_max_y
            && max_zs[i] > q_min_z
            && min_zs[i] < q_max_z;
        if overlaps {
            if hits < cap {
                out_indices[hits] = i as i32;
            }
            hits += 1;
        }
    }
    hits.min(cap)
}

/// Filter `count` 3D points by squared distance from `(cx, cy, cz)`: sets `out_mask[i] = 1` when
/// `dist_sq <= max_dist_sq`, `0` otherwise. Returns total count of points within range.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn distance_sq_filter_batch(
    cx: f64,
    cy: f64,
    cz: f64,
    max_dist_sq: f64,
    xs: &[f64],
    ys: &[f64],
    zs: &[f64],
    out_mask: &mut [u8],
) -> usize {
    let count = xs.len().min(ys.len()).min(zs.len()).min(out_mask.len());
    let mut kept = 0usize;
    for i in 0..count {
        let dx = xs[i] - cx;
        let dy = ys[i] - cy;
        let dz = zs[i] - cz;
        let d2 = dx * dx + dy * dy + dz * dz;
        let keep = u8::from(d2 <= max_dist_sq);
        out_mask[i] = keep;
        kept += keep as usize;
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadphase_aabb_and_distance_filter_are_exact() {
        let min_xs = [0.0, 10.0, 1.5, -5.0];
        let min_ys = [0.0, 10.0, 0.5, -5.0];
        let min_zs = [0.0, 10.0, 1.5, -5.0];
        let max_xs = [2.0, 12.0, 3.0, -4.0];
        let max_ys = [2.0, 12.0, 2.5, -4.0];
        let max_zs = [2.0, 12.0, 3.0, -4.0];
        let mut hits = [0i32; 4];
        let n = aabb_intersect_batch(
            1.0, 1.0, 1.0, 2.5, 2.5, 2.5, &min_xs, &min_ys, &min_zs, &max_xs, &max_ys, &max_zs,
            &mut hits,
        );
        assert_eq!(n, 2);
        assert_eq!(&hits[..2], &[0, 2]);

        let mut mask = [0u8; 4];
        let kept =
            distance_sq_filter_batch(0.0, 0.0, 0.0, 9.0, &min_xs, &min_ys, &min_zs, &mut mask);
        assert_eq!(kept, 2);
        assert_eq!(mask, [1, 0, 1, 0]);
    }
}
