//! Direct V4L2 + `libv4l2` webcam discovery, hardware controls, and color-accurate live capture engine.
//!
//! Opens native V4L2 devices directly via kernel `open`/`ioctl`/`mmap` for all standard
//! uncompressed (`YUYV`, `UYVY`, `YVYU`, `VYUY`, `NV12`, `NV21`, `YU12`, `YV12`, `RGB24`,
//! `BGR24`, `XRGB32`/`BGR32`, `XBGR32`/`RGB32`, `RGB565`) and compressed (`MJPG`, `JPEG`)
//! formats — strictly honoring `fmt.pix.bytesperline`, V4L2 colorspace/quantization matrices,
//! `V4L2_BUF_FLAG_ERROR` frame filtering, and UVC MJPEG Huffman table injection.
//! Automatically falls back to `libv4l2.so.0` only for proprietary/raw-Bayer sensors.

#[path = "v4l2/abi.rs"]
mod abi;
#[path = "v4l2/capture.rs"]
mod capture;
#[path = "v4l2/discovery.rs"]
mod discovery;
#[path = "v4l2/mjpeg.rs"]
mod mjpeg;
#[path = "v4l2/pixel.rs"]
mod pixel;
#[path = "v4l2/stream.rs"]
mod stream;
#[path = "v4l2/types.rs"]
mod types;

pub use abi::*;
#[cfg(test)]
pub use capture::build_format_preference;
pub use discovery::*;
pub use mjpeg::*;
pub use pixel::*;
pub use stream::*;
pub use types::*;
