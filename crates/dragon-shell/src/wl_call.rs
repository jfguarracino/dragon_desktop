//! Wayland dynamic symbols, typed `wl_proxy_marshal_flags` invokers, SHM pools, and surface helpers.

mod shm;

pub(crate) use shm::{
    acquire_double_shm, apply_saved_cursor, create_panel_subsurface, ensure_shm_buf,
    surface_apply_regions, surface_attach_damage_commit, surface_detach_and_commit, BesShmBuf,
};

use crate::state::{ShellHookState, BES_REAL_MARSHAL_FLAGS};
use dragon_common::sys::{dlsym, resolve_next, resolve_sym, RTLD_DEFAULT};
use std::ffi::{c_char, c_int, c_void, CStr};

pub(crate) const MAX_TRACKED_WL_BUFS: usize = 64;

pub(crate) type AddListenerFn =
    unsafe extern "C" fn(*mut c_void, *mut *mut c_void, *mut c_void) -> c_int;
pub(crate) type WlProxyGetClassFn = unsafe extern "C" fn(*mut c_void) -> *const c_char;
pub(crate) type WlProxyGetVersionFn = unsafe extern "C" fn(*mut c_void) -> u32;
pub(crate) type WlProxyDestroyFn = unsafe extern "C" fn(*mut c_void);
pub(crate) type WlDisplayFlushFn = unsafe extern "C" fn(*mut c_void) -> c_int;
pub(crate) type EpollWaitFn = unsafe extern "C" fn(c_int, *mut c_void, c_int, c_int) -> c_int;

#[derive(Clone, Copy)]
pub(crate) struct TrackedWlBuf {
    pub(crate) proxy: *mut c_void,
    pub(crate) release_fn: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub(crate) data: *mut c_void,
    pub(crate) wants_release: bool,
}

impl TrackedWlBuf {
    pub(crate) const fn empty() -> Self {
        Self {
            proxy: std::ptr::null_mut(),
            release_fn: None,
            data: std::ptr::null_mut(),
            wants_release: false,
        }
    }
}

pub(crate) struct WlCoreSyms {
    pub(crate) add_listener: Option<AddListenerFn>,
    pub(crate) get_class: Option<WlProxyGetClassFn>,
    pub(crate) get_version: Option<WlProxyGetVersionFn>,
    pub(crate) proxy_destroy: Option<WlProxyDestroyFn>,
    pub(crate) display_flush: Option<WlDisplayFlushFn>,
    pub(crate) real_epoll_wait: Option<EpollWaitFn>,
    pub(crate) proxy_marshal: *mut c_void,
    pub(crate) iface_compositor: *const c_void,
    pub(crate) iface_shm: *const c_void,
    pub(crate) iface_shm_pool: *const c_void,
    pub(crate) iface_buffer: *const c_void,
    pub(crate) iface_surface: *const c_void,
    pub(crate) iface_region: *const c_void,
    pub(crate) iface_subcompositor: *const c_void,
    pub(crate) iface_subsurface: *const c_void,
    pub(crate) iface_callback: *const c_void,
    pub(crate) iface_data_device_manager: *const c_void,
    pub(crate) iface_data_source: *const c_void,
}

unsafe fn opt_fn<T: Copy>(ptr: *mut c_void) -> Option<T> {
    if ptr.is_null() {
        None
    } else {
        Some(*(&ptr as *const *mut c_void as *const T))
    }
}

impl WlCoreSyms {
    pub(crate) const fn empty() -> Self {
        Self {
            add_listener: None,
            get_class: None,
            get_version: None,
            proxy_destroy: None,
            display_flush: None,
            real_epoll_wait: None,
            proxy_marshal: std::ptr::null_mut(),
            iface_compositor: std::ptr::null(),
            iface_shm: std::ptr::null(),
            iface_shm_pool: std::ptr::null(),
            iface_buffer: std::ptr::null(),
            iface_surface: std::ptr::null(),
            iface_region: std::ptr::null(),
            iface_subcompositor: std::ptr::null(),
            iface_subsurface: std::ptr::null(),
            iface_callback: std::ptr::null(),
            iface_data_device_manager: std::ptr::null(),
            iface_data_source: std::ptr::null(),
        }
    }

