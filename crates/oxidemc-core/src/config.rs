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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub theme: ThemeMode,
    pub language: Language,
    pub default_min_ram_mb: u32,
    pub default_max_ram_mb: u32,
    pub default_jvm_args: String,
    pub download_concurrency: usize,
    pub custom_java_path: Option<PathBuf>,
    pub auto_download_java: bool,
    pub auto_check_updates: bool,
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
    pub last_selected_instance: Option<String>,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            language: Language::En,
            default_min_ram_mb: 1024,
            default_max_ram_mb: 4096,
            default_jvm_args: "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 -XX:+UnlockExperimentalVMOptions -XX:+DisableExplicitGC".to_string(),
            download_concurrency: 12,
            custom_java_path: None,
            auto_download_java: true,
            auto_check_updates: true,
            auto_open_console_on_launch: false,
            enable_aot_cache: true,
            auto_sync_companion_mod: true,
            run_automation_hooks: true,
            close_launcher_on_launch: false,
            boost_preset: "ultra_fps".to_string(),
            microsoft_client_id: "00000000402b5328".to_string(),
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
        let cfg: Self = toml::from_str(&raw)?;
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> CoreResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self)?;
        std::fs::write(path, body)?;
        Ok(())
    }
}
