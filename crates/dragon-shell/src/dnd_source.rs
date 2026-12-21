//! Outbound Wayland `wl_data_source` desktop icon drag-and-drop and self-drop handling.

use crate::desktop_bg::{
    release_desktop_kbd_focus, remove_desktop_pos_and_clear_sel, render_and_commit_bg,
};
use crate::desktop_drag::{
    desktop_positions_mtime, encode_file_uri, move_path_into_dir, save_desktop_positions,
    DesktopDragState, DesktopGrid, ExternalDropTarget,
};
use crate::dnd_target::resolve_external_drop_target;
use crate::render::{render_drag_icon_surface, DRAG_ICON_H, DRAG_ICON_PAD, DRAG_ICON_W};
use crate::state::{state_ptr, InternalCairoGuard, ShellHookState, BES_REAL_MARSHAL_FLAGS};
use crate::wl_call::{
    acquire_double_shm, mf0, mf1, mf3, mf4, proxy_ver, surface_apply_regions,
};
use dragon_common::desktop_actions::move_path_to_trash;
use std::ffi::{c_char, c_int, c_void};
use std::path::Path;

pub(crate) unsafe fn cleanup_self_drag(st: &mut ShellHookState) {
    if !st.self_drag_source.is_null() {
        let src = st.self_drag_source;
        st.self_drag_source = std::ptr::null_mut();
        if !BES_REAL_MARSHAL_FLAGS.is_null() {
            let ver = proxy_ver(st, src);
            mf0(src, 1 /* destroy */, std::ptr::null(), ver, 1 /* WL_MARSHAL_FLAG_DESTROY */);
        } else if let Some(d) = st.wl.proxy_destroy {
            d(src);
        }
    }
    if !st.dnd_icon_surface.is_null() {
        let surf = st.dnd_icon_surface;
        st.dnd_icon_surface = std::ptr::null_mut();
        if !BES_REAL_MARSHAL_FLAGS.is_null() {
            let sver = proxy_ver(st, surf);
            mf0(surf, 0 /* destroy */, std::ptr::null(), sver, 1 /* WL_MARSHAL_FLAG_DESTROY */);
        } else if let Some(d) = st.wl.proxy_destroy {
            d(surf);
        }
    }
    st.self_drag_item_id = None;
    st.self_drag_path = None;
    st.self_drag_offset_x = 0.0;
    st.self_drag_offset_y = 0.0;
    st.self_drag_orig_x = 0.0;
    st.self_drag_orig_y = 0.0;
}

unsafe extern "C" fn my_ds_target(
    _data: *mut c_void,
    _source: *mut c_void,
    _mime_type: *const c_char,
) {}

unsafe extern "C" fn my_ds_send(
    _data: *mut c_void,
    source: *mut c_void,
    _mime_type: *const c_char,
    fd: c_int,
) {
    use std::io::Write;
    use std::os::fd::FromRawFd;
    if fd < 0 {
        return;
    }
    let st = &*state_ptr();
    let mut f = std::fs::File::from_raw_fd(fd);
    if !source.is_null() && source == st.self_drag_source {
        if let Some(ref path) = st.self_drag_path {
            let payload = format!("{}\r\n", encode_file_uri(path));
            let _ = f.write_all(payload.as_bytes());
        }
    }
}

unsafe extern "C" fn my_ds_cancelled(_data: *mut c_void, source: *mut c_void) {
    let st = &mut *state_ptr();
    if source.is_null() || source != st.self_drag_source {
        return;
    }
    cleanup_self_drag(st);
    st.ext_dnd_active = false;
    st.ext_dnd_hover_id = None;
    st.ext_dnd_hover_is_trash = false;
    render_and_commit_bg(st);
}

unsafe extern "C" fn my_ds_dnd_drop_performed(_data: *mut c_void, _source: *mut c_void) {}

