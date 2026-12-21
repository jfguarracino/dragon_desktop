//! Camera domain types, FourCC formatting, and hardware kind classification.

use super::abi::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraKind {
    BuiltInMipi,
    BuiltInUsb,
    PluggedInUsb,
    VmPassthrough,
    Virtual,
}

impl CameraKind {
    pub fn badge(self) -> &'static str {
        match self {
            CameraKind::BuiltInMipi => "Built-in • MIPI/ISP",
            CameraKind::BuiltInUsb => "Built-in",
            CameraKind::PluggedInUsb => "Plugged-in • USB",
            CameraKind::VmPassthrough => "VM Passthrough",
            CameraKind::Virtual => "Virtual V4L2",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

impl Resolution {
    pub fn label(self) -> String {
        format!("{}×{}", self.width, self.height)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraControl {
    pub id: u32,
    pub name: String,
    pub min: i32,
    pub max: i32,
    pub step: i32,
    pub default_value: i32,
    pub value: i32,
    pub is_bool: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraDevice {
    pub path: String,
    pub name: String,
    pub driver: String,
    pub bus_info: String,
    pub kind: CameraKind,
    pub native_formats: Vec<u32>,
    pub resolutions: Vec<Resolution>,
    pub controls: Vec<CameraControl>,
}

impl CameraDevice {
    pub fn display_label(&self) -> String {
        format!("{} [{}]", self.name, self.kind.badge())
    }

    pub fn preferred_resolution(&self) -> Resolution {
        // Built-in MIPI CSI-2 sensors (e.g. OV01A10 1280×800) work best at their native
        // full sensor readout resolution (highest resolution first).
        if self.kind == CameraKind::BuiltInMipi {
            if let Some(&native) = self.resolutions.first() {
                return native;
            }
        }
        for target in [
            Resolution { width: 1280, height: 720 },
            Resolution { width: 640, height: 480 },
            Resolution { width: 800, height: 600 },
        ] {
            if self.resolutions.contains(&target) {
                return target;
            }
        }
        self.resolutions
            .first()
            .copied()
            .unwrap_or(Resolution { width: 640, height: 480 })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraDriverAudit {
    pub video_nodes: Vec<String>,
    pub mipi_pipelines: Vec<String>,
    pub loaded_modules: Vec<String>,
    pub has_libv4l2: bool,
    pub has_spa_v4l2: bool,
    pub has_spa_libcamera: bool,
    pub firmware_present: Vec<String>,
    pub vm_bridge_port: Option<String>,
    pub hypervisor: Option<String>,
}

#[derive(Clone)]
pub struct LiveFrame {
    pub width: u32,
    pub height: u32,
    pub rgb24: Vec<u8>,
    pub seq: u64,
}

pub fn fourcc_to_string(fcc: u32) -> String {
    fcc.to_le_bytes()
        .iter()
        .map(|&b| if b.is_ascii_graphic() { b as char } else { '?' })
        .collect()
}

pub fn parse_fourcc(s: &str) -> Option<u32> {
    let t = s.trim().to_ascii_uppercase();
    let b = t.as_bytes();
    (b.len() == 4).then(|| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Returns `true` if `pixfmt` is decoded directly in Rust without `libv4lconvert`.
pub fn is_directly_supported_pixfmt(pixfmt: u32) -> bool {
    matches!(
        pixfmt,
        V4L2_PIX_FMT_YUYV
            | V4L2_PIX_FMT_UYVY
            | V4L2_PIX_FMT_YVYU
            | V4L2_PIX_FMT_VYUY
            | V4L2_PIX_FMT_NV12
            | V4L2_PIX_FMT_NV21
            | V4L2_PIX_FMT_YUV420
            | V4L2_PIX_FMT_YVU420
            | V4L2_PIX_FMT_RGB24
            | V4L2_PIX_FMT_BGR24
            | V4L2_PIX_FMT_XRGB32
            | V4L2_PIX_FMT_BGR32
            | V4L2_PIX_FMT_XBGR32
            | V4L2_PIX_FMT_RGB32
            | V4L2_PIX_FMT_RGB565
            | V4L2_PIX_FMT_MJPEG
            | V4L2_PIX_FMT_JPEG
    )
}

/// Extracts a trimmed UTF-8 string from a NUL-terminated fixed kernel byte buffer.
pub fn c_bytes_to_string(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}

/// Classifies a V4L2 camera into Built-in MIPI/ISP, Built-in Integrated USB, Plugged-in USB, or Virtual.
pub fn classify_camera_kind(
    driver: &str,
    card: &str,
    bus_info: &str,
    sysfs_removable: Option<&str>,
) -> CameraKind {
    let d = driver.to_ascii_lowercase();
    let c = card.to_ascii_lowercase();
    let b = bus_info.to_ascii_lowercase();

    if d.contains("vivid") || d.contains("v4l2loopback") || d.contains("vimc") || b.contains("vivid")
    {
        return CameraKind::Virtual;
    }
    if d.contains("ipu") || d.contains("cio2") || d.contains("isp") || b.starts_with("pci:") {
        return CameraKind::BuiltInMipi;
    }
    if sysfs_removable == Some("fixed") {
        return CameraKind::BuiltInUsb;
    }
    if sysfs_removable == Some("removable") {
        return CameraKind::PluggedInUsb;
    }
    if [
        "integrated",
        "internal",
        "laptop",
        "webcam hd",
        "facetime",
        "chicony",
        "bison",
        "quanta",
        "sunplus",
        "azurewave",
    ]
    .iter()
    .any(|kw| c.contains(kw))
    {
        return CameraKind::BuiltInUsb;
    }
    if b.starts_with("usb") || d.contains("uvc") || d.contains("gspca") {
        return CameraKind::PluggedInUsb;
    }
    CameraKind::BuiltInUsb
}
