//! BesOS Camera & Image Browser (`bes-camera`).
//!
//! Native Rust webcam photo/video recorder and image file browser:
//! - Direct V4L2 + `libv4l2` support for built-in (UVC / Intel IPU3 & IPU6 MIPI / IVSC)
//!   and plugged-in USB webcams, live viewfinder, resolution switching, and hardware
//!   image controls (Brightness, Contrast, Saturation, Sharpness, Exposure, White Balance).
//! - Photo capture (`.png`/`.jpg`) and zero-dependency MJPEG `.avi` video recording.
//! - Integrated Image & Gallery Browser for viewing, zooming, rotating, searching,
//!   trashing, or setting image files as desktop wallpaper.

#[path = "camera/avi.rs"]
mod avi;
#[path = "camera/gallery.rs"]
mod gallery;
#[path = "camera/gui.rs"]
mod gui;
#[path = "camera/mipi.rs"]
mod mipi;
#[path = "camera/v4l2.rs"]
mod v4l2;
#[path = "camera/vm_bridge.rs"]
mod vm_bridge;

#[cfg(test)]
#[path = "camera/tests.rs"]
mod tests;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use clap::Parser;

use dragon_ui::gtk_sys::is_gui_available;

use crate::avi::MjpegAviWriter;
use crate::gui::{encode_rgb24_to_jpeg, launch_gui, save_rgb24_image_file};
use crate::v4l2::{
    audit_camera_drivers, capture_single_frame, diagnose_no_camera_hint, enumerate_cameras,
    fourcc_to_string, parse_fourcc, set_device_control, CameraStream,
};

#[derive(Parser, Debug)]
#[command(
    name = "bes-camera",
    author = "BesOS Project",
    version = "0.1.0",
    about = "BesOS Camera — Photo/Video Recorder, Video Player & Gallery"
)]
struct Cli {
    /// Optional image, video, or directory path to open directly in Gallery mode
    path: Option<PathBuf>,

    /// Open directly on the Gallery tab
    #[arg(long)]
    browse: bool,

    /// List detected built-in & plugged-in cameras, resolutions, and V4L2 controls
    #[arg(short, long)]
    status: bool,

    /// Camera device node to use for CLI actions (default: first capture camera)
    #[arg(long)]
    device: Option<String>,

    /// Optional V4L2 FourCC pixel format override for CLI capture (e.g. YUYV, MJPG, NV12)
    #[arg(long)]
    format: Option<String>,

    /// Capture a single photo headlessly to OUTPUT (.png or .jpg)
    #[arg(long)]
    capture: Option<PathBuf>,

    /// Record a video headlessly to OUTPUT (.avi)
    #[arg(long)]
    record: Option<PathBuf>,

    /// Duration in seconds for --record (default: 3)
    #[arg(long, default_value_t = 3)]
    duration: u64,

    /// Set a V4L2 hardware control by name (e.g. --set-control brightness=150)
    #[arg(long)]
    set_control: Option<String>,

    /// Inspect webcam kernel drivers, V4L2/MIPI Media Controller stack, and Intel IPU/IVSC firmware
    #[arg(long)]
    check_drivers: bool,

    /// Stream a built-in MIPI/IPU6 camera into a v4l2loopback device (YUYV) for web browsers & apps
    #[arg(long)]
    bridge_v4l2: bool,

    /// Target v4l2loopback device for --bridge-v4l2 (auto-detects loopback device if omitted)
    #[arg(long)]
    bridge_device: Option<String>,

    /// Optional duration in seconds for --bridge-v4l2 (0 = run continuously until stopped)
    #[arg(long, default_value_t = 0)]
    bridge_duration: u64,

    /// Host-side QEMU VirtIO-Serial webcam bridge daemon targeting UNIX socket
    #[arg(long)]
    host_vm_bridge: Option<String>,

    /// Stream a deterministic BesOS color-bar test camera over --host-vm-bridge (for VM E2E tests)
    #[arg(long)]
    host_vm_test_pattern: bool,

    /// Force headless CLI status output even if GUI is available
    #[arg(long)]
    cli: bool,
}

