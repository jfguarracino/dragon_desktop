//! Live taskbar window list, virtual workspace snapshots, and Alt+Tab switcher TSV state.

use crate::config::{runtime_file_path, write_sanitized_tsv};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

/// Event kind published alongside live workspace snapshots from `libbesos-wm.so`
/// to `libbesos-desktop-icons.so`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceEventKind {
    Sync,
    Switch,
    Boundary,
    OverviewToggle,
    OverviewClose,
}

impl WorkspaceEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sync => "sync",
            Self::Switch => "switch",
            Self::Boundary => "boundary",
            Self::OverviewToggle => "overview_toggle",
            Self::OverviewClose => "overview_close",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "switch" => Self::Switch,
            "boundary" => Self::Boundary,
            "overview_toggle" => Self::OverviewToggle,
            "overview_close" => Self::OverviewClose,
            _ => Self::Sync,
        }
    }
}

/// Live window geometry and metadata across all workspaces for Workspace Overview miniatures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceWindowSnapshot {
    pub dsurf_id: usize,
    pub workspace: usize,
    pub minimized: bool,
    pub active: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub icon_stem: String,
    pub app_id: String,
    pub title: String,
}

/// Full live state of all virtual workspaces published by `libbesos-wm.so`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceStateSnapshot {
    pub current_workspace: usize,
    pub num_workspaces: usize,
    pub event_seq: u64,
    pub event_kind: WorkspaceEventKind,
    pub from_workspace: usize,
    pub slide_dir: i32,
    pub output_width: i32,
    pub output_height: i32,
    pub windows: Vec<WorkspaceWindowSnapshot>,
}

impl Default for WorkspaceStateSnapshot {
    fn default() -> Self {
        Self {
            current_workspace: 0,
            num_workspaces: 4,
            event_seq: 0,
            event_kind: WorkspaceEventKind::Sync,
            from_workspace: 0,
            slide_dir: 0,
            output_width: 1280,
            output_height: 800,
            windows: Vec::new(),
        }
    }
}

/// Live window metadata published by `libdragon_wm.so` for the panel & floating dock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskbarWindowEntry {
    pub dsurf_id: usize,
    pub title: String,
    pub app_id: String,
    pub icon_stem: String,
    pub minimized: bool,
    pub active: bool,
    pub maximized: bool,
    pub workspace: usize,
}

/// Returns `true` if any visible (non-minimized) window on the active workspace is maximized.
pub fn has_visible_maximized_window(windows: &[TaskbarWindowEntry]) -> bool {
    windows.iter().any(|w| w.maximized && !w.minimized)
}

/// One window entry inside the active `Alt+Tab` Window Switcher HUD for the current workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSwitcherEntry {
    pub dsurf_id: usize,
    pub minimized: bool,
    pub icon_stem: String,
    pub app_id: String,
    pub title: String,
}

/// Live `Alt+Tab` Window Switcher HUD state published by `libbesos-wm.so`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowSwitcherSnapshot {
    pub active: bool,
    pub seq: u64,
    pub workspace: usize,
    pub selected_index: usize,
    pub windows: Vec<WindowSwitcherEntry>,
}

