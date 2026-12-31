use crate::config::UpdateChannel;
use crate::download::{DownloadProgress, DownloadTask, download_file};
use crate::{APP_VERSION, CoreError, CoreResult};
use reqwest::Client;
use serde::Deserialize;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::sync::mpsc;

pub const GITHUB_REPO: &str = "LocShadowVN/OxideMC";

/// Outcome returned after installing an application update package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateInstallOutcome {
    /// Installer finished (or handed off to silent OS updater) and a relaunch has been triggered;
    /// the current launcher process should exit cleanly right away.
    Restarting(String),
    /// Manual follow-up is required (e.g. `pkexec` is unavailable on Linux).
    ManualActionRequired(String),
}

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub release_notes: String,
    pub prerelease: bool,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub sha256_url: Option<String>,
}

impl UpdateInfo {
    pub fn is_newer(&self) -> bool {
        is_version_newer(&self.current_version, &self.latest_version)
    }
}

#[derive(Debug, Clone)]
pub struct ReleaseCandidate {
    pub tag_name: String,
    pub html_url: String,
    pub body: String,
    pub draft: bool,
    pub prerelease: bool,
    pub assets: Vec<(String, String)>,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreReleaseId {
    Numeric(u64),
    AlphaNum(String),
}

impl Ord for PreReleaseId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (PreReleaseId::Numeric(a), PreReleaseId::Numeric(b)) => a.cmp(b),
            (PreReleaseId::Numeric(_), PreReleaseId::AlphaNum(_)) => Ordering::Less,
            (PreReleaseId::AlphaNum(_), PreReleaseId::Numeric(_)) => Ordering::Greater,
            (PreReleaseId::AlphaNum(a), PreReleaseId::AlphaNum(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreReleaseId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub prerelease: Vec<PreReleaseId>,
}

impl SemVer {
    pub fn is_prerelease(&self) -> bool {
        !self.prerelease.is_empty()
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(
                || match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) => self.prerelease.cmp(&other.prerelease),
                },
            )
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Parse a full SemVer 2.0.0 string (`v0.15.0-beta.1+build.4`) including prerelease precedence.
pub fn parse_semver_full(raw: &str) -> Option<SemVer> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    if clean.is_empty() {
        return None;
    }
    let no_build = clean.split('+').next()?;
    let (core, pre_opt) = match no_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (no_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = match parts.next() {
        Some(s) => s.parse().ok()?,
        None => 0,
    };
    let patch = match parts.next() {
        Some(s) => s.parse().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }

    let mut prerelease = Vec::new();
    if let Some(pre) = pre_opt {
        if pre.is_empty() {
            return None;
        }
        for ident in pre.split('.') {
            if ident.is_empty()
                || !ident
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return None;
            }
            if ident.bytes().all(|b| b.is_ascii_digit()) {
                if ident.len() > 1 && ident.starts_with('0') {
                    return None;
                }
                let n = ident.parse::<u64>().ok()?;
                prerelease.push(PreReleaseId::Numeric(n));
            } else {
                prerelease.push(PreReleaseId::AlphaNum(ident.to_string()));
            }
        }
    }

    Some(SemVer {
        major,
        minor,
        patch,
        prerelease,
    })
}

/// Parse a semantic version string (`v0.4.0` or `0.4.0-rc.1`) into `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let v = parse_semver_full(raw)?;
    Some((v.major, v.minor, v.patch))
}

/// Returns `true` when `candidate` is strictly newer than `current` per SemVer 2.0.0.
pub fn is_version_newer(current: &str, candidate: &str) -> bool {
    match (parse_semver_full(current), parse_semver_full(candidate)) {
        (Some(c), Some(n)) => n > c,
        _ => false,
    }
}

