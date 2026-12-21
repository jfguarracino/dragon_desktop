//! Native V4L2 capture loop: format preference ordering, single/multi-plane negotiation,
//! `libv4l2` exotic-sensor fallback, MMAP streaming, and `read()` fallback I/O.

use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use super::abi::*;
use super::discovery::query_device_formats_and_resolutions;
use super::pixel::{decode_v4l2_frame_to_rgb24, mirror_rgb24_horizontal, YuvColorSpec};
use super::types::*;

const UNCOMPRESSED_PREF: &[u32] = &[
    V4L2_PIX_FMT_YUYV,
    V4L2_PIX_FMT_NV12,
    V4L2_PIX_FMT_UYVY,
    V4L2_PIX_FMT_YVYU,
    V4L2_PIX_FMT_VYUY,
    V4L2_PIX_FMT_YUV420,
    V4L2_PIX_FMT_YVU420,
    V4L2_PIX_FMT_NV21,
    V4L2_PIX_FMT_RGB24,
    V4L2_PIX_FMT_BGR24,
    V4L2_PIX_FMT_XRGB32,
    V4L2_PIX_FMT_BGR32,
    V4L2_PIX_FMT_XBGR32,
    V4L2_PIX_FMT_RGB32,
    V4L2_PIX_FMT_RGB565,
];

enum CaptureOutcome {
    Stopped,
    FallbackFromMjpeg,
}

struct NegotiatedCapture {
    handle: V4l2Handle,
    width: usize,
    height: usize,
    pixfmt: u32,
    bpl: usize,
    sizeimage: usize,
    color_spec: YuvColorSpec,
    use_mplane: bool,
    can_readwrite: bool,
}

/// Computes the ordered list of native V4L2 formats to try for `res`.
pub fn build_format_preference(
    res: Resolution,
    native_formats: &[u32],
    preferred_pixfmt: Option<u32>,
    avoid_mjpeg: bool,
) -> Vec<u32> {
    let is_mjpeg_pf = |pf: u32| matches!(pf, V4L2_PIX_FMT_MJPEG | V4L2_PIX_FMT_JPEG);
    let mjpeg_first = res.width * res.height > 640 * 480 && !avoid_mjpeg;

    let mut base = Vec::with_capacity(UNCOMPRESSED_PREF.len() + 2);
    if mjpeg_first {
        // Above VGA, prefer MJPG on USB 2.0 webcams to avoid bandwidth drops, then uncompressed
        base.extend_from_slice(&[V4L2_PIX_FMT_MJPEG, V4L2_PIX_FMT_JPEG]);
        base.extend_from_slice(UNCOMPRESSED_PREF);
    } else {
        // At VGA and below (or when avoiding MJPG), prefer clean uncompressed native formats
        base.extend_from_slice(UNCOMPRESSED_PREF);
        base.extend_from_slice(&[V4L2_PIX_FMT_MJPEG, V4L2_PIX_FMT_JPEG]);
    }

    let mut out = Vec::new();
    if let Some(pf) = preferred_pixfmt {
        if !(avoid_mjpeg && is_mjpeg_pf(pf)) {
            out.push(pf);
        }
    }
    for pf in base {
        if avoid_mjpeg && is_mjpeg_pf(pf) {
            continue;
        }
        if (native_formats.is_empty() || native_formats.contains(&pf)) && !out.contains(&pf) {
            out.push(pf);
        }
    }
    for &pf in native_formats {
        if avoid_mjpeg && is_mjpeg_pf(pf) {
            continue;
        }
        if is_directly_supported_pixfmt(pf) && !out.contains(&pf) {
            out.push(pf);
        }
    }
    out
}

