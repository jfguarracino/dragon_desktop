//! Dynamic FFI bridge to Debian's `libvte-2.91.so.0` (`libvte-2.91-0`) and Pango fonts.
//!
//! Uses `dlopen`/`dlsym` at runtime so `bes-terminal` drives Debian's full VTE 2.91
//! virtual terminal engine (PTY lifecycle, xterm-256color/truecolor rendering, Unicode,
//! clipboard, scrollback, zoom, OSC 0/2 dynamic titles) without build-time `-lvte` dev headers.

use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

use dragon_ui::color::ColorRgb;
use dragon_ui::gtk_sys::gboolean;
use dragon_ui::theme_model::BesTheme;
use dragon_common::sys::{dlopen, dlsym, RTLD_LAZY};
use serde::Serialize;

use crate::config::{
    besos_ansi_palette, detect_preferred_shell, resolve_terminal_bg_hex, TerminalConfig,
    MAX_FONT_SCALE, MIN_FONT_SCALE,
};

const RTLD_GLOBAL: i32 = 0x0100;
const VTE_PTY_DEFAULT: i32 = 0;
const G_SPAWN_SEARCH_PATH: i32 = 1 << 2;
const VTE_FORMAT_TEXT: i32 = 1;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GdkRGBA {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

impl GdkRGBA {
    pub fn from_hex(hex: &str, alpha: f64) -> Self {
        let rgb = ColorRgb::from_hex(hex).unwrap_or(ColorRgb { r: 66, g: 73, b: 82 });
        Self {
            red: rgb.r as f64 / 255.0,
            green: rgb.g as f64 / 255.0,
            blue: rgb.b as f64 / 255.0,
            alpha,
        }
    }
}

extern "C" {
    fn dlerror() -> *const c_char;
}

type FnVteNew = unsafe extern "C" fn() -> *mut c_void;
type FnVteVer = unsafe extern "C" fn() -> u32;
type FnVteSpawnAsync = unsafe extern "C" fn(
    *mut c_void,
    i32,
    *const c_char,
    *const *const c_char,
    *const *const c_char,
    i32,
    *const c_void,
    *mut c_void,
    *const c_void,
    i32,
    *mut c_void,
    *const c_void,
    *mut c_void,
);
type FnVteSetColors =
    unsafe extern "C" fn(*mut c_void, *const GdkRGBA, *const GdkRGBA, *const GdkRGBA, usize);
type FnVteSetColor = unsafe extern "C" fn(*mut c_void, *const GdkRGBA);
type FnVteSetFont = unsafe extern "C" fn(*mut c_void, *const c_void);
type FnVteSetF64 = unsafe extern "C" fn(*mut c_void, f64);
type FnVteGetF64 = unsafe extern "C" fn(*mut c_void) -> f64;
type FnVteSetIsize = unsafe extern "C" fn(*mut c_void, isize);
type FnVteSetBool = unsafe extern "C" fn(*mut c_void, gboolean);
type FnVteGetBool = unsafe extern "C" fn(*mut c_void) -> gboolean;
type FnVteAction = unsafe extern "C" fn(*mut c_void);
type FnVteCopyFmt = unsafe extern "C" fn(*mut c_void, i32);
type FnVteReset = unsafe extern "C" fn(*mut c_void, gboolean, gboolean);
type FnVteFeedChild = unsafe extern "C" fn(*mut c_void, *const c_char, isize);
type FnVteGetStr = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type FnPangoFontFromStr = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type FnPangoFontFree = unsafe extern "C" fn(*mut c_void);

pub struct VteApi {
    terminal_new: FnVteNew,
    get_major: Option<FnVteVer>,
    get_minor: Option<FnVteVer>,
    get_micro: Option<FnVteVer>,
    spawn_async: FnVteSpawnAsync,
    set_colors: FnVteSetColors,
    set_color_cursor: Option<FnVteSetColor>,
    set_color_cursor_fg: Option<FnVteSetColor>,
    set_font: Option<FnVteSetFont>,
    set_font_scale: Option<FnVteSetF64>,
    get_font_scale: Option<FnVteGetF64>,
    set_scrollback_lines: Option<FnVteSetIsize>,
    set_scroll_on_output: Option<FnVteSetBool>,
    set_scroll_on_keystroke: Option<FnVteSetBool>,
    set_audible_bell: Option<FnVteSetBool>,
    set_bold_is_bright: Option<FnVteSetBool>,
    set_mouse_autohide: Option<FnVteSetBool>,
    set_allow_hyperlink: Option<FnVteSetBool>,
    copy_clipboard_format: Option<FnVteCopyFmt>,
    copy_clipboard: Option<FnVteAction>,
    paste_clipboard: Option<FnVteAction>,
    select_all: Option<FnVteAction>,
    reset: Option<FnVteReset>,
    feed_child: Option<FnVteFeedChild>,
    get_window_title: Option<FnVteGetStr>,
    get_has_selection: Option<FnVteGetBool>,
    pango_font_from_str: Option<FnPangoFontFromStr>,
    pango_font_free: Option<FnPangoFontFree>,
}

unsafe impl Send for VteApi {}
unsafe impl Sync for VteApi {}

unsafe fn load_sym<T>(handle: *mut c_void, name: &str) -> Option<T> {
    let c_name = CString::new(name).ok()?;
    let ptr = dlsym(handle, c_name.as_ptr());
    if ptr.is_null() {
        None
    } else {
        Some(std::mem::transmute_copy(&ptr))
    }
}

fn load_vte_api() -> Option<VteApi> {
    let vte_candidates = [
        "libvte-2.91.so.0",
        "/usr/lib/x86_64-linux-gnu/libvte-2.91.so.0",
        "/lib/x86_64-linux-gnu/libvte-2.91.so.0",
        "libvte-2.91.so",
    ];
    let mut handle = std::ptr::null_mut();
    for cand in vte_candidates {
        if let Ok(c_lib) = CString::new(cand) {
            let h = unsafe { dlopen(c_lib.as_ptr(), RTLD_LAZY | RTLD_GLOBAL) };
            if !h.is_null() {
                handle = h;
                break;
            }
        }
    }
    if handle.is_null() {
        let err_ptr = unsafe { dlerror() };
        if !err_ptr.is_null() {
            if let Ok(msg) = unsafe { CStr::from_ptr(err_ptr) }.to_str() {
                eprintln!("[-] dlopen(libvte-2.91.so.0) failed: {msg}");
            }
        }
        return None;
    }

    let pango_handle = [
        "libpango-1.0.so.0",
        "/usr/lib/x86_64-linux-gnu/libpango-1.0.so.0",
        "/lib/x86_64-linux-gnu/libpango-1.0.so.0",
    ]
    .iter()
    .find_map(|cand| {
        let c_lib = CString::new(*cand).ok()?;
        let h = unsafe { dlopen(c_lib.as_ptr(), RTLD_LAZY | RTLD_GLOBAL) };
        if h.is_null() { None } else { Some(h) }
    })
    .unwrap_or(handle);

    unsafe {
        Some(VteApi {
            terminal_new: load_sym(handle, "vte_terminal_new")?,
            get_major: load_sym(handle, "vte_get_major_version"),
            get_minor: load_sym(handle, "vte_get_minor_version"),
            get_micro: load_sym(handle, "vte_get_micro_version"),
            spawn_async: load_sym(handle, "vte_terminal_spawn_async")?,
            set_colors: load_sym(handle, "vte_terminal_set_colors")?,
            set_color_cursor: load_sym(handle, "vte_terminal_set_color_cursor"),
            set_color_cursor_fg: load_sym(handle, "vte_terminal_set_color_cursor_foreground"),
            set_font: load_sym(handle, "vte_terminal_set_font"),
            set_font_scale: load_sym(handle, "vte_terminal_set_font_scale"),
            get_font_scale: load_sym(handle, "vte_terminal_get_font_scale"),
            set_scrollback_lines: load_sym(handle, "vte_terminal_set_scrollback_lines"),
            set_scroll_on_output: load_sym(handle, "vte_terminal_set_scroll_on_output"),
            set_scroll_on_keystroke: load_sym(handle, "vte_terminal_set_scroll_on_keystroke"),
            set_audible_bell: load_sym(handle, "vte_terminal_set_audible_bell"),
            set_bold_is_bright: load_sym(handle, "vte_terminal_set_bold_is_bright"),
            set_mouse_autohide: load_sym(handle, "vte_terminal_set_mouse_autohide"),
            set_allow_hyperlink: load_sym(handle, "vte_terminal_set_allow_hyperlink"),
            copy_clipboard_format: load_sym(handle, "vte_terminal_copy_clipboard_format"),
            copy_clipboard: load_sym(handle, "vte_terminal_copy_clipboard"),
            paste_clipboard: load_sym(handle, "vte_terminal_paste_clipboard"),
            select_all: load_sym(handle, "vte_terminal_select_all"),
            reset: load_sym(handle, "vte_terminal_reset"),
            feed_child: load_sym(handle, "vte_terminal_feed_child"),
            get_window_title: load_sym(handle, "vte_terminal_get_window_title"),
            get_has_selection: load_sym(handle, "vte_terminal_get_has_selection"),
            pango_font_from_str: load_sym(pango_handle, "pango_font_description_from_string"),
            pango_font_free: load_sym(pango_handle, "pango_font_description_free"),
        })
    }
}

static VTE_API: OnceLock<Option<VteApi>> = OnceLock::new();

pub fn api() -> Option<&'static VteApi> {
    VTE_API.get_or_init(load_vte_api).as_ref()
}

