//! Unit tests for V4L2 x86_64 ABI layout, camera classification, stride-accurate pixel decoders,
//! UVC MJPEG DHT injection, and format preference heuristics.

use std::mem::{offset_of, size_of};

use crate::gui::encode_rgb24_to_jpeg;
use crate::mipi::V4L2_CAP_IO_MC;
use crate::v4l2::{
    bgr24_to_rgb24_strided, build_format_preference, classify_camera_kind, decode_mjpeg_to_rgb24,
    ensure_mjpeg_huffman_tables, fourcc_to_string, is_supported_capture_caps,
    mirror_rgb24_horizontal, nv12_nv21_to_rgb24_strided, parse_fourcc, rgb24_to_rgb24_strided,
    rgb32_to_rgb24_strided, rgb565_to_rgb24_strided, yuv420p_to_rgb24_strided,
    yuv422_to_rgb24_strided, yuyv_to_rgb24, CameraKind, Resolution, V4l2Buffer, V4l2Capability,
    V4l2Control, V4l2FmtDesc, V4l2Format, V4l2FrmsizeEnum, V4l2PixFormat, V4l2QueryCtrl,
    V4l2RequestBuffers, YuvColorSpec, V4L2_CAP_READWRITE, V4L2_CAP_STREAMING,
    V4L2_CAP_VIDEO_CAPTURE, V4L2_CAP_VIDEO_CAPTURE_MPLANE, V4L2_COLORSPACE_JPEG,
    V4L2_COLORSPACE_REC709, V4L2_COLORSPACE_SMPTE170M, V4L2_PIX_FMT_BGR24, V4L2_PIX_FMT_MJPEG,
    V4L2_PIX_FMT_NV12, V4L2_PIX_FMT_RGB24, V4L2_PIX_FMT_UYVY, V4L2_PIX_FMT_XBGR32,
    V4L2_PIX_FMT_XRGB32, V4L2_PIX_FMT_YUYV, V4L2_PIX_FMT_YVYU, V4L2_QUANTIZATION_DEFAULT,
    V4L2_YCBCR_ENC_DEFAULT,
};

#[test]
fn test_v4l2_x86_64_abi_struct_sizes_and_offsets() {
    assert_eq!(size_of::<V4l2Capability>(), 104);
    assert_eq!(size_of::<V4l2FmtDesc>(), 64);
    assert_eq!(size_of::<V4l2FrmsizeEnum>(), 44);
    assert_eq!(offset_of!(V4l2FrmsizeEnum, data), 12);
    assert_eq!(size_of::<V4l2Format>(), 208);
    assert_eq!(offset_of!(V4l2Format, pix), 8);
    assert_eq!(size_of::<V4l2PixFormat>(), 48);
    assert_eq!(size_of::<V4l2RequestBuffers>(), 20);
    assert_eq!(size_of::<V4l2Buffer>(), 88);
    assert_eq!(offset_of!(V4l2Buffer, bytesused), 8);
    assert_eq!(offset_of!(V4l2Buffer, flags), 12);
    assert_eq!(offset_of!(V4l2Buffer, memory), 60);
    assert_eq!(offset_of!(V4l2Buffer, m_offset), 64);
    assert_eq!(offset_of!(V4l2Buffer, length), 72);
    assert_eq!(size_of::<V4l2QueryCtrl>(), 68);
    assert_eq!(size_of::<V4l2Control>(), 8);
}

#[test]
fn test_classify_camera_kinds() {
    assert_eq!(
        classify_camera_kind("intel-ipu6", "Intel IPU6", "PCI:0000:00:05.0", None),
        CameraKind::BuiltInMipi
    );
    assert_eq!(
        classify_camera_kind("uvcvideo", "Integrated_Webcam_HD", "usb-0000:00:14.0-6", Some("fixed")),
        CameraKind::BuiltInUsb
    );
    assert_eq!(
        classify_camera_kind("uvcvideo", "HD Pro Webcam C920", "usb-0000:00:14.0-2", Some("removable")),
        CameraKind::PluggedInUsb
    );
    assert_eq!(
        classify_camera_kind("vivid", "vivid-000-vid-cap0", "platform:vivid-000", None),
        CameraKind::Virtual
    );
}