/// Maps a Wayland `app_id` and/or window `title` to a BesOS PNG icon stem under `/usr/share/icons/besos/`.
pub fn resolve_window_icon_stem(app_id: &str, title: &str) -> &'static str {
    let a = app_id.trim().to_ascii_lowercase();
    let t = title.trim().to_ascii_lowercase();
    let hay = format!("{} {}", a, t);

    if hay.contains("aronnax") || hay.contains("files") {
        return "icon-aronnax";
    }
    if hay.contains("terminal") {
        return "icon-terminal";
    }
    if hay.contains("bes-store") || hay.contains("bes store") {
        return "icon-bes-store";
    }
    if hay.contains("bes-camera") || t == "camera" || a == "camera" {
        return "icon-camera";
    }
    if hay.contains("bes-editor") || hay.contains("text editor") {
        return "icon-editor";
    }
    if hay.contains("bes-audio") || hay.contains("sound settings") {
        return "icon-audio";
    }
    if hay.contains("bes-network") || hay.contains("network settings") {
        return "icon-network";
    }
    if hay.contains("bes-bluetooth") || hay.contains("bluetooth") {
        return "icon-bluetooth";
    }
    if hay.contains("bes-appearance") || t == "appearance" {
        return "icon-appearance";
    }

    const PATTERNS: &[(&[&str], &str)] = &[
        (&["bes-display", "display settings"], "icon-display"),
        (&["bes-taskbar", "taskbar"], "icon-taskbar"),
        (&["bes-redshift", "redshift"], "icon-redshift"),
        (&["bes-system-monitor", "system monitor"], "icon-system-monitor"),
        (&["bes-hardware", "hardware"], "icon-hardware"),
        (&["bes-update", "update manager"], "icon-update-manager"),
        (&["bes-users", "users & accounts"], "icon-users"),
        (&["bes-installer", "install besos"], "icon-install-besos"),
        (&["firefox"], "app-firefox"),
        (&["vlc"], "app-vlc"),
        (&["gimp"], "app-gimp"),
        (&["libreoffice"], "app-libreoffice"),
        (&["audacity"], "app-audacity"),
    ];
    for &(needles, stem) in PATTERNS {
        if needles.iter().any(|n| hay.contains(n)) {
            return stem;
        }
    }
    "icon-app-generic"
}

fn parse_bool_flag(s: &str) -> bool {
    s == "1" || s.eq_ignore_ascii_case("true")
}

fn append_window_meta_tsv(out: &mut String, icon_stem: &str, app_id: &str, title: &str) {
    write_sanitized_tsv(out, icon_stem);
    out.push('\t');
    write_sanitized_tsv(out, app_id);
    out.push('\t');
    write_sanitized_tsv(out, title);
    out.push('\n');
}

fn resolve_window_title_and_icon(
    icon_s: &str,
    app_s: &str,
    title_s: &str,
) -> (String, String) {
    let title = if !title_s.is_empty() {
        title_s.to_string()
    } else if !app_s.is_empty() {
        app_s.to_string()
    } else {
        "Window".to_string()
    };
    let icon_stem = if icon_s.is_empty() {
        resolve_window_icon_stem(app_s, &title).to_string()
    } else {
        icon_s.to_string()
    };
    (title, icon_stem)
}

/// Returns the runtime TSV path used to publish open/minimized windows from `libbesos-wm.so`
/// to `libbesos-desktop-icons.so`.
pub fn taskbar_windows_path() -> PathBuf {
    runtime_file_path("BESOS_TASKBAR_WINDOWS_PATH", "besos-taskbar-windows.tsv")
}

/// Serializes tracked taskbar windows into a deterministic single-line-per-window TSV format.
pub fn serialize_taskbar_windows(entries: &[TaskbarWindowEntry]) -> String {
    let mut out = String::with_capacity(entries.len() * 64);
    for e in entries {
        let _ = write!(
            out,
            "{}\t{}\t{}\t{}\t{}\t",
            e.dsurf_id,
            i32::from(e.minimized),
            i32::from(e.active),
            i32::from(e.maximized),
            e.workspace,
        );
        append_window_meta_tsv(&mut out, &e.icon_stem, &e.app_id, &e.title);
    }
    out
}

/// Parses the TSV window list written by `libdragon_wm.so` (supports both 8-column format
/// with `maximized` flag and legacy 7-column payloads).
pub fn parse_taskbar_windows(raw: &str) -> Vec<TaskbarWindowEntry> {
    let mut out = Vec::new();
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let cols: Vec<&str> = line.split('\t').collect();
        let (id_s, min_s, act_s, max_s, ws_s, icon_s, app_s, title_s) = if cols.len() >= 8 {
            (cols[0], cols[1], cols[2], Some(cols[3]), cols[4], cols[5], cols[6], cols[7])
        } else if cols.len() >= 6 {
            let title = cols.get(6).copied().unwrap_or("");
            (cols[0], cols[1], cols[2], None, cols[3], cols[4], cols[5], title)
        } else {
            continue;
        };
        let Ok(dsurf_id) = id_s.parse::<usize>() else { continue };
        if dsurf_id == 0 {
            continue;
        }
        let (title, icon_stem) = resolve_window_title_and_icon(icon_s, app_s, title_s);
        out.push(TaskbarWindowEntry {
            dsurf_id,
            title,
            app_id: app_s.to_string(),
            icon_stem,
            minimized: parse_bool_flag(min_s),
            active: parse_bool_flag(act_s),
            maximized: max_s.is_some_and(parse_bool_flag),
            workspace: ws_s.parse().unwrap_or(0),
        });
    }
    out
}

