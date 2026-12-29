//! Global WM runtime state (`WmState`) and shared compositor / POSIX IPC helpers.

use crate::abi::{
    KeyBindingHandler, SyncCell, WestonApi, WestonDesktopApi, WestonGeometry, WestonKeyboardGrab,
    WestonPointerGrabInterface, OFF_COMPOSITOR_DISPLAY,
};
use dragon_common::sys::{getpid, send_signal};
use dragon_common::window_layout::{AnchorZone, WmConfig, WmRect, WorkspaceEventKind};
use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CString};
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::time::Instant;

#[derive(Clone, Copy)]
pub(crate) struct SlideWindowItem {
    pub(crate) dsurf: usize,
    pub(crate) view: usize,
    pub(crate) base_x: f64,
    pub(crate) base_y: f64,
}

pub(crate) struct WorkspaceSlideAnim {
    pub(crate) start: Instant,
    pub(crate) duration_ms: u64,
    pub(crate) direction: i32, // +1 = sliding right (to higher workspace), -1 = sliding left
    pub(crate) out_x: i32,
    pub(crate) out_y: i32,
    pub(crate) out_w: i32,
    pub(crate) outgoing: Vec<SlideWindowItem>,
    pub(crate) incoming: Vec<SlideWindowItem>,
    pub(crate) focus_dsurf: usize,
    pub(crate) seam_curtain: usize,
    pub(crate) glow_curtain: usize,
    pub(crate) timer_src: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct TrackedWindow {
    pub(crate) dsurf: usize,
    pub(crate) shsurf: usize,
    pub(crate) view: usize,
    pub(crate) anchor: Option<AnchorZone>,
    pub(crate) tiled: bool,
    pub(crate) float_size: Option<(i32, i32)>,
    pub(crate) target_rect: Option<WmRect>,
    pub(crate) target_work: Option<WmRect>,
    pub(crate) last_geom: WestonGeometry,
    pub(crate) last_title_hash: u64,
    pub(crate) inferred_min_w: i32,
    pub(crate) inferred_min_h: i32,
    pub(crate) pending_commits_left: u8,
    pub(crate) first_mapped: bool,
    pub(crate) created_seq: u64,
    pub(crate) seq: u64,
    pub(crate) workspace: usize,
    pub(crate) minimized: bool,
    pub(crate) hidden_for_desktop: bool,
    pub(crate) hidden_for_workspace: bool,
}

impl TrackedWindow {
    pub(crate) fn is_visible_on(&self, ws: usize) -> bool {
        self.workspace == ws
            && !self.minimized
            && !self.hidden_for_desktop
            && !self.hidden_for_workspace
    }

    pub(crate) fn is_minimized_or_hidden(&self) -> bool {
        self.minimized || self.hidden_for_desktop
    }

    pub(crate) fn clear_tiling(&mut self) {
        self.anchor = None;
        self.tiled = false;
        self.target_rect = None;
        self.target_work = None;
        self.pending_commits_left = 0;
    }
}

pub(crate) struct DragState {
    pub(crate) grab_ptr: usize,
    pub(crate) dsurf: usize,
    pub(crate) start_px: f64,
    pub(crate) start_py: f64,
    pub(crate) was_docked_on_start: bool,
    pub(crate) restored_during_drag: bool,
    pub(crate) hovered_zone: Option<AnchorZone>,
    pub(crate) hovered_output: usize,
    pub(crate) curtain: usize,
    pub(crate) curtain_zone: Option<AnchorZone>,
}

#[derive(Default)]
pub(crate) struct AltTabSwitcherState {
    pub(crate) active: bool,
    pub(crate) trigger_mod: u32,
    pub(crate) ignore_initial_key: u32,
    pub(crate) workspace: usize,
    pub(crate) ordered_dsurfs: Vec<usize>,
    pub(crate) selected_idx: usize,
    pub(crate) original_dsurf: usize,
    pub(crate) seq: u64,
    pub(crate) last_published: String,
}

pub(crate) struct WmState {
    pub(crate) api: WestonApi,
    pub(crate) abi_checked: bool,
    pub(crate) abi_safe: bool,
    pub(crate) compositor: usize,
    pub(crate) shell_user_data: usize,
    pub(crate) real_desktop_api: Option<WestonDesktopApi>,
    pub(crate) hooked_desktop_api: WestonDesktopApi,
    pub(crate) real_move_iface: Option<WestonPointerGrabInterface>,
    pub(crate) real_move_iface_ptr: usize,
    pub(crate) known_resize_iface_ptr: usize,
    pub(crate) windows: HashMap<usize, TrackedWindow>,
    pub(crate) shsurf_to_dsurf: HashMap<usize, usize>,
    pub(crate) next_seq: u64,
    pub(crate) last_active_dsurf: usize,
    pub(crate) drag: Option<DragState>,
    pub(crate) snap_layer: [usize; 16],
    pub(crate) snap_layer_ready: bool,
    pub(crate) hidden_layer: [usize; 16],
    pub(crate) hidden_layer_ready: bool,
    pub(crate) normal_layer_entry: usize,
    pub(crate) current_workspace: usize,
    pub(crate) show_desktop_active: bool,
    pub(crate) screenshooter_cb: Option<KeyBindingHandler>,
    pub(crate) screenshooter_data: *mut c_void,
    pub(crate) cfg: WmConfig,
    pub(crate) retile_pending: bool,
    pub(crate) tile_verify_timer: usize,
    pub(crate) tile_rebalance_pass: u8,
    pub(crate) ipc_sock: Option<UnixDatagram>,
    pub(crate) ipc_sock_path: Option<PathBuf>,
    pub(crate) shell_pid: c_int,
    pub(crate) last_published_focus_dsurf: usize,
    pub(crate) last_published_windows: String,
    pub(crate) ws_slide: Option<WorkspaceSlideAnim>,
    pub(crate) ws_event_seq: u64,
    pub(crate) last_ws_event_kind: WorkspaceEventKind,
    pub(crate) last_ws_from: usize,
    pub(crate) last_ws_slide_dir: i32,
    pub(crate) last_published_ws: String,
    pub(crate) spotlight_seq: u64,
    pub(crate) switcher: AltTabSwitcherState,
    pub(crate) switcher_grab: WestonKeyboardGrab,
}

impl WmState {
    fn new() -> Self {
        Self {
            api: WestonApi::default(),
            abi_checked: false,
            abi_safe: false,
            compositor: 0,
            shell_user_data: 0,
            real_desktop_api: None,
            hooked_desktop_api: WestonDesktopApi::default(),
            real_move_iface: None,
            real_move_iface_ptr: 0,
            known_resize_iface_ptr: 0,
            windows: HashMap::new(),
            shsurf_to_dsurf: HashMap::new(),
            next_seq: 1,
            last_active_dsurf: 0,
            drag: None,
            snap_layer: [0; 16],
            snap_layer_ready: false,
            hidden_layer: [0; 16],
            hidden_layer_ready: false,
            normal_layer_entry: 0,
            current_workspace: 0,
            show_desktop_active: false,
            screenshooter_cb: None,
            screenshooter_data: ptr::null_mut(),
            cfg: WmConfig::default(),
            retile_pending: false,
            tile_verify_timer: 0,
            tile_rebalance_pass: 0,
            ipc_sock: None,
            ipc_sock_path: None,
            shell_pid: 0,
            last_published_focus_dsurf: 0,
            last_published_windows: String::new(),
            ws_slide: None,
            ws_event_seq: 0,
            last_ws_event_kind: WorkspaceEventKind::Sync,
            last_ws_from: 0,
            last_ws_slide_dir: 0,
            last_published_ws: String::new(),
            spotlight_seq: 0,
            switcher: AltTabSwitcherState::default(),
            switcher_grab: WestonKeyboardGrab {
                interface: ptr::null(),
                keyboard: ptr::null_mut(),
            },
        }
    }
}

static WM: SyncCell<Option<WmState>> = SyncCell(UnsafeCell::new(None));
pub(crate) static KEYBINDINGS_INSTALLED: AtomicBool = AtomicBool::new(false);
pub(crate) static INSTALLING_OWN_BINDINGS: AtomicBool = AtomicBool::new(false);
pub(crate) static IN_API_MOVE_DSURF: AtomicUsize = AtomicUsize::new(0);
pub(crate) static IN_API_RESIZE_DSURF: AtomicUsize = AtomicUsize::new(0);

pub(crate) unsafe fn wm_mut() -> &'static mut WmState {
    let slot = &mut *WM.0.get();
    if slot.is_none() {
        *slot = Some(WmState::new());
    }
    slot.as_mut().unwrap()
}