    pub(crate) unsafe fn resolve_missing(&mut self) {
        macro_rules! load_fn {
            ($field:ident, $resolver:ident, $sym:literal) => {
                if self.$field.is_none() {
                    self.$field = opt_fn($resolver($sym));
                }
            };
        }
        macro_rules! load_iface {
            ($field:ident, $sym:expr) => {
                if self.$field.is_null() {
                    self.$field = dlsym(RTLD_DEFAULT, $sym.as_ptr());
                }
            };
        }

        if BES_REAL_MARSHAL_FLAGS.is_null() {
            BES_REAL_MARSHAL_FLAGS = resolve_next(b"wl_proxy_marshal_flags\0");
        }
        load_fn!(add_listener, resolve_next, b"wl_proxy_add_listener\0");
        load_fn!(get_class, resolve_sym, b"wl_proxy_get_class\0");
        load_fn!(get_version, resolve_sym, b"wl_proxy_get_version\0");
        load_fn!(proxy_destroy, resolve_sym, b"wl_proxy_destroy\0");
        load_fn!(display_flush, resolve_sym, b"wl_display_flush\0");
        load_fn!(real_epoll_wait, resolve_next, b"epoll_wait\0");
        if self.proxy_marshal.is_null() {
            self.proxy_marshal = resolve_sym(b"wl_proxy_marshal\0");
        }
        load_iface!(iface_compositor, c"wl_compositor_interface");
        load_iface!(iface_shm, c"wl_shm_interface");
        load_iface!(iface_shm_pool, c"wl_shm_pool_interface");
        load_iface!(iface_buffer, c"wl_buffer_interface");
        load_iface!(iface_surface, c"wl_surface_interface");
        load_iface!(iface_region, c"wl_region_interface");
        load_iface!(iface_subcompositor, c"wl_subcompositor_interface");
        load_iface!(iface_subsurface, c"wl_subsurface_interface");
        load_iface!(iface_callback, c"wl_callback_interface");
        load_iface!(iface_data_device_manager, c"wl_data_device_manager_interface");
        load_iface!(iface_data_source, c"wl_data_source_interface");
    }
}

#[inline]
pub(crate) unsafe fn mf0(
    proxy: *mut c_void,
    op: u32,
    iface: *const c_void,
    ver: u32,
    flags: u32,
) -> *mut c_void {
    if BES_REAL_MARSHAL_FLAGS.is_null() {
        return std::ptr::null_mut();
    }
    type F = unsafe extern "C" fn(*mut c_void, u32, *const c_void, u32, u32) -> *mut c_void;
    let f: F = *(&raw const BES_REAL_MARSHAL_FLAGS as *const F);
    f(proxy, op, iface, ver, flags)
}

#[inline]
pub(crate) unsafe fn mf1<A0>(
    proxy: *mut c_void,
    op: u32,
    iface: *const c_void,
    ver: u32,
    flags: u32,
    a0: A0,
) -> *mut c_void {
    if BES_REAL_MARSHAL_FLAGS.is_null() {
        return std::ptr::null_mut();
    }
    type F<A0> =
        unsafe extern "C" fn(*mut c_void, u32, *const c_void, u32, u32, A0) -> *mut c_void;
    let f: F<A0> = *(&raw const BES_REAL_MARSHAL_FLAGS as *const F<A0>);
    f(proxy, op, iface, ver, flags, a0)
}

