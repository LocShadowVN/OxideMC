use crate::download::{DownloadProgress, DownloadTask, download_file};
use crate::{CoreError, CoreResult};
use flate2::read::GzDecoder;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LibcFlavor {
    Glibc,
    Musl,
    Other,
}

impl std::fmt::Display for LibcFlavor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LibcFlavor::Glibc => f.write_str("glibc"),
            LibcFlavor::Musl => f.write_str("musl"),
            LibcFlavor::Other => f.write_str("native"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeHealthReport {
    pub healthy: bool,
    pub libc: LibcFlavor,
    pub missing_libs: Vec<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JavaRuntime {
    pub major_version: u32,
    pub full_version: String,
    pub path: PathBuf,
    pub managed: bool,
}

/// Detect Linux libc flavor so Adoptium downloads glibc (`linux`) vs musl (`alpine-linux`) cleanly.
pub fn detect_libc_flavor() -> LibcFlavor {
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/lib") {
            for e in entries.flatten() {
                if e.file_name().to_string_lossy().starts_with("ld-musl-") {
                    return LibcFlavor::Musl;
                }
            }
        }
        if let Ok(out) = Command::new("ldd").arg("--version").output() {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
            .to_ascii_lowercase();
            if text.contains("musl") {
                return LibcFlavor::Musl;
            }
        }
        LibcFlavor::Glibc
    }
    #[cfg(not(target_os = "linux"))]
    {
        LibcFlavor::Other
    }
}

/// Audit a Java runtime binary for missing shared libraries (`ldd` on Linux) without touching system packages.
pub fn audit_runtime_dependencies(java_bin: &Path) -> RuntimeHealthReport {
    let libc = detect_libc_flavor();
    #[cfg(not(target_os = "linux"))]
    {
        let _ = java_bin;
        return RuntimeHealthReport {
            healthy: true,
            libc,
            missing_libs: Vec::new(),
            hint: "Portable runtime OK.".to_string(),
        };
    }

    #[cfg(target_os = "linux")]
    {
        let mut targets = vec![java_bin.to_path_buf()];
        if let Some(java_home) = java_bin.parent().and_then(|p| p.parent()) {
            let awt = java_home.join("lib").join("libawt_xawt.so");
            if awt.exists() {
                targets.push(awt);
            }
        }

        let mut missing = Vec::new();
        for target in targets {
            if let Ok(out) = Command::new("ldd").arg(&target).output() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                for line in stdout.lines() {
                    if line.contains("=> not found")
                        && let Some(lib) = line.split_whitespace().next()
                        && !missing.iter().any(|m| m == lib)
                    {
                        missing.push(lib.to_string());
                    }
                }
            }
        }

        if missing.is_empty() {
            RuntimeHealthReport {
                healthy: true,
                libc,
                missing_libs: Vec::new(),
                hint: format!("Portable isolated JRE healthy ({libc}) — zero apt/dpkg conflicts."),
            }
        } else {
            let mut pkgs = Vec::new();
            for lib in &missing {
                let pkg = if lib.contains("libXrender") {
                    "libxrender1"
                } else if lib.contains("libXtst") {
                    "libxtst6"
                } else if lib.contains("libXi") {
                    "libxi6"
                } else if lib.contains("libasound") {
                    "libasound2t64"
                } else if lib.contains("libfreetype") {
                    "libfreetype6"
                } else if lib.contains("libfontconfig") {
                    "libfontconfig1"
                } else {
                    continue;
                };
                if !pkgs.contains(&pkg) {
                    pkgs.push(pkg);
                }
            }
            let hint = if pkgs.is_empty() {
                format!("Missing shared libs: {}", missing.join(", "))
            } else {
                format!(
                    "Missing minimal runtime libs ({}). On Debian/Ubuntu install only: sudo apt install {}",
                    missing.join(", "),
                    pkgs.join(" ")
                )
            };
            RuntimeHealthReport {
                healthy: false,
                libc,
                missing_libs: missing,
                hint,
            }
        }
    }
}

