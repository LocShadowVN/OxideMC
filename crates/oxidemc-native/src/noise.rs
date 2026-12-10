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

/// Exact IEEE-754 `Math.sqrt(3.0)` and 2D/3D Simplex skew constants matching Mojang `SimplexNoise`.
const SQRT_3: f64 = 1.732_050_807_568_877_2;
const F2: f64 = 0.5 * (SQRT_3 - 1.0);
const G2: f64 = (3.0 - SQRT_3) / 6.0;
const F3: f64 = 1.0 / 3.0;
const G3: f64 = 1.0 / 6.0;

#[inline(always)]
fn clamped_lerp(start: f64, end: f64, delta: f64) -> f64 {
    if delta < 0.0 {
        start
    } else if delta > 1.0 {
        end
    } else {
        lerp(delta, start, end)
    }
}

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

    /// Batch-evaluate `count` 3D coordinates into `out` in one FFM call.
    #[inline]
    pub fn sample_3d_batch(&self, xs: &[f64], ys: &[f64], zs: &[f64], out: &mut [f64]) -> usize {
        let count = xs.len().min(ys.len()).min(zs.len()).min(out.len());
        for i in 0..count {
            out[i] = self.sample_3d(xs[i], ys[i], zs[i]);
        }
        count
    }

    /// Batch-evaluate fused dual-Perlin `NormalNoise` across `count` coordinates in one FFM call.
    #[inline]
    pub fn sample_normal_batch(
        &self,
        second: &Self,
        value_factor: f64,
        xs: &[f64],
        ys: &[f64],
        zs: &[f64],
        out: &mut [f64],
    ) -> usize {
        let count = xs.len().min(ys.len()).min(zs.len()).min(out.len());
        for i in 0..count {
            let x = xs[i];
            let y = ys[i];
            let z = zs[i];
            let d = x * NORMAL_NOISE_INPUT_FACTOR;
            let e = y * NORMAL_NOISE_INPUT_FACTOR;
            let f = z * NORMAL_NOISE_INPUT_FACTOR;
            out[i] = (self.sample_3d(x, y, z) + second.sample_3d(d, e, f)) * value_factor;
        }
        count
    }
}

/// Exact 2D `SimplexNoise.getValue(double x, double y)` matching Mojang's `SimplexNoise`.
#[inline]
pub fn simplex_noise_2d(perm: &[u8; 256], x: f64, y: f64) -> f64 {
    let s = (x + y) * F2;
    let i = (x + s).floor() as i32;
    let j = (y + s).floor() as i32;
    let t = (i + j) as f64 * G2;
    let x0 = x - (i as f64 - t);
    let y0 = y - (j as f64 - t);

    let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };

    let x1 = x0 - i1 as f64 + G2;
    let y1 = y0 - j1 as f64 + G2;
    let x2 = x0 - 1.0 + 2.0 * G2;
    let y2 = y0 - 1.0 + 2.0 * G2;

    let ii = i & 255;
    let jj = j & 255;
    let p = |idx: i32| perm[(idx & 255) as usize] as i32;

    let gi0 = (p(ii + p(jj)) % 12) as usize;
    let gi1 = (p(ii + i1 + p(jj + j1)) % 12) as usize;
    let gi2 = (p(ii + 1 + p(jj + 1)) % 12) as usize;

    let corner = |gi: usize, cx: f64, cy: f64| -> f64 {
        let mut d = 0.5 - cx * cx - cy * cy;
        if d < 0.0 {
            0.0
        } else {
            d *= d;
            let g = GRADIENT[gi];
            d * d * (g[0] * cx + g[1] * cy)
        }
    };

    70.0 * (corner(gi0, x0, y0) + corner(gi1, x1, y1) + corner(gi2, x2, y2))
}

