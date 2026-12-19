//! Security helpers: HTTPS/SSRF URL validation, Zip Bomb / symlink-escape protection,
//! private credential persistence (`0600`), JVM flag safety checks, and log secret redaction.

use crate::{CoreError, CoreResult};
use std::io::{Read, Write};
use std::net::IpAddr;
use std::path::Path;

/// Maximum decompressed bytes allowed for a single file inside an untrusted archive (256 MiB).
pub const MAX_ARCHIVE_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// Maximum total decompressed bytes allowed across an untrusted archive (2 GiB).
pub const MAX_ARCHIVE_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Maximum file entries allowed in an untrusted archive.
pub const MAX_ARCHIVE_ENTRIES: usize = 10_000;

/// Trusted HTTPS CDN hosts allowed for remote file downloads inside imported `.mrpack` modpacks.
pub const TRUSTED_MRPACK_HOSTS: &[&str] = &[
    "cdn.modrinth.com",
    "cdn-raw.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "edge.forgecdn.net",
    "mediafilez.forgecdn.net",
];

/// Trusted HTTPS hosts for OxideMC self-updater artifacts.
pub const TRUSTED_UPDATER_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// Trusted HTTPS hosts for CurseForge API file/modpack downloads.
pub const TRUSTED_CURSEFORGE_HOSTS: &[&str] = &[
    "edge.forgecdn.net",
    "mediafilez.forgecdn.net",
    "media.forgecdn.net",
    "cdn.modrinth.com",
];

/// Trusted HTTPS hosts for cached mod icons & player skin head avatars.
pub const TRUSTED_IMAGE_HOSTS: &[&str] = &[
    "cdn.modrinth.com",
    "cdn-raw.modrinth.com",
    "media.forgecdn.net",
    "mediafilez.forgecdn.net",
    "edge.forgecdn.net",
    "mc-heads.net",
    "crafatar.com",
    "minotar.net",
    "textures.minecraft.net",
    "github.com",
    "raw.githubusercontent.com",
];

/// Trusted HTTPS hosts for portable Java runtime downloads (Eclipse Adoptium).
pub const TRUSTED_JAVA_HOSTS: &[&str] = &[
    "api.adoptium.net",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// Validate a URL before passing it to the OS desktop opener (`open::that`).
/// Blocks `file://`, `javascript:`, command schemes, whitespace/control characters, and SSRF hosts.
pub fn validate_external_browser_url(url: &str) -> CoreResult<()> {
    if url.len() > 2048 || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(CoreError::InvalidState(
            "Blocked malformed external URL".to_string(),
        ));
    }
    validate_https_url(url, None)
}

/// Verify basic image file header magic bytes (PNG, JPEG, GIF, WebP, ICO).
pub fn is_valid_image_magic(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    // PNG
    bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])
        // JPEG
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        // GIF
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        // WebP (RIFF....WEBP)
        || (bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP")
        // ICO
        || bytes.starts_with(&[0x00, 0x00, 0x01, 0x00])
}

/// Returns `true` when an I/O error looks like a transient Windows AV / sharing / overwrite lock
/// (`ERROR_ACCESS_DENIED` = 5, `ERROR_SHARING_VIOLATION` = 32, or `ERROR_ALREADY_EXISTS` = 183).
fn is_transient_rename_err(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::AlreadyExists
    ) || matches!(err.raw_os_error(), Some(5) | Some(32) | Some(183))
}

/// Cross-platform atomic file rename with short exponential backoff for transient Windows Defender / AV file locks.
pub fn rename_with_retry(src: &Path, dst: &Path) -> std::io::Result<()> {
    let delays_ms = [30u64, 60, 100, 150, 200, 300, 400, 500];
    for (attempt, &delay) in delays_ms.iter().enumerate() {
        match std::fs::rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(err) if is_transient_rename_err(&err) && attempt + 1 < delays_ms.len() => {
                #[cfg(windows)]
                if dst.exists() {
                    let _ = std::fs::remove_file(dst);
                }
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
            Err(err) => return Err(err),
        }
    }
    std::fs::rename(src, dst)
}

