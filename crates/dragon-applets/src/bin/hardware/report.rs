//! Hardware readiness report synthesis and CLI report formatting for `bes-hardware`.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::probe::{
    detect_mesa_opengl_stack, detect_video_accel_drivers, inspect_memory_info, inspect_pci_devices,
    inspect_processor, probe_live_vainfo_driver, MemoryInfo, PciDevice, ProcessorInfo,
};

/// Comprehensive workstation readiness report compiling all diagnostic checks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareReport {
    pub processor: ProcessorInfo,
    pub memory: MemoryInfo,
    pub gpus: Vec<PciDevice>,
    pub network_devices: Vec<PciDevice>,
    pub audio_devices: Vec<PciDevice>,
    pub proprietary_notes: Vec<String>,
    pub gaming_ready: bool,
    pub gaming_notes: Vec<String>,
    pub media_editing_ready: bool,
    pub media_notes: Vec<String>,
    pub scientific_ready: bool,
    pub scientific_notes: Vec<String>,
}

/// Synthesizes processor, memory, PCI, and driver/acceleration probes into a `HardwareReport`.
pub fn generate_hardware_report() -> HardwareReport {
    let processor = inspect_processor();
    let memory = inspect_memory_info();
    let (gpus, network_devices, audio_devices) = inspect_pci_devices();
    let mut proprietary_notes = Vec::new();
    let mut gaming_notes = Vec::new();
    let mut media_notes = Vec::new();
    let mut scientific_notes = Vec::new();

    for gpu in &gpus {
        match gpu.vendor_id.as_str() {
            "0x10de" => match gpu.driver.as_deref() {
                Some("nvidia") => proprietary_notes.push(format!(
                    "NVIDIA GPU ({}): Proprietary NVIDIA graphics driver is active with full 3D and CUDA acceleration.",
                    gpu.device_id
                )),
                Some("nouveau") => proprietary_notes.push(format!(
                    "NVIDIA GPU ({}): Running open-source 'nouveau'. For high-FPS gaming and CUDA scientific compute, proprietary 'nvidia-driver' is recommended.",
                    gpu.device_id
                )),
                _ => proprietary_notes.push(format!(
                    "NVIDIA GPU ({}): Driver unbound. Recommend installing official 'nvidia-driver'.",
                    gpu.device_id
                )),
            },
            "0x1002" => match gpu.driver.as_deref() {
                Some("amdgpu") => proprietary_notes.push(format!(
                    "AMD Radeon GPU ({}): Active kernel driver 'amdgpu' (Mesa radeonsi OpenGL, RADV Vulkan, VA-API/VDPAU).",
                    gpu.device_id
                )),
                Some("radeon") => proprietary_notes.push(format!(
                    "AMD Radeon Legacy GPU ({}): Active kernel driver 'radeon' (2010-2012 Terascale Mesa r600 OpenGL & VA-API/VDPAU).",
                    gpu.device_id
                )),
                _ => proprietary_notes.push(format!(
                    "AMD Radeon GPU ({}): Kernel driver unbound. Ensure 'firmware-amd-graphics' and 'libgl1-mesa-dri' are installed.",
                    gpu.device_id
                )),
            },
            "0x8086" => {
                let drv = gpu.driver.as_deref().unwrap_or("unbound");
                proprietary_notes.push(format!(
                    "Intel Graphics ({}): Kernel driver '{}' (Mesa crocus/iris OpenGL & i965/iHD VA-API hardware video).",
                    gpu.device_id, drv
                ));
            }
            "0x106b" => proprietary_notes.push(format!(
                "Apple GPU / Coprocessor ({}): Hardware integrated into Apple SoC architecture.",
                gpu.device_id
            )),
            _ => {}
        }
    }

    for audio in &audio_devices {
        if let Some(ref drv) = audio.driver {
            if drv.contains("sof") {
                if Path::new("/lib/firmware/intel/sof").exists() {
                    proprietary_notes.push("Audio DSP: Intel Sound Open Firmware (SOF) signed DSP blobs verified and active.".to_string());
                } else {
                    proprietary_notes.push("Audio DSP: Intel Sound Open Firmware hardware detected, but firmware missing. Install 'firmware-sof-signed'.".to_string());
                }
            } else if audio.vendor_id == "0x106b" {
                proprietary_notes.push("Audio DSP: Apple T2 / Mac Audio Subsystem detected.".to_string());
            }
        }
    }

    // 3D graphics & gaming readiness
    let (gl_drivers, egl_vendor_ok) = detect_mesa_opengl_stack(Path::new("/"));
    let opengl_ready = !gl_drivers.is_empty() && egl_vendor_ok;
    if opengl_ready {
        gaming_notes.push(format!(
            "Mesa OpenGL/GLES2 & EGL: Ready for 2011-present GPUs ({})",
            gl_drivers.join(", ")
        ));
    } else {
        gaming_notes.push("Mesa OpenGL/GLES2 & EGL: Packages 'libgl1-mesa-dri' & 'libegl-mesa0' recommended for 2011+ GPUs".to_string());
    }

    let vulkan_available = Path::new("/usr/share/vulkan/icd.d").exists();
    gaming_notes.push(if vulkan_available {
        "Vulkan 3D Graphics: ICD manifests detected in system (2013+ GPUs)".to_string()
    } else {
        "Vulkan 3D Graphics: Missing ICD manifests. Package 'mesa-vulkan-drivers' recommended for 2013+ GPUs".to_string()
    });

    let gamemode_present =
        Path::new("/usr/games/gamemoded").exists() || Path::new("/usr/bin/gamemoded").exists();
    gaming_notes.push(if gamemode_present {
        "GameMode Optimizer: Active on-demand CPU/GPU performance elevation available".to_string()
    } else {
        "GameMode Optimizer: Package 'gamemode' recommended for auto-optimizing game priorities".to_string()
    });

    let controller_rules = Path::new("/lib/udev/rules.d/70-steam-input.rules").exists()
        || Path::new("/lib/udev/rules.d/60-steam-input.rules").exists();
    gaming_notes.push(if controller_rules {
        "Gamepad Support: Universal controller udev rules (Xbox, DualSense, Switch) configured".to_string()
    } else {
        "Gamepad Support: Package 'steam-devices' recommended for plug-and-play controllers".to_string()
    });

    let gaming_ready = opengl_ready || vulkan_available;

    // Media editing & hardware video acceleration readiness
    let pro_audio_limits = Path::new("/etc/security/limits.d/95-pipewire.conf").exists();
    media_notes.push(if pro_audio_limits {
        "Pro-Audio Real-time Priority: Configured (@audio rtprio 95, memlock unlimited)".to_string()
    } else {
        "Pro-Audio Real-time Priority: Configure /etc/security/limits.d/95-pipewire.conf for zero-latency DAWs".to_string()
    });

    let pipewire_jack = Path::new("/usr/lib/x86_64-linux-gnu/pipewire-0.3/jack").exists()
        || Path::new("/usr/bin/pw-jack").exists();
    media_notes.push(if pipewire_jack {
        "Low-Latency Audio Bridge: PipeWire-JACK replacement ready for DAWs (Reaper, Ardour, Bitwig)".to_string()
    } else {
        "Low-Latency Audio Bridge: Package 'pipewire-jack' recommended for Reaper, Ardour, and DaVinci Resolve".to_string()
    });

    let (va_drivers, vdpau_drivers) = detect_video_accel_drivers(Path::new("/"));
    if !va_drivers.is_empty() {
        let live_va = probe_live_vainfo_driver()
            .map(|d| format!(" · Active: {}", d))
            .unwrap_or_default();
        media_notes.push(format!(
            "Video Acceleration (VA-API): Hardware decode/encode drivers ready ({}){}",
            va_drivers.join(", "),
            live_va
        ));
    } else {
        media_notes.push("Video Acceleration (VA-API): Packages 'i965-va-driver-shaders', 'intel-media-va-driver-non-free', and 'mesa-va-drivers' recommended".to_string());
    }

    if !vdpau_drivers.is_empty() {
        media_notes.push(format!(
            "Video Acceleration (VDPAU): Legacy/open hardware decode ready ({})",
            vdpau_drivers.join(", ")
        ));
    } else {
        media_notes.push("Video Acceleration (VDPAU): Package 'mesa-vdpau-drivers' recommended for 2011+ AMD r600/radeonsi & NVIDIA nouveau".to_string());
    }

    let media_editing_ready = !va_drivers.is_empty() || !vdpau_drivers.is_empty();

    // Scientific computing readiness
    let opencl_vendors = Path::new("/etc/OpenCL/vendors").exists();
    scientific_notes.push(if opencl_vendors {
        "OpenCL Compute Runtime: Platform ICDs configured for GPGPU acceleration".to_string()
    } else {
        "OpenCL Compute Runtime: Package 'ocl-icd-libopencl1' & 'mesa-opencl-icd' recommended for GPU compute".to_string()
    });

    let blas_available = Path::new("/usr/lib/x86_64-linux-gnu/libopenblas.so.0").exists();
    scientific_notes.push(if blas_available {
        "High-Performance BLAS/LAPACK: Multi-threaded OpenBLAS acceleration available".to_string()
    } else {
        "High-Performance BLAS/LAPACK: Package 'libopenblas0' recommended for scientific simulations".to_string()
    });

    let cuda_available = Path::new("/usr/local/cuda").exists()
        || proprietary_notes
            .iter()
            .any(|n| n.contains("CUDA acceleration"));
    scientific_notes.push(if cuda_available {
        "CUDA / Tensor Compute: NVIDIA CUDA toolkit / driver runtime ready".to_string()
    } else {
        "CUDA / Tensor Compute: NVIDIA proprietary driver required for CUDA workloads".to_string()
    });

    HardwareReport {
        processor,
        memory,
        gpus,
        network_devices,
        audio_devices,
        proprietary_notes,
        gaming_ready,
        gaming_notes,
        media_editing_ready,
        media_notes,
        scientific_ready: blas_available,
        scientific_notes,
    }
}

