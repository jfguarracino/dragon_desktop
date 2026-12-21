//! VirtIO-Serial webcam bridge wire protocol: binary `BSCM` JPEG frame framing/resync,
//! ASCII `PROBE` response parser, GStreamer SOI..EOI stream extractor, and E2E color-bar generator.

use crate::v4l2::Resolution;

pub const VIRTIO_PORT_NAME: &str = "org.besos.webcam.0";
pub const VM_CAM_PATH_PREFIX: &str = "vm-bridge:";
pub const FRAME_MAGIC: &[u8; 4] = b"BSCM";
pub const STOP_SENTINEL: &[u8; 8] = b"BSCMSTOP";
pub const MAX_FRAME_PAYLOAD: usize = 4 * 1024 * 1024;

pub type ProbeInfo = (String, String, Vec<Resolution>);

pub fn is_vm_device_path(path: &str) -> bool {
    path.starts_with(VM_CAM_PATH_PREFIX)
}

/// Encodes a single `BSCM` binary JPEG frame packet (`16-byte header + payload`).
pub fn encode_frame_packet(width: u32, height: u32, jpeg_payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + jpeg_payload.len());
    out.extend_from_slice(FRAME_MAGIC);
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&(jpeg_payload.len() as u32).to_le_bytes());
    out.extend_from_slice(jpeg_payload);
    out
}

/// Attempts to extract the next complete `(width, height, jpeg_bytes)` frame from `buf`,
/// resynchronizing cleanly past any leading garbage or `BSCMSTOP` sentinels.
pub fn try_extract_frame_packet(buf: &mut Vec<u8>) -> Option<(u32, u32, Vec<u8>)> {
    loop {
        let Some(pos) = buf.windows(4).position(|w| w == FRAME_MAGIC) else {
            // Keep at most the last 3 bytes in case magic spans read boundary
            if buf.len() > 3 {
                let drop_n = buf.len() - 3;
                buf.drain(..drop_n);
            }
            return None;
        };
        if pos > 0 {
            buf.drain(..pos);
        }
        // Skip STOP sentinel (`BSCMSTOP`) or ASCII response lines (`BSCM_OK|...` / `BSCM_NONE|...`)
        if buf.len() >= 8 && &buf[..8] == STOP_SENTINEL {
            buf.drain(..8);
            continue;
        }
        if buf.len() >= 5 && buf[4] == b'_' {
            if let Some(nl) = buf.iter().position(|&b| b == b'\n') {
                buf.drain(..=nl);
                continue;
            }
            return None;
        }
        if buf.len() < 16 {
            return None;
        }
        let w = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
        let h = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
        let payload_len = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]) as usize;
        if !(64..=4096).contains(&w)
            || !(64..=2160).contains(&h)
            || !(16..=MAX_FRAME_PAYLOAD).contains(&payload_len)
        {
            // False-positive magic inside noise -> advance past magic and resync
            buf.drain(..4);
            continue;
        }
        if buf.len() < 16 + payload_len {
            return None;
        }
        let payload = buf[16..16 + payload_len].to_vec();
        buf.drain(..16 + payload_len);
        return Some((w, h, payload));
    }
}

/// Parses a host `PROBE` response line (`BSCM_OK|name|kind|1280x720,640x480` or `BSCM_NONE|reason`).
pub fn parse_probe_response(raw: &str) -> Option<Result<ProbeInfo, String>> {
    for line in raw.lines() {
        if let Some(idx) = line.find("BSCM_OK|") {
            let rest = &line[idx + "BSCM_OK|".len()..];
            let mut parts = rest.splitn(3, '|');
            let name = parts.next().unwrap_or("Host Webcam").trim().to_string();
            let kind = parts.next().unwrap_or("host").trim().to_string();
            let res_str = parts.next().unwrap_or("");
            let mut resolutions = Vec::new();
            for tok in res_str.split(',') {
                if let Some((ws, hs)) = tok.trim().split_once('x') {
                    if let (Ok(w), Ok(h)) = (ws.parse::<u32>(), hs.parse::<u32>()) {
                        if w >= 160 && h >= 120 {
                            let r = Resolution { width: w, height: h };
                            if !resolutions.contains(&r) {
                                resolutions.push(r);
                            }
                        }
                    }
                }
            }
            if resolutions.is_empty() {
                resolutions.push(Resolution { width: 1280, height: 720 });
                resolutions.push(Resolution { width: 640, height: 480 });
            }
            return Some(Ok((name, kind, resolutions)));
        }
        if let Some(idx) = line.find("BSCM_NONE|") {
            let reason = line[idx + "BSCM_NONE|".len()..].trim().to_string();
            return Some(Err(reason));
        }
    }
    None
}

/// Extracts complete SOI (`FF D8`) .. EOI (`FF D9`) JPEG frames from a raw byte stream buffer.
pub fn extract_jpeg_frames_from_stream(buf: &mut Vec<u8>) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    while let Some(soi) = buf.windows(2).position(|p| p == [0xFF, 0xD8]) {
        if soi > 0 {
            buf.drain(..soi);
        }
        if let Some(eoi_rel) = buf[2..].windows(2).position(|p| p == [0xFF, 0xD9]) {
            let end = 2 + eoi_rel + 2;
            if end >= 64 {
                frames.push(buf[..end].to_vec());
            }
            buf.drain(..end);
        } else {
            break;
        }
    }
    if buf.len() > MAX_FRAME_PAYLOAD {
        buf.clear();
    }
    frames
}

/// Renders a deterministic, brightly colored animated BesOS test frame (RGB24) for VM E2E tests.
pub fn render_test_pattern_rgb24(w: u32, h: u32, tick: u32) -> Vec<u8> {
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    let bars: [[u8; 3]; 7] = [
        [230, 230, 230], // White
        [235, 210, 40],  // Yellow
        [0, 168, 150],   // BesOS Luminous Teal
        [40, 195, 70],   // Green
        [190, 50, 195],  // Magenta
        [220, 45, 45],   // Red
        [35, 85, 225],   // Blue
    ];
    let bar_w = (w as usize / 7).max(1);
    let band_x = ((tick as usize * 12) % (w as usize).max(1)) as isize;
    for y in 0..h as usize {
        for x in 0..w as usize {
            let off = (y * w as usize + x) * 3;
            let mut c = bars[(x / bar_w).min(6)];
            // Lower third BesOS dark slate bar + moving teal indicator block
            if y >= (h as usize * 2) / 3 {
                c = [66, 73, 82]; // #424952
                if (x as isize - band_x).abs() < 28 && y >= (h as usize * 3) / 4 {
                    c = [0, 168, 150]; // #00A896
                }
            }
            rgb[off..off + 3].copy_from_slice(&c);
        }
    }
    rgb
}
