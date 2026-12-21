//! Hardware probing for CPU/platform, RAM/ZRAM, PCI devices, and Mesa/VA-API/VDPAU drivers.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

/// Structured hardware and instruction-set profile of the central processor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessorInfo {
    pub vendor: String,
    pub vendor_family: String,
    pub model_name: String,
    pub architecture: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub platform_type: String,
    pub acceleration_features: Vec<String>,
    pub platform_notes: Vec<String>,
}

/// Metadata for a peripheral component discovered on the PCI bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PciDevice {
    pub slot: String,
    pub vendor_id: String,
    pub device_id: String,
    pub class_id: String,
    pub driver: Option<String>,
    pub vendor_name: String,
    pub device_type: String,
}

/// System RAM and ZRAM compressed swap telemetry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryInfo {
    pub total_ram_mb: u64,
    pub swap_total_mb: u64,
    pub zram_total_mb: u64,
    pub zram_algorithm: Option<String>,
    pub low_ram_optimized: bool,
}

fn find_present_drivers<'a>(
    dirs: &[std::path::PathBuf],
    candidates: &[(&'a str, &str)],
) -> Vec<&'a str> {
    candidates
        .iter()
        .filter(|(_, file)| dirs.iter().any(|d| d.join(file).exists()))
        .map(|(name, _)| *name)
        .collect()
}

/// Detects installed Mesa OpenGL/GLES2 DRI drivers and EGL/GLVND runtime under `root`
/// covering 2011-present Intel (`crocus`/`iris`), AMD (`r600`/`radeonsi`), and NVIDIA (`nouveau`).
pub fn detect_mesa_opengl_stack(root: &Path) -> (Vec<&'static str>, bool) {
    let dri_dirs = [
        root.join("usr/lib/x86_64-linux-gnu/dri"),
        root.join("usr/lib/dri"),
    ];
    let found = find_present_drivers(
        &dri_dirs,
        &[
            ("crocus", "crocus_dri.so"),
            ("iris", "iris_dri.so"),
            ("r600", "r600_dri.so"),
            ("radeonsi", "radeonsi_dri.so"),
            ("nouveau", "nouveau_dri.so"),
        ],
    );
    let egl_vendor_ok = root.join("usr/share/glvnd/egl_vendor.d/50_mesa.json").exists()
        && (root.join("usr/lib/x86_64-linux-gnu/libEGL_mesa.so.0").exists()
            || root.join("lib/x86_64-linux-gnu/libEGL_mesa.so.0").exists());
    (found, egl_vendor_ok)
}

/// Detects installed Debian VA-API and VDPAU hardware video decode/encode drivers under `root`
/// (2011-2014 Intel `i965`, 2014+ Intel `iHD`, 2010-2012 AMD `r600`, GCN `radeonsi`, and `nouveau`).
pub fn detect_video_accel_drivers(root: &Path) -> (Vec<&'static str>, Vec<&'static str>) {
    let dri_dirs = [
        root.join("usr/lib/x86_64-linux-gnu/dri"),
        root.join("usr/lib/dri"),
    ];
    let vdpau_dirs = [
        root.join("usr/lib/x86_64-linux-gnu/vdpau"),
        root.join("usr/lib/vdpau"),
    ];
    let va_found = find_present_drivers(
        &dri_dirs,
        &[
            ("i965", "i965_drv_video.so"),
            ("iHD", "iHD_drv_video.so"),
            ("r600", "r600_drv_video.so"),
            ("radeonsi", "radeonsi_drv_video.so"),
            ("nouveau", "nouveau_drv_video.so"),
        ],
    );
    let vdpau_found = find_present_drivers(
        &vdpau_dirs,
        &[
            ("r600", "libvdpau_r600.so"),
            ("radeonsi", "libvdpau_radeonsi.so"),
            ("nouveau", "libvdpau_nouveau.so"),
        ],
    );
    (va_found, vdpau_found)
}