/// Select the highest eligible release for `channel` strictly newer than `current_version`.
pub fn select_best_release(
    releases: &[ReleaseCandidate],
    current_version: &str,
    channel: UpdateChannel,
) -> Option<UpdateInfo> {
    let mut best: Option<(SemVer, &ReleaseCandidate, bool)> = None;
    for r in releases {
        if r.draft {
            continue;
        }
        let Some(ver) = parse_semver_full(&r.tag_name) else {
            continue;
        };
        let is_pre = r.prerelease || ver.is_prerelease();
        if channel == UpdateChannel::Stable && is_pre {
            continue;
        }
        if !is_version_newer(current_version, &r.tag_name) {
            continue;
        }
        let replace = match &best {
            None => true,
            Some((cur_ver, _, _)) => ver > *cur_ver,
        };
        if replace {
            best = Some((ver, r, is_pre));
        }
    }

    let (_, release, is_pre) = best?;
    let latest = release.tag_name.trim_start_matches(['v', 'V']).to_string();
    let selected = select_platform_asset(&release.assets);
    let sha256_url = release
        .assets
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .map(|(_, u)| u.clone());

    Some(UpdateInfo {
        current_version: current_version.to_string(),
        latest_version: latest,
        release_url: release.html_url.clone(),
        release_notes: release.body.clone(),
        prerelease: is_pre,
        asset_name: selected.map(|(n, _)| n.to_string()),
        asset_url: selected.map(|(_, u)| u.to_string()),
        sha256_url,
    })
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

/// Check GitHub Releases for a newer **Stable** version of OxideMC.
pub async fn check_for_updates(http: &Client) -> CoreResult<Option<UpdateInfo>> {
    check_for_updates_for_channel(http, UpdateChannel::Stable).await
}

/// Check GitHub Releases for a newer version matching the selected release channel (`Stable` or `PreRelease`).
pub async fn check_for_updates_for_channel(
    http: &Client,
    channel: UpdateChannel,
) -> CoreResult<Option<UpdateInfo>> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases?per_page=25");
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

    let releases: Vec<GithubRelease> = resp.json().await?;
    let candidates: Vec<ReleaseCandidate> = releases
        .into_iter()
        .map(|r| ReleaseCandidate {
            tag_name: r.tag_name,
            html_url: r.html_url,
            body: r.body,
            draft: r.draft,
            prerelease: r.prerelease,
            assets: r
                .assets
                .into_iter()
                .map(|a| (a.name, a.browser_download_url))
                .collect(),
        })
        .collect();

    Ok(select_best_release(&candidates, APP_VERSION, channel))
}

/// Download the platform installer into `cache/updates/` with strict HTTPS host pinning & mandatory SHA-256 verification.
pub async fn download_update_installer(
    http: &Client,
    cache_dir: &Path,
    info: &UpdateInfo,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<PathBuf> {
    let (Some(name), Some(url)) = (&info.asset_name, &info.asset_url) else {
        return Err(CoreError::NotFound(
            "No matching installer package found for the current OS.".to_string(),
        ));
    };

    // Strict origin pinning: only allow downloads from GitHub Releases for this repository
    crate::security::validate_https_url(url, Some(crate::security::TRUSTED_UPDATER_HOSTS))?;
    let expected_repo_prefix = format!("https://github.com/{GITHUB_REPO}/releases/download/");
    if !url.starts_with(&expected_repo_prefix) {
        return Err(CoreError::InvalidState(format!(
            "Blocked update asset outside official repository releases: {url}"
        )));
    }
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(CoreError::InvalidState(format!(
            "Invalid update asset filename: {name}"
        )));
    }

    let sums_url = info.sha256_url.as_deref().ok_or_else(|| {
        CoreError::InvalidState(
            "Release is missing SHA256SUMS.txt — refusing unverified installer download."
                .to_string(),
        )
    })?;
    crate::security::validate_https_url(sums_url, Some(crate::security::TRUSTED_UPDATER_HOSTS))?;
    if !sums_url.starts_with(&expected_repo_prefix) {
        return Err(CoreError::InvalidState(format!(
            "Blocked SHA256SUMS.txt outside official repository releases: {sums_url}"
        )));
    }

    // Fetch & parse expected SHA-256 BEFORE downloading so tampered/unlisted packages are rejected closed
    let sums_resp = http.get(sums_url).send().await?.error_for_status()?;
    crate::security::validate_https_url(
        sums_resp.url().as_str(),
        Some(crate::security::TRUSTED_UPDATER_HOSTS),
    )?;
    let sums_body = sums_resp.text().await?;
    let expected_sha256 = parse_sha256_for_file(&sums_body, name).ok_or_else(|| {
        CoreError::InvalidState(format!(
            "Installer '{name}' is missing from SHA256SUMS.txt — refusing unverified update."
        ))
    })?;

    let updates_dir = cache_dir.join("updates");
    tokio::fs::create_dir_all(&updates_dir).await?;
    let dest = crate::modrinth::safe_join(&updates_dir, name)?;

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

    // Mandatory SHA-256 verification against official SHA256SUMS.txt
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

/// Strip Linux `/proc/self/exe` `" (deleted)"` suffix added when a package upgrade replaces the running binary.
pub fn strip_deleted_exe_suffix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(clean) = raw.strip_suffix(" (deleted)") {
        PathBuf::from(clean)
    } else {
        path.to_path_buf()
    }
}