/// Determine required Java major version for a given Minecraft version.
/// Supports both modern year-based versions (26.x+ -> Java 25) and classic 1.x versions.
pub fn required_java_major(mc_version: &str, manifest_major: Option<u32>) -> u32 {
    if let Some(m) = manifest_major {
        return m;
    }
    let trimmed = mc_version.trim();
    // Year-based snapshots like 26w14a+ require Java 25
    if let Some((year_str, _)) = trimmed.split_once('w')
        && let Ok(yr) = year_str.parse::<u32>()
    {
        if yr >= 26 {
            return 25;
        }
        if yr >= 24 {
            return 21;
        }
    }
    let parts: Vec<u32> = trimmed
        .split(['.', '-', '_'])
        .filter_map(|p| p.parse::<u32>().ok())
        .collect();
    if let Some(&major) = parts.first() {
        // Year-based Minecraft releases starting in 2026 (26.1, 26.2, 26.3, 27.x, ...)
        if major >= 26 {
            return 25;
        }
        if major == 1 && parts.len() >= 2 {
            let minor = parts[1];
            let patch = parts.get(2).copied().unwrap_or(0);
            if minor >= 21 || (minor == 20 && patch >= 5) {
                return 21;
            }
            if minor >= 17 {
                return 17;
            }
            return 8;
        }
    }
    25
}

fn java_binary_name() -> &'static str {
    if cfg!(windows) { "java.exe" } else { "java" }
}