#[test]
fn test_v4l2_capture_capabilities_single_mplane_readwrite_and_mc_filtering() {
    assert!(is_supported_capture_caps(
        V4L2_CAP_VIDEO_CAPTURE | V4L2_CAP_STREAMING
    ));
    assert!(is_supported_capture_caps(
        V4L2_CAP_VIDEO_CAPTURE_MPLANE | V4L2_CAP_STREAMING
    ));
    assert!(is_supported_capture_caps(
        V4L2_CAP_VIDEO_CAPTURE | V4L2_CAP_READWRITE
    ));
    assert!(!is_supported_capture_caps(
        V4L2_CAP_VIDEO_CAPTURE | V4L2_CAP_STREAMING | V4L2_CAP_IO_MC
    ));
    assert!(!is_supported_capture_caps(V4L2_CAP_STREAMING)); // metadata-only node
    assert_eq!(CameraKind::VmPassthrough.badge(), "VM Passthrough");
}

#[test]
fn test_yuyv_to_rgb24_and_horizontal_mirror() {
    let yuyv = [235u8, 128, 16, 128]; // Left pixel white, right pixel black (limited range)
    let mut rgb = Vec::new();
    yuyv_to_rgb24(&yuyv, 2, 1, &mut rgb);
    assert_eq!(rgb.len(), 6);
    assert!(rgb[0] > 245 && rgb[1] > 245 && rgb[2] > 245);
    assert!(rgb[3] < 10 && rgb[4] < 10 && rgb[5] < 10);

    mirror_rgb24_horizontal(&mut rgb, 2, 1);
    assert!(rgb[0] < 10 && rgb[1] < 10 && rgb[2] < 10);
    assert!(rgb[3] > 245 && rgb[4] > 245 && rgb[5] > 245);
}

#[test]
fn test_strided_rgb_bgr_rgb32_and_rgb565_decoders() {
    // 2x2 image with padded bytesperline=16: row 0 red/green, row 1 blue/white.
    let mut raw_rgb = vec![0xAAu8; 2 * 16];
    raw_rgb[0..6].copy_from_slice(&[255, 0, 0, 0, 255, 0]);
    raw_rgb[16..22].copy_from_slice(&[0, 0, 255, 255, 255, 255]);
    let mut out = Vec::new();
    assert!(rgb24_to_rgb24_strided(&raw_rgb, 2, 2, 16, &mut out));
    assert_eq!(out, vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);

    let mut raw_bgr = vec![0x55u8; 2 * 16];
    raw_bgr[0..6].copy_from_slice(&[0, 0, 255, 0, 255, 0]);
    raw_bgr[16..22].copy_from_slice(&[255, 0, 0, 255, 255, 255]);
    assert!(bgr24_to_rgb24_strided(&raw_bgr, 2, 2, 16, &mut out));
    assert_eq!(out, vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);

    // XRGB32 (B,G,R,X) and XBGR32 (R,G,B,X)
    let raw_xrgb = [0u8, 0, 255, 0, 255, 0, 0, 0];
    assert!(rgb32_to_rgb24_strided(
        &raw_xrgb,
        2,
        1,
        8,
        V4L2_PIX_FMT_XRGB32,
        &mut out
    ));
    assert_eq!(out, vec![255, 0, 0, 0, 0, 255]);
    let raw_xbgr = [255u8, 0, 0, 0, 0, 0, 255, 0];
    assert!(rgb32_to_rgb24_strided(
        &raw_xbgr,
        2,
        1,
        8,
        V4L2_PIX_FMT_XBGR32,
        &mut out
    ));
    assert_eq!(out, vec![255, 0, 0, 0, 0, 255]);

    // RGB565: pure red (0xF800) + pure blue (0x001F)
    let mut raw_565 = Vec::new();
    raw_565.extend_from_slice(&0xF800u16.to_le_bytes());
    raw_565.extend_from_slice(&0x001Fu16.to_le_bytes());
    assert!(rgb565_to_rgb24_strided(&raw_565, 2, 1, 4, &mut out));
    assert_eq!(out, vec![255, 0, 0, 0, 0, 255]);
}

