//! Dynamic right-click context menu item builders for desktop, files, taskbar/dock, and Start Menu.

use super::context::{CtxAction, CtxMenuItem};
use crate::desktop_items::{DesktopItem, DesktopItemKind};
use dragon_common::desktop_actions::{list_open_with_apps, PinnedAppEntry};
use dragon_common::menu_catalog::MenuAppEntry;
use dragon_common::paths::resolve_icon_best;
use dragon_common::window_layout::TaskbarWindowEntry;
use std::path::{Path, PathBuf};

/// Builds the context menu for right-clicking empty desktop wallpaper.
pub fn build_desktop_bg_ctx_items(desktop_dir: &Path, has_clipboard: bool) -> Vec<CtxMenuItem> {
    let dir = desktop_dir.to_path_buf();
    vec![
        CtxMenuItem::new("New Folder", CtxAction::NewFolder(dir.clone()))
            .with_icon(resolve_icon_best("icon-folder")),
        CtxMenuItem::new("New Text Document", CtxAction::NewTextFile(dir.clone()))
            .with_icon(resolve_icon_best("icon-editor")),
        CtxMenuItem::new("Paste", CtxAction::PasteInto(dir.clone()))
            .with_enabled(has_clipboard)
            .with_sep(),
        CtxMenuItem::new("Open in Terminal", CtxAction::OpenInTerminal(dir.clone()))
            .with_icon(resolve_icon_best("icon-terminal"))
            .with_sep(),
        CtxMenuItem::new("Open Desktop in Aronnax", CtxAction::OpenInAronnax(dir))
            .with_icon(resolve_icon_best("icon-aronnax")),
        CtxMenuItem::new("Appearance", CtxAction::OpenAppearance)
            .with_icon(resolve_icon_best("icon-appearance"))
            .with_sep(),
        CtxMenuItem::new("Display Settings", CtxAction::OpenDisplaySettings)
            .with_icon(resolve_icon_best("icon-display")),
        CtxMenuItem::new("Taskbar & Dock Settings", CtxAction::OpenTaskbarSettings)
            .with_icon(resolve_icon_best("icon-taskbar")),
    ]
}

/// Builds the context menu for right-clicking any desktop icon, file, folder, or Trash bin.
pub fn build_desktop_item_ctx_items(
    item: &DesktopItem,
    desktop_dir: &Path,
    has_clipboard: bool,
    trash_non_empty: bool,
    builtin_pinned: bool,
) -> Vec<CtxMenuItem> {
    match &item.kind {
        DesktopItemKind::Trash => {
            let home = std::env::var("HOME")
                .ok()
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/root"));
            let trash_dir = home.join(".local/share/Trash/files");
            vec![
                CtxMenuItem::new("Open Trash", CtxAction::OpenTrash)
                    .with_icon(resolve_icon_best("icon-trash")),
                CtxMenuItem::new("Empty Trash", CtxAction::EmptyTrash)
                    .with_enabled(trash_non_empty),
                CtxMenuItem::new("Properties", CtxAction::FileProperties(trash_dir)).with_sep(),
            ]
        }
        DesktopItemKind::BuiltinApp {
            app_id,
            command,
            desktop_file,
        } => {
            let icon_stem = match app_id.as_str() {
                "install-besos" => "icon-install-besos",
                "bes-store" => "icon-bes-store",
                "bes-update-manager" => "icon-update-manager",
                _ => "icon-app-generic",
            };
            let pin_lbl = if builtin_pinned {
                "Unpin from Taskbar / Dock"
            } else {
                "Pin to Taskbar / Dock"
            };
            let mut out = vec![
                CtxMenuItem::new("Open", CtxAction::OpenDesktopItem(item.id.clone()))
                    .with_icon(resolve_icon_best(icon_stem)),
                CtxMenuItem::new(
                    pin_lbl,
                    CtxAction::PinOrUnpinBuiltinApp {
                        app_id: app_id.clone(),
                        title: item.display_name.clone(),
                        command: command.clone(),
                        icon_stem: icon_stem.to_string(),
                    },
                )
                .with_icon(resolve_icon_best("icon-taskbar")),
            ];
            if let Some(df) = desktop_file {
                out.push(CtxMenuItem::new("Copy", CtxAction::CopyPath(df.clone())).with_sep());
                out.push(
                    CtxMenuItem::new("Paste", CtxAction::PasteInto(desktop_dir.to_path_buf()))
                        .with_enabled(has_clipboard),
                );
            } else {
                out.push(
                    CtxMenuItem::new("Paste", CtxAction::PasteInto(desktop_dir.to_path_buf()))
                        .with_enabled(has_clipboard)
                        .with_sep(),
                );
            }
            out.push(
                CtxMenuItem::new("Properties", CtxAction::AppProperties(app_id.clone())).with_sep(),
            );
            out
        }
        DesktopItemKind::Directory { path } => {
            let folder_icon = resolve_icon_best("icon-folder");
            build_fs_entry_ctx_items(
                item,
                path,
                Some(folder_icon.as_str()),
                "Paste into Folder",
                path.clone(),
                has_clipboard,
            )
        }
        DesktopItemKind::File { path } | DesktopItemKind::DesktopLauncher { path, .. } => {
            build_fs_entry_ctx_items(
                item,
                path,
                None,
                "Paste",
                desktop_dir.to_path_buf(),
                has_clipboard,
            )
        }
    }
}

