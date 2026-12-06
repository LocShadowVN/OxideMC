use crate::download::{DownloadProgress, DownloadTask, download_file};
use crate::{APP_VERSION, CoreError, CoreResult};
use reqwest::Client;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tokio::sync::mpsc;

pub const GITHUB_REPO: &str = "LocShadowVN/OxideMC";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub release_notes: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub sha256_url: Option<String>,
}

impl UpdateInfo {
    pub fn is_newer(&self) -> bool {
        is_version_newer(&self.current_version, &self.latest_version)
    }
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

/// Parse a semantic version string (`v0.4.0` or `0.4.0-rc.1`) into `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` when `candidate` is strictly newer than `current`.
pub fn is_version_newer(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(c), Some(n)) => n > c,
        _ => false,
    }
}

/// Select the best system-installer asset name for the current operating system.
pub fn select_platform_asset(assets: &[(String, String)]) -> Option<(&str, &str)> {
    let preferred_suffixes: &[&str] = if cfg!(target_os = "windows") {
        &["-setup.exe", ".msi", ".exe"]
    } else if cfg!(target_os = "macos") {
        &["-macos-arm64.pkg", ".pkg", ".dmg"]
    } else {
        // On Debian/Ubuntu prefer .deb when dpkg exists, otherwise self-installing .sh
        let is_debian = Path::new("/usr/bin/dpkg").exists();
        if is_debian {
            &["_amd64.deb", ".deb", "-installer.sh"]
        } else {
            &["-installer.sh", "_amd64.deb"]
        }
    };

    for suffix in preferred_suffixes {
        if let Some((name, url)) = assets.iter().find(|(n, _)| n.ends_with(suffix)) {
            return Some((name.as_str(), url.as_str()));
        }
    }
    None
}

/// Check GitHub Releases for a newer version of OxideMC.
pub async fn check_for_updates(http: &Client) -> CoreResult<Option<UpdateInfo>> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let resp = http
        .get(&url)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(CoreError::Api(format!(
            "GitHub Releases check failed ({})",
            resp.status()
        )));
    }

    let release: GithubRelease = resp.json().await?;
    let latest = release.tag_name.trim_start_matches(['v', 'V']).to_string();
    let pairs: Vec<(String, String)> = release
        .assets
        .iter()
        .map(|a| (a.name.clone(), a.browser_download_url.clone()))
        .collect();
    let selected = select_platform_asset(&pairs);
    let sha256_url = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .map(|a| a.browser_download_url.clone());

    let info = UpdateInfo {
        current_version: APP_VERSION.to_string(),
        latest_version: latest,
        release_url: release.html_url,
        release_notes: release.body,
        asset_name: selected.map(|(n, _)| n.to_string()),
        asset_url: selected.map(|(_, u)| u.to_string()),
        sha256_url,
    };

    if info.is_newer() {
        Ok(Some(info))
    } else {
        Ok(None)
    }
}

/// Download the platform installer into `cache/updates/` (verifying SHA256 when `SHA256SUMS.txt` is available).
pub async fn download_update_installer(
    http: &Client,
    cache_dir: &Path,
    info: &UpdateInfo,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<PathBuf> {
    let (Some(name), Some(url)) = (&info.asset_name, &info.asset_url) else {
        return Err(CoreError::NotFound(
            "Không tìm thấy gói cài đặt phù hợp với hệ điều hành hiện tại.".to_string(),
        ));
    };

    let updates_dir = cache_dir.join("updates");
    tokio::fs::create_dir_all(&updates_dir).await?;
    let dest = updates_dir.join(name);

    if let Some(tx) = &progress_tx {
        let _ = tx.send(DownloadProgress {
            completed_files: 0,
            total_files: 1,
            downloaded_bytes: 0,
            current_label: format!("Downloading update {name}..."),
        });
    }

    let task = DownloadTask {
        url: url.clone(),
        dest: dest.clone(),
        checksum: None,
        expected_size: None,
        label: name.clone(),
    };
    download_file(http, &task, None).await?;

    // Verify SHA-256 against SHA256SUMS.txt if published alongside the release
    if let Some(sums_url) = &info.sha256_url
        && let Ok(resp) = http.get(sums_url).send().await
        && resp.status().is_success()
        && let Ok(body) = resp.text().await
        && let Some(expected_sha256) = parse_sha256_for_file(&body, name)
    {
        use sha2::{Digest, Sha256};
        let bytes = tokio::fs::read(&dest).await?;
        let actual = hex::encode(Sha256::digest(&bytes));
        if !actual.eq_ignore_ascii_case(&expected_sha256) {
            let _ = tokio::fs::remove_file(&dest).await;
            return Err(CoreError::ChecksumMismatch {
                path: dest.display().to_string(),
                expected: expected_sha256,
                actual,
            });
        }
    }

    #[cfg(unix)]
    if name.ends_with(".sh") {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&dest) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = std::fs::set_permissions(&dest, perms);
        }
    }

    if let Some(tx) = &progress_tx {
        let _ = tx.send(DownloadProgress {
            completed_files: 1,
            total_files: 1,
            downloaded_bytes: 0,
            current_label: format!("Update ready: {name}"),
        });
    }

    Ok(dest)
}