/// Creates and configures a new Debian `VteTerminal` GTK3 widget.
pub unsafe fn create_vte_terminal(theme: &BesTheme, cfg: &TerminalConfig) -> Option<*mut c_void> {
    let vte = api()?;
    let term = (vte.terminal_new)();
    if term.is_null() {
        return None;
    }
    if let Some(f) = vte.set_scrollback_lines {
        f(term, cfg.scrollback_lines);
    }
    if let Some(f) = vte.set_scroll_on_output {
        f(term, 0);
    }
    if let Some(f) = vte.set_scroll_on_keystroke {
        f(term, 1);
    }
    if let Some(f) = vte.set_audible_bell {
        f(term, if cfg.audible_bell { 1 } else { 0 });
    }
    if let Some(f) = vte.set_bold_is_bright {
        f(term, 1);
    }
    if let Some(f) = vte.set_mouse_autohide {
        f(term, 1);
    }
    if let Some(f) = vte.set_allow_hyperlink {
        f(term, 1);
    }
    apply_font(term, &cfg.font_family, cfg.font_size_pt);
    apply_theme_colors(term, theme, cfg);
    Some(term)
}

pub unsafe fn apply_font(term: *mut c_void, family: &str, size_pt: u32) {
    let Some(vte) = api() else { return };
    if let (Some(set_font), Some(from_str), Some(free_fn)) =
        (vte.set_font, vte.pango_font_from_str, vte.pango_font_free)
    {
        if let Ok(desc_str) = CString::new(format!("{family} {size_pt}")) {
            let desc = from_str(desc_str.as_ptr());
            if !desc.is_null() {
                set_font(term, desc);
                free_fn(desc);
            }
        }
    }
}

