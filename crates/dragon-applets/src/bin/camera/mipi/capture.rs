//! Live MIPI CSI-2 / Media Controller + Software ISP capture session
//! (single-planar & multi-planar DMA buffers, SoftISP debayering, and AE/AGC feedback).

use std::ffi::c_int;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use crate::v4l2::{
    decode_v4l2_frame_to_rgb24, fourcc_to_string, ioctl, is_directly_supported_pixfmt,
    mirror_rgb24_horizontal, mmap, munmap, poll_readable, LiveFrame, MmapSlot, RawFdGuard,
    Resolution, V4l2Buffer, V4l2Capability, V4l2Format, V4l2RequestBuffers, YuvColorSpec,
    MAP_FAILED, MAP_SHARED, PROT_READ, PROT_WRITE, V4L2_BUF_FLAG_ERROR,
    V4L2_BUF_TYPE_VIDEO_CAPTURE, V4L2_CAP_DEVICE_CAPS, V4L2_CAP_STREAMING, V4L2_CAP_VIDEO_CAPTURE,
    V4L2_MEMORY_MMAP, V4L2_PIX_FMT_BGR24, V4L2_PIX_FMT_NV12, V4L2_PIX_FMT_RGB24, V4L2_PIX_FMT_YUYV,
    VIDIOC_DQBUF, VIDIOC_QBUF, VIDIOC_QUERYBUF, VIDIOC_QUERYCAP, VIDIOC_REQBUFS, VIDIOC_STREAMOFF,
    VIDIOC_STREAMON, VIDIOC_S_FMT,
};

use super::abi::*;
use super::ae::{clear_manual_overrides, SensorAeState};
use super::discover::resolve_mipi_device_id;
use super::formats::{mbus_to_v4l2_candidates, pixfmt_to_bayer_spec};
use super::isp::SoftIsp;
use super::pipeline::negotiate_mipi_pipeline;

const FALLBACK_MIPI_PIXFMTS: &[u32] = &[
    V4L2_PIX_FMT_SGRBG10,
    V4L2_PIX_FMT_SBGGR10,
    V4L2_PIX_FMT_SGBRG10,
    V4L2_PIX_FMT_SRGGB10,
    V4L2_PIX_FMT_SBGGR8,
    V4L2_PIX_FMT_SGRBG8,
    V4L2_PIX_FMT_SGBRG8,
    V4L2_PIX_FMT_SRGGB8,
    V4L2_PIX_FMT_RGB24,
    V4L2_PIX_FMT_BGR24,
    V4L2_PIX_FMT_YUYV,
    V4L2_PIX_FMT_NV12,
];

unsafe fn negotiate_mipi_capture_format(
    cap_fd: c_int,
    video_path: &str,
    use_mplane: bool,
    pipe_fmt: V4l2MbusFramefmt,
    candidates: &[u32],
) -> Result<(usize, usize, u32, usize, YuvColorSpec), String> {
    for &cand_pf in candidates {
        if use_mplane {
            let mut fmt = V4l2FormatMplane {
                buf_type: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                ..Default::default()
            };
            fmt.pix_mp.width = pipe_fmt.width;
            fmt.pix_mp.height = pipe_fmt.height;
            fmt.pix_mp.pixelformat = cand_pf;
            fmt.pix_mp.field = pipe_fmt.field.max(1);
            fmt.pix_mp.colorspace = pipe_fmt.colorspace;
            fmt.pix_mp.ycbcr_enc = pipe_fmt.ycbcr_enc as u8;
            fmt.pix_mp.quantization = pipe_fmt.quantization as u8;
            fmt.pix_mp.xfer_func = pipe_fmt.xfer_func as u8;
            fmt.pix_mp.num_planes = 1;
            if ioctl(cap_fd, VIDIOC_S_FMT, &mut fmt) == 0 {
                let pf = fmt.pix_mp.pixelformat;
                if pixfmt_to_bayer_spec(pf).is_some() || is_directly_supported_pixfmt(pf) {
                    return Ok((
                        fmt.pix_mp.width.max(1) as usize,
                        fmt.pix_mp.height.max(1) as usize,
                        pf,
                        fmt.pix_mp.plane_fmt[0].bytesperline as usize,
                        YuvColorSpec::from_v4l2(
                            fmt.pix_mp.colorspace,
                            fmt.pix_mp.quantization as u32,
                            fmt.pix_mp.ycbcr_enc as u32,
                        ),
                    ));
                }
            }
        } else {
            let mut fmt = V4l2Format::default();
            fmt.pix.width = pipe_fmt.width;
            fmt.pix.height = pipe_fmt.height;
            fmt.pix.pixelformat = cand_pf;
            fmt.pix.field = pipe_fmt.field.max(1);
            fmt.pix.colorspace = pipe_fmt.colorspace;
            fmt.pix.priv_ = 0xfeed_cafe; // V4L2_PIX_FMT_PRIV_MAGIC: honor extended color fields
            fmt.pix.encoding = pipe_fmt.ycbcr_enc as u32;
            fmt.pix.quantization = pipe_fmt.quantization as u32;
            fmt.pix.xfer_func = pipe_fmt.xfer_func as u32;
            if ioctl(cap_fd, VIDIOC_S_FMT, &mut fmt) == 0 {
                let pf = fmt.pix.pixelformat;
                if pixfmt_to_bayer_spec(pf).is_some() || is_directly_supported_pixfmt(pf) {
                    return Ok((
                        fmt.pix.width.max(1) as usize,
                        fmt.pix.height.max(1) as usize,
                        pf,
                        fmt.pix.bytesperline as usize,
                        YuvColorSpec::from_v4l2(
                            fmt.pix.colorspace,
                            fmt.pix.quantization,
                            fmt.pix.encoding,
                        ),
                    ));
                }
            }
        }
    }
    Err(format!(
        "Could not negotiate {} capture format on {}",
        if use_mplane { "multi-plane" } else { "MIPI" },
        video_path
    ))
}

