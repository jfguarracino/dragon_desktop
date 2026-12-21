use dragon_ui::theme_model::BesTheme;
use dragon_common::menu_catalog::MenuCategory;
use clap::Parser;

use crate::css::build_launcher_theme_css;
use crate::state::step_entry_grid_selection;
use crate::Cli;

#[test]
fn test_launcher_css_includes_sidebar_and_borderless_dock_tiles() {
    let theme = BesTheme::default();
    let css = build_launcher_theme_css(&theme);
    assert!(css.contains(".menu-sidebar"));
    assert!(css.contains("cat-btn-active"));
    assert!(css.contains(".section-banner"));
    assert!(css.contains(".lock-launcher-btn"));
    assert!(css.contains(".power-launcher-btn"));
    assert!(css.contains(".launcher-window-frameless"));
    assert!(css.contains(".launcher-card"));
    assert!(css.contains("border-radius: 12px;"));
    assert!(css.contains(".kbd-selected"));
    let tile_section = css
        .split("button.grid-tile-btn, button.grid-tile-btn:backdrop")
        .nth(1)
        .unwrap();
    assert!(tile_section.contains("background-color: transparent;"));
    assert!(tile_section.contains("border: none;"));
}

#[test]
fn test_launcher_grid_arrow_navigation_stepping() {
    // 4-column Launchpad grid with 10 items:
    assert_eq!(step_entry_grid_selection(0, 10, 4, 1, 0), Some(1));
    assert_eq!(step_entry_grid_selection(0, 10, 4, 0, 1), Some(4));
    assert_eq!(step_entry_grid_selection(5, 10, 4, -1, 0), Some(4));
    assert_eq!(step_entry_grid_selection(4, 10, 4, -1, 0), None);
    assert_eq!(step_entry_grid_selection(4, 10, 4, 0, -1), Some(0));
    assert_eq!(step_entry_grid_selection(8, 10, 4, 0, 1), Some(9));
    // 1-column Taskbar list:
    assert_eq!(step_entry_grid_selection(2, 6, 1, 0, 1), Some(3));
    assert_eq!(step_entry_grid_selection(2, 6, 1, -1, 0), None);
}

#[test]
fn test_category_icons_and_cli_parsing() {
    assert_eq!(MenuCategory::ALL.len(), 11);
    let dock_cli = Cli::try_parse_from(["bes-start-menu", "--mode", "dock"]).unwrap();
    assert_eq!(dock_cli.mode.as_deref(), Some("dock"));
}
