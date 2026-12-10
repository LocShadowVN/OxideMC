use crate::{CoreError, CoreResult};
use futures_util::StreamExt;
use reqwest::Client;
use sha1::{Digest as Sha1Digest, Sha1};
use sha2::Sha512;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub enum Checksum {
    Sha1(String),
    Sha512(String),
}

#[derive(Debug, Clone)]
pub struct DownloadTask {
    pub url: String,
    pub dest: PathBuf,
    pub checksum: Option<Checksum>,
    pub expected_size: Option<u64>,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub completed_files: usize,
    pub total_files: usize,
    pub downloaded_bytes: u64,
    pub current_label: String,
}

impl DownloadProgress {
    pub fn fraction(&self) -> f32 {
        if self.total_files == 0 {
            1.0
        } else {
            self.completed_files as f32 / self.total_files as f32
        }
    }
}

/// Verify an existing file on disk against an optional checksum.
pub fn verify_file(path: &Path, checksum: &Option<Checksum>) -> CoreResult<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let Some(expected) = checksum else {
        return Ok(path.metadata().map(|m| m.len() > 0).unwrap_or(false));
    };

    let bytes = std::fs::read(path)?;
    let matches = match expected {
        Checksum::Sha1(exp) => {
            let actual = hex::encode(Sha1::digest(&bytes));
            actual.eq_ignore_ascii_case(exp)
        }
        Checksum::Sha512(exp) => {
            let actual = hex::encode(Sha512::digest(&bytes));
            actual.eq_ignore_ascii_case(exp)
        }
    };
    Ok(matches)
}

/// Fast existence + size check for cached immutable libraries during normal launch.
pub fn verify_file_fast(path: &Path, expected_size: Option<u64>) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    match expected_size {
        Some(exp) if exp > 0 => meta.len() == exp,
        _ => meta.len() > 0,
    }
}

/// Download a single file with atomic `.part` swap, retries, and hash validation.
pub async fn download_file(
    http: &Client,
    task: &DownloadTask,
    bytes_counter: Option<&Arc<AtomicU64>>,
) -> CoreResult<()> {
    download_file_with_mode(http, task, bytes_counter, false).await
}

/// Fast-path download: skips re-hashing already cached files when file size matches metadata.
pub async fn download_file_fast(
    http: &Client,
    task: &DownloadTask,
    bytes_counter: Option<&Arc<AtomicU64>>,
) -> CoreResult<()> {
    download_file_with_mode(http, task, bytes_counter, true).await
}

async fn download_file_with_mode(
    http: &Client,
    task: &DownloadTask,
    bytes_counter: Option<&Arc<AtomicU64>>,
    fast_verify: bool,
) -> CoreResult<()> {
    let already_valid = if fast_verify {
        verify_file_fast(&task.dest, task.expected_size)
    } else {
        let dest = task.dest.clone();
        let checksum = task.checksum.clone();
        tokio::task::spawn_blocking(move || verify_file(&dest, &checksum))
            .await
            .map_err(|e| CoreError::InvalidState(format!("File verify task failed: {e}")))??
    };
    if already_valid {
        return Ok(());
    }

    if let Some(parent) = task.dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let max_attempts = 3usize;
    let mut last_err: Option<CoreError> = None;

    for attempt in 1..=max_attempts {
        match download_once(http, task, bytes_counter).await {
            Ok(()) => return Ok(()),
            Err(err) => {
                tracing::warn!(
                    "Download attempt {attempt}/{max_attempts} failed for {}: {err}",
                    task.url
                );
                last_err = Some(err);
                if attempt < max_attempts {
                    tokio::time::sleep(std::time::Duration::from_millis(400 * attempt as u64))
                        .await;
                }
            }
        }
    }

    Err(last_err.unwrap_or_else(|| CoreError::Api(format!("Failed to download {}", task.url))))
}

