//! Unit tests for `besos-wm-hook` ABI layouts, shortcut conflict filtering,
//! workspace navigation, slide easing, window cycling, backlight clamping, and commit gating.

use crate::abi::{
    ACT_CYCLE_IMMEDIATE_NEXT, ACT_CYCLE_IMMEDIATE_PREV, ACT_MINIMIZE_WINDOW,
    ACT_TOGGLE_MAXIMIZE, ACT_TOGGLE_START_MENU, ACT_VOLUME_DOWN, ACT_VOLUME_MIC_MUTE,
    ACT_VOLUME_MUTE, ACT_VOLUME_UP, KEY_BACKSPACE, KEY_BRIGHTNESSDOWN, KEY_BRIGHTNESSUP, KEY_DOWN,
    KEY_ESC, KEY_F1, KEY_F10, KEY_F4, KEY_F9, KEY_LEFT, KEY_M, KEY_RIGHT, KEY_S, KEY_SPACE,
    KEY_TAB, KEY_UP, MODIFIER_ALT, MODIFIER_CTRL, MODIFIER_SHIFT, MODIFIER_SUPER,
};
use crate::*;

#[test]
fn test_abi_struct_sizes_match_libweston_13() {
    assert_eq!(std::mem::size_of::<WestonSize>(), 8);
    assert_eq!(std::mem::size_of::<WestonGeometry>(), 16);
    assert_eq!(std::mem::size_of::<WestonCoordGlobal>(), 16);
    assert_eq!(std::mem::size_of::<WestonCoordSurface>(), 24);
    assert_eq!(std::mem::size_of::<WestonCurtainParams>(), 0x48);
    assert_eq!(std::mem::size_of::<WestonDesktopApi>(), 0x78);
    assert_eq!(std::mem::size_of::<WestonKeyboardGrab>(), 16);
    assert_eq!(std::mem::size_of::<WestonKeyboardGrabInterface>(), 24);
    assert_eq!(std::mem::offset_of!(WestonDesktopApi, move_cb), 0x40);
    assert_eq!(
        std::mem::offset_of!(WestonDesktopApi, maximized_requested),
        0x58
    );
    assert_eq!(std::mem::offset_of!(WestonCurtainParams, r), 0x18);
    assert_eq!(std::mem::offset_of!(WestonCurtainParams, x), 0x28);
    assert_eq!(std::mem::offset_of!(WestonCurtainParams, width), 0x38);
    assert_eq!(
        std::mem::offset_of!(WestonCurtainParams, capture_input),
        0x40
    );
}

