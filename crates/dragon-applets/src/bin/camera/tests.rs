//! Unit tests for `bes-camera` (V4L2, MIPI SoftISP, MJPEG AVI, gallery, and VM bridge).

#[path = "tests/media_bridge.rs"]
mod media_bridge;
#[path = "tests/mipi.rs"]
mod mipi;
#[path = "tests/v4l2_pixel.rs"]
mod v4l2_pixel;
