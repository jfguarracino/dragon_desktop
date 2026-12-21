//! Pure-Rust Motion-JPEG AVI video recorder and player (`00dc` MJPEG frames + `idx1` index).

#[path = "avi/reader.rs"]
mod reader;
#[path = "avi/writer.rs"]
mod writer;

pub use reader::MjpegAviReader;
pub use writer::MjpegAviWriter;
