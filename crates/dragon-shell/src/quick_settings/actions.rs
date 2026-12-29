//! System control actions invoked by the Quick Settings Popover (Wi-Fi, Bluetooth, Night Light,
//! Dark/Glass mode, Volume, Brightness, Settings/Lock/Power).

use dragon_common::brightness::apply_screen_brightness;
use dragon_common::color_temp::{load_startup_color_temp_kelvin, KELVIN_NEUTRAL};
use dragon_common::config::atomic_write_bytes;
use dragon_common::paths::user_config_dir;
use dragon_common::process::spawn_detached;
use dragon_common::window_layout::send_wm_command;
use std::path::Path;

pub const NIGHT_LIGHT_WARM_KELVIN: u32 = 3400;

/// Returns `true` when `redshift.toml` currently resolves to a warm color temperature (`< 6500K`).
pub fn read_night_light_active() -> bool {
    load_startup_color_temp_kelvin() < KELVIN_NEUTRAL
}

fn spawn_first_available(candidates: &[&str], args: &[&str]) {
    for &bin in candidates {
        if !bin.contains('/') || Path::new(bin).exists() {
            unsafe {
                spawn_detached(bin, args, None);
            }
            return;
        }
    }
    if let Some(&last) = candidates.last() {
        unsafe {
            spawn_detached(last, args, None);
        }
    }
}

pub fn disable_wifi_radio() {
    let cmd = "(/usr/local/bin/dragon-network --wifi-off >/dev/null 2>&1) \
               || (/usr/local/bin/bes-network --wifi-off >/dev/null 2>&1) \
               || (nmcli radio wifi off 2>/dev/null; rfkill block wifi 2>/dev/null)";
    unsafe {
        spawn_detached("/bin/sh", &["-c", cmd], None);
    }
}

/// Enables Wi-Fi hardware (full rfkill unblock + ip link up + NetworkManager radio on +
/// `network.toml` sync) and opens Network Settings so the user can scan and join a network.
pub fn enable_wifi_and_open_settings() {
    let cmd = "(/usr/local/bin/dragon-network --wifi-on >/dev/null 2>&1 \
                || /usr/local/bin/bes-network --wifi-on >/dev/null 2>&1 \
                || (rfkill unblock wifi 2>/dev/null; nmcli radio wifi on 2>/dev/null)); \
               if [ -x /usr/local/bin/dragon-network ]; then exec /usr/local/bin/dragon-network; \
               elif [ -x /usr/local/bin/bes-network ]; then exec /usr/local/bin/bes-network; \
               else exec dragon-network; fi";
    unsafe {
        spawn_detached("/bin/sh", &["-c", cmd], None);
    }
}

pub fn toggle_bluetooth_radio(currently_on: bool) {
    let next = !currently_on;
    if let Some(dir) = user_config_dir() {
        let content = format!(
            "enabled = {}\nconnected_devices = 0\n",
            if next { "true" } else { "false" }
        );
        let _ = atomic_write_bytes(&dir.join("bluetooth.toml"), content.as_bytes(), None, false);
    }
    let cmd = if next {
        "rfkill unblock bluetooth 2>/dev/null; bluetoothctl power on >/dev/null 2>&1"
    } else {
        "bluetoothctl power off >/dev/null 2>&1; rfkill block bluetooth 2>/dev/null"
    };
    unsafe {
        spawn_detached("/bin/sh", &["-c", cmd], None);
    }
}

pub fn toggle_night_light(enable: bool) {
    let kelvin = if enable {
        NIGHT_LIGHT_WARM_KELVIN
    } else {
        KELVIN_NEUTRAL
    };
    let _ = send_wm_command(&format!("colortemp {kelvin}"));
    if let Some(dir) = user_config_dir() {
        let content = if enable {
            format!("enabled = true\nmode = \"always\"\ntemperature = {kelvin}\n")
        } else {
            format!("enabled = false\nmode = \"off\"\ntemperature = {KELVIN_NEUTRAL}\n")
        };
        let _ = atomic_write_bytes(&dir.join("redshift.toml"), content.as_bytes(), None, false);
    }
}

