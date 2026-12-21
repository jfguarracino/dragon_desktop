//! Pure parsers for `pactl -f json`, `wpctl`, `amixer`, `/proc/asound/cards`, and WAV chime synthesis.

use serde_json::Value;

use super::config::{
    AudioCard, AudioConnectionKind, AudioDevice, AudioPort, CardProfile, DEFAULT_INIT_VOLUME,
    VOLUME_OVERDRIVE_MAX, VOLUME_SAFE_MAX,
};

/// Parses a PulseAudio/PipeWire percentage string like `"75%"` or `"100%"` into `u32`.
pub fn parse_percent_str(raw: &str) -> Option<u32> {
    let digits: String = raw
        .trim()
        .trim_end_matches('%')
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    (!digits.is_empty()).then(|| digits.parse::<u32>().ok()).flatten()
}

/// Classifies an audio sink/source as Built-in, Plugged-in (3.5mm / USB / HDMI),
/// Wireless (Bluetooth), or Virtual based on PipeWire/Pulse metadata & active port.
pub fn classify_connection_kind(
    name: &str,
    description: &str,
    bus: &str,
    active_port: Option<&str>,
) -> AudioConnectionKind {
    let n = name.to_ascii_lowercase();
    let d = description.to_ascii_lowercase();
    let b = bus.to_ascii_lowercase();
    let p = active_port.unwrap_or("").to_ascii_lowercase();

    if b == "bluetooth" || n.contains("bluez") || d.contains("bluetooth") {
        return AudioConnectionKind::Bluetooth;
    }
    if n.contains("auto_null") || d.contains("dummy output") || d.contains("null output") {
        return AudioConnectionKind::Virtual;
    }
    if b == "usb" || n.contains(".usb-") || d.contains("usb") {
        return AudioConnectionKind::Usb;
    }
    if p.contains("hdmi")
        || p.contains("displayport")
        || n.contains("hdmi")
        || d.contains("hdmi")
        || d.contains("displayport")
    {
        return AudioConnectionKind::Hdmi;
    }
    const JACK_TOKENS: &[&str] = &[
        "headphone",
        "headset",
        "lineout",
        "line-out",
        "linein",
        "line-in",
        "front-mic",
        "rear-mic",
        "external-mic",
    ];
    if JACK_TOKENS.iter().any(|tok| p.contains(tok)) {
        return AudioConnectionKind::Jack35mm;
    }
    AudioConnectionKind::BuiltIn
}

/// Extracts average volume percentage across channels from a `pactl -f json` `volume` map.
pub fn extract_pactl_volume_pct(vol_val: &Value) -> u32 {
    if let Some(obj) = vol_val.as_object() {
        let mut sum: u32 = 0;
        let mut count: u32 = 0;
        for ch in obj.values() {
            if let Some(p) = ch
                .get("value_percent")
                .and_then(Value::as_str)
                .and_then(parse_percent_str)
            {
                sum = sum.saturating_add(p);
                count += 1;
            }
        }
        if let Some(avg) = (sum + count / 2).checked_div(count) {
            return avg.min(VOLUME_OVERDRIVE_MAX);
        }
    }
    DEFAULT_INIT_VOLUME
}

/// Parses `pactl -f json list sinks` or `pactl -f json list sources` output.
pub fn parse_pactl_devices_json(
    json_str: &str,
    default_name: &str,
    is_input: bool,
) -> Vec<AudioDevice> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json_str) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if name.is_empty() {
            continue;
        }
        // Skip monitor loopback sources in the microphone input list
        if is_input {
            let is_monitor = name.ends_with(".monitor")
                || item
                    .get("monitor_source")
                    .and_then(Value::as_str)
                    .is_some_and(|m| !m.is_empty())
                || item
                    .get("properties")
                    .and_then(|p| p.get("device.class"))
                    .and_then(Value::as_str)
                    == Some("monitor");
            if is_monitor {
                continue;
            }
        }

        let id = item
            .get("index")
            .and_then(Value::as_u64)
            .map(|i| i.to_string())
            .unwrap_or_else(|| name.clone());
        let description = item
            .get("description")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(&name)
            .to_string();
        let mute = item.get("mute").and_then(Value::as_bool).unwrap_or(false);
        let volume_pct = item
            .get("volume")
            .map(extract_pactl_volume_pct)
            .unwrap_or(DEFAULT_INIT_VOLUME);
        let active_port = item
            .get("active_port")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(String::from);

        let mut ports = Vec::new();
        if let Some(arr) = item.get("ports").and_then(Value::as_array) {
            for p in arr {
                let pname = p.get("name").and_then(Value::as_str).unwrap_or("");
                if pname.is_empty() {
                    continue;
                }
                let pdesc = p
                    .get("description")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(pname);
                let avail_s = p
                    .get("availability")
                    .and_then(Value::as_str)
                    .unwrap_or("availability unknown");
                ports.push(AudioPort {
                    name: pname.to_string(),
                    description: pdesc.to_string(),
                    available: !avail_s.eq_ignore_ascii_case("not available"),
                });
            }
        }

        let props = item.get("properties");
        let bus = props
            .and_then(|p| p.get("device.bus"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let alsa_card = props
            .and_then(|p| p.get("alsa.card"))
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<u32>().ok());
        let connection = classify_connection_kind(&name, &description, bus, active_port.as_deref());

        out.push(AudioDevice {
            id,
            is_default: !default_name.is_empty() && name == default_name,
            name,
            description,
            volume_pct,
            muted: mute,
            connection,
            ports,
            active_port,
            alsa_card,
        });
    }

    if !out.is_empty() && !out.iter().any(|d| d.is_default) {
        out[0].is_default = true;
    }
    out
}

