//! `LD_PRELOAD` Cairo and Pango C-ABI interposers for `weston-terminal`.

use crate::draw::{fill_clip_rect_opaque, to_device_rect, to_device_xy};
use crate::frame::{draw_besos_terminal_frame, touchup_terminal_corners};
use crate::menu::draw_besos_terminal_menu;
use crate::state::{hook_state, TermMenuItem, WestonBtnRect};
use dragon_common::cairo::{CAIRO_OPERATOR_OVER, CAIRO_OPERATOR_SOURCE, CAIRO_STATUS_SUCCESS};
use std::ffi::{c_char, c_int, c_void, CStr};

/// `LD_PRELOAD` interposer for `cairo_create`.
///
/// # Safety
/// `target` must be a valid `cairo_surface_t*` pointer passed by Cairo callers.
#[no_mangle]
pub unsafe extern "C" fn cairo_create(target: *mut c_void) -> *mut c_void {
    let st = hook_state();
    let Some(real_create) = st.api.create else {
        return std::ptr::null_mut();
    };
    let cr = real_create(target);
    if !cr.is_null() && !target.is_null() {
        if let Some(idx) = st.find_or_alloc_slot(cr, true) {
            st.slots[idx].target = target;
            if let (Some(status_fn), Some(w_fn), Some(h_fn)) = (
                st.api.surface_status,
                st.api.image_surface_get_width,
                st.api.image_surface_get_height,
            ) {
                if status_fn(target) == CAIRO_STATUS_SUCCESS {
                    st.slots[idx].surf_w = w_fn(target);
                    st.slots[idx].surf_h = h_fn(target);
                }
            }
        }
    }
    cr
}

/// `LD_PRELOAD` interposer for `cairo_destroy`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` pointer obtained from `cairo_create`.
#[no_mangle]
pub unsafe extern "C" fn cairo_destroy(cr: *mut c_void) {
    let st = hook_state();
    if let Some(idx) = st.find_or_alloc_slot(cr, false) {
        let slot = st.slots[idx];
        if slot.n_btns >= 1 && !slot.target.is_null() {
            draw_besos_terminal_frame(st, idx);
        } else if slot.menu_font_seen
            && slot.has_menu_rect
            && st.menu_cr == cr
            && !st.menu_items.is_empty()
            && !slot.target.is_null()
        {
            draw_besos_terminal_menu(st, idx);
        } else if !slot.has_title_clip
            && !slot.target.is_null()
            && st.frame_valid
            && slot.surf_w == (st.last_layout.fw + 2 * st.last_layout.fx)
            && slot.surf_h == (st.last_layout.fh + 2 * st.last_layout.fy)
        {
            touchup_terminal_corners(st, slot.target, slot.surf_w, slot.surf_h);
        }
        if st.menu_cr == cr {
            st.menu_cr = std::ptr::null_mut();
            st.menu_items.clear();
        }
        st.slots[idx].cr = std::ptr::null_mut();
    }
    if let Some(real_destroy) = st.api.destroy {
        real_destroy(cr);
    }
}

/// `LD_PRELOAD` interposer for `cairo_set_operator`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` pointer.
#[no_mangle]
pub unsafe extern "C" fn cairo_set_operator(cr: *mut c_void, op: c_int) {
    let st = hook_state();
    if let Some(idx) = st.find_or_alloc_slot(cr, false) {
        st.slots[idx].last_op = op;
    }
    if let Some(f) = st.api.set_operator {
        f(cr, op);
    }
}

/// `LD_PRELOAD` interposer for `cairo_set_source_rgba`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` pointer.
#[no_mangle]
pub unsafe extern "C" fn cairo_set_source_rgba(
    cr: *mut c_void,
    red: f64,
    green: f64,
    blue: f64,
    alpha: f64,
) {
    let st = hook_state();
    let idx = st.find_or_alloc_slot(cr, false);
    if let Some(i) = idx {
        let s = &mut st.slots[i];
        s.last_r = red;
        s.last_g = green;
        s.last_b = blue;
        s.last_a = alpha;
    }
    let last_op = idx.map(|i| st.slots[i].last_op).unwrap_or(CAIRO_OPERATOR_OVER);
    if red == 0.0
        && green == 0.0
        && blue == 0.0
        && ((alpha > 0.72 && alpha < 0.88) || (last_op == CAIRO_OPERATOR_SOURCE && alpha >= 0.72))
    {
        st.reload_theme_if_needed();
        if let Some(i) = idx {
            st.slots[i].is_term_bg = true;
        }
        if let Some(f) = st.api.set_source_rgba {
            f(cr, st.theme.term_bg.r, st.theme.term_bg.g, st.theme.term_bg.b, 1.0);
        }
        return;
    }
    if let Some(i) = idx {
        st.slots[i].is_term_bg = false;
    }
    if let Some(f) = st.api.set_source_rgba {
        f(cr, red, green, blue, alpha);
    }
}

