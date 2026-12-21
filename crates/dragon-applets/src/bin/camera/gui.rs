//! Native Rust GTK3 Frontend for BesOS Camera & Image Browser (`bes-camera`).
//!
//! Two integrated tabs:
//! 1. **Camera**: Live V4L2 viewfinder, Photo / Video capture, hardware V4L2 controls
//!    (Brightness, Contrast, Saturation, Sharpness, Exposure, White Balance), Mirror &
//!    Rule-of-Thirds Grid overlays, Built-in & Plugged-in USB camera switching.
//! 2. **Gallery**: Folder navigation & image/video viewer with quick-jump shortcuts,
//!    search filter, built-in MJPEG AVI playback, Zoom, Rotate 90°, Set Wallpaper, and Trash.

#[path = "gui/cam_callbacks.rs"]
mod cam_callbacks;
#[path = "gui/camera_ctrl.rs"]
mod camera_ctrl;
#[path = "gui/canvas.rs"]
mod canvas;
#[path = "gui/encode.rs"]
mod encode;
#[path = "gui/gallery_callbacks.rs"]
mod gallery_callbacks;
#[path = "gui/gallery_view.rs"]
mod gallery_view;
#[path = "gui/pages.rs"]
mod pages;
#[path = "gui/state.rs"]
mod state;
#[path = "gui/window.rs"]
mod window;

pub use encode::{encode_rgb24_to_jpeg, save_rgb24_image_file};
pub use window::launch_gui;
