use crate::auth::Account;
use crate::config::LauncherConfig;
use crate::download::{
    Checksum, DownloadProgress, DownloadTask, download_batch, download_batch_fast, download_file,
    download_file_fast,
};
use crate::instance::Instance;
use crate::java::{
    discover_java_runtimes, install_adoptium_jre, required_java_major, select_best_java,
};
use crate::loaders::{
    fetch_loader_profile_cached, install_forge_or_neoforge_profile, maven_coord_to_path,
};
use crate::paths::LauncherPaths;
use crate::{APP_NAME, APP_VERSION, CoreError, CoreResult};
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest as Sha2Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionManifest {
    pub latest: LatestVersions,
    pub versions: Vec<VersionSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionSummary {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
    pub url: String,
    #[serde(rename = "releaseTime", default)]
    pub release_time: String,
    #[serde(default)]
    pub sha1: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionDetails {
    pub id: String,
    #[serde(rename = "mainClass")]
    pub main_class: String,
    #[serde(rename = "assetIndex")]
    pub asset_index: AssetIndexRef,
    pub assets: String,
    pub downloads: VersionDownloads,
    pub libraries: Vec<LibraryEntry>,
    #[serde(default)]
    pub arguments: Option<VersionArguments>,
    #[serde(rename = "minecraftArguments", default)]
    pub minecraft_arguments: Option<String>,
    #[serde(rename = "javaVersion", default)]
    pub java_version: Option<JavaVersionRef>,
    #[serde(rename = "type", default)]
    pub version_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JavaVersionRef {
    #[serde(rename = "majorVersion")]
    pub major_version: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndexRef {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionDownloads {
    pub client: ArtifactDownload,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactDownload {
    #[serde(default)]
    pub path: Option<String>,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LibraryEntry {
    pub name: String,
    #[serde(default)]
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub rules: Option<Vec<OsRule>>,
    #[serde(default)]
    pub natives: Option<HashMap<String, String>>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LibraryDownloads {
    #[serde(default)]
    pub artifact: Option<ArtifactDownload>,
    #[serde(default)]
    pub classifiers: Option<HashMap<String, ArtifactDownload>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OsRule {
    pub action: String,
    #[serde(default)]
    pub os: Option<OsMatch>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OsMatch {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionArguments {
    #[serde(default)]
    pub game: Vec<serde_json::Value>,
    #[serde(default)]
    pub jvm: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
struct AssetIndexFile {
    objects: HashMap<String, AssetObject>,
}

#[derive(Debug, Clone, Deserialize)]
struct AssetObject {
    hash: String,
    size: u64,
}

#[derive(Debug, Clone)]
pub struct LaunchSpec {
    pub java_bin: PathBuf,
    pub java_major: u32,
    pub working_dir: PathBuf,
    pub jvm_args: Vec<String>,
    pub main_class: String,
    pub game_args: Vec<String>,
    pub env_vars: HashMap<String, String>,
    pub wrapper_bin: Option<String>,
    pub prepare_summary: String,
}

impl LaunchSpec {
    pub fn full_args(&self) -> Vec<String> {
        let mut all = self.jvm_args.clone();
        all.push(self.main_class.clone());
        all.extend(self.game_args.clone());
        all
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
    System,
}

#[derive(Debug, Clone)]
pub struct GameLogEntry {
    pub timestamp: DateTime<Utc>,
    pub level: LogLevel,
    pub source: String,
    pub message: String,
}

impl GameLogEntry {
    pub fn classify(source: impl Into<String>, message: String, is_stderr: bool) -> Self {
        let message = crate::security::redact_sensitive_text(
            &message.replace('\t', "    ").replace('\r', ""),
        );
        let trimmed = message.trim_start();
        if trimmed.is_empty() {
            return Self {
                timestamp: Utc::now(),
                level: LogLevel::Info,
                source: source.into(),
                message,
            };
        }
        let upper = message.to_ascii_uppercase();

        // 1. Known benign noise (JVM AOT/Unsafe warnings, Linux GTK/Mesa/X11 Compose warnings, Offline Mojang/Realms 401)
        let is_jvm_aot_warn = upper.contains("[WARNING][AOT]")
            || upper.contains("[WARNING][CDS]")
            || (upper.contains("SKIPPING ") && upper.contains("SIGNED JAR"));
        let is_jvm_aot_info = upper.contains("[INFO][AOT]")
            || upper.contains("[INFO][CDS]")
            || upper.starts_with("ATTENTION:");
        let is_driver_or_gtk_warn = upper.contains("GTK-WARNING")
            || upper.contains("MESA-INTEL: WARNING:")
            || upper.contains("MESA: WARNING:")
            || (upper.contains("XKBCOMMON: ERROR:") && upper.contains("/COMPOSE:"));
        let is_jvm_deprecation_warn = upper.starts_with("WARNING:")
            || upper.contains("SUN.MISC.UNSAFE")
            || upper.contains("TERMINALLY DEPRECATED METHOD");
        let is_offline_auth_probe = upper.contains("FAILED TO FETCH USER PROPERTIES")
            || (upper.contains("INVALIDCREDENTIALSEXCEPTION") && upper.contains("401"))
            || upper.contains("PATH=/PLAYER/ATTRIBUTES")
            || upper.contains("FAILED TO FETCH REALMS")
            || upper.contains("COULDN'T CONNECT TO REALMS")
            || upper.contains("REALMSSERVICEEXCEPTION")
            || upper.contains("MINECRAFTCLIENTHTTPEXCEPTION")
            || upper.contains("AUTHLIB.EXCEPTIONS.")
            || upper.contains("COM.MOJANG.AUTHLIB.")
            || upper.contains("COM.MOJANG.REALMSCLIENT.")
            || upper.contains("FAILED TO PARSE INTO SIGNEDJWT");
        let is_mod_tree_line = trimmed.starts_with("|-- ") || trimmed.starts_with("\\-- ");

        let level = if is_jvm_aot_info || is_mod_tree_line {
            LogLevel::Info
        } else if is_jvm_aot_warn
            || is_driver_or_gtk_warn
            || is_jvm_deprecation_warn
            || is_offline_auth_probe
        {
            LogLevel::Warn
        } else if upper.contains("/ERROR]")
            || upper.contains("[ERROR")
            || upper.contains("[ERROR][")
            || upper.contains("~~ERROR~~")
            || upper.contains("/FATAL]")
            || upper.contains("MINECRAFT HAS CRASHED")
            || upper.contains("EXCEPTION IN THREAD")
            || upper.contains("A FATAL ERROR HAS BEEN DETECTED")
        {
            LogLevel::Error
        } else if upper.contains("/WARN]") || upper.contains("[WARN") {
            LogLevel::Warn
        } else if upper.contains("/INFO]") || upper.contains("[INFO]") {
            LogLevel::Info
        } else if is_stderr {
            // Stack trace continuation lines for offline 401 or generic stderr
            if upper.contains("AUTHLIB.EXCEPTIONS.")
                || upper.contains("MINECRAFTCLIENTHTTPEXCEPTION")
            {
                LogLevel::Warn
            } else {
                LogLevel::Error
            }
        } else if upper.contains("EXCEPTION:") || upper.contains("CAUSED BY:") {
            LogLevel::Error
        } else {
            LogLevel::Info
        };
        Self {
            timestamp: Utc::now(),
            level,
            source: source.into(),
            message,
        }
    }

    pub fn system(message: impl Into<String>) -> Self {
        Self {
            timestamp: Utc::now(),
            level: LogLevel::System,
            source: "OxideMC".to_string(),
            message: message.into(),
        }
    }
}

pub fn current_mojang_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

pub fn current_mojang_arch() -> &'static str {
    if cfg!(target_arch = "x86") {
        "x86"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    }
}

fn normalize_arch(raw: &str) -> &str {
    match raw.to_ascii_lowercase().as_str() {
        "x86_64" | "amd64" | "x64" => "x86_64",
        "arm64" | "aarch64" => "arm64",
        "x86" | "i386" | "i686" => "x86",
        _ => raw,
    }
}

pub fn rules_allow(rules: Option<&[OsRule]>) -> bool {
    let Some(rules) = rules else {
        return true;
    };
    if rules.is_empty() {
        return true;
    }
    let os = current_mojang_os();
    let arch = current_mojang_arch();
    let mut allowed = false;

    for rule in rules {
        // Feature-gated rules (e.g. is_demo_user, has_custom_resolution) are skipped unless matched
        if rule.features.is_some() {
            continue;
        }
        let matches = match &rule.os {
            None => true,
            Some(os_match) => {
                let name_ok = os_match
                    .name
                    .as_deref()
                    .map(|n| {
                        let lower = n.to_ascii_lowercase();
                        if lower == os {
                            true
                        } else if let Some(base) = lower.strip_suffix("-arm64") {
                            base == os && arch == "arm64"
                        } else if let Some(base) = lower.strip_suffix("-x86_64") {
                            base == os && arch == "x86_64"
                        } else {
                            false
                        }
                    })
                    .unwrap_or(true);
                let arch_ok = os_match
                    .arch
                    .as_deref()
                    .map(|a| normalize_arch(a).eq_ignore_ascii_case(arch))
                    .unwrap_or(true);
                name_ok && arch_ok
            }
        };
        if matches {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

/// Fetch Mojang version manifest v2 (with local cache fallback).
pub async fn fetch_version_manifest(
    http: &Client,
    paths: &LauncherPaths,
    force_refresh: bool,
) -> CoreResult<VersionManifest> {
    let cache_path = paths.meta_dir().join("version_manifest_v2.json");
    if !force_refresh
        && cache_path.exists()
        && let Ok(raw) = tokio::fs::read_to_string(&cache_path).await
        && let Ok(parsed) = serde_json::from_str::<VersionManifest>(&raw)
    {
        return Ok(parsed);
    }

    match http.get(VERSION_MANIFEST_URL).send().await {
        Ok(resp) if resp.status().is_success() => {
            let text = resp.text().await?;
            let manifest: VersionManifest = serde_json::from_str(&text)?;
            let _ = tokio::fs::create_dir_all(paths.meta_dir()).await;
            let _ = tokio::fs::write(&cache_path, text).await;
            Ok(manifest)
        }
        Ok(resp) => {
            if cache_path.exists() {
                let raw = tokio::fs::read_to_string(&cache_path).await?;
                return Ok(serde_json::from_str(&raw)?);
            }
            Err(CoreError::Api(format!(
                "Mojang manifest error: {}",
                resp.status()
            )))
        }
        Err(e) => {
            if cache_path.exists() {
                let raw = tokio::fs::read_to_string(&cache_path).await?;
                return Ok(serde_json::from_str(&raw)?);
            }
            Err(CoreError::Http(e))
        }
    }
}

/// Fetch or load cached version details JSON for a specific Minecraft version.
pub async fn fetch_version_details(
    http: &Client,
    paths: &LauncherPaths,
    mc_version: &str,
) -> CoreResult<VersionDetails> {
    let ver_dir = paths.versions_dir().join(mc_version);
    let json_path = ver_dir.join(format!("{mc_version}.json"));

    if json_path.exists() {
        let raw = tokio::fs::read_to_string(&json_path).await?;
        if let Ok(details) = serde_json::from_str::<VersionDetails>(&raw) {
            return Ok(details);
        }
    }

    let manifest = fetch_version_manifest(http, paths, false).await?;
    let summary = manifest
        .versions
        .into_iter()
        .find(|v| v.id == mc_version)
        .ok_or_else(|| {
            CoreError::NotFound(format!(
                "Minecraft version '{mc_version}' not found in Mojang manifest"
            ))
        })?;

    let text = http
        .get(&summary.url)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let details: VersionDetails = serde_json::from_str(&text)?;
    tokio::fs::create_dir_all(&ver_dir).await?;
    tokio::fs::write(&json_path, text).await?;
    Ok(details)
}

/// Prepare all game files (client JAR, libraries, loader libraries, natives, assets, Java) and build a `LaunchSpec`.
/// Uses fast size/fingerprint checks on already-cached files for rapid startup.
pub async fn prepare_launch(
    http: &Client,
    paths: &LauncherPaths,
    config: &LauncherConfig,
    instance: &Instance,
    account: &Account,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<LaunchSpec> {
    prepare_launch_inner(http, paths, config, instance, account, progress_tx, false).await
}

async fn prepare_launch_inner(
    http: &Client,
    paths: &LauncherPaths,
    config: &LauncherConfig,
    instance: &Instance,
    account: &Account,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
    verify_strict: bool,
) -> CoreResult<LaunchSpec> {
    let t_total = std::time::Instant::now();
    let send_stage = |step: usize, label: &str| {
        if let Some(tx) = &progress_tx {
            let _ = tx.send(DownloadProgress {
                completed_files: step,
                total_files: 5,
                downloaded_bytes: 0,
                current_label: format!("[{step}/5] {label}"),
            });
        }
    };

    let t_meta = std::time::Instant::now();
    send_stage(
        1,
        &format!("Loading Minecraft {} metadata...", instance.mc_version),
    );
    let details = fetch_version_details(http, paths, &instance.mc_version).await?;
    let meta_ms = t_meta.elapsed().as_millis();

    // 1. Resolve Java Runtime first so headless Forge/NeoForge installer processors can run if needed
    let t_java = std::time::Instant::now();
    let required_major = required_java_major(
        &instance.mc_version,
        details.java_version.as_ref().map(|j| j.major_version),
    );
    send_stage(2, &format!("Checking Java {required_major} runtime..."));
    let (java_bin, java_major) = resolve_java_for_launch(
        http,
        paths,
        config,
        instance,
        required_major,
        progress_tx.clone(),
    )
    .await?;
    let java_ms = t_java.elapsed().as_millis();

    // Client JAR path (downloaded early for Forge/NeoForge processor patching, or with libraries below)
    let client_jar = paths
        .versions_dir()
        .join(&details.id)
        .join(format!("{}.jar", details.id));
    let client_task = DownloadTask {
        url: details.downloads.client.url.clone(),
        dest: client_jar.clone(),
        checksum: Some(Checksum::Sha1(details.downloads.client.sha1.clone())),
        expected_size: Some(details.downloads.client.size),
        label: format!("minecraft-{}.jar", details.id),
    };

    // 2. Resolve Mod Loader profile (disk-cached Fabric / Quilt / NeoForge / Forge)
    let t_loader = std::time::Instant::now();
    let loader_profile = match instance.loader {
        crate::instance::ModLoader::Vanilla => None,
        crate::instance::ModLoader::NeoForge | crate::instance::ModLoader::Forge => {
            if !client_jar.is_file() || verify_strict {
                download_file_fast(http, &client_task, None).await?;
            }
            send_stage(
                2,
                &format!("Preparing {} loader...", instance.loader.display_name()),
            );
            Some(
                install_forge_or_neoforge_profile(
                    http,
                    paths,
                    instance.loader,
                    &instance.mc_version,
                    instance.loader_version.as_deref(),
                    &java_bin,
                    &client_jar,
                    config.download_concurrency,
                    verify_strict,
                    progress_tx.clone(),
                )
                .await?,
            )
        }
        _ => {
            send_stage(
                1,
                &format!("Loading {} profile...", instance.loader.display_name()),
            );
            fetch_loader_profile_cached(
                http,
                paths,
                instance.loader,
                &instance.mc_version,
                instance.loader_version.as_deref(),
                verify_strict,
            )
            .await?
        }
    };
    let loader_ms = t_loader.elapsed().as_millis();

    // 3. Collect downloads: client JAR + libraries + natives + loader libraries
    let mut tasks: Vec<DownloadTask> = Vec::new();
    let mut classpath_entries: Vec<(String, PathBuf)> = Vec::new();
    let mut native_jars: Vec<PathBuf> = Vec::new();
    let mut modern_native_jars: Vec<PathBuf> = Vec::new();

    // Client JAR
    tasks.push(client_task);

    // Loader libraries FIRST so they take precedence on classpath (e.g. newer ASM/loader)
    let mut seen_artifacts: HashSet<String> = HashSet::new();
    if let Some(profile) = &loader_profile {
        for lib in &profile.libraries {
            if !native_classifier_matches_host(&lib.name) {
                continue;
            }
            let key = maven_dedup_key(&lib.name);
            let dest = paths.libraries_dir().join(&lib.path);
            if !lib.url.is_empty() {
                tasks.push(DownloadTask {
                    url: lib.url.clone(),
                    dest: dest.clone(),
                    checksum: lib.sha1.clone().map(Checksum::Sha1),
                    expected_size: None,
                    label: lib.name.clone(),
                });
            }
            if seen_artifacts.insert(key) {
                classpath_entries.push((lib.name.clone(), dest));
            }
        }
    }

    // Vanilla libraries + modern classifier natives (1.19–26.x) + legacy native classifiers (<=1.18.2)
    let os_name = current_mojang_os();
    for lib in &details.libraries {
        if !rules_allow(lib.rules.as_deref()) || !native_classifier_matches_host(&lib.name) {
            continue;
        }
        let key = maven_dedup_key(&lib.name);
        let is_modern_native =
            maven_classifier(&lib.name).is_some_and(|c| c.starts_with("natives-"));

        if let Some(downloads) = &lib.downloads {
            if let Some(art) = &downloads.artifact {
                let rel = art
                    .path
                    .clone()
                    .unwrap_or_else(|| maven_coord_to_path(&lib.name).unwrap_or_default());
                if !rel.is_empty() {
                    let dest = paths.libraries_dir().join(&rel);
                    tasks.push(DownloadTask {
                        url: art.url.clone(),
                        dest: dest.clone(),
                        checksum: Some(Checksum::Sha1(art.sha1.clone())),
                        expected_size: Some(art.size),
                        label: lib.name.clone(),
                    });
                    if is_modern_native {
                        modern_native_jars.push(dest.clone());
                    }
                    if seen_artifacts.insert(key.clone()) {
                        classpath_entries.push((lib.name.clone(), dest));
                    }
                }
            }

            if let (Some(natives_map), Some(classifiers)) = (&lib.natives, &downloads.classifiers)
                && let Some(classifier_key) = natives_map.get(os_name)
            {
                let resolved_key = classifier_key.replace(
                    "${arch}",
                    if cfg!(target_pointer_width = "64") {
                        "64"
                    } else {
                        "32"
                    },
                );
                if let Some(native_art) = classifiers.get(&resolved_key) {
                    let rel = native_art
                        .path
                        .clone()
                        .unwrap_or_else(|| format!("natives/{resolved_key}.jar"));
                    let dest = paths.libraries_dir().join(&rel);
                    tasks.push(DownloadTask {
                        url: native_art.url.clone(),
                        dest: dest.clone(),
                        checksum: Some(Checksum::Sha1(native_art.sha1.clone())),
                        expected_size: Some(native_art.size),
                        label: format!("native: {}", lib.name),
                    });
                    native_jars.push(dest);
                }
            }
        } else if let Ok(rel) = maven_coord_to_path(&lib.name) {
            let base = lib
                .url
                .as_deref()
                .unwrap_or("https://libraries.minecraft.net/");
            let full_url = if base.ends_with('/') {
                format!("{base}{rel}")
            } else {
                format!("{base}/{rel}")
            };
            let dest = paths.libraries_dir().join(&rel);
            tasks.push(DownloadTask {
                url: full_url,
                dest: dest.clone(),
                checksum: None,
                expected_size: None,
                label: lib.name.clone(),
            });
            if is_modern_native {
                modern_native_jars.push(dest.clone());
            }
            if seen_artifacts.insert(key) {
                classpath_entries.push((lib.name.clone(), dest));
            }
        }
    }

    classpath_entries.push(("client".to_string(), client_jar));

    // Download libraries & client JAR concurrently (fast size check on normal launch, strict SHA-1 on repair)
    let t_libs = std::time::Instant::now();
    send_stage(3, "Verifying libraries & Minecraft client...");
    if verify_strict {
        download_batch(
            http.clone(),
            tasks,
            config.download_concurrency,
            progress_tx.clone(),
        )
        .await?;
    } else {
        download_batch_fast(
            http.clone(),
            tasks,
            config.download_concurrency,
            progress_tx.clone(),
        )
        .await?;
    }
    let libs_ms = t_libs.elapsed().as_millis();

    // 4. Download asset index & assets (fast verified stamp skips 4000 stat() calls on warm launches)
    let t_assets = std::time::Instant::now();
    send_stage(4, "Verifying game assets...");
    let index_path = paths
        .assets_dir()
        .join("indexes")
        .join(format!("{}.json", details.asset_index.id));
    let asset_stamp_path = paths
        .assets_dir()
        .join("indexes")
        .join(format!("{}.verified", details.asset_index.id));
    let index_task = DownloadTask {
        url: details.asset_index.url.clone(),
        dest: index_path.clone(),
        checksum: Some(Checksum::Sha1(details.asset_index.sha1.clone())),
        expected_size: Some(details.asset_index.size),
        label: format!("asset-index-{}.json", details.asset_index.id),
    };
    if verify_strict {
        download_file(http, &index_task, None).await?;
    } else {
        download_file_fast(http, &index_task, None).await?;
    }

    let expected_stamp = format!("{}:{}", details.asset_index.sha1, details.asset_index.size);
    let assets_already_verified = !verify_strict
        && std::fs::read_to_string(&asset_stamp_path)
            .map(|s| s.trim() == expected_stamp)
            .unwrap_or(false);

    if !assets_already_verified {
        let index_raw = tokio::fs::read_to_string(&index_path).await?;
        let asset_index: AssetIndexFile = serde_json::from_str(&index_raw)?;
        let assets_objects = paths.assets_dir().join("objects");
        let asset_tasks = tokio::task::spawn_blocking(move || {
            let mut missing = Vec::new();
            for (name, obj) in asset_index.objects {
                if obj.hash.len() < 2 {
                    continue;
                }
                let prefix = &obj.hash[..2];
                let dest = assets_objects.join(prefix).join(&obj.hash);
                if !verify_strict && dest.is_file() {
                    continue;
                }
                missing.push(DownloadTask {
                    url: format!(
                        "https://resources.download.minecraft.net/{prefix}/{}",
                        obj.hash
                    ),
                    dest,
                    checksum: Some(Checksum::Sha1(obj.hash)),
                    expected_size: Some(obj.size),
                    label: format!("asset: {name}"),
                });
            }
            missing
        })
        .await
        .map_err(|e| CoreError::InvalidState(format!("Asset scan failed: {e}")))?;

        if !asset_tasks.is_empty() {
            if verify_strict {
                download_batch(
                    http.clone(),
                    asset_tasks,
                    config.download_concurrency,
                    progress_tx.clone(),
                )
                .await?;
            } else {
                download_batch_fast(
                    http.clone(),
                    asset_tasks,
                    config.download_concurrency,
                    progress_tx.clone(),
                )
                .await?;
            }
        }
        let _ = tokio::fs::write(&asset_stamp_path, &expected_stamp).await;
    }
    let assets_ms = t_assets.elapsed().as_millis();

    // 5. Extract native libraries into instance/natives (fingerprinted to skip redundant 20MB unzip on repeat launches)
    let t_natives = std::time::Instant::now();
    let game_dir = instance.game_dir(paths);
    let natives_dir = game_dir.join("natives");
    tokio::fs::create_dir_all(&natives_dir).await?;
    if !native_jars.is_empty() || !modern_native_jars.is_empty() {
        let fp_path = natives_dir.join(".extracted.fp");
        let natives_fp = compute_natives_fingerprint(&native_jars, &modern_native_jars);
        let natives_up_to_date = !verify_strict
            && std::fs::read_to_string(&fp_path)
                .map(|s| s.trim() == natives_fp)
                .unwrap_or(false)
            && dir_has_shared_native_libs(&natives_dir);

        if !natives_up_to_date {
            send_stage(5, "Extracting native libraries...");
            let natives_dir_clone = natives_dir.clone();
            tokio::task::spawn_blocking(move || -> CoreResult<()> {
                for jar in native_jars {
                    extract_natives_jar(&jar, &natives_dir_clone)?;
                }
                for jar in modern_native_jars {
                    extract_modern_natives_jar(&jar, &natives_dir_clone)?;
                }
                Ok(())
            })
            .await
            .map_err(|e| CoreError::InvalidState(format!("Natives extract failed: {e}")))??;
            let _ = tokio::fs::write(&fp_path, &natives_fp).await;
        }
    }
    let natives_ms = t_natives.elapsed().as_millis();
    send_stage(5, "Starting Minecraft...");

    // 6. Build JVM and Game arguments
    let cp_sep = if cfg!(windows) { ";" } else { ":" };
    let classpath = classpath_entries
        .iter()
        .map(|(_, p)| p.display().to_string())
        .collect::<Vec<_>>()
        .join(cp_sep);

    let vars = build_arg_variables(
        paths,
        &game_dir,
        &natives_dir,
        &classpath,
        &details,
        account,
    );

    let min_ram = instance.min_ram_mb.unwrap_or(config.default_min_ram_mb);
    let max_ram = instance
        .max_ram_mb
        .unwrap_or(config.default_max_ram_mb)
        .max(min_ram);

    let mut jvm_args = vec![format!("-Xms{min_ram}M"), format!("-Xmx{max_ram}M")];

    let extra_jvm = instance
        .jvm_args
        .as_deref()
        .unwrap_or(config.default_jvm_args.as_str());
    for token in extra_jvm.split_whitespace() {
        jvm_args.push(token.to_string());
    }

    if let Some(args) = &details.arguments {
        for raw_arg in &args.jvm {
            collect_argument_value(raw_arg, &vars, &mut jvm_args);
        }
    } else {
        jvm_args.push(format!("-Djava.library.path={}", natives_dir.display()));
        jvm_args.push("-cp".to_string());
        jvm_args.push(classpath.clone());
    }

    if let Some(profile) = &loader_profile {
        for a in &profile.jvm_args {
            jvm_args.push(substitute_vars(a, &vars));
        }
    }

    // Ensure critical native & macOS flags are always present
    if !jvm_args
        .iter()
        .any(|a| a.starts_with("-Djava.library.path="))
    {
        jvm_args.push(format!("-Djava.library.path={}", natives_dir.display()));
    }
    if !jvm_args
        .iter()
        .any(|a| a.starts_with("-Dorg.lwjgl.system.SharedLibraryExtractPath="))
    {
        jvm_args.push(format!(
            "-Dorg.lwjgl.system.SharedLibraryExtractPath={}",
            natives_dir.display()
        ));
    }
    #[cfg(target_os = "macos")]
    if !jvm_args.iter().any(|a| a == "-XstartOnFirstThread") {
        jvm_args.push("-XstartOnFirstThread".to_string());
    }

    // Ensure -cp is present if manifest omitted it
    if !jvm_args.iter().any(|a| a == "-cp" || a == "-classpath") {
        jvm_args.push("-cp".to_string());
        jvm_args.push(classpath);
    }

    let mut game_args = Vec::new();
    if let Some(args) = &details.arguments {
        for raw_arg in &args.game {
            collect_argument_value(raw_arg, &vars, &mut game_args);
        }
    } else if let Some(legacy) = &details.minecraft_arguments {
        for token in legacy.split_whitespace() {
            game_args.push(substitute_vars(token, &vars));
        }
    }

    if let Some(profile) = &loader_profile {
        for a in &profile.game_args {
            game_args.push(substitute_vars(a, &vars));
        }
    }

    // Apply optional custom game window dimensions / fullscreen from instance settings
    if let (Some(w), Some(h)) = (instance.window_width, instance.window_height)
        && w >= 320
        && h >= 240
    {
        game_args.push("--width".to_string());
        game_args.push(w.to_string());
        game_args.push("--height".to_string());
        game_args.push(h.to_string());
    }
    if instance.fullscreen && !game_args.iter().any(|a| a == "--fullscreen") {
        game_args.push("--fullscreen".to_string());
    }

    let main_class = loader_profile
        .as_ref()
        .map(|p| p.main_class.clone())
        .unwrap_or(details.main_class);

    let total_ms = t_total.elapsed().as_millis();
    let prepare_summary = format!(
        "Prepare {:.2}s (meta {}ms, loader {}ms, java {}ms, libs {}ms, assets {}ms, natives {}ms)",
        total_ms as f64 / 1000.0,
        meta_ms,
        loader_ms,
        java_ms,
        libs_ms,
        assets_ms,
        natives_ms
    );

    Ok(LaunchSpec {
        java_bin,
        java_major,
        working_dir: game_dir,
        jvm_args,
        main_class,
        game_args,
        env_vars: HashMap::new(),
        wrapper_bin: None,
        prepare_summary,
    })
}

async fn resolve_java_for_launch(
    http: &Client,
    paths: &LauncherPaths,
    config: &LauncherConfig,
    instance: &Instance,
    required_major: u32,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<(PathBuf, u32)> {
    if let Some(p) = &instance.java_path
        && p.exists()
    {
        let p_owned = p.clone();
        let major = tokio::task::spawn_blocking(move || {
            crate::java::probe_java_version(&p_owned)
                .map(|(m, _)| m)
                .unwrap_or(required_major)
        })
        .await
        .unwrap_or(required_major);
        return Ok((p.clone(), major));
    }
    if let Some(p) = &config.custom_java_path
        && p.exists()
    {
        let p_owned = p.clone();
        let major = tokio::task::spawn_blocking(move || {
            crate::java::probe_java_version(&p_owned)
                .map(|(m, _)| m)
                .unwrap_or(required_major)
        })
        .await
        .unwrap_or(required_major);
        return Ok((p.clone(), major));
    }
    // O(1) fast path 1: check launcher-managed portable Temurin matching `required_major` directly
    // without spawning `java -version` across every JVM on the host OS.
    let managed_dir = paths
        .runtimes_dir()
        .join(format!("temurin-{required_major}"));
    if let Some(fast_bin) = crate::java::find_java_bin_under(&managed_dir) {
        return Ok((fast_bin, required_major));
    }
    // O(1) fast path 2: reuse cached resolved system Java path for `required_major` (avoids spawning
    // `java.exe -version` across Program Files & Windows Defender scans on every launch).
    let java_cache_path = paths.meta_dir().join("java_resolved.json");
    if let Ok(raw) = std::fs::read_to_string(&java_cache_path)
        && let Ok(map) = serde_json::from_str::<HashMap<String, (PathBuf, u32)>>(&raw)
        && let Some((cached_bin, cached_major)) = map.get(&required_major.to_string())
        && cached_bin.is_file()
    {
        return Ok((cached_bin.clone(), *cached_major));
    }
    let runtimes_dir = paths.runtimes_dir();
    let discovered = tokio::task::spawn_blocking(move || discover_java_runtimes(&runtimes_dir))
        .await
        .unwrap_or_default();
    if let Some(best) = select_best_java(&discovered, required_major) {
        let mut map = std::fs::read_to_string(&java_cache_path)
            .ok()
            .and_then(|s| serde_json::from_str::<HashMap<String, (PathBuf, u32)>>(&s).ok())
            .unwrap_or_default();
        map.insert(
            required_major.to_string(),
            (best.path.clone(), best.major_version),
        );
        if let Ok(json) = serde_json::to_string(&map) {
            let _ = std::fs::create_dir_all(paths.meta_dir());
            let _ = std::fs::write(&java_cache_path, json);
        }
        return Ok((best.path, best.major_version));
    }
    if config.auto_download_java {
        let installed =
            install_adoptium_jre(http, &paths.runtimes_dir(), required_major, progress_tx).await?;
        return Ok((installed.path, installed.major_version));
    }
    Err(CoreError::NotFound(format!(
        "Java {required_major} runtime not found. Install Java {required_major} or enable 'Auto-download Java Runtime' in Settings."
    )))
}

/// Re-verify game JAR, libraries, natives, and assets for an instance and re-extract clean natives.
pub async fn repair_instance_files(
    http: &Client,
    paths: &LauncherPaths,
    config: &LauncherConfig,
    instance: &Instance,
    account: &Account,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<LaunchSpec> {
    let game_dir = instance.game_dir(paths);
    let natives_dir = game_dir.join("natives");
    if natives_dir.exists() {
        let _ = tokio::fs::remove_dir_all(&natives_dir).await;
    }
    // Clear cached version JSON so fresh Mojang metadata is fetched
    let ver_json = paths
        .versions_dir()
        .join(&instance.mc_version)
        .join(format!("{}.json", instance.mc_version));
    if ver_json.exists() {
        let _ = tokio::fs::remove_file(&ver_json).await;
    }
    prepare_launch_inner(http, paths, config, instance, account, progress_tx, true).await
}

fn compute_natives_fingerprint(legacy: &[PathBuf], modern: &[PathBuf]) -> String {
    let mut entries: Vec<String> = legacy
        .iter()
        .chain(modern.iter())
        .map(|p| {
            let len = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            format!("{}|{}", p.display(), len)
        })
        .collect();
    entries.sort();
    let mut hasher = Sha256::new();
    for line in entries {
        hasher.update(line.as_bytes());
        hasher.update(b"\n");
    }
    hex::encode(hasher.finalize())
}

fn dir_has_shared_native_libs(dir: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    rd.flatten()
        .any(|e| e.file_name().to_str().is_some_and(is_shared_native_lib))
}

/// Find the most recent Minecraft crash report file in `<game_dir>/crash-reports/`.
pub fn latest_crash_report(game_dir: &Path) -> Option<PathBuf> {
    latest_crash_report_since(game_dir, None)
}

/// Find the most recent Minecraft crash report modified on or after `min_mtime` (if specified).
pub fn latest_crash_report_since(
    game_dir: &Path,
    min_mtime: Option<std::time::SystemTime>,
) -> Option<PathBuf> {
    let dir = game_dir.join("crash-reports");
    if !dir.is_dir() {
        return None;
    }
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
        {
            let mtime = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            if let Some(floor) = min_mtime
                && mtime < floor
            {
                continue;
            }
            if best.as_ref().is_none_or(|(t, _)| mtime > *t) {
                best = Some((mtime, path));
            }
        }
    }
    best.map(|(_, p)| p)
}

pub fn maven_classifier(coord: &str) -> Option<&str> {
    let main_part = coord.split_once('@').map(|(m, _)| m).unwrap_or(coord);
    let mut parts = main_part.split(':');
    let _group = parts.next()?;
    let _artifact = parts.next()?;
    let _version = parts.next()?;
    parts.next().filter(|c| !c.is_empty())
}

/// Deduplication key for Maven libraries. Includes `:classifier` (e.g. `:natives-linux`)
/// so modern LWJGL/SDL native JARs never collide with their main Java class JARs.
pub fn maven_dedup_key(coord: &str) -> String {
    let main_part = coord.split_once('@').map(|(m, _)| m).unwrap_or(coord);
    let parts: Vec<&str> = main_part.split(':').collect();
    if parts.len() >= 4 && !parts[3].is_empty() {
        format!("{}:{}:{}", parts[0], parts[1], parts[3])
    } else if parts.len() >= 2 {
        format!("{}:{}", parts[0], parts[1])
    } else {
        main_part.to_string()
    }
}

/// Filter `:natives-*` Maven classifiers against the current host OS and CPU architecture.
pub fn native_classifier_matches_host(coord: &str) -> bool {
    let Some(classifier) = maven_classifier(coord) else {
        return true;
    };
    let lower = classifier.to_ascii_lowercase();
    if !lower.starts_with("natives-") {
        return true;
    }

    // 1. OS check (uses runtime host helper to avoid target-specific needless_bool lints)
    let host_os = current_mojang_os();
    let os_ok = if lower.contains("windows") {
        host_os == "windows"
    } else if lower.contains("macos") || lower.contains("osx") {
        host_os == "osx"
    } else if lower.contains("linux") {
        host_os == "linux"
    } else {
        true
    };
    if !os_ok {
        return false;
    }

    // 2. Architecture check
    let host_arch = current_mojang_arch();
    if lower.contains("arm64") || lower.contains("aarch64") {
        return host_arch == "arm64";
    }
    if lower.contains("arm32") || lower.contains("armv7") {
        return cfg!(target_arch = "arm");
    }
    if lower.contains("ppc64") || lower.contains("riscv") || lower.contains("loongarch") {
        return false;
    }
    if lower.contains("x86_64") || lower.contains("x64") || lower.contains("amd64") {
        return host_arch == "x86_64";
    }
    if lower.ends_with("-x86") || lower.contains("-x86-") {
        return host_arch == "x86";
    }

    // Plain `natives-linux` / `natives-windows` / `natives-macos`:
    // On Linux & Windows, LWJGL ships x64 in the unsuffixed classifier and arm64 in `-arm64`.
    !(host_arch == "arm64" && host_os != "osx")
}

fn build_arg_variables(
    paths: &LauncherPaths,
    game_dir: &Path,
    natives_dir: &Path,
    classpath: &str,
    details: &VersionDetails,
    account: &Account,
) -> HashMap<&'static str, String> {
    let mut m = HashMap::new();
    m.insert("auth_player_name", account.username.clone());
    m.insert("version_name", details.id.clone());
    m.insert("game_directory", game_dir.display().to_string());
    m.insert("assets_root", paths.assets_dir().display().to_string());
    m.insert("assets_index_name", details.assets.clone());
    m.insert("auth_uuid", account.uuid.clone());
    m.insert("auth_access_token", account.access_token().to_string());
    m.insert("clientid", "oxidemc-client".to_string());
    m.insert("auth_xuid", "0".to_string());
    m.insert("user_type", account.user_type().to_string());
    m.insert("version_type", details.version_type.clone());
    m.insert("user_properties", "{}".to_string());
    m.insert("natives_directory", natives_dir.display().to_string());
    m.insert("launcher_name", APP_NAME.to_string());
    m.insert("launcher_version", APP_VERSION.to_string());
    m.insert("classpath", classpath.to_string());
    m.insert(
        "library_directory",
        paths.libraries_dir().display().to_string(),
    );
    m.insert(
        "classpath_separator",
        if cfg!(windows) { ";" } else { ":" }.to_string(),
    );
    m
}

pub fn substitute_vars(input: &str, vars: &HashMap<&'static str, String>) -> String {
    let mut out = input.to_string();
    for (k, v) in vars {
        let placeholder = format!("${{{k}}}");
        if out.contains(&placeholder) {
            out = out.replace(&placeholder, v);
        }
    }
    out
}

pub(crate) fn collect_argument_value(
    val: &serde_json::Value,
    vars: &HashMap<&'static str, String>,
    out: &mut Vec<String>,
) {
    match val {
        serde_json::Value::String(s) => {
            out.push(substitute_vars(s, vars));
        }
        serde_json::Value::Object(obj) => {
            if let Some(rules_val) = obj.get("rules")
                && let Ok(rules) = serde_json::from_value::<Vec<OsRule>>(rules_val.clone())
                && !rules_allow(Some(&rules))
            {
                return;
            }
            if let Some(value) = obj.get("value") {
                match value {
                    serde_json::Value::String(s) => out.push(substitute_vars(s, vars)),
                    serde_json::Value::Array(arr) => {
                        for item in arr {
                            if let Some(s) = item.as_str() {
                                out.push(substitute_vars(s, vars));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn extract_natives_jar(jar_path: &Path, natives_dir: &Path) -> CoreResult<()> {
    if !jar_path.exists() {
        return Ok(());
    }
    let file = std::fs::File::open(jar_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    if archive.len() > crate::security::MAX_ARCHIVE_ENTRIES {
        return Err(CoreError::InvalidState(
            "Natives archive exceeded maximum entry limit".to_string(),
        ));
    }
    let mut total_written = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() || crate::security::is_zip_symlink(entry.unix_mode()) {
            continue;
        }
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str.starts_with("META-INF") {
            continue;
        }
        let out_path = crate::modrinth::safe_join(natives_dir, &rel_str)?;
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
}

fn is_shared_native_lib(filename: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    lower.ends_with(".so")
        || lower.contains(".so.")
        || lower.ends_with(".dll")
        || lower.ends_with(".dylib")
        || lower.ends_with(".jnilib")
}

fn entry_path_matches_host_arch(rel_str: &str) -> bool {
    let lower = rel_str.to_ascii_lowercase();
    let host_arch = current_mojang_arch();
    if lower.contains("/arm64/") || lower.contains("/aarch64/") {
        return host_arch == "arm64";
    }
    if lower.contains("/arm32/") || lower.contains("/armv7/") {
        return cfg!(target_arch = "arm");
    }
    if lower.contains("/x64/") || lower.contains("/x86_64/") || lower.contains("/amd64/") {
        return host_arch == "x86_64";
    }
    if lower.contains("/x86/") || lower.contains("/i386/") {
        return host_arch == "x86";
    }
    if lower.contains("/ppc64") || lower.contains("/riscv") || lower.contains("/loongarch") {
        return false;
    }
    true
}

/// Extract host-matching shared libraries (`.so`, `.dll`, `.dylib`) from modern LWJGL/SDL `:natives-*` JARs
/// flat into `natives_dir` so both `-Djava.library.path` and classpath `SharedLibraryLoader` succeed.
fn extract_modern_natives_jar(jar_path: &Path, natives_dir: &Path) -> CoreResult<()> {
    if !jar_path.exists() {
        return Ok(());
    }
    let file = std::fs::File::open(jar_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    if archive.len() > crate::security::MAX_ARCHIVE_ENTRIES {
        return Err(CoreError::InvalidState(
            "Natives archive exceeded maximum entry limit".to_string(),
        ));
    }
    let mut total_written = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() || crate::security::is_zip_symlink(entry.unix_mode()) {
            continue;
        }
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let rel_str = format!("/{}", rel.to_string_lossy().replace('\\', "/"));
        if rel_str.starts_with("/META-INF/") || !entry_path_matches_host_arch(&rel_str) {
            continue;
        }
        let Some(fname) = rel.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !is_shared_native_lib(fname) {
            continue;
        }
        let out_path = crate::modrinth::safe_join(natives_dir, fname)?;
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
}

/// Spawn Minecraft from a built `LaunchSpec` (with optional OS wrapper & env tuning) and stream stdout/stderr in real time.
pub async fn spawn_minecraft(
    spec: &LaunchSpec,
    instance_name: String,
    log_tx: mpsc::UnboundedSender<GameLogEntry>,
) -> CoreResult<tokio::process::Child> {
    let spawn_direct = || {
        let mut c = Command::new(&spec.java_bin);
        c.current_dir(&spec.working_dir)
            .args(spec.full_args())
            .envs(&spec.env_vars)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: suppress blank console behind Minecraft on Windows
        }
        c
    };

    let mut child = if let Some(wrapper) = &spec.wrapper_bin {
        let mut c = Command::new(wrapper);
        c.arg(&spec.java_bin)
            .current_dir(&spec.working_dir)
            .args(spec.full_args())
            .envs(&spec.env_vars)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            c.creation_flags(0x0800_0000);
        }
        match c.spawn() {
            Ok(child) => child,
            Err(err) => {
                let _ = log_tx.send(GameLogEntry::system(format!(
                    "Wrapper '{wrapper}' failed ({err}); falling back to direct Java launch."
                )));
                spawn_direct().spawn()?
            }
        }
    } else {
        spawn_direct().spawn()?
    };

    if let Some(stdout) = child.stdout.take() {
        let tx = log_tx.clone();
        let src = instance_name.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = tx.send(GameLogEntry::classify(src.clone(), line, false));
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let tx = log_tx;
        let src = instance_name;
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = tx.send(GameLogEntry::classify(src.clone(), line, true));
            }
        });
    }

    Ok(child)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variable_substitution_works() {
        let mut vars = HashMap::new();
        vars.insert("auth_player_name", "Alex".to_string());
        vars.insert("version_name", "1.21.4".to_string());
        assert_eq!(
            substitute_vars(
                "--username ${auth_player_name} --version ${version_name}",
                &vars
            ),
            "--username Alex --version 1.21.4"
        );
    }

    #[test]
    fn os_rules_filtering() {
        let allow_current = vec![OsRule {
            action: "allow".to_string(),
            os: Some(OsMatch {
                name: Some(current_mojang_os().to_string()),
                arch: None,
            }),
            features: None,
        }];
        assert!(rules_allow(Some(&allow_current)));

        let disallow_current = vec![
            OsRule {
                action: "allow".to_string(),
                os: None,
                features: None,
            },
            OsRule {
                action: "disallow".to_string(),
                os: Some(OsMatch {
                    name: Some(current_mojang_os().to_string()),
                    arch: None,
                }),
                features: None,
            },
        ];
        assert!(!rules_allow(Some(&disallow_current)));
    }

    #[test]
    fn maven_dedup_key_preserves_native_classifiers() {
        let main_jar = maven_dedup_key("org.lwjgl:lwjgl:3.4.3-snapshot");
        let native_jar = maven_dedup_key("org.lwjgl:lwjgl:3.4.3-snapshot:natives-linux");
        assert_eq!(main_jar, "org.lwjgl:lwjgl");
        assert_eq!(native_jar, "org.lwjgl:lwjgl:natives-linux");
        assert_ne!(main_jar, native_jar);

        // Loader override still deduplicates same group:artifact without classifier
        assert_eq!(
            maven_dedup_key("org.ow2.asm:asm:9.7.1"),
            maven_dedup_key("org.ow2.asm:asm:9.6")
        );
    }

    #[test]
    fn native_classifier_filtering_respects_host() {
        assert!(native_classifier_matches_host(
            "org.lwjgl:lwjgl:3.4.3-snapshot"
        ));
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            assert!(native_classifier_matches_host(
                "org.lwjgl:lwjgl:3.4.3-snapshot:natives-linux"
            ));
            assert!(!native_classifier_matches_host(
                "org.lwjgl:lwjgl:3.4.3-snapshot:natives-linux-arm64"
            ));
            assert!(!native_classifier_matches_host(
                "org.lwjgl:lwjgl:3.4.3-snapshot:natives-windows"
            ));
            assert!(!native_classifier_matches_host(
                "org.lwjgl:lwjgl:3.4.3-snapshot:natives-macos-arm64"
            ));
        }
    }

    #[test]
    fn log_classify_sanitizes_tabs_and_detects_sdl_errors() {
        let entry = GameLogEntry::classify(
            "Test",
            "\tSDL Platform: ~~ERROR~~ NoClassDefFoundError\r".to_string(),
            false,
        );
        assert!(!entry.message.contains('\t'));
        assert!(!entry.message.contains('\r'));
        assert!(entry.message.starts_with("    SDL Platform:"));
        assert_eq!(entry.level, LogLevel::Error);

        // Fabric mod tree, Sodium WARN, AOT signed-jar warning, offline 401 & xkbcommon Compose must NOT be Error
        assert_eq!(
            GameLogEntry::classify(
                "Test",
                "    |-- fabric-crash-report-info-v1 1.0.9+fcdff87f5d".into(),
                false
            )
            .level,
            LogLevel::Info
        );
        assert_eq!(
            GameLogEntry::classify(
                "Test",
                "[21:06:33] [main/WARN]: Sodium has applied one or more workarounds [NO_ERROR_CONTEXT_UNSUPPORTED]".into(),
                true
            )
            .level,
            LogLevel::Warn
        );
        assert_eq!(
            GameLogEntry::classify(
                "Test",
                "[165,421s][warning][aot] Skipping net/fabricmc/loader/impl/discovery/ModResolutionException: Signed JAR".into(),
                true
            )
            .level,
            LogLevel::Warn
        );
        assert_eq!(
            GameLogEntry::classify(
                "Test",
                "[21:06:57] [Download-2/ERROR]: Failed to fetch user properties".into(),
                true
            )
            .level,
            LogLevel::Warn
        );
        assert_eq!(
            GameLogEntry::classify(
                "Test",
                "xkbcommon: ERROR: /usr/share/X11/locale/vi_VN.tcvn/Compose:13:30: string literal is not a valid UTF-8 string".into(),
                true
            )
            .level,
            LogLevel::Warn
        );
        assert_eq!(
            GameLogEntry::classify("Test", String::new(), true).level,
            LogLevel::Info
        );
        assert_eq!(
            GameLogEntry::classify(
                "Test",
                "ATTENTION: default value of option vblank_mode overridden by environment.".into(),
                true
            )
            .level,
            LogLevel::Info
        );
        assert_eq!(
            GameLogEntry::classify(
                "Test",
                "MESA-INTEL: warning: Haswell Vulkan support is incomplete".into(),
                true
            )
            .level,
            LogLevel::Warn
        );
        assert_eq!(
            GameLogEntry::classify(
                "Test",
                "WARNING: A terminally deprecated method in sun.misc.Unsafe has been called".into(),
                true
            )
            .level,
            LogLevel::Warn
        );
        assert_eq!(
            GameLogEntry::classify(
                "Test",
                "[18:20:14] [Download-2/ERROR]: Failed to fetch Realms feature flags".into(),
                true
            )
            .level,
            LogLevel::Warn
        );
        assert_eq!(
            GameLogEntry::classify(
                "Test",
                "Caused by: MinecraftClientHttpException[type=HTTP_ERROR, status=401]".into(),
                false
            )
            .level,
            LogLevel::Warn
        );
        assert_eq!(
            GameLogEntry::classify(
                "Test",
                "    at knot//com.mojang.authlib.services.MinecraftServicesUserApiService.fetchProperties(MinecraftServicesUserApiService.java:168)".into(),
                false
            )
            .level,
            LogLevel::Warn
        );
    }
}
