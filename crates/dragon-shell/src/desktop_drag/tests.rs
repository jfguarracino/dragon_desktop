use super::*;
use crate::desktop_items::{
    compute_desktop_items_with_positions, DesktopIconHint, DESKTOP_ICON_H, DESKTOP_ICON_W,
};
use std::fs;
use std::time::Duration;

fn dummy_item(id: &str, x: f64, y: f64, kind: DesktopItemKind) -> DesktopItem {
    DesktopItem {
        id: id.to_string(),
        display_name: id.to_string(),
        label1: id.to_string(),
        label2: None,
        icon_stem: String::new(),
        icon_primary: String::new(),
        icon_fallback: String::new(),
        icon_hint: DesktopIconHint::GenericFile,
        x,
        y,
        w: DESKTOP_ICON_W,
        h: DESKTOP_ICON_H,
        kind,
    }
}

#[test]
fn test_positions_roundtrip_and_escaping() {
    let tmp = std::env::temp_dir().join(format!("besos_pos_test_{}.toml", std::process::id()));
    let mut pos = DesktopPositions::default();
    pos.set("path:/root/Desktop/My \"Note\".txt".to_string(), 350.0, 244.0);
    pos.set("builtin:trash".to_string(), 1010.0, 568.0);
    save_desktop_positions_to(&pos, &tmp).unwrap();

    let loaded = load_desktop_positions_from(&tmp);
    assert_eq!(
        loaded.get("path:/root/Desktop/My \"Note\".txt"),
        Some((350.0, 244.0))
    );
    assert_eq!(loaded.get("builtin:trash"), Some((1010.0, 568.0)));
    let _ = fs::remove_file(&tmp);
}

#[test]
fn test_drag_threshold_and_drop_outcomes() {
    let tb = BesTaskbarState::default_small_taskbar();
    let file = dummy_item(
        "path:/tmp/a.txt",
        20.0,
        28.0,
        DesktopItemKind::File {
            path: PathBuf::from("/tmp/a.txt"),
        },
    );
    let folder = dummy_item(
        "path:/tmp/Box",
        20.0,
        136.0,
        DesktopItemKind::Directory {
            path: PathBuf::from("/tmp/Box"),
        },
    );
    let trash = dummy_item("builtin:trash", 1164.0, 648.0, DesktopItemKind::Trash);
    let items = vec![file.clone(), folder.clone(), trash.clone()];

    let mut d0 = begin_desktop_drag(&file, 60, 70);
    assert!(!update_desktop_drag(&mut d0, &items, 64, 73));
    assert!(!d0.dragging);
    assert_eq!(
        finish_desktop_drag(d0, &items, &tb, 1280, 800),
        DesktopDropAction::None
    );

    let mut d1 = begin_desktop_drag(&file, 60, 70);
    assert!(update_desktop_drag(&mut d1, &items, 460, 290));
    assert!(d1.dragging);
    assert!(!d1.hover_is_trash);
    match finish_desktop_drag(d1, &items, &tb, 1280, 800) {
        DesktopDropAction::MoveToPosition { item_id, x, y } => {
            assert_eq!(item_id, "path:/tmp/a.txt");
            assert!(x >= 350.0 && y >= 200.0);
        }
        other => panic!("expected MoveToPosition, got {:?}", other),
    }

    let mut d2 = begin_desktop_drag(&file, 60, 70);
    update_desktop_drag(&mut d2, &items, 1200, 690);
    assert!(d2.hover_is_trash);
    assert_eq!(
        finish_desktop_drag(d2, &items, &tb, 1280, 800),
        DesktopDropAction::MoveToTrash {
            item_id: "path:/tmp/a.txt".to_string(),
            path: PathBuf::from("/tmp/a.txt"),
        }
    );

    let mut d3 = begin_desktop_drag(&file, 60, 70);
    update_desktop_drag(&mut d3, &items, 60, 180);
    assert_eq!(d3.hover_target_id.as_deref(), Some("path:/tmp/Box"));
    assert_eq!(
        finish_desktop_drag(d3, &items, &tb, 1280, 800),
        DesktopDropAction::MoveIntoFolder {
            item_id: "path:/tmp/a.txt".to_string(),
            src: PathBuf::from("/tmp/a.txt"),
            dest_dir: PathBuf::from("/tmp/Box"),
        }
    );

    let mut d4 = begin_desktop_drag(&trash, 1200, 690);
    update_desktop_drag(&mut d4, &items, 600, 300);
    assert!(!d4.hover_is_trash);
    assert!(matches!(
        finish_desktop_drag(d4, &items, &tb, 1280, 800),
        DesktopDropAction::MoveToPosition { ref item_id, .. } if item_id == "builtin:trash"
    ));
}