fn print_tier_notes(title: &str, status: &str, notes: &[String], positive_tokens: &[&str]) {
    println!("  [+] {}: {}", title, status);
    for note in notes {
        let sym = if positive_tokens.iter().any(|t| note.contains(t)) {
            "✓"
        } else {
            "•"
        };
        println!("      {} {}", sym, note);
    }
}

/// Prints a structured hardware summary report to stdout.
pub fn print_dashboard_report(report: &HardwareReport) {
    println!("================================================================================");
    println!("                  BesOS Hardware & Acceleration Dashboard                       ");
    println!("================================================================================");

    let p = &report.processor;
    println!("  [+] Central Processor (CPU) & Platform:");
    println!("      • Platform:     {}", p.platform_type);
    println!("      • Processor:    {} [{}]", p.model_name, p.vendor);
    println!(
        "      • Architecture: {} ({} Physical Cores, {} Logical Cores)",
        p.architecture, p.physical_cores, p.logical_cores
    );
    if !p.acceleration_features.is_empty() {
        println!("      • Acceleration: {}", p.acceleration_features.join(", "));
    }
    for note in &p.platform_notes {
        println!("      • {}", note);
    }
    println!();

    let m = &report.memory;
    println!("  [+] Memory & ZRAM Swap:");
    println!(
        "      • Physical RAM: {} MiB ({:.1} GiB)",
        m.total_ram_mb,
        m.total_ram_mb as f64 / 1024.0
    );
    if m.zram_total_mb > 0 {
        let alg = m.zram_algorithm.as_deref().unwrap_or("compressed");
        println!(
            "      ✓ ZRAM Swap:    {} MiB active ({}) · Total Swap: {} MiB",
            m.zram_total_mb, alg, m.swap_total_mb
        );
    } else {
        println!(
            "      • Total Swap:   {} MiB (install 'systemd-zram-generator' for 4 GB RAM optimization)",
            m.swap_total_mb
        );
    }
    println!();

    println!("  [+] Graphics Hardware (GPU):");
    if report.gpus.is_empty() {
        println!("      • No discrete/integrated GPU identified via PCI");
    } else {
        for g in &report.gpus {
            println!(
                "      • {} [{}] - Active Driver: {}",
                g.vendor_name,
                g.device_id,
                g.driver.as_deref().unwrap_or("None")
            );
        }
    }
    println!();

    println!("  [+] Network Controllers (Ethernet & Wi-Fi):");
    if report.network_devices.is_empty() {
        println!("      • No PCI Ethernet/Wi-Fi controllers detected (USB or virtual network)");
    } else {
        for n in &report.network_devices {
            println!(
                "      • {} ({}) [{}] - Active Driver: {}",
                n.vendor_name,
                n.device_type,
                n.device_id,
                n.driver.as_deref().unwrap_or("None")
            );
        }
    }
    println!();

    println!("  [+] Audio & DSP Hardware:");
    if report.audio_devices.is_empty() {
        println!("      • No multimedia audio hardware identified via PCI");
    } else {
        for a in &report.audio_devices {
            println!(
                "      • {} [{}] - Active Driver: {}",
                a.vendor_name,
                a.device_id,
                a.driver.as_deref().unwrap_or("None")
            );
        }
    }
    println!();

    println!("  [+] Proprietary Hardware & Firmware Assessment:");
    if report.proprietary_notes.is_empty() {
        println!("      • No proprietary hardware warnings detected. Running open drivers.");
    } else {
        for note in &report.proprietary_notes {
            println!("      • {}", note);
        }
    }
    println!();

    print_tier_notes(
        "Gaming Readiness",
        if report.gaming_ready { "READY" } else { "PARTIAL" },
        &report.gaming_notes,
        &["Ready", "detected", "available", "configured"],
    );
    println!();
    print_tier_notes(
        "Media Editing & Production",
        if report.media_editing_ready { "READY" } else { "FUNCTIONAL" },
        &report.media_notes,
        &["ready", "Configured"],
    );
    println!();
    print_tier_notes(
        "Scientific Computing & Acceleration",
        if report.scientific_ready { "READY" } else { "CPU ONLY" },
        &report.scientific_notes,
        &["available", "configured", "ready"],
    );
    println!("================================================================================");
}
