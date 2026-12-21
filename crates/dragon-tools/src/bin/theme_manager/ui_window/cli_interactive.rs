//! Non-graphical CLI summary fallback for Appearance & Display Settings.

use dragon_ui::system_status::load_active_background;
use dragon_ui::theme_model::ComponentType;

use crate::config::load_active_theme;
use crate::display::detect_system_displays;

pub(crate) fn run_cli_interactive() -> anyhow::Result<()> {
    let active = load_active_theme();
    println!("=== BesOS Appearance & Display Settings (Command-Line Mode) ===");
    println!("Active Theme: {} (ID: {})", active.name, active.id);
    println!("Theme Components:");
    println!(
        "  • Windows:  {} (RGB: {:?})",
        active.window_color,
        active.get_component_color(ComponentType::Window)
    );
    println!(
        "  • Taskbar:  {} (RGB: {:?})",
        active.taskbar_color,
        active.get_component_color(ComponentType::Taskbar)
    );
    println!(
        "  • Menu:     {} (RGB: {:?})",
        active.menu_color,
        active.get_component_color(ComponentType::Menu)
    );
    println!(
        "  • Terminal: {} (RGB: {:?}) [100% Solid Opaque]",
        active.terminal_color,
        active.get_component_color(ComponentType::Terminal)
    );
    println!(
        "  • Accent:   {} (RGB: {:?})",
        active.taskbar_accent,
        active.get_component_color(ComponentType::Accent)
    );
    let bg = load_active_background();
    println!("  • Background: {} ({})", bg.wallpaper, bg.color);

    let disp_config = detect_system_displays();
    let connected_count = disp_config.displays.iter().filter(|d| d.connected).count();
    println!("\nDisplay Layout:");
    println!("  • Connected: {connected_count} display(s)");
    println!("  • Layout Mode: {}", disp_config.mode.display_name());
    println!("  • Primary:   {}", disp_config.primary);
    for d in &disp_config.displays {
        let prim = if d.is_primary { " [Primary]" } else { "" };
        let act = if d.enabled { "Active" } else { "Disabled" };
        let model = if d.make_model.is_empty() {
            String::new()
        } else {
            format!(" ({})", d.make_model)
        };
        println!(
            "    - {}{}: {}x{} @ {}Hz, {:.0}% scale, {} [{}]{}",
            d.name,
            model,
            d.resolution.0,
            d.resolution.1,
            d.refresh_rate,
            d.scale * 100.0,
            d.rotation.display_name(),
            act,
            prim
        );
    }
    println!("\nUse --appearance, --display-settings, or --help for available options.");
    Ok(())
}
