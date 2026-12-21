//! Pure-Rust Motion-JPEG AVI writer (`00dc` MJPEG frames + `idx1` index).
//!
//! Writes a standard RIFF `AVI ` container directly from live camera JPEG frames with zero
//! external video encoder dependencies, backpatching exact measured playback FPS on finalize.

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

struct IndexEntry {
    offset: u32,
    size: u32,
}

fn write_u16_le(file: &mut File, v: u16) -> std::io::Result<()> {
    file.write_all(&v.to_le_bytes())
}

fn write_u32_le(file: &mut File, v: u32) -> std::io::Result<()> {
    file.write_all(&v.to_le_bytes())
}

fn patch_u32_le(file: &mut File, pos: u64, v: u32) -> std::io::Result<()> {
    file.seek(SeekFrom::Start(pos))?;
    file.write_all(&v.to_le_bytes())
}

pub struct MjpegAviWriter {
    pub path: PathBuf,
    file: File,
    width: u32,
    height: u32,
    started_at: Instant,
    frame_count: u32,
    movi_list_pos: u64,
    movi_data_start: u64,
    avih_us_per_frame_pos: u64,
    avih_total_frames_pos: u64,
    strh_rate_pos: u64,
    strh_length_pos: u64,
    index: Vec<IndexEntry>,
}

impl MjpegAviWriter {
    pub fn create(path: &Path, width: u32, height: u32) -> std::io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = File::create(path)?;
        let raw_frame_bytes = width * height * 3;

        // RIFF header placeholder (size patched on finalize)
        file.write_all(b"RIFF")?;
        write_u32_le(&mut file, 0)?;
        file.write_all(b"AVI ")?;

        // LIST 'hdrl'
        file.write_all(b"LIST")?;
        let hdrl_size_pos = file.stream_position()?;
        write_u32_le(&mut file, 0)?;
        let hdrl_start = file.stream_position()?;
        file.write_all(b"hdrl")?;

        // 'avih' (Main AVI Header, 56 bytes)
        file.write_all(b"avih")?;
        write_u32_le(&mut file, 56)?;
        let avih_us_per_frame_pos = file.stream_position()?;
        write_u32_le(&mut file, 66_667)?; // dwMicroSecPerFrame (~15 fps initial)
        write_u32_le(&mut file, raw_frame_bytes * 15)?; // dwMaxBytesPerSec
        write_u32_le(&mut file, 0)?; // dwPaddingGranularity
        write_u32_le(&mut file, 0x0000_0010)?; // dwFlags = AVIF_HASINDEX
        let avih_total_frames_pos = file.stream_position()?;
        write_u32_le(&mut file, 0)?; // dwTotalFrames
        write_u32_le(&mut file, 0)?; // dwInitialFrames
        write_u32_le(&mut file, 1)?; // dwStreams
        write_u32_le(&mut file, raw_frame_bytes)?; // dwSuggestedBufferSize
        write_u32_le(&mut file, width)?;
        write_u32_le(&mut file, height)?;
        file.write_all(&[0u8; 16])?; // dwReserved[4]

        // LIST 'strl' (Video Stream Header + Format)
        file.write_all(b"LIST")?;
        let strl_size_pos = file.stream_position()?;
        write_u32_le(&mut file, 0)?;
        let strl_start = file.stream_position()?;
        file.write_all(b"strl")?;

        // 'strh' (56 bytes)
        file.write_all(b"strh")?;
        write_u32_le(&mut file, 56)?;
        file.write_all(b"vidsMJPG")?; // fccType + fccHandler
        write_u32_le(&mut file, 0)?; // dwFlags
        write_u16_le(&mut file, 0)?; // wPriority
        write_u16_le(&mut file, 0)?; // wLanguage
        write_u32_le(&mut file, 0)?; // dwInitialFrames
        write_u32_le(&mut file, 1000)?; // dwScale (millisecond numerator)
        let strh_rate_pos = file.stream_position()?;
        write_u32_le(&mut file, 15_000)?; // dwRate (fps * 1000, patched on finalize)
        write_u32_le(&mut file, 0)?; // dwStart
        let strh_length_pos = file.stream_position()?;
        write_u32_le(&mut file, 0)?; // dwLength (frame count)
        write_u32_le(&mut file, raw_frame_bytes)?; // dwSuggestedBufferSize
        write_u32_le(&mut file, 0)?; // dwQuality
        write_u32_le(&mut file, 0)?; // dwSampleSize
        write_u16_le(&mut file, 0)?; // rcFrame.left
        write_u16_le(&mut file, 0)?; // rcFrame.top
        write_u16_le(&mut file, width as u16)?; // rcFrame.right
        write_u16_le(&mut file, height as u16)?; // rcFrame.bottom