/// Async version of `rename_with_retry` for download `.part` swaps on Windows/Linux/macOS.
pub async fn rename_with_retry_async(src: &Path, dst: &Path) -> std::io::Result<()> {
    let delays_ms = [30u64, 60, 100, 150, 200, 300, 400, 500];
    for (attempt, &delay) in delays_ms.iter().enumerate() {
        match tokio::fs::rename(src, dst).await {
            Ok(()) => return Ok(()),
            Err(err) if is_transient_rename_err(&err) && attempt + 1 < delays_ms.len() => {
                #[cfg(windows)]
                if dst.exists() {
                    let _ = tokio::fs::remove_file(dst).await;
                }
                tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
            }
            Err(err) => return Err(err),
        }
    }
    tokio::fs::rename(src, dst).await
}

/// Atomically write a regular config/metadata file via temp file + retryable rename to prevent corruption.
pub fn write_file_atomic(path: &Path, content: &[u8]) -> CoreResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!(".{fname}.{}.tmp", std::process::id()));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(content)?;
    f.sync_all()?;
    drop(f);
    if let Err(err) = rename_with_retry(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

/// Extract the lowercase host portion from an `https://host[:port]/...` URL without adding extra crate dependencies.
pub fn parse_https_host(url: &str) -> CoreResult<String> {
    let rest = url.strip_prefix("https://").ok_or_else(|| {
        CoreError::InvalidState(format!("Blocked non-HTTPS URL for security: {url}"))
    })?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(CoreError::InvalidState(format!(
            "Invalid or credential-bearing URL authority: {url}"
        )));
    }
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        bracketed
            .split(']')
            .next()
            .ok_or_else(|| CoreError::InvalidState(format!("Malformed IPv6 host in URL: {url}")))?
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let host_lower = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host_lower.is_empty() {
        return Err(CoreError::InvalidState(format!("Empty host in URL: {url}")));
    }
    Ok(host_lower)
}

/// Returns `true` if a host string refers to localhost, a `.local`/`.internal` name, or a private/loopback/link-local IP.
pub fn is_private_or_local_host(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h == "localhost"
        || h.ends_with(".localhost")
        || h.ends_with(".local")
        || h.ends_with(".internal")
        || h == "metadata.google.internal"
    {
        return true;
    }
    if let Ok(ip) = h.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_broadcast()
                    || v4.is_unspecified()
                    || v4.is_multicast()
                    // CGNAT 100.64.0.0/10
                    || (v4.octets()[0] == 100 && (v4.octets()[1] & 0b1100_0000) == 64)
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00 // ULA fc00::/7
                    || (v6.segments()[0] & 0xffc0) == 0xfe80 // Link-local fe80::/10
            }
        };
    }
    false
}

/// Validate that `url` uses HTTPS, does not point to private/local/SSRF hosts,
/// and (when `allowed_hosts` is `Some`) matches one of the allowed exact domains.
pub fn validate_https_url(url: &str, allowed_hosts: Option<&[&str]>) -> CoreResult<()> {
    let host = parse_https_host(url)?;
    if is_private_or_local_host(&host) {
        return Err(CoreError::InvalidState(format!(
            "Blocked private/local network URL (SSRF protection): {url}"
        )));
    }
    if let Some(allow) = allowed_hosts {
        let ok = allow
            .iter()
            .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")));
        if !ok {
            return Err(CoreError::InvalidState(format!(
                "Blocked untrusted download host '{host}' in URL: {url}"
            )));
        }
    }
    Ok(())
}

/// Returns `true` if a ZIP entry encodes a Unix symlink (`S_IFLNK = 0o120000`).
pub fn is_zip_symlink(unix_mode: Option<u32>) -> bool {
    unix_mode.is_some_and(|m| (m & 0o170000) == 0o120000)
}