/// Resolve the newly installed OxideMC executable path to launch after a successful self-update.
pub fn resolve_relaunch_executable(installer_name: &str) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    #[cfg(target_os = "linux")]
    {
        if installer_name.ends_with(".deb") {
            candidates.push(PathBuf::from("/usr/bin/oxidemc"));
        } else if installer_name.ends_with(".sh") {
            if let Ok(prefix) = std::env::var("OXIDEMC_PREFIX") {
                candidates.push(PathBuf::from(prefix).join("bin/oxidemc"));
            }
            if let Some(home) = dirs::home_dir() {
                candidates.push(home.join(".local/bin/oxidemc"));
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let _ = installer_name;
        candidates.push(PathBuf::from(
            "/Applications/OxideMC.app/Contents/MacOS/oxidemc",
        ));
    }

    #[cfg(target_os = "windows")]
    {
        let _ = installer_name;
    }

    if let Ok(cur) = std::env::current_exe() {
        candidates.push(strip_deleted_exe_suffix(&cur));
    }

    candidates.into_iter().find(|p| p.is_file())
}

/// Spawn the newly updated OxideMC executable detached from parent stdio so it survives the current process exiting.
pub fn spawn_relaunch_detached(exe: &Path) -> CoreResult<()> {
    let mut cmd = std::process::Command::new(exe);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000 | 0x0000_0200); // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
    }
    cmd.spawn()?;
    Ok(())
}

