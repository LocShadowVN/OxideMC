use crate::CoreResult;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct LauncherPaths {
    pub root: PathBuf,
}

impl LauncherPaths {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn default_system() -> Self {
        let base = dirs::data_local_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            root: base.join("oxidemc"),
        }
    }

    pub fn instances_dir(&self) -> PathBuf {
        self.root.join("instances")
    }

    pub fn instance_dir(&self, id: &str) -> PathBuf {
        self.instances_dir().join(id)
    }

    pub fn meta_dir(&self) -> PathBuf {
        self.root.join("meta")
    }

    pub fn versions_dir(&self) -> PathBuf {
        self.meta_dir().join("versions")
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn libraries_dir(&self) -> PathBuf {
        self.root.join("libraries")
    }

    pub fn runtimes_dir(&self) -> PathBuf {
        self.root.join("runtimes")
    }

    pub fn scripts_dir(&self) -> PathBuf {
        self.root.join("scripts")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    pub fn accounts_file(&self) -> PathBuf {
        self.root.join("accounts.json")
    }

    pub fn automation_rules_file(&self) -> PathBuf {
        self.scripts_dir().join("rules.json")
    }

    pub fn ensure_all(&self) -> CoreResult<()> {
        for dir in [
            &self.root,
            &self.instances_dir(),
            &self.meta_dir(),
            &self.versions_dir(),
            &self.assets_dir(),
            &self.assets_dir().join("indexes"),
            &self.assets_dir().join("objects"),
            &self.libraries_dir(),
            &self.runtimes_dir(),
            &self.scripts_dir(),
            &self.backups_dir(),
            &self.cache_dir(),
        ] {
            ensure_dir(dir)?;
        }
        Ok(())
    }
}

pub fn ensure_dir(path: &Path) -> CoreResult<()> {
    if !path.exists() {
        std::fs::create_dir_all(path)?;
    }
    Ok(())
}