#[test]
fn test_strided_yuv422_nv12_and_yuv420p_decoders_preserve_exact_colors() {
    let lim601 = YuvColorSpec::from_v4l2(
        V4L2_COLORSPACE_SMPTE170M,
        V4L2_QUANTIZATION_DEFAULT,
        V4L2_YCBCR_ENC_DEFAULT,
    );
    assert!(!lim601.full_range && !lim601.bt709);

    let full601 = YuvColorSpec::from_v4l2(
        V4L2_COLORSPACE_JPEG,
        V4L2_QUANTIZATION_DEFAULT,
        V4L2_YCBCR_ENC_DEFAULT,
    );
    assert!(full601.full_range && !full601.bt709);

    let lim709 = YuvColorSpec::from_v4l2(
        V4L2_COLORSPACE_REC709,
        V4L2_QUANTIZATION_DEFAULT,
        V4L2_YCBCR_ENC_DEFAULT,
    );
    assert!(!lim709.full_range && lim709.bt709);

    // Padded YUYV (2x2 with stride=16 instead of 4): row 0 red, row 1 blue.
    let mut yuyv_pad = vec![0x99u8; 2 * 16];
    yuyv_pad[0..4].copy_from_slice(&[81, 90, 81, 240]);
    yuyv_pad[16..20].copy_from_slice(&[41, 240, 41, 110]);
    let mut out = Vec::new();
    assert!(yuv422_to_rgb24_strided(
        &yuyv_pad,
        2,
        2,
        16,
        V4L2_PIX_FMT_YUYV,
        lim601,
        &mut out
    ));
    assert!(
        out[0] > 240 && out[1] < 15 && out[2] < 15,
        "row 0 red: {:?}",
        &out[0..3]
    );
    assert!(
        out[6] < 15 && out[7] < 15 && out[8] > 240,
        "row 1 blue: {:?}",
        &out[6..9]
    );

    let uyvy = [90u8, 81, 240, 81];
    assert!(yuv422_to_rgb24_strided(
        &uyvy,
        2,
        1,
        4,
        V4L2_PIX_FMT_UYVY,
        lim601,
        &mut out
    ));
    assert!(out[0] > 240 && out[1] < 15 && out[2] < 15);
    let yvyu = [81u8, 240, 81, 90];
    assert!(yuv422_to_rgb24_strided(
        &yvyu,
        2,
        1,
        4,
        V4L2_PIX_FMT_YVYU,
        lim601,
        &mut out
    ));
    assert!(out[0] > 240 && out[1] < 15 && out[2] < 15);

    // NV12 with padded stride=8 (2x2 pure red)
    let mut nv12 = vec![0u8; 8 * 2 + 8];
    nv12[0] = 81;
    nv12[1] = 81;
    nv12[8] = 81;
    nv12[9] = 81;
    nv12[16] = 90;
    nv12[17] = 240;
    assert!(nv12_nv21_to_rgb24_strided(
        &nv12,
        2,
        2,
        8,
        false,
        lim601,
        &mut out
    ));
    assert!(out[0] > 240 && out[1] < 15 && out[2] < 15);
    assert!(out[9] > 240 && out[10] < 15 && out[11] < 15);

    // YU12 (I420) 2x2 pure blue
    let yu12 = [41u8, 41, 41, 41, 240, 110];
    assert!(yuv420p_to_rgb24_strided(
        &yu12,
        2,
        2,
        2,
        false,
        lim601,
        &mut out
    ));
    assert!(out[0] < 15 && out[1] < 15 && out[2] > 240);
}

