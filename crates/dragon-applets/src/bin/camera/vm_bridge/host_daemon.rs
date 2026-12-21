//! Host-side VirtIO-Serial webcam bridge daemon (`bes-camera --host-vm-bridge <unix_sock>`).
//!
//! Keeps the physical host camera powered OFF whenever the guest isn't streaming and
//! auto-stops after 4.5s without a `PING` keepalive.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::gui::encode_rgb24_to_jpeg;
use crate::v4l2::{poll, CameraDevice, CameraStream, PollFd, Resolution, POLLIN};

use super::host_discover::{
    discover_host_camera_sources, format_probe_reply, HostCameraSource,
};
use super::protocol::{
    encode_frame_packet, extract_jpeg_frames_from_stream, render_test_pattern_rgb24, STOP_SENTINEL,
};

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn ping_timed_out(last_ping_ms: &AtomicU64) -> bool {
    now_epoch_ms().saturating_sub(last_ping_ms.load(Ordering::Acquire)) > 4500
}

fn send_frame_packet(
    w: u32,
    h: u32,
    jpeg: &[u8],
    stop: &AtomicBool,
    writer: &Mutex<UnixStream>,
) -> bool {
    let pkt = encode_frame_packet(w, h, jpeg);
    if let Ok(mut wr) = writer.lock() {
        if wr.write_all(&pkt).is_err() {
            stop.store(true, Ordering::Release);
            return false;
        }
        return true;
    }
    false
}

