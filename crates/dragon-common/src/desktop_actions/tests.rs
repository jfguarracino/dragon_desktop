use super::*;
use crate::menu_catalog::{MenuAppEntry, MenuCategory};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

#[test]
fn test_pinned_apps_default_pin_unpin_roundtrip() {
    let tmp = std::env::temp_dir().join(format!("besos_pinned_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let path = tmp.join("pinned-apps.toml");

    let defaults = load_pinned_apps_from(&path);
    assert_eq!(defaults.len(), 2);
    assert_eq!(defaults[0].app_id, "aronnax");
    assert_eq!(defaults[1].app_id, "bes-terminal");
    assert!(is_app_pinned_in(&path, "aronnax"));
    assert!(!is_app_pinned_in(&path, "bes-editor"));

    let editor = MenuAppEntry {
        app_id: "bes-editor".to_string(),
        title: "Text Editor".to_string(),
        subtitle: "Plain text editor".to_string(),
        command: "/usr/local/bin/bes-editor".to_string(),
        args: vec![],
        icon_stem: "icon-editor".to_string(),
        categories: vec![MenuCategory::Accessories],
        is_favourite: true,
        is_recent_file: false,
        live_only: false,
    };
    assert!(toggle_pinned_app_in(&path, &editor));
    assert!(is_app_pinned_in(&path, "bes-editor"));
    assert_eq!(load_pinned_apps_from(&path).len(), 3);

    assert!(!toggle_pinned_app_in(&path, &editor));
    assert!(!is_app_pinned_in(&path, "bes-editor"));
    assert_eq!(load_pinned_apps_from(&path).len(), 2);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_create_desktop_launcher_writes_executable_desktop_entry() {
    let tmp = std::env::temp_dir().join(format!("besos_launcher_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let entry = MenuAppEntry {
        app_id: "bes-editor".to_string(),
        title: "Text Editor".to_string(),
        subtitle: "Edit plain text".to_string(),
        command: "/usr/local/bin/bes-editor".to_string(),
        args: vec![],
        icon_stem: "icon-editor".to_string(),
        categories: vec![MenuCategory::Accessories],
        is_favourite: true,
        is_recent_file: false,
        live_only: false,
    };
    let created = create_desktop_launcher(&tmp, &entry).expect("create launcher");
    assert_eq!(created, tmp.join("Desktop/bes-editor.desktop"));
    let raw = fs::read_to_string(&created).unwrap();
    assert!(raw.contains("[Desktop Entry]"));
    assert!(raw.contains("Name=Text Editor"));
    assert!(raw.contains("Exec=/usr/local/bin/bes-editor"));
    let mode = fs::metadata(&created).unwrap().permissions().mode();
    assert_ne!(mode & 0o111, 0, "Launcher must be executable");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_shared_clipboard_copy_cut_paste_and_trash() {
    let tmp = std::env::temp_dir().join(format!("besos_clip_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let src_dir = tmp.join("src");
    let dst_dir = tmp.join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();

    let f1 = src_dir.join("note.txt");
    fs::write(&f1, "hello besos").unwrap();
    let clip_file = tmp.join("clipboard.tsv");

    write_file_clipboard_to(&clip_file, ClipboardOp::Copy, std::slice::from_ref(&f1)).unwrap();
    assert_eq!(paste_clipboard_from_into(&clip_file, &dst_dir).unwrap(), 1);
    assert!(f1.exists());
    assert_eq!(fs::read_to_string(dst_dir.join("note.txt")).unwrap(), "hello besos");

    assert_eq!(paste_clipboard_from_into(&clip_file, &dst_dir).unwrap(), 1);
    assert!(dst_dir.join("note (copy 1).txt").exists());

    write_file_clipboard_to(&clip_file, ClipboardOp::Cut, std::slice::from_ref(&f1)).unwrap();
    let cut_dst = tmp.join("moved");
    assert_eq!(paste_clipboard_from_into(&clip_file, &cut_dst).unwrap(), 1);
    assert!(!f1.exists());
    assert!(cut_dst.join("note.txt").exists());
    assert!(read_file_clipboard_from(&clip_file).is_none());

    let trashed = move_path_to_trash_in(&tmp, &cut_dst.join("note.txt")).unwrap();
    assert!(trashed.exists());
    assert!(!cut_dst.join("note.txt").exists());
    assert_eq!(empty_user_trash_in(&tmp).unwrap(), 1);
    assert!(!trashed.exists());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_resolve_default_app_respects_mimeapps_and_desktop_files() {
    let tmp = std::env::temp_dir().join(format!("besos_mime_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let apps = tmp.join("applications");
    fs::create_dir_all(&apps).unwrap();
    let mimeapps = tmp.join("mimeapps.list");
    fs::write(
        &mimeapps,
        "[Default Applications]\ntext/plain=my-editor.desktop;\nimage/png=my-viewer.desktop;\n",
    )
    .unwrap();
    fs::write(
        apps.join("my-editor.desktop"),
        "[Desktop Entry]\nType=Application\nName=My Editor\nExec=/bin/sh --edit %F\n",
    )
    .unwrap();
    fs::write(
        apps.join("my-viewer.desktop"),
        "[Desktop Entry]\nType=Application\nName=My Viewer\nExec=/bin/sh --view %f\n",
    )
    .unwrap();

    let txt = tmp.join("hello.txt");
    fs::write(&txt, "hi").unwrap();
    let (prog, args) = resolve_default_app_for_path_with(
        &txt,
        std::slice::from_ref(&mimeapps),
        std::slice::from_ref(&apps),
    )
    .expect("resolved txt");
    assert_eq!(prog, "/bin/sh");
    assert_eq!(args, vec!["--edit".to_string(), txt.to_string_lossy().into_owned()]);

    let png = tmp.join("photo.png");
    fs::write(&png, "png").unwrap();
    let (prog2, args2) = resolve_default_app_for_path_with(
        &png,
        std::slice::from_ref(&mimeapps),
        std::slice::from_ref(&apps),
    )
    .expect("resolved png");
    assert_eq!(prog2, "/bin/sh");
    assert_eq!(args2, vec!["--view".to_string(), png.to_string_lossy().into_owned()]);

    let (dprog, dargs) =
        resolve_default_app_for_path_with(&apps, &[mimeapps], std::slice::from_ref(&apps)).unwrap();
    assert_eq!(dprog, "/usr/local/bin/aronnax");
    assert_eq!(dargs, vec![apps.to_string_lossy().into_owned()]);

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_clipboard_rejects_symlinks_and_open_with_avoids_shell_interpolation() {
    let tmp = std::env::temp_dir().join(format!("besos_sec_act_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let target_file = tmp.join("victim.txt");
    fs::write(&target_file, "copy\n/etc/passwd\n").unwrap();
    let sym_clip = tmp.join("clip_link.tsv");
    std::os::unix::fs::symlink(&target_file, &sym_clip).unwrap();
    assert!(
        read_file_clipboard_from(&sym_clip).is_none(),
        "Clipboard reader must reject symlink paths (CWE-377)"
    );

    let tricky_dir = tmp.join("folder$(id)\"test'x");
    fs::create_dir_all(&tricky_dir).unwrap();
    let apps = list_open_with_apps(&tricky_dir);
    let term = apps
        .iter()
        .find(|a| a.app_id == "bes-terminal")
        .expect("terminal entry");
    assert_eq!(term.command, "/usr/local/bin/bes-terminal");
    assert!(term.args.is_empty());
    assert_eq!(term.working_dir.as_deref(), Some(tricky_dir.as_path()));

    assert_eq!(detect_mime_for_path(Path::new("PHOTO.PNG")), "image/png");
    assert_eq!(detect_mime_for_path(Path::new("Notes.MD")), "text/markdown");

    let plain = tmp.join("README");
    fs::write(&plain, "Hello BesOS\n").unwrap();
    assert!(is_probable_text_file(&plain));
    let bin = tmp.join("blob");
    fs::write(&bin, [0x7f, b'E', b'L', b'F', 0x00, 0x02]).unwrap();
    assert!(!is_probable_text_file(&bin));

    let _ = fs::remove_dir_all(&tmp);
}
