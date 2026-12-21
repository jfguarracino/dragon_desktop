//! Host-side camera source discovery for the QEMU VirtIO-Serial webcam bridge
//! (USB UVC, `v4l2-relayd`/`v4l2loopback`, PipeWire, libcamera, native Intel IPU6 SoftISP, `icamerasrc`).

use std::process::{Command, Stdio};

use crate::v4l2::{enumerate_cameras, CameraDevice, CameraKind};

use super::protocol::is_vm_device_path;

#[derive(Debug, Clone)]
pub(crate) enum HostCameraSource {
    TestPattern,
    Native(CameraDevice),
    Gstreamer {
        element: &'static str,
        name: String,
    },
}

fn gst_element_available(elem: &str) -> bool {
    Command::new("gst-inspect-1.0")
        .arg(elem)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn host_pipewire_has_video_source() -> Option<String> {
    let out = Command::new("pw-dump")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let txt = String::from_utf8_lossy(&out.stdout);
    // Look for PipeWire Video/Source nodes (e.g. libcamera / IPU6 / UVC camera exposed by host PipeWire)
    if txt.contains("\"media.class\": \"Video/Source\"")
        || txt.contains("\"media.class\":\"Video/Source\"")
    {
        for chunk in txt.split("\"Video/Source\"").skip(1) {
            let head = &chunk[..chunk.len().min(600)];
            if let Some(pos) = head.find("\"node.description\"") {
                let tail = &head[pos + "\"node.description\"".len()..];
                if let Some(q1) = tail.find('"') {
                    let after = &tail[q1 + 1..];
                    if let Some(q2) = after.find('"') {
                        let desc = after[..q2].trim();
                        if !desc.is_empty() {
                            return Some(format!("{} (Host PipeWire)", desc));
                        }
                    }
                }
            }
        }
        return Some("Host PipeWire Camera".to_string());
    }
    None
}

fn host_libcamera_has_camera() -> Option<String> {
    if let Ok(out) = Command::new("cam")
        .arg("-l")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            for line in txt.lines() {
                let t = line.trim();
                if t.starts_with("1:") || t.starts_with("0:") {
                    return Some(format!("Host libcamera ({})", t));
                }
            }
        }
    }
    None
}

/// Discovers an ordered fallback list of working camera sources on the host machine.
/// Supports Dell XPS 9315 Ubuntu setups (`v4l2-relayd`, PipeWire `pipewiresrc`,
/// `libcamerasrc`, mainline Intel IPU6 MIPI SoftISP, Intel OEM `icamerasrc`) as well as
/// standard built-in and plugged-in USB UVC webcams.
pub(crate) fn discover_host_camera_sources(
    test_pattern: bool,
) -> Result<Vec<HostCameraSource>, String> {
    if test_pattern {
        return Ok(vec![HostCameraSource::TestPattern]);
    }

    let mut ordered: Vec<HostCameraSource> = Vec::new();
    let native_cams: Vec<CameraDevice> = enumerate_cameras()
        .into_iter()
        .filter(|c| !is_vm_device_path(&c.path))
        .collect();

    // 1. Direct non-MIPI, non-virtual V4L2 cameras (standard USB UVC / built-in UVC webcams)
    for cam in &native_cams {
        if matches!(cam.kind, CameraKind::BuiltInUsb | CameraKind::PluggedInUsb) {
            ordered.push(HostCameraSource::Native(cam.clone()));
        }
    }

    // 2. Ubuntu `v4l2-relayd` / `v4l2loopback` virtual camera bridges (Dell XPS 9315 OEM IPU6)
    for cam in &native_cams {
        if cam.driver.to_ascii_lowercase().contains("v4l2loopback") {
            ordered.push(HostCameraSource::Native(cam.clone()));
        }
    }

    // 3. Host PipeWire / libcamera GStreamer sources (Ubuntu 24.04/24.10/25.04 IPU6 stack)
    let has_gst = Command::new("gst-launch-1.0")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let has_gst_core = has_gst
        && gst_element_available("videoconvert")
        && gst_element_available("videoscale")
        && gst_element_available("jpegenc");

    if has_gst_core {
        if gst_element_available("pipewiresrc") {
            if let Some(name) = host_pipewire_has_video_source() {
                ordered.push(HostCameraSource::Gstreamer {
                    element: "pipewiresrc",
                    name,
                });
            }
        }
        if gst_element_available("libcamerasrc") {
            if let Some(name) = host_libcamera_has_camera() {
                ordered.push(HostCameraSource::Gstreamer {
                    element: "libcamerasrc",
                    name,
                });
            }
        }
    }

    // 4. Direct BesOS native MIPI/IPU6 SoftISP pipelines (mainline intel_ipu6 + ov01a10)
    for cam in &native_cams {
        if cam.kind == CameraKind::BuiltInMipi {
            ordered.push(HostCameraSource::Native(cam.clone()));
        }
    }

    // 5. Intel OEM IPU6 GStreamer HAL (`icamerasrc`)
    if has_gst_core && gst_element_available("icamerasrc") {
        ordered.push(HostCameraSource::Gstreamer {
            element: "icamerasrc",
            name: "Host Intel IPU6 Camera (icamerasrc)".to_string(),
        });
    }

    // 6. Any remaining virtual V4L2 cameras (e.g. `vivid`, `vimc`)
    for cam in &native_cams {
        if cam.kind == CameraKind::Virtual
            && !cam.driver.to_ascii_lowercase().contains("v4l2loopback")
        {
            ordered.push(HostCameraSource::Native(cam.clone()));
        }
    }

    if ordered.is_empty() {
        Err(
            "No active webcam found on host (on Ubuntu Dell XPS 9315, verify host camera works in PipeWire/Cheese or attach a USB webcam)"
                .to_string(),
        )
    } else {
        Ok(ordered)
    }
}

pub(crate) fn format_probe_reply(srcs: &Result<Vec<HostCameraSource>, String>) -> String {
    match srcs {
        Ok(list) => match list.first() {
            Some(HostCameraSource::TestPattern) => {
                "BSCM_OK|BesOS VM Test Camera|test-pattern|1280x720,640x480\n".to_string()
            }
            Some(HostCameraSource::Native(cam)) => {
                let safe_name = cam.name.replace(['|', '\n', '\r'], " ");
                let res_list: Vec<String> = cam
                    .resolutions
                    .iter()
                    .take(6)
                    .map(|r| format!("{}x{}", r.width, r.height))
                    .collect();
                let res_csv = if res_list.is_empty() {
                    "1280x720,640x480".to_string()
                } else {
                    res_list.join(",")
                };
                format!("BSCM_OK|{}|{}|{}\n", safe_name, cam.driver, res_csv)
            }
            Some(HostCameraSource::Gstreamer { element, name }) => {
                let safe_name = name.replace(['|', '\n', '\r'], " ");
                format!("BSCM_OK|{}|{}|1280x720,640x480\n", safe_name, element)
            }
            None => "BSCM_NONE|No active webcam found on host\n".to_string(),
        },
        Err(reason) => {
            let safe = reason.replace(['|', '\n', '\r'], " ");
            format!("BSCM_NONE|{}\n", safe)
        }
    }
}
