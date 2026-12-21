use super::*;
use crate::config::BesTaskbarState;
use std::fs;
use std::time::{Duration, Instant};

#[test]
fn test_double_click_tracker_requires_two_timely_clicks_on_same_icon() {
    let t0 = Instant::now();
    let mut tracker = DoubleClickTracker::new();
    assert!(!tracker.record_click_at("builtin:bes-store", t0));
    assert!(tracker.record_click_at("builtin:bes-store", t0 + Duration::from_millis(620)));
    assert!(!tracker.record_click_at("builtin:bes-store", t0 + Duration::from_millis(720)));
    assert!(!tracker.record_click_at("builtin:bes-store", t0 + Duration::from_millis(1600)));
    assert!(!tracker.record_click_at("builtin:trash", t0 + Duration::from_millis(1750)));
    assert!(tracker.record_click_at("builtin:trash", t0 + Duration::from_millis(2000)));
}

#[test]
fn test_compute_desktop_items_includes_user_files_folders_launchers_and_trash() {
    let tmp = std::env::temp_dir().join(format!("besos_desktop_items_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("My Projects")).unwrap();
    fs::write(tmp.join("notes.txt"), "hello").unwrap();
    fs::write(
        tmp.join("bes-editor.desktop"),
        "[Desktop Entry]\nType=Application\nName=Text Editor\nExec=/usr/local/bin/bes-editor\nIcon=icon-editor\n",
    )
    .unwrap();
    fs::write(
        tmp.join("install-besos.desktop"),
        "[Desktop Entry]\nName=Install BesOS\n",
    )
    .unwrap();
    fs::write(
        tmp.join("bes-store.desktop"),
        "[Desktop Entry]\nName=Bes Store\n",
    )
    .unwrap();
    fs::write(
        tmp.join("update-manager.desktop"),
        "[Desktop Entry]\nName=Update Manager\n",
    )
    .unwrap();

    let tb = BesTaskbarState::default_small_taskbar();
    let items = compute_desktop_items(&tb, 1280, 800, true, false, &tmp);

    assert!(items.iter().any(|i| i.id == "builtin:install-besos"));
    assert!(items.iter().any(|i| i.id == "builtin:bes-store"));
    assert!(items.iter().any(|i| i.id == "builtin:bes-update-manager"));
    let proj = items
        .iter()
        .find(|i| i.display_name == "My Projects")
        .unwrap();
    assert_eq!(proj.icon_stem, "icon-folder");
    assert!(items.iter().any(|i| i.display_name == "notes.txt"));
    assert!(items.iter().any(|i| i.display_name == "Text Editor"));
    assert!(items.iter().any(|i| i.id == "builtin:trash"));
    assert_eq!(
        items
            .iter()
            .filter(|i| i.display_name == "Bes Store")
            .count(),
        1
    );

    fs::remove_file(tmp.join("update-manager.desktop")).unwrap();
    let after_trash = compute_desktop_items(&tb, 1280, 800, true, true, &tmp);
    assert!(!after_trash
        .iter()
        .any(|i| i.id == "builtin:bes-update-manager"));
    assert!(after_trash.iter().any(|i| i.id == "builtin:bes-store"));

    let note_idx = items
        .iter()
        .position(|i| i.display_name == "notes.txt")
        .unwrap();
    let note = &items[note_idx];
    assert_eq!(
        hit_test_desktop_items(&items, (note.x + 40.0) as i32, (note.y + 40.0) as i32),
        Some(note_idx)
    );
    assert_eq!(hit_test_desktop_items(&items, 640, 400), None);

    let _ = fs::remove_dir_all(&tmp);
}