pub fn toggle_dark_mode() {
    spawn_first_available(
        &[
            "/usr/local/bin/dragon-appearance",
            "/usr/local/bin/bes-appearance",
            "dragon-appearance",
            "bes-appearance",
        ],
        &["--toggle-mode"],
    );
}

pub fn toggle_glass_mode() {
    spawn_first_available(
        &[
            "/usr/local/bin/dragon-appearance",
            "/usr/local/bin/bes-appearance",
            "dragon-appearance",
            "bes-appearance",
        ],
        &["--toggle-glass"],
    );
}

fn persist_audio_toml(vol_pct: i32, muted: bool) {
    if let Some(dir) = user_config_dir() {
        let content = format!(
            "output_volume = {}\noutput_muted = {}\n",
            vol_pct.clamp(0, 100),
            if muted { "true" } else { "false" }
        );
        let _ = atomic_write_bytes(&dir.join("audio.toml"), content.as_bytes(), None, false);
    }
}

pub fn apply_volume_pct(pct: i32) {
    let clamped = pct.clamp(0, 100);
    persist_audio_toml(clamped, clamped == 0);
    let frac = format!("{:.2}", (clamped as f64) / 100.0);
    let cmd = format!(
        "(wpctl set-mute @DEFAULT_AUDIO_SINK@ 0 2>/dev/null; wpctl set-volume @DEFAULT_AUDIO_SINK@ {frac} 2>/dev/null) \
         || (pactl set-sink-mute @DEFAULT_SINK@ 0 2>/dev/null; pactl set-sink-volume @DEFAULT_SINK@ {clamped}% 2>/dev/null) \
         || amixer -q sset Master {clamped}% unmute 2>/dev/null"
    );
    unsafe {
        spawn_detached("/bin/sh", &["-c", &cmd], None);
    }
}

pub fn toggle_volume_mute(vol_pct: i32, currently_muted: bool) {
    let next_muted = !currently_muted;
    persist_audio_toml(vol_pct, next_muted);
    let cmd = "(/usr/local/bin/dragon-audio --toggle-mute >/dev/null 2>&1) \
               || (/usr/local/bin/bes-audio --toggle-mute >/dev/null 2>&1) \
               || wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle 2>/dev/null \
               || pactl set-sink-mute @DEFAULT_SINK@ toggle 2>/dev/null \
               || amixer -q sset Master toggle 2>/dev/null";
    unsafe {
        spawn_detached("/bin/sh", &["-c", cmd], None);
    }
}

pub fn apply_brightness_pct(pct: i32) -> i32 {
    let info = apply_screen_brightness(pct.clamp(10, 100) as u32);
    info.pct as i32
}

pub fn launch_appearance_settings() {
    spawn_first_available(
        &[
            "/usr/local/bin/dragon-appearance",
            "/usr/local/bin/bes-appearance",
            "dragon-appearance",
            "bes-appearance",
        ],
        &[],
    );
}

pub fn launch_lock_screen() {
    spawn_first_available(
        &[
            "/usr/local/bin/dragon-lock",
            "/usr/local/bin/bes-session-lock",
            "dragon-lock",
            "bes-session-lock",
        ],
        &[],
    );
}

pub fn launch_power_dialog() {
    spawn_first_available(
        &[
            "/usr/local/bin/dragon-power",
            "/usr/local/bin/bes-power",
            "dragon-power",
            "bes-power",
        ],
        &[],
    );
}

pub fn launch_network_applet() {
    spawn_first_available(
        &[
            "/usr/local/bin/dragon-network",
            "/usr/local/bin/bes-network",
            "dragon-network",
            "bes-network",
        ],
        &[],
    );
}

pub fn launch_bluetooth_applet() {
    spawn_first_available(
        &[
            "/usr/local/bin/dragon-bluetooth",
            "/usr/local/bin/bes-bluetooth",
            "dragon-bluetooth",
            "bes-bluetooth",
        ],
        &[],
    );
}

pub fn launch_audio_applet() {
    spawn_first_available(
        &[
            "/usr/local/bin/dragon-audio",
            "/usr/local/bin/bes-audio",
            "dragon-audio",
            "bes-audio",
        ],
        &[],
    );
}
