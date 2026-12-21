//! Inbound Wayland `wl_data_device` drag-and-drop listeners, pipe reader, and drop target resolution.

use crate::desktop_bg::{point_hits_trash_item, refresh_desktop_items, render_and_commit_bg};
use crate::desktop_drag::{
    apply_external_desktop_drop, parse_file_uri_list, ExternalDropTarget,
};
use crate::desktop_items::DesktopItemKind;
use crate::dnd_source::{cleanup_self_drag, handle_self_desktop_drop};
use crate::state::{state_ptr, ShellHookState};
use crate::wl_call::{flush_wl_display, proxy_ver};
use dragon_common::sys::{close, current_uid, getpid, pipe, send_signal, SIGUSR1};
use std::ffi::{c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[repr(C)]
struct HookPollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

extern "C" {
    #[link_name = "poll"]
    fn hook_poll(fds: *mut HookPollFd, nfds: usize, timeout: c_int) -> c_int;
    #[link_name = "read"]
    fn hook_read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
}

fn user_dnd_uri_path() -> PathBuf {
    let uid = current_uid();
    let base = std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|s| !s.is_empty() && Path::new(s).exists())
        .unwrap_or_else(|| "/tmp".to_string());
    Path::new(&base).join(format!(".besos-dnd-uri-{}", uid))
}

pub(crate) fn resolve_external_drop_target(
    st: &ShellHookState,
    x: i32,
    y: i32,
    exclude_item_id: Option<&str>,
) -> (ExternalDropTarget, Option<String>, bool) {
    if point_hits_trash_item(st, x, y) {
        return (ExternalDropTarget::Trash, Some("builtin:trash".to_string()), true);
    }
    let fx = x as f64;
    let fy = y as f64;
    for item in &st.desktop_items {
        if exclude_item_id == Some(item.id.as_str()) {
            continue;
        }
        if let DesktopItemKind::Directory { ref path } = item.kind {
            if fx >= item.x - 10.0
                && fx <= item.x + item.w + 10.0
                && fy >= item.y - 8.0
                && fy <= item.y + item.h + 8.0
            {
                return (ExternalDropTarget::Folder(path.clone()), Some(item.id.clone()), false);
            }
        }
    }
    (ExternalDropTarget::Desktop { drop_x: x, drop_y: y }, None, false)
}

fn read_and_consume_dnd_fallback() -> Vec<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let dnd_path = user_dnd_uri_path();
    let Ok(meta) = std::fs::symlink_metadata(&dnd_path) else {
        return Vec::new();
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() || meta.uid() != current_uid() {
        return Vec::new();
    }
    let raw = std::fs::read_to_string(&dnd_path).unwrap_or_default();
    let _ = std::fs::remove_file(&dnd_path);
    parse_file_uri_list(&raw)
}

unsafe fn drain_pipe_with_timeout(fd: c_int, timeout_ms: i32) -> String {
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(50) as u64);
    loop {
        let rem = deadline.saturating_duration_since(Instant::now()).as_millis() as i32;
        if rem <= 0 {
            break;
        }
        let mut pfd = HookPollFd {
            fd,
            events: 0x0001, /* POLLIN */
            revents: 0,
        };
        let pr = hook_poll(&mut pfd, 1, rem.min(200));
        if pr <= 0 {
            if pr == 0 && Instant::now() >= deadline {
                break;
            }
            continue;
        }
        let n = hook_read(fd, buf.as_mut_ptr() as *mut c_void, buf.len());
        if n <= 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
        if out.len() >= 1024 * 1024 {
            break;
        }
    }
    close(fd);
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) unsafe fn handle_pending_dnd_file(
    st: &mut ShellHookState,
    x: i32,
    y: i32,
    is_button_event: bool,
) {
    if !is_button_event {
        return;
    }
    let paths = read_and_consume_dnd_fallback();
    if paths.is_empty() {
        return;
    }
    refresh_desktop_items(st);
    let (target, _, _) = resolve_external_drop_target(st, x, y, None);
    let occupied: Vec<(f64, f64)> = st.desktop_items.iter().map(|it| (it.x, it.y)).collect();
    if apply_external_desktop_drop(&paths, &target, &occupied, &st.taskbar, st.desktop_w, st.desktop_h)
    {
        st.last_positions_mtime = None;
        render_and_commit_bg(st);
    }
}