/// Exact 3D `SimplexNoise.getValue(double x, double y, double z)` matching Mojang's `SimplexNoise`.
#[inline]
pub fn simplex_noise_3d(perm: &[u8; 256], x: f64, y: f64, z: f64) -> f64 {
    let s = (x + y + z) * F3;
    let i = (x + s).floor() as i32;
    let j = (y + s).floor() as i32;
    let k = (z + s).floor() as i32;
    let t = (i + j + k) as f64 * G3;
    let x0 = x - (i as f64 - t);
    let y0 = y - (j as f64 - t);
    let z0 = z - (k as f64 - t);

    let (i1, j1, k1, i2, j2, k2) = if x0 >= y0 {
        if y0 >= z0 {
            (1, 0, 0, 1, 1, 0)
        } else if x0 >= z0 {
            (1, 0, 0, 1, 0, 1)
        } else {
            (0, 0, 1, 1, 0, 1)
        }
    } else if y0 < z0 {
        (0, 0, 1, 0, 1, 1)
    } else if x0 < z0 {
        (0, 1, 0, 0, 1, 1)
    } else {
        (0, 1, 0, 1, 1, 0)
    };

    let x1 = x0 - i1 as f64 + G3;
    let y1 = y0 - j1 as f64 + G3;
    let z1 = z0 - k1 as f64 + G3;
    let x2 = x0 - i2 as f64 + 2.0 * G3;
    let y2 = y0 - j2 as f64 + 2.0 * G3;
    let z2 = z0 - k2 as f64 + 2.0 * G3;
    let x3 = x0 - 1.0 + 3.0 * G3;
    let y3 = y0 - 1.0 + 3.0 * G3;
    let z3 = z0 - 1.0 + 3.0 * G3;

    let ii = i & 255;
    let jj = j & 255;
    let kk = k & 255;
    let p = |idx: i32| perm[(idx & 255) as usize] as i32;

    let gi0 = (p(ii + p(jj + p(kk))) % 12) as usize;
    let gi1 = (p(ii + i1 + p(jj + j1 + p(kk + k1))) % 12) as usize;
    let gi2 = (p(ii + i2 + p(jj + j2 + p(kk + k2))) % 12) as usize;
    let gi3 = (p(ii + 1 + p(jj + 1 + p(kk + 1))) % 12) as usize;

    let corner = |gi: usize, cx: f64, cy: f64, cz: f64| -> f64 {
        let mut d = 0.6 - cx * cx - cy * cy - cz * cz;
        if d < 0.0 {
            0.0
        } else {
            d *= d;
            let g = GRADIENT[gi];
            d * d * (g[0] * cx + g[1] * cy + g[2] * cz)
        }
    };

    32.0 * (corner(gi0, x0, y0, z0)
        + corner(gi1, x1, y1, z1)
        + corner(gi2, x2, y2, z2)
        + corner(gi3, x3, y3, z3))
}

/// Compiled single-octave `SimplexNoise` handle for 2D & 3D End/terrain evaluation.
pub struct CompiledSimplexNoise {
    pub perm: [u8; 256],
}

impl CompiledSimplexNoise {
    pub fn from_perm(perm: &[u8]) -> Option<Self> {
        if perm.len() < 256 {
            return None;
        }
        let mut arr = [0u8; 256];
        arr.copy_from_slice(&perm[..256]);
        Some(Self { perm: arr })
    }

    #[inline]
    pub fn sample_2d(&self, x: f64, y: f64) -> f64 {
        simplex_noise_2d(&self.perm, x, y)
    }

    #[inline]
    pub fn sample_3d(&self, x: f64, y: f64, z: f64) -> f64 {
        simplex_noise_3d(&self.perm, x, y, z)
    }
}

/// Batch 3D trilinear interpolation across a `NoiseChunk` cell (`cell_w × cell_h × cell_w`, Y-major then X then Z).
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn trilinear_cell_fill(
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
    out: &mut [f64],
) -> usize {
    if cell_w == 0 || cell_h == 0 || cell_w > 32 || cell_h > 32 {
        return 0;
    }
    let total = cell_w * cell_h * cell_w;
    if out.len() < total {
        return 0;
    }
    let inv_w = 1.0 / (cell_w as f64);
    let inv_h = 1.0 / (cell_h as f64);
    let mut idx = 0usize;
    for y in 0..cell_h {
        let dy = (y as f64) * inv_h;
        let y00 = lerp(dy, v000, v010);
        let y10 = lerp(dy, v100, v110);
        let y01 = lerp(dy, v001, v011);
        let y11 = lerp(dy, v101, v111);
        for x in 0..cell_w {
            let dx = (x as f64) * inv_w;
            let xy0 = lerp(dx, y00, y10);
            let xy1 = lerp(dx, y01, y11);
            for z in 0..cell_w {
                let dz = (z as f64) * inv_w;
                out[idx] = lerp(dz, xy0, xy1);
                idx += 1;
            }
        }
    }
    total
}