pub(crate) unsafe fn log_wm(st: &WmState, msg: &str) {
    if let Some(f) = st.api.weston_log {
        if let Ok(c) = CString::new(format!("[besos-wm] {}\n", msg)) {
            f(c.as_ptr());
        }
    }
}

pub(crate) unsafe fn damage_compositor(st: &WmState) {
    if st.compositor != 0 {
        if let Some(dmg) = st.api.damage_all {
            dmg(st.compositor as *mut c_void);
        }
    }
}

pub(crate) unsafe fn compositor_event_loop(st: &WmState) -> *mut c_void {
    if st.compositor == 0 {
        return ptr::null_mut();
    }
    let Some(get_loop) = st.api.wl_display_get_loop else {
        return ptr::null_mut();
    };
    let dpy = ptr::read_unaligned(
        (st.compositor as *const u8).add(OFF_COMPOSITOR_DISPLAY) as *const *mut c_void,
    );
    if dpy.is_null() {
        ptr::null_mut()
    } else {
        get_loop(dpy)
    }
}

pub(crate) fn atomic_write_file(path: &Path, tmp_ext: &str, data: &[u8]) -> bool {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(tmp_ext);
    if std::fs::write(&tmp, data).is_ok() {
        std::fs::rename(&tmp, path).is_ok()
    } else {
        false
    }
}

pub(crate) unsafe fn write_c_label(buf: *mut c_char, len: usize, txt: &[u8]) -> c_int {
    if !buf.is_null() && len > 0 {
        let n = txt.len().min(len - 1);
        ptr::copy_nonoverlapping(txt.as_ptr(), buf as *mut u8, n);
        *buf.add(n) = 0;
    }
    txt.len() as c_int
}

/// Sends a POSIX signal (`SIGUSR1` for panel refresh, `SIGUSR2` for Super-key menu toggle)
/// directly to the running `weston-desktop-shell` process using a cached PID (O(1) syscall)
/// with automatic `/proc` rediscovery only if the shell process has not been cached or restarted.
pub(crate) unsafe fn signal_desktop_shell(st: &mut WmState, sig: c_int) -> bool {
    if st.shell_pid > 1 {
        if send_signal(st.shell_pid, sig) {
            return true;
        }
        st.shell_pid = 0;
    }
    let my_pid = getpid();
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return false;
    };
    for ent in rd.flatten() {
        let Some(name) = ent.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Ok(pid) = name.parse::<c_int>() else {
            continue;
        };
        if pid <= 1 || pid == my_pid {
            continue;
        }
        if let Ok(cmdline) = std::fs::read(ent.path().join("cmdline")) {
            let text = String::from_utf8_lossy(&cmdline);
            if text.contains("weston-desktop-shell") && send_signal(pid, sig) {
                st.shell_pid = pid;
                return true;
            }
        }
    }
    false
}