#[test]
fn test_saved_positions_and_move_into_dir() {
    let tmp = std::env::temp_dir().join(format!("besos_drag_dir_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("Box")).unwrap();
    fs::write(tmp.join("hello.txt"), "hi").unwrap();
    fs::write(tmp.join("bes-store.desktop"), "[Desktop Entry]\nName=Bes Store\n").unwrap();

    let tb = BesTaskbarState::default_small_taskbar();
    let mut pos = DesktopPositions::default();
    let note_id = format!("path:{}", tmp.join("hello.txt").display());
    pos.set(note_id.clone(), 460.0, 244.0);
    let items = compute_desktop_items_with_positions(&tb, 1280, 800, false, false, &tmp, &pos);
    let note = items.iter().find(|it| it.id == note_id).unwrap();
    assert_eq!((note.x, note.y), (460.0, 244.0));

    let moved = move_path_into_dir(&tmp.join("hello.txt"), &tmp.join("Box")).unwrap();
    assert!(moved.is_file());
    assert!(!tmp.join("hello.txt").exists());
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_parse_file_uri_list_decodes_spaces_and_ignores_comments() {
    let raw = "# comment\r\nfile:///home/user/My%20Doc%201.txt\r\nfile://localhost/tmp/a%2Bb.png\n/var/plain.log\n";
    let paths = parse_file_uri_list(raw);
    assert_eq!(
        paths,
        vec![
            PathBuf::from("/home/user/My Doc 1.txt"),
            PathBuf::from("/tmp/a+b.png"),
            PathBuf::from("/var/plain.log"),
        ]
    );
}

#[test]
fn test_move_path_into_dir_blocks_self_and_descendant_drop() {
    let tmp = std::env::temp_dir().join(format!("besos_desc_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("Parent/Child")).unwrap();
    assert!(move_path_into_dir(&tmp.join("Parent"), &tmp.join("Parent")).is_err());
    assert!(move_path_into_dir(&tmp.join("Parent"), &tmp.join("Parent/Child")).is_err());
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_trackpad_double_tap_jitter_does_not_start_drag() {
    let t0 = Instant::now();
    let file = dummy_item(
        "path:/tmp/tap.txt",
        20.0,
        28.0,
        DesktopItemKind::File {
            path: PathBuf::from("/tmp/tap.txt"),
        },
    );
    let items = vec![file.clone()];

    // Finger-2 landing jitter of 24px at 120ms (inside 180ms libinput tap-and-drag window)
    // must NOT turn into a drag so Tap 2 completes cleanly as a double-tap.
    let mut d = begin_desktop_drag_at(&file, 60, 70, t0);
    assert!(!update_desktop_drag_at(
        &mut d,
        &items,
        82,
        78,
        t0 + Duration::from_millis(120)
    ));
    assert!(!d.dragging);

    // Once held past 180ms, 24px movement intentionally initiates a drag.
    assert!(update_desktop_drag_at(
        &mut d,
        &items,
        82,
        78,
        t0 + Duration::from_millis(200)
    ));
    assert!(d.dragging);

    // Large immediate pull (>= 36px) starts a drag right away without waiting 180ms.
    let mut d_fast = begin_desktop_drag_at(&file, 60, 70, t0);
    assert!(update_desktop_drag_at(
        &mut d_fast,
        &items,
        100,
        75,
        t0 + Duration::from_millis(20)
    ));
    assert!(d_fast.dragging);
}

#[test]
fn test_encode_file_uri_roundtrip() {
    let p = PathBuf::from("/root/Desktop/My Report #1 (final)%.txt");
    let uri = encode_file_uri(&p);
    assert!(uri.starts_with("file:///root/Desktop/My%20Report%20%231"));
    assert_eq!(parse_file_uri_list(&format!("{}\r\n", uri)), vec![p]);
}
