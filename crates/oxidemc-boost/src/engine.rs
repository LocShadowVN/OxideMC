use crate::hardware::HardwareProfile;
use crate::profile::{BoostPreset, is_companion_supported_mc_version};
use oxidemc_core::CoreResult;
use oxidemc_core::download::DownloadProgress;
use oxidemc_core::instance::{ContentKind, Instance};
use oxidemc_core::modrinth::install_project_with_deps;
use oxidemc_core::paths::LauncherPaths;
use reqwest::Client;
use std::path::Path;
use tokio::sync::mpsc;

/// Curated zero-gameplay-impact Ultra-FPS stack for Oxide Fast Loader.
/// Complementary to OxideEngine's native Rust Mixins (which directly handle LazyDFU, 3D DDA
/// Entity/BlockEntity/Particle occlusion, BitStorage, DataLayer lighting, Heightmaps, Noise & Voronoi).
pub const OXIDE_ULTRA_FPS_MODS: &[(&str, &str)] = &[
    (
        "fabric-api",
        "Core hooks & libraries required by modern Fabric mods",
    ),
    ("sodium", "Modern OpenGL chunk rendering engine"),
    ("lithium", "Zero-parity-loss physics, tick & AI optimizer"),
    (
        "immediatelyfast",
        "Batched HUD, entity, block-entity & font renderer",
    ),
    ("ferrite-core", "Cuts blockstate memory footprint by ~45%"),
    (
        "moreculling",
        "Culls hidden leaves, item frames & block-entity faces",
    ),
    (
        "badoptimizations",
        "Skips redundant client lightmap, sky & telemetry overhead",
    ),
    (
        "dynamic-fps",
        "Reduces GPU/CPU load while tabbed out or idle",
    ),
    (
        "krypton",
        "Native Netty packet & compression stack optimization",
    ),
];

/// Java mods only installed on legacy MC versions (<26.x) where OxideEngine's Rust Mixins are inactive.
const LEGACY_ONLY_FPS_MODS: &[(&str, &str)] = &[(
    "entityculling",
    "Async path-tracing occlusion culling (legacy MC fallback)",
)];

#[derive(Debug, Clone)]
pub struct OxideStackReport {
    pub installed: Vec<String>,
    pub skipped_incompatible: Vec<String>,
    pub replaced_by_rust: Vec<String>,
    pub configs_written: Vec<String>,
}

/// Disable legacy Java mods (`entityculling`, `lazydfu`) on MC 26.x+ instances so OxideEngine's
/// native Rust 3D DDA Occlusion and LazyDFU Mixins take over instead of yielding to Java mods.
pub fn disable_superseded_java_mods(instance_dir: &Path, mc_version: &str) -> Vec<String> {
    if !is_companion_supported_mc_version(mc_version) {
        return Vec::new();
    }
    let mods_dir = instance_dir.join("mods");
    let Ok(entries) = std::fs::read_dir(&mods_dir) else {
        return Vec::new();
    };
    let mut disabled = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".jar") {
            continue;
        }
        let superseded = lower.starts_with("entityculling")
            || lower.contains("entity-culling")
            || lower.contains("entity_culling")
            || lower.starts_with("lazydfu");
        if !superseded {
            continue;
        }
        let target = mods_dir.join(format!("{name}.disabled"));
        if oxidemc_core::security::rename_with_retry(&path, &target).is_ok() {
            disabled.push(name.to_string());
        }
    }
    disabled.sort();
    disabled
}

