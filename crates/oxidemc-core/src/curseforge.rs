//! CurseForge Core API v1 client: search, install with dependencies, updates, and `.zip` modpack import.

use crate::download::{Checksum, DownloadProgress, DownloadTask, download_batch, download_file};
use crate::instance::{ContentKind, Instance, InstanceManager, ModLoader, TrackedProject};
use crate::modrinth::{
    InstallReport, ModrinthHit, ProjectType, SearchQuery, SearchResponse, SortOrder, safe_join,
};
use crate::paths::LauncherPaths;
use crate::{CoreError, CoreResult};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use tokio::sync::mpsc;

const CF_API_BASE: &str = "https://api.curseforge.com/v1";
const MC_GAME_ID: u32 = 432;

/// Resolve a CurseForge API key from user Settings, runtime env var, or optional build-time secret.
pub fn resolve_api_key(config_key: Option<&str>) -> Option<String> {
    if let Some(k) = config_key.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(k.to_string());
    }
    if let Ok(k) = std::env::var("OXIDEMC_CURSEFORGE_API_KEY") {
        let t = k.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    if let Some(k) = option_env!("OXIDEMC_CURSEFORGE_API_KEY") {
        let t = k.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    None
}

pub fn project_type_class_id(pt: ProjectType) -> u32 {
    match pt {
        ProjectType::Mod => 6,
        ProjectType::ResourcePack => 12,
        ProjectType::Modpack => 4471,
        ProjectType::Shader => 6552,
    }
}

pub fn loader_to_cf_type(loader: ModLoader) -> Option<u32> {
    match loader {
        ModLoader::Forge => Some(1),
        ModLoader::Fabric | ModLoader::Oxide => Some(4),
        ModLoader::Quilt => Some(5),
        ModLoader::NeoForge => Some(6),
        ModLoader::Vanilla => None,
    }
}

fn sort_to_cf_field(sort: SortOrder) -> u32 {
    match sort {
        SortOrder::Relevance => 1,
        SortOrder::Downloads => 6,
        SortOrder::Updated => 3,
        SortOrder::Newest => 11,
        SortOrder::Follows => 2,
    }
}

#[derive(Debug, Deserialize)]
struct CfEnvelope<T> {
    data: T,
    #[serde(default)]
    pagination: Option<CfPagination>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfPagination {
    #[serde(default)]
    total_count: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfMod {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub download_count: u64,
    #[serde(default)]
    pub class_id: Option<u32>,
    #[serde(default)]
    pub logo: Option<CfAsset>,
    #[serde(default)]
    pub authors: Vec<CfAuthor>,
    #[serde(default)]
    pub categories: Vec<CfCategory>,
    #[serde(default)]
    pub latest_files_indexes: Vec<CfFileIndex>,
    #[serde(default)]
    pub allow_mod_distribution: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfAsset {
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CfAuthor {
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CfCategory {
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfFileIndex {
    #[serde(default)]
    pub game_version: String,
    #[serde(default)]
    pub file_id: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfFile {
    pub id: u64,
    pub mod_id: u64,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub file_length: u64,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub hashes: Vec<CfHash>,
    #[serde(default)]
    pub dependencies: Vec<CfDependency>,
    #[serde(default)]
    pub game_versions: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CfHash {
    pub value: String,
    /// 1 = SHA-1, 2 = MD5
    pub algo: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfDependency {
    pub mod_id: u64,
    /// 3 = RequiredDependency
    pub relation_type: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfManifest {
    pub minecraft: CfManifestMinecraft,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default = "default_overrides")]
    pub overrides: String,
    #[serde(default)]
    pub files: Vec<CfManifestFile>,
}

fn default_overrides() -> String {
    "overrides".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfManifestMinecraft {
    pub version: String,
    #[serde(default)]
    pub mod_loaders: Vec<CfManifestLoader>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CfManifestLoader {
    pub id: String,
    #[serde(default)]
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfManifestFile {
    #[serde(rename = "projectID")]
    pub project_id: u64,
    #[serde(rename = "fileID")]
    pub file_id: u64,
    #[serde(default = "default_required")]
    pub required: bool,
}

fn default_required() -> bool {
    true
}

#[derive(Debug, Clone)]
pub struct CfBlockedMod {
    pub project_id: u64,
    pub file_id: u64,
    pub filename: String,
    pub manual_url: String,
}

#[derive(Debug, Clone)]
pub struct CfModpackImportReport {
    pub instance: Instance,
    pub downloaded_mods: usize,
    pub blocked_mods: Vec<CfBlockedMod>,
    pub skipped_no_api_key: usize,
}

impl CfMod {
    /// Convert a CurseForge search hit into the unified UI `ModrinthHit` card model.
    pub fn into_ui_hit(self, pt: ProjectType) -> ModrinthHit {
        let icon_url = self
            .logo
            .as_ref()
            .and_then(|l| l.thumbnail_url.clone().or_else(|| l.url.clone()));
        let author = self
            .authors
            .first()
            .map(|a| a.name.clone())
            .unwrap_or_default();
        let categories: Vec<String> = self
            .categories
            .into_iter()
            .map(|c| c.name)
            .take(4)
            .collect();
        let mut versions: Vec<String> = Vec::new();
        for idx in self.latest_files_indexes {
            if !idx.game_version.is_empty() && !versions.contains(&idx.game_version) {
                versions.push(idx.game_version);
            }
        }
        let latest_version = versions.first().cloned();
        ModrinthHit {
            project_id: self.id.to_string(),
            slug: self.slug,
            title: self.name,
            description: self.summary,
            downloads: self.download_count,
            follows: 0,
            icon_url,
            author,
            categories,
            versions,
            latest_version,
            project_type: pt.api_slug().to_string(),
        }
    }
}

fn cf_get(http: &Client, api_key: &str, url: &str) -> reqwest::RequestBuilder {
    http.get(url)
        .header("Accept", "application/json")
        .header("x-api-key", api_key)
}

fn cf_post(http: &Client, api_key: &str, url: &str) -> reqwest::RequestBuilder {
    http.post(url)
        .header("Accept", "application/json")
        .header("x-api-key", api_key)
}

fn require_key(api_key: Option<&str>) -> CoreResult<String> {
    resolve_api_key(api_key).ok_or_else(|| {
        CoreError::Auth(
            "CurseForge API key is not set. Add your free key in Settings (console.curseforge.com)."
                .to_string(),
        )
    })
}

fn sha1_of_cf_file(file: &CfFile) -> Option<Checksum> {
    file.hashes
        .iter()
        .find(|h| h.algo == 1 && !h.value.is_empty())
        .map(|h| Checksum::Sha1(h.value.clone()))
}

fn fallback_cdn_url(file_id: u64, filename: &str) -> Option<String> {
    if filename.is_empty() || filename.contains('/') || filename.contains('\\') {
        return None;
    }
    let encoded = filename.replace(' ', "%20").replace('+', "%2B");
    Some(format!(
        "https://edge.forgecdn.net/files/{}/{}/{encoded}",
        file_id / 1000,
        file_id % 1000
    ))
}

fn resolve_cf_download_url(file: &CfFile) -> Option<String> {
    if let Some(url) = file.download_url.as_deref().filter(|u| !u.is_empty())
        && crate::security::validate_https_url(url, Some(crate::security::TRUSTED_CURSEFORGE_HOSTS))
            .is_ok()
    {
        return Some(url.to_string());
    }
    None
}

/// Search CurseForge mods, modpacks, shaders, or resource packs.
pub async fn search_projects(
    http: &Client,
    api_key: Option<&str>,
    q: &SearchQuery,
) -> CoreResult<SearchResponse> {
    let key = require_key(api_key)?;
    let class_id = project_type_class_id(q.project_type);
    let limit = q.limit.clamp(1, 50);
    let mut query_parts = vec![
        format!("gameId={MC_GAME_ID}"),
        format!("classId={class_id}"),
        format!("sortField={}", sort_to_cf_field(q.sort)),
        "sortOrder=desc".to_string(),
        format!("pageSize={limit}"),
        format!("index={}", q.offset),
    ];
    let trimmed = q.query.trim();
    if !trimmed.is_empty() {
        query_parts.push(format!("searchFilter={}", urlencoding::encode(trimmed)));
    }
    if let Some(ver) = &q.mc_version
        && !ver.trim().is_empty()
    {
        query_parts.push(format!("gameVersion={}", urlencoding::encode(ver.trim())));
    }
    if q.project_type == ProjectType::Mod
        && let Some(loader) = q.loader
        && let Some(cf_loader) = loader_to_cf_type(loader)
    {
        query_parts.push(format!("modLoaderType={cf_loader}"));
    }

    let url = format!("{CF_API_BASE}/mods/search?{}", query_parts.join("&"));
    let resp = cf_get(http, &key, &url).send().await?;
    if resp.status() == reqwest::StatusCode::FORBIDDEN
        || resp.status() == reqwest::StatusCode::UNAUTHORIZED
    {
        return Err(CoreError::Auth(
            "CurseForge API key was rejected (HTTP 403). Check your key in Settings.".to_string(),
        ));
    }
    let body: CfEnvelope<Vec<CfMod>> = resp.error_for_status()?.json().await?;
    let total_hits = body
        .pagination
        .map(|p| p.total_count.min(u32::MAX as u64) as u32)
        .unwrap_or(body.data.len() as u32);
    let hits = body
        .data
        .into_iter()
        .map(|m| m.into_ui_hit(q.project_type))
        .collect();
    Ok(SearchResponse {
        hits,
        offset: q.offset,
        limit,
        total_hits,
    })
}

pub async fn get_mod(http: &Client, api_key: &str, mod_id: u64) -> CoreResult<CfMod> {
    let url = format!("{CF_API_BASE}/mods/{mod_id}");
    let body: CfEnvelope<CfMod> = cf_get(http, api_key, &url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(body.data)
}

pub async fn get_mod_files(
    http: &Client,
    api_key: &str,
    mod_id: u64,
    mc_version: Option<&str>,
    loader: Option<ModLoader>,
) -> CoreResult<Vec<CfFile>> {
    let mut query_parts = vec!["pageSize=20".to_string()];
    if let Some(ver) = mc_version.map(str::trim).filter(|s| !s.is_empty()) {
        query_parts.push(format!("gameVersion={}", urlencoding::encode(ver)));
    }
    if let Some(l) = loader
        && let Some(cf_l) = loader_to_cf_type(l)
    {
        query_parts.push(format!("modLoaderType={cf_l}"));
    }
    let url = format!(
        "{CF_API_BASE}/mods/{mod_id}/files?{}",
        query_parts.join("&")
    );
    let body: CfEnvelope<Vec<CfFile>> = cf_get(http, api_key, &url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(body.data)
}

pub async fn get_files_by_ids(
    http: &Client,
    api_key: &str,
    file_ids: &[u64],
) -> CoreResult<Vec<CfFile>> {
    let mut all = Vec::with_capacity(file_ids.len());
    for chunk in file_ids.chunks(50) {
        let payload = serde_json::json!({ "fileIds": chunk });
        let body: CfEnvelope<Vec<CfFile>> =
            cf_post(http, api_key, &format!("{CF_API_BASE}/mods/files"))
                .json(&payload)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
        all.extend(body.data);
    }
    Ok(all)
}

/// Install a CurseForge Mod, Shader, or Resource Pack (plus required dependencies) into an `Instance`.
pub async fn install_mod_with_deps(
    http: &Client,
    api_key: Option<&str>,
    paths: &LauncherPaths,
    instance: &mut Instance,
    mod_id: u64,
    kind: ContentKind,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<InstallReport> {
    let key = require_key(api_key)?;
    let mut visited: HashSet<u64> = HashSet::new();
    let mut installed = Vec::new();
    let mut skipped = Vec::new();
    let mut queue: Vec<(u64, ContentKind)> = vec![(mod_id, kind)];

    while let Some((cur_id, item_kind)) = queue.pop() {
        if !visited.insert(cur_id) {
            continue;
        }
        let tracked_id = format!("cf:{cur_id}");
        if let Some((existing_fname, _)) = instance
            .tracked_files
            .iter()
            .find(|(_, t)| t.project_id == tracked_id)
        {
            let existing_path = instance.content_dir(paths, item_kind).join(existing_fname);
            if existing_path.exists() {
                skipped.push(existing_fname.clone());
                continue;
            }
        }

        let cf_mod = get_mod(http, &key, cur_id).await?;
        let loader_filter = if item_kind == ContentKind::Mod {
            Some(instance.loader)
        } else {
            None
        };
        let mut files = get_mod_files(
            http,
            &key,
            cur_id,
            Some(&instance.mc_version),
            loader_filter,
        )
        .await?;
        if files.is_empty() && item_kind != ContentKind::Mod {
            files = get_mod_files(http, &key, cur_id, None, None).await?;
        }
        let file = files.into_iter().next().ok_or_else(|| {
            CoreError::NotFound(format!(
                "No compatible CurseForge file for '{}' on MC {} ({})",
                cf_mod.name,
                instance.mc_version,
                instance.loader.display_name()
            ))
        })?;

        let dl_url = resolve_cf_download_url(&file).ok_or_else(|| {
            CoreError::Api(format!(
                "'{}' has disabled third-party downloads on CurseForge. Download manually at https://www.curseforge.com/minecraft/mc-mods/{}/files/{}",
                cf_mod.name, cf_mod.slug, file.id
            ))
        })?;

        if let Some(tx) = &progress_tx {
            let _ = tx.send(DownloadProgress {
                completed_files: installed.len(),
                total_files: installed.len() + queue.len() + 1,
                downloaded_bytes: 0,
                current_label: format!("Downloading {} ({})...", cf_mod.name, file.display_name),
            });
        }

        let dest_dir = instance.content_dir(paths, item_kind);
        tokio::fs::create_dir_all(&dest_dir).await?;
        let dest = safe_join(&dest_dir, &file.file_name)?;
        let task = DownloadTask {
            url: dl_url,
            dest,
            checksum: sha1_of_cf_file(&file),
            expected_size: if file.file_length > 0 {
                Some(file.file_length)
            } else {
                None
            },
            label: file.file_name.clone(),
        };
        download_file(http, &task, None).await?;

        instance.tracked_files.insert(
            file.file_name.clone(),
            TrackedProject {
                project_id: tracked_id,
                version_id: file.id.to_string(),
                version_number: file.display_name.clone(),
                title: cf_mod.name.clone(),
                kind: item_kind,
                sha512: None,
            },
        );
        installed.push(format!("{} ({})", cf_mod.name, file.file_name));

        // Enqueue required dependencies (relationType == 3)
        for dep in &file.dependencies {
            if dep.relation_type == 3 && !visited.contains(&dep.mod_id) {
                queue.push((dep.mod_id, ContentKind::Mod));
            }
        }
    }

    InstanceManager::new(paths).save(instance)?;
    Ok(InstallReport { installed, skipped })
}

/// Download a CurseForge Modpack `.zip` by project ID and import it into a new `Instance`.
pub async fn install_modpack_from_project(
    http: &Client,
    api_key: Option<&str>,
    paths: &LauncherPaths,
    mod_id: u64,
    custom_name: Option<String>,
    concurrency: usize,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<CfModpackImportReport> {
    let key = require_key(api_key)?;
    let cf_mod = get_mod(http, &key, mod_id).await?;
    let files = get_mod_files(http, &key, mod_id, None, None).await?;
    let file = files.into_iter().next().ok_or_else(|| {
        CoreError::NotFound(format!("CurseForge modpack '{}' has no files", cf_mod.name))
    })?;
    let dl_url = resolve_cf_download_url(&file).ok_or_else(|| {
        CoreError::Api(format!(
            "Modpack '{}' disabled third-party downloads. Download the .zip at https://www.curseforge.com/minecraft/modpacks/{}/files/{} and import locally.",
            cf_mod.name, cf_mod.slug, file.id
        ))
    })?;

    if let Some(tx) = &progress_tx {
        let _ = tx.send(DownloadProgress {
            completed_files: 0,
            total_files: 1,
            downloaded_bytes: 0,
            current_label: format!("Downloading modpack {}...", cf_mod.name),
        });
    }

    let tmp_dir = paths.cache_dir().join("cf-modpacks");
    tokio::fs::create_dir_all(&tmp_dir).await?;
    let zip_path = safe_join(&tmp_dir, &file.file_name)?;
    let task = DownloadTask {
        url: dl_url,
        dest: zip_path.clone(),
        checksum: sha1_of_cf_file(&file),
        expected_size: if file.file_length > 0 {
            Some(file.file_length)
        } else {
            None
        },
        label: file.file_name.clone(),
    };
    download_file(http, &task, None).await?;

    let fallback_name = custom_name
        .filter(|s| !s.trim().is_empty())
        .or_else(|| (!cf_mod.name.trim().is_empty()).then_some(cf_mod.name));
    install_curseforge_zip_from_file(
        http,
        Some(&key),
        paths,
        &zip_path,
        fallback_name,
        concurrency,
        progress_tx,
    )
    .await
}

/// Parse loader id from CurseForge `manifest.json` (e.g. `forge-47.2.0`, `neoforge-21.1.80`, `fabric-0.16.10`).
pub fn parse_manifest_loader(loaders: &[CfManifestLoader]) -> (ModLoader, Option<String>) {
    let chosen = loaders
        .iter()
        .find(|l| l.primary)
        .or_else(|| loaders.first());
    let Some(entry) = chosen else {
        return (ModLoader::Vanilla, None);
    };
    let id = entry.id.trim();
    if let Some(v) = id.strip_prefix("neoforge-") {
        (ModLoader::NeoForge, Some(v.to_string()))
    } else if let Some(v) = id.strip_prefix("forge-") {
        (ModLoader::Forge, Some(v.to_string()))
    } else if let Some(v) = id.strip_prefix("fabric-") {
        (ModLoader::Fabric, Some(v.to_string()))
    } else if let Some(v) = id.strip_prefix("quilt-") {
        (ModLoader::Quilt, Some(v.to_string()))
    } else {
        (ModLoader::Vanilla, None)
    }
}

/// Import a local CurseForge `.zip` modpack (`manifest.json` + `overrides/`) into a new Instance.
/// Works even without an API key (creates the Instance & extracts overrides, reporting remaining mod downloads).
pub async fn install_curseforge_zip_from_file(
    http: &Client,
    api_key: Option<&str>,
    paths: &LauncherPaths,
    zip_path: &Path,
    custom_name: Option<String>,
    concurrency: usize,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<CfModpackImportReport> {
    let path_owned = zip_path.to_path_buf();
    let (manifest, root_prefix): (CfManifest, String) =
        tokio::task::spawn_blocking(move || -> CoreResult<(CfManifest, String)> {
            let file = std::fs::File::open(&path_owned)?;
            let mut zip = zip::ZipArchive::new(file)?;
            // Locate manifest.json at root or inside a single top-level directory
            let mut manifest_entry_name: Option<String> = None;
            for i in 0..zip.len() {
                let entry = zip.by_index(i)?;
                let norm = entry.name().replace('\\', "/");
                if (norm == "manifest.json" || norm.ends_with("/manifest.json"))
                    && manifest_entry_name
                        .as_ref()
                        .map(|cur| norm.len() < cur.len())
                        .unwrap_or(true)
                {
                    manifest_entry_name = Some(entry.name().to_string());
                }
            }
            let entry_name = manifest_entry_name.ok_or_else(|| {
                CoreError::InvalidState(
                    "ZIP archive is not a CurseForge modpack (missing manifest.json)".to_string(),
                )
            })?;
            let prefix = entry_name
                .replace('\\', "/")
                .strip_suffix("manifest.json")
                .unwrap_or("")
                .to_string();
            let mut entry = zip.by_name(&entry_name)?;
            let mut raw = String::new();
            std::io::Read::read_to_string(&mut entry, &mut raw)?;
            let parsed: CfManifest = serde_json::from_str(&raw)?;
            Ok((parsed, prefix))
        })
        .await
        .map_err(|e| CoreError::InvalidState(format!("Failed reading CurseForge zip: {e}")))??;

    let (loader, loader_version) = parse_manifest_loader(&manifest.minecraft.mod_loaders);
    let inst_name = custom_name
        .filter(|s| !s.trim().is_empty())
        .or_else(|| (!manifest.name.trim().is_empty()).then_some(manifest.name.clone()))
        .unwrap_or_else(|| "CurseForge Modpack".to_string());

    let mut instance = Instance::new(
        inst_name,
        manifest.minecraft.version.clone(),
        loader,
        loader_version,
    );
    let mgr = InstanceManager::new(paths);
    mgr.create(&instance)?;
    let game_dir = instance.game_dir(paths);

    // 1. Extract overrides/ safely (Zip Bomb + symlink + path traversal protected)
    let overrides_folder = manifest.overrides.trim_matches('/').to_string();
    let overrides_prefix = if overrides_folder.is_empty() {
        format!("{root_prefix}overrides/")
    } else {
        format!("{root_prefix}{overrides_folder}/")
    };
    let zip_owned = zip_path.to_path_buf();
    let game_dir_clone = game_dir.clone();
    tokio::task::spawn_blocking(move || -> CoreResult<()> {
        let file = std::fs::File::open(&zip_owned)?;
        let mut zip = zip::ZipArchive::new(file)?;
        if zip.len() > crate::security::MAX_ARCHIVE_ENTRIES {
            return Err(CoreError::InvalidState(
                "Modpack archive exceeds maximum safe file entry count.".to_string(),
            ));
        }
        let mut total_written = 0u64;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            if entry.is_dir() || crate::security::is_zip_symlink(entry.unix_mode()) {
                continue;
            }
            let Some(enclosed) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                continue;
            };
            let rel_str = enclosed.to_string_lossy().replace('\\', "/");
            let Some(target_rel) = rel_str.strip_prefix(&overrides_prefix) else {
                continue;
            };
            if target_rel.is_empty() {
                continue;
            }
            let out_path = safe_join(&game_dir_clone, target_rel)?;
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
        Ok(())
    })
    .await
    .map_err(|e| CoreError::InvalidState(format!("Extract CurseForge overrides failed: {e}")))??;

    // 2. Resolve & download referenced mod files when a CurseForge API key is available
    let required_files: Vec<CfManifestFile> =
        manifest.files.into_iter().filter(|f| f.required).collect();
    let mut blocked_mods = Vec::new();
    let mut downloaded_mods = 0usize;
    let mut skipped_no_api_key = 0usize;

    if !required_files.is_empty() {
        if let Some(key) = resolve_api_key(api_key) {
            if let Some(tx) = &progress_tx {
                let _ = tx.send(DownloadProgress {
                    completed_files: 0,
                    total_files: required_files.len(),
                    downloaded_bytes: 0,
                    current_label: format!(
                        "Resolving {} CurseForge modpack files...",
                        required_files.len()
                    ),
                });
            }
            let file_ids: Vec<u64> = required_files.iter().map(|f| f.file_id).collect();
            let resolved = get_files_by_ids(http, &key, &file_ids).await?;
            let by_id: std::collections::HashMap<u64, CfFile> =
                resolved.into_iter().map(|f| (f.id, f)).collect();

            let mut tasks = Vec::new();
            for mf in &required_files {
                let Some(cf_file) = by_id.get(&mf.file_id) else {
                    blocked_mods.push(CfBlockedMod {
                        project_id: mf.project_id,
                        file_id: mf.file_id,
                        filename: format!("file-{}.jar", mf.file_id),
                        manual_url: format!(
                            "https://www.curseforge.com/projects/{}/files/{}",
                            mf.project_id, mf.file_id
                        ),
                    });
                    continue;
                };

                let kind = if cf_file.file_name.ends_with(".jar") {
                    ContentKind::Mod
                } else {
                    ContentKind::ResourcePack
                };

                let url_opt = resolve_cf_download_url(cf_file)
                    .or_else(|| fallback_cdn_url(cf_file.id, &cf_file.file_name));

                if let Some(url) = url_opt
                    && cf_file.download_url.is_some()
                {
                    let dest_dir = instance.content_dir(paths, kind);
                    tokio::fs::create_dir_all(&dest_dir).await?;
                    let dest = safe_join(&dest_dir, &cf_file.file_name)?;
                    tasks.push(DownloadTask {
                        url,
                        dest,
                        checksum: sha1_of_cf_file(cf_file),
                        expected_size: if cf_file.file_length > 0 {
                            Some(cf_file.file_length)
                        } else {
                            None
                        },
                        label: cf_file.file_name.clone(),
                    });
                    instance.tracked_files.insert(
                        cf_file.file_name.clone(),
                        TrackedProject {
                            project_id: format!("cf:{}", cf_file.mod_id),
                            version_id: cf_file.id.to_string(),
                            version_number: cf_file.display_name.clone(),
                            title: cf_file.display_name.clone(),
                            kind,
                            sha512: None,
                        },
                    );
                } else {
                    blocked_mods.push(CfBlockedMod {
                        project_id: mf.project_id,
                        file_id: mf.file_id,
                        filename: cf_file.file_name.clone(),
                        manual_url: format!(
                            "https://www.curseforge.com/projects/{}/files/{}",
                            mf.project_id, mf.file_id
                        ),
                    });
                }
            }

            downloaded_mods = tasks.len();
            if !tasks.is_empty() {
                download_batch(http.clone(), tasks, concurrency, progress_tx).await?;
            }
            mgr.save(&instance)?;
        } else {
            skipped_no_api_key = required_files.len();
        }
    }

    if !blocked_mods.is_empty() {
        let mut lines = vec![
            "The following CurseForge mods have third-party downloads disabled by their authors."
                .to_string(),
            "Download each file in your browser and place it into this instance's mods/ folder:"
                .to_string(),
            String::new(),
        ];
        for b in &blocked_mods {
            lines.push(format!("- {} -> {}", b.filename, b.manual_url));
        }
        let _ = crate::security::write_file_atomic(
            &game_dir.join("MANUAL_DOWNLOADS.txt"),
            lines.join("\n").as_bytes(),
        );
    }

    Ok(CfModpackImportReport {
        instance,
        downloaded_mods,
        blocked_mods,
        skipped_no_api_key,
    })
}

/// Detect whether a local archive is a CurseForge `.zip` modpack (`manifest.json`) vs Modrinth `.mrpack`.
pub fn detect_modpack_archive_kind(path: &Path) -> CoreResult<ModpackArchiveKind> {
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    if zip.by_name("modrinth.index.json").is_ok() {
        return Ok(ModpackArchiveKind::ModrinthMrpack);
    }
    for i in 0..zip.len() {
        if let Ok(entry) = zip.by_index(i) {
            let norm = entry.name().replace('\\', "/");
            if norm == "manifest.json" || norm.ends_with("/manifest.json") {
                return Ok(ModpackArchiveKind::CurseForgeZip);
            }
        }
    }
    Err(CoreError::InvalidState(
        "Unrecognized modpack archive (expected modrinth.index.json or CurseForge manifest.json)"
            .to_string(),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModpackArchiveKind {
    ModrinthMrpack,
    CurseForgeZip,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn parses_curseforge_manifest_loaders() {
        let (l, v) = parse_manifest_loader(&[CfManifestLoader {
            id: "neoforge-21.1.80".to_string(),
            primary: true,
        }]);
        assert_eq!(l, ModLoader::NeoForge);
        assert_eq!(v.as_deref(), Some("21.1.80"));

        let (l2, v2) = parse_manifest_loader(&[CfManifestLoader {
            id: "forge-47.2.20".to_string(),
            primary: true,
        }]);
        assert_eq!(l2, ModLoader::Forge);
        assert_eq!(v2.as_deref(), Some("47.2.20"));

        let (l3, v3) = parse_manifest_loader(&[CfManifestLoader {
            id: "fabric-0.16.10".to_string(),
            primary: true,
        }]);
        assert_eq!(l3, ModLoader::Fabric);
        assert_eq!(v3.as_deref(), Some("0.16.10"));
    }

    #[tokio::test]
    async fn imports_local_curseforge_zip_without_api_key_extracting_overrides() {
        let dir = tempdir().unwrap();
        let paths = LauncherPaths::new(dir.path().to_path_buf());
        paths.ensure_all().unwrap();

        let zip_path = dir.path().join("sample-cf-pack.zip");
        {
            let f = std::fs::File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("manifest.json", opts).unwrap();
            zw.write_all(
                br#"{
                    "minecraft": {
                        "version": "1.21.1",
                        "modLoaders": [{"id": "neoforge-21.1.72", "primary": true}]
                    },
                    "name": "Oxide Test CF Pack",
                    "version": "1.0.0",
                    "overrides": "overrides",
                    "files": [{"projectID": 238222, "fileID": 5555555, "required": true}]
                }"#,
            )
            .unwrap();
            zw.start_file("overrides/config/test.toml", opts).unwrap();
            zw.write_all(b"enabled = true\n").unwrap();
            zw.finish().unwrap();
        }

        assert_eq!(
            detect_modpack_archive_kind(&zip_path).unwrap(),
            ModpackArchiveKind::CurseForgeZip
        );

        let http = crate::build_http_client().unwrap();
        let report =
            install_curseforge_zip_from_file(&http, None, &paths, &zip_path, None, 4, None)
                .await
                .unwrap();

        assert_eq!(report.instance.name, "Oxide Test CF Pack");
        assert_eq!(report.instance.mc_version, "1.21.1");
        assert_eq!(report.instance.loader, ModLoader::NeoForge);
        assert_eq!(report.instance.loader_version.as_deref(), Some("21.1.72"));
        assert_eq!(report.skipped_no_api_key, 1);
        let cfg = report
            .instance
            .game_dir(&paths)
            .join("config")
            .join("test.toml");
        assert_eq!(std::fs::read_to_string(cfg).unwrap(), "enabled = true\n");
    }
}
