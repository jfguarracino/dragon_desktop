//! BesOS Hardware & Acceleration Dashboard (`bes-hardware`).
//!
//! Non-invasive hardware diagnostics, PC/Mac platform identification (Intel, AMD, Apple Silicon),
//! PCI GPU/network/audio driver bindings, ZRAM telemetry, and workstation acceleration checks
//! (Mesa OpenGL/Vulkan, PipeWire Pro-Audio/VA-API/VDPAU, OpenBLAS/OpenCL/CUDA).

#[path = "hardware/probe.rs"]
mod probe;
#[path = "hardware/report.rs"]
mod report;
#[path = "hardware/ui.rs"]
mod ui;

use dragon_ui::gtk_sys::is_gui_available;
use clap::Parser;

use report::{generate_hardware_report, print_dashboard_report};
use ui::launch_gui;

#[derive(Parser, Debug)]
#[command(
    name = "bes-hardware",
    author = "BesOS Project",
    version = "0.1.0",
    about = "BesOS Hardware Diagnostics & Workstation Acceleration Manager"
)]
struct Cli {
    /// Run diagnostic checks and print formatted terminal report
    #[arg(short, long)]
    check: bool,

    /// Filter output to show only proprietary hardware and driver recommendations
    #[arg(short, long)]
    proprietary: bool,

    /// Output full diagnostic report serialized to machine-readable JSON format
    #[arg(short, long)]
    json: bool,

    /// Force headless CLI mode even if a graphical display server is present
    #[arg(long)]
    cli: bool,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let report = generate_hardware_report();

    if cli.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    if cli.proprietary {
        println!("================================================================================");
        println!("               BesOS Proprietary Hardware & Driver Assessment                   ");
        println!("================================================================================");
        if report.proprietary_notes.is_empty() {
            println!("  [✓] No proprietary hardware conflicts found. All active controllers operate via open drivers.");
        } else {
            for note in &report.proprietary_notes {
                println!("  • {}", note);
            }
        }
        println!("================================================================================");
        return Ok(());
    }

    if cli.check {
        print_dashboard_report(&report);
        return Ok(());
    }

    if !cli.cli && is_gui_available() {
        launch_gui(report);
    } else {
        print_dashboard_report(&report);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::probe::{
        detect_mesa_opengl_stack, detect_video_accel_drivers, inspect_processor,
    };

    #[test]
    fn test_desktop_processor_inspection() {
        let p = inspect_processor();
        assert!(!p.vendor.is_empty());
        assert!(!p.model_name.is_empty());
        assert!(!p.platform_type.is_empty());
        assert!(matches!(
            p.vendor_family.as_str(),
            "intel" | "amd" | "apple" | "generic"
        ));
    }

    #[test]
    fn test_desktop_2011_opengl_and_video_accel_detection() {
        let tmp = std::env::temp_dir().join(format!(
            "bes_hw_gui_2011_test_{}",
            std::process::id()
        ));
        let dri = tmp.join("usr/lib/x86_64-linux-gnu/dri");
        let vdpau = tmp.join("usr/lib/x86_64-linux-gnu/vdpau");
        let glvnd = tmp.join("usr/share/glvnd/egl_vendor.d");
        let libdir = tmp.join("usr/lib/x86_64-linux-gnu");
        fs::create_dir_all(&dri).unwrap();
        fs::create_dir_all(&vdpau).unwrap();
        fs::create_dir_all(&glvnd).unwrap();

        for name in [
            "crocus_dri.so",
            "iris_dri.so",
            "r600_dri.so",
            "radeonsi_dri.so",
            "nouveau_dri.so",
            "i965_drv_video.so",
            "iHD_drv_video.so",
            "r600_drv_video.so",
        ] {
            fs::write(dri.join(name), b"").unwrap();
        }
        fs::write(vdpau.join("libvdpau_r600.so"), b"").unwrap();
        fs::write(glvnd.join("50_mesa.json"), b"{}").unwrap();
        fs::write(libdir.join("libEGL_mesa.so.0"), b"").unwrap();

        let (gl_drivers, egl_ok) = detect_mesa_opengl_stack(&tmp);
        assert!(egl_ok);
        assert!(gl_drivers.contains(&"crocus"));
        assert!(gl_drivers.contains(&"r600"));
        assert!(gl_drivers.contains(&"radeonsi"));

        let (va_drivers, vdpau_drivers) = detect_video_accel_drivers(&tmp);
        assert!(va_drivers.contains(&"i965"));
        assert!(va_drivers.contains(&"iHD"));
        assert!(va_drivers.contains(&"r600"));
        assert!(vdpau_drivers.contains(&"r600"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
