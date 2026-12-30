//! Multi-output surface isolation for secondary monitors in `weston-desktop-shell`.
//!
//! Keeps the primary output (`st.bg_surface`, `st.panel_surface`) owning Dragon's Floating
//! Bar/Taskbar/Dock, desktop icons, Quick Settings, Start Menu, and Spotlight, while secondary
//! hotplugged outputs receive clean scaled wallpapers (updated live on theme/wallpaper change)
//! and collapsed 1×1 transparent panel placeholders instead of stealing primary state.

use crate::desktop_bg::render_wallpaper_into_image;
use crate::state::{InternalCairoGuard, ShellHookState, BES_REAL_MARSHAL_FLAGS};
use crate::wl_call::{
    acquire_double_shm, ensure_shm_buf, flush_wl_display, mf1, mf3, mf4, proxy_ver,
    surface_apply_regions, surface_attach_damage_commit, BesShmBuf,
};
use dragon_common::cairo::{CAIRO_FORMAT_ARGB32, CAIRO_OPERATOR_SOURCE};
use std::ffi::c_void;

pub(crate) struct ExtraBgSurface {
    pub(crate) surface: *mut c_void,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) shm: [BesShmBuf; 2],
    pub(crate) buf_idx: usize,
}

impl ExtraBgSurface {
    fn new(surface: *mut c_void) -> Self {
        Self {
            surface,
            width: 0,
            height: 0,
            shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            buf_idx: 0,
        }
    }
}

pub(crate) struct MultiOutputState {
    pub(crate) extra_bgs: Vec<ExtraBgSurface>,
    pub(crate) extra_panels: Vec<*mut c_void>,
    pub(crate) blank_panel_shm: BesShmBuf,
}

impl MultiOutputState {
    pub(crate) const fn empty() -> Self {
        Self {
            extra_bgs: Vec::new(),
            extra_panels: Vec::new(),
            blank_panel_shm: BesShmBuf::empty(),
        }
    }

    #[inline]
    pub(crate) fn is_extra_bg(&self, surf: *mut c_void) -> bool {
        !surf.is_null() && self.extra_bgs.iter().any(|b| b.surface == surf)
    }

    #[inline]
    pub(crate) fn is_extra_panel(&self, surf: *mut c_void) -> bool {
        !surf.is_null() && self.extra_panels.contains(&surf)
    }

    #[inline]
    pub(crate) fn has_extra_bgs(&self) -> bool {
        !self.extra_bgs.is_empty()
    }
}

pub(crate) fn register_background_surface(st: &mut ShellHookState, surf: *mut c_void) {
    if surf.is_null() || surf == st.bg_surface {
        return;
    }
    if st.bg_surface.is_null() {
        st.bg_surface = surf;
    } else if !st.multi_out.is_extra_bg(surf) {
        st.multi_out.extra_bgs.push(ExtraBgSurface::new(surf));
    }
}

pub(crate) fn register_panel_surface(st: &mut ShellHookState, surf: *mut c_void) {
    if surf.is_null() || surf == st.panel_surface {
        return;
    }
    if st.panel_surface.is_null() {
        st.panel_surface = surf;
    } else if !st.multi_out.is_extra_panel(surf) {
        st.multi_out.extra_panels.push(surf);
    }
}

pub(crate) fn handle_surface_destroyed(st: &mut ShellHookState, surf: *mut c_void) {
    if surf.is_null() {
        return;
    }
    if surf == st.bg_surface {
        if let Some(promoted) = st.multi_out.extra_bgs.first() {
            st.bg_surface = promoted.surface;
            if promoted.width >= 320 && promoted.height >= 200 {
                st.desktop_w = promoted.width;
                st.desktop_h = promoted.height;
                st.display_resized_pending = true;
            }
            st.multi_out.extra_bgs.remove(0);
        } else {
            st.bg_surface = std::ptr::null_mut();
        }
        return;
    }
    if surf == st.panel_surface {
        st.panel_surface = if !st.multi_out.extra_panels.is_empty() {
            st.multi_out.extra_panels.remove(0)
        } else {
            std::ptr::null_mut()
        };
        return;
    }
    st.multi_out.extra_bgs.retain(|b| b.surface != surf);
    st.multi_out.extra_panels.retain(|&p| p != surf);
}

/// Collapses secondary-output Weston panels to a 1×1 transparent pass-through surface so
/// Monitor 2 stays clean and never renders a duplicate stock gray Weston bar.
pub(crate) unsafe fn attach_blank_extra_panel(st: &mut ShellHookState, surf: *mut c_void) {
    if surf.is_null() || st.bes_shm.is_null() || BES_REAL_MARSHAL_FLAGS.is_null() {
        return;
    }
    if !ensure_shm_buf(&st.wl, st.bes_shm, &mut st.multi_out.blank_panel_shm, 1, 1) {
        return;
    }
    let sb = &st.multi_out.blank_panel_shm;
    if sb.buffer.is_null() || sb.map.is_null() {
        return;
    }
    std::ptr::write_bytes(sb.map, 0, 4);
    let sver = proxy_ver(st, surf);
    if sver >= 3 {
        mf1(surf, 8 /* set_buffer_scale */, std::ptr::null(), sver, 0, 1i32);
    }
    mf3(surf, 1 /* attach */, std::ptr::null(), sver, 0, sb.buffer, 0i32, 0i32);
    mf4(surf, 2 /* damage */, std::ptr::null(), sver, 0, 0i32, 0i32, 1i32, 1i32);
    surface_apply_regions(st, surf, None, Some((0, 0, 0, 0)));
}