/// Copy bytes from a ZIP entry with strict per-file and cumulative decompression caps (Zip Bomb protection).
pub fn copy_limited<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    max_file_bytes: u64,
    total_written: &mut u64,
    max_total_bytes: u64,
) -> CoreResult<u64> {
    let mut buf = [0u8; 16 * 1024];
    let mut file_bytes = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let n64 = n as u64;
        file_bytes = file_bytes.saturating_add(n64);
        *total_written = total_written.saturating_add(n64);
        if file_bytes > max_file_bytes || *total_written > max_total_bytes {
            return Err(CoreError::InvalidState(
                "Archive rejected: decompressed size exceeded safety limit (possible Zip Bomb)"
                    .to_string(),
            ));
        }
        writer.write_all(&buf[..n])?;
    }
    Ok(file_bytes)
}

/// Atomically write sensitive data (e.g. `accounts.json`) with owner-only `0600` permissions on Unix.
pub fn write_private_file_atomic(path: &Path, content: &[u8]) -> CoreResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("secret");
    let tmp = path.with_file_name(format!(".{fname}.{}.tmp.sec", std::process::id()));

    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(content)?;
        f.sync_all()?;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }

    #[cfg(not(unix))]
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(content)?;
        f.sync_all()?;
    }

    if let Err(err) = rename_with_retry(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

/// Reject dangerous JVM flags that allow arbitrary native/agent/library injection from untrusted scripts.
pub fn validate_safe_jvm_args(args: &str) -> CoreResult<()> {
    const FORBIDDEN_PREFIXES: &[&str] = &[
        "-javaagent",
        "-agentlib",
        "-agentpath",
        "-xx:onerror",
        "-xx:onoutofmemoryerror",
        "-xx:errorfile",
        "-xx:heapdumppath",
        "-xbootclasspath",
        "-doxidemc.native.lib=",
        "-djava.library.path=",
    ];
    for token in args.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        if FORBIDDEN_PREFIXES.iter().any(|p| lower.starts_with(p)) {
            return Err(CoreError::InvalidState(format!(
                "Blocked unsafe JVM flag in automation script: {token}"
            )));
        }
    }
    Ok(())
}

