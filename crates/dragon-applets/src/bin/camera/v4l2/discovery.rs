//! V4L2 camera hardware discovery, control querying/mutation, hypervisor diagnostics,
//! and driver/firmware auditing.

use std::ffi::{c_int, CString};
use std::fs;
use std::path::Path;

use super::abi::*;
use super::types::*;

/// Returns `true` if a V4L2 device capability bitmask represents a directly usable
/// capture camera (single-planar or multi-planar, streaming or read/write, and not MC-only).
pub fn is_supported_capture_caps(eff_caps: u32) -> bool {
    if (eff_caps & crate::mipi::V4L2_CAP_IO_MC) != 0 {
        return false;
    }
    let has_cap = (eff_caps & (V4L2_CAP_VIDEO_CAPTURE | V4L2_CAP_VIDEO_CAPTURE_MPLANE)) != 0;
    let has_io = (eff_caps & (V4L2_CAP_STREAMING | V4L2_CAP_READWRITE)) != 0;
    has_cap && has_io
}

fn read_usb_removable_for_video(video_name: &str) -> Option<String> {
    let mut dir = fs::canonicalize(format!("/sys/class/video4linux/{}/device", video_name)).ok()?;
    for _ in 0..5 {
        let rem = dir.join("removable");
        if rem.exists() {
            if let Ok(s) = fs::read_to_string(&rem) {
                let t = s.trim().to_string();
                if !t.is_empty() {
                    return Some(t);
                }
            }
        }
        if !dir.pop() {
            break;
        }
    }
    None
}

pub(crate) fn query_device_formats_and_resolutions(
    handle: &V4l2Handle,
    buf_type: u32,
) -> (Vec<u32>, Vec<Resolution>) {
    let mut formats = Vec::new();
    let mut set = Vec::new();
    for idx in 0..32u32 {
        let mut fdesc = V4l2FmtDesc {
            index: idx,
            buf_type,
            ..Default::default()
        };
        if unsafe { handle.ioctl_ptr(VIDIOC_ENUM_FMT, &mut fdesc) } != 0 {
            break;
        }
        if !formats.contains(&fdesc.pixelformat) {
            formats.push(fdesc.pixelformat);
        }
    }

    let query_fmts = if formats.is_empty() {
        vec![V4L2_PIX_FMT_YUYV, V4L2_PIX_FMT_MJPEG, V4L2_PIX_FMT_RGB24]
    } else {
        formats.clone()
    };

    for pixfmt in query_fmts {
        for idx in 0..32u32 {
            let mut fs_enum = V4l2FrmsizeEnum {
                index: idx,
                pixel_format: pixfmt,
                ..Default::default()
            };
            if unsafe { handle.ioctl_ptr(VIDIOC_ENUM_FRAMESIZES, &mut fs_enum) } != 0 {
                break;
            }
            if fs_enum.ftype == V4L2_FRMSIZE_TYPE_DISCRETE {
                let r = Resolution {
                    width: fs_enum.data[0],
                    height: fs_enum.data[1],
                };
                if r.width >= 160 && r.height >= 120 && r.width <= 3840 && !set.contains(&r) {
                    set.push(r);
                }
            } else if matches!(
                fs_enum.ftype,
                V4L2_FRMSIZE_TYPE_STEPWISE | V4L2_FRMSIZE_TYPE_CONTINUOUS
            ) {
                let (min_w, max_w, min_h, max_h) = (
                    fs_enum.data[0],
                    fs_enum.data[1],
                    fs_enum.data[3],
                    fs_enum.data[4],
                );
                for cand in [
                    Resolution { width: 1920, height: 1080 },
                    Resolution { width: 1280, height: 720 },
                    Resolution { width: 640, height: 480 },
                    Resolution { width: 320, height: 240 },
                ] {
                    if cand.width >= min_w
                        && cand.width <= max_w
                        && cand.height >= min_h
                        && cand.height <= max_h
                        && !set.contains(&cand)
                    {
                        set.push(cand);
                    }
                }
                break;
            }
        }
    }

    if set.is_empty() {
        let fallback = if buf_type == V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE {
            let mut gfmt = crate::mipi::V4l2FormatMplane {
                buf_type,
                ..Default::default()
            };
            (unsafe { handle.ioctl_ptr(VIDIOC_G_FMT, &mut gfmt) } == 0)
                .then_some((gfmt.pix_mp.width, gfmt.pix_mp.height, gfmt.pix_mp.pixelformat))
        } else {
            let mut gfmt = V4l2Format::default();
            (unsafe { handle.ioctl_ptr(VIDIOC_G_FMT, &mut gfmt) } == 0)
                .then_some((gfmt.pix.width, gfmt.pix.height, gfmt.pix.pixelformat))
        };
        if let Some((w, h, pf)) = fallback.filter(|&(w, h, _)| w >= 160 && h >= 120) {
            set.push(Resolution { width: w, height: h });
            if formats.is_empty() && pf != 0 {
                formats.push(pf);
            }
        } else {
            set.push(Resolution { width: 640, height: 480 });
        }
    }
    set.sort_by_key(|a| std::cmp::Reverse(a.width * a.height));
    (formats, set)
}

