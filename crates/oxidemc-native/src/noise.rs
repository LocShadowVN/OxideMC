//! IEEE-754 Bit-Exact Rust Implementation of Minecraft's Improved Perlin & Multi-Octave Noise.
//!
//! Eliminates JVM object pointer-chasing across `ImprovedNoise[]` octaves, `byte[] p` bounds checks,
//! and `DoubleList` virtual dispatch during world/chunk/biome generation while keeping **100% seed-exact**
//! vanilla terrain parity.

/// Exact 16-entry `SimplexNoise.GRADIENT` table used by Minecraft's `ImprovedNoise.gradDot`.
const GRADIENT: [[f64; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, -1.0],
];

const ROUND_OFF: f64 = 33_554_432.0;

/// Exact coordinate scaling factor used by Minecraft's `NormalNoise.getValue(x, y, z)`.
pub const NORMAL_NOISE_INPUT_FACTOR: f64 = 1.018_126_888_217_522_7;

#[inline(always)]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline(always)]
fn lerp(delta: f64, start: f64, end: f64) -> f64 {
    start + delta * (end - start)
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn lerp3(
    dx: f64,
    dy: f64,
    dz: f64,
    v000: f64,
    v100: f64,
    v010: f64,
    v110: f64,
    v001: f64,
    v101: f64,
    v011: f64,
    v111: f64,
) -> f64 {
    let x00 = lerp(dx, v000, v100);
    let x10 = lerp(dx, v010, v110);
    let x01 = lerp(dx, v001, v101);
    let x11 = lerp(dx, v011, v111);
    let y0 = lerp(dy, x00, x10);
    let y1 = lerp(dy, x01, x11);
    lerp(dz, y0, y1)
}

#[inline(always)]
fn grad_dot(hash: u8, x: f64, y: f64, z: f64) -> f64 {
    let g = GRADIENT[(hash & 15) as usize];
    g[0] * x + g[1] * y + g[2] * z
}

/// Exact `PerlinNoise.wrap(double)` coordinate wrap preventing Far Lands precision drift.
#[inline(always)]
pub fn wrap_coord(v: f64) -> f64 {
    v - (v / ROUND_OFF + 0.5).floor() * ROUND_OFF
}

/// Evaluate a single Minecraft `ImprovedNoise.noise(x, y, z, yScale, yMax)` sample.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn improved_noise_sample(
    perm: &[u8; 256],
    xo: f64,
    yo: f64,
    zo: f64,
    x: f64,
    y: f64,
    z: f64,
    y_scale: f64,
    y_max: f64,
) -> f64 {
    let dx = x + xo;
    let dy = y + yo;
    let dz = z + zo;

    let ix = dx.floor() as i32;
    let iy = dy.floor() as i32;
    let iz = dz.floor() as i32;

    let fx = dx - (ix as f64);
    let fy = dy - (iy as f64);
    let fz = dz - (iz as f64);

    let y_fudge = if y_scale != 0.0 {
        let clamped = if y_max >= 0.0 && y_max < fy {
            y_max
        } else {
            fy
        };
        (clamped / y_scale + 1.0e-7_f64).floor() * y_scale
    } else {
        0.0
    };

    let fy_adj = fy - y_fudge;

    let p = |idx: i32| perm[(idx & 255) as usize] as i32;

    let a = p(ix) + iy;
    let aa = p(a) + iz;
    let ab = p(a + 1) + iz;
    let b = p(ix + 1) + iy;
    let ba = p(b) + iz;
    let bb = p(b + 1) + iz;

    let v000 = grad_dot(perm[(aa & 255) as usize], fx, fy_adj, fz);
    let v100 = grad_dot(perm[(ba & 255) as usize], fx - 1.0, fy_adj, fz);
    let v010 = grad_dot(perm[(ab & 255) as usize], fx, fy_adj - 1.0, fz);
    let v110 = grad_dot(perm[(bb & 255) as usize], fx - 1.0, fy_adj - 1.0, fz);
    let v001 = grad_dot(perm[((aa + 1) & 255) as usize], fx, fy_adj, fz - 1.0);
    let v101 = grad_dot(perm[((ba + 1) & 255) as usize], fx - 1.0, fy_adj, fz - 1.0);
    let v011 = grad_dot(perm[((ab + 1) & 255) as usize], fx, fy_adj - 1.0, fz - 1.0);
    let v111 = grad_dot(
        perm[((bb + 1) & 255) as usize],
        fx - 1.0,
        fy_adj - 1.0,
        fz - 1.0,
    );

    let u = fade(fx);
    let v = fade(fy);
    let w = fade(fz);

    lerp3(u, v, w, v000, v100, v010, v110, v001, v101, v011, v111)
}

