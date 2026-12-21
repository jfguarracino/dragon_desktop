//! Wayland SHM buffer allocation, surface region helpers, subsurface creation, and cursor re-apply.

use super::{mf0, mf1, mf3, mf4, mf6, proxy_ver, WlCoreSyms};
use crate::state::{ShellHookState, BES_REAL_MARSHAL_FLAGS};
use dragon_common::sys::{
    close, ftruncate, mkstemp, mmap, munmap, unlink, MAP_FAILED, MAP_SHARED, PROT_READ, PROT_WRITE,
};
use std::ffi::{c_char, c_void};

pub(crate) struct BesShmBuf {
    pub(crate) pool: *mut c_void,
    pub(crate) buffer: *mut c_void,
    pub(crate) map: *mut u8,
    pub(crate) map_size: usize,
    pub(crate) w: i32,
    pub(crate) h: i32,
    pub(crate) stride: i32,
}

impl BesShmBuf {
    pub(crate) const fn empty() -> Self {
        Self {
            pool: std::ptr::null_mut(),
            buffer: std::ptr::null_mut(),
            map: std::ptr::null_mut(),
            map_size: 0,
            w: 0,
            h: 0,
            stride: 0,
        }
    }
}

pub(crate) unsafe fn destroy_shm_buf(wl: &WlCoreSyms, sb: &mut BesShmBuf) {
    if !sb.buffer.is_null() {
        if !BES_REAL_MARSHAL_FLAGS.is_null() {
            mf0(sb.buffer, 0 /* destroy */, std::ptr::null(), 1, 1);
        } else if let Some(d) = wl.proxy_destroy {
            d(sb.buffer);
        }
        sb.buffer = std::ptr::null_mut();
    }
    if !sb.pool.is_null() {
        if !BES_REAL_MARSHAL_FLAGS.is_null() {
            mf0(sb.pool, 1 /* destroy */, std::ptr::null(), 1, 1);
        } else if let Some(d) = wl.proxy_destroy {
            d(sb.pool);
        }
        sb.pool = std::ptr::null_mut();
    }
    if !sb.map.is_null() && sb.map as *mut c_void != MAP_FAILED {
        munmap(sb.map as *mut c_void, sb.map_size);
        sb.map = std::ptr::null_mut();
    }
    sb.map_size = 0;
    sb.w = 0;
    sb.h = 0;
    sb.stride = 0;
}

