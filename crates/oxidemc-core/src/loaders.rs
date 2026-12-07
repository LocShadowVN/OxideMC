use crate::instance::ModLoader;
use crate::paths::LauncherPaths;
use crate::{CoreError, CoreResult};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime};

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
            let prefix = mc_version
                .strip_prefix("1.")
                .map(|s| format!("{s}."))
                .unwrap_or_default();
            let mut filtered: Vec<String> = resp
                .versions
                .into_iter()
                .filter(|v| prefix.is_empty() || v.starts_with(&prefix))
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
            "{} requires an external installer patch and is not enabled yet. Please use Oxide, Fabric, Quilt, or Vanilla.",
            loader.display_name()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
