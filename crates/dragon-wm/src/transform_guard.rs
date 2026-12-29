//! Lock-free `libweston-13` transform cleanliness interposers.
//!
//! In `libweston-13`, `weston_coord_global_to_surface()` and `weston_coord_surface_to_global()`
//! execute `assert(!view->transform.dirty)` (`SIGABRT` on failure), while `weston_view_set_position()`
//! and `weston_view_set_position_with_offset()` leave `view->transform.dirty = true` until the next
//! output repaint tick. During interactive dragging, resizing, snapping, or `Super+Right/Middle-Click`
//! events arriving before the next vblank repaint, that stale dirty bit aborts Weston immediately.
//!
//! These lock-free interposers flush `weston_view_update_transform(view)` (an O(1) no-op when
//! already clean) before coordinate conversions and after view repositioning so no pointer, resize,
//! drag, or rotate callback can ever hit `Assertion '!view->transform.dirty' failed.`

use crate::abi::WestonCoordGlobal;
#[cfg(not(test))]
use crate::abi::WestonCoordSurface;
#[cfg(not(test))]
use dragon_common::sys::{resolve_next, resolve_sym};
#[cfg(not(test))]
use std::ffi::c_void;
#[cfg(not(test))]
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(not(test))]
type ViewUpdateTransformFn = unsafe extern "C" fn(*mut c_void);
#[cfg(not(test))]
type ViewSetPositionFn = unsafe extern "C" fn(*mut c_void, WestonCoordGlobal);
#[cfg(not(test))]
type ViewSetPositionWithOffsetFn =
    unsafe extern "C" fn(*mut c_void, WestonCoordGlobal, WestonCoordSurface);
#[cfg(not(test))]
type CoordGlobalToSurfaceFn =
    unsafe extern "C" fn(*mut c_void, WestonCoordGlobal) -> WestonCoordSurface;
#[cfg(not(test))]
type CoordSurfaceToGlobalFn =
    unsafe extern "C" fn(*mut c_void, WestonCoordSurface) -> WestonCoordGlobal;
#[cfg(not(test))]
type FocusTwoArgFn = unsafe extern "C" fn(*mut c_void, *mut c_void);
#[cfg(not(test))]
type TabletToolSetFocusFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void);

#[cfg(not(test))]
static REAL_VIEW_UPDATE_TRANSFORM: AtomicUsize = AtomicUsize::new(0);
#[cfg(not(test))]
static REAL_VIEW_SET_POSITION: AtomicUsize = AtomicUsize::new(0);
#[cfg(not(test))]
static REAL_VIEW_SET_POSITION_WITH_OFFSET: AtomicUsize = AtomicUsize::new(0);
#[cfg(not(test))]
static REAL_COORD_GLOBAL_TO_SURFACE: AtomicUsize = AtomicUsize::new(0);
#[cfg(not(test))]
static REAL_COORD_SURFACE_TO_GLOBAL: AtomicUsize = AtomicUsize::new(0);
#[cfg(not(test))]
static REAL_POINTER_SET_FOCUS: AtomicUsize = AtomicUsize::new(0);
#[cfg(not(test))]
static REAL_TOUCH_SET_FOCUS: AtomicUsize = AtomicUsize::new(0);
#[cfg(not(test))]
static REAL_TABLET_TOOL_SET_FOCUS: AtomicUsize = AtomicUsize::new(0);

#[cfg(not(test))]
#[inline]
unsafe fn resolve_cached_sym(slot: &AtomicUsize, sym: &[u8]) -> usize {
    let cached = slot.load(Ordering::Acquire);
    if cached != 0 {
        return cached;
    }
    let ptr = resolve_sym(sym) as usize;
    if ptr != 0 {
        slot.store(ptr, Ordering::Release);
    }
    ptr
}

#[cfg(not(test))]
#[inline]
unsafe fn resolve_cached_next(slot: &AtomicUsize, sym: &[u8]) -> usize {
    let cached = slot.load(Ordering::Acquire);
    if cached != 0 {
        return cached;
    }
    let ptr = resolve_next(sym) as usize;
    if ptr != 0 {
        slot.store(ptr, Ordering::Release);
    }
    ptr
}

/// Immediately updates `view`'s cached transform matrix if dirty (`weston_view_update_transform`).
/// Safe on any valid `weston_view*` and an O(1) fast-path no-op when `!view->transform.dirty`.
#[cfg(not(test))]
#[inline]
pub(crate) unsafe fn ensure_view_transform_clean(view: *mut c_void) {
    if view.is_null() {
        return;
    }
    // Guard against partially torn-down views with a null surface pointer (`view->surface` at +0).
    if (*(view as *const *mut c_void)).is_null() {
        return;
    }
    let f_ptr = resolve_cached_sym(&REAL_VIEW_UPDATE_TRANSFORM, b"weston_view_update_transform\0");
    if f_ptr != 0 {
        let f: ViewUpdateTransformFn = std::mem::transmute(f_ptr);
        f(view);
    }
}

/// Returns `true` when both coordinates are finite and safe to forward to `weston_view_set_position`.
#[inline]
pub fn coords_are_finite(pos: WestonCoordGlobal) -> bool {
    pos.x.is_finite() && pos.y.is_finite()
}

