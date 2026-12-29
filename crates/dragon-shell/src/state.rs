//! Process-global hook state (`ShellHookState`), reentrancy guards, and signal atomics.

use crate::config::{BesBackgroundState, BesTaskbarState, BesThemeState, TrayHitRects};
use crate::desktop_drag::{DesktopDragState, DesktopPositions};
use crate::desktop_items::{DesktopItem, DoubleClickTracker};
use crate::menu::{
    CtxMenuItem, CtxMenuLayout, MenuFocusPane, CTX_HIT_NONE, DYN_CTX_W, DYN_SUB_W,
};
use crate::menu_cache::MenuCatalogCache;
use crate::panel_autohide::PanelAutohideState;
use crate::quick_settings::QuickSettingsState;
use crate::render::panel_workspaces::WorkspacePillState;
use crate::spotlight::SpotlightState;
use crate::status::LiveStatus;
use crate::wallpaper::WallpaperImageApi;
use crate::wl_call::{BesShmBuf, TrackedWlBuf, WlCoreSyms, MAX_TRACKED_WL_BUFS};
use crate::workspaces::{OverviewDragState, OverviewHit};
use crate::xdg_kbd::XkbDecoder;
use dragon_common::cairo::CairoApi;
use dragon_common::desktop_actions::PinnedAppEntry;
use dragon_common::icon_color::AronnaxIconColor;
use dragon_common::menu_catalog::{MenuAppEntry, MenuCategory};
use dragon_common::window_layout::{
    TaskbarWindowEntry, WindowSwitcherSnapshot, WorkspaceEventKind, WorkspaceStateSnapshot,
};
use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use std::time::{Instant, SystemTime};

/// Reentrancy depth counter preventing internal Cairo contexts created by
/// `librsvg-2` / `gdk-pixbuf` from re-entering our `LD_PRELOAD` `cairo_destroy` hook.
pub(crate) static INTERNAL_CAIRO_DEPTH: AtomicU32 = AtomicU32::new(0);
pub(crate) static REAL_CAIRO_DESTROY_PTR: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

pub(crate) struct InternalCairoGuard;

impl InternalCairoGuard {
    #[inline]
    pub(crate) fn enter() -> Self {
        INTERNAL_CAIRO_DEPTH.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for InternalCairoGuard {
    #[inline]
    fn drop(&mut self) {
        INTERNAL_CAIRO_DEPTH.fetch_sub(1, Ordering::Release);
    }
}

#[repr(transparent)]
struct SyncCell<T>(UnsafeCell<T>);
unsafe impl<T> Sync for SyncCell<T> {}

pub(crate) static FORCE_RELOAD: AtomicBool = AtomicBool::new(true);
#[cfg(not(test))]
pub(crate) static PENDING_PANEL_REFRESH: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub(crate) static PENDING_MENU_TOGGLE: AtomicBool = AtomicBool::new(false);

#[no_mangle]
pub static mut BES_REAL_MARSHAL_FLAGS: *mut c_void = std::ptr::null_mut();
#[no_mangle]
pub static mut BES_HOOK_RET: *mut c_void = std::ptr::null_mut();

pub(crate) struct ShellHookState {
    pub(crate) api: CairoApi,
    pub(crate) wl: WlCoreSyms,
    pub(crate) wp_api: WallpaperImageApi,

    pub(crate) g_display_proxy: *mut c_void,
    pub(crate) bes_registry: *mut c_void,
    pub(crate) bes_compositor: *mut c_void,
    pub(crate) bes_shm: *mut c_void,
    pub(crate) bes_subcompositor: *mut c_void,
    pub(crate) bes_data_device_manager: *mut c_void,
    pub(crate) g_data_device: *mut c_void,
    pub(crate) g_desktop_shell: *mut c_void,
    pub(crate) bg_surface: *mut c_void,
    pub(crate) panel_surface: *mut c_void,
    pub(crate) active_surface: *mut c_void,
    pub(crate) menu_surface: *mut c_void,
    pub(crate) menu_subsurface: *mut c_void,
    pub(crate) g_pointer_proxy: *mut c_void,
    pub(crate) g_cursor_surface: *mut c_void,
    pub(crate) g_cursor_hx: i32,
    pub(crate) g_cursor_hy: i32,

    pub(crate) orig_reg_listener: [*mut c_void; 4],
    pub(crate) wrapped_reg_listener: [*mut c_void; 4],
    pub(crate) orig_shell_listener: [*mut c_void; 4],
    pub(crate) wrapped_shell_listener: [*mut c_void; 4],
    pub(crate) orig_listener: [*mut c_void; 16],
    pub(crate) wrapped_listener: [*mut c_void; 16],
    pub(crate) orig_dd_listener: [*mut c_void; 16],
    pub(crate) wrapped_dd_listener: [*mut c_void; 16],
    pub(crate) buf_sync_cb_listener: [*mut c_void; 2],

    pub(crate) tracked_wl_bufs: [TrackedWlBuf; MAX_TRACKED_WL_BUFS],
    pub(crate) tracked_wl_buf_cursor: usize,
    pub(crate) pending_buf_sync_cb: *mut c_void,

    pub(crate) desktop_w: i32,
    pub(crate) desktop_h: i32,
    pub(crate) bg_scale: i32,
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) display_resized_pending: bool,
    pub(crate) last_applied_pos: i32,

    pub(crate) cur_x: i32,
    pub(crate) cur_y: i32,
    pub(crate) dnd_x: i32,
    pub(crate) dnd_y: i32,
    pub(crate) hover_panel_slot: i32,
    pub(crate) pointer_on_panel: bool,
    pub(crate) autohide: PanelAutohideState,
    pub(crate) menu_open: bool,
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) menu_closed_by_leave_at: Option<Instant>,
    pub(crate) menu_roll_progress: f64,
    pub(crate) menu_hover_idx: i32,
    pub(crate) menu_x_pos: i32,
    pub(crate) menu_y_pos: i32,

