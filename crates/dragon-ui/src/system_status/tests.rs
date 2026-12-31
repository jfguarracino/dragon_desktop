use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use crate::taskbar_config::TaskbarConfig;
use crate::theme_model::BesTheme;

use super::*;

#[test]
fn test_generate_besos_gtk_css_enforces_dragon_tonal_palette_ghost_controls_and_opt_in_border() {
    let dark = BesTheme::dark();
    let css_dark = generate_besos_gtk_css(&dark);
    assert!(css_dark.contains("background-color: #1A1F26;"));
    assert!(css_dark.contains("border-bottom: none;"));
    assert!(css_dark.contains("border-radius: 999px;"));
    let btn_block = css_dark
        .split("button:not(.titlebutton) {")
        .nth(1)
        .and_then(|s| s.split('}').next())
        .expect("button:not(.titlebutton) rule");
    assert!(btn_block.contains("border-radius: 999px;"));
    assert!(css_dark.contains("border-radius: 10px;"));
    assert!(css_dark.contains("border-radius: 8px;"));
    assert!(css_dark.contains("border-radius: 8px 8px 0 0;"));
    assert!(css_dark.contains("border-radius: 6px;"));
    assert!(css_dark.contains("background-color: #00A896;"));
    assert!(css_dark.contains("border-top-left-radius: 12px;"));
    assert!(css_dark.contains("border-bottom-left-radius: 0px;"));
    assert!(css_dark.contains("notebook > header.top > tabs > tab:checked"));
    assert!(css_dark.contains("border-bottom: 3px solid #00A896;"));
    assert!(css_dark.contains("border: 1px solid #343D4B;"));
    assert!(
        !css_dark.contains("box-shadow: 0 0 0 1px #00A896,"),
        "Active border ring defaults off"
    );
    assert!(!css_dark.contains("#E5484D"), "Close hover uses BesOS teal, not coral/red");
    assert!(!css_dark.contains("#3584e4"));
    assert!(!css_dark.contains("#185fb4"));
    let sw_dark = css_dark
        .split("switch:checked,")
        .nth(1)
        .and_then(|s| s.split('}').next())
        .expect("dark switch:checked rule");
    assert!(sw_dark.contains("background-color: #00A896;"));
    assert!(sw_dark.contains("border: 1px solid #00A896;"));
    assert!(sw_dark.contains("background-image: none;"));

    let dark_bordered = dark.clone().with_active_window_border(true);
    let css_dark_bordered = generate_besos_gtk_css(&dark_bordered);
    assert!(css_dark_bordered.contains("border: 1px solid #00A896;"));
    assert!(css_dark_bordered.contains("box-shadow: 0 0 0 1px #00A896, 0 6px 20px "));
    let dark_backdrop = css_dark_bordered
        .split("decoration:backdrop {")
        .nth(1)
        .expect("dark CSS must emit decoration:backdrop rule");
    assert!(dark_backdrop.contains("border: 1px solid #343D4B;"));

    let rollout_dark = generate_rollout_menu_css(&dark);
    assert!(rollout_dark.contains("background-color: #000000;"));
    assert!(rollout_dark.contains("color: #FFFFFF;"));
    assert!(rollout_dark.contains("window.background.csd.popup,"));
    assert!(rollout_dark.contains("combobox window.popup menuitem"));
    assert!(rollout_dark.contains("popover button:not(.titlebutton)"));
    assert!(rollout_dark.contains("dropdown > popover listview > row"));
    assert!(
        rollout_dark.contains("color: #000000;"),
        "Dark hover over #00A896 uses black text"
    );

    let light = BesTheme::default();
    let css_light = generate_besos_gtk_css(&light);
    assert!(css_light.contains("background-color: #F4F6F9;"));
    assert!(css_light.contains("background-color: #FFFFFF;"));
    assert!(css_light.contains("background-color: #E7ECF2;"));
    assert!(css_light.contains("background-color: #014D4E;"));
    assert!(css_light.contains("border: 1px solid #D4DCE6;"));
    assert!(
        !css_light.contains("box-shadow: 0 0 0 1px #014D4E,"),
        "Active border ring defaults off"
    );
    assert!(css_light.contains("color: #FFFFFF;"));
    assert!(css_light.contains("notebook > header.top > tabs > tab:checked"));
    assert!(css_light.contains("border-bottom: 3px solid #014D4E;"));
    assert!(css_light.contains("box-shadow: none;"));
    assert!(!css_light.contains("#E5484D"), "Close hover uses BesOS teal, not coral/red");
    assert!(!css_light.contains("#3584e4"));
    assert!(!css_light.contains("#185fb4"));
    let sw_light = css_light
        .split("switch:checked,")
        .nth(1)
        .and_then(|s| s.split('}').next())
        .expect("light switch:checked rule");
    assert!(sw_light.contains("background-color: #014D4E;"));
    assert!(sw_light.contains("border: 1px solid #014D4E;"));
    assert!(sw_light.contains("background-image: none;"));

    let light_bordered = light.clone().with_active_window_border(true);
    let css_light_bordered = generate_besos_gtk_css(&light_bordered);
    assert!(css_light_bordered.contains("border: 1px solid #014D4E;"));
    assert!(css_light_bordered.contains("box-shadow: 0 0 0 1px #014D4E, 0 6px 20px "));
    let light_backdrop = css_light_bordered
        .split("decoration:backdrop {")
        .nth(1)
        .expect("light CSS must emit decoration:backdrop rule");
    assert!(light_backdrop.contains("border: 1px solid #D4DCE6;"));

    let rollout_light = generate_rollout_menu_css(&light);
    assert!(rollout_light.contains("background-color: #FFFFFF;"));
    assert!(rollout_light.contains("color: #000000;"));
    assert!(rollout_light.contains("window.background.csd.popup,"));
    assert!(rollout_light.contains("combobox window.popup menuitem"));
    assert!(rollout_light.contains("menu menuitem *"));

    let rollout_gl = generate_rollout_menu_css(&BesTheme::glass_light());
    assert!(rollout_gl.contains("background-color: rgba(255, 255, 255, 0.94);"));
    assert!(rollout_gl.contains("color: #000000;"));
    let rollout_gd = generate_rollout_menu_css(&BesTheme::glass_dark());
    assert!(rollout_gd.contains("background-color: rgba(0, 0, 0, 0.92);"));
    assert!(rollout_gd.contains("color: #FFFFFF;"));
}

