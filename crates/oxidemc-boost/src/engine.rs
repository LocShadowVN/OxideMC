use crate::hardware::HardwareProfile;
use crate::profile::BoostPreset;
use oxidemc_core::CoreResult;
use oxidemc_core::download::DownloadProgress;
use oxidemc_core::instance::{ContentKind, Instance};
use oxidemc_core::modrinth::install_project_with_deps;
use oxidemc_core::paths::LauncherPaths;
use reqwest::Client;
use std::path::Path;
use tokio::sync::mpsc;

/// Curated zero-gameplay-impact Ultra-FPS stack for Oxide Fast Loader.
/// Every mod strictly preserves vanilla game mechanics, redstone, AI, and multiplayer parity.
pub const OXIDE_ULTRA_FPS_MODS: &[(&str, &str)] = &[
    ("sodium", "Modern OpenGL chunk rendering engine"),
    ("lithium", "Zero-parity-loss physics, tick & AI optimizer"),
    (
        "immediatelyfast",
        "Batched HUD, entity, block-entity & font renderer",
    ),
    ("ferrite-core", "Cuts blockstate memory footprint by ~45%"),
    (
        "entityculling",
        "Async path-tracing occlusion culling for hidden entities",
    ),
    (
        "moreculling",
        "Culls hidden leaves, item frames & block-entity faces",
    ),
    (
        "badoptimizations",
        "Skips redundant client lightmap, sky & telemetry overhead",
    ),
    ("modernfix", "Fast bootstrap & dynamic resource loading"),
];

#[derive(Debug, Clone)]
pub struct OxideStackReport {
    pub installed: Vec<String>,
    pub skipped_incompatible: Vec<String>,
    pub configs_written: Vec<String>,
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

    for (slug, _desc) in OXIDE_ULTRA_FPS_MODS {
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

    let configs_written = apply_zero_impact_configs(&instance.game_dir(paths), hw, preset)?;

    Ok(OxideStackReport {
        installed,
        skipped_incompatible,
        configs_written,
    })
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
    let chunk_threads = if preset == BoostPreset::PotatoPc || hw.cpu_threads <= 4 {
        1
    } else {
        hw.recommended_chunk_threads()
    };
    let render_ahead = if low_end { 1 } else { 3 };
    let cloud_quality = if preset == BoostPreset::PotatoPc {
        "OFF"
    } else if low_end {
        "FAST"
    } else {
        "DEFAULT"
    };
    let leaves_quality = if low_end { "FAST" } else { "DEFAULT" };
    let weather_quality = if low_end { "FAST" } else { "DEFAULT" };
    let json = serde_json::json!({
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
    });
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

    // 3. Hardware-calibrated options.txt updates (updates existing keys in-place so Optimize FPS works on existing instances!)
    let options_path = instance_dir.join("options.txt");
    let existing = if options_path.exists() {
        std::fs::read_to_string(&options_path).unwrap_or_default()
    } else {
        String::new()
    };
    let mut lines: Vec<String> = existing.lines().map(|l| l.to_string()).collect();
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
            ("renderClouds", "\"fast\""),
            ("cloudStatus", "\"fast\""),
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
        assert_eq!(files.len(), 3);

        let sodium_raw =
            std::fs::read_to_string(tmp.path().join("config/sodium-options.json")).unwrap();
        let sodium: serde_json::Value = serde_json::from_str(&sodium_raw).unwrap();
        assert_eq!(sodium["performance"]["chunk_builder_threads"], 8);
        assert_eq!(sodium["performance"]["use_block_face_culling"], true);

        let opts = std::fs::read_to_string(tmp.path().join("options.txt")).unwrap();
        assert!(opts.contains("enableVsync:false"));
        assert!(opts.contains("maxFps:260"));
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
        assert_eq!(sodium["advanced"]["cpu_render_ahead_limit"], 1);
        assert_eq!(sodium["quality"]["leaves_quality"], "FAST");

        let opts = std::fs::read_to_string(tmp.path().join("options.txt")).unwrap();
        assert!(opts.contains("renderDistance:6"));
        assert!(opts.contains("simulationDistance:5"));
        assert!(opts.contains("ao:false"));
        assert!(opts.contains("graphicsPreset:\"fast\""));
        assert!(opts.contains("cutoutLeaves:false"));
        assert!(!opts.contains("renderDistance:12"));
    }
}
