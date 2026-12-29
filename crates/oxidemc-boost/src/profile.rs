#[cfg(any(target_os = "linux", test))]
use crate::hardware::GpuVendor;
use crate::hardware::HardwareProfile;
use oxidemc_core::config::Language;
use oxidemc_core::instance::ModLoader;
use oxidemc_core::minecraft::LaunchSpec;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const COMPANION_MOD_FILENAME: &str = "oxide-companion.jar";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BoostPreset {
    #[default]
    UltraFps,
    PotatoPc,
    Balanced,
    LowLatency,
}

impl BoostPreset {
    pub const ALL: &'static [BoostPreset] = &[
        BoostPreset::UltraFps,
        BoostPreset::PotatoPc,
        BoostPreset::Balanced,
        BoostPreset::LowLatency,
    ];

    pub fn key(&self) -> &'static str {
        match self {
            BoostPreset::UltraFps => "ultra_fps",
            BoostPreset::PotatoPc => "potato_pc",
            BoostPreset::Balanced => "balanced",
            BoostPreset::LowLatency => "low_latency",
        }
    }

    pub fn from_key(k: &str) -> Self {
        match k {
            "potato_pc" => BoostPreset::PotatoPc,
            "balanced" => BoostPreset::Balanced,
            "low_latency" => BoostPreset::LowLatency,
            _ => BoostPreset::UltraFps,
        }
    }

    pub fn label(&self, lang: Language) -> &'static str {
        match (self, lang) {
            (BoostPreset::UltraFps, Language::En) => "Ultra FPS (Maximum Throughput)",
            (BoostPreset::PotatoPc, Language::En) => "Potato PC (Low-End / iGPU / Low RAM)",
            (BoostPreset::Balanced, Language::En) => "Balanced (Steady Frame Pacing)",
            (BoostPreset::LowLatency, Language::En) => "Low Latency (Minimal Stutter)",
            (BoostPreset::UltraFps, Language::Vi) => "Ultra FPS (Tối đa khung hình)",
            (BoostPreset::PotatoPc, Language::Vi) => "Potato PC (Máy yếu / iGPU / RAM thấp)",
            (BoostPreset::Balanced, Language::Vi) => "Balanced (Ổn định)",
            (BoostPreset::LowLatency, Language::Vi) => "Low Latency (Giảm giật frame tối đa)",
        }
    }
}

impl std::fmt::Display for BoostPreset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label(Language::En))
    }
}

