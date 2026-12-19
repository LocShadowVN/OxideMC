use crate::download::{
    Checksum, DownloadProgress, DownloadTask, download_batch_fast, download_file_fast,
};
use crate::instance::ModLoader;
use crate::paths::LauncherPaths;
use crate::{CoreError, CoreResult};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoaderLibrary {
    pub name: String,
    pub url: String,
    pub path: String,
    pub sha1: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoaderProfile {
    pub main_class: String,
    pub libraries: Vec<LoaderLibrary>,
    pub jvm_args: Vec<String>,
    pub game_args: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderEntry {
    loader: FabricLoaderMeta,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderMeta {
    version: String,
    #[serde(default)]
    stable: bool,
}

#[derive(Debug, Deserialize)]
struct FabricProfileJson {
    #[serde(rename = "mainClass")]
    main_class: String,
    #[serde(default)]
    libraries: Vec<FabricProfileLib>,
    #[serde(default)]
    arguments: Option<FabricArguments>,
}

#[derive(Debug, Deserialize)]
struct FabricProfileLib {
    name: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    sha1: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FabricArguments {
    #[serde(default)]
    jvm: Vec<serde_json::Value>,
    #[serde(default)]
    game: Vec<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct NeoForgeVersionsResp {
    versions: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct InstallerProfileJson {
    #[serde(default)]
    json: Option<String>,
    #[serde(default)]
    data: HashMap<String, InstallerDataEntry>,
    #[serde(default)]
    processors: Vec<InstallerProcessor>,
    #[serde(default)]
    libraries: Vec<InstallerLibrary>,
}

#[derive(Debug, Deserialize)]
struct InstallerDataEntry {
    #[serde(default)]
    client: String,
}

#[derive(Debug, Deserialize)]
struct InstallerProcessor {
    #[serde(default)]
    sides: Option<Vec<String>>,
    jar: String,
    #[serde(default)]
    classpath: Vec<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    outputs: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct InstallerVersionJson {
    #[serde(rename = "mainClass")]
    main_class: String,
    #[serde(default)]
    libraries: Vec<InstallerLibrary>,
    #[serde(default)]
    arguments: Option<FabricArguments>,
    #[serde(default, rename = "minecraftArguments")]
    minecraft_arguments: Option<String>,
}

#[derive(Debug, Deserialize)]
struct InstallerLibrary {
    name: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    downloads: Option<InstallerLibDownloads>,
}

#[derive(Debug, Deserialize)]
struct InstallerLibDownloads {
    #[serde(default)]
    artifact: Option<InstallerLibArtifact>,
}

#[derive(Debug, Deserialize)]
struct InstallerLibArtifact {
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    sha1: Option<String>,
    #[serde(default)]
    size: Option<u64>,
}

/// Convert a Maven coordinate `group:artifact:version[:classifier][@ext]` into a relative path.
pub fn maven_coord_to_path(coord: &str) -> CoreResult<String> {
    let (main_part, ext) = match coord.split_once('@') {
        Some((m, e)) => (m, e),
        None => (coord, "jar"),
    };
    let parts: Vec<&str> = main_part.split(':').collect();
    if parts.len() < 3 {
        return Err(CoreError::InvalidState(format!(
            "Invalid Maven coordinate: {coord}"
        )));
    }
    let group_path = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let filename = if parts.len() >= 4 {
        format!("{artifact}-{version}-{}.{ext}", parts[3])
    } else {
        format!("{artifact}-{version}.{ext}")
    };
    Ok(format!("{group_path}/{artifact}/{version}/{filename}"))
}

/// Compute the exact NeoForge Maven version prefix for a Minecraft release version.
///
/// NeoForge maps `1.Y` -> `Y.0.`, `1.Y.Z` -> `Y.Z.`, `YY.M` -> `YY.M.0.`, and `YY.M.P` -> `YY.M.P.`.
pub fn neoforge_version_prefix(mc_version: &str) -> String {
    let trimmed = mc_version.trim();
    if let Some(rest) = trimmed.strip_prefix("1.") {
        if rest.contains('.') {
            format!("{rest}.")
        } else {
            format!("{rest}.0.")
        }
    } else if !trimmed.contains('-') && trimmed.matches('.').count() == 1 {
        format!("{trimmed}.0.")
    } else {
        format!("{trimmed}.")
    }
}

/// Fetch available loader versions for a given Minecraft version.
pub async fn fetch_loader_versions(
    http: &Client,
    loader: ModLoader,
    mc_version: &str,
) -> CoreResult<Vec<String>> {
    match loader {
        ModLoader::Vanilla => Ok(Vec::new()),
        ModLoader::Oxide | ModLoader::Fabric => {
            let url = format!("https://meta.fabricmc.net/v2/versions/loader/{mc_version}");
            let entries: Vec<FabricLoaderEntry> = http
                .get(url)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let mut stable: Vec<String> = entries
                .iter()
                .filter(|e| e.loader.stable)
                .map(|e| e.loader.version.clone())
                .collect();
            if stable.is_empty() {
                stable = entries.into_iter().map(|e| e.loader.version).collect();
            }
            Ok(stable.into_iter().take(20).collect())
        }
        ModLoader::Quilt => {
            let url = format!("https://meta.quiltmc.org/v3/versions/loader/{mc_version}");
            let entries: Vec<FabricLoaderEntry> = http
                .get(url)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            Ok(entries
                .into_iter()
                .map(|e| e.loader.version)
                .take(20)
                .collect())
        }
        ModLoader::NeoForge => {
            let url =
                "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
            let resp: NeoForgeVersionsResp = http
                .get(url)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let prefix = neoforge_version_prefix(mc_version);
            let mut filtered: Vec<String> = resp
                .versions
                .iter()
                .filter(|v| v.starts_with(&prefix))
                .cloned()
                .collect();
            filtered.reverse();
            Ok(filtered.into_iter().take(20).collect())
        }
        ModLoader::Forge => {
            // Forge promotions slim index
            let url =
                "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
            let val: serde_json::Value = http
                .get(url)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let mut out = Vec::new();
            if let Some(promos) = val.get("promos").and_then(|p| p.as_object()) {
                for suffix in ["recommended", "latest"] {
                    let key = format!("{mc_version}-{suffix}");
                    if let Some(v) = promos.get(&key).and_then(|s| s.as_str())
                        && !out.iter().any(|x| x == v)
                    {
                        out.push(v.to_string());
                    }
                }
            }
            Ok(out)
        }
    }
}

/// Resolve and disk-cache a mod loader profile under `meta/loaders/` to eliminate network round-trips on launch.
pub async fn fetch_loader_profile_cached(
    http: &Client,
    paths: &LauncherPaths,
    loader: ModLoader,
    mc_version: &str,
    loader_version: Option<&str>,
    force_refresh: bool,
) -> CoreResult<Option<LoaderProfile>> {
    if loader == ModLoader::Vanilla {
        return Ok(None);
    }
    let cache_dir = paths.meta_dir().join("loaders");
    let loader_key = match loader {
        ModLoader::Oxide | ModLoader::Fabric => "fabric",
        ModLoader::Quilt => "quilt",
        ModLoader::NeoForge => "neoforge",
        ModLoader::Forge => "forge",
        ModLoader::Vanilla => "vanilla",
    };
    let ver_tag = loader_version
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("latest");
    let safe_name = format!("{loader_key}_{mc_version}_{ver_tag}.json")
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
    let cache_path = cache_dir.join(safe_name);

    // Pinned versions stay valid indefinitely; "latest" cache refreshes after 24h (with offline fallback)
    let is_fresh = if force_refresh || !cache_path.is_file() {
        false
    } else if ver_tag != "latest" {
        true
    } else {
        cache_path
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|mtime| SystemTime::now().duration_since(mtime).ok())
            .is_some_and(|age| age < Duration::from_secs(24 * 3600))
    };

    if is_fresh
        && let Ok(raw) = tokio::fs::read_to_string(&cache_path).await
        && let Ok(profile) = serde_json::from_str::<LoaderProfile>(&raw)
    {
        return Ok(Some(profile));
    }

    match fetch_loader_profile(http, loader, mc_version, loader_version).await {
        Ok(Some(profile)) => {
            if let Ok(json) = serde_json::to_string(&profile) {
                let _ = tokio::fs::create_dir_all(&cache_dir).await;
                let _ = tokio::fs::write(&cache_path, json).await;
            }
            Ok(Some(profile))
        }
        Ok(None) => Ok(None),
        Err(err) => {
            // Offline resilience: fall back to stale disk cache if network is unreachable
            if let Ok(raw) = tokio::fs::read_to_string(&cache_path).await
                && let Ok(profile) = serde_json::from_str::<LoaderProfile>(&raw)
            {
                tracing::warn!(
                    "Using cached {} loader profile for MC {} due to network error: {err}",
                    loader.display_name(),
                    mc_version
                );
                return Ok(Some(profile));
            }
            Err(err)
        }
    }
}

/// Resolve launch profile (extra libraries, mainClass, args) for Fabric or Quilt.
pub async fn fetch_loader_profile(
    http: &Client,
    loader: ModLoader,
    mc_version: &str,
    loader_version: Option<&str>,
) -> CoreResult<Option<LoaderProfile>> {
    match loader {
        ModLoader::Vanilla => Ok(None),
        ModLoader::Oxide | ModLoader::Fabric | ModLoader::Quilt => {
            let version = match loader_version {
                Some(v) if !v.trim().is_empty() => v.to_string(),
                _ => {
                    let versions = fetch_loader_versions(http, loader, mc_version).await?;
                    versions.into_iter().next().ok_or_else(|| {
                        CoreError::NotFound(format!(
                            "No {} version found for Minecraft {mc_version}",
                            loader.display_name()
                        ))
                    })?
                }
            };

            let (url, default_repo) = match loader {
                ModLoader::Oxide | ModLoader::Fabric => (
                    format!(
                        "https://meta.fabricmc.net/v2/versions/loader/{mc_version}/{version}/profile/json"
                    ),
                    "https://maven.fabricmc.net/",
                ),
                ModLoader::Quilt => (
                    format!(
                        "https://meta.quiltmc.org/v3/versions/loader/{mc_version}/{version}/profile/json"
                    ),
                    "https://maven.quiltmc.org/repository/release/",
                ),
                _ => unreachable!(),
            };

            let profile: FabricProfileJson = http
                .get(url)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let mut libraries = Vec::new();
            for lib in profile.libraries {
                let rel_path = maven_coord_to_path(&lib.name)?;
                let base_url = lib
                    .url
                    .as_deref()
                    .filter(|u| !u.is_empty())
                    .unwrap_or(default_repo);
                let full_url = if base_url.ends_with('/') {
                    format!("{base_url}{rel_path}")
                } else {
                    format!("{base_url}/{rel_path}")
                };
                libraries.push(LoaderLibrary {
                    name: lib.name,
                    url: full_url,
                    path: rel_path,
                    sha1: lib.sha1,
                });
            }

            let mut jvm_args = Vec::new();
            let mut game_args = Vec::new();
            let empty_vars = std::collections::HashMap::new();
            if let Some(args) = profile.arguments {
                for v in &args.jvm {
                    crate::minecraft::collect_argument_value(v, &empty_vars, &mut jvm_args);
                }
                for v in &args.game {
                    crate::minecraft::collect_argument_value(v, &empty_vars, &mut game_args);
                }
            }

            Ok(Some(LoaderProfile {
                main_class: profile.main_class,
                libraries,
                jvm_args,
                game_args,
            }))
        }
        ModLoader::NeoForge | ModLoader::Forge => Err(CoreError::InvalidState(format!(
            "{} profiles must be installed via install_forge_or_neoforge_profile.",
            loader.display_name()
        ))),
    }
}

fn installer_lib_to_loader_lib(
    lib: &InstallerLibrary,
    default_repo: &str,
) -> CoreResult<LoaderLibrary> {
    if let Some(art) = lib.downloads.as_ref().and_then(|d| d.artifact.as_ref()) {
        let rel_path = art
            .path
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or(maven_coord_to_path(&lib.name)?);
        return Ok(LoaderLibrary {
            name: lib.name.clone(),
            url: art.url.clone(),
            path: rel_path,
            sha1: art.sha1.clone().filter(|s| !s.is_empty()),
        });
    }
    let rel_path = maven_coord_to_path(&lib.name)?;
    let base = lib
        .url
        .as_deref()
        .filter(|u| !u.is_empty())
        .unwrap_or(default_repo);
    let url = if base.ends_with('/') {
        format!("{base}{rel_path}")
    } else {
        format!("{base}/{rel_path}")
    };
    Ok(LoaderLibrary {
        name: lib.name.clone(),
        url,
        path: rel_path,
        sha1: None,
    })
}

fn substitute_installer_token(
    raw: &str,
    data_vars: &HashMap<String, String>,
    libraries_dir: &Path,
) -> CoreResult<String> {
    let mut val = raw.to_string();
    // Replace all {KEY} data variables first
    for (k, v) in data_vars {
        let placeholder = format!("{{{k}}}");
        if val.contains(&placeholder) {
            val = val.replace(&placeholder, v);
        }
    }
    // Strip optional surrounding single quotes used for literal SHA strings
    if val.len() >= 2 && val.starts_with('\'') && val.ends_with('\'') {
        val = val[1..val.len() - 1].to_string();
    }
    // Resolve [group:artifact:version[:classifier][@ext]] Maven coordinates to local library paths
    if val.len() >= 2 && val.starts_with('[') && val.ends_with(']') {
        let coord = &val[1..val.len() - 1];
        let rel = maven_coord_to_path(coord)?;
        val = libraries_dir.join(rel).display().to_string();
    }
    Ok(val)
}

fn read_jar_main_class(jar_path: &Path) -> CoreResult<String> {
    let file = std::fs::File::open(jar_path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut manifest = zip.by_name("META-INF/MANIFEST.MF")?;
    let mut raw = String::new();
    manifest.read_to_string(&mut raw)?;
    // Unfold RFC 822 continuation lines (CRLF/LF followed by a single space)
    let unfolded = raw.replace("\r\n ", "").replace("\n ", "");
    for line in unfolded.lines() {
        if let Some(rest) = line.strip_prefix("Main-Class:") {
            let cls = rest.trim();
            if !cls.is_empty() {
                return Ok(cls.to_string());
            }
        }
    }
    Err(CoreError::InvalidState(format!(
        "Processor JAR {} has no Main-Class in META-INF/MANIFEST.MF",
        jar_path.display()
    )))
}

fn file_matches_sha1(path: &Path, expected: &str) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let digest = hex::encode(Sha1::digest(&bytes));
    digest.eq_ignore_ascii_case(expected.trim())
}

fn parse_installer_version_json(
    ver: InstallerVersionJson,
    default_repo: &str,
) -> CoreResult<LoaderProfile> {
    let mut libraries = Vec::with_capacity(ver.libraries.len());
    for lib in &ver.libraries {
        libraries.push(installer_lib_to_loader_lib(lib, default_repo)?);
    }
    let mut jvm_args = Vec::new();
    let mut game_args = Vec::new();
    let empty_vars = HashMap::new();
    if let Some(args) = ver.arguments {
        for v in &args.jvm {
            crate::minecraft::collect_argument_value(v, &empty_vars, &mut jvm_args);
        }
        for v in &args.game {
            crate::minecraft::collect_argument_value(v, &empty_vars, &mut game_args);
        }
    } else if let Some(legacy) = ver.minecraft_arguments {
        for tok in legacy.split_whitespace() {
            game_args.push(tok.to_string());
        }
    }
    Ok(LoaderProfile {
        main_class: ver.main_class,
        libraries,
        jvm_args,
        game_args,
    })
}

/// Download, execute headless processors (via managed Java), and disk-cache a Forge or NeoForge `LoaderProfile`.
#[allow(clippy::too_many_arguments)]
pub async fn install_forge_or_neoforge_profile(
    http: &Client,
    paths: &LauncherPaths,
    loader: ModLoader,
    mc_version: &str,
    loader_version: Option<&str>,
    java_bin: &Path,
    client_jar: &Path,
    concurrency: usize,
    force_refresh: bool,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<LoaderProfile> {
    let loader_key = match loader {
        ModLoader::NeoForge => "neoforge",
        ModLoader::Forge => "forge",
        _ => {
            return Err(CoreError::InvalidState(format!(
                "Expected Forge or NeoForge, got {}",
                loader.display_name()
            )));
        }
    };

    let resolved_ver = match loader_version.map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => v.to_string(),
        None => {
            let versions = fetch_loader_versions(http, loader, mc_version).await?;
            versions.into_iter().next().ok_or_else(|| {
                CoreError::NotFound(format!(
                    "No {} version found for Minecraft {mc_version}",
                    loader.display_name()
                ))
            })?
        }
    };

    let cache_dir = paths.meta_dir().join("loaders");
    let safe_name = format!("{loader_key}_{mc_version}_{resolved_ver}.json")
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
    let cache_path = cache_dir.join(safe_name);

    // Fast path: cached profile + all processor-generated (empty-URL) library JARs present on disk
    if !force_refresh
        && cache_path.is_file()
        && let Ok(raw) = tokio::fs::read_to_string(&cache_path).await
        && let Ok(profile) = serde_json::from_str::<LoaderProfile>(&raw)
    {
        let generated_ok = profile
            .libraries
            .iter()
            .filter(|l| l.url.is_empty())
            .all(|l| paths.libraries_dir().join(&l.path).is_file());
        if generated_ok {
            return Ok(profile);
        }
    }

    let (installer_url, default_repo, installer_filename) = match loader {
        ModLoader::NeoForge => (
            format!(
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/{resolved_ver}/neoforge-{resolved_ver}-installer.jar"
            ),
            "https://maven.neoforged.net/releases/",
            format!("neoforge-{resolved_ver}-installer.jar"),
        ),
        ModLoader::Forge => {
            let full_ver = if resolved_ver.starts_with(&format!("{mc_version}-")) {
                resolved_ver.clone()
            } else {
                format!("{mc_version}-{resolved_ver}")
            };
            (
                format!(
                    "https://maven.minecraftforge.net/net/minecraftforge/forge/{full_ver}/forge-{full_ver}-installer.jar"
                ),
                "https://maven.minecraftforge.net/",
                format!("forge-{full_ver}-installer.jar"),
            )
        }
        _ => unreachable!(),
    };

    let installers_dir = paths.cache_dir().join("installers");
    tokio::fs::create_dir_all(&installers_dir).await?;
    let installer_jar = installers_dir.join(&installer_filename);
    if let Some(tx) = &progress_tx {
        let _ = tx.send(DownloadProgress {
            completed_files: 0,
            total_files: 3,
            downloaded_bytes: 0,
            current_label: format!("Downloading {installer_filename}..."),
        });
    }
    let dl_task = DownloadTask {
        url: installer_url,
        dest: installer_jar.clone(),
        checksum: None,
        expected_size: None,
        label: installer_filename.clone(),
    };
    download_file_fast(http, &dl_task, None).await?;

    // Extract install_profile.json, version.json, bundled maven/ libraries, and data/ assets
    let extract_dir = installers_dir.join(format!("{loader_key}-{resolved_ver}-data"));
    let libs_dir = paths.libraries_dir();
    let installer_clone = installer_jar.clone();
    let extract_clone = extract_dir.clone();
    let libs_clone = libs_dir.clone();
    let (install_profile, version_json): (InstallerProfileJson, InstallerVersionJson) =
        tokio::task::spawn_blocking(
            move || -> CoreResult<(InstallerProfileJson, InstallerVersionJson)> {
                let file = std::fs::File::open(&installer_clone)?;
                let mut zip = zip::ZipArchive::new(file)?;
                let profile_raw = {
                    let mut e = zip.by_name("install_profile.json")?;
                    let mut s = String::new();
                    e.read_to_string(&mut s)?;
                    s
                };
                let prof: InstallerProfileJson = serde_json::from_str(&profile_raw)?;
                let ver_entry_name = prof
                    .json
                    .as_deref()
                    .unwrap_or("version.json")
                    .trim_start_matches('/')
                    .to_string();
                let ver_raw = {
                    let mut e = zip.by_name(&ver_entry_name)?;
                    let mut s = String::new();
                    e.read_to_string(&mut s)?;
                    s
                };
                let ver: InstallerVersionJson = serde_json::from_str(&ver_raw)?;

                // Extract bundled `maven/...` artifacts into libraries/ and `data/...` into extract_dir
                let mut total_written = 0u64;
                for i in 0..zip.len() {
                    let mut entry = zip.by_index(i)?;
                    if entry.is_dir() || crate::security::is_zip_symlink(entry.unix_mode()) {
                        continue;
                    }
                    let norm = entry.name().replace('\\', "/");
                    let out_path_opt = if let Some(rel) = norm.strip_prefix("maven/") {
                        Some(crate::modrinth::safe_join(&libs_clone, rel)?)
                    } else if let Some(rel) = norm.strip_prefix("data/") {
                        Some(crate::modrinth::safe_join(&extract_clone, rel)?)
                    } else {
                        None
                    };
                    if let Some(out_path) = out_path_opt {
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
                Ok((prof, ver))
            },
        )
        .await
        .map_err(|e| CoreError::InvalidState(format!("Reading installer JAR failed: {e}")))??;

    // Download all processor libraries & runtime libraries referenced with a download URL
    let mut dl_tasks: Vec<DownloadTask> = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();
    for lib in install_profile
        .libraries
        .iter()
        .chain(version_json.libraries.iter())
    {
        let loader_lib = installer_lib_to_loader_lib(lib, default_repo)?;
        if loader_lib.url.is_empty() || !seen_paths.insert(loader_lib.path.clone()) {
            continue;
        }
        let dest = libs_dir.join(&loader_lib.path);
        if dest.is_file() {
            continue;
        }
        let expected_size = lib
            .downloads
            .as_ref()
            .and_then(|d| d.artifact.as_ref())
            .and_then(|a| a.size);
        dl_tasks.push(DownloadTask {
            url: loader_lib.url,
            dest,
            checksum: loader_lib.sha1.map(Checksum::Sha1),
            expected_size,
            label: loader_lib.name,
        });
    }
    if !dl_tasks.is_empty() {
        download_batch_fast(http.clone(), dl_tasks, concurrency, progress_tx.clone()).await?;
    }

    // Build client-side installer variable table
    let mut data_vars: HashMap<String, String> = HashMap::new();
    data_vars.insert("SIDE".to_string(), "client".to_string());
    data_vars.insert(
        "MINECRAFT_JAR".to_string(),
        client_jar.display().to_string(),
    );
    data_vars.insert("MINECRAFT_VERSION".to_string(), mc_version.to_string());
    data_vars.insert("ROOT".to_string(), paths.root.display().to_string());
    data_vars.insert("INSTALLER".to_string(), installer_jar.display().to_string());
    data_vars.insert("LIBRARY_DIR".to_string(), libs_dir.display().to_string());

    for (key, entry) in &install_profile.data {
        let raw = entry.client.trim();
        if raw.is_empty() {
            continue;
        }
        let resolved = if let Some(rel) = raw.strip_prefix("/data/") {
            extract_dir.join(rel).display().to_string()
        } else if let Some(rel) = raw.strip_prefix('/') {
            extract_dir.join(rel).display().to_string()
        } else {
            substitute_installer_token(raw, &HashMap::new(), &libs_dir)?
        };
        data_vars.insert(key.clone(), resolved);
    }

    // Execute client-side Forge/NeoForge processors sequentially via managed Java
    let client_processors: Vec<&InstallerProcessor> = install_profile
        .processors
        .iter()
        .filter(|p| {
            p.sides
                .as_ref()
                .map(|s| s.iter().any(|side| side == "client"))
                .unwrap_or(true)
        })
        .collect();

    let cp_sep = if cfg!(windows) { ";" } else { ":" };
    for (idx, proc) in client_processors.iter().enumerate() {
        // Skip processor if all declared outputs already exist with matching SHA-1
        if !proc.outputs.is_empty() {
            let mut all_valid = true;
            for (out_k, expected_sha_raw) in &proc.outputs {
                let out_path_str = substitute_installer_token(out_k, &data_vars, &libs_dir)?;
                let expected_sha =
                    substitute_installer_token(expected_sha_raw, &data_vars, &libs_dir)?;
                let out_path = PathBuf::from(&out_path_str);
                if !out_path.is_file()
                    || (!expected_sha.is_empty() && !file_matches_sha1(&out_path, &expected_sha))
                {
                    all_valid = false;
                    break;
                }
            }
            if all_valid {
                continue;
            }
        }

        if let Some(tx) = &progress_tx {
            let _ = tx.send(DownloadProgress {
                completed_files: idx,
                total_files: client_processors.len().max(1),
                downloaded_bytes: 0,
                current_label: format!(
                    "Running {} installer processor ({}/{})...",
                    loader.display_name(),
                    idx + 1,
                    client_processors.len()
                ),
            });
        }

        let proc_jar_path = libs_dir.join(maven_coord_to_path(&proc.jar)?);
        if !proc_jar_path.is_file() {
            return Err(CoreError::NotFound(format!(
                "Missing {} processor JAR: {}",
                loader.display_name(),
                proc_jar_path.display()
            )));
        }
        let main_class = read_jar_main_class(&proc_jar_path)?;

        let mut cp_parts = vec![proc_jar_path.display().to_string()];
        for cp_coord in &proc.classpath {
            let cp_jar = libs_dir.join(maven_coord_to_path(cp_coord)?);
            cp_parts.push(cp_jar.display().to_string());
        }
        let proc_cp = cp_parts.join(cp_sep);

        let mut proc_args = Vec::with_capacity(proc.args.len());
        for a in &proc.args {
            let resolved = substitute_installer_token(a, &data_vars, &libs_dir)?;
            // Ensure parent directory exists for any output path inside libraries/
            if resolved.starts_with(&libs_dir.display().to_string())
                && let Some(parent) = Path::new(&resolved).parent()
            {
                let _ = std::fs::create_dir_all(parent);
            }
            proc_args.push(resolved);
        }

        let mut cmd = tokio::process::Command::new(java_bin);
        cmd.arg("-cp")
            .arg(&proc_cp)
            .arg(&main_class)
            .args(&proc_args)
            .current_dir(&paths.root);
        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let output = cmd.output().await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let tail: String = format!("{stderr}\n{stdout}")
                .lines()
                .rev()
                .take(8)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join(" | ");
            return Err(CoreError::InvalidState(format!(
                "{} installer processor '{}' failed (exit {:?}): {tail}",
                loader.display_name(),
                proc.jar,
                output.status.code()
            )));
        }
    }

    let profile = parse_installer_version_json(version_json, default_repo)?;
    if let Ok(json) = serde_json::to_string(&profile) {
        let _ = tokio::fs::create_dir_all(&cache_dir).await;
        let _ = tokio::fs::write(&cache_path, json).await;
    }
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_exact_neoforge_version_prefixes() {
        assert_eq!(neoforge_version_prefix("1.20.4"), "20.4.");
        assert_eq!(neoforge_version_prefix("1.21"), "21.0.");
        assert_eq!(neoforge_version_prefix("1.21.1"), "21.1.");
        assert_eq!(neoforge_version_prefix("1.21.11"), "21.11.");
        assert_eq!(neoforge_version_prefix("26.1"), "26.1.0.");
        assert_eq!(neoforge_version_prefix("26.1.2"), "26.1.2.");
        assert_eq!(neoforge_version_prefix("26.3"), "26.3.0.");
        assert_eq!(neoforge_version_prefix("26.4"), "26.4.0.");
        assert_eq!(neoforge_version_prefix("26.4.1"), "26.4.1.");
    }

    #[test]
    fn converts_maven_coordinates() {
        assert_eq!(
            maven_coord_to_path("net.fabricmc:fabric-loader:0.16.10").unwrap(),
            "net/fabricmc/fabric-loader/0.16.10/fabric-loader-0.16.10.jar"
        );
        assert_eq!(
            maven_coord_to_path("org.ow2.asm:asm-commons:9.7.1").unwrap(),
            "org/ow2/asm/asm-commons/9.7.1/asm-commons-9.7.1.jar"
        );
        assert_eq!(
            maven_coord_to_path("com.example:lib:1.0:natives-linux@zip").unwrap(),
            "com/example/lib/1.0/lib-1.0-natives-linux.zip"
        );
    }

    #[test]
    fn substitutes_forge_installer_placeholders_and_parses_version_json() {
        let libs = PathBuf::from("/tmp/oxide-libs");
        let mut vars = HashMap::new();
        vars.insert("MINECRAFT_JAR".to_string(), "/tmp/1.21.1.jar".to_string());
        vars.insert(
            "PATCHED".to_string(),
            "/tmp/oxide-libs/patched.jar".to_string(),
        );

        assert_eq!(
            substitute_installer_token("{MINECRAFT_JAR}", &vars, &libs).unwrap(),
            "/tmp/1.21.1.jar"
        );
        assert_eq!(
            substitute_installer_token("'abcdef1234'", &vars, &libs).unwrap(),
            "abcdef1234"
        );
        assert_eq!(
            PathBuf::from(
                substitute_installer_token(
                    "[net.neoforged:neoform:1.21.1:mappings@txt]",
                    &vars,
                    &libs
                )
                .unwrap()
            ),
            libs.join("net/neoforged/neoform/1.21.1/neoform-1.21.1-mappings.txt")
        );

        let ver: InstallerVersionJson = serde_json::from_str(
            r#"{
                "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
                "libraries": [
                    {
                        "name": "net.neoforged:neoforge:21.1.80:universal",
                        "downloads": {
                            "artifact": {
                                "path": "net/neoforged/neoforge/21.1.80/neoforge-21.1.80-universal.jar",
                                "url": "https://maven.neoforged.net/releases/net/neoforged/neoforge/21.1.80/neoforge-21.1.80-universal.jar",
                                "sha1": "0123456789abcdef"
                            }
                        }
                    }
                ],
                "arguments": {
                    "jvm": ["-DlibraryDirectory=${library_directory}"],
                    "game": ["--fml.neoForgeVersion", "21.1.80"]
                }
            }"#,
        )
        .unwrap();
        let prof =
            parse_installer_version_json(ver, "https://maven.neoforged.net/releases/").unwrap();
        assert_eq!(
            prof.main_class,
            "cpw.mods.bootstraplauncher.BootstrapLauncher"
        );
        assert_eq!(prof.libraries.len(), 1);
        assert_eq!(
            prof.jvm_args,
            vec!["-DlibraryDirectory=${library_directory}"]
        );
        assert_eq!(prof.game_args, vec!["--fml.neoForgeVersion", "21.1.80"]);
    }
}