pub unsafe fn apply_theme_colors(term: *mut c_void, theme: &BesTheme, cfg: &TerminalConfig) {
    let Some(vte) = api() else { return };
    let bg_hex = resolve_terminal_bg_hex(theme, cfg);
    let bg = GdkRGBA::from_hex(&bg_hex, 1.0); // 100% solid opaque invariant
    let fg = GdkRGBA::from_hex("#F1F5F9", 1.0);
    let cursor = GdkRGBA::from_hex(
        if theme.is_dark() { "#2DD4BF" } else { "#5EEAD4" },
        1.0,
    );
    let cursor_fg = GdkRGBA::from_hex("#0F172A", 1.0);
    let hexes = besos_ansi_palette(theme.is_dark());
    let mut palette = [GdkRGBA::from_hex("#000000", 1.0); 16];
    for (i, hex) in hexes.iter().enumerate() {
        palette[i] = GdkRGBA::from_hex(hex, 1.0);
    }
    (vte.set_colors)(term, &fg, &bg, palette.as_ptr(), palette.len());
    if let Some(f) = vte.set_color_cursor {
        f(term, &cursor);
    }
    if let Some(f) = vte.set_color_cursor_fg {
        f(term, &cursor_fg);
    }
}

/// Spawns the shell or custom command inside the VTE PTY with clean Debian/BesOS environment variables.
pub unsafe fn spawn_shell(term: *mut c_void, argv: &[String], cwd: Option<&Path>) {
    let Some(vte) = api() else { return };
    let c_args: Vec<CString> = argv
        .iter()
        .filter_map(|s| CString::new(s.as_str()).ok())
        .collect();
    if c_args.is_empty() {
        return;
    }
    let mut arg_ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
    arg_ptrs.push(std::ptr::null());

    // Build environment preserving inherited variables while ensuring truecolor + GNU Bash + BesOS metadata.
    let shell_bin = detect_preferred_shell();
    let mut env_pairs: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| {
            !matches!(
                k.as_str(),
                "TERM" | "COLORTERM" | "TERM_PROGRAM" | "TERM_PROGRAM_VERSION" | "SHELL"
            )
        })
        .collect();
    env_pairs.push(("TERM".into(), "xterm-256color".into()));
    env_pairs.push(("COLORTERM".into(), "truecolor".into()));
    env_pairs.push(("TERM_PROGRAM".into(), "bes-terminal".into()));
    env_pairs.push(("TERM_PROGRAM_VERSION".into(), "0.1.0".into()));
    env_pairs.push(("SHELL".into(), shell_bin));
    let c_env: Vec<CString> = env_pairs
        .into_iter()
        .filter_map(|(k, v)| CString::new(format!("{k}={v}")).ok())
        .collect();
    let mut env_ptrs: Vec<*const c_char> = c_env.iter().map(|s| s.as_ptr()).collect();
    env_ptrs.push(std::ptr::null());

    let c_cwd = cwd
        .and_then(|p| p.to_str())
        .and_then(|s| CString::new(s).ok());
    let cwd_ptr = c_cwd.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());

    (vte.spawn_async)(
        term,
        VTE_PTY_DEFAULT,
        cwd_ptr,
        arg_ptrs.as_ptr(),
        env_ptrs.as_ptr(),
        G_SPAWN_SEARCH_PATH,
        std::ptr::null(),
        std::ptr::null_mut(),
        std::ptr::null(),
        -1,
        std::ptr::null_mut(),
        std::ptr::null(),
        std::ptr::null_mut(),
    );
}

