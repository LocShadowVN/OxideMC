# Changelog

All notable changes to **OxideMC Launcher** are documented in this file.

## [0.15.0-beta.1] — 2026-12-31

### Critical MC 26.4 / Windows Fixes & Auto-Repair
- **Fixed `BadOptimizations` Startup Crash (`config/badoptimizations.txt` syntax mismatch)**:
  - Removed synthetic `key=value` `badoptimizations.txt` generation from `oxidemc-boost` so BadOptimizations always creates its own version-matched `config_version: N` / `key: value` config.
  - Added `oxidemc_core::preflight::repair_malformed_mod_configs()` to automatically detect and remove malformed legacy `=`-syntax `badoptimizations.txt` (including UTF-8 BOM & Windows CRLF) and corrupted/truncated `sodium-options.json` / `immediatelyfast.json` on launch (never follows symlinks). Runs in both preflight and `apply_launch_safe_tweaks` across all hardware presets, and logs repaired configs to Console.
- **Expanded Crash Diagnostics (`oxidemc-core::crash`)**:
  - Added dedicated localized (EN/VI) rules for **BadOptimizations** config/mixin crashes (`badoptimizations.txt`, `badoptimizations.mixins.json`, `NumberFormatException`/`ArrayIndexOutOfBoundsException`) and **Windows native/GPU access violations** (`EXCEPTION_ACCESS_VIOLATION`, `0xC0000005`, `ig75icd`, `nvoglv64`, `atio6axx`).

### Release Channels, Full SemVer 2.0 & Systematic Release Gate
- **Update Channels (`Stable` vs `Pre-release`)**:
  - Added `UpdateChannel` in `LauncherConfig` (defaults to `PreRelease` following clean-slate release reset; switchable anytime in Settings).
  - Upgraded `oxidemc_core::updater` with full **SemVer 2.0.0** prerelease precedence (`alpha.1 < beta.1 < beta.2 < beta.10 < rc.1 < release`), draft filtering, and `select_best_release` / `check_for_updates_for_channel`.
  - Added Settings channel picker + `PRE-RELEASE` / `STABLE` badge pills, channel-aware update status text, and top update banner `PRE-RELEASE` pill.
