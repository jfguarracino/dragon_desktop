//! Unit tests for MJPEG AVI writer/reader roundtrip, gallery directory scanner, and VM bridge framing.

use std::fs;

use dragon_ui::gtk_sys::{
    g_object_unref, gdk_pixbuf_get_height, gdk_pixbuf_get_n_channels, gdk_pixbuf_get_pixels,
    gdk_pixbuf_get_rowstride, gdk_pixbuf_get_width,
};

use crate::avi::{MjpegAviReader, MjpegAviWriter};
use crate::gallery::{
    format_file_size, is_image_path, is_video_path, scan_media_directory, MediaKind,
};
use crate::gui::encode_rgb24_to_jpeg;
use crate::v4l2::{decode_mjpeg_to_rgb24, Resolution};
use crate::vm_bridge::{
    encode_frame_packet, extract_jpeg_frames_from_stream, parse_probe_response,
    render_test_pattern_rgb24, try_extract_frame_packet, STOP_SENTINEL,
};

#[test]
fn test_mjpeg_avi_writer_and_reader_playback_roundtrip() {
    let tmp = std::env::temp_dir().join(format!("besos_cam_avi_rt_{}.avi", std::process::id()));
    let _ = fs::remove_file(&tmp);

    let (w, h) = (64u32, 48u32);
    let make_solid = |r: u8, g: u8, b: u8| -> Vec<u8> {
        let mut rgb = vec![0u8; (w * h * 3) as usize];
        for px in rgb.as_chunks_mut::<3>().0 {
            px[0] = r;
            px[1] = g;
            px[2] = b;
        }
        encode_rgb24_to_jpeg(&rgb, w, h, "92").expect("encode frame")
    };

    let f0 = make_solid(240, 20, 20);
    let f1 = make_solid(20, 220, 30);
    let f2 = make_solid(20, 30, 240);

    let mut writer = MjpegAviWriter::create(&tmp, w, h).unwrap();
    writer.write_jpeg_frame(&f0).unwrap();
    writer.write_jpeg_frame(&f1).unwrap();
    writer.write_jpeg_frame(&f2).unwrap();
    let (out_path, frames, _elapsed) = writer.finalize().unwrap();
    assert_eq!(frames, 3);

    let mut reader = MjpegAviReader::open(&out_path).expect("MjpegAviReader::open failed");
    assert_eq!((reader.width, reader.height), (w, h));
    assert_eq!(reader.frame_count(), 3);
    assert!(reader.fps >= 1.0 && reader.fps <= 60.0);
    assert!(reader.duration_secs() > 0.0);

    // Random-access decode: frame 2 (blue), frame 1 (green), frame 0 (red)
    for (idx, exp_dominant) in [(2usize, 2usize), (1, 1), (0, 0)] {
        let pb = reader.decode_frame_pixbuf(idx);
        assert!(!pb.is_null(), "Expected decoded pixbuf for frame {}", idx);
        unsafe {
            assert_eq!(gdk_pixbuf_get_width(pb), w as i32);
            assert_eq!(gdk_pixbuf_get_height(pb), h as i32);
            let rs = gdk_pixbuf_get_rowstride(pb) as usize;
            let nc = gdk_pixbuf_get_n_channels(pb) as usize;
            let px = std::slice::from_raw_parts(gdk_pixbuf_get_pixels(pb), h as usize * rs);
            let o = (h as usize / 2) * rs + (w as usize / 2) * nc;
            let rgb = [px[o], px[o + 1], px[o + 2]];
            assert!(
                rgb[exp_dominant] > 190,
                "Frame {} expected channel {} dominant, got {:?}",
                idx,
                exp_dominant,
                rgb
            );
            g_object_unref(pb);
        }
    }

    let _ = fs::remove_file(&tmp);
}

