use crate::download::{Checksum, DownloadProgress, DownloadTask, download_batch, download_file};
use crate::instance::{ContentKind, Instance, InstanceManager, ModLoader, TrackedProject};
use crate::paths::LauncherPaths;
use crate::{CoreError, CoreResult};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use tokio::sync::mpsc;

pub const MODRINTH_API_BASE: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ProjectType {
    #[default]
    Mod,
    Modpack,
    Shader,
    ResourcePack,
}

impl ProjectType {
    pub const ALL: &'static [ProjectType] = &[
        ProjectType::Mod,
        ProjectType::Modpack,
        ProjectType::Shader,
        ProjectType::ResourcePack,
    ];

    pub fn api_slug(&self) -> &'static str {
        match self {
            ProjectType::Mod => "mod",
            ProjectType::Modpack => "modpack",
            ProjectType::Shader => "shader",
            ProjectType::ResourcePack => "resourcepack",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ProjectType::Mod => "Mods",
            ProjectType::Modpack => "Modpacks",
            ProjectType::Shader => "Shaders",
            ProjectType::ResourcePack => "Resource Packs",
        }
    }

    pub fn content_kind(&self) -> Option<ContentKind> {
        match self {
            ProjectType::Mod => Some(ContentKind::Mod),
            ProjectType::Shader => Some(ContentKind::Shader),
            ProjectType::ResourcePack => Some(ContentKind::ResourcePack),
            ProjectType::Modpack => None,
        }
    }
}

impl std::fmt::Display for ProjectType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.display_name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortOrder {
    #[default]
    Relevance,
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl SortOrder {
    pub const ALL: &'static [SortOrder] = &[
        SortOrder::Relevance,
        SortOrder::Downloads,
        SortOrder::Follows,
        SortOrder::Newest,
        SortOrder::Updated,
    ];

    pub fn api_index(&self) -> &'static str {
        match self {
            SortOrder::Relevance => "relevance",
            SortOrder::Downloads => "downloads",
            SortOrder::Follows => "follows",
            SortOrder::Newest => "newest",
            SortOrder::Updated => "updated",
        }
    }

    pub fn display_name(&self) -> &'static str {
        self.label(crate::config::Language::En)
    }

    pub fn label(&self, lang: crate::config::Language) -> &'static str {
        match (self, lang) {
            (SortOrder::Relevance, crate::config::Language::En) => "Relevance",
            (SortOrder::Downloads, crate::config::Language::En) => "Most Downloads",
            (SortOrder::Follows, crate::config::Language::En) => "Most Followed",
            (SortOrder::Newest, crate::config::Language::En) => "Newest",
            (SortOrder::Updated, crate::config::Language::En) => "Recently Updated",
            (SortOrder::Relevance, crate::config::Language::Vi) => "Phù hợp nhất",
            (SortOrder::Downloads, crate::config::Language::Vi) => "Lượt tải nhiều nhất",
            (SortOrder::Follows, crate::config::Language::Vi) => "Theo dõi nhiều nhất",
            (SortOrder::Newest, crate::config::Language::Vi) => "Mới nhất",
            (SortOrder::Updated, crate::config::Language::Vi) => "Vừa cập nhật",
        }
    }
}

impl std::fmt::Display for SortOrder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.display_name())
    }
}