pub(crate) unsafe fn ensure_shm_buf(
    wl: &WlCoreSyms,
    bes_shm: *mut c_void,
    sb: &mut BesShmBuf,
    w: i32,
    h: i32,
) -> bool {
    if bes_shm.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
        || wl.iface_shm_pool.is_null()
        || wl.iface_buffer.is_null()
        || w <= 0
        || h <= 0
    {
        return false;
    }
    if !sb.buffer.is_null() && sb.w == w && sb.h == h {
        return true;
    }

    destroy_shm_buf(wl, sb);
    let stride = w * 4;
    let sz = stride as usize * h as usize;

    let mut tmpl = *b"/tmp/.besos-wl-shm-XXXXXX\0";
    let fd = mkstemp(tmpl.as_mut_ptr() as *mut c_char);
    if fd < 0 {
        return false;
    }
    unlink(tmpl.as_ptr() as *const c_char);
    if ftruncate(fd, sz as i64) < 0 {
        close(fd);
        return false;
    }

    let map = mmap(std::ptr::null_mut(), sz, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if map == MAP_FAILED {
        close(fd);
        return false;
    }

    let pool = mf3(
        bes_shm, 0, /* create_pool */ wl.iface_shm_pool, 1, 0, std::ptr::null::<c_void>(), fd,
        sz as i32,
    );
    close(fd);
    if pool.is_null() {
        munmap(map, sz);
        return false;
    }

    let buf = mf6(
        pool, 0, /* create_buffer */ wl.iface_buffer, 1, 0, std::ptr::null::<c_void>(), 0i32, w,
        h, stride, 0i32, /* ARGB8888 */
    );
    if buf.is_null() {
        if let Some(d) = wl.proxy_destroy {
            d(pool);
        }
        munmap(map, sz);
        return false;
    }

    sb.pool = pool;
    sb.buffer = buf;
    sb.map = map as *mut u8;
    sb.map_size = sz;
    sb.w = w;
    sb.h = h;
    sb.stride = stride;
    true
}

/// Flips a double-buffered SHM pair and ensures the active slot matches `(w, h)`.
pub(crate) unsafe fn acquire_double_shm(
    wl: &WlCoreSyms,
    bes_shm: *mut c_void,
    bufs: &mut [BesShmBuf; 2],
    idx: &mut usize,
    w: i32,
    h: i32,
) -> Option<(*mut c_void, *mut u8, i32)> {
    *idx ^= 1;
    let sb = &mut bufs[*idx];
    if ensure_shm_buf(wl, bes_shm, sb, w, h) && !sb.buffer.is_null() && !sb.map.is_null() {
        Some((sb.buffer, sb.map, sb.stride))
    } else {
        None
    }
}

pub(crate) unsafe fn surface_apply_regions(
    st: &ShellHookState,
    surf: *mut c_void,
    opaque: Option<(i32, i32, i32, i32)>,
    input: Option<(i32, i32, i32, i32)>,
) {
    if surf.is_null()
        || st.bes_compositor.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
        || st.wl.iface_region.is_null()
    {
        return;
    }
    let sver = proxy_ver(st, surf);

    for (opcode, rect) in [(4u32, opaque), (5u32, input)] {
        if let Some((rx, ry, rw, rh)) = rect {
            let reg = mf1(
                st.bes_compositor,
                1, /* create_region */
                st.wl.iface_region,
                1,
                0,
                std::ptr::null::<c_void>(),
            );
            if !reg.is_null() {
                mf4(reg, 1 /* add */, std::ptr::null(), 1, 0, rx, ry, rw, rh);
                mf1(surf, opcode, std::ptr::null(), sver, 0, reg);
                mf0(reg, 0 /* destroy */, std::ptr::null(), 1, 1);
            }
        } else {
            mf1(surf, opcode, std::ptr::null(), sver, 0, std::ptr::null::<c_void>());
        }
    }
}

pub(crate) unsafe fn surface_attach_damage_commit(
    st: &ShellHookState,
    surf: *mut c_void,
    buf_proxy: *mut c_void,
    w: i32,
    h: i32,
) {
    let sver = proxy_ver(st, surf);
    mf3(surf, 1 /* attach */, std::ptr::null(), sver, 0, buf_proxy, 0i32, 0i32);
    mf4(surf, 2 /* damage */, std::ptr::null(), sver, 0, 0i32, 0i32, w, h);
    mf0(surf, 6 /* commit */, std::ptr::null(), sver, 0);
}

pub(crate) unsafe fn surface_detach_and_commit(st: &ShellHookState, surf: *mut c_void) {
    if !surf.is_null() && !BES_REAL_MARSHAL_FLAGS.is_null() {
        let sver = proxy_ver(st, surf);
        mf3(
            surf,
            1, /* attach NULL */
            std::ptr::null(),
            sver,
            0,
            std::ptr::null::<c_void>(),
            0i32,
            0i32,
        );
        mf0(surf, 6 /* commit */, std::ptr::null(), sver, 0);
    }
}

/// Creates a desynchronized `wl_subsurface` stacked above `st.panel_surface`.
pub(crate) unsafe fn create_panel_subsurface(st: &ShellHookState) -> Option<(*mut c_void, *mut c_void)> {
    if st.bes_compositor.is_null()
        || st.bes_subcompositor.is_null()
        || st.panel_surface.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
        || st.wl.iface_surface.is_null()
        || st.wl.iface_subsurface.is_null()
    {
        return None;
    }
    let surf = mf1(
        st.bes_compositor,
        0, /* create_surface */
        st.wl.iface_surface,
        proxy_ver(st, st.bes_compositor).min(4),
        0,
        std::ptr::null::<c_void>(),
    );
    if surf.is_null() {
        return None;
    }
    let sub = mf3(
        st.bes_subcompositor,
        1, /* get_subsurface */
        st.wl.iface_subsurface,
        1,
        0,
        std::ptr::null::<c_void>(),
        surf,
        st.panel_surface,
    );
    if sub.is_null() {
        let sver = proxy_ver(st, surf);
        mf0(surf, 0 /* destroy */, std::ptr::null(), sver, 1);
        return None;
    }
    mf0(sub, 5 /* set_desync */, std::ptr::null(), 1, 0);
    mf1(sub, 2 /* place_above */, std::ptr::null(), 1, 0, st.panel_surface);
    Some((surf, sub))
}

/// Reapplies `weston-desktop-shell`'s saved cursor surface when pointer enters an overlay surface.
pub(crate) unsafe fn apply_saved_cursor(
    st: &ShellHookState,
    pointer: *mut c_void,
    serial: u32,
) -> bool {
    if !st.g_cursor_surface.is_null() && !BES_REAL_MARSHAL_FLAGS.is_null() {
        let pver = proxy_ver(st, pointer);
        mf4(
            pointer,
            0, /* set_cursor */
            std::ptr::null(),
            pver,
            0,
            serial,
            st.g_cursor_surface,
            st.g_cursor_hx,
            st.g_cursor_hy,
        );
        true
    } else {
        false
    }
}