pub unsafe fn copy_clipboard(term: *mut c_void) {
    let Some(vte) = api() else { return };
    if let Some(f) = vte.copy_clipboard_format {
        f(term, VTE_FORMAT_TEXT);
    } else if let Some(f) = vte.copy_clipboard {
        f(term);
    }
}

pub unsafe fn paste_clipboard(term: *mut c_void) {
    if let Some(f) = api().and_then(|v| v.paste_clipboard) {
        f(term);
    }
}

pub unsafe fn select_all(term: *mut c_void) {
    if let Some(f) = api().and_then(|v| v.select_all) {
        f(term);
    }
}

pub unsafe fn reset_clear(term: *mut c_void) {
    if let Some(f) = api().and_then(|v| v.reset) {
        f(term, 1, 1);
    }
    feed_command(term, "\n");
}

pub unsafe fn feed_command(term: *mut c_void, cmd: &str) {
    if let Some(f) = api().and_then(|v| v.feed_child) {
        f(term, cmd.as_ptr() as *const c_char, cmd.len() as isize);
    }
}

pub unsafe fn has_selection(term: *mut c_void) -> bool {
    api()
        .and_then(|v| v.get_has_selection)
        .is_some_and(|f| f(term) != 0)
}

pub unsafe fn zoom_delta(term: *mut c_void, delta: f64) {
    let Some(vte) = api() else { return };
    if let (Some(get_s), Some(set_s)) = (vte.get_font_scale, vte.set_font_scale) {
        let next = (get_s(term) + delta).clamp(MIN_FONT_SCALE, MAX_FONT_SCALE);
        set_s(term, next);
    }
}

pub unsafe fn zoom_reset(term: *mut c_void) {
    if let Some(set_s) = api().and_then(|v| v.set_font_scale) {
        set_s(term, 1.0);
    }
}

pub unsafe fn window_title(term: *mut c_void) -> Option<String> {
    let ptr = api().and_then(|v| v.get_window_title)?(term);
    if ptr.is_null() {
        return None;
    }
    let s = CStr::from_ptr(ptr).to_string_lossy().trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

#[derive(Clone, Debug, Serialize)]
pub struct TerminalBackendReport {
    pub vte_available: bool,
    pub vte_library: String,
    pub shell_path: String,
    pub shell_version: Option<String>,
    pub apt_version: Option<String>,
    pub fastfetch_version: Option<String>,
}

fn first_stdout_line(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|l| l.trim().to_string()).filter(|l| !l.is_empty())
}

pub fn probe_debian_backend() -> TerminalBackendReport {
    let (vte_available, vte_library) = match api() {
        Some(vte) => {
            let ver = match (vte.get_major, vte.get_minor, vte.get_micro) {
                (Some(ma), Some(mi), Some(mc)) => unsafe {
                    format!("libvte-2.91.so.0 (VTE {}.{}.{})", ma(), mi(), mc())
                },
                _ => "libvte-2.91.so.0 (loaded)".to_string(),
            };
            (true, ver)
        }
        None => (false, "libvte-2.91.so.0 (not loaded)".to_string()),
    };

    let shell_path = detect_preferred_shell();
    let shell_version = first_stdout_line(&shell_path, &["--version"]);
    let apt_version = first_stdout_line("/usr/bin/apt", &["--version"])
        .or_else(|| first_stdout_line("apt", &["--version"]));
    let fastfetch_version = first_stdout_line("/usr/bin/fastfetch", &["--version"])
        .or_else(|| first_stdout_line("fastfetch", &["--version"]));

    TerminalBackendReport {
        vte_available,
        vte_library,
        shell_path,
        shell_version,
        apt_version,
        fastfetch_version,
    }
}
