use crate::auth::Account;
use crate::config::LauncherConfig;
use crate::download::{Checksum, DownloadProgress, DownloadTask, download_batch, download_file};
use crate::instance::Instance;
use crate::java::{
    discover_java_runtimes, install_adoptium_jre, required_java_major, select_best_java,
};
use crate::loaders::{fetch_loader_profile, maven_coord_to_path};
use crate::paths::LauncherPaths;
use crate::{APP_NAME, APP_VERSION, CoreError, CoreResult};
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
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
        let upper = message.to_ascii_uppercase();
        let level = if is_stderr
            || upper.contains("/ERROR]")
            || upper.contains("[ERROR")
            || upper.contains("EXCEPTION")
            || upper.contains("CRASH")
        {
            LogLevel::Error
        } else if upper.contains("/WARN]") || upper.contains("[WARN") {
            LogLevel::Warn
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
                let name_ok = os_match.name.as_deref().map(|n| n == os).unwrap_or(true);
                let arch_ok = os_match.arch.as_deref().map(|a| a == arch).unwrap_or(true);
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
            CoreError::NotFound(format!("Không tìm thấy phiên bản Minecraft {mc_version}"))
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
pub async fn prepare_launch(
    http: &Client,
    paths: &LauncherPaths,
    config: &LauncherConfig,
    instance: &Instance,
    account: &Account,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<LaunchSpec> {
    let send_stage = |label: &str| {
        if let Some(tx) = &progress_tx {
            let _ = tx.send(DownloadProgress {
                completed_files: 0,
                total_files: 1,
                downloaded_bytes: 0,
                current_label: label.to_string(),
            });
        }
    };

    send_stage(&format!(
        "Đang tải metadata Minecraft {}...",
        instance.mc_version
    ));
    let details = fetch_version_details(http, paths, &instance.mc_version).await?;

    // 1. Resolve Mod Loader profile (Fabric / Quilt) if applicable
    let loader_profile = if instance.loader != crate::instance::ModLoader::Vanilla {
        send_stage(&format!(
            "Đang tải cấu hình {}...",
            instance.loader.display_name()
        ));
        fetch_loader_profile(
            http,
            instance.loader,
            &instance.mc_version,
            instance.loader_version.as_deref(),
        )
        .await?
    } else {
        None
    };

    // 2. Resolve Java Runtime (auto-download Adoptium JRE if enabled & missing)
    let required_major = required_java_major(
        &instance.mc_version,
        details.java_version.as_ref().map(|j| j.major_version),
    );
    let (java_bin, java_major) = resolve_java_for_launch(
        http,
        paths,
        config,
        instance,
        required_major,
        progress_tx.clone(),
    )
    .await?;

    // 3. Collect downloads: client JAR + libraries + natives + loader libraries
    let mut tasks: Vec<DownloadTask> = Vec::new();
    let mut classpath_entries: Vec<(String, PathBuf)> = Vec::new();
    let mut native_jars: Vec<PathBuf> = Vec::new();

    // Client JAR
    let client_jar = paths
        .versions_dir()
        .join(&details.id)
        .join(format!("{}.jar", details.id));
    tasks.push(DownloadTask {
        url: details.downloads.client.url.clone(),
        dest: client_jar.clone(),
        checksum: Some(Checksum::Sha1(details.downloads.client.sha1.clone())),
        expected_size: Some(details.downloads.client.size),
        label: format!("minecraft-{}.jar", details.id),
    });

    // Loader libraries FIRST so they take precedence on classpath (e.g. newer ASM/loader)
    let mut seen_artifacts: HashSet<String> = HashSet::new();
    if let Some(profile) = &loader_profile {
        for lib in &profile.libraries {
            let key = maven_group_artifact_key(&lib.name);
            let dest = paths.libraries_dir().join(&lib.path);
            tasks.push(DownloadTask {
                url: lib.url.clone(),
                dest: dest.clone(),
                checksum: lib.sha1.clone().map(Checksum::Sha1),
                expected_size: None,
                label: lib.name.clone(),
            });
            if seen_artifacts.insert(key) {
                classpath_entries.push((lib.name.clone(), dest));
            }
        }
    }

    // Vanilla libraries + native classifiers
    let os_name = current_mojang_os();
    for lib in &details.libraries {
        if !rules_allow(lib.rules.as_deref()) {
            continue;
        }
        let key = maven_group_artifact_key(&lib.name);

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
            if seen_artifacts.insert(key) {
                classpath_entries.push((lib.name.clone(), dest));
            }
        }
    }

    classpath_entries.push(("client".to_string(), client_jar));

    // Download libraries & client JAR concurrently
    send_stage("Đang tải thư viện & Minecraft client...");
    download_batch(
        http.clone(),
        tasks,
        config.download_concurrency,
        progress_tx.clone(),
    )
    .await?;

    // 4. Download asset index & assets
    send_stage("Đang kiểm tra tài nguyên (assets)...");
    let index_path = paths
        .assets_dir()
        .join("indexes")
        .join(format!("{}.json", details.asset_index.id));
    let index_task = DownloadTask {
        url: details.asset_index.url.clone(),
        dest: index_path.clone(),
        checksum: Some(Checksum::Sha1(details.asset_index.sha1.clone())),
        expected_size: Some(details.asset_index.size),
        label: format!("asset-index-{}.json", details.asset_index.id),
    };
    download_file(http, &index_task, None).await?;

    let index_raw = tokio::fs::read_to_string(&index_path).await?;
    let asset_index: AssetIndexFile = serde_json::from_str(&index_raw)?;
    let mut asset_tasks = Vec::new();
    for (name, obj) in asset_index.objects {
        if obj.hash.len() < 2 {
            continue;
        }
        let prefix = &obj.hash[..2];
        let dest = paths
            .assets_dir()
            .join("objects")
            .join(prefix)
            .join(&obj.hash);
        if dest.exists() {
            continue;
        }
        asset_tasks.push(DownloadTask {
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
    if !asset_tasks.is_empty() {
        download_batch(
            http.clone(),
            asset_tasks,
            config.download_concurrency,
            progress_tx.clone(),
        )
        .await?;
    }

    // 5. Extract native libraries into instance/natives
    let game_dir = instance.game_dir(paths);
    let natives_dir = game_dir.join("natives");
    tokio::fs::create_dir_all(&natives_dir).await?;
    if !native_jars.is_empty() {
        let natives_dir_clone = natives_dir.clone();
        tokio::task::spawn_blocking(move || -> CoreResult<()> {
            for jar in native_jars {
                extract_natives_jar(&jar, &natives_dir_clone)?;
            }
            Ok(())
        })
        .await
        .map_err(|e| CoreError::InvalidState(format!("Natives extract failed: {e}")))??;
    }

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

    let main_class = loader_profile
        .as_ref()
        .map(|p| p.main_class.clone())
        .unwrap_or(details.main_class);

    Ok(LaunchSpec {
        java_bin,
        java_major,
        working_dir: game_dir,
        jvm_args,
        main_class,
        game_args,
        env_vars: HashMap::new(),
        wrapper_bin: None,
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
        let major = crate::java::probe_java_version(p)
            .map(|(m, _)| m)
            .unwrap_or(required_major);
        return Ok((p.clone(), major));
    }
    if let Some(p) = &config.custom_java_path
        && p.exists()
    {
        let major = crate::java::probe_java_version(p)
            .map(|(m, _)| m)
            .unwrap_or(required_major);
        return Ok((p.clone(), major));
    }
    let discovered = discover_java_runtimes(&paths.runtimes_dir());
    if let Some(best) = select_best_java(&discovered, required_major) {
        return Ok((best.path, best.major_version));
    }
    if config.auto_download_java {
        let installed =
            install_adoptium_jre(http, &paths.runtimes_dir(), required_major, progress_tx).await?;
        return Ok((installed.path, installed.major_version));
    }
    Err(CoreError::NotFound(format!(
        "Không tìm thấy Java {required_major}. Hãy cài Java {required_major} hoặc bật 'Tự động tải Java Runtime' trong Cài đặt."
    )))
}

fn maven_group_artifact_key(coord: &str) -> String {
    let parts: Vec<&str> = coord.split(':').collect();
    if parts.len() >= 2 {
        format!("{}:{}", parts[0], parts[1])
    } else {
        coord.to_string()
    }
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

fn substitute_vars(input: &str, vars: &HashMap<&'static str, String>) -> String {
    let mut out = input.to_string();
    for (k, v) in vars {
        let placeholder = format!("${{{k}}}");
        if out.contains(&placeholder) {
            out = out.replace(&placeholder, v);
        }
    }
    out
}

fn collect_argument_value(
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
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let rel_str = rel.to_string_lossy();
        if entry.is_dir() || rel_str.starts_with("META-INF") {
            continue;
        }
        let out_path = natives_dir.join(rel);
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out_file = std::fs::File::create(&out_path)?;
        std::io::copy(&mut entry, &mut out_file)?;
    }
    Ok(())
}

/// Spawn Minecraft from a built `LaunchSpec` (with optional OS wrapper & env tuning) and stream stdout/stderr in real time.
pub async fn spawn_minecraft(
    spec: &LaunchSpec,
    instance_name: String,
    log_tx: mpsc::UnboundedSender<GameLogEntry>,
) -> CoreResult<tokio::process::Child> {
    let mut cmd = if let Some(wrapper) = &spec.wrapper_bin {
        let mut c = Command::new(wrapper);
        c.arg(&spec.java_bin);
        c
    } else {
        Command::new(&spec.java_bin)
    };
    cmd.current_dir(&spec.working_dir)
        .args(spec.full_args())
        .envs(&spec.env_vars)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn()?;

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
}