unsafe fn render_extra_bg_at_index(st: &mut ShellHookState, idx: usize) {
    if idx >= st.multi_out.extra_bgs.len()
        || st.bes_shm.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
    {
        return;
    }
    let surf = st.multi_out.extra_bgs[idx].surface;
    let w = st.multi_out.extra_bgs[idx].width;
    let h = st.multi_out.extra_bgs[idx].height;
    if surf.is_null() || w < 320 || h < 200 {
        return;
    }

    let theme = st.ensure_theme().clone();
    st.wp_api.set_active_accent(theme.accent_color, theme.is_dark);
    let bg = st.ensure_background().clone();
    let extra = &mut st.multi_out.extra_bgs[idx];
    let Some((buf_proxy, map, stride)) = acquire_double_shm(
        &st.wl,
        st.bes_shm,
        &mut extra.shm,
        &mut extra.buf_idx,
        w,
        h,
    ) else {
        return;
    };

    if let (Some(cs_data), Some(flush), Some(s_destroy)) = (
        st.api.image_surface_create_for_data,
        st.api.surface_flush,
        st.api.surface_destroy,
    ) {
        let cs = cs_data(map, CAIRO_FORMAT_ARGB32, w, h, stride);
        if !cs.is_null() {
            let _guard = InternalCairoGuard::enter();
            render_wallpaper_into_image(&st.api, &mut st.wp_api, &bg, cs, w, h);
            flush(cs);
            s_destroy(cs);
        }
    }

    let sver = proxy_ver(st, surf);
    if sver >= 3 {
        mf1(surf, 8 /* set_buffer_scale */, std::ptr::null(), sver, 0, 1i32);
    }
    surface_attach_damage_commit(st, surf, buf_proxy, w, h);
}

/// Records dimensions for a secondary background surface and repaints its wallpaper.
pub(crate) unsafe fn configure_extra_bg(
    st: &mut ShellHookState,
    surf: *mut c_void,
    width: i32,
    height: i32,
) -> bool {
    let Some(idx) = st.multi_out.extra_bgs.iter().position(|b| b.surface == surf) else {
        return false;
    };
    st.multi_out.extra_bgs[idx].width = width;
    st.multi_out.extra_bgs[idx].height = height;
    render_extra_bg_at_index(st, idx);
    flush_wl_display(st);
    true
}

/// Re-renders wallpaper on all active secondary monitors (called on wallpaper/theme/display sync).
#[cfg(not(test))]
pub(crate) unsafe fn render_and_commit_all_extra_bgs(st: &mut ShellHookState) {
    let count = st.multi_out.extra_bgs.len();
    for idx in 0..count {
        render_extra_bg_at_index(st, idx);
    }
    if count > 0 {
        flush_wl_display(st);
    }
}

/// Blits the current wallpaper directly onto a secondary monitor's Cairo target without
/// touching primary desktop dimensions or `st.clean_bg_surface`.
pub(crate) unsafe fn paint_wallpaper_onto_secondary_target(
    st: &mut ShellHookState,
    cr: *mut c_void,
    pix_w: i32,
    pix_h: i32,
) {
    let (Some(cs_create), Some(s_destroy), Some(set_op), Some(set_surf), Some(paint)) = (
        st.api.image_surface_create,
        st.api.surface_destroy,
        st.api.set_operator,
        st.api.set_source_surface,
        st.api.paint,
    ) else {
        return;
    };
    let tmp = cs_create(CAIRO_FORMAT_ARGB32, pix_w, pix_h);
    if tmp.is_null() {
        return;
    }
    let theme = st.ensure_theme().clone();
    st.wp_api.set_active_accent(theme.accent_color, theme.is_dark);
    let bg = st.ensure_background().clone();
    let _guard = InternalCairoGuard::enter();
    render_wallpaper_into_image(&st.api, &mut st.wp_api, &bg, tmp, pix_w, pix_h);
    if let Some(save) = st.api.save {
        save(cr);
    }
    if let Some(ident) = st.api.identity_matrix {
        ident(cr);
    }
    set_op(cr, CAIRO_OPERATOR_SOURCE);
    set_surf(cr, tmp, 0.0, 0.0);
    paint(cr);
    if let Some(restore) = st.api.restore {
        restore(cr);
    }
    s_destroy(tmp);
}