/// Queries `vainfo --display drm` when a DRM render node is present to report the active VA-API driver.
pub fn probe_live_vainfo_driver() -> Option<String> {
    if !Path::new("/dev/dri/renderD128").exists() || !Path::new("/usr/bin/vainfo").exists() {
        return None;
    }
    let out = Command::new("/usr/bin/vainfo")
        .args(["--display", "drm"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).lines().find_map(|line| {
        line.trim()
            .strip_prefix("vainfo: Driver version:")
            .map(|s| s.trim().to_string())
    })
}

/// Inspects RAM and ZRAM swap state from procfs/sysfs paths.
pub fn inspect_memory_info_from(
    meminfo_path: &Path,
    swaps_path: &Path,
    zram_sys_dir: &Path,
) -> MemoryInfo {
    let meminfo = fs::read_to_string(meminfo_path).unwrap_or_default();
    let mut total_ram_mb = 0u64;
    let mut swap_total_mb = 0u64;
    for line in meminfo.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            if let Some(kb) = rest.split_whitespace().next().and_then(|s| s.parse::<u64>().ok()) {
                total_ram_mb = kb / 1024;
            }
        } else if let Some(rest) = line.strip_prefix("SwapTotal:") {
            if let Some(kb) = rest.split_whitespace().next().and_then(|s| s.parse::<u64>().ok()) {
                swap_total_mb = kb / 1024;
            }
        }
    }

    let swaps = fs::read_to_string(swaps_path).unwrap_or_default();
    let zram_kb: u64 = swaps
        .lines()
        .skip(1)
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 3 && cols[0].contains("zram") {
                cols[2].parse::<u64>().ok()
            } else {
                None
            }
        })
        .sum();
    let zram_total_mb = zram_kb / 1024;

    let zram_algorithm = if zram_total_mb > 0 {
        fs::read_to_string(zram_sys_dir.join("comp_algorithm"))
            .ok()
            .and_then(|raw| {
                raw.split_whitespace()
                    .find(|tok| tok.starts_with('[') && tok.ends_with(']'))
                    .map(|tok| tok.trim_matches(|c| c == '[' || c == ']').to_string())
            })
    } else {
        None
    };

    MemoryInfo {
        total_ram_mb,
        swap_total_mb,
        zram_total_mb,
        zram_algorithm,
        low_ram_optimized: zram_total_mb > 0,
    }
}

pub fn inspect_memory_info() -> MemoryInfo {
    inspect_memory_info_from(
        Path::new("/proc/meminfo"),
        Path::new("/proc/swaps"),
        Path::new("/sys/block/zram0"),
    )
}

const APPLE_SOC_TABLE: &[(&str, &str)] = &[
    ("apple,t8103", "Apple M1"),
    ("apple,t6000", "Apple M1 Pro"),
    ("apple,t6001", "Apple M1 Max"),
    ("apple,t6002", "Apple M1 Ultra"),
    ("apple,t8112", "Apple M2"),
    ("apple,t6020", "Apple M2 Pro"),
    ("apple,t6021", "Apple M2 Max"),
    ("apple,t6022", "Apple M2 Ultra"),
    ("apple,t8122", "Apple M3"),
    ("apple,t6030", "Apple M3 Pro"),
    ("apple,t6031", "Apple M3 Max"),
    ("apple,t8132", "Apple M4"),
];

