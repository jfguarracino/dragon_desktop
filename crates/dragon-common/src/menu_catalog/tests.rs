use super::*;
use std::collections::HashSet;
use std::fs;

#[test]
fn test_all_eleven_categories_present_with_distinct_icons() {
    assert_eq!(MenuCategory::ALL.len(), 11);
    let labels: Vec<&str> = MenuCategory::ALL.iter().map(|c| c.label()).collect();
    assert_eq!(
        labels,
        vec![
            "All Applications",
            "Accessories",
            "Internet",
            "Office",
            "Studio",
            "Games",
            "Science",
            "Preferences",
            "Administration",
            "Favourites",
            "Recent Files",
        ]
    );
    let icons: HashSet<&str> = MenuCategory::ALL.iter().map(|c| c.icon_stem()).collect();
    assert_eq!(icons.len(), 11);
}

#[test]
fn test_xdg_category_mapping_and_shared_apps_filtering() {
    let tmp = std::env::temp_dir().join(format!("besos_menu_cat_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("Documents")).unwrap();
    fs::create_dir_all(tmp.join("apps")).unwrap();
    fs::create_dir_all(tmp.join(".local/share")).unwrap();

    let shared_toml = tmp.join("shared-apps.toml");
    fs::write(
        &shared_toml,
        r#"[[apps]]
id = "org.libreoffice.LibreOffice"
name = "LibreOffice Writer"
description = "Documents suite"
category = "Office;WordProcessor;"
exec_cmd = "libreoffice --writer"
icon = "libreoffice-writer"

[[apps]]
id = "org.gimp.GIMP"
name = "GIMP"
description = "Image editor"
category = "Graphics;2DGraphics;"
exec_cmd = "gimp"
icon = "gimp"

[[apps]]
id = "org.kde.kpatience"
name = "Solitaire"
description = "Card game"
category = "Game;CardGame;"
exec_cmd = "kpat"
icon = "kpat"
"#,
    )
    .unwrap();

    let xbel_file = tmp.join(".local/share/recently-used.xbel");
    let doc = tmp.join("Documents/Quarterly Report.txt");
    fs::write(&doc, "hello").unwrap();
    let encoded_uri = format!("file://{}", doc.display().to_string().replace(' ', "%20"));
    fs::write(
        &xbel_file,
        format!(
            "<xbel><bookmark href=\"{}\" visited=\"2026-11-18T11:00:00Z\"/></xbel>",
            encoded_uri
        ),
    )
    .unwrap();

    let ctx = MenuCatalogContext {
        home_dir: tmp.clone(),
        shared_apps_toml: shared_toml,
        app_dirs: vec![tmp.join("apps")],
        recent_xbel: xbel_file,
        favourites_file: tmp.join("favourites.toml"),
    };

    let office = filter_menu_entries(&ctx, false, MenuCategory::Office, "");
    assert_eq!(office.len(), 2);
    assert!(office.iter().any(|a| a.title == "LibreOffice Writer"));
    assert!(office.iter().any(|a| a.title == "Text Editor"));

    let studio = filter_menu_entries(&ctx, false, MenuCategory::Studio, "");
    assert_eq!(studio.len(), 1);
    assert_eq!(studio[0].title, "GIMP");

    let games = filter_menu_entries(&ctx, false, MenuCategory::Games, "");
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].title, "Solitaire");

    let favs = filter_menu_entries(&ctx, false, MenuCategory::Favourites, "");
    assert!(favs.iter().any(|a| a.title == "Aronnax Files"));
    assert!(favs.iter().any(|a| a.title == "Bes Store"));

    let recents = filter_menu_entries(&ctx, false, MenuCategory::RecentFiles, "");
    assert_eq!(recents.len(), 1);
    assert_eq!(recents[0].title, "Quarterly Report.txt");

    let search_doc = filter_menu_entries(&ctx, false, MenuCategory::AllApplications, "quarterly");
    assert_eq!(search_doc.len(), 1);
    assert!(search_doc[0].is_recent_file);

    let search_gimp = filter_menu_entries(&ctx, false, MenuCategory::Games, "gimp");
    assert!(search_gimp.iter().any(|a| a.title == "GIMP"));

    let prefs = filter_menu_entries(&ctx, false, MenuCategory::Preferences, "");
    for (title, icon) in [
        ("Appearance", "icon-appearance"),
        ("Display Settings", "icon-display"),
        ("Sound Settings", "icon-audio"),
        ("Camera", "icon-camera"),
    ] {
        assert!(
            prefs.iter().any(|a| a.title == title && a.icon_stem == icon),
            "{title} app must be listed in Preferences with {icon}"
        );
    }
    let acc = filter_menu_entries(&ctx, false, MenuCategory::Accessories, "");
    assert!(acc
        .iter()
        .any(|a| a.title == "Text Editor" && a.icon_stem == "icon-editor"));
    let admin = filter_menu_entries(&ctx, false, MenuCategory::Administration, "");
    assert!(admin
        .iter()
        .any(|a| a.title == "System Monitor" && a.icon_stem == "icon-system-monitor"));
    assert!(!prefs.iter().any(|a| a.title == "Themes & Displays"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_menu_apps_sorted_alphabetically_across_all_categories_and_sources() {
    let tmp = std::env::temp_dir().join(format!("besos_menu_alpha_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let apps_dir = tmp.join("apps");
    fs::create_dir_all(&apps_dir).unwrap();
    fs::create_dir_all(tmp.join("Documents")).unwrap();
    fs::create_dir_all(tmp.join(".local/share")).unwrap();

    let shared_toml = tmp.join("shared-apps.toml");
    fs::write(
        &shared_toml,
        r#"[[apps]]
id = "org.videolan.VLC"
name = "VLC Media Player"
description = "Video player"
category = "AudioVideo;Video;"
exec_cmd = "vlc"
icon = "vlc"

[[apps]]
id = "org.blender.Blender"
name = "Blender"
description = "3D creation suite"
category = "Graphics;3DGraphics;"
exec_cmd = "blender"
icon = "blender"
"#,
    )
    .unwrap();

    fs::write(
        apps_dir.join("zzz-first.desktop"),
        "[Desktop Entry]\nType=Application\nName=alacritty\nExec=/usr/bin/alacritty\nCategories=Utility;\n",
    )
    .unwrap();
    fs::write(
        apps_dir.join("aaa-last.desktop"),
        "[Desktop Entry]\nType=Application\nName=Zed Editor\nExec=/usr/bin/zed\nCategories=Utility;TextEditor;\n",
    )
    .unwrap();

    let f_old = tmp.join("Documents/AlphaOld.txt");
    let f_new = tmp.join("Documents/ZebraNewest.txt");
    fs::write(&f_old, "old").unwrap();
    fs::write(&f_new, "new").unwrap();
    let xbel = tmp.join(".local/share/recently-used.xbel");
    fs::write(
        &xbel,
        format!(
            "<xbel>\
             <bookmark href=\"file://{}\" visited=\"2026-12-01T10:00:00Z\"/>\
             <bookmark href=\"file://{}\" visited=\"2026-12-14T10:00:00Z\"/>\
             </xbel>",
            f_old.display(),
            f_new.display()
        ),
    )
    .unwrap();

    let ctx = MenuCatalogContext {
        home_dir: tmp.clone(),
        shared_apps_toml: shared_toml,
        app_dirs: vec![apps_dir],
        recent_xbel: xbel,
        favourites_file: tmp.join("favourites.toml"),
    };

    let assert_alpha = |label: &str, entries: &[MenuAppEntry]| {
        let titles: Vec<String> = entries.iter().map(|e| e.title.to_lowercase()).collect();
        let mut expected = titles.clone();
        expected.sort();
        assert_eq!(titles, expected, "{label} entries not sorted A-Z: {titles:?}");
    };

    let all_live = filter_menu_entries(&ctx, true, MenuCategory::AllApplications, "");
    assert_alpha("AllApplications (live)", &all_live);
    assert_eq!(all_live.first().unwrap().title, "alacritty");
    assert_eq!(all_live.last().unwrap().title, "Zed Editor");
    assert!(
        all_live.iter().position(|e| e.title == "Appearance").unwrap()
            < all_live.iter().position(|e| e.title == "Aronnax Files").unwrap()
    );
    assert!(
        all_live.iter().position(|e| e.title == "Blender").unwrap()
            < all_live.iter().position(|e| e.title == "Bluetooth").unwrap()
    );

    for &cat in MenuCategory::ALL {
        if cat == MenuCategory::RecentFiles {
            continue;
        }
        let entries = filter_menu_entries(&ctx, true, cat, "");
        assert_alpha(cat.label(), &entries);
    }

    let mut reversed = all_live.clone();
    reversed.reverse();
    let cached_all = filter_cached_menu_entries(&reversed, &[], MenuCategory::AllApplications, "");
    assert_alpha("filter_cached_menu_entries(reversed)", &cached_all);

    // Recent Files stays chronological (most recent first), NOT alphabetical.
    let recents = filter_menu_entries(&ctx, true, MenuCategory::RecentFiles, "");
    assert_eq!(recents.len(), 2);
    assert_eq!(recents[0].title, "ZebraNewest.txt");
    assert_eq!(recents[1].title, "AlphaOld.txt");

    let _ = fs::remove_dir_all(&tmp);
}