/// Streams a GStreamer source until stopped; returns `true` if at least one frame was delivered.
fn stream_gstreamer_source(
    element: &str,
    w: u32,
    h: u32,
    stop: &AtomicBool,
    last_ping_ms: &AtomicU64,
    writer: &Mutex<UnixStream>,
) -> bool {
    let caps = format!("video/x-raw,width={},height={}", w, h);
    let mut child: Child = match Command::new("gst-launch-1.0")
        .args([
            "-q",
            element,
            "!",
            "videoconvert",
            "!",
            "videoscale",
            "!",
            &caps,
            "!",
            "jpegenc",
            "quality=82",
            "!",
            "fdsink",
            "fd=1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return false,
    };

    let mut sent_any = false;
    let started_at = Instant::now();
    if let Some(mut stdout) = child.stdout.take() {
        let raw_fd = stdout.as_raw_fd();
        let mut buf = Vec::with_capacity(256 * 1024);
        let mut chunk = [0u8; 16_384];
        while !stop.load(Ordering::Acquire) && !ping_timed_out(last_ping_ms) {
            if !sent_any && started_at.elapsed() > Duration::from_secs(4) {
                break;
            }
            let mut pfd = PollFd {
                fd: raw_fd,
                events: POLLIN,
                revents: 0,
            };
            let prc = unsafe { poll(&mut pfd, 1, 100) };
            if prc < 0 {
                break;
            }
            if prc == 0 {
                continue;
            }
            if (pfd.revents & POLLIN) == 0 {
                break;
            }
            match stdout.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    for jpeg in extract_jpeg_frames_from_stream(&mut buf) {
                        if !send_frame_packet(w, h, &jpeg, stop, writer) {
                            break;
                        }
                        sent_any = true;
                    }
                }
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    sent_any
}

/// Streams a native `CameraDevice` on the host; returns `true` if at least one frame was delivered.
fn stream_native_host_source(
    cam: &CameraDevice,
    req_w: u32,
    req_h: u32,
    stop: &AtomicBool,
    last_ping_ms: &AtomicU64,
    writer: &Mutex<UnixStream>,
) -> bool {
    let req_res = Resolution {
        width: req_w,
        height: req_h,
    };
    let chosen_res = if cam.resolutions.contains(&req_res) {
        req_res
    } else {
        cam.preferred_resolution()
    };
    let mut cam_stream = CameraStream::start(cam.path.clone(), chosen_res, None, false);
    let mut last_seq = 0u64;
    let mut sent_any = false;
    let started_at = Instant::now();

    while !stop.load(Ordering::Acquire) && !ping_timed_out(last_ping_ms) {
        if !sent_any {
            let has_err = cam_stream
                .error_msg
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .is_some();
            if has_err || started_at.elapsed() > Duration::from_millis(3500) {
                break;
            }
        }
        if let Some(f) = cam_stream.latest_frame.lock().ok().and_then(|g| g.clone()) {
            if f.seq != last_seq {
                last_seq = f.seq;
                if let Some(jpg) = encode_rgb24_to_jpeg(&f.rgb24, f.width, f.height, "82") {
                    if !send_frame_packet(f.width, f.height, &jpg, stop, writer) {
                        break;
                    }
                    sent_any = true;
                }
            }
        }
        thread::sleep(Duration::from_millis(25));
    }
    cam_stream.stop_and_join();
    sent_any
}

fn stream_test_pattern_source(
    req_w: u32,
    req_h: u32,
    stop: &AtomicBool,
    last_ping_ms: &AtomicU64,
    writer: &Mutex<UnixStream>,
) -> bool {
    let mut tick = 0u32;
    while !stop.load(Ordering::Acquire) && !ping_timed_out(last_ping_ms) {
        let rgb = render_test_pattern_rgb24(req_w, req_h, tick);
        tick = tick.wrapping_add(1);
        if let Some(jpg) = encode_rgb24_to_jpeg(&rgb, req_w, req_h, "82") {
            if !send_frame_packet(req_w, req_h, &jpg, stop, writer) {
                break;
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    true
}

struct ActiveCapture {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl ActiveCapture {
    fn stop_and_join(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Runs the host-side VirtIO-Serial webcam daemon for `./iso-builder/run-vm.sh`.
/// Connects to QEMU's Unix domain socket, responds to guest `PROBE`/`START`/`PING`/`STOP`
/// commands, and keeps the physical host camera powered OFF whenever the guest isn't streaming.
pub fn run_host_vm_bridge(sock_path: &str, test_pattern: bool) -> Result<(), String> {
    // Wait up to 35s for QEMU to create and listen on `sock_path`
    let deadline = Instant::now() + Duration::from_secs(35);
    let stream = loop {
        match UnixStream::connect(sock_path) {
            Ok(s) => break s,
            Err(e) => {
                if Instant::now() >= deadline {
                    return Err(format!(
                        "Timed out connecting to QEMU webcam socket {}: {}",
                        sock_path, e
                    ));
                }
                thread::sleep(Duration::from_millis(120));
            }
        }
    };

    let reader_stream = stream
        .try_clone()
        .map_err(|e| format!("Failed to clone UnixStream: {}", e))?;
    let writer = Arc::new(Mutex::new(stream));

    // Pre-warm host discovery while the guest OS is booting so initial PROBE replies in <5ms
    let mut cached_sources: Option<(Instant, Result<Vec<HostCameraSource>, String>)> = Some((
        Instant::now(),
        discover_host_camera_sources(test_pattern),
    ));

    let mut active: Option<ActiveCapture> = None;
    let last_ping_ms = Arc::new(AtomicU64::new(now_epoch_ms()));
    let mut reader = BufReader::new(reader_stream);
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let cmd = line.trim();
                if cmd.is_empty() {
                    continue;
                }
                if cmd == "PING" {
                    last_ping_ms.store(now_epoch_ms(), Ordering::Release);
                    continue;
                }
                if cmd == "STOP" {
                    if let Some(mut cap) = active.take() {
                        cap.stop_and_join();
                    }
                    if let Ok(mut wr) = writer.lock() {
                        let _ = wr.write_all(STOP_SENTINEL);
                        let _ = wr.flush();
                    }
                    continue;
                }
                if cmd == "PROBE" {
                    if let Some(mut cap) = active.take() {
                        cap.stop_and_join();
                    }
                    // Reuse fresh pre-warmed result when valid (< 20s old and non-empty),
                    // otherwise re-scan so hotplugged host USB webcams are picked up live
                    let need_rescan = match &cached_sources {
                        Some((ts, Ok(list))) => {
                            list.is_empty() || ts.elapsed() > Duration::from_secs(20)
                        }
                        _ => true,
                    };
                    if need_rescan {
                        cached_sources = Some((
                            Instant::now(),
                            discover_host_camera_sources(test_pattern),
                        ));
                    }
                    let reply = match &cached_sources {
                        Some((_, res)) => format_probe_reply(res),
                        None => "BSCM_NONE|No active webcam found on host\n".to_string(),
                    };
                    if let Ok(mut wr) = writer.lock() {
                        let _ = wr.write_all(reply.as_bytes());
                        let _ = wr.flush();
                    }
                    continue;
                }
                if let Some(rest) = cmd.strip_prefix("START") {
                    if let Some(mut cap) = active.take() {
                        cap.stop_and_join();
                    }
                    let mut parts = rest.split_whitespace();
                    let req_w: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(640).clamp(160, 1920);
                    let req_h: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(480).clamp(120, 1080);

                    let sources = match &cached_sources {
                        Some((_, Ok(list))) if !list.is_empty() => list.clone(),
                        _ => match discover_host_camera_sources(test_pattern) {
                            Ok(list) => list,
                            Err(_) => continue,
                        },
                    };

                    let stop_flag = Arc::new(AtomicBool::new(false));
                    let stop_t = Arc::clone(&stop_flag);
                    let ping_t = Arc::clone(&last_ping_ms);
                    ping_t.store(now_epoch_ms(), Ordering::Release);
                    let writer_t = Arc::clone(&writer);

                    let handle = thread::spawn(move || {
                        for src in sources {
                            if stop_t.load(Ordering::Acquire) {
                                break;
                            }
                            let delivered = match src {
                                HostCameraSource::TestPattern => stream_test_pattern_source(
                                    req_w, req_h, &stop_t, &ping_t, &writer_t,
                                ),
                                HostCameraSource::Native(cam) => stream_native_host_source(
                                    &cam, req_w, req_h, &stop_t, &ping_t, &writer_t,
                                ),
                                HostCameraSource::Gstreamer { element, .. } => {
                                    stream_gstreamer_source(
                                        element, req_w, req_h, &stop_t, &ping_t, &writer_t,
                                    )
                                }
                            };
                            if delivered {
                                break;
                            }
                        }
                    });

                    active = Some(ActiveCapture {
                        stop: stop_flag,
                        handle: Some(handle),
                    });
                }
            }
        }
    }

    if let Some(mut cap) = active.take() {
        cap.stop_and_join();
    }
    Ok(())
}