/// `LD_PRELOAD` interposer for `cairo_set_source_rgb`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` pointer.
#[no_mangle]
pub unsafe extern "C" fn cairo_set_source_rgb(cr: *mut c_void, red: f64, green: f64, blue: f64) {
    let st = hook_state();
    if let Some(idx) = st.find_or_alloc_slot(cr, false) {
        let s = &mut st.slots[idx];
        s.is_term_bg = false;
        s.last_r = red;
        s.last_g = green;
        s.last_b = blue;
        s.last_a = 1.0;
        if let Some(bi) = s.pending_btn_idx {
            if bi < 4 && (red - green).abs() < 0.02 && (green - blue).abs() < 0.02 {
                s.btns[bi].fill_gray = red;
            }
        }
    }
    if let Some(f) = st.api.set_source_rgb {
        f(cr, red, green, blue);
    }
}

/// `LD_PRELOAD` interposer for `cairo_paint`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` pointer.
#[no_mangle]
pub unsafe extern "C" fn cairo_paint(cr: *mut c_void) {
    let st = hook_state();
    let idx = st.find_or_alloc_slot(cr, false);
    if let Some(i) = idx {
        if st.slots[i].is_pending_term_paint() {
            st.reload_theme_if_needed();
            if let Some(rgba) = st.api.set_source_rgba {
                rgba(cr, st.theme.term_bg.r, st.theme.term_bg.g, st.theme.term_bg.b, 1.0);
            }
        }
    }
    if let Some(f) = st.api.paint {
        f(cr);
    }
    if let Some(i) = idx {
        let s = &mut st.slots[i];
        s.is_term_bg = false;
        s.last_r = -1.0;
        s.last_a = -1.0;
        s.last_op = CAIRO_OPERATOR_OVER;
    }
}

/// `LD_PRELOAD` interposer for `cairo_set_line_width`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` pointer.
#[no_mangle]
pub unsafe extern "C" fn cairo_set_line_width(cr: *mut c_void, width: f64) {
    let st = hook_state();
    if let Some(idx) = st.find_or_alloc_slot(cr, false) {
        st.slots[idx].last_line_w = width;
    }
    if let Some(f) = st.api.set_line_width {
        f(cr, width);
    }
}

/// `LD_PRELOAD` interposer for `cairo_rectangle`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` pointer.
#[no_mangle]
pub unsafe extern "C" fn cairo_rectangle(
    cr: *mut c_void,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) {
    let st = hook_state();
    if let Some(idx) = st.find_or_alloc_slot(cr, false) {
        let dev_rect = to_device_rect(&st.api, cr, x, y, width, height);
        let s = &mut st.slots[idx];
        s.last_rect = dev_rect;
        s.has_last_rect = true;
        if !s.menu_font_seen {
            if !s.has_title_clip && width > 100.0 && (16.0..=45.0).contains(&height) {
                s.has_title_clip = true;
            } else if s.last_line_w == 1.0
                && (14.0..=38.0).contains(&width)
                && (12.0..=38.0).contains(&height)
                && y <= 60.0
                && s.n_btns < 4
            {
                let bi = s.n_btns;
                s.n_btns += 1;
                s.btns[bi] = WestonBtnRect {
                    x,
                    y,
                    w: width,
                    h: height,
                    fill_gray: 0.88,
                };
                s.pending_btn_idx = Some(bi);
            }
        }
    }
    if let Some(f) = st.api.rectangle {
        f(cr, x, y, width, height);
    }
}