#[derive(Clone)]
pub struct CompiledOctave {
    pub freq: f64,
    pub value_scale: f64,
    pub amplitude: f64,
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
    pub perm: [u8; 256],
}

/// Cache-contiguous multi-octave `PerlinNoise` compiled once at construction and sampled lock-free.
pub struct CompiledPerlinNoise {
    pub octaves: Vec<CompiledOctave>,
}

impl CompiledPerlinNoise {
    /// Compile active octaves from flattened arrays matching `PerlinNoise`.
    /// `present_mask[i] != 0` marks a non-null octave slot at index `i`.
    #[allow(clippy::too_many_arguments)]
    pub fn from_octaves(
        count: usize,
        present_mask: &[u8],
        amplitudes: &[f64],
        xos: &[f64],
        yos: &[f64],
        zos: &[f64],
        perms: &[u8],
        lowest_freq_input: f64,
        lowest_freq_value: f64,
    ) -> Option<Self> {
        if count == 0
            || present_mask.len() < count
            || amplitudes.len() < count
            || xos.len() < count
            || yos.len() < count
            || zos.len() < count
            || perms.len() < count * 256
        {
            return None;
        }
        let mut octaves = Vec::with_capacity(count);
        let mut freq = lowest_freq_input;
        let mut val_factor = lowest_freq_value;
        for i in 0..count {
            if present_mask[i] != 0 {
                let mut perm = [0u8; 256];
                perm.copy_from_slice(&perms[i * 256..(i + 1) * 256]);
                octaves.push(CompiledOctave {
                    freq,
                    value_scale: val_factor,
                    amplitude: amplitudes[i],
                    xo: xos[i],
                    yo: yos[i],
                    zo: zos[i],
                    perm,
                });
            }
            freq *= 2.0;
            val_factor /= 2.0;
        }
        Some(Self { octaves })
    }

    /// Exact equivalent of `PerlinNoise.getValue(double x, double y, double z)`.
    #[inline]
    pub fn sample_3d(&self, x: f64, y: f64, z: f64) -> f64 {
        let mut total = 0.0;
        for oct in &self.octaves {
            let n = improved_noise_sample(
                &oct.perm,
                oct.xo,
                oct.yo,
                oct.zo,
                wrap_coord(x * oct.freq),
                wrap_coord(y * oct.freq),
                wrap_coord(z * oct.freq),
                0.0,
                0.0,
            );
            total += oct.amplitude * n * oct.value_scale;
        }
        total
    }

