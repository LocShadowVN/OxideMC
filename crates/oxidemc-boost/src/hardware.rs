use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Apple,
    Unknown,
}

impl std::fmt::Display for GpuVendor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GpuVendor::Nvidia => f.write_str("NVIDIA"),
            GpuVendor::Amd => f.write_str("AMD"),
            GpuVendor::Intel => f.write_str("Intel"),
            GpuVendor::Apple => f.write_str("Apple Silicon"),
            GpuVendor::Unknown => f.write_str("Generic GPU"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub cpu_threads: usize,
    pub total_ram_mb: u64,
    pub gpu_vendor: GpuVendor,
    pub has_gamemode: bool,
}

impl HardwareProfile {
    /// Detect host CPU, RAM, GPU vendor, and Linux GameMode availability using pure Rust stdlib.
    pub fn detect() -> Self {
        let cpu_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let total_ram_mb = detect_total_ram_mb();
        let gpu_vendor = detect_gpu_vendor();
        let has_gamemode = command_exists("gamemoderun");

        Self {
            cpu_threads,
            total_ram_mb,
            gpu_vendor,
            has_gamemode,
        }
    }

    /// True on dual-core / low-RAM / integrated Intel GPU systems (e.g. i3-4005U + Intel HD 4400)
    /// that benefit from aggressive fillrate, simulation-distance, and thread-contention reduction.
    pub fn is_low_end_hardware(&self) -> bool {
        self.cpu_threads <= 4 || self.total_ram_mb <= 8_192 || self.gpu_vendor == GpuVendor::Intel
    }

    /// Optimal Sodium / chunk-mesher thread count that maximizes throughput without starving
    /// the render thread or Integrated Server on 2-core (4-thread) CPUs.
    pub fn recommended_chunk_threads(&self) -> usize {
        if self.cpu_threads <= 4 {
            1
        } else {
            (self.cpu_threads / 2).clamp(2, 8)
        }
    }

    pub fn recommended_max_ram_mb(&self) -> u32 {
        if self.total_ram_mb >= 16_000 {
            6144
        } else if self.total_ram_mb >= 8_000 {
            4096
        } else {
            2048
        }
    }
}

fn detect_total_ram_mb() -> u64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(content) = std::fs::read_to_string("/proc/meminfo") {
            for line in content.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:")
                    && let Some(kb_str) = rest.split_whitespace().next()
                    && let Ok(kb) = kb_str.parse::<u64>()
                {
                    return kb / 1024;
                }
            }
        }
        8192
    }
    #[cfg(not(target_os = "linux"))]
    {
        8192
    }
}

fn detect_gpu_vendor() -> GpuVendor {
    #[cfg(target_os = "macos")]
    {
        if cfg!(target_arch = "aarch64") {
            return GpuVendor::Apple;
        }
        return GpuVendor::Unknown;
    }

    #[cfg(target_os = "linux")]
    {
        let drm = Path::new("/sys/class/drm");
        let mut found = Vec::new();
        if let Ok(entries) = std::fs::read_dir(drm) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if !name.starts_with("card") || name.contains('-') {
                    continue;
                }
                let vendor_file = entry.path().join("device/vendor");
                if let Ok(raw) = std::fs::read_to_string(vendor_file) {
                    match raw.trim().to_ascii_lowercase().as_str() {
                        "0x10de" => found.push(GpuVendor::Nvidia),
                        "0x1002" => found.push(GpuVendor::Amd),
                        "0x8086" => found.push(GpuVendor::Intel),
                        _ => {}
                    }
                }
            }
        }
        // Prefer discrete GPU over integrated graphics when dual-GPU laptops are present
        if found.contains(&GpuVendor::Nvidia) {
            return GpuVendor::Nvidia;
        }
        if found.contains(&GpuVendor::Amd) {
            return GpuVendor::Amd;
        }
        if found.contains(&GpuVendor::Intel) {
            return GpuVendor::Intel;
        }
        GpuVendor::Unknown
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        GpuVendor::Unknown
    }
}

fn command_exists(bin: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return true;
        }
    }
    false
}