/// Queries enabled, mutable integer/boolean V4L2 controls on an open raw fd (shared by V4L2 & MIPI).
pub unsafe fn query_v4l2_controls_fd(fd: c_int, control_ids: &[u32]) -> Vec<CameraControl> {
    let mut out = Vec::new();
    for &cid in control_ids {
        let mut qc = V4l2QueryCtrl {
            id: cid,
            ..Default::default()
        };
        if ioctl(fd, VIDIOC_QUERYCTRL, &mut qc) != 0 {
            continue;
        }
        if (qc.flags & (V4L2_CTRL_FLAG_DISABLED | V4L2_CTRL_FLAG_READ_ONLY | V4L2_CTRL_FLAG_INACTIVE))
            != 0
        {
            continue;
        }
        if qc.ctype != V4L2_CTRL_TYPE_INTEGER && qc.ctype != V4L2_CTRL_TYPE_BOOLEAN {
            continue;
        }
        let mut ctrl = V4l2Control {
            id: cid,
            value: qc.default_value,
        };
        let _ = ioctl(fd, VIDIOC_G_CTRL, &mut ctrl);
        out.push(CameraControl {
            id: cid,
            name: c_bytes_to_string(&qc.name),
            min: qc.minimum,
            max: qc.maximum,
            step: qc.step.max(1),
            default_value: qc.default_value,
            value: ctrl.value,
            is_bool: qc.ctype == V4L2_CTRL_TYPE_BOOLEAN,
        });
    }
    out
}

/// Sets a real hardware V4L2 or MIPI sensor subdev control on `device_path` (works even while streaming!).
pub fn set_device_control(device_path: &str, ctrl_id: u32, value: i32) -> bool {
    if crate::vm_bridge::is_vm_device_path(device_path) {
        return false;
    }
    if crate::mipi::is_mipi_device_path(device_path) {
        return crate::mipi::set_mipi_sensor_control(device_path, ctrl_id, value);
    }
    let Ok(c_path) = CString::new(device_path) else {
        return false;
    };
    unsafe {
        let Some(handle) = V4l2Handle::open_raw(&c_path).or_else(|| V4l2Handle::open_libv4l2(&c_path))
        else {
            return false;
        };
        let mut ctrl = V4l2Control { id: ctrl_id, value };
        handle.ioctl_ptr(VIDIOC_S_CTRL, &mut ctrl) == 0
    }
}