/// Runs a live MIPI CSI-2 / Media Controller + Software ISP capture session feeding RGB24 frames
/// directly into `bes-camera`'s viewfinder, photo snapper, and video recorder.
pub fn run_mipi_capture_session(
    device_id: &str,
    res: Resolution,
    preferred_pixfmt: Option<u32>,
    stop: &AtomicBool,
    mirror: &AtomicBool,
    latest_frame: &Mutex<Option<LiveFrame>>,
    active_format: &Mutex<Option<String>>,
) -> Result<(), String> {
    let pipe = resolve_mipi_device_id(device_id)
        .ok_or_else(|| format!("MIPI camera pipeline '{}' not found", device_id))?;

    clear_manual_overrides(&pipe.sensor_subdev);

    unsafe {
        let pipe_fmt = negotiate_mipi_pipeline(&pipe, res)?;
        let cap_fd = RawFdGuard::open_rw(&pipe.capture_video, true).ok_or_else(|| {
            format!(
                "Could not open MIPI capture node {} (busy or permission denied)",
                pipe.capture_video
            )
        })?;

        let mut vcap = V4l2Capability::default();
        if ioctl(cap_fd.0, VIDIOC_QUERYCAP, &mut vcap) != 0 {
            return Err(format!("VIDIOC_QUERYCAP failed on {}", pipe.capture_video));
        }
        let eff_caps = if (vcap.capabilities & V4L2_CAP_DEVICE_CAPS) != 0 {
            vcap.device_caps
        } else {
            vcap.capabilities
        };
        let use_mplane = (eff_caps & V4L2_CAP_VIDEO_CAPTURE) == 0
            && (eff_caps & V4L2_CAP_VIDEO_CAPTURE_MPLANE) != 0;
        if (eff_caps & V4L2_CAP_STREAMING) == 0
            || (!use_mplane && (eff_caps & V4L2_CAP_VIDEO_CAPTURE) == 0)
        {
            return Err(format!("{} does not support V4L2 streaming capture", pipe.capture_video));
        }

        // Build candidate V4L2 capture FourCCs matching the negotiated media bus code
        let mut candidates: Vec<u32> = Vec::new();
        if let Some(pf) = preferred_pixfmt {
            candidates.push(pf);
        }
        for &pf in mbus_to_v4l2_candidates(pipe_fmt.code)
            .iter()
            .chain(FALLBACK_MIPI_PIXFMTS.iter())
        {
            if !candidates.contains(&pf) {
                candidates.push(pf);
            }
        }

        let (actual_w, actual_h, actual_fmt, actual_bpl, color_spec) =
            negotiate_mipi_capture_format(cap_fd.0, &pipe.capture_video, use_mplane, pipe_fmt, &candidates)?;

        let bayer_spec = pixfmt_to_bayer_spec(actual_fmt);
        if let Ok(mut guard) = active_format.lock() {
            let suffix = if bayer_spec.is_some() { "SoftISP" } else { "MIPI" };
            *guard = Some(format!("{} • {}", fourcc_to_string(actual_fmt), suffix));
        }

        let buf_type = if use_mplane {
            V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE
        } else {
            V4L2_BUF_TYPE_VIDEO_CAPTURE
        };

        let mut req = V4l2RequestBuffers {
            count: 4,
            buf_type,
            memory: V4L2_MEMORY_MMAP,
            ..Default::default()
        };
        if ioctl(cap_fd.0, VIDIOC_REQBUFS, &mut req) != 0 || req.count == 0 {
            return Err("Could not allocate MIPI V4L2 capture buffers".to_string());
        }

        let mut slots = Vec::with_capacity(req.count as usize);
        let mut mplane_arr = [V4l2Plane::default(); 1];
        for i in 0..req.count {
            let mut buf = V4l2Buffer {
                index: i,
                buf_type,
                memory: V4L2_MEMORY_MMAP,
                ..Default::default()
            };
            if use_mplane {
                mplane_arr[0] = V4l2Plane::default();
                buf.m_offset = mplane_arr.as_mut_ptr() as u64;
                buf.length = 1;
            }
            if ioctl(cap_fd.0, VIDIOC_QUERYBUF, &mut buf) != 0 {
                continue;
            }
            let (map_len, map_off) = if use_mplane {
                (mplane_arr[0].length as usize, mplane_arr[0].m_offset as i64)
            } else {
                (buf.length as usize, buf.m_offset as i64)
            };
            let ptr = mmap(
                std::ptr::null_mut(),
                map_len,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                cap_fd.0,
                map_off,
            );
            if ptr.is_null() || ptr == MAP_FAILED {
                continue;
            }
            slots.push(MmapSlot { ptr, len: map_len });
            let _ = ioctl(cap_fd.0, VIDIOC_QBUF, &mut buf);
        }

        if slots.is_empty() {
            return Err("Failed to mmap MIPI capture buffers".to_string());
        }

        // Initialize sensor AE/AGC before starting stream so initial frames are properly exposed
        let mut ae = SensorAeState::probe_and_init(&pipe.sensor_subdev);

        let mut btype = buf_type;
        if ioctl(cap_fd.0, VIDIOC_STREAMON, &mut btype) != 0 {
            let err = std::io::Error::last_os_error();
            for s in &slots {
                let _ = munmap(s.ptr, s.len);
            }
            return Err(format!(
                "VIDIOC_STREAMON failed on MIPI pipeline ({} fmt={} {}x{}): {}",
                pipe.capture_video,
                fourcc_to_string(actual_fmt),
                actual_w,
                actual_h,
                err
            ));
        }

        let mut isp = SoftIsp::new();
        let mut seq: u64 = 0;
        let mut scratch = Vec::with_capacity(actual_w * actual_h * 3);

        while !stop.load(Ordering::Acquire) {
            if !poll_readable(cap_fd.0, 100) {
                continue;
            }

            let mut buf = V4l2Buffer {
                buf_type,
                memory: V4L2_MEMORY_MMAP,
                ..Default::default()
            };
            if use_mplane {
                mplane_arr[0] = V4l2Plane::default();
                buf.m_offset = mplane_arr.as_mut_ptr() as u64;
                buf.length = 1;
            }
            if ioctl(cap_fd.0, VIDIOC_DQBUF, &mut buf) != 0 {
                thread::sleep(Duration::from_millis(5));
                continue;
            }

            let bytesused = if use_mplane {
                mplane_arr[0].bytesused
            } else {
                buf.bytesused
            };
            let corrupt = (buf.flags & V4L2_BUF_FLAG_ERROR) != 0 || bytesused == 0;
            if !corrupt {
                if let Some(slot) = slots.get(buf.index as usize) {
                    let used = (bytesused as usize).min(slot.len);
                    let raw = std::slice::from_raw_parts(slot.ptr as *const u8, used);
                    let decoded_dims = if let Some(bs) = bayer_spec {
                        isp.process_bayer_frame(
                            raw,
                            actual_w,
                            actual_h,
                            actual_bpl,
                            bs,
                            &mut scratch,
                        )
                        .map(|luma| {
                            if seq.is_multiple_of(3) {
                                ae.apply_feedback(luma);
                            }
                            (actual_w, actual_h)
                        })
                    } else {
                        decode_v4l2_frame_to_rgb24(
                            raw,
                            actual_w,
                            actual_h,
                            actual_bpl,
                            actual_fmt,
                            color_spec,
                            &mut scratch,
                        )
                    };

                    if let Some((fw, fh)) = decoded_dims {
                        if mirror.load(Ordering::Relaxed) {
                            mirror_rgb24_horizontal(&mut scratch, fw, fh);
                        }
                        seq += 1;
                        if let Ok(mut guard) = latest_frame.lock() {
                            *guard = Some(LiveFrame {
                                width: fw as u32,
                                height: fh as u32,
                                rgb24: scratch.clone(),
                                seq,
                            });
                        }
                    }
                }
            }

            let _ = ioctl(cap_fd.0, VIDIOC_QBUF, &mut buf);
        }

        let _ = ioctl(cap_fd.0, VIDIOC_STREAMOFF, &mut btype);
        for s in &slots {
            let _ = munmap(s.ptr, s.len);
        }
        Ok(())
    }
}