fn temp_sys_dir(suffix: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("besos_sys_test_{suffix}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn test_power_status_charging_and_discharging() {
    let root = temp_sys_dir("power");
    let bat = root.join("BAT0");
    let ac = root.join("AC");
    fs::create_dir_all(&bat).unwrap();
    fs::create_dir_all(&ac).unwrap();

    fs::write(bat.join("type"), "Battery\n").unwrap();
    fs::write(bat.join("capacity"), "78\n").unwrap();
    fs::write(bat.join("status"), "Charging\n").unwrap();
    fs::write(ac.join("type"), "Mains\n").unwrap();
    fs::write(ac.join("online"), "1\n").unwrap();

    let status = read_power_status_from(&root);
    assert_eq!(status.battery_percent, Some(78));
    assert_eq!(status.charging, ChargingState::Charging);
    assert!(status.ac_online);
    assert!(status.format_label().contains("78%"));
    assert!(status.format_label().contains("Charging"));

    fs::write(bat.join("status"), "Discharging\n").unwrap();
    fs::write(ac.join("online"), "0\n").unwrap();
    let dis = read_power_status_from(&root);
    assert_eq!(dis.charging, ChargingState::Discharging);
    assert_eq!(dis.format_compact(), "78%");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn test_power_status_ac_only_fallback() {
    let root = temp_sys_dir("power_ac");
    let ac = root.join("AC0");
    fs::create_dir_all(&ac).unwrap();
    fs::write(ac.join("type"), "Mains\n").unwrap();
    fs::write(ac.join("online"), "1\n").unwrap();

    let status = read_power_status_from(&root);
    assert_eq!(status.battery_percent, None);
    assert_eq!(status.charging, ChargingState::AcOnly);
    assert!(status.ac_online);
    assert_eq!(status.format_compact(), "AC");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn test_network_status_wifi_wired_and_offline() {
    let root = temp_sys_dir("net");
    let lo = root.join("lo");
    let eth = root.join("eth0");
    let wlan = root.join("wlan0");
    fs::create_dir_all(&lo).unwrap();
    fs::create_dir_all(&eth).unwrap();
    fs::create_dir_all(wlan.join("wireless")).unwrap();

    fs::write(lo.join("operstate"), "unknown\n").unwrap();
    fs::write(eth.join("operstate"), "down\n").unwrap();
    fs::write(eth.join("carrier"), "0\n").unwrap();
    fs::write(wlan.join("operstate"), "down\n").unwrap();
    fs::write(wlan.join("carrier"), "0\n").unwrap();

    let offline = read_network_status_from(&root, None);
    assert_eq!(offline.kind, NetworkKind::Offline);
    assert_eq!(offline.format_label(), "Offline");

    fs::write(eth.join("operstate"), "up\n").unwrap();
    fs::write(eth.join("carrier"), "1\n").unwrap();
    let wired = read_network_status_from(&root, None);
    assert_eq!(wired.kind, NetworkKind::Wired);
    assert_eq!(wired.format_label(), "LAN");

    let wproc = root.join("wireless_proc");
    fs::write(
        &wproc,
        "Inter-| sta-|   Quality\n wlan0: 0000   56.  -54.  -256\n",
    )
    .unwrap();
    fs::write(wlan.join("operstate"), "up\n").unwrap();
    let wifi = read_network_status_from(&root, Some(&wproc));
    assert_eq!(wifi.kind, NetworkKind::Wifi);
    assert_eq!(wifi.signal_pct, Some(80));
    assert_eq!(wifi.format_label(), "Wi-Fi 80%");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn test_weston_ini_keeps_dark_background_independent_of_light_theme() {
    let sample = "[shell]\nbackground-color=0xff424952\nbackground-image=/usr/share/backgrounds/besos/besos-wallpaper-dark.svg\npanel-position=bottom\npanel-color=0xf0363c44\n\n[launcher]\nicon=/usr/share/icons/besos/besos-logo-dark.svg\n";
    let light = BesTheme::default();
    let taskbar = TaskbarConfig::default();
    let bg = DesktopBackground::default();

    let rewritten = rewrite_weston_ini_with_background(sample, &light, &taskbar, &bg);
    assert!(rewritten.contains("background-color=0xff424952"));
    assert!(rewritten
        .contains("background-image=/usr/share/backgrounds/besos/besos-wallpaper-dark.svg"));
    assert!(rewritten.contains("panel-color=0xf0e7ecf2"));
    assert!(rewritten.contains("besos-logo-light.svg"));
}

#[test]
fn test_maximized_gtk_css_zeros_corners_across_window_decoration_and_titlebar() {
    for preset in [BesTheme::default(), BesTheme::dark()] {
        let css = generate_besos_gtk_css(&preset);
        // Regression guard: broken descendant selectors match nothing on GTK3/GTK4 windows.
        assert!(!css.contains("window.maximized window.background"));
        assert!(!css.contains("window.maximized .background .titlebar"));
        assert!(css.contains("window.background.maximized,"));
        assert!(css.contains("window.csd.maximized,"));
        assert!(css.contains("window.background.maximized .titlebar,"));
        assert!(css.contains("window.background.maximized .titlebar:backdrop,"));
        assert!(css.contains("window.csd.maximized headerbar,"));
        assert!(css.contains("window.maximized headerbar.titlebar,"));
        assert!(css.contains("window.maximized headerbar.default-decoration,"));
        assert!(css.contains("window.maximized headerbar.titlebar.default-decoration,"));
        assert!(css.contains("border-top-left-radius: 0px;"));
        assert!(css.contains("border-bottom-right-radius: 0px;"));
    }
}

#[test]
fn test_atomic_write_updates_theme_file_stamp_and_weston_session_seed() {
    let root = temp_sys_dir("live_stamp");
    let active_path = root.join("active-theme.toml");
    write_file_atomic(
        &active_path,
        "id = \"besos-light\"\nwindow_color = \"#A3AABE\"\n",
    )
    .unwrap();
    let meta1 = fs::metadata(&active_path).unwrap();
    let s1 = ThemeFileStamp {
        path: active_path.clone(),
        ino: meta1.ino(),
        len: meta1.len(),
        mtime_sec: meta1.mtime(),
        mtime_nsec: meta1.mtime_nsec(),
    };

    write_file_atomic(
        &active_path,
        "id = \"besos-dark\"\nwindow_color = \"#424952\"\n",
    )
    .unwrap();
    let meta2 = fs::metadata(&active_path).unwrap();
    let s2 = ThemeFileStamp {
        path: active_path.clone(),
        ino: meta2.ino(),
        len: meta2.len(),
        mtime_sec: meta2.mtime(),
        mtime_nsec: meta2.mtime_nsec(),
    };
    assert_ne!(s1, s2, "Atomic theme rewrite must change file stamp");

    let template = root.join("sys_weston.ini");
    let user_weston = root.join("home/.config/weston.ini");
    fs::write(
        &template,
        "[shell]\nbackground-color=0xff424952\nbackground-image=/usr/share/backgrounds/besos/besos-wallpaper-dark.svg\npanel-position=bottom\npanel-color=0xf0b4bacb\n\n[launcher]\nicon=/usr/share/icons/besos/besos-logo-light.png\n",
    )
    .unwrap();
    sync_weston_ini_file_for_session(
        &user_weston,
        &template,
        &BesTheme::dark(),
        &TaskbarConfig::default(),
        &DesktopBackground::default(),
    )
    .unwrap();
    let synced = fs::read_to_string(&user_weston).unwrap();
    assert!(synced.contains("panel-color=0xf0222832"));
    assert!(synced.contains("besos-logo-dark.svg"));

    let glass_light = BesTheme::glass_light();
    let glass_dark = BesTheme::glass_dark();
    let css_gl = generate_besos_gtk_css(&glass_light);
    let css_gd = generate_besos_gtk_css(&glass_dark);
    assert!(css_gl.contains("background-color: transparent;"));
    assert!(css_gl.contains("rgba(244, 246, 249, 0.90)"));
    assert!(css_gl.contains("linear-gradient("));
    assert!(css_gl.contains("box-shadow: 0 0 0 1px transparent, 0 6px 20px"));
    assert!(
        css_gl.contains("window.background.csd") && css_gl.contains("border-bottom-left-radius: 12px;")
    );
    assert!(css_gd.contains("background-color: transparent;"));
    assert!(css_gd.contains("rgba(26, 31, 38, 0.90)"));
    assert!(css_gd.contains("linear-gradient("));
    assert!(css_gd.contains("box-shadow: 0 0 0 1px transparent, 0 6px 20px"));
    // Glass window body must have box-shadow: none so no bright horizontal seam splits headerbar from body.
    let gd_win_block = css_gd
        .split("window,\n")
        .nth(1)
        .and_then(|s| s.split('}').next())
        .expect("Glass Dark window block");
    assert!(gd_win_block.contains("box-shadow: none;"));
    assert!(gd_win_block.contains("background-image: none;"));

    // All 4 themes + active_window_border must share identical CSD decoration shadow extents,
    // slot-matched 2-entry box-shadow geometry, transition: none, margin, and 1px border width
    // across both `decoration` and `decoration:backdrop` so focus switches never shake windows.
    for theme in [
        BesTheme::solid_light(),
        BesTheme::solid_dark(),
        BesTheme::glass_light(),
        BesTheme::glass_dark(),
        BesTheme::solid_light().with_active_window_border(true),
        BesTheme::glass_dark().with_active_window_border(true),
    ] {
        let css = generate_besos_gtk_css(&theme);
        let deco = css
            .split("decoration {")
            .nth(1)
            .and_then(|s| s.split('}').next())
            .expect("decoration block");
        let backdrop = css
            .split("decoration:backdrop {")
            .nth(1)
            .and_then(|s| s.split('}').next())
            .expect("decoration:backdrop block");
        for (label, blk) in [("decoration", deco), ("decoration:backdrop", backdrop)] {
            assert!(blk.contains("margin: 10px;"), "{} {} missing constant margin", theme.id, label);
            assert!(blk.contains("border: 1px solid "), "{} {} changed border width", theme.id, label);
            assert!(blk.contains("transition: none;"), "{} {} must override Adwaita transition", theme.id, label);
            assert!(blk.contains("box-shadow: 0 0 0 1px "), "{} {} missing slot-0 ring", theme.id, label);
            assert!(blk.contains(", 0 6px 20px rgba("), "{} {} missing slot-1 shadow", theme.id, label);
        }
        assert!(
            backdrop.contains("box-shadow: 0 0 0 1px transparent, 0 6px 20px rgba("),
            "{} backdrop must keep transparent slot-0 ring",
            theme.id
        );
    }

    let user_weston_glass = root.join("home/.config/weston-glass.ini");
    sync_weston_ini_file_for_session(
        &user_weston_glass,
        &template,
        &glass_dark,
        &TaskbarConfig::default(),
        &DesktopBackground::default(),
    )
    .unwrap();
    let synced_glass = fs::read_to_string(&user_weston_glass).unwrap();
    assert!(synced_glass.contains("panel-color=0xae222832"));

    let _ = fs::remove_dir_all(&root);
}