/// Loads the latest published open/minimized taskbar window entries from disk.
pub fn load_taskbar_windows() -> Vec<TaskbarWindowEntry> {
    fs::read_to_string(taskbar_windows_path())
        .map(|raw| parse_taskbar_windows(&raw))
        .unwrap_or_default()
}

/// Returns the runtime TSV path used to publish full multi-workspace state + window geometry
/// from `libbesos-wm.so` to `libbesos-desktop-icons.so`.
pub fn workspace_state_path() -> PathBuf {
    runtime_file_path("BESOS_WORKSPACES_PATH", "besos-workspaces.tsv")
}

/// Serializes full workspace state and per-workspace window snapshots into a compact TSV payload.
pub fn serialize_workspace_state(snap: &WorkspaceStateSnapshot) -> String {
    let mut out = String::with_capacity(96 + snap.windows.len() * 80);
    let _ = writeln!(
        out,
        "STATE\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        snap.current_workspace,
        snap.num_workspaces.max(1),
        snap.event_seq,
        snap.event_kind.as_str(),
        snap.from_workspace,
        snap.slide_dir,
        snap.output_width.max(320),
        snap.output_height.max(240),
    );
    for w in &snap.windows {
        let _ = write!(
            out,
            "WIN\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t",
            w.dsurf_id,
            w.workspace,
            i32::from(w.minimized),
            i32::from(w.active),
            w.x,
            w.y,
            w.width.max(1),
            w.height.max(1),
        );
        append_window_meta_tsv(&mut out, &w.icon_stem, &w.app_id, &w.title);
    }
    out
}

/// Parses a workspace state snapshot previously produced by [`serialize_workspace_state`].
pub fn parse_workspace_state(raw: &str) -> Option<WorkspaceStateSnapshot> {
    let mut snap = WorkspaceStateSnapshot::default();
    let mut saw_header = false;
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(rest) = line.strip_prefix("STATE\t") {
            let mut p = rest.split('\t');
            let (Some(p0), Some(p1), Some(p2), Some(p3), Some(p4), Some(p5), Some(p6), Some(p7)) =
                (p.next(), p.next(), p.next(), p.next(), p.next(), p.next(), p.next(), p.next())
            else {
                continue;
            };
            snap.current_workspace = p0.parse().unwrap_or(0);
            snap.num_workspaces = p1.parse::<usize>().unwrap_or(4).max(1);
            snap.event_seq = p2.parse().unwrap_or(0);
            snap.event_kind = WorkspaceEventKind::parse(p3);
            snap.from_workspace = p4.parse().unwrap_or(0);
            snap.slide_dir = p5.parse().unwrap_or(0);
            snap.output_width = p6.parse::<i32>().unwrap_or(1280).max(320);
            snap.output_height = p7.parse::<i32>().unwrap_or(800).max(240);
            saw_header = true;
        } else if let Some(rest) = line.strip_prefix("WIN\t") {
            let mut p = rest.splitn(11, '\t');
            let (
                Some(id_s), Some(ws_s), Some(min_s), Some(act_s), Some(x_s),
                Some(y_s), Some(w_s), Some(h_s), Some(icon_s), Some(app_s),
            ) = (
                p.next(), p.next(), p.next(), p.next(), p.next(),
                p.next(), p.next(), p.next(), p.next(), p.next(),
            ) else {
                continue;
            };
            let title_s = p.next().unwrap_or("");
            let Ok(dsurf_id) = id_s.parse::<usize>() else { continue };
            if dsurf_id == 0 {
                continue;
            }
            let (title, icon_stem) = resolve_window_title_and_icon(icon_s, app_s, title_s);
            snap.windows.push(WorkspaceWindowSnapshot {
                dsurf_id,
                workspace: ws_s.parse().unwrap_or(0),
                minimized: parse_bool_flag(min_s),
                active: parse_bool_flag(act_s),
                x: x_s.parse().unwrap_or(0),
                y: y_s.parse().unwrap_or(0),
                width: w_s.parse::<i32>().unwrap_or(640).max(1),
                height: h_s.parse::<i32>().unwrap_or(420).max(1),
                icon_stem,
                app_id: app_s.to_string(),
                title,
            });
        }
    }
    saw_header.then_some(snap)
}