    pub(crate) current_offer: *mut c_void,
    pub(crate) current_dnd_serial: u32,
    pub(crate) last_click_time: u32,

    pub(crate) last_theme_mtime: Option<SystemTime>,
    pub(crate) last_bg_mtime: Option<SystemTime>,
    pub(crate) last_taskbar_mtime: Option<SystemTime>,
    pub(crate) last_icon_color_mtime: Option<SystemTime>,
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) last_displays_mtime: Option<SystemTime>,
    pub(crate) last_status_poll_at: Option<Instant>,
    pub(crate) last_bg_sig_poll_at: Option<Instant>,
    pub(crate) menu_cache: MenuCatalogCache,
    pub(crate) theme: Option<BesThemeState>,
    pub(crate) icon_color: AronnaxIconColor,
    pub(crate) background: Option<BesBackgroundState>,
    pub(crate) bg_luma: f64,
    pub(crate) taskbar: BesTaskbarState,
    pub(crate) status: LiveStatus,
    pub(crate) panel_tray_rects: TrayHitRects,
    pub(crate) dock_tray_rects: TrayHitRects,
    pub(crate) last_wallpaper_loaded: String,
    pub(crate) clean_bg_surface: *mut c_void,

    pub(crate) panel_shm: [BesShmBuf; 2],
    pub(crate) panel_buf_idx: usize,
    pub(crate) bg_shm: [BesShmBuf; 2],
    pub(crate) bg_buf_idx: usize,
    pub(crate) menu_shm: [BesShmBuf; 2],
    pub(crate) menu_buf_idx: usize,
    pub(crate) last_bg_sig: String,

    pub(crate) bes_xdg_wm_base: *mut c_void,
    pub(crate) focus_surface: *mut c_void,
    pub(crate) focus_xdg_surface: *mut c_void,
    pub(crate) focus_xdg_toplevel: *mut c_void,
    pub(crate) focus_shm: BesShmBuf,
    pub(crate) focus_has_kbd_enter: bool,
    pub(crate) last_kbd_surface: *mut c_void,
    pub(crate) wm_base_listener: [*mut c_void; 2],
    pub(crate) xdg_surf_listener: [*mut c_void; 2],
    pub(crate) xdg_top_listener: [*mut c_void; 4],
    pub(crate) orig_kbd_listener: [*mut c_void; 8],
    pub(crate) wrapped_kbd_listener: [*mut c_void; 8],
    pub(crate) xkb: XkbDecoder,
    pub(crate) menu_category: MenuCategory,
    pub(crate) menu_search_query: String,
    pub(crate) menu_items: Vec<MenuAppEntry>,
    pub(crate) menu_scroll: usize,
    pub(crate) menu_scroll_accum: i32,
    pub(crate) menu_kbd_row: Option<usize>,
    pub(crate) menu_focus_pane: MenuFocusPane,
    pub(crate) menu_search_focused: bool,

    pub(crate) pinned_apps: Vec<PinnedAppEntry>,
    pub(crate) last_pinned_mtime: Option<SystemTime>,
    pub(crate) taskbar_windows: Vec<TaskbarWindowEntry>,
    pub(crate) window_slot_rects: Vec<(usize, f64, f64, f64, f64)>,
    pub(crate) hover_window_dsurf: usize,
    pub(crate) ws_pills: WorkspacePillState,

    pub(crate) desktop_items: Vec<DesktopItem>,
    pub(crate) selected_desktop_id: Option<String>,
    pub(crate) desktop_click: DoubleClickTracker,
    pub(crate) desktop_positions: DesktopPositions,
    pub(crate) desktop_positions_loaded: bool,
    pub(crate) last_positions_mtime: Option<SystemTime>,
    pub(crate) desktop_drag: Option<DesktopDragState>,
    pub(crate) last_drag_repaint: Option<Instant>,
    pub(crate) last_bg_btn_serial: u32,
    pub(crate) self_drag_source: *mut c_void,
    pub(crate) self_drag_listener: [*mut c_void; 6],
    pub(crate) self_drag_item_id: Option<String>,
    pub(crate) self_drag_path: Option<PathBuf>,
    pub(crate) self_drag_offset_x: f64,
    pub(crate) self_drag_offset_y: f64,
    pub(crate) self_drag_orig_x: f64,
    pub(crate) self_drag_orig_y: f64,
    pub(crate) last_dragged_out_id: Option<(String, PathBuf)>,
    pub(crate) dnd_icon_surface: *mut c_void,
    pub(crate) dnd_icon_shm: [BesShmBuf; 2],
    pub(crate) dnd_icon_buf_idx: usize,
    pub(crate) ext_dnd_active: bool,
    pub(crate) ext_dnd_hover_id: Option<String>,
    pub(crate) ext_dnd_hover_is_trash: bool,

    pub(crate) ctx_surface: *mut c_void,
    pub(crate) ctx_subsurface: *mut c_void,
    pub(crate) ctx_parent_is_panel: bool,
    pub(crate) ctx_shm: [BesShmBuf; 2],
    pub(crate) ctx_buf_idx: usize,
    pub(crate) ctx_frame_cb_listener: [*mut c_void; 2],
    pub(crate) ctx_menu_open: bool,
    pub(crate) ctx_keep_start_menu: bool,
    pub(crate) ctx_items: Vec<CtxMenuItem>,
    pub(crate) ctx_layout: CtxMenuLayout,
    pub(crate) ctx_screen_x: i32,
    pub(crate) ctx_screen_y: i32,
    pub(crate) ctx_roll_progress: f64,
    pub(crate) ctx_animating: bool,
    pub(crate) ctx_roll_upward: bool,
    pub(crate) ctx_hover_idx: i32,
    pub(crate) ctx_kbd_row: Option<usize>,

    pub(crate) ctx_sub_surface: *mut c_void,
    pub(crate) ctx_sub_subsurface: *mut c_void,
    pub(crate) ctx_sub_shm: [BesShmBuf; 2],
    pub(crate) ctx_sub_buf_idx: usize,
    pub(crate) ctx_sub_open: bool,
    pub(crate) ctx_sub_items: Vec<CtxMenuItem>,
    pub(crate) ctx_sub_layout: CtxMenuLayout,
    pub(crate) ctx_sub_hover_idx: i32,
    pub(crate) ctx_sub_anchor_row: Option<usize>,

    pub(crate) ws_state: WorkspaceStateSnapshot,
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) ws_last_event_seq: u64,
    pub(crate) ws_osd_surface: *mut c_void,
    pub(crate) ws_osd_subsurface: *mut c_void,
    pub(crate) ws_osd_shm: [BesShmBuf; 2],
    pub(crate) ws_osd_buf_idx: usize,
    pub(crate) ws_osd_active: bool,
    pub(crate) ws_osd_start: Option<Instant>,
    pub(crate) ws_osd_dir: i32,
    pub(crate) ws_osd_boundary: bool,
    pub(crate) ws_ov_surface: *mut c_void,
    pub(crate) ws_ov_subsurface: *mut c_void,
    pub(crate) ws_ov_shm: [BesShmBuf; 2],
    pub(crate) ws_ov_buf_idx: usize,
    pub(crate) ws_ov_open: bool,
    pub(crate) ws_ov_closed_by_leave_at: Option<Instant>,
    pub(crate) ws_ov_start: Option<Instant>,
    pub(crate) ws_ov_selected: usize,
    pub(crate) ws_ov_hover: OverviewHit,
    pub(crate) ws_ov_drag: Option<OverviewDragState>,

    pub(crate) ws_sw_surface: *mut c_void,
    pub(crate) ws_sw_subsurface: *mut c_void,
    pub(crate) ws_sw_shm: [BesShmBuf; 2],
    pub(crate) ws_sw_buf_idx: usize,
    pub(crate) ws_sw_active: bool,
    pub(crate) ws_sw_state: WindowSwitcherSnapshot,
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) ws_sw_last_seq: u64,
    pub(crate) ws_sw_hover_dsurf: usize,
    pub(crate) ws_sw_scroll_accum: i32,
    pub(crate) spotlight: SpotlightState,
    pub(crate) qs: QuickSettingsState,
}