fn strip_jpeg_dht(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        if data[i] == 0xFF && i + 1 < data.len() {
            let m = data[i + 1];
            if m == 0xD8 || m == 0xD9 || (0xD0..=0xD7).contains(&m) {
                out.extend_from_slice(&data[i..i + 2]);
                i += 2;
                continue;
            }
            if m == 0xDA {
                out.extend_from_slice(&data[i..]);
                break;
            }
            if i + 3 < data.len() {
                let seg_len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
                if m != 0xC4 && i + 2 + seg_len <= data.len() {
                    out.extend_from_slice(&data[i..i + 2 + seg_len]);
                }
                i += 2 + seg_len;
                continue;
            }
        }
        out.push(data[i]);
        i += 1;
    }
    out
}

#[test]
fn test_mjpeg_huffman_injection_and_decode_roundtrip() {
    let (w, h) = (32u32, 32u32);
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let o = ((y * w + x) * 3) as usize;
            if y < h / 2 {
                rgb[o..o + 3].copy_from_slice(&[255, 255, 255]);
            } else if x < w / 2 {
                rgb[o..o + 3].copy_from_slice(&[255, 0, 0]);
            } else {
                rgb[o..o + 3].copy_from_slice(&[0, 0, 255]);
            }
        }
    }
    let jpg = encode_rgb24_to_jpeg(&rgb, w, h, "92").expect("JPEG encode failed");
    let stripped = strip_jpeg_dht(&jpg);
    assert!(
        stripped.len() < jpg.len(),
        "DHT segment should have been stripped"
    );

    let patched = ensure_mjpeg_huffman_tables(&stripped);
    assert!(
        patched.len() > stripped.len(),
        "Standard Huffman tables should be injected"
    );

    let mut decoded = Vec::new();
    let (dw, dh) =
        decode_mjpeg_to_rgb24(&stripped, &mut decoded).expect("DHT-less MJPG decode failed");
    assert_eq!((dw, dh), (w as usize, h as usize));
    let top_o = ((h / 4) * w + (w / 2)) as usize * 3;
    let red_o = ((3 * h / 4) * w + (w / 4)) as usize * 3;
    let blue_o = ((3 * h / 4) * w + (3 * w / 4)) as usize * 3;
    assert!(decoded[top_o] > 240 && decoded[top_o + 1] > 240 && decoded[top_o + 2] > 240);
    assert!(decoded[red_o] > 235 && decoded[red_o + 1] < 20 && decoded[red_o + 2] < 20);
    assert!(decoded[blue_o] < 20 && decoded[blue_o + 1] < 20 && decoded[blue_o + 2] > 235);
}

#[test]
fn test_format_preference_and_fourcc_helpers() {
    assert_eq!(fourcc_to_string(V4L2_PIX_FMT_YUYV), "YUYV");
    assert_eq!(parse_fourcc("mjpg"), Some(V4L2_PIX_FMT_MJPEG));

    let uvc = [V4L2_PIX_FMT_YUYV, V4L2_PIX_FMT_MJPEG];
    let vga = build_format_preference(
        Resolution {
            width: 640,
            height: 480,
        },
        &uvc,
        None,
        false,
    );
    assert_eq!(vga[0], V4L2_PIX_FMT_YUYV);

    let hd = build_format_preference(
        Resolution {
            width: 1280,
            height: 720,
        },
        &uvc,
        None,
        false,
    );
    assert_eq!(hd[0], V4L2_PIX_FMT_MJPEG);

    let hd_no_mjpg = build_format_preference(
        Resolution {
            width: 1280,
            height: 720,
        },
        &uvc,
        None,
        true,
    );
    assert_eq!(hd_no_mjpg, vec![V4L2_PIX_FMT_YUYV]);

    let mipi = [V4L2_PIX_FMT_NV12, V4L2_PIX_FMT_BGR24, V4L2_PIX_FMT_RGB24];
    let forced = build_format_preference(
        Resolution {
            width: 1280,
            height: 720,
        },
        &mipi,
        Some(V4L2_PIX_FMT_BGR24),
        false,
    );
    assert_eq!(forced[0], V4L2_PIX_FMT_BGR24);
}