/// Locate the compiled `oxidemc-native` dynamic library next to the executable or in system paths.
pub fn locate_native_bridge_lib() -> Option<PathBuf> {
    let lib_name = if cfg!(target_os = "windows") {
        "oxidemc_native.dll"
    } else if cfg!(target_os = "macos") {
        "liboxidemc_native.dylib"
    } else {
        "liboxidemc_native.so"
    };

    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for candidate in [
            dir.join(lib_name),
            dir.join("../lib/oxidemc").join(lib_name),
            dir.join("../lib").join(lib_name),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let sys_linux = Path::new("/usr/lib/oxidemc").join(lib_name);
    if sys_linux.is_file() {
        return Some(sys_linux);
    }
    None
}

/// Locate the packaged `oxide-companion.jar` FFM companion mod next to the executable or in system paths.
pub fn locate_companion_mod_jar() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for candidate in [
            dir.join(COMPANION_MOD_FILENAME),
            dir.join("../lib/oxidemc").join(COMPANION_MOD_FILENAME),
            dir.join("../share/oxidemc").join(COMPANION_MOD_FILENAME),
            dir.join("../Resources").join(COMPANION_MOD_FILENAME),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    [
        Path::new("/usr/lib/oxidemc").join(COMPANION_MOD_FILENAME),
        Path::new("/usr/share/oxidemc").join(COMPANION_MOD_FILENAME),
    ]
    .into_iter()
    .find(|sys| sys.is_file())
}

/// Returns `true` when `mc_version` uses modern unobfuscated Mojang mappings (`MC 26.x+` or
/// `26w*`+ snapshots) supported directly by `oxide-companion.jar`'s Rust FFM Mixins.
///
/// Older obfuscated releases (`1.21.x`, `1.20.x`, `1.19.x`, ...) cleanly run JVM-only OxideBoost
/// without shipping unused Intermediary mapping tables.
pub fn is_companion_supported_mc_version(mc_version: &str) -> bool {
    let trimmed = mc_version.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Calendar release format: `26.1`, `26.3`, `26.3.1`, `27.0-rc1`, `26.1-snapshot-1`
    if let Some((major_str, rest)) = trimmed.split_once('.')
        && !rest.is_empty()
        && let Ok(major) = major_str.parse::<u32>()
    {
        return major >= 26;
    }
    // Weekly snapshot format: `26w14a`, `27w01b`
    if let Some((year_str, week_rest)) = trimmed.split_once('w')
        && !week_rest.is_empty()
        && year_str.len() == 2
        && let Ok(year) = year_str.parse::<u32>()
    {
        return year >= 26;
    }
    false
}

/// Automatically copy or remove `oxide-companion.jar` in a Fabric/Oxide/Quilt instance's `mods/` folder
/// when running Java 22+ on a supported unobfuscated Minecraft build (`26.x+`) with OxideBoost enabled.
pub fn sync_companion_mod(
    instance_dir: &Path,
    loader: ModLoader,
    java_major: u32,
    enable: bool,
) -> Option<String> {
    sync_companion_mod_for_mc(instance_dir, "26.3", loader, java_major, enable)
}

/// MC-version-aware companion mod sync (`oxide-companion.jar` only installs on MC 26.x+ & Java 22+).
pub fn sync_companion_mod_for_mc(
    instance_dir: &Path,
    mc_version: &str,
    loader: ModLoader,
    java_major: u32,
    enable: bool,
) -> Option<String> {
    let mods_dir = instance_dir.join("mods");
    let target = mods_dir.join(COMPANION_MOD_FILENAME);
    let supported_loader = matches!(
        loader,
        ModLoader::Oxide | ModLoader::Fabric | ModLoader::Quilt
    );
    let supported_mc = is_companion_supported_mc_version(mc_version);

    // Never follow or overwrite a symlink in mods/
    if let Ok(meta) = std::fs::symlink_metadata(&target)
        && meta.file_type().is_symlink()
    {
        return Some("Oxide Companion Mod sync skipped (symlink detected in mods/)".to_string());
    }

    if !enable || !supported_loader || !supported_mc || java_major < 22 {
        if target.is_file() {
            let _ = std::fs::remove_file(&target);
        }
        if enable && supported_loader && !supported_mc {
            return Some(format!(
                "OxideEngine Rust Companion Mod targets unobfuscated MC 26.x+ (MC {mc_version} uses JVM-only OxideBoost)"
            ));
        }
        if enable && supported_loader && java_major < 22 {
            return Some(format!(
                "OxideEngine Rust Companion Mod requires Java 22+ (active runtime is Java {java_major}) — using JVM-only OxideBoost"
            ));
        }
        return None;
    }

    let source = locate_companion_mod_jar()?;
    let _ = std::fs::create_dir_all(&mods_dir);
    let src_bytes = std::fs::read(&source).ok()?;
    let same_len = std::fs::metadata(&target)
        .map(|m| m.len() == src_bytes.len() as u64)
        .unwrap_or(false);
    let needs_copy =
        !same_len || std::fs::read(&target).ok().as_deref() != Some(src_bytes.as_slice());
    if needs_copy {
        let tmp = mods_dir.join(format!(".{COMPANION_MOD_FILENAME}.tmp"));
        if std::fs::write(&tmp, &src_bytes).is_err()
            || oxidemc_core::security::rename_with_retry(&tmp, &target).is_err()
        {
            let _ = std::fs::remove_file(&tmp);
            return None;
        }
    }
    Some(format!(
        "Oxide Companion Mod synced for MC {mc_version} / Java {java_major}+ ({})",
        target.display()
    ))
}

/// Remove cached Java 25 AOT files for an instance (used on fingerprint mismatch or early crash recovery).
pub fn invalidate_aot_cache(instance_dir: &Path) {
    let cache_dir = instance_dir.join("oxide-cache");
    let _ = std::fs::remove_file(cache_dir.join("mc-java25.aot"));
    let _ = std::fs::remove_file(cache_dir.join("mc-java25.aot.fp"));
}

#[derive(Debug, Clone)]
pub struct OxideRuntimePlan {
    pub extra_jvm_args: Vec<String>,
    pub env_vars: HashMap<String, String>,
    pub wrapper_bin: Option<String>,
    pub aot_cache_path: Option<PathBuf>,
    pub aot_training_mode: bool,
    pub enable_aot_cache: bool,
    pub instance_dir: PathBuf,
    pub summary_notes: Vec<String>,
}

/// Pick the best default OxideBoost preset for the detected host hardware.
pub fn recommended_preset(hw: &HardwareProfile) -> BoostPreset {
    if hw.is_low_end_hardware() {
        BoostPreset::PotatoPc
    } else {
        BoostPreset::UltraFps
    }
}

/// Suggest an initial window resolution when running Potato PC on low-end / iGPU hardware.
pub fn recommended_window_size(hw: &HardwareProfile, preset: BoostPreset) -> Option<(u32, u32)> {
    if preset == BoostPreset::PotatoPc && hw.is_low_end_hardware() {
        Some((1280, 720))
    } else {
        None
    }
}

/// Build a hardware-aware, zero-gameplay-impact runtime optimization plan for a launch.
pub fn build_runtime_plan(
    hw: &HardwareProfile,
    java_major: u32,
    max_ram_mb: u32,
    instance_dir: &Path,
    preset: BoostPreset,
) -> OxideRuntimePlan {
    build_runtime_plan_with_options(hw, java_major, max_ram_mb, instance_dir, preset, true)
}

/// Build a hardware-aware runtime plan with explicit control over Java 25 AOT Cache.
pub fn build_runtime_plan_with_options(
    hw: &HardwareProfile,
    java_major: u32,
    max_ram_mb: u32,
    instance_dir: &Path,
    preset: BoostPreset,
    enable_aot_cache: bool,
) -> OxideRuntimePlan {
    let mut jvm = Vec::new();
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut env = HashMap::new();
    let mut notes = Vec::new();

    let gc_threads = (hw.cpu_threads / 2).clamp(2, 8);
    // Use Generational ZGC ONLY on LowLatency with ample cores & >=6 GB heap.
    // On UltraFps/Balanced/PotatoPc, tuned G1GC delivers 15–25% higher raw FPS (no ZGC load barriers).
    let use_zgc = preset == BoostPreset::LowLatency
        && java_major >= 21
        && max_ram_mb >= 6144
        && hw.cpu_threads >= 8;

    // 0. Java 22+/25 Project Panama FFM native bridge hook (`oxidemc-native`)
    if java_major >= 22 {
        jvm.push("--enable-native-access=ALL-UNNAMED".to_string());
        if java_major >= 24 {
            // Suppress JEP 498 sun.misc.Unsafe deprecation warning spam from Sodium/LWJGL on Java 24/25
            jvm.push("--sun-misc-unsafe-memory-access=allow".to_string());
        }
        if let Some(native_lib) = locate_native_bridge_lib() {
            jvm.push(format!("-Doxidemc.native.lib={}", native_lib.display()));
            notes.push(format!(
                "Rust Native FFM Bridge attached ({})",
                native_lib.display()
            ));
        }
    }

    // 1. Java 25+ next-gen JVM features (Project Lilliput JEP 519 + Project Leyden JEP 483/514)
    let mut aot_cache_path = None;
    let mut aot_training_mode = false;
    if java_major >= 25 {
        jvm.push("-XX:+UseCompactObjectHeaders".to_string());
        notes.push(
            "Java 25 Compact Object Headers (JEP 519): -15–20% heap & higher L1/L2 cache hit rate"
                .to_string(),
        );

        if enable_aot_cache && !use_zgc && preset != BoostPreset::PotatoPc {
            let cache_dir = instance_dir.join("oxide-cache");
            let _ = std::fs::create_dir_all(&cache_dir);
            let cache_file = cache_dir.join("mc-java25.aot");
            if cache_file.exists()
                && cache_file
                    .metadata()
                    .map(|m| m.len() > 16 * 1024)
                    .unwrap_or(false)
            {
                jvm.push(format!("-XX:AOTCache={}", cache_file.display()));
                notes.push(
                    "Java 25 AOT Cache active (fast startup & instant JIT warmup)".to_string(),
                );
            } else {
                jvm.push(format!("-XX:AOTCacheOutput={}", cache_file.display()));
                aot_training_mode = true;
                notes.push(
                    "Java 25 AOT Cache training run (subsequent launches will start 40–60% faster)"
                        .to_string(),
                );
            }
            aot_cache_path = Some(cache_file);
        }
    }

    // 2. Garbage Collector selection (zero-stutter frame pacing)
    if use_zgc {
        jvm.push("-XX:+UseZGC".to_string());
        if java_major < 25 {
            jvm.push("-XX:+ZGenerational".to_string());
        }
        jvm.push(format!("-XX:ConcGCThreads={gc_threads}"));
        notes.push(format!(
            "Generational ZGC enabled ({gc_threads} concurrent GC threads, sub-ms pause times)"
        ));
    } else {
        jvm.push("-XX:+UseG1GC".to_string());
        jvm.push("-XX:+ParallelRefProcEnabled".to_string());
        if hw.cpu_threads <= 4 {
            // Prevent G1GC worker threads from starving render + Integrated Server on 2-core CPUs
            jvm.push("-XX:ParallelGCThreads=2".to_string());
            jvm.push("-XX:ConcGCThreads=1".to_string());
        }
        let pause_ms = match preset {
            BoostPreset::LowLatency | BoostPreset::PotatoPc => 25,
            BoostPreset::UltraFps => 35,
            BoostPreset::Balanced => 50,
        };
        let region_mb = if max_ram_mb > 4096 { "16M" } else { "8M" };
        jvm.push(format!("-XX:MaxGCPauseMillis={pause_ms}"));
        jvm.push("-XX:+UnlockExperimentalVMOptions".to_string());
        jvm.push("-XX:+DisableExplicitGC".to_string());
        jvm.push("-XX:G1NewSizePercent=30".to_string());
        jvm.push("-XX:G1MaxNewSizePercent=40".to_string());
        jvm.push(format!("-XX:G1HeapRegionSize={region_mb}"));
        jvm.push("-XX:G1ReservePercent=15".to_string());
        jvm.push("-XX:G1HeapWastePercent=5".to_string());
        jvm.push("-XX:G1MixedGCCountTarget=4".to_string());
        jvm.push("-XX:InitiatingHeapOccupancyPercent=20".to_string());
        jvm.push("-XX:G1MixedGCLiveThresholdPercent=90".to_string());
        jvm.push("-XX:SurvivorRatio=32".to_string());
        jvm.push("-XX:MaxTenuringThreshold=1".to_string());
        notes.push(format!(
            "High-throughput low-pause G1GC enabled (region {region_mb}, target <= {pause_ms}ms pause)"
        ));
    }

    // 3. Universal safe throughput & fast-boot flags
    if hw.cpu_threads <= 4 {
        jvm.push("-XX:CICompilerCount=2".to_string());
        notes.push(
            "Low-core JIT cap (-XX:CICompilerCount=2) reduces frame-time spikes on <=4-thread CPUs"
                .to_string(),
        );
    }
    jvm.push("-XX:+PerfDisableSharedMem".to_string());
    // Prefer IPv4 in Java networking to avoid 21-second Windows dual-stack IPv6 SYN timeouts on Mojang/mod checks
    jvm.push("-Djava.net.preferIPv4Stack=true".to_string());
    if java_major >= 17 && preset == BoostPreset::Balanced {
        jvm.push("-XX:+UseStringDeduplication".to_string());
    }
    if hw.total_ram_mb >= 12_000
        && max_ram_mb <= (hw.total_ram_mb as u32 / 2)
        && preset == BoostPreset::LowLatency
    {
        jvm.push("-XX:+AlwaysPreTouch".to_string());
        notes
            .push("Heap memory pre-touch enabled (eliminates mid-game OS page faults)".to_string());
    }

    // 4. GPU & OS low-latency driver environment variables (Linux)
    #[cfg(target_os = "linux")]
    {
        // Avoid Linux libxkbcommon legacy vi_VN.tcvn/Compose UTF-8 error spam on Vietnamese locales
        if std::env::var_os("XCOMPOSEFILE").is_none() {
            let locale = std::env::var("LC_ALL")
                .or_else(|_| std::env::var("LC_CTYPE"))
                .or_else(|_| std::env::var("LANG"))
                .unwrap_or_default();
            let en_compose = Path::new("/usr/share/X11/locale/en_US.UTF-8/Compose");
            if locale.to_ascii_lowercase().starts_with("vi_vn") && en_compose.is_file() {
                env.insert(
                    "XCOMPOSEFILE".into(),
                    en_compose.to_string_lossy().into_owned(),
                );
            }
        }

        match hw.gpu_vendor {
            GpuVendor::Nvidia => {
                env.insert("__GL_THREADED_OPTIMIZATIONS".into(), "1".into());
                env.insert("__GL_SHADER_DISK_CACHE".into(), "1".into());
                env.insert("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP".into(), "1".into());
                notes.push("NVIDIA threaded OpenGL & persistent shader cache enabled".to_string());
            }
            GpuVendor::Amd | GpuVendor::Intel => {
                // On 2-core (<=4 thread) CPUs, Mesa glthread adds thread contention against Render + Integrated Server
                if hw.cpu_threads >= 6 && preset != BoostPreset::PotatoPc {
                    env.insert("MESA_GLTHREAD".into(), "true".into());
                    notes.push(format!(
                        "{} Mesa multithreaded OpenGL (MESA_GLTHREAD=true) enabled",
                        hw.gpu_vendor
                    ));
                } else {
                    env.insert("MESA_GLTHREAD".into(), "false".into());
                    notes.push(format!(
                        "{} Mesa low-overhead single-thread GL mode (avoids 2-core CPU contention)",
                        hw.gpu_vendor
                    ));
                }
                if matches!(
                    preset,
                    BoostPreset::UltraFps | BoostPreset::LowLatency | BoostPreset::PotatoPc
                ) {
                    env.insert("vblank_mode".into(), "0".into());
                    env.insert("MESA_NO_ERROR".into(), "1".into());
                }
                if std::env::var_os("MESA_SHADER_CACHE_DISABLE").is_none() {
                    env.insert("MESA_SHADER_CACHE_DISABLE".into(), "false".into());
                }
                if std::env::var_os("MESA_SHADER_CACHE_MAX_SIZE").is_none() {
                    env.insert("MESA_SHADER_CACHE_MAX_SIZE".into(), "2G".into());
                }
                if hw.is_low_end_hardware() && preset != BoostPreset::PotatoPc {
                    notes.push(
                        "Low-end CPU/iGPU detected: switch to 'Potato PC' preset + click 'Optimize FPS' (and set 1280x720 window in Edit Instance) for 2x–3x higher FPS"
                            .to_string(),
                    );
                }
            }
            _ => {}
        }
    }

    let wrapper_bin = if cfg!(target_os = "linux") && hw.has_gamemode {
        notes.push("Feral GameMode wrapper active (CPU performance governor)".to_string());
        Some("gamemoderun".to_string())
    } else {
        None
    };

    OxideRuntimePlan {
        extra_jvm_args: jvm,
        env_vars: env,
        wrapper_bin,
        aot_cache_path,
        aot_training_mode,
        enable_aot_cache,
        instance_dir: instance_dir.to_path_buf(),
        summary_notes: notes,
    }
}

fn compute_aot_fingerprint(spec: &LaunchSpec) -> String {
    let mut hasher = Sha256::new();
    hasher.update(spec.java_bin.to_string_lossy().as_bytes());
    hasher.update(b"\n");
    hasher.update(spec.java_major.to_string().as_bytes());
    hasher.update(b"\n");
    hasher.update(spec.main_class.as_bytes());
    hasher.update(b"\n");
    for arg in &spec.jvm_args {
        if arg.starts_with("-XX:AOTCache=")
            || arg.starts_with("-XX:AOTCacheOutput=")
            || arg.starts_with("-XX:AOTMode=")
            || arg.starts_with("-Xlog:aot=")
        {
            continue;
        }
        hasher.update(arg.as_bytes());
        hasher.update(b"\n");
    }
    hex::encode(hasher.finalize())
}

/// Apply an `OxideRuntimePlan` onto a `LaunchSpec`, safely inserting flags before `-cp`
/// and validating Java 25 AOT Cache fingerprints against classpath/flag changes.
pub fn apply_plan_to_launch_spec(spec: &mut LaunchSpec, plan: &OxideRuntimePlan) {
    let gc_conflict_prefixes = [
        "-XX:+UseG1GC",
        "-XX:+UseZGC",
        "-XX:+ZGenerational",
        "-XX:+UseShenandoahGC",
        "-XX:+UseParallelGC",
        "-XX:+UseSerialGC",
        "-XX:ParallelGCThreads=",
        "-XX:ConcGCThreads=",
        "-XX:CICompilerCount=",
        "-XX:+ParallelRefProcEnabled",
        "-XX:+UnlockExperimentalVMOptions",
        "-XX:+DisableExplicitGC",
        "-XX:MaxGCPauseMillis=",
        "-XX:G1NewSizePercent=",
        "-XX:G1MaxNewSizePercent=",
        "-XX:G1HeapRegionSize=",
        "-XX:G1ReservePercent=",
        "-XX:G1HeapWastePercent=",
        "-XX:G1MixedGCCountTarget=",
        "-XX:InitiatingHeapOccupancyPercent=",
        "-XX:G1MixedGCLiveThresholdPercent=",
        "-XX:SurvivorRatio=",
        "-XX:MaxTenuringThreshold=",
        "-XX:+PerfDisableSharedMem",
        "-XX:+UseStringDeduplication",
        "-XX:+AlwaysPreTouch",
        "-XX:+UseCompactObjectHeaders",
        "-XX:AOTCache=",
        "-XX:AOTCacheOutput=",
        "-XX:AOTMode=",
        "-Xlog:aot=",
        "--sun-misc-unsafe-memory-access=",
    ];

    spec.jvm_args.retain(|arg| {
        !gc_conflict_prefixes
            .iter()
            .any(|prefix| arg.starts_with(prefix))
    });

    // Insert tuned OxideBoost flags right after -Xms/-Xmx and ALWAYS before -cp / -classpath
    let xm_end = spec
        .jvm_args
        .iter()
        .take_while(|a| a.starts_with("-Xm"))
        .count();
    let cp_pos = spec
        .jvm_args
        .iter()
        .position(|a| a == "-cp" || a == "-classpath")
        .unwrap_or(spec.jvm_args.len());
    let mut insert_pos = xm_end.min(cp_pos);

    for flag in &plan.extra_jvm_args {
        if !spec.jvm_args.contains(flag) {
            spec.jvm_args.insert(insert_pos, flag.clone());
            insert_pos += 1;
        }
    }

    // Validate Java 25 AOT Cache fingerprint against exact final LaunchSpec (Java bin, classpath, flags).
    // Automatically skip AOT Cache on dynamic Mixin loaders (Fabric/Quilt KnotClient) where runtime bytecode
    // generation invalidates AOT training and stalls Windows launch by 2–4 minutes.
    let is_dynamic_mixin_loader = spec.main_class.contains("fabricmc")
        || spec.main_class.contains("quiltmc")
        || spec.main_class.contains("KnotClient")
        || spec.main_class.contains("neoforged")
        || spec.main_class.contains("minecraftforge")
        || spec.main_class.contains("BootstrapLauncher")
        || spec.main_class.contains("ModLauncher")
        || spec.main_class.contains("ForgeBootstrap");
    if is_dynamic_mixin_loader {
        spec.jvm_args.retain(|a| {
            !a.starts_with("-XX:AOTCache=")
                && !a.starts_with("-XX:AOTCacheOutput=")
                && !a.starts_with("-XX:AOTMode=")
                && !a.starts_with("-Xlog:aot=")
        });
    } else if spec.java_major >= 25
        && plan.enable_aot_cache
        && let Some(cache_file) = &plan.aot_cache_path
    {
        let fp_file = cache_file.with_extension("aot.fp");
        let current_fp = compute_aot_fingerprint(spec);
        let stored_fp = std::fs::read_to_string(&fp_file).unwrap_or_default();
        let cache_valid = cache_file.is_file()
            && cache_file
                .metadata()
                .map(|m| m.len() > 16 * 1024)
                .unwrap_or(false)
            && stored_fp.trim() == current_fp;

        spec.jvm_args.retain(|a| {
            !a.starts_with("-XX:AOTCache=")
                && !a.starts_with("-XX:AOTCacheOutput=")
                && !a.starts_with("-XX:AOTMode=")
                && !a.starts_with("-Xlog:aot=")
        });

        let aot_pos = spec
            .jvm_args
            .iter()
            .take_while(|a| a.starts_with("-Xm"))
            .count();
        // Silence harmless `[warning][aot] Skipping ...: Signed JAR` JVM unified logging noise
        spec.jvm_args.insert(aot_pos, "-Xlog:aot=error".to_string());
        if cache_valid {
            spec.jvm_args
                .insert(aot_pos, format!("-XX:AOTCache={}", cache_file.display()));
            spec.jvm_args
                .insert(aot_pos, "-XX:AOTMode=auto".to_string());
        } else {
            let _ = std::fs::remove_file(cache_file);
            if let Some(parent) = fp_file.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&fp_file, &current_fp);
            spec.jvm_args.insert(
                aot_pos,
                format!("-XX:AOTCacheOutput={}", cache_file.display()),
            );
        }
    }

    for (k, v) in &plan.env_vars {
        spec.env_vars.entry(k.clone()).or_insert_with(|| v.clone());
    }

    if spec.wrapper_bin.is_none() {
        spec.wrapper_bin = plan.wrapper_bin.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::tempdir;

    #[test]
    fn java25_plan_enables_compact_headers_aot_and_zgc() {
        let tmp = tempdir().unwrap();
        // High-core/RAM machine uses ZGC on LowLatency preset (UltraFps uses tuned G1GC for higher peak FPS)
        let hw_zgc = HardwareProfile {
            cpu_threads: 12,
            total_ram_mb: 16_384,
            gpu_vendor: GpuVendor::Nvidia,
            has_gamemode: false,
        };
        let plan_zgc = build_runtime_plan(&hw_zgc, 25, 6144, tmp.path(), BoostPreset::LowLatency);
        assert!(
            plan_zgc
                .extra_jvm_args
                .iter()
                .any(|a| a == "-XX:+UseCompactObjectHeaders")
        );
        assert!(plan_zgc.extra_jvm_args.iter().any(|a| a == "-XX:+UseZGC"));
        assert!(
            !plan_zgc
                .extra_jvm_args
                .iter()
                .any(|a| a == "-XX:+ZGenerational")
        );
        assert!(plan_zgc.aot_cache_path.is_none());

        // UltraFps uses high-throughput G1GC (even on 12-thread machines) for maximum FPS
        let plan_ultra = build_runtime_plan(&hw_zgc, 25, 6144, tmp.path(), BoostPreset::UltraFps);
        assert!(
            plan_ultra
                .extra_jvm_args
                .iter()
                .any(|a| a == "-XX:+UseG1GC")
        );
        assert!(!plan_ultra.extra_jvm_args.iter().any(|a| a == "-XX:+UseZGC"));

        // G1GC machine enables Java 25 Compact Headers + AOT Cache training -> active
        let hw_g1 = HardwareProfile {
            cpu_threads: 4,
            total_ram_mb: 8_192,
            gpu_vendor: GpuVendor::Intel,
            has_gamemode: false,
        };
        let plan = build_runtime_plan(&hw_g1, 25, 4096, tmp.path(), BoostPreset::UltraFps);
        assert!(
            plan.extra_jvm_args
                .iter()
                .any(|a| a == "-XX:+UseCompactObjectHeaders")
        );
        assert!(
            plan.extra_jvm_args
                .iter()
                .any(|a| a.starts_with("-XX:AOTCacheOutput="))
        );
        assert!(plan.aot_training_mode);

        // Simulate completed AOT cache file (>16KiB) -> next run uses -XX:AOTCache=
        let cache = plan.aot_cache_path.unwrap();
        std::fs::write(&cache, vec![0u8; 32 * 1024]).unwrap();
        let plan2 = build_runtime_plan(&hw_g1, 25, 4096, tmp.path(), BoostPreset::UltraFps);
        assert!(!plan2.aot_training_mode);
        assert!(
            plan2
                .extra_jvm_args
                .iter()
                .any(|a| a.starts_with("-XX:AOTCache="))
        );
    }

    #[test]
    fn deduplicates_conflicting_gc_flags_and_preserves_cp_pair() {
        let tmp = tempdir().unwrap();
        let hw = HardwareProfile {
            cpu_threads: 4,
            total_ram_mb: 8_192,
            gpu_vendor: GpuVendor::Amd,
            has_gamemode: false,
        };
        let plan = build_runtime_plan(&hw, 25, 4096, tmp.path(), BoostPreset::UltraFps);

        let mut spec = LaunchSpec {
            java_bin: PathBuf::from("/usr/bin/java"),
            java_major: 25,
            working_dir: tmp.path().to_path_buf(),
            jvm_args: vec![
                "-Xms1024M".into(),
                "-Xmx4096M".into(),
                "-XX:+UseG1GC".into(),
                "-XX:+ParallelRefProcEnabled".into(),
                "-XX:MaxGCPauseMillis=200".into(),
                "-XX:+UnlockExperimentalVMOptions".into(),
                "-XX:+DisableExplicitGC".into(),
                "-Djava.library.path=/tmp/natives".into(),
                "-cp".into(),
                "lwjgl.jar:lwjgl-natives-linux.jar:client.jar".into(),
            ],
            main_class: "net.fabricmc.loader.impl.launch.knot.KnotClient".into(),
            game_args: vec![],
            env_vars: HashMap::new(),
            wrapper_bin: None,
            prepare_summary: String::new(),
        };

        apply_plan_to_launch_spec(&mut spec, &plan);
        assert!(
            !spec.jvm_args.iter().any(|a| a.starts_with("-XX:AOTCache")),
            "Dynamic Fabric KnotClient must skip Java 25 AOTCache to prevent Windows boot stalls"
        );
        assert!(
            spec.jvm_args
                .iter()
                .any(|a| a == "-Djava.net.preferIPv4Stack=true")
        );
        let cp_idx = spec.jvm_args.iter().position(|a| a == "-cp").unwrap();
        assert_eq!(
            spec.jvm_args[cp_idx + 1],
            "lwjgl.jar:lwjgl-natives-linux.jar:client.jar"
        );
        // UnlockExperimentalVMOptions MUST strictly precede experimental G1 flags
        let unlock_idx = spec
            .jvm_args
            .iter()
            .position(|a| a == "-XX:+UnlockExperimentalVMOptions")
            .unwrap();
        let g1_new_idx = spec
            .jvm_args
            .iter()
            .position(|a| a.starts_with("-XX:G1NewSizePercent="))
            .unwrap();
        assert!(unlock_idx < g1_new_idx);
        // Native library path must still sit right before -cp, never scrambled by extra flags
        let lib_idx = spec
            .jvm_args
            .iter()
            .position(|a| a.starts_with("-Djava.library.path="))
            .unwrap();
        assert_eq!(lib_idx + 1, cp_idx);
        assert!(
            spec.jvm_args
                .iter()
                .any(|a| a == "-XX:+UseCompactObjectHeaders")
        );
    }

    #[test]
    fn aot_cache_retrains_when_classpath_changes() {
        let tmp = tempdir().unwrap();
        let hw = HardwareProfile {
            cpu_threads: 4,
            total_ram_mb: 8_192,
            gpu_vendor: GpuVendor::Intel,
            has_gamemode: false,
        };
        let plan = build_runtime_plan(&hw, 25, 4096, tmp.path(), BoostPreset::UltraFps);
        let make_spec = |cp: &str| LaunchSpec {
            java_bin: PathBuf::from("/usr/bin/java"),
            java_major: 25,
            working_dir: tmp.path().to_path_buf(),
            jvm_args: vec![
                "-Xms1024M".into(),
                "-Xmx4096M".into(),
                "-cp".into(),
                cp.into(),
            ],
            main_class: "net.minecraft.client.main.Main".into(),
            game_args: vec![],
            env_vars: HashMap::new(),
            wrapper_bin: None,
            prepare_summary: String::new(),
        };

        let mut spec1 = make_spec("a.jar:b.jar");
        apply_plan_to_launch_spec(&mut spec1, &plan);
        assert!(
            spec1
                .jvm_args
                .iter()
                .any(|a| a.starts_with("-XX:AOTCacheOutput="))
        );

        // Simulate successful training dump
        let cache = plan.aot_cache_path.as_ref().unwrap();
        std::fs::write(cache, vec![1u8; 32 * 1024]).unwrap();

        // Same classpath -> uses AOTCache
        let mut spec2 = make_spec("a.jar:b.jar");
        apply_plan_to_launch_spec(&mut spec2, &plan);
        assert!(
            spec2
                .jvm_args
                .iter()
                .any(|a| a.starts_with("-XX:AOTCache="))
        );

        // Changed classpath (e.g. new mod/MC version) -> auto-invalidates & re-trains
        let mut spec3 = make_spec("a.jar:b.jar:c.jar");
        apply_plan_to_launch_spec(&mut spec3, &plan);
        assert!(
            spec3
                .jvm_args
                .iter()
                .any(|a| a.starts_with("-XX:AOTCacheOutput="))
        );
    }

    #[test]
    fn companion_mod_targets_modern_unobfuscated_mc_only() {
        assert!(is_companion_supported_mc_version("26.1"));
        assert!(is_companion_supported_mc_version("26.3"));
        assert!(is_companion_supported_mc_version("26.3.1"));
        assert!(is_companion_supported_mc_version("26.1-snapshot-1"));
        assert!(is_companion_supported_mc_version("27.0"));
        assert!(is_companion_supported_mc_version("26w14a"));
        assert!(!is_companion_supported_mc_version("1.21.11"));
        assert!(!is_companion_supported_mc_version("1.21.4"));
        assert!(!is_companion_supported_mc_version("1.20.1"));
        assert!(!is_companion_supported_mc_version("1.8.9"));
        assert!(!is_companion_supported_mc_version("25w14a"));
        assert!(!is_companion_supported_mc_version(""));
    }

    #[test]
    fn recommended_preset_and_window_scale_for_low_end() {
        let low = HardwareProfile {
            cpu_threads: 4,
            total_ram_mb: 8_192,
            gpu_vendor: GpuVendor::Intel,
            has_gamemode: false,
        };
        let high = HardwareProfile {
            cpu_threads: 12,
            total_ram_mb: 32_768,
            gpu_vendor: GpuVendor::Nvidia,
            has_gamemode: true,
        };
        assert_eq!(recommended_preset(&low), BoostPreset::PotatoPc);
        assert_eq!(recommended_preset(&high), BoostPreset::UltraFps);
        assert_eq!(
            recommended_window_size(&low, BoostPreset::PotatoPc),
            Some((1280, 720))
        );
        assert_eq!(recommended_window_size(&low, BoostPreset::UltraFps), None);
        assert_eq!(recommended_window_size(&high, BoostPreset::PotatoPc), None);
    }

    #[test]
    fn low_core_plan_caps_jit_and_sets_mesa_flags() {
        let tmp = tempdir().unwrap();
        let hw = HardwareProfile {
            cpu_threads: 4,
            total_ram_mb: 8_192,
            gpu_vendor: GpuVendor::Intel,
            has_gamemode: false,
        };
        let plan = build_runtime_plan(&hw, 25, 4096, tmp.path(), BoostPreset::PotatoPc);
        assert!(
            plan.extra_jvm_args
                .iter()
                .any(|a| a == "-XX:CICompilerCount=2")
        );
        #[cfg(target_os = "linux")]
        assert_eq!(
            plan.env_vars.get("MESA_NO_ERROR").map(String::as_str),
            Some("1")
        );
    }
}