#[derive(Clone)]
pub struct CompiledSimplexOctave {
    pub freq: f64,
    pub value_scale: f64,
    pub xo: f64,
    pub yo: f64,
    pub perm: [u8; 256],
}

/// Cache-contiguous multi-octave `PerlinSimplexNoise` compiled once and sampled lock-free.
pub struct CompiledPerlinSimplexNoise {
    pub octaves: Vec<CompiledSimplexOctave>,
}

impl CompiledPerlinSimplexNoise {
    pub fn from_octaves(
        count: usize,
        present_mask: &[u8],
        xos: &[f64],
        yos: &[f64],
        perms: &[u8],
        highest_freq_input: f64,
        highest_freq_value: f64,
    ) -> Option<Self> {
        if count == 0
            || present_mask.len() < count
            || xos.len() < count
            || yos.len() < count
            || perms.len() < count * 256
        {
            return None;
        }
        let mut octaves = Vec::with_capacity(count);
        let mut freq = highest_freq_input;
        let mut val_factor = highest_freq_value;
        for i in 0..count {
            if present_mask[i] != 0 {
                let mut perm = [0u8; 256];
                perm.copy_from_slice(&perms[i * 256..(i + 1) * 256]);
                octaves.push(CompiledSimplexOctave {
                    freq,
                    value_scale: val_factor,
                    xo: xos[i],
                    yo: yos[i],
                    perm,
                });
            }
            freq /= 2.0;
            val_factor *= 2.0;
        }
        Some(Self { octaves })
    }

    /// Exact equivalent of `PerlinSimplexNoise.getValue(double x, double z, boolean useNoiseOffsets)`.
    #[inline]
    pub fn sample_2d(&self, x: f64, z: f64, use_offsets: bool) -> f64 {
        let mut total = 0.0;
        for oct in &self.octaves {
            let sx = x * oct.freq + if use_offsets { oct.xo } else { 0.0 };
            let sz = z * oct.freq + if use_offsets { oct.yo } else { 0.0 };
            total += simplex_noise_2d(&oct.perm, sx, sz) * oct.value_scale;
        }
        total
    }
    /// Batch-evaluate `count` 2D coordinates for `PerlinSimplexNoise`.
    #[inline]
    pub fn sample_2d_batch(
        &self,
        xs: &[f64],
        zs: &[f64],
        use_offsets: bool,
        out: &mut [f64],
    ) -> usize {
        let count = xs.len().min(zs.len()).min(out.len());
        for i in 0..count {
            out[i] = self.sample_2d(xs[i], zs[i], use_offsets);
        }
        count
    }
}

#[derive(Clone)]
struct BlendedOctave {
    scale: f64,
    /// Exact reciprocal `1.0 / scale` (power-of-two exact in IEEE-754; replaces slow FP division).
    inv_scale: f64,
    xo: f64,
    yo: f64,
    zo: f64,
    perm: [u8; 256],
}

#[derive(Clone)]
struct BlendedLimitPair {
    scale: f64,
    inv_scale: f64,
    min_oct: Option<BlendedOctave>,
    max_oct: Option<BlendedOctave>,
}

/// Fused 40-octave Rust implementation of Minecraft's `BlendedNoise.compute(FunctionContext)`.
///
/// Packs all 8 `mainNoise` + 16 `minLimitNoise` + 16 `maxLimitNoise` octaves into a single
/// L1-cache-resident native handle evaluated in one `Linker.Option.critical(false)` call.
pub struct CompiledBlendedNoise {
    main_octaves: Vec<BlendedOctave>,
    limit_pairs: Vec<BlendedLimitPair>,
    xz_multiplier: f64,
    y_multiplier: f64,
    xz_factor: f64,
    y_factor: f64,
    smear_scale_multiplier: f64,
}

