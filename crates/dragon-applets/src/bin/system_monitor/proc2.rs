//! Dynamic C-ABI FFI bridge to Debian's `libproc2.so.0` (`libproc2-0` / `procps`)
//! and `libsensors.so.5` (`libsensors5` / `lm-sensors`).
//!
//! Uses `dlopen` / `dlsym` at runtime so `bes-system-monitor`:
//! 1. Queries Debian's native `libproc2.so.0` functions (`procps_cpu_count`,
//!    `procps_hertz_get`, `procps_loadavg`, `procps_uptime`) directly when present.
//! 2. Gracefully falls back to reading `/proc/loadavg`, `/proc/uptime`, and
//!    POSIX `sysconf` in minimal environments lacking `libproc2-0`.

use std::ffi::{c_char, c_int, c_long, c_ulong, c_void};
use std::sync::OnceLock;

use dragon_common::sys::{dlopen, dlsym, RTLD_LAZY};

extern "C" {
    fn sysconf(name: c_int) -> c_long;
}

const _SC_CLK_TCK: c_int = 2;
const _SC_NPROCESSORS_ONLN: c_int = 84;

type FnCpuCount = unsafe extern "C" fn() -> c_long;
type FnHertzGet = unsafe extern "C" fn() -> c_ulong;
type FnLoadavg = unsafe extern "C" fn(*mut f64, *mut f64, *mut f64) -> c_int;
type FnUptime = unsafe extern "C" fn(*mut f64, *mut f64) -> c_int;

pub struct LibProc2Api {
    pub library_name: &'static str,
    cpu_count: Option<FnCpuCount>,
    hertz_get: Option<FnHertzGet>,
    loadavg: Option<FnLoadavg>,
    uptime: Option<FnUptime>,
}

// Function pointers from dlopen remain valid for the entire process lifetime.
unsafe impl Send for LibProc2Api {}
unsafe impl Sync for LibProc2Api {}

static LIBPROC2: OnceLock<Option<LibProc2Api>> = OnceLock::new();
static LIBSENSORS_PRESENT: OnceLock<bool> = OnceLock::new();

unsafe fn resolve_fn<T: Copy>(handle: *mut c_void, name: &[u8]) -> Option<T> {
    let ptr = dlsym(handle, name.as_ptr() as *const c_char);
    if ptr.is_null() {
        None
    } else {
        Some(std::mem::transmute_copy(&ptr))
    }
}

/// Resolves and caches Debian's `libproc2.so.0` shared library handle & entry points.
pub fn libproc2_api() -> Option<&'static LibProc2Api> {
    LIBPROC2
        .get_or_init(|| unsafe {
            let candidates: &[(&[u8], &'static str)] = &[
                (b"libproc2.so.0\0", "libproc2.so.0"),
                (
                    b"/usr/lib/x86_64-linux-gnu/libproc2.so.0\0",
                    "/usr/lib/x86_64-linux-gnu/libproc2.so.0",
                ),
                (b"libproc2.so\0", "libproc2.so"),
            ];
            for &(cand, label) in candidates {
                let handle = dlopen(cand.as_ptr() as *const c_char, RTLD_LAZY);
                if !handle.is_null() {
                    let cpu_count: Option<FnCpuCount> = resolve_fn(handle, b"procps_cpu_count\0");
                    let hertz_get: Option<FnHertzGet> = resolve_fn(handle, b"procps_hertz_get\0");
                    let loadavg: Option<FnLoadavg> = resolve_fn(handle, b"procps_loadavg\0");
                    let uptime: Option<FnUptime> = resolve_fn(handle, b"procps_uptime\0");
                    if cpu_count.is_some() || hertz_get.is_some() || loadavg.is_some() {
                        return Some(LibProc2Api {
                            library_name: label,
                            cpu_count,
                            hertz_get,
                            loadavg,
                            uptime,
                        });
                    }
                }
            }
            None
        })
        .as_ref()
}

/// Checks whether Debian's `libsensors.so.5` (`libsensors5`) runtime is loadable.
pub fn is_libsensors_available() -> bool {
    *LIBSENSORS_PRESENT.get_or_init(|| unsafe {
        let candidates: &[&[u8]] = &[
            b"libsensors.so.5\0",
            b"/usr/lib/x86_64-linux-gnu/libsensors.so.5\0",
        ];
        for &cand in candidates {
            if !dlopen(cand.as_ptr() as *const c_char, RTLD_LAZY).is_null() {
                return true;
            }
        }
        false
    })
}

/// Returns the logical CPU count via Debian `libproc2` (`procps_cpu_count`), falling back to `sysconf`.
pub fn query_cpu_count() -> usize {
    if let Some(api) = libproc2_api() {
        if let Some(f) = api.cpu_count {
            let n = unsafe { f() };
            if n > 0 {
                return n as usize;
            }
        }
    }
    let n = unsafe { sysconf(_SC_NPROCESSORS_ONLN) };
    if n > 0 {
        n as usize
    } else {
        1
    }
}

/// Returns kernel clock ticks per second (USER_HZ) via Debian `libproc2` (`procps_hertz_get`).
pub fn query_clock_hertz() -> u64 {
    if let Some(api) = libproc2_api() {
        if let Some(f) = api.hertz_get {
            let hz = unsafe { f() };
            if hz > 0 {
                return hz;
            }
        }
    }
    let hz = unsafe { sysconf(_SC_CLK_TCK) };
    if hz > 0 {
        hz as u64
    } else {
        100
    }
}

/// Returns `(1m, 5m, 15m)` load averages via Debian `libproc2` (`procps_loadavg`), fallback `/proc/loadavg`.
pub fn query_loadavg() -> (f64, f64, f64) {
    if let Some(api) = libproc2_api() {
        if let Some(f) = api.loadavg {
            let (mut a1, mut a5, mut a15) = (0.0f64, 0.0f64, 0.0f64);
            let rc = unsafe { f(&mut a1, &mut a5, &mut a15) };
            if rc >= 0 {
                return (a1, a5, a15);
            }
        }
    }
    if let Ok(raw) = std::fs::read_to_string("/proc/loadavg") {
        let mut it = raw.split_whitespace();
        let a1 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let a5 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let a15 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
        return (a1, a5, a15);
    }
    (0.0, 0.0, 0.0)
}

/// Returns system uptime in seconds via Debian `libproc2` (`procps_uptime`), fallback `/proc/uptime`.
pub fn query_uptime_secs() -> f64 {
    if let Some(api) = libproc2_api() {
        if let Some(f) = api.uptime {
            let (mut up, mut idle) = (0.0f64, 0.0f64);
            let rc = unsafe { f(&mut up, &mut idle) };
            if rc >= 0 && up >= 0.0 {
                return up;
            }
        }
    }
    if let Ok(raw) = std::fs::read_to_string("/proc/uptime") {
        if let Some(tok) = raw.split_whitespace().next() {
            if let Ok(v) = tok.parse::<f64>() {
                return v.max(0.0);
            }
        }
    }
    0.0
}
