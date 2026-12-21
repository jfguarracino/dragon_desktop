//! Zero-Dependency Pure-Rust QEMU VirtIO-Serial Host↔Guest Webcam Bridge (`vm_bridge.rs`).
//!
//! Enables BesOS running inside `./iso-builder/run-vm.sh` (QEMU/KVM) to discover and stream
//! the host machine's real live webcam — including built-in Intel IPU6/iVSC MIPI CSI-2 sensors
//! on laptops like the Dell XPS 9315, Ubuntu `v4l2-relayd` / PipeWire / `libcamera` / `icamerasrc`
//! pipelines, and standard USB UVC webcams — over a standard QEMU VirtIO-Serial port
//! (`org.besos.webcam.0`) with zero root/VFIO setup and privacy-safe on-demand capture.

#[path = "vm_bridge/guest.rs"]
mod guest;
#[path = "vm_bridge/host_daemon.rs"]
mod host_daemon;
#[path = "vm_bridge/host_discover.rs"]
mod host_discover;
#[path = "vm_bridge/protocol.rs"]
mod protocol;

pub use guest::{
    enumerate_vm_cameras, find_guest_virtio_webcam_port, last_bridge_diagnostic,
    run_vm_capture_session,
};
pub use host_daemon::run_host_vm_bridge;
#[allow(unused_imports)]
pub use protocol::{
    encode_frame_packet, extract_jpeg_frames_from_stream, is_vm_device_path, parse_probe_response,
    render_test_pattern_rgb24, try_extract_frame_packet, ProbeInfo, FRAME_MAGIC, MAX_FRAME_PAYLOAD,
    STOP_SENTINEL, VIRTIO_PORT_NAME, VM_CAM_PATH_PREFIX,
};