/// Opens `device_path` (raw kernel V4L2 first, `libv4l2` fallback for proprietary/Bayer sensors)
/// and negotiates pixel format, resolution, row stride, and colorspace.
unsafe fn open_and_negotiate_capture(
    device_path: &str,
    res: Resolution,
    preferred_pixfmt: Option<u32>,
    avoid_mjpeg: bool,
) -> Result<NegotiatedCapture, String> {
    let c_path = CString::new(device_path).map_err(|_| "Invalid camera path".to_string())?;
    let is_mjpeg_pf = |pf: u32| matches!(pf, V4L2_PIX_FMT_MJPEG | V4L2_PIX_FMT_JPEG);

    // 1. Direct raw kernel V4L2 bypasses libv4lconvert software color-processing & padded-stride bugs.
    if let Some(raw_handle) = V4l2Handle::open_raw(&c_path) {
        let mut cap = V4l2Capability::default();
        let eff_caps = if raw_handle.ioctl_ptr(VIDIOC_QUERYCAP, &mut cap) == 0 {
            if (cap.capabilities & V4L2_CAP_DEVICE_CAPS) != 0 {
                cap.device_caps
            } else {
                cap.capabilities
            }
        } else {
            V4L2_CAP_VIDEO_CAPTURE | V4L2_CAP_STREAMING
        };
        let use_mplane = (eff_caps & V4L2_CAP_VIDEO_CAPTURE) == 0
            && (eff_caps & V4L2_CAP_VIDEO_CAPTURE_MPLANE) != 0;
        let can_readwrite = (eff_caps & V4L2_CAP_READWRITE) != 0;
        let buf_type = if use_mplane {
            V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE
        } else {
            V4L2_BUF_TYPE_VIDEO_CAPTURE
        };

        let (native_fmts, _) = query_device_formats_and_resolutions(&raw_handle, buf_type);
        let candidates = build_format_preference(res, &native_fmts, preferred_pixfmt, avoid_mjpeg);

        for cand_pf in candidates {
            if use_mplane {
                let mut fmt_mp = crate::mipi::V4l2FormatMplane {
                    buf_type: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                    ..Default::default()
                };
                fmt_mp.pix_mp.width = res.width;
                fmt_mp.pix_mp.height = res.height;
                fmt_mp.pix_mp.pixelformat = cand_pf;
                fmt_mp.pix_mp.num_planes = 1;
                if raw_handle.ioctl_ptr(VIDIOC_S_FMT, &mut fmt_mp) == 0
                    && is_directly_supported_pixfmt(fmt_mp.pix_mp.pixelformat)
                    && !(avoid_mjpeg && is_mjpeg_pf(fmt_mp.pix_mp.pixelformat))
                {
                    return Ok(NegotiatedCapture {
                        handle: raw_handle,
                        width: fmt_mp.pix_mp.width.max(1) as usize,
                        height: fmt_mp.pix_mp.height.max(1) as usize,
                        pixfmt: fmt_mp.pix_mp.pixelformat,
                        bpl: fmt_mp.pix_mp.plane_fmt[0].bytesperline as usize,
                        sizeimage: fmt_mp.pix_mp.plane_fmt[0].sizeimage as usize,
                        color_spec: YuvColorSpec::from_v4l2(
                            fmt_mp.pix_mp.colorspace,
                            fmt_mp.pix_mp.quantization as u32,
                            fmt_mp.pix_mp.ycbcr_enc as u32,
                        ),
                        use_mplane: true,
                        can_readwrite,
                    });
                }
            } else {
                let mut fmt = V4l2Format::default();
                fmt.pix.width = res.width;
                fmt.pix.height = res.height;
                fmt.pix.pixelformat = cand_pf;
                if raw_handle.ioctl_ptr(VIDIOC_S_FMT, &mut fmt) == 0
                    && is_directly_supported_pixfmt(fmt.pix.pixelformat)
                    && !(avoid_mjpeg && is_mjpeg_pf(fmt.pix.pixelformat))
                {
                    return Ok(NegotiatedCapture {
                        handle: raw_handle,
                        width: fmt.pix.width.max(1) as usize,
                        height: fmt.pix.height.max(1) as usize,
                        pixfmt: fmt.pix.pixelformat,
                        bpl: fmt.pix.bytesperline as usize,
                        sizeimage: fmt.pix.sizeimage as usize,
                        color_spec: YuvColorSpec::from_v4l2(
                            fmt.pix.colorspace,
                            fmt.pix.quantization,
                            fmt.pix.encoding,
                        ),
                        use_mplane: false,
                        can_readwrite,
                    });
                }
            }
        }
    }

    // 2. Exotic/Bayer/proprietary sensor fallback via libv4l2 -> RGB24/YUYV
    let lhandle = V4l2Handle::open_libv4l2(&c_path)
        .ok_or_else(|| format!("Could not open {} (busy or permission denied)", device_path))?;
    let mut fmt = V4l2Format::default();
    fmt.pix.width = res.width;
    fmt.pix.height = res.height;
    fmt.pix.pixelformat = V4L2_PIX_FMT_RGB24;
    if lhandle.ioctl_ptr(VIDIOC_S_FMT, &mut fmt) != 0
        || !is_directly_supported_pixfmt(fmt.pix.pixelformat)
    {
        fmt.pix.pixelformat = V4L2_PIX_FMT_YUYV;
        if lhandle.ioctl_ptr(VIDIOC_S_FMT, &mut fmt) != 0
            || !is_directly_supported_pixfmt(fmt.pix.pixelformat)
        {
            return Err(format!("Could not negotiate pixel format on {}", device_path));
        }
    }
    Ok(NegotiatedCapture {
        handle: lhandle,
        width: fmt.pix.width.max(1) as usize,
        height: fmt.pix.height.max(1) as usize,
        pixfmt: fmt.pix.pixelformat,
        bpl: fmt.pix.bytesperline as usize,
        sizeimage: fmt.pix.sizeimage as usize,
        color_spec: YuvColorSpec::from_v4l2(fmt.pix.colorspace, fmt.pix.quantization, fmt.pix.encoding),
        use_mplane: false,
        can_readwrite: false,
    })
}