fn print_camera_status() {
    let cams = enumerate_cameras();
    println!("BesOS Camera Status");
    println!("  Detected Cameras: {}", cams.len());
    if cams.is_empty() {
        println!("  (no capture cameras currently attached)");
        println!("  Hint: {}", diagnose_no_camera_hint());
        return;
    }
    for cam in &cams {
        let res_list: Vec<String> = cam.resolutions.iter().take(6).map(|r| r.label()).collect();
        let fmt_list: Vec<String> = cam.native_formats.iter().map(|&f| fourcc_to_string(f)).collect();
        println!(
            "\n  {} ({})",
            cam.display_label(),
            cam.path
        );
        println!("    Driver:      {}  |  Bus: {}", cam.driver, cam.bus_info);
        if !fmt_list.is_empty() {
            println!("    Formats:     {}", fmt_list.join(", "));
        }
        println!("    Resolutions: {}", res_list.join(", "));
        if !cam.controls.is_empty() {
            let ctrls: Vec<String> = cam
                .controls
                .iter()
                .map(|c| format!("{}={} [{}..{}]", c.name, c.value, c.min, c.max))
                .collect();
            println!("    Controls:    {}", ctrls.join(", "));
        }
    }
}

fn print_driver_audit() {
    let a = audit_camera_drivers();
    println!("BesOS Camera Driver & Firmware Audit");
    println!(
        "  libv4l2 Conversion:     {}",
        if a.has_libv4l2 { "installed" } else { "missing" }
    );
    println!(
        "  PipeWire V4L2 Plugin:   {}",
        if a.has_spa_v4l2 { "installed" } else { "missing" }
    );
    println!(
        "  PipeWire libcamera:     {}",
        if a.has_spa_libcamera { "installed" } else { "optional (MIPI)" }
    );
    println!(
        "  Proprietary Firmware:   {}",
        if a.firmware_present.is_empty() {
            "none staged".to_string()
        } else {
            a.firmware_present.join(", ")
        }
    );
    println!(
        "  Loaded Kernel Drivers:  {}",
        if a.loaded_modules.is_empty() {
            "none loaded".to_string()
        } else {
            a.loaded_modules.join(", ")
        }
    );
    println!(
        "  Native MIPI SoftISP:    enabled ({} pipeline(s) discovered)",
        a.mipi_pipelines.len()
    );
    for mp in &a.mipi_pipelines {
        println!("    - {}", mp);
    }
    if let Some(ref hv) = a.hypervisor {
        println!("  Virtualization Host:    {}", hv);
    }
    println!(
        "  VM Webcam Bridge:       {}",
        a.vm_bridge_port
            .as_deref()
            .unwrap_or("not attached (bare metal or --no-webcam)")
    );
    println!("  Video4Linux Nodes ({}):", a.video_nodes.len());
    if a.video_nodes.is_empty() {
        println!("    (no /dev/video* nodes attached)");
    } else {
        for n in &a.video_nodes {
            println!("    - {}", n);
        }
    }
}