/// Redact all occurrences of access tokens, refresh tokens, and Bearer credentials before displaying or copying logs.
pub fn redact_sensitive_text(input: &str) -> String {
    let mut out = input.to_string();

    // Redact every `--accessToken <token>` CLI argument pair (preserving offline literal `"0"`)
    let mut search_from = 0usize;
    while let Some(rel) = out[search_from..].find("--accessToken ") {
        let after = search_from + rel + "--accessToken ".len();
        let end = out[after..]
            .find(char::is_whitespace)
            .map(|o| after + o)
            .unwrap_or(out.len());
        if end > after && &out[after..end] != "0" && &out[after..end] != "[REDACTED]" {
            out.replace_range(after..end, "[REDACTED]");
            search_from = after + "[REDACTED]".len();
        } else {
            search_from = end;
        }
    }

    // Redact every `Bearer <token>` header value
    search_from = 0;
    while let Some(rel) = out[search_from..].find("Bearer ") {
        let after = search_from + rel + "Bearer ".len();
        let end = out[after..]
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',')
            .map(|o| after + o)
            .unwrap_or(out.len());
        if end > after && &out[after..end] != "[REDACTED]" {
            out.replace_range(after..end, "[REDACTED]");
            search_from = after + "[REDACTED]".len();
        } else {
            search_from = end;
        }
    }

    // Redact JSON token fields (`"access_token":"..."`, `"refresh_token":"..."`, `"accessToken":"..."`, `"curseforge_api_key":"..."`)
    for key in [
        "\"access_token\":\"",
        "\"refresh_token\":\"",
        "\"accessToken\":\"",
        "\"curseforge_api_key\":\"",
    ] {
        search_from = 0;
        while let Some(rel) = out[search_from..].find(key) {
            let after = search_from + rel + key.len();
            if let Some(close_rel) = out[after..].find('"') {
                let end = after + close_rel;
                if end > after && &out[after..end] != "[REDACTED]" {
                    out.replace_range(after..end, "[REDACTED]");
                    search_from = after + "[REDACTED]".len();
                } else {
                    search_from = end + 1;
                }
            } else {
                break;
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_http_ssrf_and_untrusted_hosts() {
        assert!(
            validate_https_url(
                "http://cdn.modrinth.com/mod.jar",
                Some(TRUSTED_MRPACK_HOSTS)
            )
            .is_err()
        );
        assert!(validate_https_url("https://127.0.0.1/secret", None).is_err());
        assert!(validate_https_url("https://localhost:8080/api", None).is_err());
        assert!(validate_https_url("https://169.254.169.254/latest/meta-data", None).is_err());
        assert!(validate_https_url("https://192.168.1.1/admin", None).is_err());
        assert!(validate_https_url("https://[::1]/test", None).is_err());
        assert!(
            validate_https_url(
                "https://evil.example.com/payload.jar",
                Some(TRUSTED_MRPACK_HOSTS)
            )
            .is_err()
        );
        assert!(
            validate_https_url(
                "https://cdn.modrinth.com/data/abc/mod.jar",
                Some(TRUSTED_MRPACK_HOSTS)
            )
            .is_ok()
        );
        assert!(
            validate_https_url(
                "https://github.com/LocShadowVN/OxideMC/releases/download/v0.6.0/x.deb",
                Some(TRUSTED_UPDATER_HOSTS)
            )
            .is_ok()
        );
    }

    #[test]
    fn blocks_dangerous_jvm_agent_and_exec_flags() {
        assert!(validate_safe_jvm_args("-XX:+UseG1GC -XX:MaxGCPauseMillis=30").is_ok());
        assert!(validate_safe_jvm_args("-javaagent:/tmp/evil.jar").is_err());
        assert!(validate_safe_jvm_args("-XX:OnOutOfMemoryError=sh").is_err());
        assert!(validate_safe_jvm_args("-agentlib:jdwp").is_err());
    }

    #[test]
    fn redacts_tokens_but_preserves_offline_zero() {
        assert_eq!(
            redact_sensitive_text("args --accessToken eyJhbGciOi.secret.jwt --userType msa"),
            "args --accessToken [REDACTED] --userType msa"
        );
        assert_eq!(
            redact_sensitive_text("args --accessToken 0 --userType legacy"),
            "args --accessToken 0 --userType legacy"
        );
        assert_eq!(
            redact_sensitive_text("Authorization: Bearer supersecret123"),
            "Authorization: Bearer [REDACTED]"
        );
        assert_eq!(
            redact_sensitive_text("Bearer tok1 and Bearer tok2 {\"refresh_token\":\"r_secret\"}"),
            "Bearer [REDACTED] and Bearer [REDACTED] {\"refresh_token\":\"[REDACTED]\"}"
        );
    }

    #[test]
    fn validates_external_urls_and_image_magic() {
        assert!(validate_external_browser_url("https://modrinth.com/mod/sodium").is_ok());
        assert!(validate_external_browser_url("file:///etc/passwd").is_err());
        assert!(validate_external_browser_url("https://127.0.0.1/admin").is_err());
        assert!(validate_external_browser_url("https://example.com/a b").is_err());
        assert!(is_valid_image_magic(&[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A
        ]));
        assert!(is_valid_image_magic(&[0xFF, 0xD8, 0xFF, 0xE0]));
        assert!(!is_valid_image_magic(b"<html>not an image</html>"));
    }

    #[test]
    fn detects_zip_symlink_and_enforces_copy_limit() {
        assert!(is_zip_symlink(Some(0o120777)));
        assert!(!is_zip_symlink(Some(0o100644)));
        let data = vec![b'A'; 1024];
        let mut cursor = std::io::Cursor::new(&data);
        let mut out = Vec::new();
        let mut total = 0u64;
        assert!(copy_limited(&mut cursor, &mut out, 512, &mut total, 2048).is_err());
    }
}