#[derive(Debug, Clone)]
pub struct SearchQuery {
    pub query: String,
    pub project_type: ProjectType,
    pub mc_version: Option<String>,
    pub loader: Option<ModLoader>,
    pub category: Option<String>,
    pub sort: SortOrder,
    pub limit: u32,
    pub offset: u32,
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            query: String::new(),
            project_type: ProjectType::Mod,
            mc_version: None,
            loader: None,
            category: None,
            sort: SortOrder::Downloads,
            limit: 20,
            offset: 0,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SearchResponse {
    pub hits: Vec<ModrinthHit>,
    pub offset: u32,
    pub limit: u32,
    pub total_hits: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub follows: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default)]
    pub latest_version: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthProject {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub project_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthVersion {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub files: Vec<ModrinthFile>,
    #[serde(default)]
    pub dependencies: Vec<ModrinthDependency>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthFile {
    pub hashes: HashMap<String, String>,
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthDependency {
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Clone)]
pub struct InstallReport {
    pub installed: Vec<String>,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct UpdateReport {
    pub updated: Vec<(String, String, String)>,
    pub up_to_date: usize,
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MrpackIndex {
    #[serde(rename = "formatVersion")]
    pub format_version: u32,
    pub game: String,
    #[serde(rename = "versionId")]
    pub version_id: String,
    pub name: String,
    #[serde(default)]
    pub summary: Option<String>,
    pub files: Vec<MrpackFile>,
    pub dependencies: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MrpackFile {
    pub path: String,
    pub hashes: HashMap<String, String>,
    #[serde(default)]
    pub env: Option<MrpackEnv>,
    pub downloads: Vec<String>,
    #[serde(rename = "fileSize", default)]
    pub file_size: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MrpackEnv {
    #[serde(default)]
    pub client: String,
    #[serde(default)]
    pub server: String,
}

/// Build the JSON facets query parameter for Modrinth `/search`.
pub fn build_search_facets(q: &SearchQuery) -> String {
    let mut facets: Vec<Vec<String>> =
        vec![vec![format!("project_type:{}", q.project_type.api_slug())]];
    if let Some(mc) = &q.mc_version
        && !mc.trim().is_empty()
    {
        facets.push(vec![format!("versions:{}", mc.trim())]);
    }
    if let Some(loader) = q.loader
        && (q.project_type == ProjectType::Mod || q.project_type == ProjectType::Modpack)
        && let Some(slug) = loader.modrinth_slug()
    {
        facets.push(vec![format!("categories:{slug}")]);
    }
    if let Some(cat) = &q.category
        && !cat.trim().is_empty()
    {
        facets.push(vec![format!("categories:{}", cat.trim())]);
    }
    serde_json::to_string(&facets).unwrap_or_else(|_| "[]".to_string())
}

pub async fn search_projects(http: &Client, q: &SearchQuery) -> CoreResult<SearchResponse> {
    let facets = build_search_facets(q);
    let url = format!(
        "{MODRINTH_API_BASE}/search?query={}&facets={}&index={}&limit={}&offset={}",
        urlencoding::encode(q.query.trim()),
        urlencoding::encode(&facets),
        q.sort.api_index(),
        q.limit.clamp(1, 50),
        q.offset
    );
    let resp = http.get(url).send().await?.error_for_status()?;
    Ok(resp.json::<SearchResponse>().await?)
}

pub async fn get_project(http: &Client, id_or_slug: &str) -> CoreResult<ModrinthProject> {
    let url = format!(
        "{MODRINTH_API_BASE}/project/{}",
        urlencoding::encode(id_or_slug)
    );
    let resp = http.get(url).send().await?.error_for_status()?;
    Ok(resp.json::<ModrinthProject>().await?)
}

pub async fn get_project_versions(
    http: &Client,
    id_or_slug: &str,
    mc_version: Option<&str>,
    loader: Option<ModLoader>,
) -> CoreResult<Vec<ModrinthVersion>> {
    let mut params: Vec<String> = Vec::new();
    if let Some(mc) = mc_version
        && !mc.is_empty()
    {
        let v = serde_json::to_string(&[mc])?;
        params.push(format!("game_versions={}", urlencoding::encode(&v)));
    }
    if let Some(l) = loader
        && let Some(slug) = l.modrinth_slug()
    {
        let v = serde_json::to_string(&[slug])?;
        params.push(format!("loaders={}", urlencoding::encode(&v)));
    }
    let query_str = if params.is_empty() {
        String::new()
    } else {
        format!("?{}", params.join("&"))
    };
    let url = format!(
        "{MODRINTH_API_BASE}/project/{}/version{query_str}",
        urlencoding::encode(id_or_slug)
    );
    let resp = http.get(url).send().await?.error_for_status()?;
    Ok(resp.json::<Vec<ModrinthVersion>>().await?)
}

pub async fn get_version_by_id(http: &Client, version_id: &str) -> CoreResult<ModrinthVersion> {
    let url = format!(
        "{MODRINTH_API_BASE}/version/{}",
        urlencoding::encode(version_id)
    );
    let resp = http.get(url).send().await?.error_for_status()?;
    Ok(resp.json::<ModrinthVersion>().await?)
}

fn select_primary_file(version: &ModrinthVersion) -> Option<&ModrinthFile> {
    version
        .files
        .iter()
        .find(|f| f.primary)
        .or_else(|| version.files.first())
}

/// Install a Modrinth Mod, Shader, or Resource Pack into an instance, recursively resolving required dependencies.
pub async fn install_project_with_deps(
    http: &Client,
    paths: &LauncherPaths,
    instance: &mut Instance,
    project_id_or_slug: &str,
    specific_version_id: Option<&str>,
    kind: ContentKind,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<InstallReport> {
    let mut visited: HashSet<String> = HashSet::new();
    let mut installed = Vec::new();
    let mut skipped = Vec::new();

    // Queue entries: (project_id_or_slug, optional_version_id, content_kind)
    let mut queue: Vec<(String, Option<String>, ContentKind)> = vec![(
        project_id_or_slug.to_string(),
        specific_version_id.map(|s| s.to_string()),
        kind,
    )];

    let loader_filter = if kind == ContentKind::Mod {
        Some(instance.loader)
    } else {
        None
    };

    while let Some((proj_key, ver_opt, item_kind)) = queue.pop() {
        let project = get_project(http, &proj_key).await?;
        if !visited.insert(project.id.clone()) {
            continue;
        }

        // Skip if already tracked and file exists on disk
        if let Some((existing_fname, _)) = instance
            .tracked_files
            .iter()
            .find(|(_, t)| t.project_id == project.id)
        {
            let existing_path = instance.content_dir(paths, item_kind).join(existing_fname);
            if existing_path.exists() {
                skipped.push(project.title.clone());
                continue;
            }
        }

        let version = match ver_opt {
            Some(vid) => get_version_by_id(http, &vid).await?,
            None => {
                let lf = if item_kind == ContentKind::Mod {
                    loader_filter
                } else {
                    None
                };
                let mut versions =
                    get_project_versions(http, &project.id, Some(&instance.mc_version), lf).await?;
                if versions.is_empty() && item_kind != ContentKind::Mod {
                    // Shaders and Resource Packs often work across patch versions; fall back without version filter
                    versions = get_project_versions(http, &project.id, None, None).await?;
                }
                versions.into_iter().next().ok_or_else(|| {
                    CoreError::NotFound(format!(
                        "No compatible version of '{}' found for MC {} ({})",
                        project.title,
                        instance.mc_version,
                        instance.loader.display_name()
                    ))
                })?
            }
        };

        let file = select_primary_file(&version).ok_or_else(|| {
            CoreError::NotFound(format!(
                "Version {} of {} has no downloadable file",
                version.version_number, project.title
            ))
        })?;

        if let Some(tx) = &progress_tx {
            let _ = tx.send(DownloadProgress {
                completed_files: installed.len(),
                total_files: installed.len() + queue.len() + 1,
                downloaded_bytes: 0,
                current_label: format!(
                    "Downloading {} ({})...",
                    project.title, version.version_number
                ),
            });
        }

        let dest_dir = instance.content_dir(paths, item_kind);
        tokio::fs::create_dir_all(&dest_dir).await?;
        let dest = safe_join(&dest_dir, &file.filename)?;
        let checksum = file
            .hashes
            .get("sha512")
            .cloned()
            .map(Checksum::Sha512)
            .or_else(|| file.hashes.get("sha1").cloned().map(Checksum::Sha1));

        let task = DownloadTask {
            url: file.url.clone(),
            dest,
            checksum,
            expected_size: Some(file.size),
            label: file.filename.clone(),
        };
        download_file(http, &task, None).await?;

        instance.tracked_files.insert(
            file.filename.clone(),
            TrackedProject {
                project_id: project.id.clone(),
                version_id: version.id.clone(),
                version_number: version.version_number.clone(),
                title: project.title.clone(),
                kind: item_kind,
                sha512: file.hashes.get("sha512").cloned(),
            },
        );
        installed.push(format!("{} ({})", project.title, version.version_number));

        // Enqueue required dependencies
        for dep in &version.dependencies {
            if dep.dependency_type == "required" {
                if let Some(dep_proj) = &dep.project_id {
                    if !visited.contains(dep_proj) {
                        queue.push((dep_proj.clone(), dep.version_id.clone(), ContentKind::Mod));
                    }
                } else if let Some(dep_ver) = &dep.version_id
                    && let Ok(v) = get_version_by_id(http, dep_ver).await
                    && !visited.contains(&v.project_id)
                {
                    queue.push((v.project_id, Some(v.id), ContentKind::Mod));
                }
            }
        }
    }

    InstanceManager::new(paths).save(instance)?;
    Ok(InstallReport { installed, skipped })
}

/// Automatically check and update all Modrinth-tracked mods/shaders/packs in an instance.
pub async fn update_all_content(
    http: &Client,
    paths: &LauncherPaths,
    instance: &mut Instance,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<UpdateReport> {
    let tracked_snapshot: Vec<(String, TrackedProject)> = instance
        .tracked_files
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    let total = tracked_snapshot.len();
    let mut updated = Vec::new();
    let mut up_to_date = 0usize;
    let mut failed = Vec::new();

    for (idx, (old_filename, tracked)) in tracked_snapshot.into_iter().enumerate() {
        // Skip CurseForge-tracked mods in Modrinth updater
        if tracked.project_id.starts_with("cf:") {
            up_to_date += 1;
            continue;
        }
        if let Some(tx) = &progress_tx {
            let _ = tx.send(DownloadProgress {
                completed_files: idx,
                total_files: total.max(1),
                downloaded_bytes: 0,
                current_label: format!("Checking updates for {}...", tracked.title),
            });
        }

        let loader_filter = if tracked.kind == ContentKind::Mod {
            Some(instance.loader)
        } else {
            None
        };

        let versions = match get_project_versions(
            http,
            &tracked.project_id,
            Some(&instance.mc_version),
            loader_filter,
        )
        .await
        {
            Ok(v) => v,
            Err(e) => {
                failed.push(format!("{}: {e}", tracked.title));
                continue;
            }
        };

        let Some(latest) = versions.into_iter().next() else {
            up_to_date += 1;
            continue;
        };

        if latest.id == tracked.version_id {
            up_to_date += 1;
            continue;
        }

        let Some(file) = select_primary_file(&latest).cloned() else {
            failed.push(format!("{}: no downloadable file found", tracked.title));
            continue;
        };

        let dir = instance.content_dir(paths, tracked.kind);
        let old_enabled = safe_join(&dir, &old_filename)?;
        let old_disabled = safe_join(&dir, &format!("{old_filename}.disabled"))?;
        let was_disabled = !old_enabled.exists() && old_disabled.exists();

        let new_filename = if was_disabled {
            format!("{}.disabled", file.filename)
        } else {
            file.filename.clone()
        };
        let dest = safe_join(&dir, &new_filename)?;
        let checksum = file
            .hashes
            .get("sha512")
            .cloned()
            .map(Checksum::Sha512)
            .or_else(|| file.hashes.get("sha1").cloned().map(Checksum::Sha1));

        let task = DownloadTask {
            url: file.url.clone(),
            dest,
            checksum,
            expected_size: Some(file.size),
            label: file.filename.clone(),
        };

        if let Err(e) = download_file(http, &task, None).await {
            failed.push(format!("{}: {e}", tracked.title));
            continue;
        }

        // Remove superseded file if filename changed
        if old_filename != file.filename {
            let _ = tokio::fs::remove_file(&old_enabled).await;
            let _ = tokio::fs::remove_file(&old_disabled).await;
        }

        instance.tracked_files.remove(&old_filename);
        instance.tracked_files.insert(
            file.filename.clone(),
            TrackedProject {
                project_id: tracked.project_id,
                version_id: latest.id,
                version_number: latest.version_number.clone(),
                title: tracked.title.clone(),
                kind: tracked.kind,
                sha512: file.hashes.get("sha512").cloned(),
            },
        );
        updated.push((tracked.title, tracked.version_number, latest.version_number));
    }

    InstanceManager::new(paths).save(instance)?;
    Ok(UpdateReport {
        updated,
        up_to_date,
        failed,
    })
}

/// Download a Modrinth Modpack (`.mrpack`) by project ID/slug and create a ready-to-play Instance!
pub async fn install_mrpack_from_project(
    http: &Client,
    paths: &LauncherPaths,
    project_id_or_slug: &str,
    custom_name: Option<String>,
    concurrency: usize,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<Instance> {
    let versions = get_project_versions(http, project_id_or_slug, None, None).await?;
    let latest = versions.into_iter().next().ok_or_else(|| {
        CoreError::NotFound(format!("Modpack '{project_id_or_slug}' has no versions"))
    })?;
    let file = select_primary_file(&latest).ok_or_else(|| {
        CoreError::NotFound(format!(
            "Modpack '{project_id_or_slug}' has no .mrpack file"
        ))
    })?;

    let cache_mrpack = safe_join(&paths.cache_dir(), &file.filename)?;
    let task = DownloadTask {
        url: file.url.clone(),
        dest: cache_mrpack.clone(),
        checksum: file.hashes.get("sha512").cloned().map(Checksum::Sha512),
        expected_size: Some(file.size),
        label: format!("Downloading modpack {}...", file.filename),
    };
    download_file(http, &task, None).await?;

    install_mrpack_from_file(
        http,
        paths,
        &cache_mrpack,
        custom_name,
        concurrency,
        progress_tx,
    )
    .await
}

/// Import a local `.mrpack` file into a brand new Instance, downloading all pack files & extracting overrides safely.
pub async fn install_mrpack_from_file(
    http: &Client,
    paths: &LauncherPaths,
    mrpack_path: &Path,
    custom_name: Option<String>,
    concurrency: usize,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<Instance> {
    let path_owned = mrpack_path.to_path_buf();
    let index: MrpackIndex = tokio::task::spawn_blocking(move || -> CoreResult<MrpackIndex> {
        let file = std::fs::File::open(&path_owned)?;
        let mut zip = zip::ZipArchive::new(file)?;
        let mut entry = zip.by_name("modrinth.index.json")?;
        let mut raw = String::new();
        std::io::Read::read_to_string(&mut entry, &mut raw)?;
        Ok(serde_json::from_str(&raw)?)
    })
    .await
    .map_err(|e| CoreError::InvalidState(format!("Failed reading mrpack: {e}")))??;

    let mc_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .ok_or_else(|| {
            CoreError::InvalidState("Modpack is missing Minecraft version".to_string())
        })?;

    let (loader, loader_version) = if let Some(v) = index.dependencies.get("fabric-loader") {
        (ModLoader::Fabric, Some(v.clone()))
    } else if let Some(v) = index.dependencies.get("quilt-loader") {
        (ModLoader::Quilt, Some(v.clone()))
    } else if let Some(v) = index.dependencies.get("neoforge") {
        (ModLoader::NeoForge, Some(v.clone()))
    } else if let Some(v) = index.dependencies.get("forge") {
        (ModLoader::Forge, Some(v.clone()))
    } else {
        (ModLoader::Vanilla, None)
    };

    let inst_name = custom_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| index.name.clone());

    let instance = Instance::new(inst_name, mc_version, loader, loader_version);
    let mgr = InstanceManager::new(paths);
    mgr.create(&instance)?;
    let game_dir = instance.game_dir(paths);

    // Collect download tasks with strict HTTPS allowlist, required checksum, and path traversal prevention
    let mut tasks = Vec::new();
    for f in index.files {
        if let Some(env) = &f.env
            && env.client == "unsupported"
        {
            continue;
        }
        let Some(url) = f
            .downloads
            .iter()
            .find(|u| {
                crate::security::validate_https_url(u, Some(crate::security::TRUSTED_MRPACK_HOSTS))
                    .is_ok()
            })
            .cloned()
        else {
            if let Some(first) = f.downloads.first() {
                return Err(CoreError::InvalidState(format!(
                    "Blocked untrusted or non-HTTPS download URL in modpack ({}): {first}",
                    f.path
                )));
            }
            continue;
        };
        let dest = safe_join(&game_dir, &f.path)?;
        let checksum = f
            .hashes
            .get("sha512")
            .cloned()
            .map(Checksum::Sha512)
            .or_else(|| f.hashes.get("sha1").cloned().map(Checksum::Sha1));
        if checksum.is_none() {
            return Err(CoreError::InvalidState(format!(
                "Modpack file '{}' is missing a SHA-512/SHA-1 checksum; refusing unverified download.",
                f.path
            )));
        }
        tasks.push(DownloadTask {
            url,
            dest,
            checksum,
            expected_size: Some(f.file_size),
            label: f.path,
        });
    }

    download_batch(http.clone(), tasks, concurrency, progress_tx).await?;

    // Extract `overrides/` and `client-overrides/` with Zip Bomb + symlink escape protection
    let mrpack_owned = mrpack_path.to_path_buf();
    let game_dir_clone = game_dir.clone();
    tokio::task::spawn_blocking(move || -> CoreResult<()> {
        let file = std::fs::File::open(&mrpack_owned)?;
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
            let stripped = rel_str
                .strip_prefix("overrides/")
                .or_else(|| rel_str.strip_prefix("client-overrides/"));
            let Some(target_rel) = stripped else {
                continue;
            };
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
    .map_err(|e| CoreError::InvalidState(format!("Extract mrpack overrides failed: {e}")))??;

    Ok(instance)
}

/// Export an existing `Instance` (loader metadata, mods, configs, shaders & resourcepacks)
/// into a portable Modrinth `.mrpack` archive.
pub fn export_instance_to_mrpack(
    paths: &LauncherPaths,
    instance: &Instance,
    dest_mrpack: &Path,
) -> CoreResult<PathBuf> {
    use std::io::{Read, Write};
    use zip::write::SimpleFileOptions;

    if let Some(parent) = dest_mrpack.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut deps = HashMap::new();
    deps.insert("minecraft".to_string(), instance.mc_version.clone());
    if let Some(lv) = &instance.loader_version {
        match instance.loader {
            ModLoader::Oxide | ModLoader::Fabric => {
                deps.insert("fabric-loader".to_string(), lv.clone());
            }
            ModLoader::Quilt => {
                deps.insert("quilt-loader".to_string(), lv.clone());
            }
            ModLoader::NeoForge => {
                deps.insert("neoforge".to_string(), lv.clone());
            }
            ModLoader::Forge => {
                deps.insert("forge".to_string(), lv.clone());
            }
            ModLoader::Vanilla => {}
        }
    }

    let index_json = serde_json::json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": chrono::Utc::now().format("%Y.%m.%d-%H%M").to_string(),
        "name": instance.name,
        "summary": format!("Exported from OxideMC (MC {} • {})", instance.mc_version, instance.loader.display_name()),
        "files": [],
        "dependencies": deps,
    });

    let file = std::fs::File::create(dest_mrpack)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);

    zip.start_file("modrinth.index.json", options)?;
    zip.write_all(serde_json::to_string_pretty(&index_json)?.as_bytes())?;

    let game_dir = instance.game_dir(paths);
    let mut buf = Vec::new();
    for folder in ["mods", "config", "shaderpacks", "resourcepacks"] {
        let dir = game_dir.join(folder);
        if dir.exists() {
            pack_override_dir(&game_dir, &dir, &mut zip, options, &mut buf)?;
        }
    }
    let options_txt = game_dir.join("options.txt");
    if options_txt.is_file() {
        zip.start_file("overrides/options.txt", options)?;
        buf.clear();
        std::fs::File::open(options_txt)?.read_to_end(&mut buf)?;
        zip.write_all(&buf)?;
    }

    zip.finish()?;
    Ok(dest_mrpack.to_path_buf())
}

fn pack_override_dir(
    game_dir: &Path,
    current: &Path,
    zip: &mut zip::ZipWriter<std::fs::File>,
    options: zip::write::SimpleFileOptions,
    buf: &mut Vec<u8>,
) -> CoreResult<()> {
    use std::io::{Read, Write};
    for entry in std::fs::read_dir(current)? {
        let entry = entry?;
        let p = entry.path();
        let rel = p
            .strip_prefix(game_dir)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        if p.is_dir() {
            pack_override_dir(game_dir, &p, zip, options, buf)?;
        } else if p.is_file() && !rel.ends_with(".part") {
            zip.start_file(format!("overrides/{rel}"), options)?;
            buf.clear();
            std::fs::File::open(&p)?.read_to_end(buf)?;
            zip.write_all(buf)?;
        }
    }
    Ok(())
}

/// Safely join a relative path inside a base directory, rejecting `..`, NUL bytes, Windows drive prefixes, or absolute paths.
pub fn safe_join(base: &Path, rel: &str) -> CoreResult<PathBuf> {
    if rel.contains('\0') {
        return Err(CoreError::InvalidState(format!(
            "Invalid NUL byte in path: {rel}"
        )));
    }
    let normalized = rel.replace('\\', "/");
    if normalized.starts_with('/')
        || normalized.starts_with("//")
        || (normalized.len() >= 2
            && normalized.as_bytes()[0].is_ascii_alphabetic()
            && normalized.as_bytes()[1] == b':')
    {
        return Err(CoreError::InvalidState(format!(
            "Invalid absolute or drive-prefixed path: {rel}"
        )));
    }
    let p = Path::new(&normalized);
    let mut out = base.to_path_buf();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(CoreError::InvalidState(format!(
                    "Invalid path inside archive: {rel}"
                )));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_modrinth_search_facets() {
        let q = SearchQuery {
            query: "sodium".to_string(),
            project_type: ProjectType::Mod,
            mc_version: Some("1.21.4".to_string()),
            loader: Some(ModLoader::Fabric),
            category: None,
            sort: SortOrder::Downloads,
            limit: 20,
            offset: 0,
        };
        let facets = build_search_facets(&q);
        assert_eq!(
            facets,
            r#"[["project_type:mod"],["versions:1.21.4"],["categories:fabric"]]"#
        );

        let q_cat = SearchQuery {
            category: Some("optimization".to_string()),
            ..q
        };
        assert_eq!(
            build_search_facets(&q_cat),
            r#"[["project_type:mod"],["versions:1.21.4"],["categories:fabric"],["categories:optimization"]]"#
        );
    }

    #[test]
    fn safe_join_blocks_path_traversal() {
        let base = Path::new("/tmp/instance");
        assert!(safe_join(base, "mods/sodium.jar").is_ok());
        assert!(safe_join(base, "../evil.sh").is_err());
        assert!(safe_join(base, "/etc/passwd").is_err());
        assert!(safe_join(base, r"..\..\Windows\System32\evil.dll").is_err());
        assert!(safe_join(base, "C:/Windows/evil.exe").is_err());
        assert!(safe_join(base, "mods/bad\0.jar").is_err());
    }

    #[test]
    fn exports_instance_to_valid_mrpack_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = LauncherPaths::new(tmp.path().to_path_buf());
        paths.ensure_all().unwrap();
        let mgr = InstanceManager::new(&paths);
        let inst = Instance::new(
            "Oxide Pack",
            "26.3",
            ModLoader::Oxide,
            Some("0.16.10".into()),
        );
        mgr.create(&inst).unwrap();
        std::fs::write(
            inst.content_dir(&paths, ContentKind::Mod)
                .join("sodium.jar"),
            b"fake-mod-bytes",
        )
        .unwrap();

        let out_mrpack = tmp.path().join("export.mrpack");
        export_instance_to_mrpack(&paths, &inst, &out_mrpack).unwrap();
        assert!(out_mrpack.exists());

        let f = std::fs::File::open(&out_mrpack).unwrap();
        let mut zip = zip::ZipArchive::new(f).unwrap();
        assert!(zip.by_name("modrinth.index.json").is_ok());
        assert!(zip.by_name("overrides/mods/sodium.jar").is_ok());
    }
}