/// `LD_PRELOAD` interposer for `weston_coord_global_to_surface`.
/// Flushes `view->transform.dirty` before forwarding to `libweston-13`.
///
/// # Safety
/// Must only be invoked by `libweston-13` / Weston plugins with a valid `weston_view*`.
#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn weston_coord_global_to_surface(
    view: *mut c_void,
    pos: WestonCoordGlobal,
) -> WestonCoordSurface {
    ensure_view_transform_clean(view);
    let f_ptr =
        resolve_cached_next(&REAL_COORD_GLOBAL_TO_SURFACE, b"weston_coord_global_to_surface\0");
    if f_ptr != 0 {
        let f: CoordGlobalToSurfaceFn = std::mem::transmute(f_ptr);
        return f(view, pos);
    }
    WestonCoordSurface { x: 0.0, y: 0.0, extra: 0 }
}

/// `LD_PRELOAD` interposer for `weston_coord_surface_to_global`.
/// Flushes `view->transform.dirty` before forwarding to `libweston-13`.
///
/// # Safety
/// Must only be invoked by `libweston-13` / Weston plugins with a valid `weston_view*`.
#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn weston_coord_surface_to_global(
    view: *mut c_void,
    pos: WestonCoordSurface,
) -> WestonCoordGlobal {
    ensure_view_transform_clean(view);
    let f_ptr =
        resolve_cached_next(&REAL_COORD_SURFACE_TO_GLOBAL, b"weston_coord_surface_to_global\0");
    if f_ptr != 0 {
        let f: CoordSurfaceToGlobalFn = std::mem::transmute(f_ptr);
        return f(view, pos);
    }
    WestonCoordGlobal { x: 0.0, y: 0.0 }
}

/// `LD_PRELOAD` interposer for `weston_view_set_position`.
/// Synchronizes the view transform immediately after repositioning so internal `libweston`
/// pointer/focus/pick callers never observe a stale `view->transform.dirty == true`.
///
/// # Safety
/// Must only be invoked by `libweston-13` / Weston plugins with a valid `weston_view*`.
#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn weston_view_set_position(view: *mut c_void, pos: WestonCoordGlobal) {
    if view.is_null() || !coords_are_finite(pos) {
        return;
    }
    let f_ptr = resolve_cached_next(&REAL_VIEW_SET_POSITION, b"weston_view_set_position\0");
    if f_ptr != 0 {
        let f: ViewSetPositionFn = std::mem::transmute(f_ptr);
        f(view, pos);
        ensure_view_transform_clean(view);
    }
}

/// `LD_PRELOAD` interposer for `weston_view_set_position_with_offset`.
/// Synchronizes the view transform immediately after resize/commit offset repositioning.
///
/// # Safety
/// Must only be invoked by `libweston-13` / Weston plugins with a valid `weston_view*`.
#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn weston_view_set_position_with_offset(
    view: *mut c_void,
    pos: WestonCoordGlobal,
    offset: WestonCoordSurface,
) {
    if view.is_null() || !coords_are_finite(pos) {
        return;
    }
    let f_ptr = resolve_cached_next(
        &REAL_VIEW_SET_POSITION_WITH_OFFSET,
        b"weston_view_set_position_with_offset\0",
    );
    if f_ptr != 0 {
        let f: ViewSetPositionWithOffsetFn = std::mem::transmute(f_ptr);
        f(view, pos, offset);
        ensure_view_transform_clean(view);
    }
}

/// `LD_PRELOAD` interposer for `weston_pointer_set_focus`.
///
/// Works around an upstream `libweston-13` / `desktop-shell.so` bug where `shell_grab_start()`
/// focuses `shell->grab_surface`'s view while `view->transform.dirty` is still set, causing
/// `weston_pointer_set_focus()`'s internal `weston_coord_global_to_surface()` call to abort
/// Weston (`SIGABRT`) during window move, resize, or rotate grabs.
///
/// # Safety
/// Must only be invoked by `libweston-13` / Weston plugins with valid pointers.
#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn weston_pointer_set_focus(pointer: *mut c_void, view: *mut c_void) {
    ensure_view_transform_clean(view);
    let f_ptr = resolve_cached_next(&REAL_POINTER_SET_FOCUS, b"weston_pointer_set_focus\0");
    if f_ptr != 0 {
        let f: FocusTwoArgFn = std::mem::transmute(f_ptr);
        f(pointer, view);
    }
}

/// `LD_PRELOAD` interposer for `weston_touch_set_focus`.
/// Ensures `view->transform.dirty` is clean before touch grab focus changes.
///
/// # Safety
/// Must only be invoked by `libweston-13` / Weston plugins with valid pointers.
#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn weston_touch_set_focus(touch: *mut c_void, view: *mut c_void) {
    ensure_view_transform_clean(view);
    let f_ptr = resolve_cached_next(&REAL_TOUCH_SET_FOCUS, b"weston_touch_set_focus\0");
    if f_ptr != 0 {
        let f: FocusTwoArgFn = std::mem::transmute(f_ptr);
        f(touch, view);
    }
}

/// `LD_PRELOAD` interposer for `weston_tablet_tool_set_focus`.
/// Ensures `view->transform.dirty` is clean before stylus/tablet grab focus changes.
///
/// # Safety
/// Must only be invoked by `libweston-13` / Weston plugins with valid pointers.
#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn weston_tablet_tool_set_focus(
    tool: *mut c_void,
    view: *mut c_void,
    time: *const c_void,
) {
    ensure_view_transform_clean(view);
    let f_ptr = resolve_cached_next(
        &REAL_TABLET_TOOL_SET_FOCUS,
        b"weston_tablet_tool_set_focus\0",
    );
    if f_ptr != 0 {
        let f: TabletToolSetFocusFn = std::mem::transmute(f_ptr);
        f(tool, view, time);
    }
}
