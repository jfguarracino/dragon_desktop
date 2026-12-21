//! Pure-Rust Motion-JPEG AVI video reader for real-time playback, frame-accurate seeking,
//! and thumbnailing (`hdrl`/`avih`/`strh` + `movi` `00dc` chunks).

use std::ffi::c_void;
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

use crate::v4l2::decode_jpeg_to_pixbuf;

#[derive(Debug, Clone, Copy)]
struct AviFrameEntry {
    offset: u64,
    size: u32,
}

pub struct MjpegAviReader {
    file: File,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    frames: Vec<AviFrameEntry>,
}

fn read_u32_le(file: &mut File) -> std::io::Result<u32> {
    let mut b = [0u8; 4];
    file.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_fourcc(file: &mut File) -> std::io::Result<[u8; 4]> {
    let mut b = [0u8; 4];
    file.read_exact(&mut b)?;
    Ok(b)
}

fn parse_hdrl_list(
    file: &mut File,
    end_pos: u64,
    width: &mut u32,
    height: &mut u32,
    us_per_frame: &mut u32,
    vid_rate: &mut Option<(u32, u32)>,
) -> std::io::Result<()> {
    while file.stream_position()? + 8 <= end_pos {
        let id = read_fourcc(file)?;
        let size = read_u32_le(file)? as u64;
        let data_start = file.stream_position()?;
        let padded_next = data_start.saturating_add(size).saturating_add(size & 1);
        if data_start + size > end_pos {
            break;
        }
        if &id == b"avih" && size >= 40 {
            let mut buf = [0u8; 40];
            file.read_exact(&mut buf)?;
            *us_per_frame = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
            *width = u32::from_le_bytes([buf[32], buf[33], buf[34], buf[35]]);
            *height = u32::from_le_bytes([buf[36], buf[37], buf[38], buf[39]]);
        } else if &id == b"LIST" && size >= 4 {
            let list_type = read_fourcc(file)?;
            if &list_type == b"strl" {
                let strl_end = data_start + size;
                while file.stream_position()? + 8 <= strl_end {
                    let sid = read_fourcc(file)?;
                    let ssize = read_u32_le(file)? as u64;
                    let sstart = file.stream_position()?;
                    let snext = sstart.saturating_add(ssize).saturating_add(ssize & 1);
                    if sstart + ssize > strl_end {
                        break;
                    }
                    if &sid == b"strh" && ssize >= 28 {
                        let mut sh = [0u8; 28];
                        file.read_exact(&mut sh)?;
                        if &sh[0..4] == b"vids" {
                            let scale = u32::from_le_bytes([sh[20], sh[21], sh[22], sh[23]]);
                            let rate = u32::from_le_bytes([sh[24], sh[25], sh[26], sh[27]]);
                            if scale > 0 && rate > 0 {
                                *vid_rate = Some((rate, scale));
                            }
                        }
                    }
                    file.seek(SeekFrom::Start(snext.min(strl_end)))?;
                }
            }
        }
        file.seek(SeekFrom::Start(padded_next.min(end_pos)))?;
    }
    Ok(())
}

fn parse_movi_list(
    file: &mut File,
    end_pos: u64,
    frames: &mut Vec<AviFrameEntry>,
) -> std::io::Result<()> {
    while file.stream_position()? + 8 <= end_pos {
        let id = read_fourcc(file)?;
        let size = read_u32_le(file)?;
        let data_start = file.stream_position()?;
        let size_u64 = size as u64;
        let padded_next = data_start
            .saturating_add(size_u64)
            .saturating_add(size_u64 & 1);
        if data_start + size_u64 > end_pos {
            break;
        }
        if &id == b"LIST" && size >= 4 {
            let sub_type = read_fourcc(file)?;
            if &sub_type == b"rec " {
                parse_movi_list(file, data_start + size_u64, frames)?;
            }
        } else if (&id[2..4] == b"dc" || &id[2..4] == b"db") && size >= 4 {
            frames.push(AviFrameEntry {
                offset: data_start,
                size,
            });
        }
        file.seek(SeekFrom::Start(padded_next.min(end_pos)))?;
    }
    Ok(())
}

impl MjpegAviReader {
    /// Opens and indexes a RIFF MJPEG `.avi` video file without loading frame payloads into RAM.
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let mut file = File::open(path)?;
        let file_len = file.metadata()?.len();
        if file_len < 64 {
            return Err(Error::new(ErrorKind::InvalidData, "AVI file too short"));
        }

        let riff = read_fourcc(&mut file)?;
        let _riff_size = read_u32_le(&mut file)?;
        let avi = read_fourcc(&mut file)?;
        if &riff != b"RIFF" || &avi != b"AVI " {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "Not a standard RIFF AVI container",
            ));
        }

        let mut width: u32 = 0;
        let mut height: u32 = 0;
        let mut us_per_frame: u32 = 66_667;
        let mut vid_rate: Option<(u32, u32)> = None;
        let mut frames = Vec::new();

        while file.stream_position()? + 8 <= file_len {
            let chunk_id = read_fourcc(&mut file)?;
            let chunk_size = read_u32_le(&mut file)? as u64;
            let data_start = file.stream_position()?;
            let data_end = data_start.saturating_add(chunk_size).min(file_len);
            let padded_next = data_start
                .saturating_add(chunk_size)
                .saturating_add(chunk_size & 1)
                .min(file_len);

            if &chunk_id == b"LIST" && data_start + 4 <= data_end {
                let list_type = read_fourcc(&mut file)?;
                if &list_type == b"hdrl" {
                    parse_hdrl_list(
                        &mut file,
                        data_end,
                        &mut width,
                        &mut height,
                        &mut us_per_frame,
                        &mut vid_rate,
                    )?;
                } else if &list_type == b"movi" {
                    parse_movi_list(&mut file, data_end, &mut frames)?;
                }
            }
            if padded_next <= data_start && chunk_size == 0 {
                break;
            }
            file.seek(SeekFrom::Start(padded_next))?;
        }

        if frames.is_empty() {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "AVI contains no video frames",
            ));
        }

        let fps = if let Some((rate, scale)) = vid_rate {
            (rate as f64 / scale as f64).clamp(1.0, 60.0)
        } else if us_per_frame > 0 {
            (1_000_000.0 / us_per_frame as f64).clamp(1.0, 60.0)
        } else {
            15.0
        };

        Ok(Self {
            file,
            width,
            height,
            fps,
            frames,
        })
    }

    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    pub fn duration_secs(&self) -> f64 {
        if self.fps > 0.0 {
            self.frames.len() as f64 / self.fps
        } else {
            0.0
        }
    }

    /// Reads the raw JPEG bytes for frame `idx` (0-based).
    pub fn read_frame_jpeg(&mut self, idx: usize) -> std::io::Result<Vec<u8>> {
        let Some(ent) = self.frames.get(idx).copied() else {
            return Err(Error::new(ErrorKind::InvalidInput, "Frame index out of range"));
        };
        if ent.size > 32 * 1024 * 1024 {
            return Err(Error::new(ErrorKind::InvalidData, "Frame payload too large"));
        }
        self.file.seek(SeekFrom::Start(ent.offset))?;
        let mut buf = vec![0u8; ent.size as usize];
        self.file.read_exact(&mut buf)?;
        Ok(buf)
    }

    /// Reads and decodes frame `idx` directly into an owned `GdkPixbuf*` (caller must `g_object_unref`).
    pub fn decode_frame_pixbuf(&mut self, idx: usize) -> *mut c_void {
        let Ok(raw) = self.read_frame_jpeg(idx) else {
            return std::ptr::null_mut();
        };
        decode_jpeg_to_pixbuf(&raw)
    }
}