/// Parses `pactl -f json list cards` output into hardware `AudioCard` entries with profiles.
pub fn parse_pactl_cards_json(json_str: &str) -> Vec<AudioCard> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json_str) else {
        return Vec::new();
    };
    let mut cards = Vec::new();
    for item in items {
        let index = item.get("index").and_then(Value::as_u64).unwrap_or(0) as u32;
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if name.is_empty() {
            continue;
        }
        let props = item.get("properties");
        let description = props
            .and_then(|p| p.get("device.description"))
            .or_else(|| props.and_then(|p| p.get("alsa.card_name")))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(&name)
            .to_string();
        let bus = props
            .and_then(|p| p.get("device.bus"))
            .and_then(Value::as_str)
            .unwrap_or("system")
            .to_string();
        let driver = props
            .and_then(|p| p.get("alsa.driver_name"))
            .or_else(|| item.get("driver"))
            .and_then(Value::as_str)
            .unwrap_or("pipewire")
            .to_string();
        let active_profile = item
            .get("active_profile")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        let mut profiles = Vec::new();
        if let Some(prof_obj) = item.get("profiles").and_then(Value::as_object) {
            for (pname, pval) in prof_obj {
                let pdesc = pval
                    .get("description")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(pname);
                let available = pval.get("available").and_then(Value::as_bool).unwrap_or(true);
                profiles.push(CardProfile {
                    name: pname.clone(),
                    description: pdesc.to_string(),
                    available,
                });
            }
        }
        profiles.sort_by(|a, b| {
            (b.name == active_profile)
                .cmp(&(a.name == active_profile))
                .then_with(|| b.available.cmp(&a.available))
                .then_with(|| a.description.cmp(&b.description))
        });

        cards.push(AudioCard {
            index,
            name,
            description,
            bus,
            driver,
            active_profile,
            profiles,
        });
    }
    cards
}

/// Parses `wpctl get-volume @DEFAULT_AUDIO_SINK@` output (e.g. `"Volume: 0.75"` or `"Volume: 0.40 [MUTED]"`).
pub fn parse_wpctl_volume(output: &str) -> Option<(u32, bool)> {
    let rest = output.lines().next()?.trim().strip_prefix("Volume:")?.trim();
    let muted = rest.contains("[MUTED]");
    let val: f32 = rest.split_whitespace().next()?.parse().ok()?;
    let pct = (val * 100.0).round().clamp(0.0, VOLUME_OVERDRIVE_MAX as f32) as u32;
    Some((pct, muted))
}

/// Parses `amixer sget Master` output for `(volume_pct, muted)`.
pub fn parse_amixer_sget(output: &str) -> Option<(u32, bool)> {
    let mut found_pct: Option<u32> = None;
    let mut any_on = false;
    let mut saw_switch = false;
    for line in output.lines() {
        let Some(start) = line.find('[') else { continue };
        for seg in line[start..].split('[') {
            let Some(end) = seg.find(']') else { continue };
            let token = seg[..end].trim();
            if token.ends_with('%') && found_pct.is_none() {
                if let Some(p) = parse_percent_str(token) {
                    found_pct = Some(p.min(VOLUME_SAFE_MAX));
                }
            } else if token.eq_ignore_ascii_case("on") {
                saw_switch = true;
                any_on = true;
            } else if token.eq_ignore_ascii_case("off") {
                saw_switch = true;
            }
        }
    }
    found_pct.map(|p| (p, saw_switch && !any_on))
}

/// Parses `/proc/asound/cards` lines into `(card_index, card_label)` pairs.
pub fn parse_proc_asound_cards(contents: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for line in contents.lines() {
        if let Some((num_s, rest)) = line.trim_start().split_once('[') {
            if let Ok(idx) = num_s.trim().parse::<u32>() {
                let label = rest
                    .split_once("]:")
                    .map(|(_, rhs)| rhs.trim())
                    .unwrap_or(rest.trim())
                    .to_string();
                out.push((idx, label));
            }
        }
    }
    out
}

/// Synthesizes a brief, soft stereo PCM WAV chime (440 Hz -> 554.37 Hz, 0.32s, 48 kHz, 16-bit).
pub fn build_test_chime_wav() -> Vec<u8> {
    let sample_rate: u32 = 48_000;
    let channels: u16 = 2;
    let bits_per_sample: u16 = 16;
    let total_samples: usize = (sample_rate as usize * 32) / 100;
    let data_bytes = (total_samples * channels as usize * 2) as u32;
    let riff_size = 36 + data_bytes;

    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    let byte_rate = sample_rate * channels as u32 * (bits_per_sample as u32 / 8);
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    let block_align = channels * (bits_per_sample / 8);
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&bits_per_sample.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    let half = total_samples / 2;
    for i in 0..total_samples {
        let t = i as f64 / sample_rate as f64;
        let (freq, local_i, local_n) = if i < half {
            (440.0, i, half)
        } else {
            (554.365, i - half, total_samples - half)
        };
        let phase_env = (std::f64::consts::PI * local_i as f64 / local_n as f64).sin();
        let sample = (0.22 * phase_env * (2.0 * std::f64::consts::PI * freq * t).sin() * 32767.0)
            as i16;
        let le = sample.to_le_bytes();
        wav.extend_from_slice(&le);
        wav.extend_from_slice(&le);
    }
    wav
}
