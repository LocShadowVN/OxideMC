use oxidemc_core::paths::LauncherPaths;
use oxidemc_core::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScriptHook {
    #[default]
    Manual,
    PreLaunch,
    PostExit,
    OnInstanceCreate,
    OnModInstall,
}

impl ScriptHook {
    pub const ALL: &'static [ScriptHook] = &[
        ScriptHook::Manual,
        ScriptHook::PreLaunch,
        ScriptHook::PostExit,
        ScriptHook::OnInstanceCreate,
        ScriptHook::OnModInstall,
    ];

    pub fn display_name(&self) -> &'static str {
        self.label(oxidemc_core::config::Language::En)
    }

    pub fn label(&self, lang: oxidemc_core::config::Language) -> &'static str {
        match (self, lang) {
            (ScriptHook::Manual, oxidemc_core::config::Language::En) => "Manual",
            (ScriptHook::PreLaunch, oxidemc_core::config::Language::En) => {
                "Before Launch (Pre-Launch)"
            }
            (ScriptHook::PostExit, oxidemc_core::config::Language::En) => {
                "After Game Exit (Post-Exit)"
            }
            (ScriptHook::OnInstanceCreate, oxidemc_core::config::Language::En) => {
                "On Instance Create"
            }
            (ScriptHook::OnModInstall, oxidemc_core::config::Language::En) => "After Mod Install",
            (ScriptHook::Manual, oxidemc_core::config::Language::Vi) => "Chạy thủ công (Manual)",
            (ScriptHook::PreLaunch, oxidemc_core::config::Language::Vi) => {
                "Trước khi mở game (Pre-Launch)"
            }
            (ScriptHook::PostExit, oxidemc_core::config::Language::Vi) => {
                "Sau khi thoát game (Post-Exit)"
            }
            (ScriptHook::OnInstanceCreate, oxidemc_core::config::Language::Vi) => {
                "Khi tạo Instance mới"
            }
            (ScriptHook::OnModInstall, oxidemc_core::config::Language::Vi) => "Sau khi cài Mod",
        }
    }

    pub fn code_name(&self) -> &'static str {
        match self {
            ScriptHook::Manual => "manual",
            ScriptHook::PreLaunch => "pre_launch",
            ScriptHook::PostExit => "post_exit",
            ScriptHook::OnInstanceCreate => "on_instance_create",
            ScriptHook::OnModInstall => "on_mod_install",
        }
    }
}

impl std::fmt::Display for ScriptHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.display_name())
    }
}

/// No-code visual automation actions that compile cleanly into Rhai code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VisualAction {
    BackupWorlds {
        world_name: String,
    },
    UpdateAllMods,
    InstallModrinthMod {
        slug: String,
    },
    ToggleMod {
        filename: String,
        enabled: bool,
    },
    SetRam {
        min_mb: u32,
        max_mb: u32,
    },
    SetJvmArgs {
        args: String,
    },
    WriteOption {
        relative_path: String,
        key: String,
        value: String,
    },
    SyncDirectory {
        source_dir: String,
        target_subpath: String,
    },
    LogMessage {
        text: String,
    },
}

impl VisualAction {
    pub fn summary(&self) -> String {
        self.summary_localized(oxidemc_core::config::Language::En)
    }

    pub fn summary_localized(&self, lang: oxidemc_core::config::Language) -> String {
        let vi = lang == oxidemc_core::config::Language::Vi;
        match self {
            VisualAction::BackupWorlds { world_name } => {
                if world_name.trim().is_empty() {
                    if vi {
                        "Sao lưu tất cả thế giới (saves/) thành ZIP".to_string()
                    } else {
                        "Backup all worlds (saves/) to ZIP".to_string()
                    }
                } else if vi {
                    format!("Sao lưu thế giới '{world_name}' thành ZIP")
                } else {
                    format!("Backup world '{world_name}' to ZIP")
                }
            }
            VisualAction::UpdateAllMods => {
                if vi {
                    "Tự động kiểm tra & cập nhật tất cả Mod Modrinth".to_string()
                } else {
                    "Check & update all compatible Modrinth mods".to_string()
                }
            }
            VisualAction::InstallModrinthMod { slug } => {
                if vi {
                    format!("Cài Mod Modrinth: {slug}")
                } else {
                    format!("Install Modrinth mod: {slug}")
                }
            }
            VisualAction::ToggleMod { filename, enabled } => match (vi, *enabled) {
                (true, true) => format!("Bật mod: {filename}"),
                (true, false) => format!("Tắt mod: {filename}"),
                (false, true) => format!("Enable mod: {filename}"),
                (false, false) => format!("Disable mod: {filename}"),
            },
            VisualAction::SetRam { min_mb, max_mb } => {
                if vi {
                    format!("Đặt RAM: {min_mb}MB - {max_mb}MB")
                } else {
                    format!("Set RAM: {min_mb}MB - {max_mb}MB")
                }
            }
            VisualAction::SetJvmArgs { args } => {
                if vi {
                    format!("Đặt JVM Args: {args}")
                } else {
                    format!("Set JVM Args: {args}")
                }
            }
            VisualAction::WriteOption {
                relative_path,
                key,
                value,
            } => {
                if vi {
                    format!("Ghi cấu hình {relative_path}: {key} = {value}")
                } else {
                    format!("Write option {relative_path}: {key} = {value}")
                }
            }
            VisualAction::SyncDirectory {
                source_dir,
                target_subpath,
            } => {
                if vi {
                    format!("Đồng bộ thư mục '{source_dir}' -> '{target_subpath}'")
                } else {
                    format!("Sync directory '{source_dir}' -> '{target_subpath}'")
                }
            }
            VisualAction::LogMessage { text } => {
                if vi {
                    format!("Ghi log: {text}")
                } else {
                    format!("Log message: {text}")
                }
            }
        }
    }
}

