use super::svg::{ICON_ARONNAX_SVG, ICON_FOLDER_SVG};
use super::*;
use std::fs;

#[test]
fn test_icon_color_variants_and_aliases() {
    assert_eq!(AronnaxIconColor::ALL.len(), 10);
    for c in AronnaxIconColor::ALL {
        assert_eq!(AronnaxIconColor::from_name(c.as_str()), Some(c));
        assert_eq!(AronnaxIconColor::from_name(c.label()), Some(c));
    }
    assert_eq!(
        AronnaxIconColor::from_name("light-gray"),
        Some(AronnaxIconColor::LightGray)
    );
    assert_eq!(
        AronnaxIconColor::from_name("Dark Gray"),
        Some(AronnaxIconColor::DarkGray)
    );
    assert_eq!(
        AronnaxIconColor::from_name("teal"),
        Some(AronnaxIconColor::Default)
    );
    assert_eq!(AronnaxIconColor::from_name("unknown"), None);
}

#[test]
fn test_recolor_only_targets_folders_and_aronnax_main_icon() {
    let folder_purple = String::from_utf8(
        recolor_icon_svg_bytes("icon-folder", ICON_FOLDER_SVG, AronnaxIconColor::Purple)
            .into_owned(),
    )
    .unwrap();
    assert!(folder_purple.contains("#A855F7"));
    assert!(folder_purple.contains("#6B21A8"));
    assert!(!folder_purple.contains("#00A896"));

    let main_red = String::from_utf8(
        recolor_icon_svg_bytes("icon-aronnax", ICON_ARONNAX_SVG, AronnaxIconColor::Red)
            .into_owned(),
    )
    .unwrap();
    assert!(main_red.contains("#EF4444"));
    assert!(main_red.contains("#991B1B"));
    assert!(main_red.contains("#FCA5A5"));

    let sample_other = b"<svg fill=\"#00A896\" />";
    let unchanged = recolor_icon_svg_bytes("icon-trash", sample_other, AronnaxIconColor::Blue);
    assert_eq!(unchanged.as_ref(), sample_other);
}

#[test]
fn test_save_preserves_other_preferences_and_syncs_user_icons() {
    let tmp = std::env::temp_dir().join(format!("besos_icon_color_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let prefs = tmp.join("preferences.toml");
    fs::create_dir_all(&tmp).unwrap();
    fs::write(
        &prefs,
        "view_mode = \"icon_grid\"\nshow_hidden = true\nicon_color = \"blue\"\n",
    )
    .unwrap();

    save_aronnax_icon_color_to_path(&prefs, AronnaxIconColor::Pink).unwrap();
    let updated = fs::read_to_string(&prefs).unwrap();
    assert!(updated.contains("view_mode = \"icon_grid\""));
    assert!(updated.contains("show_hidden = true"));
    assert!(updated.contains("icon_color = \"pink\""));
    assert_eq!(parse_icon_color_from_toml(&updated), AronnaxIconColor::Pink);

    let data_home = tmp.join("share");
    sync_user_besos_aronnax_icon_files_in(&data_home, AronnaxIconColor::Green).unwrap();
    let besos_app =
        fs::read_to_string(data_home.join("icons/BesOS/scalable/apps/icon-aronnax.svg")).unwrap();
    assert!(besos_app.contains("#22C55E"));
    let docs =
        fs::read_to_string(data_home.join("icons/BesOS/scalable/places/folder-documents.svg"))
            .unwrap();
    assert!(docs.contains("#166534"));

    let _ = fs::remove_dir_all(&tmp);
}
