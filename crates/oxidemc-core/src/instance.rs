use crate::paths::LauncherPaths;
use crate::{CoreError, CoreResult};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModLoader {
    #[default]
    Oxide,
    Vanilla,
    Fabric,
    Quilt,
    NeoForge,
    Forge,
}

impl ModLoader {
    pub const ALL: &'static [ModLoader] = &[
        ModLoader::Oxide,
        ModLoader::Fabric,
        ModLoader::Vanilla,
        ModLoader::Quilt,
        ModLoader::NeoForge,
        ModLoader::Forge,
    ];

    /// Loaders directly launchable by OxideMC (including headless Forge & NeoForge installer support).
    pub const SUPPORTED: &'static [ModLoader] = &[
        ModLoader::Oxide,
        ModLoader::Fabric,
        ModLoader::NeoForge,
        ModLoader::Forge,
        ModLoader::Quilt,
        ModLoader::Vanilla,
    ];

    pub fn display_name(&self) -> &'static str {
        match self {
            ModLoader::Oxide => "Oxide (Ultra-FPS)",
            ModLoader::Vanilla => "Vanilla",
            ModLoader::Fabric => "Fabric",
            ModLoader::Quilt => "Quilt",
            ModLoader::NeoForge => "NeoForge",
            ModLoader::Forge => "Forge",
        }
    }

    pub fn modrinth_slug(&self) -> Option<&'static str> {
        match self {
            ModLoader::Oxide => Some("fabric"),
            ModLoader::Vanilla => None,
            ModLoader::Fabric => Some("fabric"),
            ModLoader::Quilt => Some("quilt"),
            ModLoader::NeoForge => Some("neoforge"),
            ModLoader::Forge => Some("forge"),
        }
    }

    pub fn from_slug(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "oxide" => ModLoader::Oxide,
            "fabric" => ModLoader::Fabric,
            "quilt" => ModLoader::Quilt,
            "neoforge" => ModLoader::NeoForge,
            "forge" => ModLoader::Forge,
            _ => ModLoader::Vanilla,
        }
    }
}

impl std::fmt::Display for ModLoader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.display_name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentKind {
    Mod,
    Shader,
    ResourcePack,
}