async fn download_once(
    http: &Client,
    task: &DownloadTask,
    bytes_counter: Option<&Arc<AtomicU64>>,
) -> CoreResult<()> {
    let resp = http.get(&task.url).send().await?.error_for_status()?;

    // Fast in-RAM checksum path for small verified assets (<= 4 MiB):
    // verifies SHA-1/SHA-512 in memory and performs ONE direct write instead of create(.part)+rename,
    // cutting Windows Defender real-time AV minifilter scans in HALF across 4,000+ Mojang asset files.
    const DIRECT_WRITE_MAX: u64 = 4 * 1024 * 1024;
    let use_direct_mem = task.checksum.is_some()
        && task
            .expected_size
            .is_some_and(|s| s > 0 && s <= DIRECT_WRITE_MAX);

    if use_direct_mem {
        let cap = task.expected_size.unwrap_or(0) as usize;
        let mut buf = Vec::with_capacity(cap.min(DIRECT_WRITE_MAX as usize));
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let data = chunk?;
            if (buf.len() + data.len()) as u64 > DIRECT_WRITE_MAX + 65_536 {
                return Err(CoreError::Api(format!(
                    "Asset exceeded expected size while streaming: {}",
                    task.label
                )));
            }
            buf.extend_from_slice(&data);
            if let Some(counter) = bytes_counter {
                counter.fetch_add(data.len() as u64, Ordering::Relaxed);
            }
        }
        if let Some(Checksum::Sha1(expected)) = &task.checksum {
            let actual = hex::encode(Sha1::digest(&buf));
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(CoreError::ChecksumMismatch {
                    path: task.dest.display().to_string(),
                    expected: expected.clone(),
                    actual,
                });
            }
        } else if let Some(Checksum::Sha512(expected)) = &task.checksum {
            let actual = hex::encode(Sha512::digest(&buf));
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(CoreError::ChecksumMismatch {
                    path: task.dest.display().to_string(),
                    expected: expected.clone(),
                    actual,
                });
            }
        }
        tokio::fs::write(&task.dest, &buf).await?;
        return Ok(());
    }

    let tmp_path = task.dest.with_extension(format!(
        "{}.part",
        task.dest
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("tmp")
    ));

    let mut file = tokio::fs::File::create(&tmp_path).await?;
    let mut stream = resp.bytes_stream();
    let mut sha1_hasher = matches!(task.checksum, Some(Checksum::Sha1(_))).then(Sha1::new);
    let mut sha512_hasher = matches!(task.checksum, Some(Checksum::Sha512(_))).then(Sha512::new);

    while let Some(chunk) = stream.next().await {
        let data = chunk?;
        file.write_all(&data).await?;
        if let Some(h) = &mut sha1_hasher {
            h.update(&data);
        }
        if let Some(h) = &mut sha512_hasher {
            h.update(&data);
        }
        if let Some(counter) = bytes_counter {
            counter.fetch_add(data.len() as u64, Ordering::Relaxed);
        }
    }
    file.flush().await?;
    drop(file);

    if let Some(Checksum::Sha1(expected)) = &task.checksum {
        let actual = hex::encode(sha1_hasher.unwrap().finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(CoreError::ChecksumMismatch {
                path: task.dest.display().to_string(),
                expected: expected.clone(),
                actual,
            });
        }
    } else if let Some(Checksum::Sha512(expected)) = &task.checksum {
        let actual = hex::encode(sha512_hasher.unwrap().finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(CoreError::ChecksumMismatch {
                path: task.dest.display().to_string(),
                expected: expected.clone(),
                actual,
            });
        }
    }

    crate::security::rename_with_retry_async(&tmp_path, &task.dest).await?;
    Ok(())
}

