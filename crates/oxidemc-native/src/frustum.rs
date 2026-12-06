//! Gribb–Hartmann Frustum Extraction & Fast P-Vertex AABB Culling.
//!
//! Uses Structure-of-Arrays (SoA) batch testing so auto-vectorization (SSE2/AVX2/NEON)
//! evaluates thousands of chunk sections per millisecond without JVM heap allocations.

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Plane {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
}

impl Plane {
    #[inline]
    pub fn normalized(a: f32, b: f32, c: f32, d: f32) -> Self {
        let inv_len = 1.0 / (a * a + b * b + c * c).sqrt().max(1e-12);
        Self {
            a: a * inv_len,
            b: b * inv_len,
            c: c * inv_len,
            d: d * inv_len,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Frustum {
    /// Left, Right, Bottom, Top, Near, Far
    pub planes: [Plane; 6],
}

impl Frustum {
    /// Extract 6 normalized frustum planes from a column-major 4×4 Model-View-Projection matrix
    /// (OpenGL / LWJGL / JOML layout) using the Gribb–Hartmann method.
    pub fn from_mvp_col_major(m: &[f32; 16]) -> Self {
        // Row r of column-major matrix: [m[r], m[4+r], m[8+r], m[12+r]]
        let row = |r: usize| [m[r], m[4 + r], m[8 + r], m[12 + r]];
        let r0 = row(0);
        let r1 = row(1);
        let r2 = row(2);
        let r3 = row(3);

        let add = |u: [f32; 4], v: [f32; 4]| {
            Plane::normalized(u[0] + v[0], u[1] + v[1], u[2] + v[2], u[3] + v[3])
        };
        let sub = |u: [f32; 4], v: [f32; 4]| {
            Plane::normalized(u[0] - v[0], u[1] - v[1], u[2] - v[2], u[3] - v[3])
        };

        Self {
            planes: [
                add(r3, r0), // Left
                sub(r3, r0), // Right
                add(r3, r1), // Bottom
                sub(r3, r1), // Top
                add(r3, r2), // Near
                sub(r3, r2), // Far
            ],
        }
    }

    /// Fast branch-minimized AABB-vs-Frustum test using the positive vertex (p-vertex).
    /// Returns `true` if the AABB intersects or is fully inside the frustum.
    #[inline]
    pub fn intersects_aabb(
        &self,
        min_x: f32,
        min_y: f32,
        min_z: f32,
        max_x: f32,
        max_y: f32,
        max_z: f32,
    ) -> bool {
        for p in &self.planes {
            let px = if p.a >= 0.0 { max_x } else { min_x };
            let py = if p.b >= 0.0 { max_y } else { min_y };
            let pz = if p.c >= 0.0 { max_z } else { min_z };
            if p.a * px + p.b * py + p.c * pz + p.d < 0.0 {
                return false;
            }
        }
        true
    }

    /// Batch-test `N` chunk sections (16×16×16 cubes given by origin `[x, y, z]`),
    /// writing `1` (visible) or `0` (culled) to `out_visible`. Returns number of visible chunks.
    pub fn cull_sections_batch(
        &self,
        origins_x: &[f32],
        origins_y: &[f32],
        origins_z: &[f32],
        section_size: f32,
        out_visible: &mut [u8],
    ) -> usize {
        let count = origins_x
            .len()
            .min(origins_y.len())
            .min(origins_z.len())
            .min(out_visible.len());
        let mut visible = 0usize;
        for i in 0..count {
            let x = origins_x[i];
            let y = origins_y[i];
            let z = origins_z[i];
            let ok = self.intersects_aabb(
                x,
                y,
                z,
                x + section_size,
                y + section_size,
                z + section_size,
            );
            out_visible[i] = u8::from(ok);
            visible += usize::from(ok);
        }
        visible
    }

    /// Combined **Spherical Fog + Gribb–Hartmann Frustum** batch culling.
    ///
    /// Rejects diagonal corner chunks whose closest AABB point lies strictly beyond `fog_radius`
    /// (`1 - π/4 ≈ 21.5%` fewer chunks on square render grids, zero visual loss inside fog).
    #[allow(clippy::too_many_arguments)]
    pub fn cull_sections_sphere_frustum(
        &self,
        cam_x: f32,
        cam_y: f32,
        cam_z: f32,
        fog_radius: f32,
        origins_x: &[f32],
        origins_y: &[f32],
        origins_z: &[f32],
        section_size: f32,
        out_visible: &mut [u8],
    ) -> usize {
        let count = origins_x
            .len()
            .min(origins_y.len())
            .min(origins_z.len())
            .min(out_visible.len());
        let fog_r2 = fog_radius * fog_radius;
        let mut visible = 0usize;

        for i in 0..count {
            let x0 = origins_x[i];
            let y0 = origins_y[i];
            let z0 = origins_z[i];
            let x1 = x0 + section_size;
            let y1 = y0 + section_size;
            let z1 = z0 + section_size;

            // Closest point on AABB to camera
            let dx = cam_x.clamp(x0, x1) - cam_x;
            let dy = cam_y.clamp(y0, y1) - cam_y;
            let dz = cam_z.clamp(z0, z1) - cam_z;
            let dist_sq = dx * dx + dy * dy + dz * dz;

            let ok = dist_sq <= fog_r2 && self.intersects_aabb(x0, y0, z0, x1, y1, z1);
            out_visible[i] = u8::from(ok);
            visible += usize::from(ok);
        }
        visible
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frustum_culls_behind_and_outside_chunks() {
        // Simple orthographic-like clip cube [-100, 100]^3 in NDC: scale = 1/100
        let s = 0.01_f32;
        let mvp: [f32; 16] = [
            s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let frustum = Frustum::from_mvp_col_major(&mvp);
        let xs = [0.0, 250.0, -50.0, -300.0];
        let ys = [0.0, 0.0, 10.0, 0.0];
        let zs = [0.0, 0.0, 20.0, 0.0];
        let mut vis = [0u8; 4];

        let count = frustum.cull_sections_batch(&xs, &ys, &zs, 16.0, &mut vis);
        assert_eq!(count, 2);
        assert_eq!(vis, [1, 0, 1, 0]);
    }

    #[test]
    fn spherical_fog_culls_corner_chunks_inside_frustum() {
        let s = 0.005_f32; // wide clip cube [-200, 200]^3
        let mvp: [f32; 16] = [
            s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let frustum = Frustum::from_mvp_col_major(&mvp);
        // Chunk 0 near origin (inside fog radius 100), Chunk 1 at diagonal corner (110, 0, 110) ~155 blocks away
        let xs = [0.0, 110.0];
        let ys = [0.0, 0.0];
        let zs = [0.0, 110.0];
        let mut vis = [0u8; 2];

        let kept = frustum
            .cull_sections_sphere_frustum(0.0, 0.0, 0.0, 100.0, &xs, &ys, &zs, 16.0, &mut vis);
        assert_eq!(kept, 1);
        assert_eq!(vis, [1, 0]);
    }
}
