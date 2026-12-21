//! Guest-side VirtIO-Serial webcam discovery and live frame receiver
//! (`/dev/virtio-ports/org.besos.webcam.0`).

use std::ffi::{c_int, c_void};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use dragon_common::sys::{__errno_location, EINTR};

use crate::v4l2::{
    decode_mjpeg_to_rgb24, mirror_rgb24_horizontal, poll_readable, read, write, CameraDevice,
    CameraKind, LiveFrame, RawFdGuard, Resolution, V4L2_PIX_FMT_MJPEG,
};

use super::protocol::{
    parse_probe_response, try_extract_frame_packet, MAX_FRAME_PAYLOAD, VIRTIO_PORT_NAME,
    VM_CAM_PATH_PREFIX,
};

const EAGAIN: c_int = 11;

static LAST_BRIDGE_DIAG: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn set_last_bridge_diag(msg: Option<String>) {
    let lock = LAST_BRIDGE_DIAG.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = lock.lock() {
        *g = msg;
    }
}

pub fn last_bridge_diagnostic() -> Option<String> {
    let lock = LAST_BRIDGE_DIAG.get_or_init(|| Mutex::new(None));
    lock.lock().ok().and_then(|g| g.clone())
}

unsafe fn drain_port_stale(fd: c_int) {
    let mut junk = [0u8; 4096];
    for _ in 0..64 {
        if read(fd, junk.as_mut_ptr() as *mut c_void, junk.len()) <= 0 {
            break;
        }
    }
}