fn build_fs_entry_ctx_items(
    item: &DesktopItem,
    path: &Path,
    open_icon: Option<&str>,
    paste_label: &str,
    paste_dest: PathBuf,
    has_clipboard: bool,
) -> Vec<CtxMenuItem> {
    let mut open_row = CtxMenuItem::new("Open", CtxAction::OpenDesktopItem(item.id.clone()));
    if let Some(icon) = open_icon {
        open_row = open_row.with_icon(icon);
    }
    vec![
        open_row,
        CtxMenuItem::new("Open With", CtxAction::OpenWithSubmenu(path.to_path_buf())).with_submenu(),
        CtxMenuItem::new("Cut", CtxAction::CutPath(path.to_path_buf())).with_sep(),
        CtxMenuItem::new("Copy", CtxAction::CopyPath(path.to_path_buf())),
        CtxMenuItem::new(paste_label, CtxAction::PasteInto(paste_dest)).with_enabled(has_clipboard),
        CtxMenuItem::new("Duplicate", CtxAction::DuplicatePath(path.to_path_buf())).with_sep(),
        CtxMenuItem::new("Move to Trash", CtxAction::MoveToTrash(path.to_path_buf()))
            .with_icon(resolve_icon_best("icon-trash")),
        CtxMenuItem::new("Properties", CtxAction::FileProperties(path.to_path_buf())).with_sep(),
    ]
}

/// Builds the cascading **"Open With ▸"** submenu entries for `path`.
pub fn build_open_with_submenu_items(path: &Path) -> Vec<CtxMenuItem> {
    list_open_with_apps(path)
        .into_iter()
        .map(|app| {
            CtxMenuItem::new(
                app.title,
                CtxAction::OpenWithApp {
                    command: app.command,
                    args: app.args,
                    working_dir: app.working_dir,
                },
            )
            .with_icon(resolve_icon_best(&app.icon_stem))
        })
        .collect()
}

/// Builds the context menu for right-clicking anywhere on the Taskbar or Floating Dock.
pub fn build_taskbar_ctx_items(
    pinned_hit: Option<&PinnedAppEntry>,
    win_hit: Option<&TaskbarWindowEntry>,
) -> Vec<CtxMenuItem> {
    let mut items = Vec::new();
    if let Some(pin) = pinned_hit {
        items.push(
            CtxMenuItem::new(
                format!("Open {}", pin.title),
                CtxAction::OpenApp {
                    command: pin.command.clone(),
                    args: pin.args.clone(),
                },
            )
            .with_icon(resolve_icon_best(&pin.icon_stem)),
        );
        items.push(CtxMenuItem::new(
            "Unpin from Taskbar / Dock",
            CtxAction::UnpinTaskbarApp(pin.app_id.clone()),
        ));
        items.push(
            CtxMenuItem::new("Taskbar & Dock Settings", CtxAction::OpenTaskbarSettings)
                .with_icon(resolve_icon_best("icon-taskbar"))
                .with_sep(),
        );
        return items;
    }

    if let Some(win) = win_hit {
        let toggle_lbl = if win.minimized {
            "Restore Window"
        } else {
            "Minimize Window"
        };
        items.push(CtxMenuItem::new(
            toggle_lbl,
            CtxAction::ToggleWindow(win.dsurf_id),
        ));
        items.push(CtxMenuItem::new(
            "Close Window",
            CtxAction::CloseWindow(win.dsurf_id),
        ));
        items.push(
            CtxMenuItem::new("Taskbar & Dock Settings", CtxAction::OpenTaskbarSettings)
                .with_icon(resolve_icon_best("icon-taskbar"))
                .with_sep(),
        );
        return items;
    }

    vec![
        CtxMenuItem::new("Taskbar & Dock Settings", CtxAction::OpenTaskbarSettings)
            .with_icon(resolve_icon_best("icon-taskbar")),
        CtxMenuItem::new("Open Applications Menu", CtxAction::OpenStartMenu)
            .with_icon(resolve_icon_best(dragon_common::paths::resolve_brand_icon_stem()))
            .with_sep(),
        CtxMenuItem::new("System Monitor", CtxAction::OpenSystemMonitor)
            .with_icon(resolve_icon_best("icon-system-monitor")),
        CtxMenuItem::new("Appearance", CtxAction::OpenAppearance)
            .with_icon(resolve_icon_best("icon-appearance"))
            .with_sep(),
        CtxMenuItem::new("Display Settings", CtxAction::OpenDisplaySettings)
            .with_icon(resolve_icon_best("icon-display")),
    ]
}

/// Builds the 5-option right-click context menu for an app icon inside the Start Menu:
/// `'Pin to Taskbar / Dock'`, `'Create Desktop Launcher'`, `'Add to Favourites'`,
/// `'Properties'`, and `'Uninstall'`.
pub fn build_start_menu_app_ctx_items(entry: &MenuAppEntry, is_pinned: bool) -> Vec<CtxMenuItem> {
    let pin_label = if is_pinned {
        "Unpin from Taskbar / Dock"
    } else {
        "Pin to Taskbar / Dock"
    };
    let fav_label = if entry.is_favourite {
        "Remove from Favourites"
    } else {
        "Add to Favourites"
    };
    vec![
        CtxMenuItem::new(pin_label, CtxAction::PinOrUnpinMenuApp(entry.clone()))
            .with_icon(resolve_icon_best("icon-taskbar")),
        CtxMenuItem::new(
            "Create Desktop Launcher",
            CtxAction::CreateDesktopLauncher(entry.clone()),
        )
        .with_icon(resolve_icon_best("icon-app-generic")),
        CtxMenuItem::new(fav_label, CtxAction::ToggleFavourite(entry.clone()))
            .with_icon(resolve_icon_best("cat-favourites")),
        CtxMenuItem::new("Properties", CtxAction::AppProperties(entry.app_id.clone())).with_sep(),
        CtxMenuItem::new("Uninstall", CtxAction::UninstallApp(entry.app_id.clone()))
            .with_icon(resolve_icon_best("icon-trash")),
    ]
}