fn publish_frame(
    scratch: &mut [u8],
    fw: usize,
    fh: usize,
    seq: &mut u64,
    mirror: &AtomicBool,
    latest_frame: &Mutex<Option<LiveFrame>>,
) {
    if mirror.load(Ordering::Relaxed) {
        mirror_rgb24_horizontal(scratch, fw, fh);
    }
    *seq += 1;
    if let Ok(mut guard) = latest_frame.lock() {
        *guard = Some(LiveFrame {
            width: fw as u32,
            height: fh as u32,
            rgb24: scratch.to_vec(),
            seq: *seq,
        });
    }
}

/// Fallback V4L2 `read()` I/O loop for simple/virtual capture devices without MMAP streaming.
unsafe fn run_readwrite_loop(
    cap: &NegotiatedCapture,
    stop: &AtomicBool,
    mirror: &AtomicBool,
    latest_frame: &Mutex<Option<LiveFrame>>,
) {
    let frame_cap = cap.sizeimage.max(cap.width * cap.height * 4).max(65_536);
    let mut raw_buf = vec![0u8; frame_cap];
    let mut scratch = Vec::with_capacity(cap.width * cap.height * 3);
    let mut seq: u64 = 0;

    while !stop.load(Ordering::Acquire) {
        if !poll_readable(cap.handle.fd, 100) {
            continue;
        }
        let n = read(cap.handle.fd, raw_buf.as_mut_ptr() as *mut c_void, raw_buf.len());
        if n <= 0 {
            thread::sleep(Duration::from_millis(10));
            continue;
        }
        if let Some((fw, fh)) = decode_v4l2_frame_to_rgb24(
            &raw_buf[..n as usize],
            cap.width,
            cap.height,
            cap.bpl,
            cap.pixfmt,
            cap.color_spec,
            &mut scratch,
        ) {
            publish_frame(&mut scratch, fw, fh, &mut seq, mirror, latest_frame);
        }
    }
}

unsafe fn setup_mmap_slots(
    handle: &V4l2Handle,
    buf_type: u32,
    use_mplane: bool,
    count: u32,
) -> Vec<MmapSlot> {
    let mut slots = Vec::with_capacity(count as usize);
    for i in 0..count {
        let mut planes = [crate::mipi::V4l2Plane::default(); 1];
        let mut buf = V4l2Buffer {
            index: i,
            buf_type,
            memory: V4L2_MEMORY_MMAP,
            m_offset: if use_mplane {
                planes.as_mut_ptr() as u64
            } else {
                0
            },
            length: u32::from(use_mplane),
            ..Default::default()
        };
        if handle.ioctl_ptr(VIDIOC_QUERYBUF, &mut buf) != 0 {
            continue;
        }
        let (len, off) = if use_mplane {
            (planes[0].length as usize, planes[0].m_offset as i64)
        } else {
            (buf.length as usize, buf.m_offset as i64)
        };
        let ptr = handle.mmap_buf(len, off);
        if ptr.is_null() || ptr == MAP_FAILED {
            continue;
        }
        slots.push(MmapSlot { ptr, len });
        let _ = handle.ioctl_ptr(VIDIOC_QBUF, &mut buf);
    }
    slots
}