impl CompiledBlendedNoise {
    /// Compile from 40 flattened octave slots ordered as:
    /// - `[0..8]`   = `mainNoise.getOctaveNoise(0..8)`
    /// - `[8..24]`  = `minLimitNoise.getOctaveNoise(0..16)`
    /// - `[24..40]` = `maxLimitNoise.getOctaveNoise(0..16)`
    #[allow(clippy::too_many_arguments)]
    pub fn from_flattened(
        present_mask: &[u8],
        xos: &[f64],
        yos: &[f64],
        zos: &[f64],
        perms: &[u8],
        xz_multiplier: f64,
        y_multiplier: f64,
        xz_factor: f64,
        y_factor: f64,
        smear_scale_multiplier: f64,
    ) -> Option<Self> {
        const TOTAL_SLOTS: usize = 40;
        if present_mask.len() < TOTAL_SLOTS
            || xos.len() < TOTAL_SLOTS
            || yos.len() < TOTAL_SLOTS
            || zos.len() < TOTAL_SLOTS
            || perms.len() < TOTAL_SLOTS * 256
            || xz_factor == 0.0
            || y_factor == 0.0
        {
            return None;
        }

        let load_oct = |slot: usize, scale: f64| -> Option<BlendedOctave> {
            if present_mask[slot] == 0 {
                return None;
            }
            let mut perm = [0u8; 256];
            perm.copy_from_slice(&perms[slot * 256..(slot + 1) * 256]);
            Some(BlendedOctave {
                scale,
                inv_scale: 1.0 / scale,
                xo: xos[slot],
                yo: yos[slot],
                zo: zos[slot],
                perm,
            })
        };

        let mut main_octaves = Vec::with_capacity(8);
        let mut o = 1.0;
        for p in 0..8 {
            if let Some(oct) = load_oct(p, o) {
                main_octaves.push(oct);
            }
            o /= 2.0;
        }

        let mut limit_pairs = Vec::with_capacity(16);
        let mut o = 1.0;
        for r in 0..16 {
            let min_oct = load_oct(8 + r, o);
            let max_oct = load_oct(24 + r, o);
            if min_oct.is_some() || max_oct.is_some() {
                limit_pairs.push(BlendedLimitPair {
                    scale: o,
                    inv_scale: 1.0 / o,
                    min_oct,
                    max_oct,
                });
            }
            o /= 2.0;
        }

        Some(Self {
            main_octaves,
            limit_pairs,
            xz_multiplier,
            y_multiplier,
            xz_factor,
            y_factor,
            smear_scale_multiplier,
        })
    }

    /// Exact equivalent of `BlendedNoise.compute(DensityFunction.FunctionContext)`.
    #[inline]
    pub fn sample(&self, block_x: i32, block_y: i32, block_z: i32) -> f64 {
        let d = (block_x as f64) * self.xz_multiplier;
        let e = (block_y as f64) * self.y_multiplier;
        let f = (block_z as f64) * self.xz_multiplier;
        let g = d / self.xz_factor;
        let h = e / self.y_factor;
        let i = f / self.xz_factor;
        let j = self.y_multiplier * self.smear_scale_multiplier;
        let k = j / self.y_factor;

        let mut n = 0.0;
        for oct in &self.main_octaves {
            let o = oct.scale;
            n += improved_noise_sample(
                &oct.perm,
                oct.xo,
                oct.yo,
                oct.zo,
                wrap_coord(g * o),
                wrap_coord(h * o),
                wrap_coord(i * o),
                k * o,
                h * o,
            ) * oct.inv_scale;
        }

        let q = (n / 10.0 + 1.0) / 2.0;
        let skip_min = q >= 1.0;
        let skip_max = q <= 0.0;

        let mut l = 0.0;
        let mut m = 0.0;
        for pair in &self.limit_pairs {
            let o = pair.scale;
            let inv_o = pair.inv_scale;
            let s = wrap_coord(d * o);
            let t = wrap_coord(e * o);
            let u = wrap_coord(f * o);
            let v = j * o;
            let ey = e * o;
            if !skip_min && let Some(oct) = &pair.min_oct {
                l += improved_noise_sample(&oct.perm, oct.xo, oct.yo, oct.zo, s, t, u, v, ey)
                    * inv_o;
            }
            if !skip_max && let Some(oct) = &pair.max_oct {
                m += improved_noise_sample(&oct.perm, oct.xo, oct.yo, oct.zo, s, t, u, v, ey)
                    * inv_o;
            }
        }

        clamped_lerp(l / 512.0, m / 512.0, q) / 128.0
    }

