//! Desktop `.desktop` shortcut creation and core BesOS app lookup helpers.

use crate::menu_catalog::{MenuAppEntry, MenuCatalogContext};
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

fn sanitize_desktop_filename(app_id: &str) -> String {
    let out: String = app_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                ch
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = out.trim_matches(['.', '-']);
    if trimmed.is_empty() {
        "besos-app".to_string()
    } else {
        trimmed.to_string()
    }
}

fn format_exec_line(command: &str, args: &[String]) -> String {
    std::iter::once(command)
        .chain(args.iter().map(String::as_str))
        .map(|tok| {
            if tok.contains(' ') {
                format!("\"{}\"", tok.replace('"', "\\\""))
            } else {
                tok.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Creates an executable FreeDesktop `.desktop` launcher in `home_dir/Desktop` for `entry`.
pub fn create_desktop_launcher(home_dir: &Path, entry: &MenuAppEntry) -> io::Result<PathBuf> {
    let desktop_dir = home_dir.join("Desktop");
    fs::create_dir_all(&desktop_dir)?;
    let stem = sanitize_desktop_filename(&entry.app_id);
    let target = desktop_dir.join(format!("{}.desktop", stem));

    let svg_icon = format!("/usr/share/icons/besos/{}.svg", entry.icon_stem);
    let png_icon = format!("/usr/share/icons/besos/{}.png", entry.icon_stem);
    let icon_val = if Path::new(&svg_icon).exists() {
        svg_icon
    } else if Path::new(&png_icon).exists() {
        png_icon
    } else {
        entry.icon_stem.clone()
    };

    let exec_line = format_exec_line(&entry.command, &entry.args).replace(['\r', '\n'], " ");
    let icon_clean = icon_val.replace(['\r', '\n'], "");
    let content = format!(
        "[Desktop Entry]\nVersion=1.0\nType=Application\nName={}\nComment={}\nExec={}\nIcon={}\nTerminal=false\nCategories=Utility;\nX-BesOS-AppId={}\n",
        entry.title.replace(['\r', '\n'], " "),
        entry.subtitle.replace(['\r', '\n'], " "),
        exec_line,
        icon_clean,
        entry.app_id.replace(['\r', '\n'], ""),
    );
    fs::write(&target, content)?;
    let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o755));
    Ok(target)
}

/// Returns `true` if `app_id` is a protected core BesOS system application that cannot
/// be uninstalled via the desktop launcher context menu.
pub fn is_core_besos_app(app_id: &str) -> bool {
    matches!(
        app_id,
        "install-besos"
            | "aronnax"
            | "bes-terminal"
            | "weston-terminal"
            | "bes-store"
            | "bes-update-manager"
            | "bes-appearance"
            | "bes-display"
            | "bes-taskbar"
            | "bes-system-monitor"
            | "bes-hardware"
            | "bes-redshift"
            | "bes-bluetooth"
            | "bes-network"
            | "bes-audio"
            | "bes-camera"
            | "bes-editor"
            | "bes-users"
    )
}

/// Locates the backing `.desktop` file path for `app_id`, if one exists on disk.
pub fn find_desktop_file_for_app(ctx: &MenuCatalogContext, app_id: &str) -> Option<PathBuf> {
    let fname = format!("{}.desktop", app_id);
    for dir in &ctx.app_dirs {
        let cand = dir.join(&fname);
        if cand.is_file() {
            return Some(cand);
        }
    }
    let flatpak_dir = Path::new("/var/lib/flatpak/exports/share/applications").join(&fname);
    flatpak_dir.is_file().then_some(flatpak_dir)
}
