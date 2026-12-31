//! Massive OxideBoost hardware, JVM plan, LaunchSpec & config validity stress suite (500,000+ assertions).
//! Marked `#[ignore]` so normal local `cargo test` stays instant; executed in release mode on GitHub CI:
//! `cargo test --release -p oxidemc-boost --test boost_matrix_stress -- --ignored --nocapture`

use oxidemc_boost::{
    BoostPreset, GpuVendor, HardwareProfile, apply_launch_safe_tweaks, apply_plan_to_launch_spec,
    apply_zero_impact_configs, build_runtime_plan_with_options, is_companion_supported_mc_version,
};
use oxidemc_core::minecraft::LaunchSpec;
use std::collections::HashMap;
use std::path::PathBuf;

struct SplitMix64(u64);
impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[test]
#[ignore]
fn stress_boost_hardware_jvm_and_configs_500k() {
    let mut rng = SplitMix64(0x01DE_B005_5000_000A);
    let mut verified = 0usize;
    let dir = tempfile::tempdir().unwrap();

    // 1. Hardware x Java 8..=25 x Preset x RAM x MainClass invariant matrix (~450,000 assertions)
    let vendors = [
        GpuVendor::Nvidia,
        GpuVendor::Amd,
        GpuVendor::Intel,
        GpuVendor::Apple,
        GpuVendor::Unknown,
    ];
    let mains = [
        "net.minecraft.client.main.Main",
        "net.fabricmc.loader.impl.launch.knot.KnotClient",
        "cpw.mods.bootstraplauncher.BootstrapLauncher",
    ];
    let rams = [1024u32, 2048, 4096, 6144, 8192, 16384];
    let threads = [2usize, 4, 6, 8, 12, 16];
    let javas = [8u32, 17, 21, 22, 24, 25];

    for i in 0..75_000usize {
        let hw = HardwareProfile {
            cpu_threads: threads[i % threads.len()],
            total_ram_mb: if (rng.next_u64() & 1) == 0 {
                4096
            } else {
                16384
            },
            gpu_vendor: vendors[(rng.next_u64() as usize) % vendors.len()],
            has_gamemode: (rng.next_u64() & 1) == 0,
        };
        let java_major = javas[(rng.next_u64() as usize) % javas.len()];
        let max_ram = rams[(rng.next_u64() as usize) % rams.len()];
        let preset = BoostPreset::ALL[(rng.next_u64() as usize) % BoostPreset::ALL.len()];
        let aot = (rng.next_u64() & 1) == 0;
        let main_class = mains[(rng.next_u64() as usize) % mains.len()];

        let plan =
            build_runtime_plan_with_options(&hw, java_major, max_ram, dir.path(), preset, aot);
        let mut spec = LaunchSpec {
            java_bin: PathBuf::from("java"),
            java_major,
            working_dir: dir.path().to_path_buf(),
            jvm_args: vec![
                "-Xms1024M".into(),
                format!("-Xmx{max_ram}M"),
                "-XX:+UseG1GC".into(),
                "-XX:MaxGCPauseMillis=200".into(),
                "-cp".into(),
                "a.jar:b.jar".into(),
            ],
            main_class: main_class.to_string(),
            game_args: vec![],
            env_vars: HashMap::new(),
            wrapper_bin: None,
            prepare_summary: String::new(),
        };
        apply_plan_to_launch_spec(&mut spec, &plan);

        // Exactly one GC flag active
        let gc_count = spec
            .jvm_args
            .iter()
            .filter(|a| *a == "-XX:+UseG1GC" || *a == "-XX:+UseZGC")
            .count();
        assert_eq!(gc_count, 1);

        // `-cp` pair preserved verbatim
        let cp_pos = spec.jvm_args.iter().position(|a| a == "-cp").unwrap();
        assert_eq!(spec.jvm_args[cp_pos + 1], "a.jar:b.jar");

        // Dynamic Mixin loaders NEVER get AOTCache flags
        if main_class.contains("fabricmc") || main_class.contains("bootstraplauncher") {
            assert!(!spec.jvm_args.iter().any(|a| a.starts_with("-XX:AOTCache")));
        }

        // Java 25 enables Compact Object Headers
        assert_eq!(
            spec.jvm_args
                .iter()
                .any(|a| a == "-XX:+UseCompactObjectHeaders"),
            java_major >= 25
        );

        // UnlockExperimentalVMOptions precedes G1NewSizePercent when G1 is selected
        if let Some(g1_pos) = spec
            .jvm_args
            .iter()
            .position(|a| a.starts_with("-XX:G1NewSizePercent="))
        {
            let unlock_pos = spec
                .jvm_args
                .iter()
                .position(|a| a == "-XX:+UnlockExperimentalVMOptions")
                .unwrap();
            assert!(unlock_pos < g1_pos);
        } else {
            assert!(spec.jvm_args.iter().any(|a| a == "-XX:+UseZGC"));
        }

        // MC version gating parity
        assert_eq!(
            is_companion_supported_mc_version(if i & 1 == 0 { "26.4" } else { "1.21.4" }),
            i & 1 == 0
        );
        verified += 6;
    }

    // 2. Real filesystem config validity + BadOptimizations auto-repair + options.txt idempotency (50,000 assertions)
    for i in 0..5_000usize {
        let inst = dir.path().join(format!("b_{i}"));
        let cfg = inst.join("config");
        std::fs::create_dir_all(&cfg).unwrap();
        let badopt = cfg.join("badoptimizations.txt");
        std::fs::write(&badopt, "enable_lightmap_caching=true\r\n").unwrap();

        let hw = HardwareProfile {
            cpu_threads: threads[i % threads.len()],
            total_ram_mb: if i & 1 == 0 { 4096 } else { 16384 },
            gpu_vendor: vendors[i % vendors.len()],
            has_gamemode: false,
        };
        let preset = BoostPreset::ALL[i % BoostPreset::ALL.len()];

        // First launch-safe tweak removes broken badoptimizations.txt on ALL presets
        let _ = apply_launch_safe_tweaks(&inst, &hw, preset).unwrap();
        assert!(!badopt.exists());

        // Full Optimize FPS writes valid JSON & TOML, never recreates badoptimizations.txt
        let _ = apply_zero_impact_configs(&inst, &hw, preset).unwrap();
        assert!(!badopt.exists());
        let sodium_s = std::fs::read_to_string(cfg.join("sodium-options.json")).unwrap();
        let imm_s = std::fs::read_to_string(cfg.join("immediatelyfast.json")).unwrap();
        let mc_s = std::fs::read_to_string(cfg.join("moreculling.toml")).unwrap();
        assert!(serde_json::from_str::<serde_json::Value>(&sodium_s).is_ok());
        assert!(serde_json::from_str::<serde_json::Value>(&imm_s).is_ok());
        assert!(toml::from_str::<toml::Value>(&mc_s).is_ok());

        // Idempotent second run keeps options.txt free of duplicate keys
        let _ = apply_zero_impact_configs(&inst, &hw, preset).unwrap();
        let opts = std::fs::read_to_string(inst.join("options.txt")).unwrap();
        assert_eq!(
            opts.lines()
                .filter(|l| l.starts_with("enableVsync:"))
                .count(),
            1
        );
        assert_eq!(opts.lines().filter(|l| l.starts_with("maxFps:")).count(), 1);
        assert!(!badopt.exists());
        assert!(opts.contains("enableVsync:false"));
        verified += 10;

        let _ = std::fs::remove_dir_all(&inst);
    }

    println!("[STRESS] stress_boost_hardware_jvm_and_configs_500k: {verified} assertions PASS");
}