/// `LD_PRELOAD` interposer for `cairo_fill`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` pointer.
#[no_mangle]
pub unsafe extern "C" fn cairo_fill(cr: *mut c_void) {
    let st = hook_state();
    if let Some(idx) = st.find_or_alloc_slot(cr, false) {
        if st.slots[idx].is_term_bg {
            st.slots[idx].is_term_bg = false;
            if let Some(w) = fill_clip_rect_opaque(&st.api, cr, st.theme.term_bg) {
                st.client_w = w;
                st.slots[idx].clear_fill_tracking();
                return;
            }
        }
        let s = &mut st.slots[idx];
        if s.has_last_rect {
            if !s.menu_font_seen {
                if s.last_rect.2 >= 40.0 && s.last_rect.3 >= 18.0 {
                    s.menu_rect = s.last_rect;
                    s.has_menu_rect = true;
                }
            } else if s.last_r > 0.90
                && s.last_g > 0.90
                && s.last_b > 0.90
                && (12.0..=36.0).contains(&s.last_rect.3)
            {
                s.pending_hover_row = Some((s.last_rect.1, s.last_rect.3));
            }
        }
        s.clear_fill_tracking();
    }
    if let Some(f) = st.api.fill {
        f(cr);
    }
}

/// `LD_PRELOAD` interposer for `cairo_select_font_face`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` and `family` a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn cairo_select_font_face(
    cr: *mut c_void,
    family: *const c_char,
    slant: c_int,
    weight: c_int,
) {
    let st = hook_state();
    if let Some(idx) = st.find_or_alloc_slot(cr, false) {
        if st.slots[idx].n_btns == 0 {
            st.slots[idx].menu_font_seen = true;
            st.slots[idx].pending_hover_row = None;
            st.menu_cr = cr;
            st.menu_items.clear();
        }
    }
    if let Some(f) = st.api.select_font_face {
        f(cr, family, slant, weight);
    }
}

/// `LD_PRELOAD` interposer for `cairo_move_to`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` pointer.
#[no_mangle]
pub unsafe extern "C" fn cairo_move_to(cr: *mut c_void, x: f64, y: f64) {
    let st = hook_state();
    if let Some(idx) = st.find_or_alloc_slot(cr, false) {
        if st.slots[idx].menu_font_seen {
            let pos = to_device_xy(&st.api, cr, x, y);
            st.slots[idx].last_move = pos;
        }
    }
    if let Some(f) = st.api.move_to {
        f(cr, x, y);
    }
}

/// `LD_PRELOAD` interposer for `cairo_show_text`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` and `utf8` a valid NUL-terminated C string or null.
#[no_mangle]
pub unsafe extern "C" fn cairo_show_text(cr: *mut c_void, utf8: *const c_char) {
    let st = hook_state();
    if !utf8.is_null() {
        if let Some(idx) = st.find_or_alloc_slot(cr, false) {
            if st.slots[idx].menu_font_seen && st.menu_cr == cr {
                if let Ok(label) = CStr::from_ptr(utf8).to_str() {
                    if !label.is_empty() {
                        let hover = st.slots[idx].pending_hover_row.take();
                        let (tx, ty) = st.slots[idx].last_move;
                        st.menu_items.push(TermMenuItem {
                            label: label.to_string(),
                            x: tx,
                            y: ty,
                            hovered: hover.is_some(),
                            row_y: hover.map(|h| h.0).unwrap_or(0.0),
                            row_h: hover.map(|h| h.1).unwrap_or(20.0),
                        });
                    }
                }
            }
        }
    }
    if let Some(f) = st.api.show_text {
        f(cr, utf8);
    }
}

/// `LD_PRELOAD` interposer for `pango_layout_set_text`.
///
/// # Safety
/// `layout` must be a valid `PangoLayout*`, and `text` must be either null or readable for
/// `length` bytes (or NUL-terminated when `length < 0`).
#[no_mangle]
pub unsafe extern "C" fn pango_layout_set_text(
    layout: *mut c_void,
    text: *const c_char,
    length: c_int,
) {
    let st = hook_state();
    if !text.is_null() {
        let bytes = if length < 0 {
            CStr::from_ptr(text).to_bytes()
        } else {
            std::slice::from_raw_parts(text as *const u8, length as usize)
        };
        if !bytes.is_empty() && bytes.len() < 255 && !bytes.contains(&b'\n') {
            if let Ok(s) = std::str::from_utf8(bytes) {
                st.last_title.clear();
                st.last_title.push_str(s);
            }
        }
    }
    if let Some(f) = st.api.pango_layout_set_text {
        f(layout, text, length);
    }
}
