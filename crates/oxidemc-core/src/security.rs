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
    let tmp = path.with_extension("tmp.sec");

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

    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Reject dangerous JVM flags that allow arbitrary native/agent code execution from untrusted scripts.
pub fn validate_safe_jvm_args(args: &str) -> CoreResult<()> {
    const FORBIDDEN_PREFIXES: &[&str] = &[
        "-javaagent",
        "-agentlib",
        "-agentpath",
        "-xx:onerror",
        "-xx:onoutofmemoryerror",
        "-xx:errorfile",
        "-xbootclasspath",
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

/// Redact access tokens, refresh tokens, and Bearer credentials before displaying or copying logs.
pub fn redact_sensitive_text(input: &str) -> String {
    let mut out = input.to_string();
    // Redact `--accessToken <token>` CLI argument pairs
    if let Some(idx) = out.find("--accessToken ") {
        let after = idx + "--accessToken ".len();
        let end = out[after..]
            .find(char::is_whitespace)
            .map(|o| after + o)
            .unwrap_or(out.len());
        if end > after && &out[after..end] != "0" {
            out.replace_range(after..end, "[REDACTED]");
        }
    }
    // Redact `Bearer <token>` headers
    if let Some(idx) = out.find("Bearer ") {
        let after = idx + "Bearer ".len();
        let end = out[after..]
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .map(|o| after + o)
            .unwrap_or(out.len());
        if end > after {
            out.replace_range(after..end, "[REDACTED]");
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