/// Inspects `/proc/cpuinfo`, DMI chassis metadata, and OpenFirmware Device Tree nodes
/// to classify CPU capabilities and platform family (Intel/AMD PC vs Intel/Apple Silicon Mac).
pub fn inspect_processor() -> ProcessorInfo {
    let arch = std::env::consts::ARCH.to_string();
    let cpuinfo = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let sys_vendor = fs::read_to_string("/sys/class/dmi/id/sys_vendor")
        .unwrap_or_default()
        .trim()
        .to_string();
    let product_name = fs::read_to_string("/sys/class/dmi/id/product_name")
        .unwrap_or_default()
        .trim()
        .to_string();
    let dt_model = fs::read_to_string("/proc/device-tree/model")
        .or_else(|_| fs::read_to_string("/sys/firmware/devicetree/base/model"))
        .unwrap_or_default()
        .trim_matches('\0')
        .trim()
        .to_string();
    let dt_compatible =
        fs::read_to_string("/sys/firmware/devicetree/base/compatible").unwrap_or_default();

    let mut vendor_id = String::new();
    let mut model_name = String::new();
    let mut cpu_cores: usize = 0;
    let mut logical_count: usize = 0;
    let mut flags_str = String::new();
    let mut implementer = String::new();

    for line in cpuinfo.lines().map(str::trim) {
        if line.starts_with("processor") {
            logical_count += 1;
            continue;
        }
        let Some((_, val)) = line.split_once(':') else {
            continue;
        };
        let val = val.trim();
        if line.starts_with("vendor_id") && vendor_id.is_empty() {
            vendor_id = val.to_string();
        } else if (line.starts_with("model name")
            || line.starts_with("Hardware")
            || line.starts_with("Processor"))
            && model_name.is_empty()
        {
            model_name = val.to_string();
        } else if line.starts_with("CPU implementer") && implementer.is_empty() {
            implementer = val.to_string();
        } else if line.starts_with("cpu cores") && cpu_cores == 0 {
            cpu_cores = val.parse().unwrap_or(0);
        } else if (line.starts_with("flags") || line.starts_with("Features")) && flags_str.is_empty()
        {
            flags_str = val.to_string();
        }
    }

    logical_count = logical_count.max(1);
    if cpu_cores == 0 {
        cpu_cores = logical_count;
    }

    let mut acceleration_features = Vec::new();
    let mut platform_notes = Vec::new();

    let is_apple_silicon = dt_model.contains("Apple")
        || dt_model.contains("Mac")
        || dt_compatible.contains("apple,")
        || implementer == "0x61"
        || (arch == "aarch64"
            && ["Apple", "M1", "M2", "M3", "M4"]
                .iter()
                .any(|tok| model_name.contains(tok)));
    let is_apple_intel = sys_vendor.contains("Apple");
    let is_amd = vendor_id == "AuthenticAMD"
        || ["AMD", "Ryzen", "EPYC", "Threadripper"]
            .iter()
            .any(|tok| model_name.contains(tok));

    let (vendor, vendor_family, resolved_model, platform_type) = if is_apple_silicon {
        let chip_name = APPLE_SOC_TABLE
            .iter()
            .find(|(compat, _)| dt_compatible.contains(compat))
            .map(|(_, name)| (*name).to_string())
            .or_else(|| (!dt_model.is_empty()).then_some(dt_model))
            .or_else(|| (!model_name.is_empty()).then_some(model_name))
            .unwrap_or_else(|| "Apple Silicon Processor (M-Series)".to_string());

        acceleration_features.extend([
            "Unified Memory Architecture (Shared high-bandwidth CPU/GPU/NPU RAM)".to_string(),
            "Apple Neural Engine (ANE) hardware ML accelerator".to_string(),
            "NEON 128-bit SIMD Vector Execution Engine".to_string(),
            "Apple Asymmetric Architecture (Performance + Efficiency Cores)".to_string(),
        ]);
        platform_notes.extend([
            "Apple Silicon Mac platform detected (ARM64 architecture).".to_string(),
            "Native support for Apple Force Touch trackpad gestures and media controls.".to_string(),
            "Optimized for ultra-low power consumption and high sustained performance.".to_string(),
        ]);
        ("Apple Inc.", "apple", chip_name, "Apple Mac (Apple Silicon)".to_string())
    } else if is_apple_intel {
        let m = if model_name.is_empty() {
            format!("Intel Core / Xeon (Apple {})", product_name)
        } else {
            model_name
        };
        if flags_str.contains("vmx") {
            acceleration_features.push("Intel VT-x Hardware Virtualization".to_string());
        }
        if flags_str.contains("avx2") {
            acceleration_features.push("AVX2 256-bit Advanced Vector Extensions".to_string());
        }
        if flags_str.contains("avx512") {
            acceleration_features.push("AVX-512 Ultra-Wide Vector Processing".to_string());
        }
        platform_notes.push(format!("Apple Mac hardware detected: {} ({})", product_name, sys_vendor));
        platform_notes.push("Configured with hid_apple module for native Mac keyboard and trackpad support.".to_string());
        ("Intel Corporation", "intel", m, "Apple Mac (Intel Platform)".to_string())
    } else if is_amd {
        let m = if model_name.is_empty() { "AMD Processor".to_string() } else { model_name };
        if flags_str.contains("svm") {
            acceleration_features.push("AMD-V (SVM) Hardware Virtualization".to_string());
        }
        if flags_str.contains("avx512") {
            acceleration_features.push("AVX-512 High-Performance Vector Extensions".to_string());
        } else if flags_str.contains("avx2") {
            acceleration_features.push("AVX2 Advanced Vector Extensions".to_string());
        }
        if flags_str.contains("fma") {
            acceleration_features.push("Fused Multiply-Add (FMA3) Numerical Acceleration".to_string());
        }
        platform_notes.push(format!("Standard PC architecture detected: {} (AMD Platform)", sys_vendor));
        platform_notes.push("Optimized for AMD Zen multi-core architecture and high-throughput gaming/compute.".to_string());
        ("AMD (Advanced Micro Devices)", "amd", m, "Standard PC (AMD Platform)".to_string())
    } else {
        let m = if model_name.is_empty() { "Intel Processor".to_string() } else { model_name };
        if flags_str.contains("vmx") {
            acceleration_features.push("Intel VT-x Hardware Virtualization".to_string());
        }
        if flags_str.contains("avx512") {
            acceleration_features.push("AVX-512 Ultra-Wide Vector Processing".to_string());
        } else if flags_str.contains("avx2") {
            acceleration_features.push("AVX2 Advanced Vector Extensions".to_string());
        }
        if flags_str.contains("avx_vnni") {
            acceleration_features.push("Intel Deep Learning Boost (VNNI) AI Acceleration".to_string());
        }
        let p_type = if sys_vendor.is_empty() {
            "Standard PC (Intel Platform)".to_string()
        } else {
            format!("Standard PC ({} - Intel Platform)", sys_vendor)
        };
        platform_notes.push("Standard PC architecture detected (Intel Platform).".to_string());
        platform_notes.push("Configured for hybrid P-Core / E-Core thread optimization and low power standby.".to_string());
        ("Intel Corporation", "intel", m, p_type)
    };

    ProcessorInfo {
        vendor: vendor.to_string(),
        vendor_family: vendor_family.to_string(),
        model_name: resolved_model,
        architecture: arch,
        physical_cores: cpu_cores,
        logical_cores: logical_count,
        platform_type,
        acceleration_features,
        platform_notes,
    }
}

