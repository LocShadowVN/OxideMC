//! # oxidemc-native
//!
//! Incremental **Rust-inside-Minecraft** native acceleration kernels exposed via a zero-overhead
//! C ABI (`extern "C"`) designed for **Java 22+ Foreign Function & Memory (FFM) API** (`java.lang.foreign`).
//!
//! By offloading pure CPU/math bottlenecks (chunk meshing, frustum culling, lock-free voxel occlusion,
//! multi-octave Perlin/Normal/Blended/Simplex noise, Voronoi biome zoom, bit-packed storage)
//! into cache-friendly Rust kernels while keeping the Minecraft JVM & Fabric/Quilt Mixin layer intact,
//! **100% of Java mods remain compatible** while low-end CPUs/iGPUs gain dramatic reductions in vertex count,
//! draw calls, and frame-time spikes.

pub mod benchmark;
pub mod biome;
pub mod compression;
pub mod ffi;
pub mod frustum;
pub mod greedy_mesh;
pub mod handles;
pub mod lighting;
pub mod morton;
pub mod noise;
pub mod occlusion;
pub mod palette;
pub mod physics;

pub const ABI_VERSION: u32 = 8;