pub(crate) fn run_capture_session(
    device_path: &str,
    res: Resolution,
    preferred_pixfmt: Option<u32>,
    stop: &AtomicBool,
    mirror: &AtomicBool,
    latest_frame: &Mutex<Option<LiveFrame>>,
    active_format: &Mutex<Option<String>>,
) -> Result<(), String> {
    match run_capture_loop(
        device_path,
        res,
        preferred_pixfmt,
        false,
        stop,
        mirror,
        latest_frame,
        active_format,
    )? {
        CaptureOutcome::Stopped => Ok(()),
        CaptureOutcome::FallbackFromMjpeg => {
            // Broken MJPEG firmware on camera: seamlessly retry with uncompressed YUYV / libv4l2
            let _ = run_capture_loop(
                device_path,
                res,
                None,
                true,
                stop,
                mirror,
                latest_frame,
                active_format,
            )?;
            Ok(())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_capture_loop(
    device_path: &str,
    res: Resolution,
    preferred_pixfmt: Option<u32>,
    avoid_mjpeg: bool,
    stop: &AtomicBool,
    mirror: &AtomicBool,
    latest_frame: &Mutex<Option<LiveFrame>>,
    active_format: &Mutex<Option<String>>,
) -> Result<CaptureOutcome, String> {
    unsafe {
        let cap = open_and_negotiate_capture(device_path, res, preferred_pixfmt, avoid_mjpeg)?;
        let is_mjpeg = matches!(cap.pixfmt, V4L2_PIX_FMT_MJPEG | V4L2_PIX_FMT_JPEG);
        let active_buf_type = if cap.use_mplane {
            V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE
        } else {
            V4L2_BUF_TYPE_VIDEO_CAPTURE
        };

        if let Ok(mut guard) = active_format.lock() {
            let fcc = fourcc_to_string(cap.pixfmt);
            *guard = Some(if cap.handle.via_libv4l2 {
                format!("{} via libv4l2", fcc)
            } else if cap.use_mplane {
                format!("{} (MPLANE)", fcc)
            } else {
                fcc
            });
        }

        let mut req = V4l2RequestBuffers {
            count: 4,
            buf_type: active_buf_type,
            memory: V4L2_MEMORY_MMAP,
            ..Default::default()
        };
        if cap.handle.ioctl_ptr(VIDIOC_REQBUFS, &mut req) != 0 || req.count == 0 {
            if cap.can_readwrite && !cap.use_mplane && !cap.handle.via_libv4l2 {
                run_readwrite_loop(&cap, stop, mirror, latest_frame);
                return Ok(CaptureOutcome::Stopped);
            }
            return Err("Could not allocate V4L2 streaming buffers".to_string());
        }

        let slots = setup_mmap_slots(&cap.handle, active_buf_type, cap.use_mplane, req.count);
        if slots.is_empty() {
            return Err("Failed to map V4L2 capture buffers".to_string());
        }

        let mut btype = active_buf_type;
        if cap.handle.ioctl_ptr(VIDIOC_STREAMON, &mut btype) != 0 {
            for s in &slots {
                cap.handle.munmap_buf(s.ptr, s.len);
            }
            return Err("VIDIOC_STREAMON failed on camera".to_string());
        }

        let mut seq: u64 = 0;
        let mut warmup_seen: u32 = 0;
        let mut consecutive_decode_fails: u32 = 0;
        let mut scratch = Vec::with_capacity(cap.width * cap.height * 3);
        let mut outcome = CaptureOutcome::Stopped;

        while !stop.load(Ordering::Acquire) {
            if !poll_readable(cap.handle.fd, 100) {
                continue;
            }
            let mut planes = [crate::mipi::V4l2Plane::default(); 1];
            let mut buf = V4l2Buffer {
                buf_type: active_buf_type,
                memory: V4L2_MEMORY_MMAP,
                m_offset: if cap.use_mplane {
                    planes.as_mut_ptr() as u64
                } else {
                    0
                },
                length: u32::from(cap.use_mplane),
                ..Default::default()
            };
            if cap.handle.ioctl_ptr(VIDIOC_DQBUF, &mut buf) != 0 {
                thread::sleep(Duration::from_millis(5));
                continue;
            }

            let (bytes_used, data_off) = if cap.use_mplane {
                (planes[0].bytesused as usize, planes[0].data_offset as usize)
            } else {
                (buf.bytesused as usize, 0usize)
            };

            // Discard corrupted/dropped-packet USB frames immediately so they never smear colors
            let frame_corrupt = (buf.flags & V4L2_BUF_FLAG_ERROR) != 0 || bytes_used == 0;
            if !frame_corrupt {
                if let Some(slot) = slots.get(buf.index as usize) {
                    let start_o = data_off.min(slot.len);
                    let end_o = bytes_used.min(slot.len).max(start_o);
                    let raw = std::slice::from_raw_parts(
                        (slot.ptr as *const u8).add(start_o),
                        end_o - start_o,
                    );
                    if let Some((fw, fh)) = decode_v4l2_frame_to_rgb24(
                        raw,
                        cap.width,
                        cap.height,
                        cap.bpl,
                        cap.pixfmt,
                        cap.color_spec,
                        &mut scratch,
                    ) {
                        consecutive_decode_fails = 0;
                        warmup_seen += 1;
                        // Skip first 2 cold-start frames while sensor AE/AWB wakes up
                        if warmup_seen >= 3 {
                            publish_frame(&mut scratch, fw, fh, &mut seq, mirror, latest_frame);
                        }
                    } else {
                        consecutive_decode_fails += 1;
                        if is_mjpeg && !avoid_mjpeg && consecutive_decode_fails >= 10 {
                            let _ = cap.handle.ioctl_ptr(VIDIOC_QBUF, &mut buf);
                            outcome = CaptureOutcome::FallbackFromMjpeg;
                            break;
                        }
                    }
                }
            }

            let _ = cap.handle.ioctl_ptr(VIDIOC_QBUF, &mut buf);
        }

        let _ = cap.handle.ioctl_ptr(VIDIOC_STREAMOFF, &mut btype);
        for s in &slots {
            cap.handle.munmap_buf(s.ptr, s.len);
        }
        Ok(outcome)
    }
}