/// Detects whether BesOS is running inside a virtual machine hypervisor.
pub fn detect_hypervisor() -> Option<String> {
    let dmi = [
        "/sys/class/dmi/id/sys_vendor",
        "/sys/class/dmi/id/product_name",
        "/sys/class/dmi/id/bios_vendor",
    ]
    .iter()
    .filter_map(|p| fs::read_to_string(p).ok())
    .collect::<Vec<_>>()
    .join(" ")
    .to_ascii_lowercase();

    if dmi.contains("qemu") || dmi.contains("bochs") {
        return Some("QEMU/KVM".to_string());
    }
    if dmi.contains("virtualbox") || dmi.contains("innotek") {
        return Some("VirtualBox".to_string());
    }
    if dmi.contains("vmware") {
        return Some("VMware".to_string());
    }
    if dmi.contains("microsoft corporation") && dmi.contains("virtual") {
        return Some("Hyper-V".to_string());
    }
    if dmi.contains("parallels") {
        return Some("Parallels".to_string());
    }
    if let Ok(cpu) = fs::read_to_string("/proc/cpuinfo") {
        if cpu
            .lines()
            .any(|l| l.starts_with("flags") && l.split_whitespace().any(|f| f == "hypervisor"))
        {
            return Some("Virtual Machine".to_string());
        }
    }
    None
}

/// Returns an actionable, environment-aware diagnostic message when zero cameras are detected.
pub fn diagnose_no_camera_hint() -> String {
    if let Some(diag) = crate::vm_bridge::last_bridge_diagnostic() {
        return diag;
    }
    if let Some(hv) = detect_hypervisor() {
        if hv == "QEMU/KVM" {
            return "Running in QEMU/KVM without a webcam — launch via ./iso-builder/run-vm.sh (or attach a USB webcam).".to_string();
        }
        return format!(
            "Running in {} without a virtual webcam — enable webcam passthrough in {} settings or attach a USB webcam.",
            hv, hv
        );
    }
    if let Ok(entries) = fs::read_dir("/sys/bus/usb/devices") {
        for ent in entries.flatten() {
            let vid = fs::read_to_string(ent.path().join("idVendor")).unwrap_or_default();
            let pid = fs::read_to_string(ent.path().join("idProduct")).unwrap_or_default();
            if vid.trim().eq_ignore_ascii_case("8086") && pid.trim().eq_ignore_ascii_case("0b63") {
                return "Intel LJCA MIPI camera controller detected — initializing sensor; click Refresh shortly or run bes-camera --check-drivers.".to_string();
            }
        }
    }
    "No webcam attached — plug in a USB camera (auto-detected) or switch to Gallery.".to_string()
}

/// Discovers all built-in MIPI CSI-2 / Media Controller cameras (`/dev/media*` -> Intel IPU6/IPU3/VIMC),
/// standard V4L2 video capture cameras (`/dev/video0..63`, both single- and multi-planar), and
/// QEMU VirtIO-Serial host-bridged webcams (`/dev/virtio-ports/org.besos.webcam.0`).
pub fn enumerate_cameras() -> Vec<CameraDevice> {
    let (mut cams, hidden_mc_videos) = crate::mipi::enumerate_mipi_cameras();

    for idx in 0..64 {
        let vname = format!("video{}", idx);
        let path = format!("/dev/{}", vname);
        if hidden_mc_videos.contains(&path) || !Path::new(&path).exists() {
            continue;
        }
        let Ok(c_path) = CString::new(path.as_str()) else {
            continue;
        };
        unsafe {
            let Some(handle) =
                V4l2Handle::open_raw(&c_path).or_else(|| V4l2Handle::open_raw_rdonly(&c_path))
            else {
                continue;
            };
            let mut cap = V4l2Capability::default();
            if handle.ioctl_ptr(VIDIOC_QUERYCAP, &mut cap) != 0 {
                continue;
            }
            let eff_caps = if (cap.capabilities & V4L2_CAP_DEVICE_CAPS) != 0 {
                cap.device_caps
            } else {
                cap.capabilities
            };
            if !is_supported_capture_caps(eff_caps) {
                continue;
            }
            let buf_type = if (eff_caps & V4L2_CAP_VIDEO_CAPTURE) != 0 {
                V4L2_BUF_TYPE_VIDEO_CAPTURE
            } else {
                V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE
            };
            let driver = c_bytes_to_string(&cap.driver);
            let card = c_bytes_to_string(&cap.card);
            let bus_info = c_bytes_to_string(&cap.bus_info);
            let rem = read_usb_removable_for_video(&vname);
            let kind = classify_camera_kind(&driver, &card, &bus_info, rem.as_deref());
            let (native_formats, resolutions) =
                query_device_formats_and_resolutions(&handle, buf_type);
            let controls = query_v4l2_controls_fd(handle.fd, KNOWN_CAMERA_CONTROLS);

            cams.push(CameraDevice {
                path,
                name: if card.is_empty() { vname } else { card },
                driver,
                bus_info,
                kind,
                native_formats,
                resolutions,
                controls,
            });
        }
    }

    cams.extend(crate::vm_bridge::enumerate_vm_cameras());
    cams
}