unsafe fn accept_trash_offer(st: &ShellHookState, offer: *mut c_void, serial: u32, accept: bool) {
    if offer.is_null() || st.wl.proxy_marshal.is_null() {
        return;
    }
    type MAccept = unsafe extern "C" fn(*mut c_void, u32, u32, *const c_char);
    type MActions = unsafe extern "C" fn(*mut c_void, u32, u32, u32);
    let m_accept: MAccept = *(&st.wl.proxy_marshal as *const *mut c_void as *const MAccept);
    let mime = if accept { c"text/uri-list".as_ptr() } else { std::ptr::null() };
    m_accept(offer, 0, serial, mime);
    if proxy_ver(st, offer) >= 3 {
        let m_actions: MActions = *(&st.wl.proxy_marshal as *const *mut c_void as *const MActions);
        m_actions(offer, 4, if accept { 3 } else { 0 }, if accept { 2 } else { 0 });
    }
}

pub(crate) unsafe extern "C" fn my_dd_enter(
    data: *mut c_void,
    dd: *mut c_void,
    serial: u32,
    surface: *mut c_void,
    x: i32,
    y: i32,
    id: *mut c_void,
) {
    let st = &mut *state_ptr();
    st.dnd_x = x >> 8;
    st.dnd_y = y >> 8;
    st.current_offer = id;
    st.current_dnd_serial = serial;

    let orig_ptr = st.orig_dd_listener[1];
    if !orig_ptr.is_null() {
        type Orig =
            unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void, i32, i32, *mut c_void);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, dd, serial, surface, x, y, id);
    }

    let is_bg = !surface.is_null()
        && surface != st.panel_surface
        && surface != st.menu_surface
        && surface != st.ctx_surface
        && surface != st.ctx_sub_surface
        && surface != st.ws_ov_surface
        && surface != st.ws_sw_surface
        && surface != st.focus_surface
        && surface != st.dnd_icon_surface;
    st.ext_dnd_active = is_bg;
    if is_bg {
        if st.bg_surface.is_null() {
            st.bg_surface = surface;
        }
        if st.self_drag_item_id.is_none() {
            refresh_desktop_items(st);
        }
        let (_, hover_id, hover_trash) =
            resolve_external_drop_target(st, st.dnd_x, st.dnd_y, st.self_drag_item_id.as_deref());
        let changed = hover_id != st.ext_dnd_hover_id || hover_trash != st.ext_dnd_hover_is_trash;
        st.ext_dnd_hover_id = hover_id;
        st.ext_dnd_hover_is_trash = hover_trash;
        accept_trash_offer(st, st.current_offer, st.current_dnd_serial, true);
        if changed {
            render_and_commit_bg(st);
        }
    } else {
        accept_trash_offer(st, st.current_offer, st.current_dnd_serial, false);
    }
}

pub(crate) unsafe extern "C" fn my_dd_leave(data: *mut c_void, dd: *mut c_void) {
    let st = &mut *state_ptr();
    let orig_ptr = st.orig_dd_listener[2];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, dd);
    }
    let had_hover = st.ext_dnd_hover_id.is_some();
    st.ext_dnd_active = false;
    st.ext_dnd_hover_id = None;
    st.ext_dnd_hover_is_trash = false;
    st.dnd_x = -1;
    st.dnd_y = -1;
    st.current_offer = std::ptr::null_mut();
    if had_hover {
        render_and_commit_bg(st);
    }
}