#[test]
fn test_hardware_backlight_step_clamps_safely() {
    let tmp = std::env::temp_dir().join(format!("bes_wm_bl_test_{}", std::process::id()));
    let bl = tmp.join("intel_backlight");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&bl).unwrap();
    std::fs::write(bl.join("max_brightness"), "1000\n").unwrap();
    std::fs::write(bl.join("brightness"), "100\n").unwrap();

    assert!(adjust_backlight_in_dir(&tmp, 5));
    assert_eq!(
        std::fs::read_to_string(bl.join("brightness"))
            .unwrap()
            .trim(),
        "150"
    );

    // Stepping down repeatedly clamps at 5% (50) and never blacks out to 0
    std::fs::write(bl.join("brightness"), "60\n").unwrap();
    assert!(adjust_backlight_in_dir(&tmp, -5));
    assert_eq!(
        std::fs::read_to_string(bl.join("brightness"))
            .unwrap()
            .trim(),
        "50"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_besos_overridden_binding_suppresses_conflicting_desktop_shell_shortcuts() {
    assert!(is_besos_overridden_binding(KEY_LEFT, MODIFIER_SUPER));
    assert!(is_besos_overridden_binding(KEY_RIGHT, MODIFIER_SUPER));
    assert!(is_besos_overridden_binding(KEY_UP, MODIFIER_SUPER));
    assert!(is_besos_overridden_binding(KEY_DOWN, MODIFIER_SUPER));
    assert!(is_besos_overridden_binding(KEY_TAB, MODIFIER_SUPER));
    assert!(is_besos_overridden_binding(KEY_TAB, MODIFIER_ALT));
    assert!(is_besos_overridden_binding(
        KEY_TAB,
        MODIFIER_ALT | MODIFIER_SHIFT
    ));
    assert!(is_besos_overridden_binding(
        KEY_TAB,
        MODIFIER_SUPER | MODIFIER_SHIFT
    ));
    assert!(is_besos_overridden_binding(KEY_M, MODIFIER_SUPER));
    assert!(is_besos_overridden_binding(KEY_BRIGHTNESSDOWN, 0));
    assert!(is_besos_overridden_binding(KEY_BRIGHTNESSUP, 0));

    // Must preserve non-conflicting Weston internals (screenshooter Super+S, VT switches, Ctrl+Alt+Backspace)
    assert!(!is_besos_overridden_binding(KEY_S, MODIFIER_SUPER));
    assert!(!is_besos_overridden_binding(
        KEY_BACKSPACE,
        MODIFIER_CTRL | MODIFIER_ALT
    ));
    assert!(!is_besos_overridden_binding(
        KEY_F4,
        MODIFIER_CTRL | MODIFIER_ALT
    ));
}

#[test]
fn test_window_cycling_and_workspace_navigation_are_deterministic() {
    let wins = [101usize, 202, 303];
    assert_eq!(cycle_window_id(&wins, 101, true), Some(202));
    assert_eq!(cycle_window_id(&wins, 303, true), Some(101));
    assert_eq!(cycle_window_id(&wins, 101, false), Some(303));
    assert_eq!(cycle_window_id(&wins, 202, false), Some(101));
    assert_eq!(cycle_window_id(&wins, 999, true), Some(101));
    assert_eq!(cycle_window_id(&wins, 999, false), Some(303));
    assert_eq!(cycle_window_id(&[], 101, true), None);

    assert_eq!(compute_target_workspace(0, WorkspaceTarget::Previous, 4), 0);
    assert_eq!(compute_target_workspace(0, WorkspaceTarget::Next, 4), 1);
    assert_eq!(compute_target_workspace(3, WorkspaceTarget::Next, 4), 3);
    assert_eq!(compute_target_workspace(2, WorkspaceTarget::First, 4), 0);
    assert_eq!(compute_target_workspace(1, WorkspaceTarget::Last, 4), 3);
    assert_eq!(compute_target_workspace(0, WorkspaceTarget::Index(2), 4), 2);
    assert_eq!(compute_target_workspace(0, WorkspaceTarget::Index(9), 4), 3);

    // MRU ordering puts currently active visible window first, then descending by focus seq,
    // keeping minimized windows accessible at the end of the same-workspace switcher list.
    let candidates = [
        (10usize, 100u64, 1u64, false),
        (20usize, 300u64, 2u64, false),
        (30usize, 200u64, 3u64, true),
        (40usize, 250u64, 4u64, false),
    ];
    assert_eq!(
        order_switcher_windows_mru(&candidates, 40),
        vec![40, 20, 10, 30]
    );
    assert_eq!(step_switcher_index(0, 4, 1), 1);
    assert_eq!(step_switcher_index(3, 4, 1), 0);
    assert_eq!(step_switcher_index(0, 4, -1), 3);
    assert_eq!(step_switcher_index(2, 4, -1), 1);
}

#[test]
fn test_workspace_slide_offsets_ease_out_cubic_in_both_directions() {
    // Sliding right (+1): outgoing starts at 0 -> -1280, incoming starts at +1280 -> 0, seam sweeps 1280 -> 0
    let (o0, i0, s0) = compute_workspace_slide_offsets(0.0, 1280.0, 1);
    assert!((o0 - 0.0).abs() < 1e-6);
    assert!((i0 - 1280.0).abs() < 1e-6);
    assert!((s0 - 1280.0).abs() < 1e-6);

    let (om, im, sm) = compute_workspace_slide_offsets(0.5, 1280.0, 1);
    // Ease-out cubic at 0.5 is 1 - 0.125 = 0.875
    assert!((om - (-1120.0)).abs() < 1e-6);
    assert!((im - 160.0).abs() < 1e-6);
    assert!((sm - 160.0).abs() < 1e-6);

    let (o1, i1, s1) = compute_workspace_slide_offsets(1.0, 1280.0, 1);
    assert!((o1 - (-1280.0)).abs() < 1e-6);
    assert!((i1 - 0.0).abs() < 1e-6);
    assert!((s1 - 0.0).abs() < 1e-6);

    // Sliding left (-1): outgoing starts at 0 -> +1280, incoming starts at -1280 -> 0, seam sweeps 0 -> 1280
    let (lo0, li0, ls0) = compute_workspace_slide_offsets(0.0, 1280.0, -1);
    assert!((lo0 - 0.0).abs() < 1e-6);
    assert!((li0 - (-1280.0)).abs() < 1e-6);
    assert!((ls0 - 0.0).abs() < 1e-6);

    let (lo1, li1, ls1) = compute_workspace_slide_offsets(1.0, 1280.0, -1);
    assert!((lo1 - 1280.0).abs() < 1e-6);
    assert!((li1 - 0.0).abs() < 1e-6);
    assert!((ls1 - 1280.0).abs() < 1e-6);
}

#[test]
fn test_volume_fallback_chain_supports_pipewire_pulse_and_alsa() {
    for act in [
        ACT_VOLUME_MUTE,
        ACT_VOLUME_DOWN,
        ACT_VOLUME_UP,
        ACT_VOLUME_MIC_MUTE,
    ] {
        let cmd = volume_shell_command(act).expect("expected volume fallback chain");
        assert!(cmd.contains("bes-audio"));
        assert!(cmd.contains("wpctl"));
        assert!(cmd.contains("pactl"));
        assert!(cmd.contains("amixer"));
    }
    assert!(volume_shell_command(9999).is_none());
}

#[test]
fn test_vm_safe_shortcut_evdev_keycodes_and_actions_are_distinct() {
    assert_eq!(KEY_ESC, 1);
    assert_eq!(KEY_SPACE, 57);
    assert_eq!(KEY_F1, 59);
    assert_eq!(KEY_F9, 67);
    assert_eq!(KEY_F10, 68);
    let acts = [
        ACT_TOGGLE_MAXIMIZE,
        ACT_TOGGLE_START_MENU,
        ACT_MINIMIZE_WINDOW,
        ACT_CYCLE_IMMEDIATE_NEXT,
        ACT_CYCLE_IMMEDIATE_PREV,
    ];
    let uniq: std::collections::HashSet<usize> = acts.iter().copied().collect();
    assert_eq!(uniq.len(), acts.len());
}

#[test]
fn test_commit_publish_gating_and_title_hash_skip_idle_frames() {
    assert_ne!(
        fnv1a_hash_str("root@besos: ~"),
        fnv1a_hash_str("root@besos: /tmp")
    );
    assert_eq!(
        fnv1a_hash_str("Aronnax - root"),
        fnv1a_hash_str("Aronnax - root")
    );
    // Idle cursor blink / chart commit with no geometry/title/focus change skips O(N) publish
    assert!(!should_publish_on_commit(false, false, false, false, false, false));
    // Auxiliary chrome (BesOS Menu Focus) never triggers taskbar/workspace publishes
    assert!(!should_publish_on_commit(true, true, true, true, true, true));
    // Real state transitions still publish immediately
    assert!(should_publish_on_commit(false, true, false, false, false, false));
    assert!(should_publish_on_commit(false, false, true, false, false, false));
    assert!(should_publish_on_commit(false, false, false, true, false, false));
    assert!(should_publish_on_commit(false, false, false, false, true, false));
    assert!(should_publish_on_commit(false, false, false, false, false, true));
}

#[test]
fn test_classify_move_grab_never_wraps_resize_or_unknown_grabs() {
    let dsurf = 0x1000;
    let wrapper = 0x9000;
    let move_iface = 0x2000;
    let resize_iface = 0x3000;
    let busy_iface = 0x4000;

    // Resizing BEFORE any move must record resize iface and never wrap.
    assert_eq!(
        classify_move_grab(dsurf, resize_iface, wrapper, 0, dsurf, 0, 0),
        MoveGrabDecision::RecordResizeIgnore
    );
    // Busy cursor or Super+MiddleClick resize before move must be ignored (no heuristic!).
    assert_eq!(
        classify_move_grab(dsurf, busy_iface, wrapper, 0, 0, 0, resize_iface),
        MoveGrabDecision::Ignore
    );
    // Re-entrant wrapper iface is always ignored.
    assert_eq!(
        classify_move_grab(dsurf, wrapper, wrapper, dsurf, 0, move_iface, resize_iface),
        MoveGrabDecision::Ignore
    );
    // Titlebar move API learns and wraps the exact move grab interface.
    assert_eq!(
        classify_move_grab(dsurf, move_iface, wrapper, dsurf, 0, 0, resize_iface),
        MoveGrabDecision::WrapAndLearn
    );
    // Subsequent Super+LeftClick move matches known move iface and wraps.
    assert_eq!(
        classify_move_grab(dsurf, move_iface, wrapper, 0, 0, move_iface, resize_iface),
        MoveGrabDecision::WrapKnown
    );
    // Known resize iface is rejected even outside wrapped_resize_cb (e.g. Super+MiddleClick).
    assert_eq!(
        classify_move_grab(dsurf, resize_iface, wrapper, 0, 0, move_iface, resize_iface),
        MoveGrabDecision::Ignore
    );
}

#[test]
fn test_should_inspect_grab_shsurf_guards_non_shell_grabs() {
    let wrapper = 0x9000;
    let move_iface = 0x2000;
    let resize_iface = 0x3000;
    let dnd_iface = 0x5000;

    // Arbitrary non-shell grabs (DnD, popup, busy cursor) must never read past the 16-byte header.
    assert!(!should_inspect_grab_shsurf(
        dnd_iface,
        wrapper,
        0,
        0,
        move_iface,
        resize_iface
    ));
    // Wrapper and known resize interfaces are skipped without touching shsurf.
    assert!(!should_inspect_grab_shsurf(
        wrapper,
        wrapper,
        0x1000,
        0,
        move_iface,
        resize_iface
    ));
    assert!(!should_inspect_grab_shsurf(
        resize_iface,
        wrapper,
        0,
        0x1000,
        move_iface,
        resize_iface
    ));
    // Active move/resize API calls and previously learned move grabs are safe shell_grabs.
    assert!(should_inspect_grab_shsurf(
        move_iface,
        wrapper,
        0x1000,
        0,
        0,
        0
    ));
    assert!(should_inspect_grab_shsurf(
        resize_iface,
        wrapper,
        0,
        0x1000,
        0,
        0
    ));
    assert!(should_inspect_grab_shsurf(
        move_iface,
        wrapper,
        0,
        0,
        move_iface,
        resize_iface
    ));
}

#[test]
fn test_coords_are_finite_rejects_nan_and_infinity() {
    assert!(coords_are_finite(WestonCoordGlobal { x: 0.0, y: -120.5 }));
    assert!(!coords_are_finite(WestonCoordGlobal {
        x: f64::NAN,
        y: 10.0
    }));
    assert!(!coords_are_finite(WestonCoordGlobal {
        x: 10.0,
        y: f64::INFINITY
    }));
    assert!(!coords_are_finite(WestonCoordGlobal {
        x: f64::NEG_INFINITY,
        y: 0.0
    }));
}