/// Download many files concurrently using bounded semaphore concurrency (strict checksum verification).
pub async fn download_batch(
    http: Client,
    tasks: Vec<DownloadTask>,
    concurrency: usize,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<()> {
    download_batch_with_mode(http, tasks, concurrency, progress_tx, false).await
}

/// Fast-path batch download: uses size-check on existing cached files and only hashes newly downloaded files.
pub async fn download_batch_fast(
    http: Client,
    tasks: Vec<DownloadTask>,
    concurrency: usize,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
) -> CoreResult<()> {
    download_batch_with_mode(http, tasks, concurrency, progress_tx, true).await
}

async fn download_batch_with_mode(
    http: Client,
    tasks: Vec<DownloadTask>,
    concurrency: usize,
    progress_tx: Option<mpsc::UnboundedSender<DownloadProgress>>,
    fast_verify: bool,
) -> CoreResult<()> {
    let total = tasks.len();
    if total == 0 {
        return Ok(());
    }

    // Fast pre-filter on blocking pool avoids spawning thousands of tokio tasks for already-cached files
    let (pending, already_done) = if fast_verify {
        tokio::task::spawn_blocking(move || {
            let mut missing = Vec::new();
            let mut cached = 0usize;
            for t in tasks {
                if verify_file_fast(&t.dest, t.expected_size) {
                    cached += 1;
                } else {
                    missing.push(t);
                }
            }
            (missing, cached)
        })
        .await
        .map_err(|e| CoreError::InvalidState(format!("Cache pre-scan failed: {e}")))?
    } else {
        (tasks, 0usize)
    };

    if pending.is_empty() {
        if let Some(tx) = &progress_tx {
            let _ = tx.send(DownloadProgress {
                completed_files: total,
                total_files: total,
                downloaded_bytes: 0,
                current_label: "All files verified from local cache".to_string(),
            });
        }
        return Ok(());
    }

    let limit = concurrency.clamp(1, 48);
    let completed = Arc::new(AtomicUsize::new(already_done));
    let downloaded_bytes = Arc::new(AtomicU64::new(0));
    let last_emit_ms = Arc::new(AtomicU64::new(0));

    let mut stream = futures_util::stream::iter(pending.into_iter().map(|task| {
        let http = http.clone();
        let completed = completed.clone();
        let downloaded_bytes = downloaded_bytes.clone();
        let last_emit_ms = last_emit_ms.clone();
        let progress_tx = progress_tx.clone();
        async move {
            download_file_with_mode(&http, &task, Some(&downloaded_bytes), fast_verify).await?;
            let done = completed.fetch_add(1, Ordering::SeqCst) + 1;
            if let Some(tx) = &progress_tx {
                let now_ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let prev = last_emit_ms.load(Ordering::Relaxed);
                if done == total || now_ms.saturating_sub(prev) >= 50 {
                    last_emit_ms.store(now_ms, Ordering::Relaxed);
                    let _ = tx.send(DownloadProgress {
                        completed_files: done,
                        total_files: total,
                        downloaded_bytes: downloaded_bytes.load(Ordering::Relaxed),
                        current_label: task.label.clone(),
                    });
                }
            }
            Ok::<(), CoreError>(())
        }
    }))
    .buffer_unordered(limit);

    while let Some(res) = stream.next().await {
        res?;
    }

    Ok(())
}

/// Download & disk-cache a small icon or player avatar image (max 512 KiB) for instant UI display.
/// Enforces HTTPS host allowlist, streaming byte cap (no unbounded memory buffering), and image header check.
pub async fn fetch_cached_image_bytes(
    http: &Client,
    cache_dir: &Path,
    cache_key: &str,
    url: &str,
) -> CoreResult<Vec<u8>> {
    const MAX_ICON_BYTES: usize = 512 * 1024;
    crate::security::validate_https_url(url, Some(crate::security::TRUSTED_IMAGE_HOSTS))?;

    let icons_dir = cache_dir.join("icons");
    let safe_key: String = cache_key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cached_path = icons_dir.join(format!("{safe_key}.img"));

    if cached_path.exists()
        && let Ok(bytes) = tokio::fs::read(&cached_path).await
        && !bytes.is_empty()
        && bytes.len() <= MAX_ICON_BYTES
        && crate::security::is_valid_image_magic(&bytes)
    {
        return Ok(bytes);
    }

    let resp = http.get(url).send().await?.error_for_status()?;
    // Enforce host allowlist after HTTP redirects as well
    crate::security::validate_https_url(
        resp.url().as_str(),
        Some(crate::security::TRUSTED_IMAGE_HOSTS),
    )?;
    if let Some(len) = resp.content_length()
        && len > MAX_ICON_BYTES as u64
    {
        return Err(CoreError::InvalidState(
            "Image exceeds 512 KiB safety limit".to_string(),
        ));
    }

    let mut bytes = Vec::with_capacity(16 * 1024);
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let data = chunk?;
        if bytes.len().saturating_add(data.len()) > MAX_ICON_BYTES {
            return Err(CoreError::InvalidState(
                "Image exceeded 512 KiB safety limit during stream".to_string(),
            ));
        }
        bytes.extend_from_slice(&data);
    }

    if bytes.is_empty() || !crate::security::is_valid_image_magic(&bytes) {
        return Err(CoreError::InvalidState(
            "Rejected empty or invalid image payload".to_string(),
        ));
    }

    tokio::fs::create_dir_all(&icons_dir).await?;
    let tmp_path = icons_dir.join(format!(".{safe_key}.part"));
    if tokio::fs::write(&tmp_path, &bytes).await.is_ok() {
        let _ = crate::security::rename_with_retry_async(&tmp_path, &cached_path).await;
    }
    Ok(bytes)
}