unsafe fn write_port_timeout(fd: c_int, data: &[u8], timeout_ms: u64) -> bool {
    let start = Instant::now();
    let mut off = 0usize;
    while off < data.len() {
        let n = write(fd, data[off..].as_ptr() as *const c_void, data.len() - off);
        if n > 0 {
            off += n as usize;
            continue;
        }
        let err = *__errno_location();
        if err == EINTR {
            continue;
        }
        if err == EAGAIN && start.elapsed() < Duration::from_millis(timeout_ms) {
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        return false;
    }
    true
}

/// Locates the BesOS VirtIO-Serial webcam character device inside the guest VM.
pub fn find_guest_virtio_webcam_port() -> Option<String> {
    let symlink_path = format!("/dev/virtio-ports/{}", VIRTIO_PORT_NAME);
    if Path::new(&symlink_path).exists() {
        return Some(symlink_path);
    }
    if let Ok(entries) = fs::read_dir("/sys/class/virtio-ports") {
        let mut names: Vec<String> = entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for vport in names {
            let name_file = format!("/sys/class/virtio-ports/{}/name", vport);
            if let Ok(port_name) = fs::read_to_string(&name_file) {
                if port_name.trim() == VIRTIO_PORT_NAME {
                    let dev = format!("/dev/{}", vport);
                    if Path::new(&dev).exists() {
                        return Some(dev);
                    }
                }
            }
        }
    }
    None
}

/// Discovers a host-bridged VirtIO-Serial webcam if running inside `./iso-builder/run-vm.sh`.
pub fn enumerate_vm_cameras() -> Vec<CameraDevice> {
    let Some(port_path) = find_guest_virtio_webcam_port() else {
        set_last_bridge_diag(None);
        return Vec::new();
    };

    unsafe {
        let Some(guard) = RawFdGuard::open_rw(&port_path, true) else {
            set_last_bridge_diag(Some(format!(
                "VirtIO webcam port {} present but could not be opened (check permissions)",
                port_path
            )));
            return Vec::new();
        };

        drain_port_stale(guard.0);
        if !write_port_timeout(guard.0, b"PROBE\n", 250) {
            set_last_bridge_diag(Some(
                "VirtIO webcam port detected, but host camera bridge is not connected".to_string(),
            ));
            return Vec::new();
        }

        let start = Instant::now();
        let mut acc = Vec::with_capacity(512);
        let mut tmp = [0u8; 512];
        while start.elapsed() < Duration::from_millis(2500) {
            if poll_readable(guard.0, 80) {
                let n = read(guard.0, tmp.as_mut_ptr() as *mut c_void, tmp.len());
                if n > 0 {
                    acc.extend_from_slice(&tmp[..n as usize]);
                    let txt = String::from_utf8_lossy(&acc);
                    if let Some(parsed) = parse_probe_response(&txt) {
                        match parsed {
                            Ok((name, kind_tag, resolutions)) => {
                                set_last_bridge_diag(None);
                                return vec![CameraDevice {
                                    path: format!("{}{}", VM_CAM_PATH_PREFIX, port_path),
                                    name,
                                    driver: format!("virtio-webcam ({})", kind_tag),
                                    bus_info: format!("virtio-serial:{}", VIRTIO_PORT_NAME),
                                    kind: CameraKind::VmPassthrough,
                                    native_formats: vec![V4L2_PIX_FMT_MJPEG],
                                    resolutions,
                                    controls: Vec::new(),
                                }];
                            }
                            Err(reason) => {
                                set_last_bridge_diag(Some(reason));
                                return Vec::new();
                            }
                        }
                    }
                    if acc.len() > 16_384 {
                        let keep = acc.len() - 4096;
                        acc.drain(..keep);
                    }
                }
            }
        }
    }

    set_last_bridge_diag(Some(
        "VirtIO webcam port found, waiting for host bridge (ensure host camera is not blocked)"
            .to_string(),
    ));
    Vec::new()
}

/// Streams live frames from the host VirtIO-Serial webcam bridge inside the guest VM.
pub fn run_vm_capture_session(
    device_path: &str,
    res: Resolution,
    stop: &AtomicBool,
    mirror: &AtomicBool,
    latest_frame: &Mutex<Option<LiveFrame>>,
    active_format: &Mutex<Option<String>>,
) -> Result<(), String> {
    let port_path = device_path
        .strip_prefix(VM_CAM_PATH_PREFIX)
        .unwrap_or(device_path);

    unsafe {
        let guard = RawFdGuard::open_rw(port_path, true)
            .ok_or_else(|| format!("Could not open VM webcam bridge {}", port_path))?;

        drain_port_stale(guard.0);
        let start_cmd = format!("START {} {}\n", res.width, res.height);
        if !write_port_timeout(guard.0, start_cmd.as_bytes(), 400) {
            return Err("Failed to send START command to host webcam bridge".to_string());
        }

        if let Ok(mut g) = active_format.lock() {
            *g = Some("MJPG (VM Bridge)".to_string());
        }

        let mut rx_buf: Vec<u8> = Vec::with_capacity(256 * 1024);
        let mut read_chunk = vec![0u8; 32_768];
        let mut rgb_scratch: Vec<u8> = Vec::new();
        let mut seq: u64 = 0;
        let mut last_ping = Instant::now();
        let started_at = Instant::now();

        while !stop.load(Ordering::Acquire) {
            if last_ping.elapsed() >= Duration::from_millis(1000) {
                let _ = write_port_timeout(guard.0, b"PING\n", 100);
                last_ping = Instant::now();
            }

            if poll_readable(guard.0, 80) {
                let n = read(guard.0, read_chunk.as_mut_ptr() as *mut c_void, read_chunk.len());
                if n > 0 {
                    rx_buf.extend_from_slice(&read_chunk[..n as usize]);
                    if rx_buf.len() > MAX_FRAME_PAYLOAD * 2 {
                        let drop_n = rx_buf.len() - MAX_FRAME_PAYLOAD;
                        rx_buf.drain(..drop_n);
                    }
                    // Decode only the newest complete frame if multiple queued up (zero latency)
                    let mut newest: Option<(u32, u32, Vec<u8>)> = None;
                    while let Some(pkt) = try_extract_frame_packet(&mut rx_buf) {
                        newest = Some(pkt);
                    }
                    if let Some((_w, _h, jpeg)) = newest {
                        if let Some((fw, fh)) = decode_mjpeg_to_rgb24(&jpeg, &mut rgb_scratch) {
                            if mirror.load(Ordering::Relaxed) {
                                mirror_rgb24_horizontal(&mut rgb_scratch, fw, fh);
                            }
                            seq += 1;
                            if let Ok(mut g) = latest_frame.lock() {
                                *g = Some(LiveFrame {
                                    width: fw as u32,
                                    height: fh as u32,
                                    rgb24: rgb_scratch.clone(),
                                    seq,
                                });
                            }
                        }
                    }
                }
            } else if seq == 0 && started_at.elapsed() > Duration::from_secs(7) {
                let _ = write_port_timeout(guard.0, b"STOP\n", 150);
                return Err(
                    "Host webcam bridge timed out waiting for first frame (check host camera permissions)"
                        .to_string(),
                );
            }
        }

        let _ = write_port_timeout(guard.0, b"STOP\n", 200);
        Ok(())
    }
}