/// Run the verified OS installer and automatically relaunch OxideMC once installation completes.
pub async fn install_update_and_restart(
    installer_path: &Path,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<UpdateInstallOutcome> {
    let fname = installer_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    if let Some(tx) = &progress_tx {
        let _ = tx.send(DownloadProgress {
            completed_files: 1,
            total_files: 2,
            downloaded_bytes: 0,
            current_label: format!("Installing {fname}..."),
        });
    }

    #[cfg(target_os = "linux")]
    {
        if fname.ends_with(".deb") {
            if Path::new("/usr/bin/pkexec").exists() {
                let status = tokio::process::Command::new("pkexec")
                    .args(["apt-get", "install", "-y"])
                    .arg(installer_path)
                    .status()
                    .await?;
                if !status.success() {
                    return Err(CoreError::InvalidState(format!(
                        "System installer canceled or failed (exit {:?}).",
                        status.code()
                    )));
                }
                if let Some(exe) = resolve_relaunch_executable(fname) {
                    spawn_relaunch_detached(&exe)?;
                    return Ok(UpdateInstallOutcome::Restarting(format!(
                        "Updated via {fname} — restarting OxideMC..."
                    )));
                }
                return Ok(UpdateInstallOutcome::ManualActionRequired(format!(
                    "Installed {fname}. Please reopen OxideMC."
                )));
            }
            return Ok(UpdateInstallOutcome::ManualActionRequired(format!(
                "Downloaded {fname}. Run: sudo apt install {}",
                installer_path.display()
            )));
        }
        if fname.ends_with(".sh") {
            let status = tokio::process::Command::new("sh")
                .arg(installer_path)
                .status()
                .await?;
            if !status.success() {
                return Err(CoreError::InvalidState(format!(
                    "Installer script failed (exit {:?}).",
                    status.code()
                )));
            }
            if let Some(exe) = resolve_relaunch_executable(fname) {
                spawn_relaunch_detached(&exe)?;
                return Ok(UpdateInstallOutcome::Restarting(format!(
                    "Updated via {fname} — restarting OxideMC..."
                )));
            }
            return Ok(UpdateInstallOutcome::ManualActionRequired(format!(
                "Installed {fname}. Please reopen OxideMC."
            )));
        }
    }

    #[cfg(target_os = "windows")]
    {
        if fname.ends_with(".exe") {
            launch_windows_self_updater_handoff(installer_path)?;
            return Ok(UpdateInstallOutcome::Restarting(format!(
                "Installing {fname} — OxideMC will restart automatically..."
            )));
        }
    }

    #[cfg(target_os = "macos")]
    {
        if fname.ends_with(".pkg") {
            let status = tokio::process::Command::new("open")
                .arg("-W")
                .arg(installer_path)
                .status()
                .await?;
            if status.success() && Path::new("/Applications/OxideMC.app").exists() {
                let _ = std::process::Command::new("open")
                    .args(["-n", "/Applications/OxideMC.app"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                return Ok(UpdateInstallOutcome::Restarting(format!(
                    "Updated via {fname} — restarting OxideMC..."
                )));
            }
        } else if fname.ends_with(".dmg") {
            std::process::Command::new("open")
                .arg(installer_path)
                .spawn()?;
            return Ok(UpdateInstallOutcome::ManualActionRequired(format!(
                "Opened macOS disk image ({fname})."
            )));
        }
    }

    Ok(UpdateInstallOutcome::ManualActionRequired(format!(
        "Downloaded installer to: {}",
        installer_path.display()
    )))
}

/// Launch the downloaded OS installer cleanly (legacy non-waiting helper).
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
                    "Launched system installer (pkexec apt-get) for {fname}. Restart OxideMC once finished."
                ));
            }
            return Ok(format!(
                "Downloaded {fname}. Run: sudo apt install {}",
                installer_path.display()
            ));
        }
        if fname.ends_with(".sh") {
            std::process::Command::new("sh")
                .arg(installer_path)
                .spawn()?;
            return Ok(format!(
                "Running installer {fname}. Restart OxideMC once finished."
            ));
        }
    }

    #[cfg(target_os = "windows")]
    {
        if fname.ends_with(".exe") {
            use std::os::windows::process::CommandExt;
            std::process::Command::new(installer_path)
                .arg("/SILENT")
                .creation_flags(0x0800_0000)
                .spawn()?;
            return Ok(format!("Running Windows installer ({fname})..."));
        }
    }

    #[cfg(target_os = "macos")]
    {
        if fname.ends_with(".pkg") || fname.ends_with(".dmg") {
            std::process::Command::new("open")
                .arg(installer_path)
                .spawn()?;
            return Ok(format!("Opened macOS installer ({fname})."));
        }
    }

    Ok(format!(
        "Downloaded installer to: {}",
        installer_path.display()
    ))
}