pub(crate) unsafe extern "C" fn my_dd_motion(
    data: *mut c_void,
    dd: *mut c_void,
    time_ms: u32,
    x: i32,
    y: i32,
) {
    let st = &mut *state_ptr();
    st.dnd_x = x >> 8;
    st.dnd_y = y >> 8;
    let orig_ptr = st.orig_dd_listener[3];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, i32, i32);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, dd, time_ms, x, y);
    }
    if st.ext_dnd_active {
        let (_, hover_id, hover_trash) =
            resolve_external_drop_target(st, st.dnd_x, st.dnd_y, st.self_drag_item_id.as_deref());
        let changed = hover_id != st.ext_dnd_hover_id || hover_trash != st.ext_dnd_hover_is_trash;
        st.ext_dnd_hover_id = hover_id;
        st.ext_dnd_hover_is_trash = hover_trash;
        accept_trash_offer(st, st.current_offer, st.current_dnd_serial, true);
        if changed {
            render_and_commit_bg(st);
        }
    } else {
        accept_trash_offer(st, st.current_offer, st.current_dnd_serial, false);
    }
}

pub(crate) unsafe extern "C" fn my_dd_drop(data: *mut c_void, dd: *mut c_void) {
    let st = &mut *state_ptr();
    if st.ext_dnd_active {
        if st.self_drag_item_id.is_some() {
            handle_self_desktop_drop(st);
            if !st.current_offer.is_null()
                && !st.wl.proxy_marshal.is_null()
                && proxy_ver(st, st.current_offer) >= 3
            {
                type MFin = unsafe extern "C" fn(*mut c_void, u32);
                let m_fin: MFin = *(&st.wl.proxy_marshal as *const *mut c_void as *const MFin);
                m_fin(st.current_offer, 3 /* finish */);
            }
            cleanup_self_drag(st);
            st.ext_dnd_active = false;
            st.ext_dnd_hover_id = None;
            st.ext_dnd_hover_is_trash = false;
            st.current_offer = std::ptr::null_mut();
            render_and_commit_bg(st);
            return;
        }

        let (target, _, _) = resolve_external_drop_target(st, st.dnd_x, st.dnd_y, None);
        let occupied: Vec<(f64, f64)> = st.desktop_items.iter().map(|it| (it.x, it.y)).collect();
        let taskbar = st.taskbar;
        let desktop_w = st.desktop_w;
        let desktop_h = st.desktop_h;

        let mut pfd = [-1i32; 2];
        if pipe(pfd.as_mut_ptr()) == 0 {
            if !st.current_offer.is_null() && !st.wl.proxy_marshal.is_null() {
                type MRecv = unsafe extern "C" fn(*mut c_void, u32, *const c_char, i32);
                type MFin = unsafe extern "C" fn(*mut c_void, u32);
                let m_recv: MRecv = *(&st.wl.proxy_marshal as *const *mut c_void as *const MRecv);
                m_recv(st.current_offer, 1, c"text/uri-list".as_ptr(), pfd[1]);
                if proxy_ver(st, st.current_offer) >= 3 {
                    let m_fin: MFin = *(&st.wl.proxy_marshal as *const *mut c_void as *const MFin);
                    m_fin(st.current_offer, 3);
                }
                flush_wl_display(st);
            }
            close(pfd[1]);
            let read_fd = pfd[0];
            let _ = std::thread::Builder::new()
                .name("besos-desktop-drop".to_string())
                .spawn(move || {
                    let raw = drain_pipe_with_timeout(read_fd, 1500);
                    let mut paths = parse_file_uri_list(&raw);
                    let fallback = read_and_consume_dnd_fallback();
                    if paths.is_empty() {
                        paths = fallback;
                    }
                    if !paths.is_empty()
                        && apply_external_desktop_drop(
                            &paths, &target, &occupied, &taskbar, desktop_w, desktop_h,
                        )
                    {
                        let _ = send_signal(getpid(), SIGUSR1);
                    }
                });
        } else {
            let paths = read_and_consume_dnd_fallback();
            if !paths.is_empty()
                && apply_external_desktop_drop(
                    &paths, &target, &occupied, &taskbar, desktop_w, desktop_h,
                )
            {
                st.last_positions_mtime = None;
            }
        }

        let had_hover = st.ext_dnd_hover_id.is_some();
        st.ext_dnd_active = false;
        st.ext_dnd_hover_id = None;
        st.ext_dnd_hover_is_trash = false;
        if had_hover {
            render_and_commit_bg(st);
        }
        return;
    }
    let orig_ptr = st.orig_dd_listener[4];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, dd);
    }
}
