//! Optional on-demand virtual V4L2 loopback bridge (`--bridge-v4l2`).
//! Feeds debayered YUYV frames from our MIPI SoftISP driver into `v4l2loopback`
//! so web browsers (Firefox/Chrome) and video-call apps can use built-in MIPI cameras.

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::v4l2::{
    c_bytes_to_string, ioctl, write, RawFdGuard, Resolution, V4l2Capability, V4l2Format,
    V4L2_PIX_FMT_YUYV, VIDIOC_QUERYCAP, VIDIOC_S_FMT,
};

use super::abi::V4L2_BUF_TYPE_VIDEO_OUTPUT;
use super::capture::run_mipi_capture_session;

/// Converts tightly-packed RGB24 into packed BT.601 YUYV (4:2:2) for `v4l2loopback` output.
pub fn rgb24_to_yuyv(rgb: &[u8], width: usize, height: usize, out: &mut Vec<u8>) {
    let pairs = width / 2;
    let row_out = pairs * 4;
    out.clear();
    out.resize(row_out * height, 0);
    if rgb.len() < width * height * 3 {
        return;
    }
    for y in 0..height {
        let srow = &rgb[y * width * 3..(y + 1) * width * 3];
        let drow = &mut out[y * row_out..(y + 1) * row_out];
        for p in 0..pairs {
            let s0 = p * 6;
            let (r0, g0, b0) = (srow[s0] as i32, srow[s0 + 1] as i32, srow[s0 + 2] as i32);
            let (r1, g1, b1) = (srow[s0 + 3] as i32, srow[s0 + 4] as i32, srow[s0 + 5] as i32);
            let y0 = (((66 * r0 + 129 * g0 + 25 * b0 + 128) >> 8) + 16).clamp(16, 235) as u8;
            let y1 = (((66 * r1 + 129 * g1 + 25 * b1 + 128) >> 8) + 16).clamp(16, 235) as u8;
            let (rm, gm, bm) = ((r0 + r1) >> 1, (g0 + g1) >> 1, (b0 + b1) >> 1);
            let u = (((-38 * rm - 74 * gm + 112 * bm + 128) >> 8) + 128).clamp(16, 240) as u8;
            let v = (((112 * rm - 94 * gm - 18 * bm + 128) >> 8) + 128).clamp(16, 240) as u8;
            let d = p * 4;
            drow[d..d + 4].copy_from_slice(&[y0, u, y1, v]);
        }
    }
}

/// Finds an existing `v4l2loopback` `/dev/video*` node, returning its path.
pub fn find_v4l2loopback_device() -> Option<String> {
    for idx in 0..64 {
        let path = format!("/dev/video{}", idx);
        if !Path::new(&path).exists() {
            continue;
        }
        unsafe {
            let Some(guard) = RawFdGuard::open_rw(&path, true) else {
                continue;
            };
            let mut cap = V4l2Capability::default();
            if ioctl(guard.0, VIDIOC_QUERYCAP, &mut cap) == 0 {
                let drv = c_bytes_to_string(&cap.driver).to_ascii_lowercase();
                if drv.contains("loopback") {
                    return Some(path);
                }
            }
        }
    }
    None
}

/// Streams a discovered MIPI camera into a `v4l2loopback` device (`YUYV`) for `max_seconds`
/// (or continuously when `max_seconds == 0`), allowing browsers & third-party apps
/// to open the built-in MIPI camera as a standard V4L2 webcam.
pub fn run_v4l2_loopback_bridge(
    mipi_device_id: &str,
    loopback_video: &str,
    res: Resolution,
    max_seconds: u64,
) -> Result<u64, String> {
    let out_fd = unsafe {
        RawFdGuard::open_rw(loopback_video, false)
            .ok_or_else(|| format!("Could not open v4l2loopback output device {}", loopback_video))?
    };

    let stop = Arc::new(AtomicBool::new(false));
    let mirror = Arc::new(AtomicBool::new(false));
    let latest_frame = Arc::new(Mutex::new(None));
    let active_format = Arc::new(Mutex::new(None));
    let err_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    let dev_owned = mipi_device_id.to_string();
    let stop_t = Arc::clone(&stop);
    let mirror_t = Arc::clone(&mirror);
    let frame_t = Arc::clone(&latest_frame);
    let fmt_t = Arc::clone(&active_format);
    let err_t = Arc::clone(&err_slot);

    let th = thread::spawn(move || {
        if let Err(e) = run_mipi_capture_session(
            &dev_owned,
            res,
            None,
            &stop_t,
            &mirror_t,
            &frame_t,
            &fmt_t,
        ) {
            if let Ok(mut g) = err_t.lock() {
                *g = Some(e);
            }
        }
    });

    let mut configured = false;
    let mut last_seq = 0u64;
    let mut frames_written = 0u64;
    let mut yuyv = Vec::new();
    let start = Instant::now();

    while max_seconds == 0 || start.elapsed() < Duration::from_secs(max_seconds) {
        if let Some(e) = err_slot.lock().ok().and_then(|g| g.clone()) {
            stop.store(true, Ordering::Release);
            let _ = th.join();
            return Err(e);
        }
        if let Some(frame) = latest_frame.lock().ok().and_then(|g| g.clone()) {
            if frame.seq != last_seq {
                last_seq = frame.seq;
                if !configured {
                    unsafe {
                        let mut fmt = V4l2Format {
                            buf_type: V4L2_BUF_TYPE_VIDEO_OUTPUT,
                            ..Default::default()
                        };
                        fmt.pix.width = frame.width;
                        fmt.pix.height = frame.height;
                        fmt.pix.pixelformat = V4L2_PIX_FMT_YUYV;
                        fmt.pix.field = 1;
                        fmt.pix.bytesperline = frame.width * 2;
                        fmt.pix.sizeimage = frame.width * frame.height * 2;
                        if ioctl(out_fd.0, VIDIOC_S_FMT, &mut fmt) != 0 {
                            stop.store(true, Ordering::Release);
                            let _ = th.join();
                            return Err(format!(
                                "VIDIOC_S_FMT(OUTPUT, YUYV) failed on {}",
                                loopback_video
                            ));
                        }
                    }
                    configured = true;
                }
                rgb24_to_yuyv(&frame.rgb24, frame.width as usize, frame.height as usize, &mut yuyv);
                if unsafe { write(out_fd.0, yuyv.as_ptr() as *const c_void, yuyv.len()) } > 0 {
                    frames_written += 1;
                }
            }
        }
        thread::sleep(Duration::from_millis(12));
    }

    stop.store(true, Ordering::Release);
    let _ = th.join();
    Ok(frames_written)
}
