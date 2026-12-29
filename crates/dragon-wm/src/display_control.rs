//! Live Multi-Monitor Display Discovery & Reconfiguration Engine (`display_control.rs`).
//!
//! Runs inside Weston (`libbesos-wm.so`) using binary-verified `libweston-13.so.0`
//! and `weston_drm_output_api_v1` ABIs to enumerate heads/outputs and execute live
//! resolution, refresh rate, rotation, scale, enable/disable, and layout plans.

mod apply;
mod snapshot;
mod state;

pub use apply::apply_saved_display_plan;
pub use snapshot::{publish_live_displays, register_compositor};

#[cfg(test)]
mod tests {
    use super::snapshot::{
        classify_hotplug_heads, compute_compositor_positions, select_best_mode_index,
        select_default_primary_name,
    };
    use dragon_common::display_ipc::LiveDisplayMode;

    #[test]
    fn test_select_best_mode_index_picks_closest_refresh_for_resolution() {
        let modes = vec![
            LiveDisplayMode {
                width: 1920,
                height: 1080,
                refresh_mhz: 50000,
            },
            LiveDisplayMode {
                width: 1920,
                height: 1080,
                refresh_mhz: 59940,
            },
            LiveDisplayMode {
                width: 1920,
                height: 1080,
                refresh_mhz: 74973,
            },
            LiveDisplayMode {
                width: 1280,
                height: 800,
                refresh_mhz: 59970,
            },
        ];
        assert_eq!(select_best_mode_index(&modes, 1920, 1080, 60), Some(1));
        assert_eq!(select_best_mode_index(&modes, 1920, 1080, 75), Some(2));
        assert_eq!(select_best_mode_index(&modes, 1280, 800, 60), Some(3));
        assert_eq!(select_best_mode_index(&modes, 3840, 2160, 60), None);
    }

    #[test]
    fn test_compute_compositor_positions_expanded_mirrored_and_primary() {
        let dims = vec![
            ("eDP-1".to_string(), 1366, 768),
            ("HDMI-A-1".to_string(), 1920, 1080),
        ];
        assert_eq!(
            compute_compositor_positions("expanded", "eDP-1", &dims),
            vec![
                ("eDP-1".to_string(), 0, 0),
                ("HDMI-A-1".to_string(), 1366, 0)
            ]
        );
        assert_eq!(
            compute_compositor_positions("expanded", "HDMI-A-1", &dims),
            vec![
                ("HDMI-A-1".to_string(), 0, 0),
                ("eDP-1".to_string(), 1920, 0)
            ]
        );
        assert_eq!(
            compute_compositor_positions("mirrored", "eDP-1", &dims),
            vec![("eDP-1".to_string(), 0, 0), ("HDMI-A-1".to_string(), 0, 0)]
        );
    }

    #[test]
    fn test_classify_hotplug_heads_auto_enables_newly_plugged_without_fighting_user_disable() {
        let prev = vec!["LVDS-1".to_string()];
        let after_plug = vec![
            ("LVDS-1".to_string(), true, true),
            ("VGA-1".to_string(), true, false),
        ];
        let (to_en, changed) = classify_hotplug_heads(&prev, &after_plug);
        assert_eq!(to_en, vec!["VGA-1".to_string()]);
        assert!(changed);

        // User intentionally disables VGA-1 while it remains connected -> do NOT re-enable
        let seen = vec!["LVDS-1".to_string(), "VGA-1".to_string()];
        let (to_en2, changed2) = classify_hotplug_heads(&seen, &after_plug);
        assert!(to_en2.is_empty());
        assert!(!changed2);

        // Unplug VGA-1 -> topology_changed so surviving layout resets cleanly
        let after_unplug = vec![
            ("LVDS-1".to_string(), true, true),
            ("VGA-1".to_string(), false, false),
        ];
        let (to_en3, changed3) = classify_hotplug_heads(&seen, &after_unplug);
        assert!(to_en3.is_empty());
        assert!(changed3);

        assert_eq!(
            select_default_primary_name(&["HDMI-A-1".to_string(), "LVDS-1".to_string()]),
            "LVDS-1"
        );
        assert_eq!(
            select_default_primary_name(&["HDMI-A-1".to_string(), "VGA-1".to_string()]),
            "HDMI-A-1"
        );
    }
}
