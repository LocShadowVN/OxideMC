# OxideMC Launcher

[![CI](https://github.com/LocShadowVN/OxideMC/actions/workflows/ci.yml/badge.svg)](https://github.com/LocShadowVN/OxideMC/actions/workflows/ci.yml)
[![Release](https://github.com/LocShadowVN/OxideMC/actions/workflows/release.yml/badge.svg)](https://github.com/LocShadowVN/OxideMC/actions/workflows/release.yml)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](./LICENSE)
[![100% Pure Rust](https://img.shields.io/badge/Rust-100%25%20Pure-orange.svg)](https://www.rust-lang.org/)

**OxideMC** is a fast, lightweight, open-source Minecraft launcher written **100% in Rust** — no Electron, no WebView, no JavaScript/Node.js, and no system OpenSSL dependency. It combines a friendly native GPU-accelerated UI (`iced 0.14`), 1-click Modrinth mod & `.mrpack` management, **Minecraft 26.x / Java 25** support, the **OxideBoost** hardware-aware Ultra-FPS runtime, and an embedded **Rhai** automation studio.

---

## Key Features

- **100% Pure Rust Stack & Multi-Language UI**:
  - **Native GUI (`oxidemc-ui`)**: Built with `iced 0.14` (`wgpu` GPU renderer + `tiny-skia` software fallback), native Wayland / X11 / Windows / macOS support, Neutral Graphite Dark & Light themes, and live **English (default) / Vietnamese** language switching in Settings.
  - **Pure-Rust Networking & Archives**: `reqwest 0.13` with `rustls` (zero system OpenSSL linkage), pure-Rust `zip`, `flate2` (`rust_backend`), and `tar`.
  - **Sandboxed Scripting (`oxidemc-script`)**: Embedded `rhai 1.27` automation engine with operation-count limits to prevent runaway scripts.
- **Minecraft 26.x & Java 25 Ready**:
  - Automatically maps Minecraft **26.1 / 26.2 / 26.3+ (and `26w*` snapshots)** → **Java 25**, `1.20.5–1.21.x` → **Java 21**, `1.17–1.20.4` → **Java 17**, and `≤ 1.16.5` → **Java 8** (always honoring Mojang Piston Meta v2 `javaVersion` first).
  - 1-click automatic download of Eclipse Adoptium Temurin portable runtimes (with automatic JRE → JDK fallback).
- **OxideBoost — Lightweight Fast Loader & Ultra-FPS Runtime (`oxidemc-boost`)**:
  - **Zero Gameplay Impact**: Maximizes FPS, 1% lows, and startup speed without altering vanilla mechanics, redstone, mob AI, or server parity.
  - **Java 25 Next-Gen Optimizations**: Enables **Compact Object Headers** (`-XX:+UseCompactObjectHeaders`, JEP 519) for ~15–20% lower heap usage and better CPU cache locality, **Project Leyden AOT Class-Loading Cache** (`-XX:AOTCacheOutput` → `-XX:AOTCache`, JEP 483/515) for 40–60% faster warm launches, and **Generational ZGC** (`-XX:+UseZGC`) for sub-millisecond GC pauses.
  - **Hardware-Aware GPU & OS Tuning**: Auto-detects CPU thread topology, system RAM, GPU vendor (NVIDIA / AMD / Intel), and Linux `gamemoderun`, automatically applying threaded OpenGL (`__GL_THREADED_OPTIMIZATIONS=1`, `MESA_GLTHREAD=true`), persistent shader caches, and optimal chunk-builder thread counts.
  - **1-Click Zero-Impact Ultra-FPS Stack & Presets**: `Oxide (Ultra-FPS)` loader combines lightweight Fabric-compatible bootstrap with curated Modrinth performance mods (`sodium`, `lithium`, `immediatelyfast`, `ferrite-core`, `entityculling`, `modernfix`) and selectable presets (`Ultra FPS`, `Potato PC` for low-end/iGPU machines, `Balanced`, `Low Latency`).
- **Incremental Rust-in-Minecraft Acceleration (`oxidemc-native` via Java 25 FFM API)**:
  - Keeps the Minecraft JVM + Fabric/Quilt Mixin layer intact so **100% of Java mods remain compatible**, while progressively offloading CPU-heavy math and rendering bottlenecks to a native Rust shared library (`liboxidemc_native.so` / `.dll` / `.dylib`) via Java 25 Project Panama Foreign Function & Memory API (`--enable-native-access=ALL-UNNAMED -Doxidemc.native.lib=...`).
  - **Mathematical & Algorithmic Kernels for Low-End Hardware**:
    - **Bitmask 3D Greedy Meshing (`oxidemc_greedy_mesh_section`)**: merges coplanar adjacent faces per `16×16×16` chunk section, cutting triangle/quad count by **60%–99%** (e.g. a `16×16` flat floor collapses from 256 quads → 1 quad) with pixel-identical geometry.
    - **Gribb–Hartmann Frustum & Spherical Fog Culling (`oxidemc_cull_sections_sphere_frustum`)**: Structure-of-Arrays SIMD-friendly visibility + circular fog radius rejection (~21.5% extra corner chunks culled on square grids with zero visual loss).
    - **Amanatides–Woo 3D Voxel DDA Occlusion (`oxidemc_is_ray_occluded`)**: exact 3D line-of-sight traversal over a 512-byte L1-cache opacity bitset (`[u64; 64]`) to cull hidden entities behind walls in nanoseconds.
    - **Bit-Packed Blockstate Palette Compression (`oxidemc_pack_palette_indices`) & 3D Morton Z-Order Curve (`oxidemc_morton3d_encode`)**: non-spanning 64-bit palette packing and spatial locality hashing for CPU L1/L2 cache coherence.
    - **Built-in Live CPU Self-Benchmark**: click **Benchmark CPU** in Settings to measure Greedy Meshing quad reduction, Frustum+Fog throughput, and 3D DDA speed directly on your hardware.
  - Includes a Java 25 FFM bridge (`crates/oxidemc-native/bridge/OxideNativeBridge.java`) and Fabric companion mod skeleton (`oxide-companion-mod/`).
- **World Manager, Instance Duplication & Automatic Crash Analyzer**:
  - Dedicated **Worlds** tab per instance (disk size, 1-click single-world ZIP backup, 1-click backup restore, safe delete) + 1-click **Duplicate Instance**.
  - **Automatic Crash Diagnosis (`oxidemc-core::crash`)**: detects Java version mismatches (e.g. class file version `69.0` → Java 25), `OutOfMemoryError`, missing Fabric mod dependencies, Mixin conflicts, and OpenGL/GLFW driver issues directly in Console.
- **Modrinth Store (1-Click, No API Key Required)**:
  - Search, sort, and paginate **Mods**, **Modpacks (`.mrpack`)**, **Shaders**, and **Resource Packs** with async disk-cached mod icon thumbnails, instant installed-mod search filter, and player skin head avatars.
  - Recursive required dependency resolver, 1-click bulk mod updater, **drag-and-drop local `.mrpack` import**, and **1-click Export Instance to `.mrpack`**.
- **Flexible Authentication**:
  - **Microsoft OAuth 2.0 Device Code Flow** (MSA → Xbox Live → XSTS → Minecraft Services + automatic token refresh).
  - **Offline / Local Accounts** (exact Mojang `OfflinePlayer:<name>` MD5 UUIDv3 parity).
- **Automation Studio (Rhai + Visual Rule Builder)**:
  - Build automation visually (no-code) and compile to clean Rhai scripts, or write custom Rhai scripts directly in the built-in editor.
  - Lifecycle hooks: `Pre-Launch`, `Post-Exit`, `On-Instance-Create`, `On-Mod-Install`, and `Manual`, plus 5 ready-to-use templates.

---

## Avoiding Linux / Debian Dependency Hell

Installing newer Java runtimes (such as **Java 25** for **Minecraft 26.3**) through system package managers (`apt` / `dpkg`) on Debian Stable/Testing frequently triggers broken dependency chains or conflicts with existing OpenJDK versions. **OxideMC eliminates this by design**:

1. **Isolated Portable Runtimes (Zero `apt`/`dpkg` Touch)**: OxideMC downloads self-contained Eclipse Adoptium Temurin tarballs directly into `~/.local/share/oxidemc/runtimes/temurin-<major>/`. Java 8, 17, 21, and 25 coexist side-by-side without ever modifying system packages or global `/usr/bin/java`.
2. **Automatic `libc` Detection (`glibc` vs `musl`)**: Automatically detects `glibc` vs `musl` on Linux and selects `linux` vs `alpine-linux` builds from Adoptium, plus automatically falls back from `jre` to `jdk` if a brand-new Java 25 GA release publishes JDK binaries first.
3. **Built-in Post-Install `ldd` Runtime Health Audit**: Every discovered or downloaded Java runtime is audited via `ldd` (`bin/java` and `lib/libawt_xawt.so`) in **Settings → Java Runtime**. If a stripped container/minimal Debian image lacks a basic X11/ALSA runtime library, OxideMC reports the exact minimal user-space package needed without pulling in conflicting JDK metapackages.
4. **Pure-Rust Zero-OpenSSL Binary & Conservative `glibc` Release Baseline**: The launcher itself uses `rustls` (no `libssl.so` version mismatch), pure-Rust compression (`flate2`/`miniz_oxide`), runtime `dlopen` for Wayland/X11/Vulkan, and CI builds Linux releases on `ubuntu-22.04` (`glibc 2.35`) so binaries run cleanly across Debian 12/13, Ubuntu 22.04+, Arch, and Fedora.

---

## Workspace Architecture

```text
OxideMC/
├── Cargo.toml                        # Workspace root (GPL-3.0-only, tuned release profile)
├── LICENSE                           # GNU General Public License v3.0
├── .github/workflows/
│   ├── ci.yml                        # fmt, clippy, cross-platform tests, release check
│   └── release.yml                   # Automated Linux/Windows/macOS release builds + SHA256SUMS
└── crates/
    ├── oxidemc-core/                 # UI-independent launcher core
    │   └── src/
    │       ├── auth.rs               # Microsoft Device Code OAuth + Offline UUIDv3
    │       ├── config.rs             # Global TOML configuration
    │       ├── download.rs           # Concurrent downloader + SHA1/SHA512 verification
    │       ├── instance.rs           # Multi-instance CRUD, mod toggles, ZIP world backup
    │       ├── java.rs               # MC 26.x -> Java 25, portable Temurin, libc/ldd health check
    │       ├── loaders.rs            # Oxide, Fabric, Quilt, NeoForge, Forge metadata
    │       ├── minecraft.rs          # Mojang Piston Meta v2, natives, launch & realtime log stream
    │       ├── modrinth.rs           # Modrinth API v2, recursive deps, updater, .mrpack importer
    │       └── paths.rs              # Cross-platform storage layout
    ├── oxidemc-boost/                # Oxide Fast Loader & Ultra-FPS Runtime
    │   └── src/
    │       ├── hardware.rs           # CPU threads, RAM, NVIDIA/AMD/Intel GPU, GameMode detection
    │       ├── profile.rs            # Java 25 Compact Headers, AOT Cache, ZGC/G1GC, PotatoPc & FFM bridge
    │       └── engine.rs             # Zero-gameplay-impact Ultra-FPS mod stack & config tuner
    ├── oxidemc-native/               # Rust cdylib (C ABI for Java 25 FFM) — incremental Rust-in-MC engine
    │   ├── bridge/OxideNativeBridge.java
    │   └── src/
    │       ├── frustum.rs            # Gribb–Hartmann Frustum & P-Vertex batch AABB culling
    │       ├── greedy_mesh.rs        # 3D Greedy Chunk Meshing (60%–99% quad reduction)
    │       ├── occlusion.rs          # Amanatides–Woo 3D Voxel DDA on 512B L1 bitset
    │       ├── morton.rs             # 3D Morton Z-Order cache-coherent spatial hashing
    │       └── ffi.rs                # Safe `extern "C"` exports for Java 25 FFM Linker
    ├── oxidemc-script/               # Pure-Rust Rhai Automation Engine
    │   └── src/
    │       ├── engine.rs             # Sandboxed Rhai runtime & `mc.*` API
    │       ├── model.rs              # Lifecycle hooks, VisualAction & Rhai compiler
    │       └── templates.rs          # Built-in 1-click automation templates
    └── oxidemc-ui/                   # Native iced 0.14 GUI (binary: `oxidemc`)
        └── src/
            ├── main.rs               # Entry point
            ├── app.rs                # Elm architecture (State, Message, Update, Subscription)
            ├── theme.rs              # Dark Slate + Emerald / Light palette
            └── views/                # sidebar, instances, modrinth, automation, accounts, console, settings
```

---

## Installation & Building from Source

### Native Installers (Recommended)

Download the installer for your OS from [GitHub Releases](https://github.com/LocShadowVN/OxideMC/releases) (all releases include built-in **Auto-Update** and `SHA256SUMS.txt`):

- **Debian / Ubuntu (`.deb` — zero OpenSSL / zero Java `apt` conflicts)**:
  ```bash
  sudo apt install ./oxidemc_*_amd64.deb
  ```
- **Other Linux Distros (Arch, Fedora, openSUSE — self-installing `.sh`)**:
  ```bash
  sh ./oxidemc-*-linux-x86_64-installer.sh
  ```
- **Windows (`x86_64`)**: Run `oxidemc-*-windows-x86_64-setup.exe` (standard Windows installer with Start Menu & uninstaller).
- **macOS (`arm64`)**: Open `OxideMC-*-macos-arm64.pkg` to install `/Applications/OxideMC.app`.

### Prerequisites (Building from Source)
- Rust toolchain (`rustc` ≥ 1.88 / Edition 2024) and `cargo`.
- On Linux: standard desktop runtime libraries (`libwayland-client` or X11, `libxkbcommon`, Vulkan/OpenGL, `libfontconfig`). No pre-installed Java is required — OxideMC downloads portable Java 25/21/17/8 automatically.

### Run & Test

```bash
# Run development build
cargo run -p oxidemc-ui

# Build optimized release launcher + Rust FFM native acceleration library
cargo build --release -p oxidemc-ui -p oxidemc-native
./target/release/oxidemc

# Run full workspace test suite (including Greedy Meshing, Frustum & 3D DDA tests)
cargo test --workspace
```

---

## Rhai Automation API (`mc.*`)

Every script in Automation Studio receives the `mc` API object plus read-only context constants:

| Constant | Description |
| :--- | :--- |
| `INSTANCE_ID` | Active target instance ID |
| `INSTANCE_NAME` | Instance display name |
| `MC_VERSION` | Minecraft version (e.g. `"26.3"`, `"1.21.4"`) |
| `LOADER` | Active loader name (e.g. `"Oxide (Ultra-FPS)"`, `"Fabric"`) |
| `INSTANCE_DIR` | Absolute path to the instance directory |
| `HOOK` | Trigger lifecycle hook (`"pre_launch"`, `"post_exit"`, `"manual"`, ...) |

| Method | Description |
| :--- | :--- |
| `mc.log(msg)` | Emit a log line to the script output panel and main Console |
| `mc.backup_worlds()` / `mc.backup_world(name)` | Compress `saves/` (or a specific world) into a timestamped ZIP archive |
| `mc.list_mods()` / `mc.has_mod(substr)` | List installed mod jars or check if a mod is present |
| `mc.install_mod(slug)` | Install a Modrinth mod + required dependencies recursively |
| `mc.install_shader(slug)` / `mc.install_resourcepack(slug)` | Install Modrinth shaders or resource packs |
| `mc.update_mods()` | Update all Modrinth-tracked content in the instance; returns updated count |
| `mc.enable_mod(file)` / `mc.disable_mod(file)` | Toggle `.jar` ↔ `.jar.disabled` |
| `mc.set_ram(min_mb, max_mb)` / `mc.set_jvm_args(args)` | Update instance memory or JVM arguments |
| `mc.write_option(rel_path, key, value)` | Safely update `options.txt` or `.properties` inside the instance directory |
| `mc.read_file(rel_path)` / `mc.write_file(rel_path, content)` | Sandboxed file I/O inside the instance directory |
| `mc.sync_dir(src_dir, target_subpath)` | Sync newer files from a local directory into an instance subfolder |
| `mc.http_get_json(url)` | Perform an HTTP GET request and decode JSON directly into a Rhai Map/Array |

### Example Pre-Launch Script

```rhai
if HOOK == "pre_launch" {
    let backup = mc.backup_worlds();
    mc.log("World backup saved to: " + backup);

    if (LOADER == "Oxide (Ultra-FPS)" || LOADER == "Fabric") && !mc.has_mod("sodium") {
        mc.install_mod("sodium");
        mc.install_mod("lithium");
    }

    mc.write_option("options.txt", "maxFps", "260");
}
```

---

## License

OxideMC is free software licensed under the **GNU General Public License v3.0 (`GPL-3.0-only`)**. See [LICENSE](./LICENSE) for the full text.
