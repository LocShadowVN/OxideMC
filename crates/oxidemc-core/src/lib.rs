pub mod auth;
pub mod config;
pub mod crash;
pub mod curseforge;
pub mod download;
pub mod instance;
pub mod java;
pub mod loaders;
pub mod minecraft;
pub mod modrinth;
pub mod paths;
pub mod preflight;
pub mod security;
pub mod updater;

use reqwest::Client;
use std::time::Duration;
use thiserror::Error;

pub const APP_NAME: &str = "OxideMC";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const USER_AGENT: &str = concat!(
    "OxideMC/",
    env!("CARGO_PKG_VERSION"),
    " (Rust Pure Launcher)"
);

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("TOML deserialize error: {0}")]
    TomlDe(#[from] toml::de::Error),
    #[error("TOML serialize error: {0}")]
    TomlSer(#[from] toml::ser::Error),
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Authentication error: {0}")]
    Auth(String),
    #[error("Download checksum mismatch for {path}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Invalid state: {0}")]
    InvalidState(String),
    #[error("External API error: {0}")]
    Api(String),
}

pub type CoreResult<T> = Result<T, CoreError>;

/// Create a shared pure-Rust (rustls) HTTPS-only HTTP client with redirect-hop SSRF protection
/// and tuned connection pooling for fast parallel asset/library downloads.
pub fn build_http_client() -> CoreResult<Client> {
    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("Too many HTTP redirects");
        }
        let target = attempt.url().as_str();
        if let Err(err) = security::validate_https_url(target, None) {
            return attempt.error(err.to_string());
        }
        attempt.follow()
    });
    let client = Client::builder()
        .user_agent(USER_AGENT)
        .https_only(true)
        .tcp_nodelay(true)
        .redirect(redirect_policy)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(120))
        .pool_idle_timeout(Duration::from_secs(60))
        .pool_max_idle_per_host(32)
        .build()?;
    Ok(client)
}

#[derive(Debug, Clone)]
pub struct LauncherContext {
    pub paths: paths::LauncherPaths,
    pub http: Client,
}

impl LauncherContext {
    pub fn new_default() -> CoreResult<Self> {
        let paths = paths::LauncherPaths::default_system();
        paths.ensure_all()?;
        let http = build_http_client()?;
        Ok(Self { paths, http })
    }

    pub fn with_root(root: std::path::PathBuf) -> CoreResult<Self> {
        let paths = paths::LauncherPaths::new(root);
        paths.ensure_all()?;
        let http = build_http_client()?;
        Ok(Self { paths, http })
    }
}