    /// Batch-evaluate `BlendedNoise.fillArray` across `count` block positions in one FFM call.
    #[inline]
    pub fn sample_batch(&self, bxs: &[i32], bys: &[i32], bzs: &[i32], out: &mut [f64]) -> usize {
        let count = bxs.len().min(bys.len()).min(bzs.len()).min(out.len());
        for i in 0..count {
            out[i] = self.sample(bxs[i], bys[i], bzs[i]);
        }
        count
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
        let mask = [1u8, 1u8];
        let amps = [1.0, 0.5];
        let x1 = [3.5, 11.2];
        let y1 = [7.1, 19.8];
        let z1 = [2.3, 41.0];
        let x2 = [17.4, 29.1];
        let y2 = [13.6, 5.4];
        let z2 = [8.9, 63.2];
        let h1 = unsafe {
            crate::ffi::oxidemc_perlin_create(
                2,
                mask.as_ptr(),
                amps.as_ptr(),
                x1.as_ptr(),
                y1.as_ptr(),
                z1.as_ptr(),
                p.as_ptr(),
                0.25,
                0.5,
            )
        };
        let h2 = unsafe {
            crate::ffi::oxidemc_perlin_create(
                2,
                mask.as_ptr(),
                amps.as_ptr(),
                x2.as_ptr(),
                y2.as_ptr(),
                z2.as_ptr(),
                p.as_ptr(),
                0.25,
                0.5,
            )
        };
        assert_ne!(h1, 0);
        assert_ne!(h2, 0);
        let got = unsafe { crate::ffi::oxidemc_normal_noise_sample(h1, h2, vf, x, y, z) };
        let mut batch_out = [0.0f64; 1];
        let xs_b = [x];
        let ys_b = [y];
        let zs_b = [z];
        let batch_n = unsafe {
            crate::ffi::oxidemc_normal_noise_sample_batch(
                h1,
                h2,
                vf,
                xs_b.as_ptr(),
                ys_b.as_ptr(),
                zs_b.as_ptr(),
                1,
                batch_out.as_mut_ptr(),
            )
        };
        unsafe {
            crate::ffi::oxidemc_perlin_free(h1);
            crate::ffi::oxidemc_perlin_free(h2);
        }
        assert_eq!(got.to_bits(), expected.to_bits());
        assert_eq!(batch_n, 1);
        assert_eq!(batch_out[0].to_bits(), expected.to_bits());
    }

    #[test]
    fn simplex_and_blended_noise_are_deterministic_and_bit_exact() {
        let mut perm = [0u8; 256];
        for (i, slot) in perm.iter_mut().enumerate() {
            *slot = ((i * 41 + 13) & 255) as u8;
        }
        let s1 = simplex_noise_2d(&perm, 12.75, -34.25);
        let s2 = simplex_noise_2d(&perm, 12.75, -34.25);
        assert_eq!(s1.to_bits(), s2.to_bits());
        assert!((-1.5..=1.5).contains(&s1));

        let mut perms2 = Vec::with_capacity(512);
        perms2.extend_from_slice(&perm);
        perms2.extend_from_slice(&perm);
        let ps = CompiledPerlinSimplexNoise::from_octaves(
            2,
            &[1, 1],
            &[3.5, 7.25],
            &[-1.5, 4.75],
            &perms2,
            1.0,
            0.5,
        )
        .unwrap();
        let got_ps = ps.sample_2d(10.5, -22.25, true);
        let exp_ps = simplex_noise_2d(&perm, 10.5 * 1.0 + 3.5, -22.25 * 1.0 - 1.5) * 0.5
            + simplex_noise_2d(&perm, 10.5 * 0.5 + 7.25, -22.25 * 0.5 + 4.75) * 1.0;
        assert_eq!(got_ps.to_bits(), exp_ps.to_bits());

        let mask = [1u8; 40];
        let mut xos = [0.0; 40];
        let mut yos = [0.0; 40];
        let mut zos = [0.0; 40];
        let mut bperms = vec![0u8; 40 * 256];
        for i in 0..40 {
            xos[i] = (i as f64) * 3.1 + 1.25;
            yos[i] = (i as f64) * 5.7 + 2.5;
            zos[i] = (i as f64) * 7.3 + 4.0;
            for j in 0..256 {
                bperms[i * 256 + j] = ((j * (i * 2 + 1) + 17) & 255) as u8;
            }
        }
        let blended = CompiledBlendedNoise::from_flattened(
            &mask, &xos, &yos, &zos, &bperms, 684.412, 684.412, 80.0, 160.0, 8.0,
        )
        .unwrap();
        let b1 = blended.sample(128, 64, -256);
        let b2 = blended.sample(128, 64, -256);
        assert!(b1.is_finite());
        assert_eq!(b1.to_bits(), b2.to_bits());
    }
}