fn escape_rhai_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Compile a sequence of visual automation steps into clean, editable Rhai source code.
pub fn compile_visual_actions_to_rhai(actions: &[VisualAction]) -> String {
    let mut lines = vec![
        "// Auto-generated by OxideMC Visual Rule Builder".to_string(),
        "mc.log(\"Running automation script for instance: \" + INSTANCE_NAME);".to_string(),
    ];

    for action in actions {
        match action {
            VisualAction::BackupWorlds { world_name } => {
                let w = world_name.trim();
                if w.is_empty() {
                    lines.push("let path = mc.backup_worlds();".to_string());
                    lines.push("mc.log(\"Worlds backed up to: \" + path);".to_string());
                } else {
                    lines.push(format!(
                        "let path = mc.backup_world(\"{}\");",
                        escape_rhai_str(w)
                    ));
                    lines.push("mc.log(\"World backed up to: \" + path);".to_string());
                }
            }
            VisualAction::UpdateAllMods => {
                lines.push("let updated = mc.update_mods();".to_string());
                lines.push(
                    "mc.log(\"Mod update complete, updated count: \" + updated);".to_string(),
                );
            }
            VisualAction::InstallModrinthMod { slug } => {
                lines.push(format!(
                    "mc.install_mod(\"{}\");",
                    escape_rhai_str(slug.trim())
                ));
            }
            VisualAction::ToggleMod { filename, enabled } => {
                if *enabled {
                    lines.push(format!(
                        "mc.enable_mod(\"{}\");",
                        escape_rhai_str(filename.trim())
                    ));
                } else {
                    lines.push(format!(
                        "mc.disable_mod(\"{}\");",
                        escape_rhai_str(filename.trim())
                    ));
                }
            }
            VisualAction::SetRam { min_mb, max_mb } => {
                lines.push(format!("mc.set_ram({min_mb}, {max_mb});"));
            }
            VisualAction::SetJvmArgs { args } => {
                lines.push(format!(
                    "mc.set_jvm_args(\"{}\");",
                    escape_rhai_str(args.trim())
                ));
            }
            VisualAction::WriteOption {
                relative_path,
                key,
                value,
            } => {
                lines.push(format!(
                    "mc.write_option(\"{}\", \"{}\", \"{}\");",
                    escape_rhai_str(relative_path.trim()),
                    escape_rhai_str(key.trim()),
                    escape_rhai_str(value.trim())
                ));
            }
            VisualAction::SyncDirectory {
                source_dir,
                target_subpath,
            } => {
                lines.push(format!(
                    "let copied = mc.sync_dir(\"{}\", \"{}\");",
                    escape_rhai_str(source_dir.trim()),
                    escape_rhai_str(target_subpath.trim())
                ));
                lines.push("mc.log(\"Synced \" + copied + \" files.\");".to_string());
            }
            VisualAction::LogMessage { text } => {
                lines.push(format!("mc.log(\"{}\");", escape_rhai_str(text)));
            }
        }
    }

    lines.push("mc.log(\"Script finished!\");".to_string());
    lines.join("\n")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationScript {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    pub hook: ScriptHook,
    /// `None` means apply to every instance; `Some(id)` targets one specific instance.
    pub target_instance_id: Option<String>,
    #[serde(default)]
    pub visual_actions: Vec<VisualAction>,
    pub code: String,
}

impl AutomationScript {
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        hook: ScriptHook,
        code: impl Into<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            description: description.into(),
            enabled: true,
            hook,
            target_instance_id: None,
            visual_actions: Vec::new(),
            code: code.into(),
        }
    }

    pub fn applies_to(&self, hook: ScriptHook, instance_id: &str) -> bool {
        if !self.enabled || self.hook != hook {
            return false;
        }
        match &self.target_instance_id {
            None => true,
            Some(target) => target == instance_id,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScriptStore {
    pub scripts: Vec<AutomationScript>,
}

impl ScriptStore {
    pub fn load(paths: &LauncherPaths) -> CoreResult<Self> {
        let file = paths.automation_rules_file();
        if !file.exists() {
            let store = Self {
                scripts: crate::templates::default_initial_scripts(),
            };
            store.save(paths)?;
            return Ok(store);
        }
        let raw = std::fs::read_to_string(&file)?;
        let store: Self = serde_json::from_str(&raw)?;
        Ok(store)
    }

    pub fn save(&self, paths: &LauncherPaths) -> CoreResult<()> {
        let scripts_dir = paths.scripts_dir();
        std::fs::create_dir_all(&scripts_dir)?;
        let body = serde_json::to_string_pretty(self)?;
        std::fs::write(paths.automation_rules_file(), body)?;

        // Also mirror each script to an individual readable `.rhai` file for external editors
        for s in &self.scripts {
            let safe_name = oxidemc_core::instance::sanitize_id(&s.name);
            let fname = if safe_name.is_empty() {
                format!("{}.rhai", &s.id[..8.min(s.id.len())])
            } else {
                format!("{safe_name}.rhai")
            };
            let _ = std::fs::write(scripts_dir.join(fname), &s.code);
        }
        Ok(())
    }

    pub fn upsert(&mut self, script: AutomationScript) {
        if let Some(existing) = self.scripts.iter_mut().find(|s| s.id == script.id) {
            *existing = script;
        } else {
            self.scripts.push(script);
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.scripts.retain(|s| s.id != id);
    }

    pub fn load_external_rhai(path: &Path) -> CoreResult<String> {
        std::fs::read_to_string(path).map_err(CoreError::Io)
    }
}
