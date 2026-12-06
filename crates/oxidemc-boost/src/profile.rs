use crate::hardware::{GpuVendor, HardwareProfile};
use oxidemc_core::minecraft::LaunchSpec;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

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
}

impl std::fmt::Display for BoostPreset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self {
            BoostPreset::UltraFps => "Ultra FPS (Cân bằng tối đa)",
            BoostPreset::PotatoPc => "Potato PC (Máy yếu / iGPU / RAM thấp)",
            BoostPreset::Balanced => "Balanced (Ổn định)",
            BoostPreset::LowLatency => "Low Latency (Giảm giật frame tối đa)",
        };
        f.write_str(label)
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

#[derive(Debug, Clone)]
pub struct OxideRuntimePlan {
    pub extra_jvm_args: Vec<String>,
    pub env_vars: HashMap<String, String>,
    pub wrapper_bin: Option<String>,
    pub aot_cache_path: Option<PathBuf>,
    pub aot_training_mode: bool,
    pub summary_notes: Vec<String>,
}

/// Build a hardware-aware, zero-gameplay-impact runtime optimization plan for a launch.
pub fn build_runtime_plan(
    hw: &HardwareProfile,
    java_major: u32,
    max_ram_mb: u32,
    instance_dir: &Path,
    preset: BoostPreset,
) -> OxideRuntimePlan {
    let mut jvm = Vec::new();
    let mut env = HashMap::new();
    let mut notes = Vec::new();

    let gc_threads = (hw.cpu_threads / 2).clamp(2, 8);
    let use_zgc = preset != BoostPreset::PotatoPc
        && java_major >= 21
        && max_ram_mb >= 4096
        && hw.cpu_threads >= 6;

    // 0. Java 22+/25 Project Panama FFM native bridge hook (`oxidemc-native`)
    if java_major >= 22 {
        jvm.push("--enable-native-access=ALL-UNNAMED".to_string());
        if let Some(native_lib) = locate_native_bridge_lib() {
            jvm.push(format!("-Doxidemc.native.lib={}", native_lib.display()));
            notes.push(format!(
                "Rust Native FFM Bridge attached ({})",
                native_lib.display()
            ));
        }
    }

    // 1. Java 25+ next-gen JVM features (Project Lilliput JEP 519 + Project Leyden JEP 483/515)
    let mut aot_cache_path = None;
    let mut aot_training_mode = false;
    if java_major >= 25 {
        jvm.push("-XX:+UseCompactObjectHeaders".to_string());
        notes.push(
            "Java 25 Compact Object Headers (JEP 519): -15–20% heap & higher L1/L2 cache hit rate"
                .to_string(),
        );

        let cache_dir = instance_dir.join("oxide-cache");
        let _ = std::fs::create_dir_all(&cache_dir);
        let cache_file = cache_dir.join("mc-java25.aot");
        if cache_file.exists()
            && cache_file
                .metadata()
                .map(|m| m.len() > 1024)
                .unwrap_or(false)
        {
            jvm.push(format!("-XX:AOTCache={}", cache_file.display()));
            notes.push("Java 25 AOT Cache active (fast startup & instant JIT warmup)".to_string());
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
        let pause_ms = match preset {
            BoostPreset::LowLatency | BoostPreset::PotatoPc => 25,
            BoostPreset::UltraFps => 35,
            BoostPreset::Balanced => 50,
        };
        jvm.push(format!("-XX:MaxGCPauseMillis={pause_ms}"));
        jvm.push("-XX:+UnlockExperimentalVMOptions".to_string());
        jvm.push("-XX:+DisableExplicitGC".to_string());
        jvm.push("-XX:G1NewSizePercent=30".to_string());
        jvm.push("-XX:G1MaxNewSizePercent=45".to_string());
        jvm.push("-XX:G1HeapRegionSize=16M".to_string());
        jvm.push("-XX:G1ReservePercent=15".to_string());
        notes.push(format!(
            "Low-pause tuned G1GC enabled (target <= {pause_ms}ms pause)"
        ));
    }

    // 3. Universal safe throughput flags
    jvm.push("-XX:+PerfDisableSharedMem".to_string());
    if java_major >= 17 {
        jvm.push("-XX:+UseStringDeduplication".to_string());
    }
    if hw.total_ram_mb >= 12_000 && max_ram_mb <= (hw.total_ram_mb as u32 / 2) {
        jvm.push("-XX:+AlwaysPreTouch".to_string());
        notes
            .push("Heap memory pre-touch enabled (eliminates mid-game OS page faults)".to_string());
    }

    // 4. GPU & OS low-latency driver environment variables (Linux)
    #[cfg(target_os = "linux")]
    {
        match hw.gpu_vendor {
            GpuVendor::Nvidia => {
                env.insert("__GL_THREADED_OPTIMIZATIONS".into(), "1".into());
                env.insert("__GL_SHADER_DISK_CACHE".into(), "1".into());
                env.insert("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP".into(), "1".into());
                notes.push("NVIDIA threaded OpenGL & persistent shader cache enabled".to_string());
            }
            GpuVendor::Amd | GpuVendor::Intel => {
                env.insert("MESA_GLTHREAD".into(), "true".into());
                if matches!(
                    preset,
                    BoostPreset::UltraFps | BoostPreset::LowLatency | BoostPreset::PotatoPc
                ) {
                    env.insert("vblank_mode".into(), "0".into());
                }
                notes.push(format!(
                    "{} Mesa multithreaded OpenGL (MESA_GLTHREAD=true) enabled",
                    hw.gpu_vendor
                ));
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
        summary_notes: notes,
    }
}

/// Apply an `OxideRuntimePlan` onto a `LaunchSpec`, deduplicating conflicting GC flags cleanly.
pub fn apply_plan_to_launch_spec(spec: &mut LaunchSpec, plan: &OxideRuntimePlan) {
    let gc_conflict_prefixes = [
        "-XX:+UseG1GC",
        "-XX:+UseZGC",
        "-XX:+ZGenerational",
        "-XX:+UseShenandoahGC",
        "-XX:+UseParallelGC",
        "-XX:+UseSerialGC",
        "-XX:MaxGCPauseMillis=",
        "-XX:+UseCompactObjectHeaders",
        "-XX:AOTCache=",
        "-XX:AOTCacheOutput=",
    ];

    spec.jvm_args.retain(|arg| {
        !gc_conflict_prefixes
            .iter()
            .any(|prefix| arg.starts_with(prefix))
    });

    // Insert tuned OxideBoost flags right after -Xms/-Xmx so they precede -cp cleanly
    let insert_idx = spec
        .jvm_args
        .iter()
        .take_while(|a| a.starts_with("-Xm"))
        .count();

    for (offset, flag) in plan.extra_jvm_args.iter().enumerate() {
        if !spec.jvm_args.contains(flag) {
            spec.jvm_args.insert(insert_idx + offset, flag.clone());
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
        let hw = HardwareProfile {
            cpu_threads: 12,
            total_ram_mb: 16_384,
            gpu_vendor: GpuVendor::Nvidia,
            has_gamemode: false,
        };
        let plan = build_runtime_plan(&hw, 25, 6144, tmp.path(), BoostPreset::UltraFps);

        assert!(
            plan.extra_jvm_args
                .iter()
                .any(|a| a == "-XX:+UseCompactObjectHeaders")
        );
        assert!(plan.extra_jvm_args.iter().any(|a| a == "-XX:+UseZGC"));
        assert!(
            !plan
                .extra_jvm_args
                .iter()
                .any(|a| a == "-XX:+ZGenerational")
        );
        assert!(
            plan.extra_jvm_args
                .iter()
                .any(|a| a.starts_with("-XX:AOTCacheOutput="))
        );
        assert!(plan.aot_training_mode);

        // Simulate completed AOT cache file -> next run uses -XX:AOTCache=
        let cache = plan.aot_cache_path.unwrap();
        std::fs::write(&cache, vec![0u8; 4096]).unwrap();
        let plan2 = build_runtime_plan(&hw, 25, 6144, tmp.path(), BoostPreset::UltraFps);
        assert!(!plan2.aot_training_mode);
        assert!(
            plan2
                .extra_jvm_args
                .iter()
                .any(|a| a.starts_with("-XX:AOTCache="))
        );
    }

    #[test]
    fn deduplicates_conflicting_gc_flags_when_applying_plan() {
        let tmp = tempdir().unwrap();
        let hw = HardwareProfile {
            cpu_threads: 8,
            total_ram_mb: 16_384,
            gpu_vendor: GpuVendor::Amd,
            has_gamemode: false,
        };
        let plan = build_runtime_plan(&hw, 25, 6144, tmp.path(), BoostPreset::UltraFps);

        let mut spec = LaunchSpec {
            java_bin: PathBuf::from("/usr/bin/java"),
            java_major: 25,
            working_dir: tmp.path().to_path_buf(),
            jvm_args: vec![
                "-Xms1024M".into(),
                "-Xmx6144M".into(),
                "-XX:+UseG1GC".into(),
                "-XX:MaxGCPauseMillis=200".into(),
                "-cp".into(),
                "client.jar".into(),
            ],
            main_class: "net.fabricmc.loader.impl.launch.knot.KnotClient".into(),
            game_args: vec![],
            env_vars: HashMap::new(),
            wrapper_bin: None,
        };

        apply_plan_to_launch_spec(&mut spec, &plan);
        assert!(!spec.jvm_args.iter().any(|a| a == "-XX:+UseG1GC"));
        assert!(spec.jvm_args.iter().any(|a| a == "-XX:+UseZGC"));
        assert!(
            spec.jvm_args
                .iter()
                .any(|a| a == "-XX:+UseCompactObjectHeaders")
        );
    }
}