/// Discover all usable Java runtimes (launcher-managed Adoptium runtimes + system JVMs).
pub fn discover_java_runtimes(runtimes_dir: &Path) -> Vec<JavaRuntime> {
    let mut candidates: Vec<(PathBuf, bool)> = Vec::new();

    // 1. Launcher-managed runtimes
    if runtimes_dir.exists()
        && let Ok(entries) = std::fs::read_dir(runtimes_dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir()
                && let Some(bin) = find_java_bin_under(&path)
            {
                candidates.push((bin, true));
            }
        }
    }

    // 2. JAVA_HOME
    if let Ok(jh) = std::env::var("JAVA_HOME") {
        let p = PathBuf::from(jh).join("bin").join(java_binary_name());
        if p.exists() {
            candidates.push((p, false));
        }
    }

    // 3. Common OS locations
    #[cfg(target_os = "linux")]
    {
        for base in ["/usr/lib/jvm", "/usr/java", "/opt/java"] {
            let p = Path::new(base);
            if p.exists()
                && let Ok(entries) = std::fs::read_dir(p)
            {
                for entry in entries.flatten() {
                    let bin = entry.path().join("bin").join("java");
                    if bin.exists() {
                        candidates.push((bin, false));
                    }
                }
            }
        }
        let sys = PathBuf::from("/usr/bin/java");
        if sys.exists() {
            candidates.push((sys, false));
        }
    }

    #[cfg(target_os = "macos")]
    {
        let base = Path::new("/Library/Java/JavaVirtualMachines");
        if let Ok(entries) = std::fs::read_dir(base) {
            for entry in entries.flatten() {
                let bin = entry.path().join("Contents/Home/bin/java");
                if bin.exists() {
                    candidates.push((bin, false));
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        for base in [
            r"C:\Program Files\Eclipse Adoptium",
            r"C:\Program Files\Java",
            r"C:\Program Files\Microsoft",
        ] {
            let p = Path::new(base);
            if let Ok(entries) = std::fs::read_dir(p) {
                for entry in entries.flatten() {
                    let bin = entry.path().join("bin").join("java.exe");
                    if bin.exists() {
                        candidates.push((bin, false));
                    }
                }
            }
        }
    }

    let mut seen = std::collections::HashSet::new();
    let mut found = Vec::new();
    for (bin, managed) in candidates {
        let canonical = std::fs::canonicalize(&bin).unwrap_or(bin);
        if !seen.insert(canonical.clone()) {
            continue;
        }
        if let Some((major, full)) = probe_java_version(&canonical) {
            found.push(JavaRuntime {
                major_version: major,
                full_version: full,
                path: canonical,
                managed,
            });
        }
    }
    found.sort_by(|a, b| {
        b.managed
            .cmp(&a.managed)
            .then_with(|| b.major_version.cmp(&a.major_version))
    });
    found
}

pub fn probe_java_version(java_bin: &Path) -> Option<(u32, String)> {
    let mut cmd = Command::new(java_bin);
    cmd.arg("-version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: prevent console flash on Windows
    }
    let output = cmd.output().ok()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let combined = format!("{stderr}\n{stdout}");
    parse_java_version_output(&combined)
}

pub fn parse_java_version_output(text: &str) -> Option<(u32, String)> {
    for line in text.lines() {
        if let Some(start) = line.find('"') {
            let rest = &line[start + 1..];
            if let Some(end) = rest.find('"') {
                let ver = &rest[..end];
                let mut parts = ver.split(['.', '_', '+', '-']);
                let first: u32 = parts.next()?.parse().ok()?;
                let major = if first == 1 {
                    parts.next()?.parse().ok()?
                } else {
                    first
                };
                return Some((major, ver.to_string()));
            }
        }
    }
    None
}

pub fn select_best_java(runtimes: &[JavaRuntime], required_major: u32) -> Option<JavaRuntime> {
    if let Some(exact) = runtimes.iter().find(|r| r.major_version == required_major) {
        return Some(exact.clone());
    }
    // For modern MC (17+), a newer LTS often works if exact is missing; for Java 8 keep exact if possible.
    if required_major >= 17 {
        runtimes
            .iter()
            .filter(|r| r.major_version >= required_major)
            .min_by_key(|r| r.major_version)
            .cloned()
    } else {
        None
    }
}

pub fn find_java_bin_under(dir: &Path) -> Option<PathBuf> {
    find_java_bin_under_depth(dir, 2)
}

fn find_java_bin_under_depth(dir: &Path, depth_left: usize) -> Option<PathBuf> {
    let direct = dir.join("bin").join(java_binary_name());
    if direct.exists() {
        return Some(direct);
    }
    let macos = dir.join("Contents/Home/bin").join(java_binary_name());
    if macos.exists() {
        return Some(macos);
    }
    if depth_left == 0 {
        return None;
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir()
                && let Some(found) = find_java_bin_under_depth(&p, depth_left - 1)
            {
                return Some(found);
            }
        }
    }
    None
}

fn adoptium_os_arch() -> (&'static str, &'static str, &'static str) {
    let os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else if detect_libc_flavor() == LibcFlavor::Musl {
        "alpine-linux"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x64"
    };
    let ext = if cfg!(target_os = "windows") {
        "zip"
    } else {
        "tar.gz"
    };
    (os, arch, ext)
}

/// Download and unpack an isolated portable Eclipse Adoptium Temurin runtime (8, 17, 21, or 25) in 100% pure Rust.
/// Never touches system apt/dpkg packages, avoiding Debian/Linux dependency hell.
/// Automatically falls back from JRE to JDK if a newly released GA (e.g. Java 25) only ships JDK for this platform.
pub async fn install_adoptium_jre(
    http: &Client,
    runtimes_dir: &Path,
    major_version: u32,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<JavaRuntime> {
    let (os, arch, ext) = adoptium_os_arch();
    let jre_url = format!(
        "https://api.adoptium.net/v3/binary/latest/{major_version}/ga/{os}/{arch}/jre/hotspot/normal/eclipse"
    );
    let jdk_url = format!(
        "https://api.adoptium.net/v3/binary/latest/{major_version}/ga/{os}/{arch}/jdk/hotspot/normal/eclipse"
    );
    crate::security::validate_https_url(&jre_url, Some(crate::security::TRUSTED_JAVA_HOSTS))?;
    crate::security::validate_https_url(&jdk_url, Some(crate::security::TRUSTED_JAVA_HOSTS))?;

    let dest_dir = runtimes_dir.join(format!("temurin-{major_version}"));
    if let Some(existing) = find_java_bin_under(&dest_dir)
        && let Some((major, full)) = probe_java_version(&existing)
    {
        return Ok(JavaRuntime {
            major_version: major,
            full_version: full,
            path: existing,
            managed: true,
        });
    }

    tokio::fs::create_dir_all(&dest_dir).await?;
    let archive_path = runtimes_dir.join(format!("temurin-{major_version}.{ext}"));

    if let Some(tx) = &progress_tx {
        let _ = tx.send(DownloadProgress {
            completed_files: 0,
            total_files: 2,
            downloaded_bytes: 0,
            current_label: format!(
                "Downloading portable Adoptium Java {major_version} ({os}/{arch})..."
            ),
        });
    }

    let jre_task = DownloadTask {
        url: jre_url,
        dest: archive_path.clone(),
        checksum: None,
        expected_size: None,
        label: format!("Adoptium Java {major_version} JRE"),
    };
    if let Err(jre_err) = download_file(http, &jre_task, None).await {
        tracing::warn!(
            "Adoptium JRE {major_version} unavailable ({jre_err}); falling back to portable JDK {major_version}"
        );
        let jdk_task = DownloadTask {
            url: jdk_url,
            dest: archive_path.clone(),
            checksum: None,
            expected_size: None,
            label: format!("Adoptium Java {major_version} JDK"),
        };
        download_file(http, &jdk_task, None).await?;
    }

    if let Some(tx) = &progress_tx {
        let _ = tx.send(DownloadProgress {
            completed_files: 1,
            total_files: 2,
            downloaded_bytes: 0,
            current_label: format!("Extracting Java {major_version}..."),
        });
    }

    let dest_clone = dest_dir.clone();
    let archive_clone = archive_path.clone();
    let is_zip = ext == "zip";

    tokio::task::spawn_blocking(move || -> CoreResult<()> {
        if is_zip {
            let file = std::fs::File::open(&archive_clone)?;
            let mut archive = zip::ZipArchive::new(file)?;
            if archive.len() > crate::security::MAX_ARCHIVE_ENTRIES {
                return Err(CoreError::InvalidState(
                    "Java ZIP archive exceeded maximum entry limit".to_string(),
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
                let out_path = crate::modrinth::safe_join(&dest_clone, &rel_str)?;
                if entry.is_dir() {
                    std::fs::create_dir_all(&out_path)?;
                } else {
                    if let Some(p) = out_path.parent() {
                        std::fs::create_dir_all(p)?;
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
        } else {
            let file = std::fs::File::open(&archive_clone)?;
            let gz = GzDecoder::new(file);
            let mut tar = tar::Archive::new(gz);
            let mut total_written = 0u64;
            let mut count = 0usize;
            for entry_res in tar.entries()? {
                let mut entry = entry_res?;
                count += 1;
                if count > crate::security::MAX_ARCHIVE_ENTRIES {
                    return Err(CoreError::InvalidState(
                        "Java TAR archive exceeded maximum entry limit".to_string(),
                    ));
                }
                let etype = entry.header().entry_type();
                if !(etype.is_file() || etype.is_dir() || etype.is_symlink()) {
                    continue;
                }
                let raw_path = entry.path()?.into_owned();
                let rel_str = raw_path.to_string_lossy().replace('\\', "/");
                let out_path = crate::modrinth::safe_join(&dest_clone, &rel_str)?;
                if etype.is_dir() {
                    std::fs::create_dir_all(&out_path)?;
                } else if etype.is_symlink() {
                    // Only permit relative symlinks that stay inside dest_clone
                    if let Ok(Some(link)) = entry.link_name()
                        && !link.is_absolute()
                        && let Some(parent) = out_path.parent()
                    {
                        let link_str = link.to_string_lossy().replace('\\', "/");
                        if !link_str.contains("..") {
                            let _ = std::fs::create_dir_all(parent);
                            let _ = std::fs::remove_file(&out_path);
                            #[cfg(unix)]
                            let _ = std::os::unix::fs::symlink(link.as_ref(), &out_path);
                        }
                    }
                } else {
                    if let Some(p) = out_path.parent() {
                        std::fs::create_dir_all(p)?;
                    }
                    let mut out_file = std::fs::File::create(&out_path)?;
                    crate::security::copy_limited(
                        &mut entry,
                        &mut out_file,
                        crate::security::MAX_ARCHIVE_FILE_BYTES,
                        &mut total_written,
                        crate::security::MAX_ARCHIVE_TOTAL_BYTES,
                    )?;
                    #[cfg(unix)]
                    if let Ok(mode) = entry.header().mode() {
                        use std::os::unix::fs::PermissionsExt;
                        let safe_mode = (mode & 0o755) | 0o600;
                        let _ = std::fs::set_permissions(
                            &out_path,
                            std::fs::Permissions::from_mode(safe_mode),
                        );
                    }
                }
            }
        }
        let _ = std::fs::remove_file(&archive_clone);
        Ok(())
    })
    .await
    .map_err(|e| CoreError::InvalidState(format!("Extract task failed: {e}")))??;

    if let Some(tx) = &progress_tx {
        let _ = tx.send(DownloadProgress {
            completed_files: 2,
            total_files: 2,
            downloaded_bytes: 0,
            current_label: format!("Java {major_version} installed!"),
        });
    }

    let java_bin = find_java_bin_under(&dest_dir).ok_or_else(|| {
        CoreError::NotFound(format!(
            "Could not find java binary after extracting to {}",
            dest_dir.display()
        ))
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&java_bin) {
            let mut perms = meta.permissions();
            if perms.mode() & 0o111 == 0 {
                perms.set_mode(perms.mode() | 0o755);
                let _ = std::fs::set_permissions(&java_bin, perms);
            }
        }
    }

    let health = audit_runtime_dependencies(&java_bin);
    if !health.healthy {
        tracing::warn!(
            "Java {major_version} runtime dependency notice: {}",
            health.hint
        );
    }

    let (major, full) =
        probe_java_version(&java_bin).unwrap_or((major_version, format!("{major_version}.0")));

    Ok(JavaRuntime {
        major_version: major,
        full_version: full,
        path: java_bin,
        managed: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_version_requirement_mapping() {
        assert_eq!(required_java_major("26.3", None), 25);
        assert_eq!(required_java_major("26.1", None), 25);
        assert_eq!(required_java_major("26w14a", None), 25);
        assert_eq!(required_java_major("1.21.4", None), 21);
        assert_eq!(required_java_major("1.20.6", None), 21);
        assert_eq!(required_java_major("1.20.4", None), 17);
        assert_eq!(required_java_major("1.18.2", None), 17);
        assert_eq!(required_java_major("1.16.5", None), 8);
        assert_eq!(required_java_major("1.12.2", None), 8);
        assert_eq!(required_java_major("26.3", Some(25)), 25);
    }

    #[test]
    fn parses_standard_java_version_outputs() {
        let out25 = "openjdk version \"25.0.1\" 2025-10-21 LTS\nOpenJDK Runtime Environment Temurin-25.0.1+8";
        assert_eq!(
            parse_java_version_output(out25),
            Some((25, "25.0.1".into()))
        );

        let out21 = "openjdk version \"21.0.5\" 2024-10-15 LTS\nOpenJDK Runtime Environment";
        assert_eq!(
            parse_java_version_output(out21),
            Some((21, "21.0.5".into()))
        );

        let out8 = "java version \"1.8.0_422\"\nJava(TM) SE Runtime Environment";
        assert_eq!(
            parse_java_version_output(out8),
            Some((8, "1.8.0_422".into()))
        );
    }
}