        // 'strf' (BITMAPINFOHEADER, 40 bytes)
        file.write_all(b"strf")?;
        write_u32_le(&mut file, 40)?;
        write_u32_le(&mut file, 40)?; // biSize
        file.write_all(&(width as i32).to_le_bytes())?;
        file.write_all(&(height as i32).to_le_bytes())?;
        write_u16_le(&mut file, 1)?; // biPlanes
        write_u16_le(&mut file, 24)?; // biBitCount
        file.write_all(b"MJPG")?; // biCompression
        write_u32_le(&mut file, raw_frame_bytes)?; // biSizeImage
        write_u32_le(&mut file, 0)?; // biXPelsPerMeter
        write_u32_le(&mut file, 0)?; // biYPelsPerMeter
        write_u32_le(&mut file, 0)?; // biClrUsed
        write_u32_le(&mut file, 0)?; // biClrImportant

        // Patch 'strl' and 'hdrl' list sizes
        let end = file.stream_position()?;
        patch_u32_le(&mut file, strl_size_pos, (end - strl_start) as u32)?;
        patch_u32_le(&mut file, hdrl_size_pos, (end - hdrl_start) as u32)?;
        file.seek(SeekFrom::Start(end))?;

        // LIST 'movi'
        file.write_all(b"LIST")?;
        let movi_list_pos = file.stream_position()?;
        write_u32_le(&mut file, 0)?;
        let movi_data_start = file.stream_position()?;
        file.write_all(b"movi")?;

        Ok(Self {
            path: path.to_path_buf(),
            file,
            width,
            height,
            started_at: Instant::now(),
            frame_count: 0,
            movi_list_pos,
            movi_data_start,
            avih_us_per_frame_pos,
            avih_total_frames_pos,
            strh_rate_pos,
            strh_length_pos,
            index: Vec::new(),
        })
    }

    pub fn write_jpeg_frame(&mut self, jpeg_bytes: &[u8]) -> std::io::Result<()> {
        if jpeg_bytes.is_empty() {
            return Ok(());
        }
        let chunk_pos = self.file.stream_position()?;
        let rel_offset = (chunk_pos - self.movi_data_start) as u32;
        let size = jpeg_bytes.len() as u32;

        self.file.write_all(b"00dc")?;
        write_u32_le(&mut self.file, size)?;
        self.file.write_all(jpeg_bytes)?;
        if size % 2 == 1 {
            self.file.write_all(&[0u8])?;
        }

        self.index.push(IndexEntry {
            offset: rel_offset,
            size,
        });
        self.frame_count += 1;
        Ok(())
    }

    pub fn elapsed_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    pub fn frame_count(&self) -> u32 {
        self.frame_count
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn finalize(mut self) -> std::io::Result<(PathBuf, u32, f64)> {
        let movi_end = self.file.stream_position()?;

        // Write 'idx1' index table
        self.file.write_all(b"idx1")?;
        write_u32_le(&mut self.file, (self.index.len() * 16) as u32)?;
        for ent in &self.index {
            self.file.write_all(b"00dc")?;
            write_u32_le(&mut self.file, 0x10)?; // AVIIF_KEYFRAME
            write_u32_le(&mut self.file, ent.offset)?;
            write_u32_le(&mut self.file, ent.size)?;
        }
        let file_end = self.file.stream_position()?;

        // Compute true measured FPS so playback matches wall-clock duration
        let elapsed = self.started_at.elapsed().as_secs_f64().max(0.2);
        let fps = if self.frame_count > 1 {
            (self.frame_count as f64 / elapsed).clamp(1.0, 60.0)
        } else {
            15.0
        };
        let us_per_frame = (1_000_000.0 / fps).round() as u32;
        let rate_milli = (fps * 1000.0).round() as u32;

        // Backpatch RIFF size, movi size, frame counts, and timing
        patch_u32_le(&mut self.file, 4, (file_end - 8) as u32)?;
        patch_u32_le(&mut self.file, self.movi_list_pos, (movi_end - self.movi_data_start) as u32)?;
        patch_u32_le(&mut self.file, self.avih_us_per_frame_pos, us_per_frame)?;
        patch_u32_le(&mut self.file, self.avih_total_frames_pos, self.frame_count)?;
        patch_u32_le(&mut self.file, self.strh_rate_pos, rate_milli)?;
        patch_u32_le(&mut self.file, self.strh_length_pos, self.frame_count)?;

        self.file.flush()?;
        Ok((self.path, self.frame_count, elapsed))
    }
}