/// Loads the latest published workspace state snapshot from disk.
pub fn load_workspace_state() -> Option<WorkspaceStateSnapshot> {
    let raw = fs::read_to_string(workspace_state_path()).ok()?;
    parse_workspace_state(&raw)
}

/// Returns the runtime TSV path used to publish live `Alt+Tab` switcher HUD state.
pub fn switcher_state_path() -> PathBuf {
    runtime_file_path("BESOS_SWITCHER_PATH", "besos-switcher.tsv")
}

/// Serializes the live `Alt+Tab` switcher snapshot into a compact TSV payload.
pub fn serialize_switcher_state(snap: &WindowSwitcherSnapshot) -> String {
    let mut out = String::with_capacity(64 + snap.windows.len() * 64);
    let _ = writeln!(
        out,
        "SWITCHER\t{}\t{}\t{}\t{}",
        i32::from(snap.active),
        snap.seq,
        snap.workspace,
        snap.selected_index,
    );
    for w in &snap.windows {
        let _ = write!(out, "ITEM\t{}\t{}\t", w.dsurf_id, i32::from(w.minimized));
        append_window_meta_tsv(&mut out, &w.icon_stem, &w.app_id, &w.title);
    }
    out
}

/// Parses an `Alt+Tab` switcher snapshot previously produced by [`serialize_switcher_state`].
pub fn parse_switcher_state(raw: &str) -> Option<WindowSwitcherSnapshot> {
    let mut snap = WindowSwitcherSnapshot::default();
    let mut saw_header = false;
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(rest) = line.strip_prefix("SWITCHER\t") {
            let mut p = rest.split('\t');
            let (Some(p0), Some(p1), Some(p2), Some(p3)) =
                (p.next(), p.next(), p.next(), p.next())
            else {
                continue;
            };
            snap.active = parse_bool_flag(p0);
            snap.seq = p1.parse().unwrap_or(0);
            snap.workspace = p2.parse().unwrap_or(0);
            snap.selected_index = p3.parse().unwrap_or(0);
            saw_header = true;
        } else if let Some(rest) = line.strip_prefix("ITEM\t") {
            let mut p = rest.splitn(5, '\t');
            let (Some(id_s), Some(min_s), Some(icon_s), Some(app_s)) =
                (p.next(), p.next(), p.next(), p.next())
            else {
                continue;
            };
            let title_s = p.next().unwrap_or("");
            let Ok(dsurf_id) = id_s.parse::<usize>() else { continue };
            if dsurf_id == 0 {
                continue;
            }
            let (title, icon_stem) = resolve_window_title_and_icon(icon_s, app_s, title_s);
            snap.windows.push(WindowSwitcherEntry {
                dsurf_id,
                minimized: parse_bool_flag(min_s),
                icon_stem,
                app_id: app_s.to_string(),
                title,
            });
        }
    }
    if saw_header {
        snap.selected_index = if snap.windows.is_empty() {
            0
        } else {
            snap.selected_index.min(snap.windows.len() - 1)
        };
        Some(snap)
    } else {
        None
    }
}

/// Loads the latest published `Alt+Tab` switcher snapshot from disk.
pub fn load_switcher_state() -> Option<WindowSwitcherSnapshot> {
    let raw = fs::read_to_string(switcher_state_path()).ok()?;
    parse_switcher_state(&raw)
}
