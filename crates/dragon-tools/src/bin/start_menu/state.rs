//! Shared launcher state, single-instance PID management, and catalog/icon helpers.

use std::cell::RefCell;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr;

use dragon_ui::gtk_sys::{cstr, gtk_label_set_text, gtk_main_quit, load_scaled_icon_widget};
use dragon_common::menu_catalog::{
    discover_menu_apps, MenuAppEntry, MenuCatalogContext, MenuCategory,
};
use dragon_common::sys::{current_uid, send_signal};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherFocusPane {
    Entries,
    Categories,
    Lock,
    Power,
}

pub struct LauncherState {
    pub is_dock: bool,
    pub selected_cat: MenuCategory,
    pub search_query: String,
    pub updating_search: bool,
    pub focus_pane: LauncherFocusPane,
    pub selected_entry_idx: usize,
    pub entry_cols: usize,
    pub search_entry: *mut c_void,
    pub cat_buttons: Vec<*mut c_void>,
    pub entry_buttons: Vec<*mut c_void>,
    pub store_button: *mut c_void,
    pub btn_lock: *mut c_void,
    pub btn_power: *mut c_void,
    pub content_scrolled: *mut c_void,
    pub lbl_section: *mut c_void,
    pub content_host: *mut c_void,
    pub active_content_widget: *mut c_void,
    pub lbl_status: *mut c_void,
    pub current_entries: Vec<MenuAppEntry>,
}

impl LauncherState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        is_dock: bool,
        search_entry: *mut c_void,
        cat_buttons: Vec<*mut c_void>,
        btn_lock: *mut c_void,
        btn_power: *mut c_void,
        content_scrolled: *mut c_void,
        lbl_section: *mut c_void,
        content_host: *mut c_void,
        lbl_status: *mut c_void,
    ) -> Self {
        Self {
            is_dock,
            selected_cat: MenuCategory::AllApplications,
            search_query: String::new(),
            updating_search: false,
            focus_pane: LauncherFocusPane::Entries,
            selected_entry_idx: 0,
            entry_cols: if is_dock { 4 } else { 1 },
            search_entry,
            cat_buttons,
            entry_buttons: Vec::new(),
            store_button: ptr::null_mut(),
            btn_lock,
            btn_power,
            content_scrolled,
            lbl_section,
            content_host,
            active_content_widget: ptr::null_mut(),
            lbl_status,
            current_entries: Vec::new(),
        }
    }
}

thread_local! {
    static LAUNCHER: RefCell<Option<LauncherState>> = const { RefCell::new(None) };
}

pub fn set_launcher_state(state: LauncherState) {
    LAUNCHER.with(|cell| {
        *cell.borrow_mut() = Some(state);
    });
}

pub fn with_launcher<R>(f: impl FnOnce(&LauncherState) -> R) -> Option<R> {
    LAUNCHER.with(|cell| cell.try_borrow().ok()?.as_ref().map(f))
}

pub fn try_with_launcher_mut<R>(f: impl FnOnce(&mut LauncherState) -> R) -> Option<R> {
    LAUNCHER.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn cloned_launcher_entry(idx: usize) -> Option<MenuAppEntry> {
    with_launcher(|s| s.current_entries.get(idx).cloned()).flatten()
}

pub fn set_launcher_status(msg: &str) {
    let lbl = with_launcher(|s| s.lbl_status).unwrap_or(ptr::null_mut());
    if !lbl.is_null() {
        unsafe {
            gtk_label_set_text(lbl, cstr(msg).as_ptr());
        }
    }
}

/// Steps keyboard selection inside the entry grid/list; returns `None` when pressing Left
/// at the left edge to signal crossing into the Categories sidebar pane.
pub fn step_entry_grid_selection(
    cur: usize,
    total: usize,
    cols: usize,
    dx: i32,
    dy: i32,
) -> Option<usize> {
    if total == 0 {
        return None;
    }
    let cols = cols.max(1);
    let idx = cur.min(total - 1);
    if dx < 0 {
        if idx.is_multiple_of(cols) {
            return None;
        }
        return Some(idx - 1);
    }
    if dx > 0 {
        return Some((idx + 1).min(total - 1));
    }
    if dy < 0 {
        return Some(idx.saturating_sub(cols));
    }
    if dy > 0 {
        return Some((idx + cols).min(total - 1));
    }
    Some(idx)
}

pub fn pid_file_path() -> PathBuf {
    if let Ok(xdg_rt) = std::env::var("XDG_RUNTIME_DIR") {
        let dir = Path::new(&xdg_rt);
        if dir.exists() {
            return dir.join("besos-start-menu.pid");
        }
    }
    std::env::temp_dir().join(format!("besos-start-menu-{}.pid", current_uid()))
}

pub fn handle_single_instance_toggle(toggle: bool) -> bool {
    let pid_path = pid_file_path();
    if let Ok(raw) = fs::read_to_string(&pid_path) {
        if let Ok(existing_pid) = raw.trim().parse::<i32>() {
            let is_start_menu = fs::read(format!("/proc/{}/cmdline", existing_pid))
                .map(|bytes| String::from_utf8_lossy(&bytes).contains("bes-start-menu"))
                .unwrap_or(false);
            if existing_pid > 1 && is_start_menu && send_signal(existing_pid, 0) && toggle {
                let _ = send_signal(existing_pid, 15);
                let _ = fs::remove_file(&pid_path);
                return true;
            }
        }
    }
    let _ = fs::write(&pid_path, format!("{}\n", std::process::id()));
    false
}

pub fn cleanup_pid_file() {
    let _ = fs::remove_file(pid_file_path());
}

pub unsafe fn quit_launcher() {
    cleanup_pid_file();
    gtk_main_quit();
}

pub fn is_live_iso_session() -> bool {
    let user_live_desktop = std::env::var("HOME")
        .map(|h| Path::new(&h).join("Desktop/install-besos.desktop").exists())
        .unwrap_or(false);
    Path::new("/run/besos-live").exists()
        || user_live_desktop
        || Path::new("/root/Desktop/install-besos.desktop").exists()
}

pub fn find_menu_app_by_id(app_id: &str) -> Option<MenuAppEntry> {
    let ctx = MenuCatalogContext::live_default();
    discover_menu_apps(&ctx, is_live_iso_session())
        .into_iter()
        .find(|a| a.app_id == app_id || a.title.eq_ignore_ascii_case(app_id))
}

pub fn load_entry_icon(entry: &MenuAppEntry, size_px: i32) -> Option<*mut c_void> {
    let svg = format!("{}.svg", entry.icon_stem);
    let png = format!("{}.png", entry.icon_stem);
    let (fallback_svg, fallback_png) = if entry.is_recent_file {
        ("icon-recent-file.svg", "icon-recent-file.png")
    } else {
        ("icon-app-generic.svg", "icon-app-generic.png")
    };
    load_scaled_icon_widget(
        &[svg.as_str(), png.as_str(), fallback_svg, fallback_png],
        size_px,
    )
}

pub fn load_category_icon(cat: MenuCategory, size_px: i32) -> Option<*mut c_void> {
    let svg = format!("{}.svg", cat.icon_stem());
    let png = format!("{}.png", cat.icon_stem());
    load_scaled_icon_widget(&[svg.as_str(), png.as_str()], size_px)
}