/// Launch the downloaded OS installer cleanly so the update installs directly onto the system.
pub fn launch_update_installer(installer_path: &Path) -> CoreResult<String> {
    let fname = installer_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    #[cfg(target_os = "linux")]
    {
        if fname.ends_with(".deb") {
            if Path::new("/usr/bin/pkexec").exists() {
                std::process::Command::new("pkexec")
                    .args(["apt-get", "install", "-y"])
                    .arg(installer_path)
                    .spawn()?;
                return Ok(format!(
                    "Đã mở trình cài đặt hệ thống (pkexec apt-get) cho {fname}. Khởi động lại OxideMC sau khi cài xong."
                ));
            }
            return Ok(format!(
                "Đã tải xong {fname}. Chạy lệnh: sudo apt install {}",
                installer_path.display()
            ));
        }
        if fname.ends_with(".sh") {
            std::process::Command::new("sh")
                .arg(installer_path)
                .spawn()?;
            return Ok(format!(
                "Đang chạy bộ cài đặt {fname}. Khởi động lại OxideMC sau khi hoàn tất."
            ));
        }
    }

    #[cfg(target_os = "windows")]
    {
        if fname.ends_with(".exe") {
            std::process::Command::new(installer_path)
                .arg("/SILENT")
                .spawn()?;
            return Ok(format!("Đang chạy trình cài đặt Windows ({fname})..."));
        }
    }

    #[cfg(target_os = "macos")]
    {
        if fname.ends_with(".pkg") || fname.ends_with(".dmg") {
            std::process::Command::new("open")
                .arg(installer_path)
                .spawn()?;
            return Ok(format!("Đã mở trình cài đặt macOS ({fname})."));
        }
    }

    Ok(format!(
        "Đã tải bộ cài đặt tại: {}",
        installer_path.display()
    ))
}

fn parse_sha256_for_file(sums_body: &str, filename: &str) -> Option<String> {
    for line in sums_body.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?;
        if name.trim_start_matches('*') == filename && hash.len() == 64 {
            return Some(hash.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_version_newer("0.3.0", "0.4.0"));
        assert!(is_version_newer("0.4.0", "v0.4.1"));
        assert!(is_version_newer("0.9.9", "1.0.0"));
        assert!(!is_version_newer("0.4.0", "0.4.0"));
        assert!(!is_version_newer("0.4.1", "0.4.0"));
    }

    #[test]
    fn parses_sha256sums_correctly() {
        let hash = "a".repeat(64);
        let body = format!("{hash}  oxidemc_0.4.0_amd64.deb\n");
        assert_eq!(
            parse_sha256_for_file(&body, "oxidemc_0.4.0_amd64.deb"),
            Some(hash)
        );
        assert_eq!(parse_sha256_for_file(&body, "other.deb"), None);
    }

    #[test]
    fn selects_proper_installer_asset() {
        let assets = vec![
            (
                "oxidemc_0.4.0_amd64.deb".to_string(),
                "https://example/deb".to_string(),
            ),
            (
                "oxidemc-0.4.0-linux-x86_64-installer.sh".to_string(),
                "https://example/sh".to_string(),
            ),
            (
                "oxidemc-0.4.0-windows-x86_64-setup.exe".to_string(),
                "https://example/exe".to_string(),
            ),
            (
                "OxideMC-0.4.0-macos-arm64.pkg".to_string(),
                "https://example/pkg".to_string(),
            ),
        ];
        let picked = select_platform_asset(&assets).unwrap();
        assert!(!picked.0.is_empty());
    }
}