#[test]
fn test_gallery_directory_scan_and_filtering() {
    let tmp = std::env::temp_dir().join(format!("besos_cam_gallery_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("Trips")).unwrap();
    fs::write(tmp.join("photo_01.png"), b"png").unwrap();
    fs::write(tmp.join("clip_01.avi"), b"avi").unwrap();
    fs::write(tmp.join("notes.txt"), b"ignore").unwrap();
    fs::write(tmp.join(".hidden.png"), b"hidden").unwrap();

    assert!(is_image_path(&tmp.join("photo_01.png")));
    assert!(!is_image_path(&tmp.join("notes.txt")));
    assert!(is_video_path(&tmp.join("clip_01.avi")));
    assert_eq!(format_file_size(2048), "2.0 KB");

    let all = scan_media_directory(&tmp, "", false);
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].kind, MediaKind::Directory);
    assert_eq!(all[0].name, "Trips");
    assert!(all
        .iter()
        .any(|e| e.name == "photo_01.png" && e.kind == MediaKind::Image));
    assert!(all
        .iter()
        .any(|e| e.name == "clip_01.avi" && e.kind == MediaKind::Video));

    let filtered = scan_media_directory(&tmp, "photo", false);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].name, "photo_01.png");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_vm_bridge_packet_framing_resync_and_probe_parser() {
    let rgb = render_test_pattern_rgb24(160, 120, 3);
    assert_eq!(rgb.len(), 160 * 120 * 3);
    let jpg = encode_rgb24_to_jpeg(&rgb, 160, 120, "82").expect("test pattern JPEG encode");
    let pkt = encode_frame_packet(160, 120, &jpg);

    let mut wire = Vec::new();
    wire.extend_from_slice(b"junk_prefix");
    wire.extend_from_slice(STOP_SENTINEL);
    wire.extend_from_slice(b"BSCM_OK|Host Cam|pipewiresrc|1280x720\n");
    wire.extend_from_slice(b"BSCM\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00"); // false magic with 0x0 dims
    wire.extend_from_slice(&pkt);

    // Partial chunk delivery must wait until complete
    let mut rx = wire[..wire.len() - 10].to_vec();
    assert!(try_extract_frame_packet(&mut rx).is_none());
    rx.extend_from_slice(&wire[wire.len() - 10..]);
    let (w, h, payload) = try_extract_frame_packet(&mut rx).expect("should extract valid frame");
    assert_eq!((w, h), (160, 120));
    assert_eq!(payload, jpg);
    assert!(rx.is_empty());

    let mut dec = Vec::new();
    let (dw, dh) = decode_mjpeg_to_rgb24(&payload, &mut dec).expect("decode VM bridge JPEG");
    assert_eq!((dw, dh), (160, 120));

    let ok = parse_probe_response("BSCM_OK|Dell XPS Camera|pipewiresrc|1280x720,640x480\n")
        .expect("parsed")
        .expect("ok");
    assert_eq!(ok.0, "Dell XPS Camera");
    assert_eq!(ok.1, "pipewiresrc");
    assert_eq!(
        ok.2,
        vec![
            Resolution {
                width: 1280,
                height: 720,
            },
            Resolution {
                width: 640,
                height: 480,
            }
        ]
    );

    let err = parse_probe_response("BSCM_NONE|No active webcam found on host\n")
        .expect("parsed")
        .unwrap_err();
    assert!(err.contains("No active webcam"));
    assert!(parse_probe_response("partial_line").is_none());

    // GStreamer SOI..EOI JPEG stream extractor
    let mut stream = Vec::new();
    stream.extend_from_slice(b"lead");
    stream.extend_from_slice(&jpg);
    stream.extend_from_slice(&jpg[..jpg.len() / 2]); // incomplete second frame
    let extracted = extract_jpeg_frames_from_stream(&mut stream);
    assert_eq!(extracted.len(), 1);
    assert_eq!(extracted[0], jpg);
    assert_eq!(stream.len(), jpg.len() / 2);
}