/// Install all compatible mods from `OXIDE_ULTRA_FPS_MODS` and apply hardware-tuned zero-impact configs.
pub async fn install_oxide_fps_stack(
    http: &Client,
    paths: &LauncherPaths,
    instance: &mut Instance,
    hw: &HardwareProfile,
    preset: BoostPreset,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<OxideStackReport> {
    let mut installed = Vec::new();
    let mut skipped_incompatible = Vec::new();

    let rust_supported = is_companion_supported_mc_version(&instance.mc_version);
    let mut stack: Vec<(&str, &str)> = OXIDE_ULTRA_FPS_MODS.to_vec();
    if !rust_supported {
        stack.extend_from_slice(LEGACY_ONLY_FPS_MODS);
    }

    for (slug, _desc) in stack {
        match install_project_with_deps(
            http,
            paths,
            instance,
            slug,
            None,
            ContentKind::Mod,
            progress_tx.clone(),
        )
        .await
        {
            Ok(rep) => {
                installed.extend(rep.installed);
            }
            Err(err) => {
                tracing::info!(
                    "OxideBoost skipped '{}' for MC {}: {err}",
                    slug,
                    instance.mc_version
                );
                skipped_incompatible.push(format!(
                    "{slug} (not yet available for MC {})",
                    instance.mc_version
                ));
            }
        }
    }

    let game_dir = instance.game_dir(paths);
    let replaced_by_rust = disable_superseded_java_mods(&game_dir, &instance.mc_version);
    let configs_written = apply_zero_impact_configs(&game_dir, hw, preset)?;

    Ok(OxideStackReport {
        installed,
        skipped_incompatible,
        replaced_by_rust,
        configs_written,
    })
}

fn build_sodium_config_json(hw: &HardwareProfile, preset: BoostPreset) -> serde_json::Value {
    let low_end = preset == BoostPreset::PotatoPc || hw.is_low_end_hardware();
    let chunk_threads = if preset == BoostPreset::PotatoPc || hw.cpu_threads <= 4 {
        1
    } else {
        hw.recommended_chunk_threads()
    };
    let render_ahead = if low_end { 2 } else { 3 };
    let cloud_quality = if low_end { "OFF" } else { "DEFAULT" };
    let leaves_quality = if low_end { "FAST" } else { "DEFAULT" };
    let weather_quality = if low_end { "FAST" } else { "DEFAULT" };
    serde_json::json!({
        "quality": {
            "cloud_quality": cloud_quality,
            "weather_quality": weather_quality,
            "leaves_quality": leaves_quality,
            "enable_vignette": !low_end
        },
        "performance": {
            "chunk_builder_threads": chunk_threads,
            "always_defer_chunk_updates_v2": true,
            "animate_only_visible_textures": true,
            "use_entity_culling": true,
            "use_fog_occlusion": true,
            "use_block_face_culling": true,
            "use_no_error_g_l_context": true
        },
        "advanced": {
            "enable_memory_tracing": false,
            "use_advanced_staging_buffers": true,
            "cpu_render_ahead_limit": render_ahead
        },
        "notifications": {
            "has_cleared_donation_button": true,
            "has_seen_donation_prompt": true
        }
    })
}

fn upsert_options_txt(instance_dir: &Path, pairs: &[(&str, &str)]) -> CoreResult<()> {
    let options_path = instance_dir.join("options.txt");
    let existing = if options_path.exists() {
        std::fs::read_to_string(&options_path).unwrap_or_default()
    } else {
        String::new()
    };
    let mut lines: Vec<String> = existing.lines().map(|l| l.to_string()).collect();
    for (k, v) in pairs {
        let prefix = format!("{k}:");
        let replacement = format!("{k}:{v}");
        if let Some(slot) = lines.iter_mut().find(|l| l.starts_with(&prefix)) {
            *slot = replacement;
        } else {
            lines.push(replacement);
        }
    }
    std::fs::write(&options_path, format!("{}\n", lines.join("\n")))?;
    Ok(())
}

/// Non-destructive launch-time tweaks for low-end / Potato PC systems.
/// Also repairs legacy malformed mod configs (e.g. `=`-syntax `badoptimizations.txt`) on all hardware.
/// Never overwrites an existing Sodium config or custom render/simulation distances.
pub fn apply_launch_safe_tweaks(
    instance_dir: &Path,
    hw: &HardwareProfile,
    preset: BoostPreset,
) -> CoreResult<Vec<String>> {
    let mut written = oxidemc_core::preflight::repair_malformed_mod_configs(instance_dir);
    if preset != BoostPreset::PotatoPc && !hw.is_low_end_hardware() {
        return Ok(written);
    }
    let config_dir = instance_dir.join("config");
    let sodium_cfg = config_dir.join("sodium-options.json");
    if !sodium_cfg.exists() {
        std::fs::create_dir_all(&config_dir)?;
        let json = build_sodium_config_json(hw, preset);
        std::fs::write(&sodium_cfg, serde_json::to_string_pretty(&json)?)?;
        written.push("config/sodium-options.json".to_string());
    }
    std::fs::create_dir_all(instance_dir)?;
    let pairs: &[(&str, &str)] = if preset == BoostPreset::PotatoPc {
        &[
            ("menuBackgroundBlurriness", "0"),
            ("prioritizeChunkUpdates", "0"),
            ("renderClouds", "\"false\""),
            ("cloudStatus", "\"off\""),
        ]
    } else {
        &[
            ("menuBackgroundBlurriness", "0"),
            ("prioritizeChunkUpdates", "0"),
        ]
    };
    upsert_options_txt(instance_dir, pairs)?;
    written.push("options.txt".to_string());
    Ok(written)
}

/// Write hardware-calibrated performance configs without changing vanilla gameplay mechanics.
pub fn apply_zero_impact_configs(
    instance_dir: &Path,
    hw: &HardwareProfile,
    preset: BoostPreset,
) -> CoreResult<Vec<String>> {
    let config_dir = instance_dir.join("config");
    std::fs::create_dir_all(&config_dir)?;
    let mut written = Vec::new();

    let low_end = preset == BoostPreset::PotatoPc || hw.is_low_end_hardware();

    // 1. Hardware-tuned Sodium options (always refreshes when clicking Optimize FPS so stale defaults are upgraded)
    let sodium_cfg = config_dir.join("sodium-options.json");
    let json = build_sodium_config_json(hw, preset);
    std::fs::write(&sodium_cfg, serde_json::to_string_pretty(&json)?)?;
    written.push("config/sodium-options.json".to_string());

    // 2. ImmediatelyFast batching configuration
    let if_cfg = config_dir.join("immediatelyfast.json");
    if !if_cfg.exists() || low_end {
        let json = serde_json::json!({
            "font_atlas_resizing": true,
            "map_atlas_generation": true,
            "hud_batching": true,
            "fast_text_lookup": true,
            "fast_buffer_upload": true,
            "experimental_sign_text_buffering": false
        });
        std::fs::write(&if_cfg, serde_json::to_string_pretty(&json)?)?;
        written.push("config/immediatelyfast.json".to_string());
    }

    // 3. MoreCulling zero-impact defaults (BadOptimizations generates its own version-matched
    // `key: value` config; never overwrite it with synthetic syntax!)
    let repaired = oxidemc_core::preflight::repair_malformed_mod_configs(instance_dir);
    written.extend(repaired);
    let mc_cfg = config_dir.join("moreculling.toml");
    if !mc_cfg.exists() || low_end {
        let leaves_mode = if low_end { "FAST" } else { "DEFAULT" };
        let toml_body = format!(
            "enableSodiumMenu = true\nuseBlockStateCulling = true\nuseCustomItemFrameRenderer = true\nitemFrameMapCulling = true\nuseItemFrameLOD = true\nuseItemFrame3FaceCulling = true\nleavesCullingMode = \"{leaves_mode}\"\n"
        );
        std::fs::write(&mc_cfg, toml_body)?;
        written.push("config/moreculling.toml".to_string());
    }

    // 4. Hardware-calibrated options.txt updates (updates existing keys in-place so Optimize FPS works on existing instances!)
    let pairs: &[(&str, &str)] = if preset == BoostPreset::PotatoPc {
        &[
            ("enableVsync", "false"),
            ("maxFps", "260"),
            ("renderDistance", "6"),
            ("simulationDistance", "5"),
            // Legacy (<=1.21.10) + Modern MC 26.x graphics/leaves/clouds keys
            ("graphicsMode", "0"),
            ("graphicsPreset", "\"fast\""),
            ("cutoutLeaves", "false"),
            ("improvedTransparency", "false"),
            ("chunkSectionFadeInTime", "0.0"),
            ("menuBackgroundBlurriness", "0"),
            ("prioritizeChunkUpdates", "0"),
            ("maxAnisotropyBit", "0"),
            ("cloudRange", "2"),
            ("weatherRadius", "3"),
            ("inactivityFpsLimit", "\"afk\""),
            ("renderClouds", "\"false\""),
            ("cloudStatus", "\"off\""),
            ("ao", "false"),
            ("biomeBlendRadius", "0"),
            ("mipmapLevels", "0"),
            ("entityShadows", "false"),
            ("particles", "2"),
            ("entityDistanceScaling", "0.5"),
        ]
    } else if hw.is_low_end_hardware() {
        &[
            ("enableVsync", "false"),
            ("maxFps", "260"),
            ("renderDistance", "7"),
            ("simulationDistance", "5"),
            ("graphicsMode", "0"),
            ("graphicsPreset", "\"fast\""),
            ("cutoutLeaves", "false"),
            ("improvedTransparency", "false"),
            ("chunkSectionFadeInTime", "0.0"),
            ("menuBackgroundBlurriness", "0"),
            ("prioritizeChunkUpdates", "0"),
            ("maxAnisotropyBit", "0"),
            ("cloudRange", "2"),
            ("weatherRadius", "5"),
            ("inactivityFpsLimit", "\"afk\""),
            ("renderClouds", "\"false\""),
            ("cloudStatus", "\"off\""),
            ("ao", "false"),
            ("biomeBlendRadius", "0"),
            ("mipmapLevels", "0"),
            ("entityShadows", "false"),
            ("particles", "1"),
            ("entityDistanceScaling", "0.75"),
        ]
    } else {
        &[("enableVsync", "false"), ("maxFps", "260")]
    };
    upsert_options_txt(instance_dir, pairs)?;
    written.push("options.txt".to_string());

    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::GpuVendor;
    use tempfile::tempdir;

    #[test]
    fn writes_hardware_tuned_zero_impact_configs() {
        let tmp = tempdir().unwrap();
        let hw = HardwareProfile {
            cpu_threads: 16,
            total_ram_mb: 32_768,
            gpu_vendor: GpuVendor::Nvidia,
            has_gamemode: true,
        };
        let files = apply_zero_impact_configs(tmp.path(), &hw, BoostPreset::UltraFps).unwrap();
        assert_eq!(files.len(), 4);
        assert!(tmp.path().join("config/moreculling.toml").is_file());
        assert!(!tmp.path().join("config/badoptimizations.txt").exists());

        let sodium_raw =
            std::fs::read_to_string(tmp.path().join("config/sodium-options.json")).unwrap();
        let sodium: serde_json::Value = serde_json::from_str(&sodium_raw).unwrap();
        assert_eq!(sodium["performance"]["chunk_builder_threads"], 8);
        assert_eq!(sodium["performance"]["use_block_face_culling"], true);

        let if_raw =
            std::fs::read_to_string(tmp.path().join("config/immediatelyfast.json")).unwrap();
        let _: serde_json::Value = serde_json::from_str(&if_raw).unwrap();

        let opts = std::fs::read_to_string(tmp.path().join("options.txt")).unwrap();
        assert!(opts.contains("enableVsync:false"));
        assert!(opts.contains("maxFps:260"));
    }

    #[test]
    fn launch_safe_tweaks_repairs_broken_badoptimizations_on_all_hardware() {
        let tmp = tempdir().unwrap();
        let cfg = tmp.path().join("config");
        std::fs::create_dir_all(&cfg).unwrap();
        let badopt = cfg.join("badoptimizations.txt");
        std::fs::write(&badopt, "enable_lightmap_caching=true\r\n").unwrap();

        let hw_high = HardwareProfile {
            cpu_threads: 16,
            total_ram_mb: 32_768,
            gpu_vendor: GpuVendor::Nvidia,
            has_gamemode: false,
        };
        let touched =
            apply_launch_safe_tweaks(tmp.path(), &hw_high, BoostPreset::UltraFps).unwrap();
        assert_eq!(touched.len(), 1);
        assert!(touched[0].contains("badoptimizations.txt"));
        assert!(!badopt.exists());
    }

    #[test]
    fn potato_pc_updates_existing_options_and_caps_chunk_threads_on_dual_core() {
        let tmp = tempdir().unwrap();
        std::fs::write(
            tmp.path().join("options.txt"),
            "renderDistance:12\nsimulationDistance:12\nrenderClouds:\"true\"\nao:true\n",
        )
        .unwrap();
        let hw = HardwareProfile {
            cpu_threads: 4,
            total_ram_mb: 8_192,
            gpu_vendor: GpuVendor::Intel,
            has_gamemode: false,
        };
        apply_zero_impact_configs(tmp.path(), &hw, BoostPreset::PotatoPc).unwrap();

        let sodium_raw =
            std::fs::read_to_string(tmp.path().join("config/sodium-options.json")).unwrap();
        let sodium: serde_json::Value = serde_json::from_str(&sodium_raw).unwrap();
        assert_eq!(sodium["performance"]["chunk_builder_threads"], 1);
        assert_eq!(sodium["advanced"]["cpu_render_ahead_limit"], 2);
        assert_eq!(sodium["quality"]["cloud_quality"], "OFF");
        assert_eq!(sodium["quality"]["leaves_quality"], "FAST");

        let opts = std::fs::read_to_string(tmp.path().join("options.txt")).unwrap();
        assert!(opts.contains("renderDistance:6"));
        assert!(opts.contains("simulationDistance:5"));
        assert!(opts.contains("menuBackgroundBlurriness:0"));
        assert!(opts.contains("prioritizeChunkUpdates:0"));
        assert!(opts.contains("ao:false"));
        assert!(opts.contains("graphicsPreset:\"fast\""));
        assert!(opts.contains("cutoutLeaves:false"));
        assert!(!opts.contains("renderDistance:12"));
    }

    #[test]
    fn launch_safe_tweaks_preserves_custom_render_distance() {
        let tmp = tempdir().unwrap();
        std::fs::write(
            tmp.path().join("options.txt"),
            "renderDistance:14\nsimulationDistance:10\n",
        )
        .unwrap();
        let hw = HardwareProfile {
            cpu_threads: 4,
            total_ram_mb: 8_192,
            gpu_vendor: GpuVendor::Intel,
            has_gamemode: false,
        };
        let written = apply_launch_safe_tweaks(tmp.path(), &hw, BoostPreset::PotatoPc).unwrap();
        assert!(written.iter().any(|p| p == "config/sodium-options.json"));
        assert!(written.iter().any(|p| p == "options.txt"));

        let opts = std::fs::read_to_string(tmp.path().join("options.txt")).unwrap();
        assert!(opts.contains("renderDistance:14"));
        assert!(opts.contains("simulationDistance:10"));
        assert!(opts.contains("menuBackgroundBlurriness:0"));
        assert!(opts.contains("prioritizeChunkUpdates:0"));
        assert!(opts.contains("cloudStatus:\"off\""));
    }

    #[test]
    fn disables_superseded_java_culling_mods_only_on_rust_supported_mc() {
        let tmp = tempdir().unwrap();
        let mods = tmp.path().join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("entityculling-fabric-1.8.0.jar"), b"jar").unwrap();
        std::fs::write(mods.join("sodium-fabric-0.8.0.jar"), b"jar").unwrap();

        // Legacy MC 1.21.4 must keep entityculling active
        assert!(disable_superseded_java_mods(tmp.path(), "1.21.4").is_empty());
        assert!(mods.join("entityculling-fabric-1.8.0.jar").is_file());

        // Modern MC 26.3 switches over to OxideEngine Rust 3D DDA Occlusion
        let disabled = disable_superseded_java_mods(tmp.path(), "26.3");
        assert_eq!(disabled, vec!["entityculling-fabric-1.8.0.jar"]);
        assert!(!mods.join("entityculling-fabric-1.8.0.jar").exists());
        assert!(
            mods.join("entityculling-fabric-1.8.0.jar.disabled")
                .is_file()
        );
        assert!(mods.join("sodium-fabric-0.8.0.jar").is_file());
    }
}