fn is_camera_kernel_module(m: &str) -> bool {
    matches!(
        m,
        "uvcvideo" | "videodev" | "mc" | "ipu_bridge" | "hi556" | "vivid" | "vimc" | "v4l2loopback"
    ) || m.ends_with("_ljca")
        || [
            "gspca",
            "intel_ipu",
            "ipu3",
            "ivsc",
            "mei_vsc",
            "intel_skl_int3472",
            "ov01",
            "ov02",
            "ov08",
            "ov13",
            "ov26",
            "ov27",
            "ov56",
            "ov88",
            "imx2",
            "imx3",
        ]
        .iter()
        .any(|prefix| m.starts_with(prefix))
}

/// Audits installed camera drivers, MIPI Media Controller pipelines, VM webcam bridge,
/// V4L2/PipeWire plugins, and Intel IPU/IVSC firmware.
pub fn audit_camera_drivers() -> CameraDriverAudit {
    let mut video_nodes = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/video4linux") {
        for ent in entries.flatten() {
            let vname = ent.file_name().to_string_lossy().into_owned();
            let card = fs::read_to_string(ent.path().join("name"))
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "Camera".to_string());
            video_nodes.push(format!("/dev/{}: {}", vname, card));
        }
        video_nodes.sort();
    }

    let (pipelines, _) = crate::mipi::discover_mipi_pipelines();
    let mipi_pipelines: Vec<String> = pipelines
        .into_iter()
        .map(|p| {
            let chain: Vec<String> = std::iter::once(p.sensor_name.clone())
                .chain(p.bridges.iter().map(|b| b.entity_name.clone()))
                .chain(std::iter::once(format!("{} ({})", p.capture_name, p.capture_video)))
                .collect();
            format!("{} [{}]: {}", p.media_path, p.media_driver, chain.join(" -> "))
        })
        .collect();

    let mut loaded_modules = Vec::new();
    if let Ok(mods) = fs::read_to_string("/proc/modules") {
        for line in mods.lines() {
            if let Some(m) = line.split_whitespace().next() {
                if is_camera_kernel_module(m) {
                    loaded_modules.push(m.to_string());
                }
            }
        }
        loaded_modules.sort();
    }

    let firmware_present = [
        ("Intel IPU3/6/7 ISP", "/lib/firmware/intel/ipu"),
        ("Intel IVSC Sensors", "/lib/firmware/intel/vsc"),
    ]
    .iter()
    .filter(|(_, p)| Path::new(p).exists())
    .map(|(label, _)| (*label).to_string())
    .collect();

    CameraDriverAudit {
        video_nodes,
        mipi_pipelines,
        loaded_modules,
        has_libv4l2: Path::new("/lib/x86_64-linux-gnu/libv4l2.so.0").exists()
            || Path::new("/usr/lib/x86_64-linux-gnu/libv4l2.so.0").exists(),
        has_spa_v4l2: Path::new("/usr/lib/x86_64-linux-gnu/spa-0.2/v4l2/libspa-v4l2.so").exists(),
        has_spa_libcamera: Path::new(
            "/usr/lib/x86_64-linux-gnu/spa-0.2/libcamera/libspa-libcamera.so",
        )
        .exists(),
        firmware_present,
        vm_bridge_port: crate::vm_bridge::find_guest_virtio_webcam_port(),
        hypervisor: detect_hypervisor(),
    }
}