impl ContentKind {
    pub fn folder_name(&self) -> &'static str {
        match self {
            ContentKind::Mod => "mods",
            ContentKind::Shader => "shaderpacks",
            ContentKind::ResourcePack => "resourcepacks",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ContentKind::Mod => "Mods",
            ContentKind::Shader => "Shaders",
            ContentKind::ResourcePack => "Resource Packs",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedProject {
    pub project_id: String,
    pub version_id: String,
    pub version_number: String,
    pub title: String,
    pub kind: ContentKind,
    pub sha512: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WorldInfo {
    pub name: String,
    pub size_bytes: u64,
    pub modified: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct BackupArchive {
    pub filename: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct InstalledFile {
    pub filename: String,
    pub enabled: bool,
    pub size_bytes: u64,
    pub kind: ContentKind,
    pub tracked: Option<TrackedProject>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    pub loader: ModLoader,
    pub loader_version: Option<String>,
    pub min_ram_mb: Option<u32>,
    pub max_ram_mb: Option<u32>,
    pub jvm_args: Option<String>,
    pub java_path: Option<PathBuf>,
    #[serde(default)]
    pub window_width: Option<u32>,
    #[serde(default)]
    pub window_height: Option<u32>,
    #[serde(default)]
    pub fullscreen: bool,
    pub icon: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_played: Option<DateTime<Utc>>,
    pub total_playtime_secs: u64,
    /// Enable OxideBoost hardware-aware FPS runtime optimization (Java 25 Compact Headers, AOT Cache, GPU threading).
    #[serde(default = "default_true")]
    pub oxide_boost: bool,
    /// Maps base filename (without `.disabled`) -> Modrinth tracked metadata
    #[serde(default)]
    pub tracked_files: HashMap<String, TrackedProject>,
}

fn default_true() -> bool {
    true
}

impl Instance {
    pub fn new(
        name: impl Into<String>,
        mc_version: impl Into<String>,
        loader: ModLoader,
        loader_version: Option<String>,
    ) -> Self {
        let name = name.into().trim().to_string();
        let slug = sanitize_id(&name);
        let suffix = &uuid::Uuid::new_v4().to_string()[..6];
        let id = if slug.is_empty() {
            format!("instance-{suffix}")
        } else {
            format!("{slug}-{suffix}")
        };
        Self {
            id,
            name,
            mc_version: mc_version.into(),
            loader,
            loader_version,
            min_ram_mb: None,
            max_ram_mb: None,
            jvm_args: None,
            java_path: None,
            window_width: None,
            window_height: None,
            fullscreen: false,
            icon: None,
            created_at: Utc::now(),
            last_played: None,
            total_playtime_secs: 0,
            oxide_boost: matches!(
                loader,
                ModLoader::Oxide | ModLoader::Fabric | ModLoader::Vanilla
            ),
            tracked_files: HashMap::new(),
        }
    }

    pub fn game_dir(&self, paths: &LauncherPaths) -> PathBuf {
        paths.instance_dir(&self.id)
    }

    pub fn content_dir(&self, paths: &LauncherPaths, kind: ContentKind) -> PathBuf {
        self.game_dir(paths).join(kind.folder_name())
    }

    pub fn saves_dir(&self, paths: &LauncherPaths) -> PathBuf {
        self.game_dir(paths).join("saves")
    }

    pub fn config_path(&self, paths: &LauncherPaths) -> PathBuf {
        self.game_dir(paths).join("instance.json")
    }
}

pub fn sanitize_id(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

pub struct InstanceManager<'a> {
    paths: &'a LauncherPaths,
}

impl<'a> InstanceManager<'a> {
    pub fn new(paths: &'a LauncherPaths) -> Self {
        Self { paths }
    }

    pub fn list(&self) -> CoreResult<Vec<Instance>> {
        let dir = self.paths.instances_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut instances = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                let meta = entry.path().join("instance.json");
                if meta.exists() {
                    match std::fs::read_to_string(&meta)
                        .ok()
                        .and_then(|s| serde_json::from_str::<Instance>(&s).ok())
                    {
                        Some(inst) => instances.push(inst),
                        None => tracing::warn!("Skipping corrupted instance metadata: {:?}", meta),
                    }
                }
            }
        }
        instances.sort_by(|a, b| {
            b.last_played
                .cmp(&a.last_played)
                .then_with(|| b.created_at.cmp(&a.created_at))
        });
        Ok(instances)
    }

    pub fn get(&self, id: &str) -> CoreResult<Instance> {
        let meta = self.paths.instance_dir(id).join("instance.json");
        if !meta.exists() {
            return Err(CoreError::NotFound(format!("Instance '{id}' not found")));
        }
        let raw = std::fs::read_to_string(meta)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn create(&self, instance: &Instance) -> CoreResult<()> {
        let dir = instance.game_dir(self.paths);
        for sub in [
            "",
            "mods",
            "shaderpacks",
            "resourcepacks",
            "saves",
            "config",
            "logs",
            "screenshots",
        ] {
            std::fs::create_dir_all(if sub.is_empty() {
                dir.clone()
            } else {
                dir.join(sub)
            })?;
        }
        self.save(instance)
    }

    pub fn save(&self, instance: &Instance) -> CoreResult<()> {
        let path = instance.config_path(self.paths);
        let body = serde_json::to_string_pretty(instance)?;
        crate::security::write_file_atomic(&path, body.as_bytes())?;
        Ok(())
    }

    pub fn delete(&self, id: &str) -> CoreResult<()> {
        let dir = self.paths.instance_dir(id);
        if dir.exists() {
            std::fs::remove_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn list_content(
        &self,
        instance: &Instance,
        kind: ContentKind,
    ) -> CoreResult<Vec<InstalledFile>> {
        let dir = instance.content_dir(self.paths, kind);
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut items = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            if !meta.is_file() {
                continue;
            }
            let filename = entry.file_name().to_string_lossy().to_string();
            if filename.ends_with(".part") || filename.starts_with('.') {
                continue;
            }
            let (enabled, base_name) = if let Some(stripped) = filename.strip_suffix(".disabled") {
                (false, stripped.to_string())
            } else {
                (true, filename.clone())
            };
            let tracked = instance.tracked_files.get(&base_name).cloned();
            items.push(InstalledFile {
                filename,
                enabled,
                size_bytes: meta.len(),
                kind,
                tracked,
            });
        }
        items.sort_by_key(|a| a.filename.to_lowercase());
        Ok(items)
    }

    pub fn toggle_content(
        &self,
        instance: &Instance,
        kind: ContentKind,
        filename: &str,
    ) -> CoreResult<String> {
        let dir = instance.content_dir(self.paths, kind);
        let src = crate::modrinth::safe_join(&dir, filename)?;
        if !src.exists() {
            return Err(CoreError::NotFound(format!("File not found: {filename}")));
        }
        let new_name = if let Some(stripped) = filename.strip_suffix(".disabled") {
            stripped.to_string()
        } else {
            format!("{filename}.disabled")
        };
        let dst = crate::modrinth::safe_join(&dir, &new_name)?;
        crate::security::rename_with_retry(&src, &dst)?;
        Ok(new_name)
    }

    pub fn remove_content(
        &self,
        instance: &mut Instance,
        kind: ContentKind,
        filename: &str,
    ) -> CoreResult<()> {
        let dir = instance.content_dir(self.paths, kind);
        let path = crate::modrinth::safe_join(&dir, filename)?;
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        let base = filename.strip_suffix(".disabled").unwrap_or(filename);
        instance.tracked_files.remove(base);
        self.save(instance)?;
        Ok(())
    }

    pub fn list_worlds(&self, instance: &Instance) -> CoreResult<Vec<String>> {
        let saves = instance.saves_dir(self.paths);
        if !saves.exists() {
            return Ok(Vec::new());
        }
        let mut worlds = Vec::new();
        for entry in std::fs::read_dir(saves)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                worlds.push(entry.file_name().to_string_lossy().to_string());
            }
        }
        worlds.sort();
        Ok(worlds)
    }

    pub fn list_world_details(&self, instance: &Instance) -> CoreResult<Vec<WorldInfo>> {
        let saves = instance.saves_dir(self.paths);
        if !saves.exists() {
            return Ok(Vec::new());
        }
        let mut worlds = Vec::new();
        for entry in std::fs::read_dir(saves)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                let p = entry.path();
                let size_bytes = dir_size_bytes(&p);
                let modified = entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .map(DateTime::<Utc>::from);
                worlds.push(WorldInfo {
                    name: entry.file_name().to_string_lossy().to_string(),
                    size_bytes,
                    modified,
                });
            }
        }
        worlds.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(worlds)
    }

    pub fn delete_world(&self, instance: &Instance, world_name: &str) -> CoreResult<()> {
        let saves = instance.saves_dir(self.paths);
        let target = crate::modrinth::safe_join(&saves, world_name)?;
        if target.exists() && target.is_dir() {
            std::fs::remove_dir_all(target)?;
        }
        Ok(())
    }

    pub fn list_backups(&self, instance: &Instance) -> CoreResult<Vec<BackupArchive>> {
        let dir = self.paths.backups_dir().join(&instance.id);
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("zip"))
                    .unwrap_or(false)
            {
                let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                out.push(BackupArchive {
                    filename: entry.file_name().to_string_lossy().to_string(),
                    path,
                    size_bytes,
                });
            }
        }
        out.sort_by(|a, b| b.filename.cmp(&a.filename));
        Ok(out)
    }

    /// Safely restore a world backup ZIP into the instance's `saves/` directory.
    pub fn restore_backup(&self, instance: &Instance, backup_zip: &Path) -> CoreResult<PathBuf> {
        if !backup_zip.is_file() {
            return Err(CoreError::NotFound(format!(
                "Backup archive not found: {}",
                backup_zip.display()
            )));
        }
        let file = std::fs::File::open(backup_zip)?;
        let mut archive = zip::ZipArchive::new(file)?;

        // Check if archive contains `level.dat` directly at root (single-world backup)
        let is_single_world = archive.by_name("level.dat").is_ok();
        let saves_dir = instance.saves_dir(self.paths);
        std::fs::create_dir_all(&saves_dir)?;

        let target_base = if is_single_world {
            let stem = backup_zip
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("restored-world");
            let folder = format!("restored-{}", sanitize_id(stem));
            let dir = saves_dir.join(folder);
            std::fs::create_dir_all(&dir)?;
            dir
        } else {
            saves_dir.clone()
        };

        if archive.len() > crate::security::MAX_ARCHIVE_ENTRIES {
            return Err(CoreError::InvalidState(
                "Backup archive exceeds maximum safe file entry count.".to_string(),
            ));
        }
        let mut total_written = 0u64;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if crate::security::is_zip_symlink(entry.unix_mode()) {
                continue;
            }
            let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            let out_path = crate::modrinth::safe_join(&target_base, &rel_str)?;
            if entry.is_dir() {
                std::fs::create_dir_all(&out_path)?;
            } else {
                if let Some(parent) = out_path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out_file = std::fs::File::create(&out_path)?;
                crate::security::copy_limited(
                    &mut entry,
                    &mut out_file,
                    crate::security::MAX_ARCHIVE_FILE_BYTES,
                    &mut total_written,
                    crate::security::MAX_ARCHIVE_TOTAL_BYTES,
                )?;
            }
        }

        Ok(target_base)
    }

    /// Clone an existing instance (mods, configs, shaders, resourcepacks, options) under a new ID.
    pub fn duplicate(&self, id: &str, custom_name: Option<String>) -> CoreResult<Instance> {
        let src = self.get(id)?;
        let new_name = custom_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{} (Copy)", src.name));
        let mut cloned = Instance::new(
            new_name,
            src.mc_version.clone(),
            src.loader,
            src.loader_version.clone(),
        );
        cloned.min_ram_mb = src.min_ram_mb;
        cloned.max_ram_mb = src.max_ram_mb;
        cloned.jvm_args = src.jvm_args.clone();
        cloned.java_path = src.java_path.clone();
        cloned.window_width = src.window_width;
        cloned.window_height = src.window_height;
        cloned.fullscreen = src.fullscreen;
        cloned.oxide_boost = src.oxide_boost;
        cloned.tracked_files = src.tracked_files.clone();

        self.create(&cloned)?;

        let src_dir = src.game_dir(self.paths);
        let dst_dir = cloned.game_dir(self.paths);
        for sub in ["mods", "config", "shaderpacks", "resourcepacks"] {
            let from = src_dir.join(sub);
            if from.exists() {
                copy_dir_all(&from, &dst_dir.join(sub))?;
            }
        }
        let opts = src_dir.join("options.txt");
        if opts.is_file() {
            let _ = std::fs::copy(opts, dst_dir.join("options.txt"));
        }
        self.save(&cloned)?;
        Ok(cloned)
    }

    /// Compress the instance's `saves/` (or a specific world) into a timestamped ZIP in `backups/`.
    pub fn backup_worlds(
        &self,
        instance: &Instance,
        world_name: Option<&str>,
    ) -> CoreResult<PathBuf> {
        let saves_dir = instance.saves_dir(self.paths);
        let target_dir = match world_name {
            Some(w) if !w.trim().is_empty() => crate::modrinth::safe_join(&saves_dir, w.trim())?,
            _ => saves_dir,
        };
        if !target_dir.exists() {
            return Err(CoreError::NotFound(format!(
                "World directory not found for backup: {}",
                target_dir.display()
            )));
        }

        let backup_root = self.paths.backups_dir().join(&instance.id);
        std::fs::create_dir_all(&backup_root)?;
        let ts = Utc::now().format("%Y%m%d-%H%M%S");
        let label = world_name
            .map(sanitize_id)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "all-worlds".to_string());
        let zip_path = backup_root.join(format!("{label}-{ts}.zip"));

        let file = std::fs::File::create(&zip_path)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o644);

        zip_dir_recursive(&target_dir, &target_dir, &mut zip, options)?;
        zip.finish()?;
        Ok(zip_path)
    }
}

fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size_bytes(&p);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

fn copy_dir_all(src: &Path, dst: &Path) -> CoreResult<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        if sp.is_dir() {
            copy_dir_all(&sp, &dp)?;
        } else if sp.is_file() {
            std::fs::copy(&sp, &dp)?;
        }
    }
    Ok(())
}

fn zip_dir_recursive(
    base: &Path,
    current: &Path,
    zip: &mut zip::ZipWriter<std::fs::File>,
    options: SimpleFileOptions,
) -> CoreResult<()> {
    let mut buf = Vec::new();
    for entry in std::fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        let rel = path
            .strip_prefix(base)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if path.is_dir() {
            zip.add_directory(format!("{rel}/"), options)?;
            zip_dir_recursive(base, &path, zip, options)?;
        } else if path.is_file() {
            zip.start_file(rel, options)?;
            buf.clear();
            let mut f = std::fs::File::open(&path)?;
            f.read_to_end(&mut buf)?;
            zip.write_all(&buf)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn instance_crud_and_world_backup() {
        let tmp = tempdir().unwrap();
        let paths = LauncherPaths::new(tmp.path().to_path_buf());
        paths.ensure_all().unwrap();
        let mgr = InstanceManager::new(&paths);

        let inst = Instance::new(
            "Survival 1.21",
            "1.21.4",
            ModLoader::Fabric,
            Some("0.16.10".into()),
        );
        mgr.create(&inst).unwrap();

        let list = mgr.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Survival 1.21");

        // Test mod toggle
        let mod_path = inst
            .content_dir(&paths, ContentKind::Mod)
            .join("sodium.jar");
        std::fs::write(&mod_path, b"fake jar").unwrap();
        let mods = mgr.list_content(&inst, ContentKind::Mod).unwrap();
        assert_eq!(mods.len(), 1);
        assert!(mods[0].enabled);

        let toggled = mgr
            .toggle_content(&inst, ContentKind::Mod, "sodium.jar")
            .unwrap();
        assert_eq!(toggled, "sodium.jar.disabled");
        let mods_after = mgr.list_content(&inst, ContentKind::Mod).unwrap();
        assert!(!mods_after[0].enabled);

        // Test world backup zip
        let world_dir = inst.saves_dir(&paths).join("MyWorld");
        std::fs::create_dir_all(&world_dir).unwrap();
        std::fs::write(world_dir.join("level.dat"), b"world-data-bytes").unwrap();
        let backup_zip = mgr.backup_worlds(&inst, Some("MyWorld")).unwrap();
        assert!(backup_zip.exists());
        assert!(backup_zip.metadata().unwrap().len() > 20);

        // Test world listing, backup listing, restore, and instance duplication
        let worlds = mgr.list_world_details(&inst).unwrap();
        assert_eq!(worlds.len(), 1);
        assert_eq!(worlds[0].name, "MyWorld");

        let backups = mgr.list_backups(&inst).unwrap();
        assert_eq!(backups.len(), 1);
        let restored = mgr.restore_backup(&inst, &backups[0].path).unwrap();
        assert!(restored.join("level.dat").exists());

        let dup = mgr.duplicate(&inst.id, None).unwrap();
        assert_ne!(dup.id, inst.id);
        assert!(dup.name.contains("Copy"));
        assert_eq!(mgr.list().unwrap().len(), 2);
    }
}
