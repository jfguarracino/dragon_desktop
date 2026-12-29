//! Unit tests for the BesOS Plain Text Editor (`bes-editor`).

use std::fs;
use std::path::Path;

use dragon_ui::theme_model::BesTheme;

use crate::config::{load_config_from, save_config_to, EditorConfig, MAX_FONT_PT, MIN_FONT_PT};
use crate::document::{
    apply_line_ending, compute_stats, decode_bytes, detect_line_ending, display_tab_name,
    encode_text, is_modified_externally, load_document, normalize_to_lf, probe_debian_backend,
    save_document_atomic, LineEnding, TextEncoding,
};
use crate::gui::build_editor_css;
use crate::sourceview::is_gtksourceview_available;

#[test]
fn test_encoding_detection_and_roundtrip_utf8_utf16_latin1() {
    // Plain UTF-8
    let (txt, enc) = decode_bytes("Hello BesOS — plain text!\n".as_bytes());
    assert_eq!(enc, TextEncoding::Utf8);
    assert_eq!(txt, "Hello BesOS — plain text!\n");

    // UTF-8 with BOM
    let mut bom_bytes = vec![0xEF, 0xBB, 0xBF];
    bom_bytes.extend_from_slice("Café\n".as_bytes());
    let (txt_bom, enc_bom) = decode_bytes(&bom_bytes);
    assert_eq!(enc_bom, TextEncoding::Utf8Bom);
    assert_eq!(txt_bom, "Café\n");
    let re_bom = encode_text(&txt_bom, TextEncoding::Utf8Bom, LineEnding::Lf);
    assert_eq!(re_bom, bom_bytes);

    // UTF-16 LE with BOM
    let u16le = encode_text("BesOS\nEditor", TextEncoding::Utf16Le, LineEnding::Crlf);
    assert!(u16le.starts_with(&[0xFF, 0xFE]));
    let (dec_le, enc_le) = decode_bytes(&u16le);
    assert_eq!(enc_le, TextEncoding::Utf16Le);
    assert_eq!(detect_line_ending(&dec_le), LineEnding::Crlf);
    assert_eq!(normalize_to_lf(&dec_le), "BesOS\nEditor");

    // UTF-16 BE with BOM
    let u16be = encode_text("Line 1\nLine 2", TextEncoding::Utf16Be, LineEnding::Lf);
    assert!(u16be.starts_with(&[0xFE, 0xFF]));
    let (dec_be, enc_be) = decode_bytes(&u16be);
    assert_eq!(enc_be, TextEncoding::Utf16Be);
    assert_eq!(dec_be, "Line 1\nLine 2");

    // ISO-8859-1 / Latin-1 ("café" -> 0xE9)
    let latin1 = b"caf\xe9 au lait\n";
    let (dec_lat, enc_lat) = decode_bytes(latin1);
    assert_eq!(enc_lat, TextEncoding::Iso88591);
    assert_eq!(dec_lat, "café au lait\n");
}

#[test]
fn test_line_ending_detection_normalization_and_application() {
    assert_eq!(detect_line_ending("a\nb\nc\n"), LineEnding::Lf);
    assert_eq!(detect_line_ending("a\r\nb\r\nc\r\n"), LineEnding::Crlf);
    assert_eq!(detect_line_ending("a\rb\rc\r"), LineEnding::Cr);
    assert_eq!(detect_line_ending("single line"), LineEnding::Lf);

    assert_eq!(normalize_to_lf("a\r\nb\rc\n"), "a\nb\nc\n");
    assert_eq!(apply_line_ending("a\nb\n", LineEnding::Crlf), "a\r\nb\r\n");
    assert_eq!(apply_line_ending("a\nb", LineEnding::Cr), "a\rb");
    assert_eq!(LineEnding::Lf.toggle(), LineEnding::Crlf);
    assert_eq!(LineEnding::Crlf.toggle(), LineEnding::Lf);
}

#[test]
fn test_document_stats_and_atomic_save_load() {
    let stats_empty = compute_stats("");
    assert_eq!(stats_empty.lines, 1);
    assert_eq!(stats_empty.words, 0);
    assert_eq!(stats_empty.chars, 0);

    let stats = compute_stats("Hello BesOS\nPlain text editor\n");
    assert_eq!(stats.lines, 3);
    assert_eq!(stats.words, 5);
    assert_eq!(stats.chars, 30);

    let tmp_dir = std::env::temp_dir().join(format!("besos_editor_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    let file_path = tmp_dir.join("notes.txt");

    let (mtime, bytes_written) = save_document_atomic(
        &file_path,
        "Line one\nLine two\n",
        TextEncoding::Utf8,
        LineEnding::Crlf,
    )
    .unwrap();
    assert!(bytes_written > 18);
    assert!(!is_modified_externally(&file_path, mtime));

    let loaded = load_document(&file_path).unwrap();
    assert_eq!(loaded.encoding, TextEncoding::Utf8);
    assert_eq!(loaded.line_ending, LineEnding::Crlf);
    assert_eq!(loaded.content_lf, "Line one\nLine two\n");
    assert!(!loaded.had_nul_bytes);
    assert_eq!(display_tab_name(Some(&file_path), 1), "notes.txt");
    assert_eq!(display_tab_name(None, 3), "Untitled 3");

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn test_editor_config_roundtrip_and_sanitization() {
    let tmp_dir = std::env::temp_dir().join(format!("besos_editor_cfg_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    let cfg_path = tmp_dir.join("editor.toml");

    let mut cfg = EditorConfig {
        word_wrap: false,
        font_size_pt: 99,
        tab_width: 7,
        ..Default::default()
    };
    cfg.record_recent_file(Path::new("/home/besos/notes.txt"));
    cfg.record_recent_file(Path::new("/home/besos/todo.md"));
    cfg.record_recent_file(Path::new("/home/besos/notes.txt"));
    save_config_to(&cfg_path, &cfg).unwrap();

    let loaded = load_config_from(&cfg_path);
    assert!(!loaded.word_wrap);
    assert_eq!(loaded.font_size_pt, MAX_FONT_PT);
    assert_eq!(loaded.tab_width, 8);
    assert_eq!(
        loaded.recent_files,
        vec!["/home/besos/notes.txt", "/home/besos/todo.md"]
    );

    let mut step_cfg = loaded;
    assert_eq!(step_cfg.step_font_size(-100), MIN_FONT_PT);
    assert_eq!(step_cfg.step_font_size(2), MIN_FONT_PT + 2);

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn test_editor_css_valid_gtk3_for_all_presets() {
    for preset in BesTheme::built_in_presets() {
        let css = build_editor_css(&preset, 12);
        assert!(css.contains(".editor-toolbar"));
        assert!(css.contains(".editor-statusbar"));
        assert!(css.contains("font-size: 12pt;"));
        assert!(css.contains("border-radius: 999px;"));
        assert!(css.contains("border: 1px solid transparent;"));
        assert!(!css.contains(":maximized"));
        assert!(!css.contains("\n            fill:"));
    }
}

#[test]
fn test_debian_backend_probe_detects_gtksourceview4_when_installed() {
    let report = probe_debian_backend();
    // On Debian/Ubuntu hosts with libgtksourceview-4-0 installed, dlopen must succeed cleanly
    if Path::new("/usr/lib/x86_64-linux-gnu/libgtksourceview-4.so.0").exists() {
        assert!(is_gtksourceview_available());
        assert!(report.gtksourceview4_available);
        assert_eq!(report.gtksourceview_library, "libgtksourceview-4.so.0");
    }
}
