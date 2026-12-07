//! # oxidemc-native
//!
//! Incremental **Rust-inside-Minecraft** native acceleration kernels exposed via a zero-overhead
//! C ABI (`extern "C"`) designed for **Java 25 Foreign Function & Memory (FFM) API** (`java.lang.foreign`).
//!
//! By offloading pure CPU/math bottlenecks (chunk meshing, frustum culling, voxel occlusion, spatial indexing)
//! into cache-friendly Rust kernels while keeping the Minecraft JVM & Fabric/Quilt Mixin layer intact,
//! **100% of Java mods remain compatible** while low-end CPUs/iGPUs gain dramatic reductions in vertex count,
//! draw calls, and frame-time spikes.

pub mod benchmark;
pub mod ffi;
pub mod frustum;
pub mod greedy_mesh;
pub mod morton;
pub mod noise;
pub mod occlusion;
pub mod palette;

pub const ABI_VERSION: u32 = 4;