- **Mandatory CI Gate & Pre-Release Packaging (`.github/workflows/release.yml`)**:
  - Added a blocking `verify` job before `build` enforcing tag-to-`Cargo.toml` version match, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace --locked`, live Java–Rust FFM smoke test, and MC 26.1–26.4.1 bytecode verification.
  - Fixed Debian (`0.15.0~beta.1` sorting in `DEBIAN/control`) and macOS (`CFBundleVersion` / `pkgbuild --version` numeric core) pre-release versioning, and wired automatic `prerelease` / `make_latest` flags on GitHub Releases.

### Verification & Docs
- **Expanded Stress Test Suite to 6.15M+ Verified Cases**:
  - `oxidemc-native`: **2.80M+** (added Greedy Meshing, AABB broadphase/distance parity, Trilinear cell interpolation, 40-octave BlendedNoise batch/scalar & Simplex determinism).
  - `oxidemc-core`: **1.85M+** (added 1M SemVer 2.0 / UpdateChannel / SHA-256 matrix + 530k Windows/MC 26.4 crash & config-repair matrix).
  - `oxidemc-boost`: **500k+** (new `boost_matrix_stress.rs` covering hardware × Java 8–25 × preset × RAM × config validity & repair).
  - Live Java 25 ↔ Rust FFM stress raised to **1,000,000** concurrent crossings.
- Synced stale `ABI v6`/`v7` documentation references in `README.md` and `crates/oxidemc-native/Cargo.toml` to **ABI v8**.

## [0.14.0] — 2026-12-29

### Real-World FPS, Frame-Pacing & Low-End iGPU Overhaul (Diagnosed from MC 26.3 Intel HD 4400 F3 Screenshot)
- **Eliminated 2.6M Slow `BiomeManager` FFM Crossings (`RustBiomeVoronoi*Mixin` + `OxideBiomeBridge.BoundSource`)**:
  - `OxideMixinPlugin` now yields both Voronoi mixins to Lithium by default (`yield:lithium`, overridable via `-Doxidemc.mixin.biome=force`) so Lithium's inline Java path handles millions of biome lookups without per-call FFM/reflection overhead.
  - When Lithium is absent, added `OxideBiomeBridge.bind(...)` caching `noiseBiomeSource` + `MethodHandle` once per `BiomeManager` instance.
- **C2 Constant-Folded `OxideWorldOcclusion` Hot Path & Dirty-Skip Chunk Scanner**:
  - Replaced mutable static `MethodHandle` fields with lazy `static final` holder classes (`EntityHandles`, `BlockEntityHandles`, `ParticleHandles`, `CameraFallbackHandles`) for full C2 inlining on the Render thread.
  - Added grid-range pre-FFM guards (`64` blocks horizontal, `36` blocks vertical), `refreshCameraIfStale()` in `isBlockEntityOccluded`, O(1) generation-based cache invalidation on camera jumps, and adaptive TTL (`100ms` stationary / `40ms` moving).
  - Lowered default particle cull radius on `<=4`-thread CPUs to `24` blocks (configurable via `-Doxidemc.particle.maxdist=<8..128>`).
  - Added 64-bit section fingerprinting + 2.5s refresh TTL and idle scanner backoff (`240ms`/`140ms`) to stop redundant L3 seqlock writes on unchanged sections.
- **Faster Native Rust Occlusion DDA (`oxidemc-native::occlusion`)**:
  - Tightened ray step cap (`<= 192`) with early out-of-grid-range bailout (`±8` chunks XZ, `±4` sections Y) and tested top AABB corners first for faster visible-entity exits.
- **Activated Rust SIMD `DataLayer.isEmpty()` & Cleaner Telemetry**:
  - Hooked `RustDataLayerMixin.isEmpty()Z` into `OxideFastHandles.dataLayerIsEmpty`, verified across all 6 real Mojang MC `26.1`–`26.4.1` JARs.
  - Upgraded `OxideMetrics` HUD (`v0.14.0`, `Low-Core` badge, hides misleading `Noise 0` on MC 26.3+ `GradientNoise`, tracks `Skipped` section scans) and `OxideThreadGovernor` (`Server thread` pinned to `NORM_PRIORITY`, throttles `ForkJoinPool`/`c2me`/`Worker-Bootstrap` on `<=4`-thread CPUs).
- **Automatic Low-End Tuning, Driver Flags & Expanded FPS Mod Stack (`oxidemc-boost` + `oxidemc-ui`)**:
  - Fresh configs on low-end/iGPU hardware auto-select `PotatoPc`; launching with `PotatoPc` auto-applies `1280×720` when unset and runs non-destructive `apply_launch_safe_tweaks` (disables MC 26.x pause blur `menuBackgroundBlurriness:0` and `prioritizeChunkUpdates:0` without overwriting custom render/sim distances).
  - Added `-XX:CICompilerCount=2` on `<=4`-thread CPUs, Linux Mesa `MESA_NO_ERROR=1` + persistent shader cache (`MESA_SHADER_CACHE_DISABLE=false`, `MESA_SHADER_CACHE_MAX_SIZE=2G`), `cpu_render_ahead_limit: 2` on iGPUs, `cloud_quality: "OFF"` on low-end, `moreculling.toml`/`badoptimizations.txt` defaults, and added `dynamic-fps` + `krypton` to `OXIDE_ULTRA_FPS_MODS`.
  - Updated stale UI strings in Optimize FPS banner and Settings (`24 Adaptive Mixins`).

## [0.13.0] — 2026-12-28

### Critical Crash & Mixin Fixes (Diagnosed from Real MC 26.3 Logs & Crash Reports)
- **Fixed Fatal World-Tick Crash with Lithium (`IllegalStateException: Failed to initialize countsByFlag`)**:
  - `RustChunkSectionCountsMixin` and `RustChunkSectionCountsV2Mixin` previously cancelled `LevelChunkSection.recalcBlockCounts()` at `@At("HEAD")`, bypassing Lithium's `BlockCountingSection` cache initialization and crashing every OxideBoost world on its first tick.
  - Updated `OxideMixinPlugin` to cleanly yield both chunk-section count mixins to Lithium (`yield:lithium`) whenever Lithium is loaded (unless explicitly overridden via `-Doxidemc.mixin.chunksection=force`).
- **Fixed `InvalidMixinException` on MC 26.3 (`BiomeManager.noiseBiomeSource`)**:
  - Mojang changed the declared interface type of `BiomeManager.noiseBiomeSource` across MC 26.x (`BiomeManager$NoiseBiomeSource` → `BiomeResolver` → `NoiseBiomeResolver`), breaking `@Shadow` field injection on MC 26.3.
  - Added version-independent `OxideBiomeBridge` (cached `ClassValue` + `MethodHandle` getter/invoker), removed the brittle `@Shadow noiseBiomeSource` field from both `RustBiomeVoronoiMixin` and `RustBiomeVoronoiV2Mixin`, and preferred `RustBiomeVoronoiV2Mixin` (`getBiome(int, int, int)`) on MC 26.3+ so both overloads are never double-hooked.
- **Fixed Broken ModMenu Icon Warning (`oxide-companion`)**:
  - Added a 64×64 PNG icon at `assets/oxide-companion/icon.png`, registered it in `fabric.mod.json`, and updated `oxide-companion-mod/build.sh` to bundle `assets/` into `oxide-companion.jar`.

### Launcher Reliability, Preflight Diagnostics & Safe Mode Recovery
- **Pre-Launch Preflight Checks (`oxidemc-core::preflight`)**:
  - Automatically cleans stale `mods/*.part` and `mods/*.tmp` files before launch (never follows symlinks).
  - Checks RAM sanity against system memory (warns when `< 512 MB`, `min > max`, or `> 85%` of host RAM).
  - Scans enabled Fabric/Oxide/Quilt JARs (including nested Jar-in-Jar `META-INF/jars/*.jar`) to warn about duplicate mod IDs, corrupted archives, and missing required dependencies before Java starts.
- **Wrapper Fallback & Cleaner Offline Log Classification (`oxidemc-core::minecraft`)**:
  - `spawn_minecraft` now logs a warning and falls back directly to Java if an optional wrapper binary (e.g. `gamemoderun`) fails to spawn.
  - Harmless offline authlib/Realms 401 stacktrace lines (`MinecraftClientHttpException`, `com.mojang.authlib.*`, `com.mojang.realmsclient.*`) stay `WARN` on stdout/stderr instead of flooding `ERROR`.
- **Upgraded Bilingual Crash Diagnosis (`oxidemc-core::crash`)**:
  - Added diagnosis rules for Lithium `countsByFlag` conflicts, `InvalidMixinException` with automatic culprit mod extraction (`Mixin apply for mod <id> failed`), case-insensitive `Unable to initialize SDL`, `NoSuchMethodError`/`NoSuchFieldError`/`ClassNotFoundException`/`VerifyError`, and `SessionLock`/`AccessDeniedException`.
- **1-Click Safe Mode Launch & Inline Crash Recovery UI (`oxidemc-ui`)**:
  - Added `Safe Mode` launch button (disables OxideEngine companion mod, OxideBoost flags, custom JVM args, and pre/post Rhai hooks for that single launch without altering saved settings).
  - Added inline **Crash Diagnosis & Recovery** card inside Instance Details (`View Errors`, `Safe Mode Launch`, `Verify / Repair`, `Dismiss`) plus `Safe Mode Launch` & `Dismiss` controls in Console.
- **Included `fabric-api` in `OXIDE_ULTRA_FPS_MODS` (`oxidemc-boost::engine`)** so fresh Oxide/Fabric instances always include Fabric API when installing additional mods.

### Massive 2,370,000+ Assertion GitHub Actions CI & Real-MC Compatibility Matrix
- **Native Rust Stress & Parity Suite (`crates/oxidemc-native/tests/million_case_stress.rs`, 1,550,000+ assertions)**: Exact Voronoi LCG parity (500k), BitStorage/SectionCount/Multi-Heightmap across bit widths 1..16 (200k+), DataLayer lighting fill/copy/uniform perturbations (250k+), Noise single-vs-batch bit parity & BlendedNoise/Simplex/Trilinear (250k+), Morton/Occlusion/Frustum/Broadphase/Zlib/HandleTable fuzz (350k+).
- **Launcher Matrix & Fuzz Suite (`crates/oxidemc-core/tests/massive_launcher_matrix.rs`, 320,000+ assertions)**: SSRF/path-traversal/JVM-injection/redaction/SHA-256 parser fuzz (100k+), MC `1.7`–`27.x` loader/Java/NeoForge/Maven/Semver matrix (100k+), bilingual crash diagnosis & zero false-positive benign logs (100k+), and randomized filesystem preflight mod graphs (20k+).
- **Live Java 25 ↔ Rust FFM Stress Test (`OxideBridgeIntegrationTest --stress`)**: 500,000 concurrent cross-language FFM calls across 4 threads.
- **Real Mojang MC `26.1`–`26.4.1` ASM Bytecode Verification (`RealMinecraftBytecodeCompatTest`)** + **Real Headless MC `26.3` Fabric Server + Modrinth Lithium + FerriteCore + Fabric API World-Tick CI Check**.

## [0.12.0] — 2026-12-19

### Companion Mod: Fixed Mixin Bytecode Probing & Full Minecraft 26.4+ Compatibility (24 Adaptive Mixins)
- **Fixed Root Cause of Silent Mixin Skipping (`IClassBytecodeProvider`)**:
  - Replaced the broken `IBytecodeProvider` compile stub with SpongePowered Mixin 0.8+'s real `IClassBytecodeProvider` interface and added detailed bytecode-probe diagnostics + regression guards in `OxideBridgeIntegrationTest`, eliminating `NoSuchMethodError` skips across Fabric Loader.
  - Added `RustShiftedNoiseBatchMixin` (`DensityFunctions$ShiftedNoise.fillArray`) for zero-copy batch Rust climate & terrain noise evaluation on MC 26.1–26.3, and fixed package-private `PalettedContainer.Data` record field reflection across `OxideChunkSectionBridge`, `OxideHeightmapBridge`, `OxidePerlinBridge`, and `OxideWorldOcclusion`.
- **Full Minecraft 26.4+ Bytecode Support (Live-Verified on MC 26.4.1 + Fabric 0.20.1 + Java 25)**:
  - **Fixed MC 26.4+ `LevelChunkSection.fluidCount` Invariant (`RustChunkSectionCountsV2Mixin` + ABI v8 packed 4-field counting)**: Extended `oxidemc_count_section_blocks_from_bitstorage` backwards-compatibly to pack `non_empty_fluids` in bits `48..63` so MC 26.4+ sets all four `nonEmptyBlockCount`, `fluidCount`, `tickingBlockCount`, and `tickingFluidCount` fields bit-exact while keeping MC 26.1–26.3 100% compatible.
  - **Added `RustBiomeVoronoiV2Mixin`**: Zero-allocation Rust Voronoi biome zoom for MC 26.4+'s new `BiomeManager.getBiome(int, int, int)` + `NoiseBiomeResolver`.
  - **Added `RustEntityOcclusionV2Mixin`**: Supports MC 26.4+'s 6-argument `EntityRenderDispatcher.shouldRender(..., float)` alongside 5-argument MC 26.1–26.3.
  - **Updated `RustHeightmapMixin` & `OxideHeightmapBridge`**: Supports both `Heightmap.setFirstAvailable(int, int, int)` (MC 26.1–26.3) and `Heightmap.setHeight(int, int, int)` (MC 26.4+).
  - Gracefully suppresses non-matching version variants and MC 26.1–26.3 double-precision noise mixins when MC 26.4+'s `GradientNoise` engine is detected (`11 enabled, 0 skipped` on MC 26.4.1).

### Forge & NeoForge Headless Support + CurseForge Browser & Modpacks
- **Full Forge & NeoForge Launch Pipeline (`oxidemc-core::loaders` + `minecraft.rs`)**:
  - Added headless Forge & NeoForge installer extraction, Maven library resolution, SHA-1 cached Java processor execution, and launch argument assembly (live-verified on both NeoForge 26.4.1 and Forge 26.4.1).
  - Fixed NeoForge Maven version prefix resolution for 2-segment MC releases (`1.21` → `21.0.`, `26.3` → `26.3.0.`, `26.4` → `26.4.0.`) and extended Java 25 AOT Cache dynamic-loader auto-skip to Forge/NeoForge launchers.
- **CurseForge Store Integration & `.zip` Modpack Importer (`oxidemc-core::curseforge` + UI)**:
  - Added a dedicated CurseForge source toggle in the Mod Browser with optional API key configuration in Settings (redacted in logs & crash reports), trusted ForgeCDN allowlist enforcement, and CurseForge `.zip` modpack import support.

### Windows Polish & Cross-Platform Fixes
- **Eliminated Hidden Console Flash on Windows**: Added `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` to `oxidemc-ui` and `CREATE_NO_WINDOW` flags on Windows update/relaunch/installer child processes.
- Fixed Windows unit test path-separator assertion in `oxidemc-core::loaders` and cleaned up Windows-only `oxidemc-boost` compiler warnings.

## [0.11.0] — 2026-12-10

### Active-First Rust Engine Overhaul (ABI v8 — 52 FFI Symbols & 20 Self-Verifying Mixins)
- **Eliminated Unnecessary Yielding to Redundant Java Mods**:
  - Removed `entityculling` and `modernfix` from `OXIDE_ULTRA_FPS_MODS` on supported MC 26.x+ builds (`oxidemc-boost::engine`), and automatically disable legacy `entityculling*.jar` / `lazydfu*.jar` when clicking **Optimize FPS** so OxideEngine's native Rust 3D DDA Occlusion and LazyDFU run directly instead of surrendering to Java mods.
  - Upgraded `RustBiomeVoronoiMixin` and `LazyDataFixerMixin` to Mixin `priority = 1200` so Rust Voronoi biome zoom runs natively atop Lithium and LazyDFU runs cleanly without silently yielding.
  - Upgraded `OxideMixinPlugin` telemetry to categorize `enabled`, `yielded (mod)`, and `skipped (reason)` clearly while suppressing non-matching alternate-version overloads from cluttering Console output.
  - Scoped `oxide-companion.jar` sync strictly to modern unobfuscated Minecraft (`26.x+` / `26w*`+ on Java 22+ via `is_companion_supported_mc_version`), keeping legacy MC versions cleanly on JVM-only OxideBoost.
- **Fixed Broken Mixins & Concurrency Race Conditions**:
  - **Fixed `RustDataLayerMixin` (Real SIMD Chunk Lighting & Automatic Heap Compaction)**: Replaced the broken `packFilled(I)[B` check with live `DataLayer.getData()` Rust SIMD fill (`oxidemc_datalayer_fill`) and `DataLayer.copy()` ~15 ns uniform detection (`oxidemc_datalayer_uniform_nibble`), automatically collapsing dead uniform 2 KiB lighting arrays back into zero-allocation `new DataLayer(nibble)`!
  - **Fixed `OxideCompanionMod.ensureInitialized()` Race Condition**: Published `fastHandlesReady` and `runtime` before setting `initAttempted = true` inside `finally`, preventing early worldgen threads from locking into permanent `-1L` Java fallback.
  - **Added 5-Argument MC 26.x `BlockEntityRenderDispatcher` Support (`RustBlockEntityOcclusionV3Mixin`)**: Covers 3-arg, 4-arg, and 5-arg `tryExtractRenderState(..., boolean, Frustum)` overloads + expanded Rust 3D DDA chunk scanner from `7×7` to `9×9` columns (`<0.04%` CPU).
- **Deep New Active Rust Mixins & Live Java↔Rust FFM CI Test**:
  - **`RustHeightmapMixin` + `OxideHeightmapBridge` (`oxidemc_compute_multi_heightmap_from_bitstorage`)**: Single-pass top-down Rust BitStorage priming for up to 8 `Heightmap` types simultaneously in `Heightmap.primeHeightmaps`, replacing up to 98,304 Java block/predicate calls per chunk with ~1.1 µs section scans and early exit.
  - **`RustDensityNoiseBatchMixin` (`oxidemc_normal_noise_sample_batch`)**: Evaluates `DensityFunctions$Noise.fillArray` in a single zero-copy `critical(true)` Rust batch call instead of 128–512 separate crossings.
  - Lowered `PerlinSimplexNoise` compilation threshold to 2+ octaves so End/climate simplex runs in Rust.
  - Added `oxide-companion-mod/test/OxideBridgeIntegrationTest.java` (`build.sh --test <lib>`) wired into GitHub Actions CI to verify live Java 22+ FFM ↔ Rust ABI v8 bit-exactness on every push.

## [0.10.0] — 2026-12-10

### Deep Rust-in-Minecraft Engine (ABI v7 — 50 FFI Symbols & 17 Self-Verifying Mixins)
- **New `oxidemc-native` ABI v7 Deep Subsystems**:
  - **SIMD 4-Bit Chunk Lighting `DataLayer` (`lighting.rs` + `RustDataLayerMixin`)**: Zero-copy `critical(true)` `oxidemc_datalayer_fill`, `is_empty`, `copy`, and `unpack_4096` accelerating `net.minecraft.world.level.chunk.DataLayer.packFilled` in ~20 ns.
  - **Direct BitStorage Chunk-Section Block Counting (`RustChunkSectionCountsMixin` + `OxideChunkSectionBridge`)**: Replaces `LevelChunkSection.recalcBlockCounts()`'s 4,096-block Java loop with ~0.8 µs Rust BitStorage scanning with 100% bit-exact vanilla block & fluid count parity (`FLAG_NON_EMPTY_FLUID`).
  - **2D & 3D `SimplexNoise` (`RustSimplexNoiseMixin`) & 3D Trilinear `NoiseChunk` Cell Fill**: Added `simplex_noise_3d`, generational `CompiledSimplexNoise` handles, and `oxidemc_trilinear_cell_fill`.
  - **Pure-Rust RFC 1950 Zlib Codec (`compression.rs`)** with 16 MiB zip-bomb bounds + **SoA AABB Broadphase & Distance-Squared Culling (`physics.rs`)**.
  - **Fixed MC 26.3 F3 HUD & Standard Fabric Entrypoint**: Implemented `ClientModInitializer` directly on `OxideCompanionMod` and added dual-entry frame-deduplicated F3 HUD injection (`OxideDebugFpsHudMixin` on `DebugEntryFps` + `OxideDebugHudMixin` on `DebugEntryMemory`).
  - Expanded Settings CPU Benchmark with `LightLayer` (M layers/s) and `Zlib` (MB/s) metrics.

### Windows 5-Minute Launch Fixes & MC 26.3 Low-End FPS Boost
- **Root-Cause Fixes for Slow Windows Game Launches**:
  - **Automatic Legacy Config Migration (`config_version = 1`)**: Users upgrading from v0.7/v0.8 no longer keep legacy `enable_aot_cache = true` or `download_concurrency = 12` persisted in `config.toml`; dynamic Mixin loaders (`Fabric` / `Quilt` `KnotClient`) now automatically skip Java 25 AOT Cache training (which stalled Windows launches for 2–4 minutes).
  - **Eliminated IPv6 SYN Stalls on Windows**: Added `-Djava.net.preferIPv4Stack=true` to OxideBoost runtime plans to prevent 21-second Windows dual-stack IPv6 stalls during Mojang/mod startup checks.
  - **50% Fewer Windows Defender AV Scans on Assets**: Small checksum-verified assets (`<= 4 MiB`) now verify SHA-1/SHA-512 in RAM and write once directly instead of creating `.part` + renaming.
  - **Cached Resolved System Java & Non-Blocking Launcher Boot**: `OxideApp::boot()` now discovers Java runtimes asynchronously (<150 ms UI startup) and caches resolved system Java paths in `meta/java_resolved.json` so Windows doesn't re-spawn `java.exe -version` across `Program Files` on every launch.
  - **Fixed Silent Windows File Overwrite Failures**: Upgraded `sync_companion_mod` (`oxide-companion.jar`), mod toggling (`instance.rs`), and `is_transient_rename_err` (`ERROR_ALREADY_EXISTS = 183`) to retry safely through Windows Defender locks.
  - **Per-Stage Launch Timing**: Logs exact `Prepare Xs (meta, loader, java, libs, assets, natives)` timings in Console and shows live 5-step progress (`[1/5]`..`[5/5]`).
- **MC 26.3 Low-End / iGPU FPS Fix (`oxidemc-boost::engine`)**:
  - Updated `apply_zero_impact_configs` to write modern Minecraft 26.x `options.txt` keys (`graphicsPreset:"fast"`, `cutoutLeaves:false`, `improvedTransparency:false`, `chunkSectionFadeInTime:0.0`, `cloudStatus:"off"`) alongside legacy keys so Intel HD / dual-core laptops actually disable Fancy Cutout Leaves & Smooth Lighting.

### User-Friendly Monochrome UI Refresh
- **Strictly Monochrome Hairline SVG Icons (`icons.rs`)**: Added crisp single-color Play, Stop, Plus, Folder, Boost, Edit, Refresh, Shield, and Info SVG icons with zero colorful emojis.
- **1-Click Low-End Hardware Advisor**: Detects dual-core / Intel iGPU / low-RAM machines and offers a 1-click **Apply 720p Boost** (`1280×720` + `Potato PC` + MC 26.3 Fast configs) right inside Instance Details.
- **Approachable Everyday Controls**: Added inline launch progress bar with percentage & MB in Instance Hero, 1-click Resolution (`720p`/`900p`/`1080p`/`Auto`) & RAM (`2–8 GB`) quick chips, plain-language OxideBoost preset descriptions, collapsible **Advanced JVM & Network Settings**, and a friendly Windows Defender Exclusions tip in Settings.

---

## [0.9.0] — 2026-12-09

### Performance & Deep Rust Engine (ABI v6 — Major FPS & Startup Recovery)
- **Fixed 30–40 FPS Regression & Upgraded to Rust ABI v6 + C2 Constant-Folded FFM (`OxideFastHandles`)**:
  - Moved all hot-path Java 22+ FFM `MethodHandle`s into `static final` fields (`OxideFastHandles`) so HotSpot C2 JIT constant-folds them into direct ~2–4 ns native calls and scalar-replaces Mixin `CallbackInfoReturnable` allocations.
  - Replaced the old 4,096-block/section reflection loop in `OxideWorldOcclusion` (which burned a full CPU core at 14M dynamic calls/sec) with **`oxidemc_world_set_section_from_bitstorage`**: inspects only the 4–30 unique `PalettedContainer.palette` entries (cached in a zero-sync `IdentityHashMap`) and decodes `SimpleBitStorage.data` (`long[]`) zero-copy in Rust (~1 µs/section, ~500× lower CPU usage).
  - Eliminated multi-core `LongAdder` contention in `OxideMetrics` by batching hot noise/biome counters in a `ThreadLocal<int[]>` flushed every 256 samples.
  - Added ABI v6 zero-copy batch kernels (`oxidemc_blended_noise_sample_batch` hooked into `BlendedNoise.fillArray`, `oxidemc_perlin_sample_batch`, `oxidemc_normal_noise_sample_batch`, `oxidemc_perlin_simplex_sample_batch`, `oxidemc_biome_voronoi_corners_batch`) plus direct BitStorage block-count (`oxidemc_count_section_blocks_from_bitstorage`) and 256-column heightmap (`oxidemc_compute_heightmap_from_bitstorage`) kernels, and precomputed power-of-two reciprocals replacing 40 FP divisions per `BlendedNoise` sample.
- **Fixed Slow Windows/Linux Game Loading & Starvation**:
  - Overhauled `OxideThreadGovernor` to wait 10s for bootstrap/resource-reload completion and never demote `Worker-Main-*` / `IO-Worker-*` to `MIN_PRIORITY` (preventing Win32 strict-priority starvation that stretched Windows world loads to 5+ minutes).
  - Switched `Ultra FPS` / `Balanced` presets from ZGC (whose load barriers cost 15–25% peak FPS on 4–6 GB heaps) to high-throughput tuned G1GC (`8M` regions on ≤4 GB heaps, `16M` on >4 GB); kept Generational ZGC for `Low Latency` on `≥ 8` threads & `≥ 6 GB` RAM; made Java 25 AOT Cache opt-in by default so Fabric instances don't get stuck in slow training runs.
  - Sped up launch prep across Windows & Linux: O(1) direct managed Temurin Java lookup, bounded depth (`<=2`) runtime scan, `CREATE_NO_WINDOW` on Windows `java.exe` probes & launch, removed synchronous UI-thread Java re-scan after launch, raised default download concurrency to `24` (up to `48`), added `tcp_nodelay(true)`, pre-filtered cached files in one blocking scan, and throttled progress UI updates to 50 ms.

### Cross-Platform & Windows Fixes
- **Fixed Windows Self-Updater & Auto-Restart (`oxidemc-core::updater` + `oxidemc.iss`)**:
  - Replaced direct `Command::new(setup.exe)` (which failed with `ERROR_ELEVATION_REQUIRED` / `os error 740` or file-in-use sharing violations on `oxidemc.exe` / `oxidemc_native.dll`) with a detached, hidden, zero-injection PowerShell handoff reading paths via environment variables: waits for the running launcher PID to exit, runs Inno Setup silently with automatic `-Verb RunAs` fallback when installed in `Program Files`, preserves `/DIR=...`, and auto-relaunches the updated `oxidemc.exe`.
  - Added cross-platform exponential-backoff `rename_with_retry` / `rename_with_retry_async` to prevent transient Windows Defender AV locks (`os error 5/32`) from breaking `.part` downloads and atomic config writes.
  - Added BOM-safe strict-hex `SHA256SUMS.txt` parsing.
- **Real Windows & macOS Hardware Detection (`oxidemc-boost::hardware`)**:
  - Added native Win32 FFI (`GlobalMemoryStatusEx` + `EnumDisplayDevicesW`) and macOS `sysctl` hardware detection so Windows gaming PCs are no longer misclassified as 8 GB generic low-end machines.

### Security Hardening
- **Wait-Free Generational FFI Handle Table (`oxidemc-native::handles`)**: Eliminated raw pointer casts across C FFI boundaries, preventing Use-After-Free, double-free, and wild-handle crashes with RCU-style quiescent reclamation; added pointer alignment, batch cap (`MAX_FFI_BATCH`), and NaN/Inf guards across FFI kernels.
- **Per-Redirect SSRF Enforcement & Hardened Archives**: Enforced HTTPS + private/local IP blocking on every HTTP redirect hop, post-redirect host allowlist checks on updater/image downloads, streaming 2 MiB caps in Rhai `mc.http_get_json`, `MAX_ARCHIVE_ENTRIES` enforcement on native JAR extraction, cross-platform Windows drive/backslash/NUL blocking in `safe_join`, and blocked `-Doxidemc.native.lib=` / `-Djava.library.path=` injection in `validate_safe_jvm_args`.

### UI Polish & i18n Fixes
- **Zero Frame Overflow Across All Views**: Added responsive `Row::wrap()` toolbars, `text::Wrapping::WordOrGlyph`, container `.clip(true)`, cleaner panel proportions (sidebar `218 px`, instance list `246 px`, automation pane `248 px`), 2-tier Instance Hero + stacked RAM sliders, and a `960×620` minimum window size.
- **Eliminated Remaining Vietnamese Leaks in English Mode**: Translated hardcoded Vietnamese messages in `oxidemc-core::auth`, `oxidemc-core::instance`, and `oxidemc-script::engine` into clean English.

---

## [0.8.0] — 2026-12-08

### Added
- **Expanded Rust-in-Minecraft Engine (`oxidemc-native` ABI v5 + Java 22+ Companion Mod)**:
  - **Java 22+ Support (Expanded from Java 25-only)**: `oxide-companion.jar` now compiles with `--release 22`, declares `"java": ">=22"`, and auto-syncs for any Oxide/Fabric/Quilt instance running **Java 22+** (e.g. MC 26.x on Java 25, or MC 1.20.5–1.21.x launched with Java 22+). Instances on Java 8/17/21 cleanly stay JVM-only with a clear UI/log indicator.
  - **Lock-Free Seqlock `WorldOcclusionGrid`**: Replaced `RwLock` with per-slot atomic seqlocks + register-only fast traversal across air/uncached sections, upgrading `oxidemc_world_is_aabb_occluded` and `oxidemc_world_is_point_occluded` to Java 22+ FFM `Linker.Option.critical(false)` with zero render-thread lock contention.
  - **Fused 40-Octave Rust `BlendedNoise` (`RustBlendedNoiseMixin`)**: Packs all 8 `mainNoise` + 16 `minLimitNoise` + 16 `maxLimitNoise` octaves into one L1-resident Rust handle evaluated in a single `critical(false)` call with 100% seed-exact terrain parity.
  - **Multi-Octave Rust 2D `PerlinSimplexNoise` (`RustPerlinSimplexNoiseMixin`)**: Accelerates End island, climate, and surface-rule simplex sampling in Rust.
  - **Bit-Exact Rust Voronoi `BiomeManager` (`RustBiomeVoronoiMixin`)**: Unrolled 8-corner LCG Voronoi biome zoom in Rust (auto-yields to Lithium when loaded).
  - **Zero-Allocation Greedy Mesh FFI (`greedy_mesh_section_into`)**: Eliminates per-call temporary `Vec` allocation in `oxidemc_greedy_mesh_section`.
  - Updated live F3 HUD telemetry (`OxideEngine v0.8.0 • Rust ABI v5`) and Settings CPU Benchmark with `Blended40` and `Voronoi` throughput metrics.
- **Auto-Restart on Application Update (`oxidemc-core::updater`)**:
  - After SHA-256 verified download and OS installer completion, OxideMC now **automatically relaunches** cleanly without manual user restarts across Linux (`.deb` via `pkexec apt-get` and atomic `.sh` installer avoiding `ETXTBSY`), Windows (Inno Setup `/SILENT /CLOSEAPPLICATIONS` auto-launching the updated binary), and macOS (`.pkg`).
  - Safeguards against auto-restarting while Minecraft is actively running.

### Changed
- **Refined, Friendlier Minimalist UI (`oxidemc-ui`)**:
  - Switched `iced` to a custom Obsidian Graphite (Dark) & Porcelain Neutral (Light) `Theme::custom` palette so every native widget (`toggler`, `slider`, `pick_list`, `progress_bar`, `text_editor`) harmonizes seamlessly without mismatched default blue chrome.
  - Added strictly monochrome hairline SVG navigation icons (zero colorful/emoji icons), subtle elevation shadows, segmented pill tabs, ghost/ghost-danger buttons replacing harsh solid red button blocks, a non-overflowing 2-tier Instances action toolbar, a collapsible RAM/JVM panel, and clear Java 22+ Rust FFM readiness indicators.
  - Capped live Console widget rendering to the latest 400 matching lines for snappy UI repaints during heavy modpack logs while preserving full transcript copy & crash analysis.

### Security
- **External Browser URL Validation**: Validated `Message::OpenUrl` via `validate_external_browser_url` (HTTPS-only, non-private host, no control/whitespace chars) before calling `open::that`.
- **Hardened Image Cache Downloads**: Pinned icon/avatar fetches to `TRUSTED_IMAGE_HOSTS`, enforced streaming 512 KiB caps (no unbounded response buffering), verified image magic bytes (PNG/JPEG/GIF/WebP/ICO), and wrote cache files atomically.
- **Hardened Portable Java Archive Extraction**: Enforced `TRUSTED_JAVA_HOSTS`, ZIP symlink rejection, TAR path/device/symlink escape validation, entry-count caps, and `copy_limited` Zip Bomb bounds.
- **Complete Token Redaction & Atomic Persistence**: Upgraded `redact_sensitive_text` to scrub all occurrences of `--accessToken`, `Bearer`, and JSON token fields; switched `config.toml`, `instance.json`, and `oxide-companion.jar` sync (with symlink rejection) to atomic temp-file + rename writes.

---

## [0.7.0] — 2026-12-07

### Added
- **Live F3 Debug HUD Telemetry (`OxideDebugHudMixin` + `OxideMetrics`)**: Displays live `OxideEngine v0.7.0 (Rust ABI v4 • N Mixins)` and real-time lock-free `LongAdder` counters (`Chunks`, `Noise`, `Particles`, `Occluded`, `Threads`) right on Minecraft 26.x's F3 screen alongside Sodium & ImmediatelyFast, plus a concise Console telemetry line after startup.
- **Creative-Flight Thread Priority Governor (`OxideThreadGovernor`)**: Lock-free `ThreadGroup.enumerate` scheduler prioritizing `Render thread` (`MAX_PRIORITY`) while demoting background chunk-gen workers (`Worker-Main-*`, `IO-Worker-*`, `Chunk Render Task Executor*`) to `MIN_PRIORITY` and easing `Server thread` on `<=4`-thread CPUs — reducing FPS drops when flying fast in Creative mode on 2-core CPUs.
- **Fused Rust Dual-Perlin `NormalNoise` Acceleration (`oxidemc-native` ABI v4 + `RustNormalNoiseMixin`)**: Evaluates both `first` and `second` octave stacks (`16–32` octaves) of `NormalNoise.getValue(x, y, z)` in a single zero-allocation `Linker.Option.critical(false)` Rust call with 100% IEEE-754 bit-exact world-gen parity.

### Fixed
- **Active Rust Mixins Coverage**: Split `RustPerlinNoiseMixin` (`getValue(DDD)D`) from optional deprecated `RustPerlinNoiseExMixin` (`getValue(DDDDDZ)D`) so core Rust Perlin noise never gets skipped if a Minecraft version removes the deprecated 6-arg overload.
- **Particle Culling Alongside `EntityCulling`**: Added lightweight 50ms-throttled player camera lookup in `OxideWorldOcclusion` so `FastParticleCullMixin` still culls distant particles even when `EntityCulling` replaces our chunk scanner.
- **Zero-Noise Console Output**:
  - Passed `--sun-misc-unsafe-memory-access=allow` on Java 24/25 (JEP 498) to suppress Sodium's 4 `sun.misc.Unsafe::putFloat` deprecation warnings.
  - Classified empty stderr lines, `Gtk-WARNING`, `MESA-INTEL: warning`, `ATTENTION: vblank_mode`, `WARNING: sun.misc.Unsafe`, and offline-mode Realms `SignedJWT: 0` probes as `INFO`/`WARN` instead of red `[ERR]`.

---

## [0.6.1] — 2026-12-07

### Performance (Low-End Dual-Core / Intel HD iGPU Overhaul)
- **Fixed `Optimize FPS` Not Updating Existing `options.txt`**: `apply_zero_impact_configs` now updates existing keys in-place (`renderDistance`, `simulationDistance`, `graphicsMode`, `renderClouds`, `ao`, `biomeBlendRadius`, `mipmapLevels`, `entityShadows`, `particles`, `entityDistanceScaling`) and refreshes `config/sodium-options.json` (`leaves_quality: FAST`, `weather_quality: FAST`, `cloud_quality: OFF/FAST`, `enable_vignette: false`, `cpu_render_ahead_limit: 1`).
- **Eliminated 2-Core CPU Contention (`i3-4005U` / Intel HD 4400 class)**:
  - Capped Sodium `chunk_builder_threads` to `1` and G1GC to `-XX:ParallelGCThreads=2 -XX:ConcGCThreads=1` on `<=4`-thread CPUs so the Integrated Server no longer stalls above 50 ms/tick.
  - Switched Mesa to `MESA_GLTHREAD=false` on `<=4`-thread CPUs (preventing GL dispatch thread starvation) and disabled slow AOT Cache training on the `Potato PC` preset.
  - Added `moreculling` and `badoptimizations` to the 1-click `Optimize FPS` stack (auto-skipped if unavailable for a given MC version).
  - Companion Mod now skips spawning `OxideWorldOcclusion` background scanner when `EntityCulling` is already loaded, while keeping zero-cost distant particle culling active.

### Security Hardening
- **New `oxidemc_core::security` Module**:
  - **Global HTTPS-Only HTTP Client**: Enforced `.https_only(true)` and bounded redirects (`5`) in `build_http_client()`.
  - **Fail-Closed Auto-Updater**: Pinned update assets & `SHA256SUMS.txt` strictly to `https://github.com/LocShadowVN/OxideMC/releases/download/`, sanitized filenames, and refused to download or run any installer without a verified SHA-256 match.
  - **Hardened Rhai Script Sandbox**: Restricted `sync_dir` sources inside OxideMC's canonical data root (blocking host file exfiltration like `~/.ssh` or `/etc`), enforced HTTPS + SSRF private/loopback IP blocking + 2 MiB JSON limit in `http_get_json`, and blocked dangerous JVM flags (`-javaagent`, `-agentlib`, `-XX:OnError`, `-XX:OnOutOfMemoryError`) in `set_jvm_args`.
  - **Hardened `.mrpack`, Backups & Natives**: Enforced HTTPS + trusted CDN domain allowlist + mandatory SHA-512/SHA-1 hashes on `.mrpack` downloads, `safe_join` on all Modrinth filenames & world/content actions (`toggle_content`, `remove_content`, `backup_worlds`), Unix symlink rejection, and Zip Bomb decompression caps (`256 MiB/file`, `2 GiB/archive`, `10,000 entries`).
  - **Credential Protection**: Atomic writes with owner-only `0600` Unix permissions for `accounts.json` and automatic `--accessToken` / `Bearer` token redaction in console logs and clipboard exports.

### Fixed
- **Crash Analyzer False Positive on `JVM Flags:`**: Ignored Minecraft's startup `JVM Flags:` summary line and `-Xlog:aot=error` flag so normal launches no longer trigger `"Invalid JVM Option or Java 25 AOT Cache Mismatch"`.

---

## [0.6.0] — 2026-12-07

### Added
- **Rust-Powered Fabric Mixin Acceleration Engine (`oxide-companion-mod` + `oxidemc-native` ABI v3)**:
  - **Self-Verifying Mixin Config Plugin (`OxideMixinPlugin`)**: Inspects runtime Minecraft bytecode via ASM `ClassNode` before applying any Mixin so unsupported/renamed methods are skipped gracefully with zero crash risk, and automatically yields to overlapping user mods (`ModernFix`, `LazyDFU`, `EntityCulling`).
  - **LazyDFU Fast-Boot Mixin (`LazyDataFixerMixin`)**: Skips Minecraft's multi-second eager `DataFixerBuilder$Result.optimize(...)` CPU storm at boot across MC 1.19.4–26.x+, cutting cold launch time by 3–12s and saving ~150–250 MB RAM while preserving full on-demand legacy world upgrading.
  - **Zero-Copy Rust SIMD `SimpleBitStorage.unpack(int[])` (`RustBitStorageMixin`)**: Uses Java 25 `Linker.Option.critical(true)` direct heap-array access into monomorphized Rust const-generic bit unpackers (`1..=16` bits), accelerating chunk section unpacking for both Sodium and vanilla with 100% bit-exact parity.
  - **Bit-Exact Multi-Octave Rust `PerlinNoise` (`RustPerlinNoiseMixin` + `OxidePerlinBridge`)**: Compiles immutable multi-octave `PerlinNoise` instances into lock-free Rust handles (`Linker.Option.critical(false)`, auto-freed via `java.lang.ref.Cleaner`) for faster world/terrain/biome generation with identical seed output.
  - **Rust 3D DDA World Occlusion Engine (`WorldOcclusionGrid` + `RustEntityOcclusionMixin` + `RustBlockEntityOcclusionMixin` + `FastParticleCullMixin`)**: Direct-mapped 16×8×16 chunk-section opacity ring buffer (~1.08 MB in Rust L3 cache) fed by a low-priority background scanner (`<1%` CPU), culling hidden entities, chests/signs/banners, and distant/occluded particles behind solid full-cube walls — stacking cleanly on top of Sodium.
  - Extended CPU Benchmark in Settings to measure ABI v3 `SimpleBitStorage` unpack and 4-octave `PerlinNoise` throughput.

### Performance
- **Dramatically Faster Game Launch Preparation**:
  - Disk-cached Fabric/Quilt `LoaderProfile` under `meta/loaders/` (24h TTL + offline fallback), eliminating sequential `meta.fabricmc.net` HTTPS round-trips on repeat launches.
  - Fast-path size verification (`download_batch_fast`) skips re-reading and SHA-1 hashing 150+ MB of cached immutable libraries on every launch (`Verify / Repair` still runs strict SHA-1/SHA-512 checks in `spawn_blocking`).
  - Fingerprinted native library extraction (`natives/.extracted.fp`) and asset index verification stamps (`assets/indexes/<id>.verified`) skip redundant 20 MB ZIP extractions and 4,000-file scans on warm launches.
  - Scoped `-XX:+AlwaysPreTouch` to the `LowLatency` preset so default `UltraFps`/`Balanced`/`PotatoPc` launches skip multi-second eager heap page-faulting.

### Fixed
- **False-Positive Red Console Logs & Crash Banner**:
  - Fixed Crash Analyzer triggering `"Missing Dependency or Mod Conflict"` on harmless Java 25 AOT unified logs (`[warning][aot] Skipping .../ModResolutionException: Signed JAR`).
  - Added `-Xlog:aot=error` when AOT cache is enabled to silence `[warning][aot]` signed-JAR spam.
  - Fixed `GameLogEntry::classify` flagging Fabric mod-tree lines (`|-- fabric-crash-report-info-v1`), `[main/WARN]` lines on stderr (e.g. Sodium workarounds), offline-mode Mojang 401 attribute probes, and Linux `xkbcommon` Compose warnings as red `[ERR]`.
  - Automatically sets `XCOMPOSEFILE=/usr/share/X11/locale/en_US.UTF-8/Compose` on Linux `vi_VN` locales when unset and available, preventing legacy `vi_VN.tcvn/Compose` UTF-8 error spam during GLFW/X11 startup.

---

## [0.5.1] — 2026-12-06

### Fixed
- **JVM Flag Ordering (`G1NewSizePercent` Experimental Option Error)**: Deduplicated `-XX:+UnlockExperimentalVMOptions` and G1GC tuning flags inside `apply_plan_to_launch_spec` so `-XX:+UnlockExperimentalVMOptions` always strictly precedes `-XX:G1NewSizePercent` / `-XX:G1MaxNewSizePercent`.
- **Java 25 ZGC + AOT Cache Compatibility**: Disabled CDS/AOT Cache flags when Generational ZGC is active (preventing `[error][aot] Cannot use CDS heap data` due to `-XX:-UseCompressedOops`).
- **Fabric Companion Mod Entrypoint**: Switched `OxideCompanionMod::onInitializeClient` to a Fabric/Quilt functional-interface static entrypoint so it initializes cleanly without requiring compile-time `fabric-loader` interfaces, and synced `oxide-companion.jar` by content bytes.
- **Session-Scoped Crash Analyzer**: Scoped crash log and `crash-reports/` fallback analysis strictly to the current launch session (flushing final stderr/stdout lines on exit and detecting `Improperly specified VM option` / `Could not create the Java Virtual Machine`), preventing stale crash reports from earlier sessions from being displayed.

---

## [0.5.0] — 2026-12-06

### Fixed
- **Critical Launch Fix (MC 1.19–26.x LWJGL / SDL Natives)**:
  - Fixed Maven library deduplication (`maven_dedup_key`) previously dropping `:natives-linux` / `:natives-windows` / `:natives-macos` classifier JARs against their main LWJGL Java JARs, which caused `NoClassDefFoundError: Could not initialize class org.lwjgl.system.Library` and `SDL Platform: ~~ERROR~~` on Minecraft 26.3 and modern versions.
  - Added host OS/architecture filtering (`native_classifier_matches_host`) and dual native loading (keeps matching `:natives-*` JARs on classpath AND extracts matching-arch `.so`/`.dll`/`.dylib` binaries into `instance/natives/`).
  - Fixed JVM argument insertion cursor bug in `apply_plan_to_launch_spec` so OxideBoost flags never jump across `-Djava.library.path` or `-cp <classpath>`.
  - Added SHA-256 fingerprinting and automatic invalidation/re-training for Java 25 AOT Cache (`mc-java25.aot.fp` + `-XX:AOTMode=auto` + auto-recovery on early exit) so adding/updating mods never breaks startup.
  - Fixed sidebar download progress bar staying stuck after launch/download completion by draining residual progress events and guarding with active task state.
  - Replaced `\t` tab characters with 4 spaces in console logs to eliminate missing-glyph box characters (`▯`) in stack traces and crash reports.

### Added
- **Full Internationalization (English Default + Settings Language Switcher)**:
  - UI now defaults to **English (`Language::En`)** across all screens, menus, dropdowns, status banners, and Crash Analyzer diagnostics.
  - Instant live switcher between **English** and **Tiếng Việt** in **Settings → Language, Appearance & Behavior** (persisted in `config.toml`).
- **Complete Oxide Native FFM Companion Mod (`oxide-companion-mod`)**:
  - Updated `OxideNativeBridge.java` to bind all 8 ABI v2 functions (`abiVersion`, `mortonEncode`, `cullSectionsBatch`, `cullSectionsSphereFrustum`, `greedyMesh`, `isOccluded`, `packPalette`, `unpackPalette`).
  - Added `OxideNativeRuntime.java` with zero-GC reusable off-heap FFM scratch buffers and <1 ms startup verification, `build.sh` (pure JDK 25 `javac`/`jar`), automatic CI packaging across `.deb`/`.sh`/`.exe`/`.pkg`, and optional auto-sync into Java 25 Oxide/Fabric/Quilt instances.
- **Instance Management & Reliability Upgrades**:
  - **Verify / Repair** action per instance (cleans `natives/`, refreshes version metadata, re-verifies SHA-1 checksums, and re-extracts natives).
  - **Edit Instance Profile** drawer (rename, change MC version/loader/loader version, custom window resolution & fullscreen, per-instance Java binary path).
  - **Two-step Delete Confirmation** (`Delete` → `Confirm Delete` / `Cancel`) and live Instance search filter.
  - **Expanded Drag & Drop**: drop `.mrpack` (import modpack), `.jar` (add mod), or `.zip` (add shader/resourcepack) directly onto the window.
  - Restricted Create Instance loader picker to directly supported loaders (**Oxide**, **Fabric**, **Quilt**, **Vanilla**).
- **Modrinth Store & Console Upgrades**:
  - **Category Quick-Filter Pills** (Optimization, Technology, Adventure, Magic, Utility, Library), **Version Picker Drawer** (inspect & install any specific compatible version), and **Web** link button.
  - **Console**: **Copy Logs** (clipboard), **Open Crash Report**, and upgraded bilingual **Crash Analyzer** (detects LWJGL/SDL native init failures, AOT cache / invalid JVM flags, corrupt JARs, display/OpenGL errors, Java mismatch, OOM, Mod deps, Mixin errors, plus automatic `crash-reports/` file fallback).
  - **Settings**: Custom global Java path override, auto-switch to Console on launch toggle, Java 25 AOT Cache toggle, and Companion Mod auto-sync toggle.

---

## [0.4.0] — 2026-12-06

### Added
- **Built-in Auto-Updater (`oxidemc-core::updater`)**:
  - Automatically checks GitHub Releases on startup (configurable in Settings) and supports manual checks.
  - Downloads the matching native OS installer, verifies integrity against `SHA256SUMS.txt`, and invokes the system installer directly.
- **Native System Installers (Replacing Portable Archives)**:
  - **Debian / Ubuntu**: `oxidemc_0.4.0_amd64.deb` with `postinst`/`postrm` desktop menu & icon cache integration (zero OpenSSL / zero Java `apt` dependencies).
  - **Universal Linux (Arch / Fedora / openSUSE)**: Self-extracting `oxidemc-0.4.0-linux-x86_64-installer.sh` installing into `~/.local` with desktop integration and an `oxidemc-uninstall` command.
  - **Windows**: Inno Setup installer (`oxidemc-0.4.0-windows-x86_64-setup.exe`) with Start Menu, Desktop shortcut, and Add/Remove Programs uninstaller.
  - **macOS (`arm64`)**: Signed-layout `OxideMC-0.4.0-macos-arm64.pkg` installing `/Applications/OxideMC.app`.
- **Hybrid Rust-in-Minecraft Expansion (`oxidemc-native` — ABI v2)**:
  - Spherical Fog + Gribb–Hartmann Frustum combined culling (`oxidemc_cull_sections_sphere_frustum`) to cull ~21.5% extra invisible diagonal corner chunks hidden inside circular fog.
  - Bit-packed blockstate palette compression/decompression kernels (`oxidemc_pack_palette_indices` / `oxidemc_unpack_palette_indices`).
  - Built-in CPU self-benchmark (`Settings → Chạy Benchmark CPU`) measuring Greedy Meshing quad reduction, Frustum+Fog throughput, and 3D DDA speed on your hardware.
  - Fabric companion mod skeleton (`oxide-companion-mod/`) binding `liboxidemc_native` via Java 25 FFM.
- **World Manager, Backup Restore & Instance Duplication**:
  - Dedicated **Worlds** tab per instance (disk size, single-world ZIP backup, 1-click ZIP backup restore, safe delete) + 1-click **Duplicate Instance**.
- **Automatic Crash Analyzer (`oxidemc-core::crash`)**:
  - Diagnoses Java version mismatches (`class file version 69.0` → Java 25), `OutOfMemoryError`, missing Fabric mod dependencies, Mixin errors, and OpenGL/GLFW driver failures directly in Console.
- **Modrinth Pagination & Installed Mod Filter**:
  - Previous / Next page navigation in Modrinth Store and instant search filtering in Installed Mods.

### Changed
- **Minimal Professional UI Redesign**: Replaced flashy colors and decorative Unicode icons/emojis with a clean Neutral Graphite / Zinc palette, restrained semantic accents, hairline borders, and crisp typography.
- Prioritized Offline/Local accounts at the top of Accounts while keeping Microsoft OAuth Device Code and Forge/NeoForge deferred for future releases.

---

## [0.3.0] — 2026-12-06 (First Public Release)

> **Note**: This is the **inaugural public release** of OxideMC Launcher (tagged `v0.3.0` following internal `v0.1.0` core scaffold and `v0.2.0` OxideBoost milestones). Licensed under **GNU GPL-3.0-only**.

### Highlights
- **100% Pure Rust Stack**: Native GPU-accelerated UI (`iced 0.14`, zero Electron/WebView/JS), pure-Rust TLS (`reqwest 0.13` + `rustls`, zero `libssl` linkage), pure-Rust archives (`zip`, `flate2`, `tar`), and embedded `rhai 1.27` automation engine.
- **Minecraft 26.x & Java 25 Ready**: Automatic Java major version mapping (`MC 26.1–26.3+` & `26w*` → **Java 25**, `1.20.5–1.21.x` → **Java 21**, `1.17–1.20.4` → **Java 17**, `≤1.16.5` → **Java 8**).
- **Zero Debian / Linux Dependency Hell**: Isolated portable Eclipse Adoptium Temurin runtime downloads (`~/.local/share/oxidemc/runtimes/`), automatic `glibc`/`musl` detection, JRE → JDK fallback, and post-install `ldd` runtime dependency audit.
- **OxideBoost Ultra-FPS Runtime (`oxidemc-boost`)**:
  - Hardware auto-detection (CPU threads, system RAM, NVIDIA/AMD/Intel GPU, Linux GameMode).
  - Java 25 Compact Object Headers (`-XX:+UseCompactObjectHeaders`, JEP 519), Project Leyden AOT Class-Loading Cache (`-XX:AOTCacheOutput` → `-XX:AOTCache`), and Generational ZGC / low-pause G1GC tuning.
  - Selectable presets: **Ultra FPS**, **Potato PC (Low-End / iGPU)**, **Balanced**, and **Low Latency**.
  - 1-click installation of curated zero-gameplay-impact Modrinth optimization mods (`sodium`, `lithium`, `immediatelyfast`, `ferrite-core`, `entityculling`, `modernfix`) + calibrated hardware configs.
- **Incremental Rust-in-Minecraft Engine (`oxidemc-native`)**:
  - Pure-Rust `cdylib` exposing C ABI for Java 25 FFM API (`--enable-native-access=ALL-UNNAMED -Doxidemc.native.lib=...`).
  - Bitmask 3D Greedy Meshing (60%–99% quad reduction), Gribb–Hartmann Frustum Culling, Amanatides–Woo 3D Voxel DDA Occlusion on a 512-byte L1 bitset, and 3D Morton Z-Order hashing.
- **Modrinth Store & `.mrpack` Management**:
  - 1-click install for Mods, Modpacks (`.mrpack`), Shaders, and Resource Packs with recursive required dependency resolution and bulk updater.
  - Async disk-cached Modrinth icon thumbnails and player skin head avatars.
  - Drag-and-drop local `.mrpack` import + 1-click export Instance to `.mrpack`.
- **Automation Studio (Rhai + Visual Rule Builder)**:
  - Lifecycle hooks (`Pre-Launch`, `Post-Exit`, `On-Instance-Create`, `On-Mod-Install`, `Manual`), no-code Visual Rule Builder compiling to Rhai, and 5 built-in templates.
- **Cross-Platform Packaging**:
  - Automated GitHub Releases for **Debian/Ubuntu `.deb`** (`amd64`, zero OpenSSL / zero Java `apt` dependencies), Linux `.tar.gz`, Windows `.zip`, and macOS arm64 `.tar.gz` with `SHA256SUMS.txt`.

### Known Limitations / Planned Next
- **Forge & NeoForge** automated installer patching is planned for a future release (Vanilla, Fabric, Quilt, and Oxide work out of the box).
- **Microsoft OAuth Device Code** refinement (custom Azure App ID setup / polish) is deferred; Offline/Local accounts with exact Mojang UUIDv3 parity work immediately.