pub fn parse_sha256_for_file(sums_body: &str, filename: &str) -> Option<String> {
    for raw_line in sums_body.lines() {
        let line = raw_line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        if name.trim_start_matches('*') == filename
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Cross-platform helper returning the PowerShell updater handoff script used on Windows.
/// Reads every path from environment variables (zero shell/quote injection even for Unicode paths or spaces)
/// and avoids assigning to PowerShell automatic variables.
#[cfg(any(target_os = "windows", test))]
fn build_windows_updater_ps1() -> &'static str {
    concat!(
        "$ParentPid = [int]$env:OXIDE_PARENT_PID\r\n",
        "$InstallerPath = $env:OXIDE_INSTALLER\r\n",
        "$AppDir = $env:OXIDE_APP_DIR\r\n",
        "$NeedAdmin = $env:OXIDE_ELEVATE\r\n",
        "if ($ParentPid -gt 0) {\r\n",
        "  try { Wait-Process -Id $ParentPid -Timeout 15 -ErrorAction SilentlyContinue } catch {}\r\n",
        "}\r\n",
        "Start-Sleep -Milliseconds 350\r\n",
        "$InstallArgs = @('/SILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CLOSEAPPLICATIONS', '/FORCECLOSEAPPLICATIONS')\r\n",
        "if (-not [string]::IsNullOrWhiteSpace($AppDir)) {\r\n",
        "  $InstallArgs += ('/DIR=\"' + $AppDir + '\"')\r\n",
        "}\r\n",
        "$Proc = $null\r\n",
        "try {\r\n",
        "  if ($NeedAdmin -eq '1') {\r\n",
        "    $Proc = Start-Process -FilePath $InstallerPath -ArgumentList $InstallArgs -Verb RunAs -Wait -PassThru\r\n",
        "  } else {\r\n",
        "    $Proc = Start-Process -FilePath $InstallerPath -ArgumentList $InstallArgs -Wait -PassThru\r\n",
        "  }\r\n",
        "} catch {\r\n",
        "  # Fallback to UAC elevation if Inno Setup still requested admin rights (ERROR_ELEVATION_REQUIRED)\r\n",
        "  try {\r\n",
        "    $Proc = Start-Process -FilePath $InstallerPath -ArgumentList $InstallArgs -Verb RunAs -Wait -PassThru\r\n",
        "  } catch {}\r\n",
        "}\r\n",
        "$ExePath = if (-not [string]::IsNullOrWhiteSpace($AppDir)) { Join-Path $AppDir 'oxidemc.exe' } else { '' }\r\n",
        "if ($Proc -and $Proc.ExitCode -eq 0 -and -not [string]::IsNullOrWhiteSpace($ExePath) -and (Test-Path $ExePath)) {\r\n",
        "  Start-Sleep -Milliseconds 250\r\n",
        "  Start-Process -FilePath $ExePath\r\n",
        "}\r\n",
    )
}

#[cfg(target_os = "windows")]
fn is_dir_writable_without_elevation(dir: &Path) -> bool {
    let probe = dir.join(format!(".oxidemc-write-probe-{}.tmp", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(f) => {
            drop(f);
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Spawn a detached hidden PowerShell updater handoff on Windows so:
/// 1. The current `oxidemc.exe` exits FIRST (releasing `.exe` & `oxidemc_native.dll` locks cleanly).
/// 2. UAC elevation (`-Verb RunAs`) is used cleanly whenever installed under `Program Files`, avoiding `os error 740`.
/// 3. `oxidemc.exe` auto-relaunches reliably after Inno Setup exits with code 0.
#[cfg(target_os = "windows")]
fn launch_windows_self_updater_handoff(installer_path: &Path) -> CoreResult<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    let app_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    let needs_admin =
        !app_dir.as_os_str().is_empty() && !is_dir_writable_without_elevation(&app_dir);

    let script_dir = installer_path.parent().unwrap_or_else(|| Path::new("."));
    let script_path = script_dir.join("oxidemc-apply-update.ps1");
    crate::security::write_file_atomic(&script_path, build_windows_updater_ps1().as_bytes())?;

    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script_path)
        .env("OXIDE_PARENT_PID", std::process::id().to_string())
        .env("OXIDE_INSTALLER", installer_path)
        .env("OXIDE_APP_DIR", &app_dir)
        .env("OXIDE_ELEVATE", if needs_admin { "1" } else { "0" })
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_version_newer("0.3.0", "0.4.0"));
        assert!(is_version_newer("0.4.0", "v0.4.1"));
        assert!(is_version_newer("0.9.9", "1.0.0"));
        assert!(is_version_newer("0.15.0-alpha.1", "0.15.0-beta.1"));
        assert!(is_version_newer("0.15.0-beta.1", "0.15.0-beta.2"));
        assert!(is_version_newer("0.15.0-beta.2", "0.15.0-beta.10"));
        assert!(is_version_newer("0.15.0-beta.10", "0.15.0-rc.1"));
        assert!(is_version_newer("0.15.0-rc.1", "0.15.0"));
        assert!(is_version_newer("0.15.0-alpha", "0.15.0-alpha.1"));
        assert!(!is_version_newer("0.15.0", "0.15.0-rc.9"));
        assert!(!is_version_newer("0.4.0", "0.4.0"));
        assert!(!is_version_newer("0.4.1", "0.4.0"));
        assert!(!is_version_newer(
            "0.15.0-beta.1+build.1",
            "0.15.0-beta.1+build.2"
        ));
        assert!(parse_semver_full("0.15.0-beta.01").is_none());
        assert!(parse_semver_full("0.15.0-").is_none());
    }

    #[test]
    fn channel_selection_filters_drafts_and_prereleases() {
        let mk = |tag: &str, draft: bool, pre: bool| ReleaseCandidate {
            tag_name: tag.to_string(),
            html_url: format!("https://github.com/{GITHUB_REPO}/releases/tag/{tag}"),
            body: String::new(),
            draft,
            prerelease: pre,
            assets: vec![],
        };
        let list = vec![
            mk("v0.16.0-alpha.1", true, true),
            mk("v0.15.0-beta.2", false, true),
            mk("v0.15.0-rc.1", false, true),
            mk("v0.14.0", false, false),
        ];

        // Stable channel skips prereleases and drafts
        assert!(select_best_release(&list, "0.14.0", UpdateChannel::Stable).is_none());

        // PreRelease channel picks highest non-draft prerelease (rc.1 > beta.2)
        let pre = select_best_release(&list, "0.15.0-beta.1", UpdateChannel::PreRelease).unwrap();
        assert_eq!(pre.latest_version, "0.15.0-rc.1");
        assert!(pre.prerelease);

        // Once stable 0.15.0 ships, both channels see it and prefer stable over 0.15.0-rc.1
        let mut with_stable = list;
        with_stable.push(mk("v0.15.0", false, false));
        let st = select_best_release(&with_stable, "0.15.0-rc.1", UpdateChannel::Stable).unwrap();
        assert_eq!(st.latest_version, "0.15.0");
        assert!(!st.prerelease);
        let pre2 =
            select_best_release(&with_stable, "0.15.0-rc.1", UpdateChannel::PreRelease).unwrap();
        assert_eq!(pre2.latest_version, "0.15.0");
        assert!(!pre2.prerelease);
    }

    #[test]
    fn parses_sha256sums_correctly() {
        let hash = "a".repeat(64);
        let body = format!("{hash}  oxidemc_0.4.0_amd64.deb\n");
        assert_eq!(
            parse_sha256_for_file(&body, "oxidemc_0.4.0_amd64.deb"),
            Some(hash.clone())
        );
        assert_eq!(parse_sha256_for_file(&body, "other.deb"), None);
        // Handles UTF-8 BOM, CRLF, and rejects non-hex garbage
        let win_body = format!("\u{feff}{hash} *oxidemc-0.9.0-windows-x86_64-setup.exe\r\n");
        assert_eq!(
            parse_sha256_for_file(&win_body, "oxidemc-0.9.0-windows-x86_64-setup.exe"),
            Some(hash)
        );
        let bad_hex = format!("{}  oxidemc.exe\n", "z".repeat(64));
        assert_eq!(parse_sha256_for_file(&bad_hex, "oxidemc.exe"), None);

        // Ensure Windows PowerShell handoff script passes paths safely via env vars
        let ps1 = build_windows_updater_ps1();
        assert!(ps1.contains("$env:OXIDE_INSTALLER"));
        assert!(ps1.contains("Wait-Process"));
        assert!(ps1.contains("-Verb RunAs"));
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

    #[test]
    fn strips_linux_deleted_exe_suffix() {
        let p = Path::new("/usr/bin/oxidemc (deleted)");
        assert_eq!(
            strip_deleted_exe_suffix(p),
            PathBuf::from("/usr/bin/oxidemc")
        );
        let p2 = Path::new("/usr/bin/oxidemc");
        assert_eq!(
            strip_deleted_exe_suffix(p2),
            PathBuf::from("/usr/bin/oxidemc")
        );
    }
}
