use crate::CoreResult;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Vi,
}

impl Language {
    pub const ALL: &'static [Language] = &[Language::En, Language::Vi];

    pub fn display_name(&self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Vi => "Tiếng Việt",
        }
    }
}

impl std::fmt::Display for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.display_name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    Stable,
    #[default]
    PreRelease,
}

impl UpdateChannel {
    pub const ALL: &'static [UpdateChannel] = &[UpdateChannel::Stable, UpdateChannel::PreRelease];

    pub fn label(&self, lang: Language) -> &'static str {
        match (self, lang) {
            (UpdateChannel::Stable, Language::En) => "Stable (Release)",
            (UpdateChannel::Stable, Language::Vi) => "Ổn định (Release)",
            (UpdateChannel::PreRelease, Language::En) => "Pre-release (Beta / RC)",
            (UpdateChannel::PreRelease, Language::Vi) => "Thử nghiệm (Pre-release)",
        }
    }
}

pub const CURRENT_CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    /// Internal schema version so upgrades from legacy configs (v0.7–v0.8) auto-migrate cleanly.
    #[serde(default)]
    pub config_version: u32,
    pub theme: ThemeMode,
    pub language: Language,
    pub default_min_ram_mb: u32,
    pub default_max_ram_mb: u32,
    pub default_jvm_args: String,
    pub download_concurrency: usize,
    pub custom_java_path: Option<PathBuf>,
    pub auto_download_java: bool,
    pub auto_check_updates: bool,
    #[serde(default)]
    pub update_channel: UpdateChannel,
    pub auto_open_console_on_launch: bool,
    pub enable_aot_cache: bool,
    pub auto_sync_companion_mod: bool,
    pub run_automation_hooks: bool,
    pub close_launcher_on_launch: bool,
    /// OxideBoost runtime preset key: `"ultra_fps"`, `"potato_pc"`, `"balanced"`, `"low_latency"`.
    pub boost_preset: String,
    /// Optional custom Azure AD Client ID for Microsoft OAuth Device Code flow.
    /// Defaults to a public consumer client ID placeholder that users can override in Settings.
    pub microsoft_client_id: String,
    /// Optional CurseForge Core API v1 key (`console.curseforge.com`) for CurseForge search & modpack downloads.
    #[serde(default)]
    pub curseforge_api_key: String,
    pub last_selected_instance: Option<String>,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            config_version: CURRENT_CONFIG_VERSION,
            theme: ThemeMode::Dark,
            language: Language::En,
            default_min_ram_mb: 1024,
            default_max_ram_mb: 4096,
            default_jvm_args: "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 -XX:+UnlockExperimentalVMOptions -XX:+DisableExplicitGC".to_string(),
            download_concurrency: 24,
            custom_java_path: None,
            auto_download_java: true,
            auto_check_updates: true,
            update_channel: UpdateChannel::PreRelease,
            auto_open_console_on_launch: false,
            enable_aot_cache: false,
            auto_sync_companion_mod: true,
            run_automation_hooks: true,
            close_launcher_on_launch: false,
            boost_preset: "ultra_fps".to_string(),
            microsoft_client_id: "00000000402b5328".to_string(),
            curseforge_api_key: String::new(),
            last_selected_instance: None,
        }
    }
}

impl LauncherConfig {
    pub fn load(path: &Path) -> CoreResult<Self> {
        if !path.exists() {
            let cfg = Self::default();
            cfg.save(path)?;
            return Ok(cfg);
        }
        let raw = std::fs::read_to_string(path)?;
        // Detect whether legacy TOML omitted `config_version` before serde applies defaults.
        let has_version_key = raw
            .lines()
            .any(|l| l.trim_start().starts_with("config_version"));
        let mut cfg: Self = toml::from_str(&raw)?;
        if !has_version_key {
            cfg.config_version = 0;
        }
        if cfg.config_version < CURRENT_CONFIG_VERSION {
            // Migrate legacy v0.7/v0.8 defaults that caused multi-minute Windows Fabric boot stalls
            cfg.enable_aot_cache = false;
            if cfg.download_concurrency <= 12 {
                cfg.download_concurrency = 24;
            }
            cfg.config_version = CURRENT_CONFIG_VERSION;
            let _ = cfg.save(path);
        }
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> CoreResult<()> {
        let body = toml::to_string_pretty(self)?;
        crate::security::write_file_atomic(path, body.as_bytes())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn migrates_legacy_config_disabling_aot_and_bumping_concurrency() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("config.toml");
        std::fs::write(
            &file,
            "enable_aot_cache = true\ndownload_concurrency = 12\nboost_preset = \"ultra_fps\"\n",
        )
        .unwrap();
        let loaded = LauncherConfig::load(&file).unwrap();
        assert_eq!(loaded.config_version, CURRENT_CONFIG_VERSION);
        assert!(!loaded.enable_aot_cache);
        assert_eq!(loaded.download_concurrency, 24);

        // Subsequent load must respect explicit user changes once migrated
        let mut custom = loaded;
        custom.enable_aot_cache = true;
        custom.save(&file).unwrap();
        let reloaded = LauncherConfig::load(&file).unwrap();
        assert!(reloaded.enable_aot_cache);
    }
}
