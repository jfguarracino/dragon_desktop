//! Minimal C-ABI POSIX & dynamic linker bindings (zero external crate deps).
#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_int, c_uint, c_void};

pub const RTLD_LAZY: c_int = 1;
pub const RTLD_NOLOAD: c_int = 4;
pub const RTLD_NEXT: *mut c_void = -1isize as *mut c_void;
pub const RTLD_DEFAULT: *mut c_void = std::ptr::null_mut();

pub const PROT_READ: c_int = 1;
pub const PROT_WRITE: c_int = 2;
pub const MAP_SHARED: c_int = 1;
pub const MAP_FAILED: *mut c_void = !0usize as *mut c_void;

pub const SIGUSR1: c_int = 10;
pub const SIGUSR2: c_int = 12;
pub const SIG_SETMASK: c_int = 2;
pub const SA_RESTART: c_int = 0x1000_0000;
pub const EINTR: c_int = 4;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Tm {
    pub tm_sec: c_int,
    pub tm_min: c_int,
    pub tm_hour: c_int,
    pub tm_mday: c_int,
    pub tm_mon: c_int,
    pub tm_year: c_int,
    pub tm_wday: c_int,
    pub tm_yday: c_int,
    pub tm_isdst: c_int,
    pub tm_gmtoff: isize,
    pub tm_zone: *const c_char,
}

#[repr(C)]
pub struct SigAction {
    pub sa_handler: usize,
    pub sa_mask: [usize; 16],
    pub sa_flags: c_int,
    pub sa_restorer: usize,
}

extern "C" {
    pub fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    pub fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    pub fn setenv(name: *const c_char, value: *const c_char, overwrite: c_int) -> c_int;
    pub fn unsetenv(name: *const c_char) -> c_int;
    pub fn getuid() -> c_uint;
    pub fn geteuid() -> c_uint;

    pub fn mkstemp(template: *mut c_char) -> c_int;
    pub fn ftruncate(fd: c_int, length: i64) -> c_int;
    pub fn close(fd: c_int) -> c_int;
    pub fn unlink(pathname: *const c_char) -> c_int;
    pub fn mmap(
        addr: *mut c_void,
        length: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    pub fn munmap(addr: *mut c_void, length: usize) -> c_int;

    pub fn pipe(pipefd: *mut c_int) -> c_int;
    pub fn dup2(oldfd: c_int, newfd: c_int) -> c_int;
    pub fn fork() -> c_int;
    pub fn setsid() -> c_int;
    pub fn execv(path: *const c_char, argv: *const *const c_char) -> c_int;
    pub fn execvp(file: *const c_char, argv: *const *const c_char) -> c_int;
    pub fn chdir(path: *const c_char) -> c_int;
    pub fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    pub fn _exit(status: c_int) -> !;

    pub fn sigemptyset(set: *mut usize) -> c_int;
    pub fn sigprocmask(how: c_int, set: *const usize, oldset: *mut usize) -> c_int;
    pub fn sigaction(signum: c_int, act: *const SigAction, oldact: *mut SigAction) -> c_int;
    pub fn kill(pid: c_int, sig: c_int) -> c_int;
    pub fn getpid() -> c_int;
    pub fn __errno_location() -> *mut c_int;

    pub fn time(tloc: *mut i64) -> i64;
    pub fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
    pub fn strftime(s: *mut c_char, max: usize, format: *const c_char, tm: *const Tm) -> usize;
}

/// Resolves a dynamic symbol from downstream libraries (`RTLD_NEXT`, fallback `RTLD_DEFAULT`).
///
/// # Safety
/// `name` must be a valid NUL-terminated ASCII symbol name slice.
pub unsafe fn resolve_sym(name: &[u8]) -> *mut c_void {
    debug_assert!(name.last() == Some(&0));
    let ptr = dlsym(RTLD_NEXT, name.as_ptr() as *const c_char);
    if !ptr.is_null() {
        ptr
    } else {
        dlsym(RTLD_DEFAULT, name.as_ptr() as *const c_char)
    }
}

/// Resolves a dynamic symbol strictly via `RTLD_NEXT` (used for functions this DSO intercepts).
///
/// # Safety
/// `name` must be a valid NUL-terminated ASCII symbol name slice.
pub unsafe fn resolve_next(name: &[u8]) -> *mut c_void {
    debug_assert!(name.last() == Some(&0));
    dlsym(RTLD_NEXT, name.as_ptr() as *const c_char)
}

/// Resolves a dynamic symbol via `RTLD_NEXT`, falling back to an already-loaded
/// shared object opened via `dlopen(..., RTLD_LAZY | RTLD_NOLOAD)`.
///
/// Necessary when intercepting functions imported by `dlopen(..., RTLD_LOCAL)` plugins
/// (such as Weston's `drm-backend.so` / `gl-renderer.so` pulling in `libEGL.so.1` or
/// `libGLESv2.so.2`), where `RTLD_NEXT` cannot see locally loaded DSOs.
///
/// # Safety
/// Both `lib_name` and `sym_name` must be valid NUL-terminated ASCII slices.
pub unsafe fn resolve_next_or_lib(lib_name: &[u8], sym_name: &[u8]) -> *mut c_void {
    debug_assert!(lib_name.last() == Some(&0));
    debug_assert!(sym_name.last() == Some(&0));
    let ptr = dlsym(RTLD_NEXT, sym_name.as_ptr() as *const c_char);
    if !ptr.is_null() {
        return ptr;
    }
    let handle = dlopen(lib_name.as_ptr() as *const c_char, RTLD_LAZY | RTLD_NOLOAD);
    if !handle.is_null() {
        let p = dlsym(handle, sym_name.as_ptr() as *const c_char);
        if !p.is_null() {
            return p;
        }
    }
    std::ptr::null_mut()
}

pub type CSize = usize;
pub type CUInt = c_uint;

/// Returns the real user ID (`getuid`) of the calling process.
pub fn current_uid() -> u32 {
    unsafe { getuid() }
}

/// Returns the effective user ID (`geteuid`) of the calling process.
pub fn current_euid() -> u32 {
    unsafe { geteuid() }
}

/// Sends POSIX signal `sig` to `pid`, returning `true` when `kill(pid, sig) == 0`.
pub fn send_signal(pid: i32, sig: i32) -> bool {
    unsafe { kill(pid, sig) == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_posix_uid_and_signal_helpers() {
        let uid = current_uid();
        let euid = current_euid();
        assert_eq!(uid, unsafe { getuid() });
        assert_eq!(euid, unsafe { geteuid() });
        assert!(send_signal(unsafe { getpid() }, 0));
    }
}