/// Enumerates PCI GPU (`0x03`), network (`0x02`), and audio (`0x04`) controllers from sysfs.
pub fn inspect_pci_devices() -> (Vec<PciDevice>, Vec<PciDevice>, Vec<PciDevice>) {
    let mut gpus = Vec::new();
    let mut network_devices = Vec::new();
    let mut audio_devices = Vec::new();

    let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") else {
        return (gpus, network_devices, audio_devices);
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let read_hex = |name: &str| {
            fs::read_to_string(path.join(name))
                .unwrap_or_default()
                .trim()
                .to_lowercase()
        };
        let vendor_id = read_hex("vendor");
        let device_id = read_hex("device");
        let class_id = read_hex("class");

        let (bucket, device_type) = if class_id.starts_with("0x02") {
            let ty = if class_id.starts_with("0x0280") {
                "Wireless Network Controller (Wi-Fi)"
            } else {
                "Wired Ethernet Controller"
            };
            (&mut network_devices, ty)
        } else if class_id.starts_with("0x03") {
            let ty = if class_id.starts_with("0x0302") {
                "3D Controller"
            } else {
                "VGA Compatible Controller"
            };
            (&mut gpus, ty)
        } else if class_id.starts_with("0x04") {
            (&mut audio_devices, "Multimedia Audio Controller")
        } else {
            continue;
        };

        let driver = path
            .join("driver")
            .read_link()
            .ok()
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()));

        let vendor_name = match vendor_id.as_str() {
            "0x10de" => "NVIDIA Corporation".to_string(),
            "0x1002" => "AMD / ATI Technologies".to_string(),
            "0x8086" => "Intel Corporation".to_string(),
            "0x10ec" => "Realtek Semiconductor".to_string(),
            "0x14e4" => "Broadcom Inc.".to_string(),
            "0x168c" | "0x1969" => "Qualcomm Atheros".to_string(),
            "0x14c3" => "MediaTek Corp.".to_string(),
            "0x1814" => "Ralink / MediaTek".to_string(),
            "0x106b" => "Apple Inc.".to_string(),
            "0x1af4" => "Red Hat / VirtIO (Virtual Machine)".to_string(),
            "0x15ad" => "VMware (Virtual Machine)".to_string(),
            _ => format!("Vendor {}", vendor_id),
        };

        bucket.push(PciDevice {
            slot: entry.file_name().to_string_lossy().to_string(),
            vendor_id,
            device_id,
            class_id,
            driver,
            vendor_name,
            device_type: device_type.to_string(),
        });
    }

    (gpus, network_devices, audio_devices)
}