impl ShellHookState {
    const fn new() -> Self {
        let null = std::ptr::null_mut();
        Self {
            api: CairoApi::empty(),
            wl: WlCoreSyms::empty(),
            wp_api: WallpaperImageApi::empty(),
            g_display_proxy: null,
            bes_registry: null,
            bes_compositor: null,
            bes_shm: null,
            bes_subcompositor: null,
            bes_data_device_manager: null,
            g_data_device: null,
            g_desktop_shell: null,
            bg_surface: null,
            panel_surface: null,
            active_surface: null,
            menu_surface: null,
            menu_subsurface: null,
            g_pointer_proxy: null,
            g_cursor_surface: null,
            g_cursor_hx: 0,
            g_cursor_hy: 0,
            orig_reg_listener: [null; 4],
            wrapped_reg_listener: [null; 4],
            orig_shell_listener: [null; 4],
            wrapped_shell_listener: [null; 4],
            orig_listener: [null; 16],
            wrapped_listener: [null; 16],
            orig_dd_listener: [null; 16],
            wrapped_dd_listener: [null; 16],
            buf_sync_cb_listener: [null; 2],
            tracked_wl_bufs: [TrackedWlBuf::empty(); MAX_TRACKED_WL_BUFS],
            tracked_wl_buf_cursor: 0,
            pending_buf_sync_cb: null,
            desktop_w: 1280,
            desktop_h: 800,
            bg_scale: 1,
            display_resized_pending: false,
            last_applied_pos: -1,
            cur_x: -1,
            cur_y: -1,
            dnd_x: -1,
            dnd_y: -1,
            hover_panel_slot: -1,
            pointer_on_panel: false,
            autohide: PanelAutohideState::new(),
            menu_open: false,
            menu_closed_by_leave_at: None,
            menu_roll_progress: 1.0,
            menu_hover_idx: -1,
            menu_x_pos: 8,
            menu_y_pos: 0,
            current_offer: null,
            current_dnd_serial: 0,
            last_click_time: 0,
            last_theme_mtime: None,
            last_bg_mtime: None,
            last_taskbar_mtime: None,
            last_icon_color_mtime: None,
            last_displays_mtime: None,
            last_status_poll_at: None,
            last_bg_sig_poll_at: None,
            menu_cache: MenuCatalogCache::new(),
            theme: None,
            icon_color: AronnaxIconColor::Default,
            background: None,
            bg_luma: 72.0,
            taskbar: BesTaskbarState::default_floating_bar(),
            status: LiveStatus::default_offline(),
            panel_tray_rects: TrayHitRects::empty(),
            dock_tray_rects: TrayHitRects::empty(),
            last_wallpaper_loaded: String::new(),
            clean_bg_surface: null,
            panel_shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            panel_buf_idx: 0,
            bg_shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            bg_buf_idx: 0,
            menu_shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            menu_buf_idx: 0,
            last_bg_sig: String::new(),
            bes_xdg_wm_base: null,
            focus_surface: null,
            focus_xdg_surface: null,
            focus_xdg_toplevel: null,
            focus_shm: BesShmBuf::empty(),
            focus_has_kbd_enter: false,
            last_kbd_surface: null,
            wm_base_listener: [null; 2],
            xdg_surf_listener: [null; 2],
            xdg_top_listener: [null; 4],
            orig_kbd_listener: [null; 8],
            wrapped_kbd_listener: [null; 8],
            xkb: XkbDecoder::new(),
            menu_category: MenuCategory::AllApplications,
            menu_search_query: String::new(),
            menu_items: Vec::new(),
            menu_scroll: 0,
            menu_scroll_accum: 0,
            menu_kbd_row: None,
            menu_focus_pane: MenuFocusPane::Apps,
            menu_search_focused: false,
            pinned_apps: Vec::new(),
            last_pinned_mtime: None,
            taskbar_windows: Vec::new(),
            window_slot_rects: Vec::new(),
            hover_window_dsurf: 0,
            ws_pills: WorkspacePillState::empty(),
            desktop_items: Vec::new(),
            selected_desktop_id: None,
            desktop_click: DoubleClickTracker::new(),
            desktop_positions: DesktopPositions::empty(),
            desktop_positions_loaded: false,
            last_positions_mtime: None,
            desktop_drag: None,
            last_drag_repaint: None,
            last_bg_btn_serial: 0,
            self_drag_source: null,
            self_drag_listener: [null; 6],
            self_drag_item_id: None,
            self_drag_path: None,
            self_drag_offset_x: 0.0,
            self_drag_offset_y: 0.0,
            self_drag_orig_x: 0.0,
            self_drag_orig_y: 0.0,
            last_dragged_out_id: None,
            dnd_icon_surface: null,
            dnd_icon_shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            dnd_icon_buf_idx: 0,
            ext_dnd_active: false,
            ext_dnd_hover_id: None,
            ext_dnd_hover_is_trash: false,
            ctx_surface: null,
            ctx_subsurface: null,
            ctx_parent_is_panel: false,
            ctx_shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            ctx_buf_idx: 0,
            ctx_frame_cb_listener: [null; 2],
            ctx_menu_open: false,
            ctx_keep_start_menu: false,
            ctx_items: Vec::new(),
            ctx_layout: CtxMenuLayout { width: DYN_CTX_W, height: 64, row_rects: Vec::new(), separator_ys: Vec::new() },
            ctx_screen_x: 0,
            ctx_screen_y: 0,
            ctx_roll_progress: 1.0,
            ctx_animating: false,
            ctx_roll_upward: false,
            ctx_hover_idx: CTX_HIT_NONE,
            ctx_kbd_row: None,
            ctx_sub_surface: null,
            ctx_sub_subsurface: null,
            ctx_sub_shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            ctx_sub_buf_idx: 0,
            ctx_sub_open: false,
            ctx_sub_items: Vec::new(),
            ctx_sub_layout: CtxMenuLayout { width: DYN_SUB_W, height: 64, row_rects: Vec::new(), separator_ys: Vec::new() },
            ctx_sub_hover_idx: CTX_HIT_NONE,
            ctx_sub_anchor_row: None,
            ws_state: WorkspaceStateSnapshot {
                current_workspace: 0, num_workspaces: 4, event_seq: 0,
                event_kind: WorkspaceEventKind::Sync, from_workspace: 0, slide_dir: 0,
                output_width: 1280, output_height: 800, windows: Vec::new(),
            },
            ws_last_event_seq: 0,
            ws_osd_surface: null,
            ws_osd_subsurface: null,
            ws_osd_shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            ws_osd_buf_idx: 0,
            ws_osd_active: false,
            ws_osd_start: None,
            ws_osd_dir: 0,
            ws_osd_boundary: false,
            ws_ov_surface: null,
            ws_ov_subsurface: null,
            ws_ov_shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            ws_ov_buf_idx: 0,
            ws_ov_open: false,
            ws_ov_closed_by_leave_at: None,
            ws_ov_start: None,
            ws_ov_selected: 0,
            ws_ov_hover: OverviewHit::Backdrop,
            ws_ov_drag: None,
            ws_sw_surface: null,
            ws_sw_subsurface: null,
            ws_sw_shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            ws_sw_buf_idx: 0,
            ws_sw_active: false,
            ws_sw_state: WindowSwitcherSnapshot {
                active: false, seq: 0, workspace: 0, selected_index: 0, windows: Vec::new(),
            },
            ws_sw_last_seq: 0,
            ws_sw_hover_dsurf: 0,
            ws_sw_scroll_accum: 0,
            spotlight: SpotlightState::empty(),
            qs: QuickSettingsState::empty(),
        }
    }

    pub(crate) fn ensure_theme(&mut self) -> &BesThemeState {
        if self.theme.is_none() {
            self.theme = Some(BesThemeState::light_default());
        }
        self.theme.as_ref().unwrap()
    }

    pub(crate) fn ensure_background(&mut self) -> &BesBackgroundState {
        if self.background.is_none() {
            self.background = Some(BesBackgroundState::dark_default());
        }
        self.background.as_ref().unwrap()
    }
}

static STATE: SyncCell<ShellHookState> = SyncCell(UnsafeCell::new(ShellHookState::new()));

#[inline]
pub(crate) unsafe fn state_ptr() -> *mut ShellHookState {
    STATE.0.get()
}
