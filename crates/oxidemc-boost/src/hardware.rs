use serde::{Deserialize, Serialize};
#[cfg(target_os = "linux")]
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
    /// Detect host CPU, RAM, GPU vendor, and Linux GameMode availability across Linux, Windows, and macOS.
    pub fn detect() -> Self {
        let cpu_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let total_ram_mb = detect_total_ram_mb();
        let gpu_vendor = detect_gpu_vendor();
        let has_gamemode = cfg!(target_os = "linux") && command_exists("gamemoderun");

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
        self.cpu_threads <= 4 || self.total_ram_mb < 8_000 || self.gpu_vendor == GpuVendor::Intel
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

    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        #[allow(dead_code)]
        struct MemoryStatusEx {
            dw_length: u32,
            dw_memory_load: u32,
            ull_total_phys: u64,
            ull_avail_phys: u64,
            ull_total_page_file: u64,
            ull_avail_page_file: u64,
            ull_total_virtual: u64,
            ull_avail_virtual: u64,
            ull_avail_extended_virtual: u64,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
        }
        let mut status = MemoryStatusEx {
            dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
            dw_memory_load: 0,
            ull_total_phys: 0,
            ull_avail_phys: 0,
            ull_total_page_file: 0,
            ull_avail_page_file: 0,
            ull_total_virtual: 0,
            ull_avail_virtual: 0,
            ull_avail_extended_virtual: 0,
        };
        let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
        if ok != 0 && status.ull_total_phys > 0 {
            return status.ull_total_phys / (1024 * 1024);
        }
        8192
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            && out.status.success()
            && let Ok(bytes) = String::from_utf8_lossy(&out.stdout).trim().parse::<u64>()
            && bytes > 0
        {
            return bytes / (1024 * 1024);
        }
        8192
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        8192
    }
}

fn detect_gpu_vendor() -> GpuVendor {
    #[cfg(target_os = "macos")]
    {
        if cfg!(target_arch = "aarch64") {
            GpuVendor::Apple
        } else {
            GpuVendor::Unknown
        }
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
        prefer_discrete_gpu(&found)
    }

    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        #[allow(dead_code)]
        struct DisplayDeviceW {
            cb: u32,
            device_name: [u16; 32],
            device_string: [u16; 128],
            state_flags: u32,
            device_id: [u16; 128],
            device_key: [u16; 128],
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn EnumDisplayDevicesW(
                lp_device: *const u16,
                i_dev_num: u32,
                lp_display_device: *mut DisplayDeviceW,
                dw_flags: u32,
            ) -> i32;
        }
        let mut found = Vec::new();
        for idx in 0u32..16 {
            let mut dd = DisplayDeviceW {
                cb: std::mem::size_of::<DisplayDeviceW>() as u32,
                device_name: [0; 32],
                device_string: [0; 128],
                state_flags: 0,
                device_id: [0; 128],
                device_key: [0; 128],
            };
            let ok = unsafe { EnumDisplayDevicesW(std::ptr::null(), idx, &mut dd, 0) };
            if ok == 0 {
                break;
            }
            let dev_id = utf16_cstr_to_string(&dd.device_id).to_ascii_uppercase();
            let dev_str = utf16_cstr_to_string(&dd.device_string).to_ascii_lowercase();
            if dev_id.contains("VEN_10DE")
                || dev_str.contains("nvidia")
                || dev_str.contains("geforce")
                || dev_str.contains("rtx")
            {
                found.push(GpuVendor::Nvidia);
            } else if dev_id.contains("VEN_1002")
                || dev_str.contains("amd")
                || dev_str.contains("radeon")
            {
                found.push(GpuVendor::Amd);
            } else if dev_id.contains("VEN_8086") || dev_str.contains("intel") {
                found.push(GpuVendor::Intel);
            }
        }
        prefer_discrete_gpu(&found)
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        GpuVendor::Unknown
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn prefer_discrete_gpu(found: &[GpuVendor]) -> GpuVendor {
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

#[cfg(target_os = "windows")]
fn utf16_cstr_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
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