unsafe extern "C" fn my_ds_dnd_finished(_data: *mut c_void, source: *mut c_void) {
    let st = &mut *state_ptr();
    if source.is_null() || source != st.self_drag_source {
        return;
    }
    if let (Some(item_id), Some(path)) = (st.self_drag_item_id.clone(), st.self_drag_path.clone()) {
        st.last_dragged_out_id = Some((item_id, path));
    }
    cleanup_self_drag(st);
    st.selected_desktop_id = None;
    st.desktop_click.reset();
    release_desktop_kbd_focus(st);
    st.ext_dnd_active = false;
    st.ext_dnd_hover_id = None;
    st.ext_dnd_hover_is_trash = false;
    render_and_commit_bg(st);
}

unsafe extern "C" fn my_ds_action(_data: *mut c_void, _source: *mut c_void, _action: u32) {}

/// Starts a native Wayland `wl_data_device::start_drag` for a file/folder/launcher desktop icon
/// so it can be dragged seamlessly onto Aronnax (or back onto the Desktop/Folders/Trash) with a
/// compositor-managed floating drag icon. Returns `false` for Trash or if Wayland DnD is unavailable.
pub(crate) unsafe fn begin_wayland_desktop_drag(
    st: &mut ShellHookState,
    drag: &DesktopDragState,
) -> bool {
    if st.bes_data_device_manager.is_null()
        || st.g_data_device.is_null()
        || st.bes_compositor.is_null()
        || st.bg_surface.is_null()
        || st.wl.iface_data_source.is_null()
        || st.wl.iface_surface.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
        || st.last_bg_btn_serial == 0
    {
        return false;
    }
    let Some(item) = st.desktop_items.iter().find(|it| it.id == drag.item_id).cloned() else {
        return false;
    };
    let Some(path) = item.backing_path().map(Path::to_path_buf) else {
        return false;
    };

    cleanup_self_drag(st);

    let ddm_ver = proxy_ver(st, st.bes_data_device_manager);
    let src = mf1(
        st.bes_data_device_manager,
        0, /* create_data_source */
        st.wl.iface_data_source,
        ddm_ver,
        0,
        std::ptr::null::<c_void>(),
    );
    if src.is_null() {
        return false;
    }

    st.self_drag_listener = [
        my_ds_target as *mut c_void,
        my_ds_send as *mut c_void,
        my_ds_cancelled as *mut c_void,
        my_ds_dnd_drop_performed as *mut c_void,
        my_ds_dnd_finished as *mut c_void,
        my_ds_action as *mut c_void,
    ];
    if let Some(add) = st.wl.add_listener {
        add(src, st.self_drag_listener.as_mut_ptr(), std::ptr::null_mut());
    }

    // Offer `text/uri-list` first so GTK3 / Aronnax matches it as the primary URI drop format.
    mf1(src, 0 /* offer */, std::ptr::null(), ddm_ver, 0, c"text/uri-list".as_ptr());
    mf1(src, 0 /* offer */, std::ptr::null(), ddm_ver, 0, c"text/plain".as_ptr());
    if ddm_ver >= 3 {
        mf1(src, 2 /* set_actions: COPY (1) | MOVE (2) */, std::ptr::null(), ddm_ver, 0, 3u32);
    }

    let icon_surf = mf1(
        st.bes_compositor,
        0, /* create_surface */
        st.wl.iface_surface,
        proxy_ver(st, st.bes_compositor).min(4),
        0,
        std::ptr::null::<c_void>(),
    );
    let mut icon_buf = std::ptr::null_mut();
    if !icon_surf.is_null() {
        surface_apply_regions(st, icon_surf, None, Some((0, 0, 0, 0)));
        if let Some((buf_proxy, map, stride)) = acquire_double_shm(
            &st.wl,
            st.bes_shm,
            &mut st.dnd_icon_shm,
            &mut st.dnd_icon_buf_idx,
            DRAG_ICON_W,
            DRAG_ICON_H,
        ) {
            let _cairo_guard = InternalCairoGuard::enter();
            let theme = st.ensure_theme().clone();
            let icon_color = st.icon_color;
            render_drag_icon_surface(&st.api, &mut st.wp_api, map, stride, &theme, icon_color, &item);
            icon_buf = buf_proxy;
        }
    }

    st.self_drag_source = src;
    st.self_drag_item_id = Some(item.id);
    st.self_drag_path = Some(path);
    st.self_drag_offset_x = drag.offset_x;
    st.self_drag_offset_y = drag.offset_y;
    st.self_drag_orig_x = drag.orig_x;
    st.self_drag_orig_y = drag.orig_y;
    st.dnd_icon_surface = icon_surf;
    st.desktop_drag = None;

    let dd_ver = proxy_ver(st, st.g_data_device);
    let pass_icon = if !icon_surf.is_null() && !icon_buf.is_null() {
        icon_surf
    } else {
        std::ptr::null_mut()
    };
    mf4(
        st.g_data_device,
        0, /* start_drag */
        std::ptr::null(),
        dd_ver,
        0,
        src,
        st.bg_surface,
        pass_icon,
        st.last_bg_btn_serial,
    );

    if !pass_icon.is_null() {
        let sver = proxy_ver(st, pass_icon);
        let hx = -((drag.offset_x.round() as i32) + DRAG_ICON_PAD);
        let hy = -((drag.offset_y.round() as i32) + DRAG_ICON_PAD);
        mf3(pass_icon, 1 /* attach */, std::ptr::null(), sver, 0, icon_buf, hx, hy);
        mf4(pass_icon, 2 /* damage */, std::ptr::null(), sver, 0, 0i32, 0i32, DRAG_ICON_W, DRAG_ICON_H);
        mf0(pass_icon, 6 /* commit */, std::ptr::null(), sver, 0);
    }

    render_and_commit_bg(st);
    true
}