#[inline]
pub(crate) unsafe fn mf2<A0, A1>(
    proxy: *mut c_void,
    op: u32,
    iface: *const c_void,
    ver: u32,
    flags: u32,
    a0: A0,
    a1: A1,
) -> *mut c_void {
    if BES_REAL_MARSHAL_FLAGS.is_null() {
        return std::ptr::null_mut();
    }
    type F<A0, A1> =
        unsafe extern "C" fn(*mut c_void, u32, *const c_void, u32, u32, A0, A1) -> *mut c_void;
    let f: F<A0, A1> = *(&raw const BES_REAL_MARSHAL_FLAGS as *const F<A0, A1>);
    f(proxy, op, iface, ver, flags, a0, a1)
}

#[inline]
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn mf3<A0, A1, A2>(
    proxy: *mut c_void,
    op: u32,
    iface: *const c_void,
    ver: u32,
    flags: u32,
    a0: A0,
    a1: A1,
    a2: A2,
) -> *mut c_void {
    if BES_REAL_MARSHAL_FLAGS.is_null() {
        return std::ptr::null_mut();
    }
    type F<A0, A1, A2> =
        unsafe extern "C" fn(*mut c_void, u32, *const c_void, u32, u32, A0, A1, A2) -> *mut c_void;
    let f: F<A0, A1, A2> = *(&raw const BES_REAL_MARSHAL_FLAGS as *const F<A0, A1, A2>);
    f(proxy, op, iface, ver, flags, a0, a1, a2)
}

#[inline]
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn mf4<A0, A1, A2, A3>(
    proxy: *mut c_void,
    op: u32,
    iface: *const c_void,
    ver: u32,
    flags: u32,
    a0: A0,
    a1: A1,
    a2: A2,
    a3: A3,
) -> *mut c_void {
    if BES_REAL_MARSHAL_FLAGS.is_null() {
        return std::ptr::null_mut();
    }
    type F<A0, A1, A2, A3> = unsafe extern "C" fn(
        *mut c_void,
        u32,
        *const c_void,
        u32,
        u32,
        A0,
        A1,
        A2,
        A3,
    ) -> *mut c_void;
    let f: F<A0, A1, A2, A3> = *(&raw const BES_REAL_MARSHAL_FLAGS as *const F<A0, A1, A2, A3>);
    f(proxy, op, iface, ver, flags, a0, a1, a2, a3)
}

#[inline]
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn mf6<A0, A1, A2, A3, A4, A5>(
    proxy: *mut c_void,
    op: u32,
    iface: *const c_void,
    ver: u32,
    flags: u32,
    a0: A0,
    a1: A1,
    a2: A2,
    a3: A3,
    a4: A4,
    a5: A5,
) -> *mut c_void {
    if BES_REAL_MARSHAL_FLAGS.is_null() {
        return std::ptr::null_mut();
    }
    type F<A0, A1, A2, A3, A4, A5> = unsafe extern "C" fn(
        *mut c_void,
        u32,
        *const c_void,
        u32,
        u32,
        A0,
        A1,
        A2,
        A3,
        A4,
        A5,
    ) -> *mut c_void;
    let f: F<A0, A1, A2, A3, A4, A5> =
        *(&raw const BES_REAL_MARSHAL_FLAGS as *const F<A0, A1, A2, A3, A4, A5>);
    f(proxy, op, iface, ver, flags, a0, a1, a2, a3, a4, a5)
}

#[inline]
pub(crate) unsafe fn proxy_ver(st: &ShellHookState, proxy: *mut c_void) -> u32 {
    if let Some(f) = st.wl.get_version {
        f(proxy)
    } else {
        1
    }
}

#[inline]
pub(crate) unsafe fn proxy_cls<'a>(st: &ShellHookState, proxy: *mut c_void) -> Option<&'a str> {
    let f = st.wl.get_class?;
    let p = f(proxy);
    if p.is_null() {
        None
    } else {
        CStr::from_ptr(p).to_str().ok()
    }
}

#[inline]
pub(crate) unsafe fn flush_wl_display(st: &ShellHookState) {
    if !st.g_display_proxy.is_null() {
        if let Some(flush) = st.wl.display_flush {
            flush(st.g_display_proxy);
        }
    }
}