fn main() {
    let cli = Cli::parse();

    if let Some(ref sock_path) = cli.host_vm_bridge {
        if let Err(e) = vm_bridge::run_host_vm_bridge(sock_path, cli.host_vm_test_pattern) {
            eprintln!("VM webcam bridge error: {}", e);
            std::process::exit(1);
        }
        return;
    }

    if cli.check_drivers {
        print_driver_audit();
        return;
    }

    if cli.bridge_v4l2 {
        let cams = enumerate_cameras();
        let target = cli
            .device
            .as_deref()
            .and_then(|p| cams.iter().find(|c| c.path == p))
            .or_else(|| cams.iter().find(|c| mipi::is_mipi_device_path(&c.path)));
        let Some(cam) = target else {
            eprintln!("No built-in MIPI/IPU6 Media Controller camera detected to bridge.");
            std::process::exit(1);
        };
        let loopback = cli
            .bridge_device
            .clone()
            .or_else(mipi::find_v4l2loopback_device);
        let Some(loopback_dev) = loopback else {
            eprintln!(
                "No v4l2loopback device found. Load with: sudo modprobe v4l2loopback exclusive_caps=1 card_label=\"BesOS MIPI Camera\""
            );
            std::process::exit(1);
        };
        let res = cam.preferred_resolution();
        println!(
            "Bridging {} ({}) -> {} ({} YUYV)...",
            cam.name,
            cam.path,
            loopback_dev,
            res.label()
        );
        match mipi::run_v4l2_loopback_bridge(&cam.path, &loopback_dev, res, cli.bridge_duration) {
            Ok(frames) => {
                println!("Bridge stopped cleanly after streaming {} frames.", frames);
            }
            Err(e) => {
                eprintln!("MIPI V4L2 bridge error: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }

    if let Some(ref kv) = cli.set_control {
        let cams = enumerate_cameras();
        let target = cli
            .device
            .as_deref()
            .and_then(|p| cams.iter().find(|c| c.path == p))
            .or_else(|| cams.first());
        let Some(cam) = target else {
            eprintln!("No capture camera detected.");
            std::process::exit(1);
        };
        let Some((k, v_str)) = kv.split_once('=') else {
            eprintln!("Expected NAME=VALUE for --set-control (e.g. brightness=150)");
            std::process::exit(1);
        };
        let Ok(val) = v_str.trim().parse::<i32>() else {
            eprintln!("Invalid integer control value: {}", v_str);
            std::process::exit(1);
        };
        let needle = k.trim().to_ascii_lowercase();
        if let Some(ctrl) = cam
            .controls
            .iter()
            .find(|c| c.name.to_ascii_lowercase().contains(&needle))
        {
            if set_device_control(&cam.path, ctrl.id, val.clamp(ctrl.min, ctrl.max)) {
                println!("Set {} = {} on {}", ctrl.name, val, cam.path);
            } else {
                eprintln!("Failed to set {} on {}", ctrl.name, cam.path);
                std::process::exit(1);
            }
        } else {
            eprintln!("Control '{}' not found on {}", k, cam.path);
            std::process::exit(1);
        }
        return;
    }

    if let Some(ref out_path) = cli.capture {
        let cams = enumerate_cameras();
        let target = cli
            .device
            .as_deref()
            .and_then(|p| cams.iter().find(|c| c.path == p))
            .or_else(|| cams.first());
        let Some(cam) = target else {
            eprintln!("No capture camera detected.");
            std::process::exit(1);
        };
        let pref_fmt = cli.format.as_deref().and_then(parse_fourcc);
        match capture_single_frame(&cam.path, cam.preferred_resolution(), pref_fmt, 4000) {
            Ok(frame) => {
                if let Err(e) = save_rgb24_image_file(&frame.rgb24, frame.width, frame.height, out_path)
                {
                    eprintln!("Save failed: {}", e);
                    std::process::exit(1);
                }
                println!(
                    "Captured {}×{} photo to {}",
                    frame.width,
                    frame.height,
                    out_path.display()
                );
            }
            Err(e) => {
                eprintln!("Capture failed: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }

    if let Some(ref out_path) = cli.record {
        let cams = enumerate_cameras();
        let target = cli
            .device
            .as_deref()
            .and_then(|p| cams.iter().find(|c| c.path == p))
            .or_else(|| cams.first());
        let Some(cam) = target else {
            eprintln!("No capture camera detected.");
            std::process::exit(1);
        };
        let res = cam.preferred_resolution();
        let pref_fmt = cli.format.as_deref().and_then(parse_fourcc);
        let mut stream = CameraStream::start(cam.path.clone(), res, pref_fmt, false);
        let mut writer: Option<MjpegAviWriter> = None;
        let mut last_seq = 0u64;
        let start = Instant::now();
        let dur = Duration::from_secs(cli.duration.max(1));

        while start.elapsed() < dur {
            if let Ok(guard) = stream.latest_frame.lock() {
                if let Some(ref f) = *guard {
                    if f.seq != last_seq {
                        last_seq = f.seq;
                        if writer.is_none() {
                            writer = MjpegAviWriter::create(out_path, f.width, f.height).ok();
                        }
                        if let (Some(ref mut w), Some(jpg)) =
                            (&mut writer, encode_rgb24_to_jpeg(&f.rgb24, f.width, f.height, "84"))
                        {
                            let _ = w.write_jpeg_frame(&jpg);
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        stream.stop_and_join();
        if let Some(w) = writer {
            let (dims_w, dims_h) = w.dimensions();
            match w.finalize() {
                Ok((p, frames, secs)) => {
                    println!(
                        "Recorded {}×{} video ({} frames, {:.1}s) to {}",
                        dims_w,
                        dims_h,
                        frames,
                        secs,
                        p.display()
                    );
                }
                Err(e) => {
                    eprintln!("Failed to finalize video: {}", e);
                    std::process::exit(1);
                }
            }
        } else {
            eprintln!("No frames received during recording window.");
            std::process::exit(1);
        }
        return;
    }

    if cli.status || cli.cli {
        print_camera_status();
        return;
    }

    if is_gui_available() {
        launch_gui(cli.browse, cli.path);
    } else {
        print_camera_status();
    }
}