pub(crate) unsafe fn handle_self_desktop_drop(st: &mut ShellHookState) {
    let Some(item_id) = st.self_drag_item_id.clone() else {
        return;
    };
    let Some(src_path) = st.self_drag_path.clone() else {
        return;
    };
    let offset_x = st.self_drag_offset_x;
    let offset_y = st.self_drag_offset_y;
    let orig_x = st.self_drag_orig_x;
    let orig_y = st.self_drag_orig_y;

    let (target, _, _) = resolve_external_drop_target(st, st.dnd_x, st.dnd_y, Some(item_id.as_str()));
    match target {
        ExternalDropTarget::Trash => {
            if move_path_to_trash(&src_path).is_ok() {
                remove_desktop_pos_and_clear_sel(st, &item_id);
            }
        }
        ExternalDropTarget::Folder(dest_dir) => {
            if src_path != dest_dir && move_path_into_dir(&src_path, &dest_dir).is_ok() {
                remove_desktop_pos_and_clear_sel(st, &item_id);
            }
        }
        ExternalDropTarget::Desktop { drop_x, drop_y } => {
            let grid = DesktopGrid::from_viewport(&st.taskbar, st.desktop_w, st.desktop_h);
            let occupied: Vec<(f64, f64)> = st
                .desktop_items
                .iter()
                .filter(|it| it.id != item_id)
                .map(|it| (it.x, it.y))
                .collect();
            let ghost_x = drop_x as f64 - offset_x;
            let ghost_y = drop_y as f64 - offset_y;
            let (nx, ny) = grid.nearest_free_slot(ghost_x, ghost_y, &occupied);
            if (nx - orig_x).abs() > 4.0 || (ny - orig_y).abs() > 4.0 {
                st.desktop_positions.set(item_id, nx, ny);
                let _ = save_desktop_positions(&st.desktop_positions);
                st.last_positions_mtime = desktop_positions_mtime();
                st.desktop_click.reset();
            }
        }
    }
}