    /// Exact equivalent of `PerlinNoise.getValue(x, y, z, yScale, yMax, useFixedY)`.
    #[inline]
    pub fn sample_3d_ex(
        &self,
        x: f64,
        y: f64,
        z: f64,
        y_scale: f64,
        y_max: f64,
        use_fixed_y: bool,
    ) -> f64 {
        let mut total = 0.0;
        for oct in &self.octaves {
            let wy = if use_fixed_y {
                -oct.yo
            } else {
                wrap_coord(y * oct.freq)
            };
            let n = improved_noise_sample(
                &oct.perm,
                oct.xo,
                oct.yo,
                oct.zo,
                wrap_coord(x * oct.freq),
                wy,
                wrap_coord(z * oct.freq),
                y_scale * oct.freq,
                y_max * oct.freq,
            );
            total += oct.amplitude * n * oct.value_scale;
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn improved_noise_is_deterministic_and_bounded() {
        let mut perm = [0u8; 256];
        for (i, slot) in perm.iter_mut().enumerate() {
            *slot = ((i * 73 + 19) & 255) as u8;
        }
        let a = improved_noise_sample(&perm, 12.5, 44.25, 91.75, 3.25, 64.0, -12.5, 0.0, 0.0);
        let b = improved_noise_sample(&perm, 12.5, 44.25, 91.75, 3.25, 64.0, -12.5, 0.0, 0.0);
        assert_eq!(a.to_bits(), b.to_bits());
        assert!((-1.5..=1.5).contains(&a));
    }

    #[test]
    fn compiled_perlin_matches_manual_octave_sum() {
        let mut p0 = [0u8; 256];
        let mut p1 = [0u8; 256];
        for i in 0..256 {
            p0[i] = (i as u8).wrapping_mul(31).wrapping_add(7);
            p1[i] = (i as u8).wrapping_mul(17).wrapping_add(101);
        }
        let mut perms = Vec::with_capacity(768);
        perms.extend_from_slice(&p0);
        perms.extend_from_slice(&[0u8; 256]); // skipped null octave
        perms.extend_from_slice(&p1);

        let compiled = CompiledPerlinNoise::from_octaves(
            3,
            &[1, 0, 1],
            &[1.0, 0.5, 0.75],
            &[10.0, 0.0, 20.0],
            &[5.0, 0.0, 15.0],
            &[2.0, 0.0, 8.0],
            &perms,
            0.25,
            0.5,
        )
        .unwrap();

        let got = compiled.sample_3d(123.45, 67.89, -42.125);
        let expected =
            1.0 * improved_noise_sample(
                &p0,
                10.0,
                5.0,
                2.0,
                wrap_coord(123.45 * 0.25),
                wrap_coord(67.89 * 0.25),
                wrap_coord(-42.125 * 0.25),
                0.0,
                0.0,
            ) * 0.5
                + 0.75
                    * improved_noise_sample(
                        &p1,
                        20.0,
                        15.0,
                        8.0,
                        wrap_coord(123.45 * 1.0),
                        wrap_coord(67.89 * 1.0),
                        wrap_coord(-42.125 * 1.0),
                        0.0,
                        0.0,
                    )
                    * 0.125;
        assert_eq!(got.to_bits(), expected.to_bits());
    }

    #[test]
    fn fused_normal_noise_matches_two_perlin_samplers_bit_exact() {
        let mut p = [0u8; 512];
        for (i, slot) in p.iter_mut().enumerate() {
            *slot = ((i * 29 + 11) & 255) as u8;
        }
        let first = CompiledPerlinNoise::from_octaves(
            2,
            &[1, 1],
            &[1.0, 0.5],
            &[3.5, 11.2],
            &[7.1, 19.8],
            &[2.3, 41.0],
            &p,
            0.25,
            0.5,
        )
        .unwrap();
        let second = CompiledPerlinNoise::from_octaves(
            2,
            &[1, 1],
            &[1.0, 0.5],
            &[17.4, 29.1],
            &[13.6, 5.4],
            &[8.9, 63.2],
            &p,
            0.25,
            0.5,
        )
        .unwrap();
        let (x, y, z, vf) = (45.25, 68.5, -19.75, 0.166_666_666_666_666_66);
        let expected = (first.sample_3d(x, y, z)
            + second.sample_3d(
                x * NORMAL_NOISE_INPUT_FACTOR,
                y * NORMAL_NOISE_INPUT_FACTOR,
                z * NORMAL_NOISE_INPUT_FACTOR,
            ))
            * vf;
        let h1 = Box::into_raw(Box::new(first)) as usize as u64;
        let h2 = Box::into_raw(Box::new(second)) as usize as u64;
        let got = unsafe { crate::ffi::oxidemc_normal_noise_sample(h1, h2, vf, x, y, z) };
        unsafe {
            crate::ffi::oxidemc_perlin_free(h1);
            crate::ffi::oxidemc_perlin_free(h2);
        }
        assert_eq!(got.to_bits(), expected.to_bits());
    }
}
