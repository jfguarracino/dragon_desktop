//! Native Rust GTK3 CSD Frontend for `bes-terminal` (multi-tab, zoom, live themes,
//! high-contrast rollout right-click context menu, and Debian VTE 2.91 backend).

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use dragon_ui::gtk_sys::*;
use dragon_ui::system_status::load_active_theme_with_fallback;
use dragon_ui::theme_model::BesTheme;

use crate::config::{build_terminal_css, load_config, TerminalConfig};
use crate::vte::{
    apply_theme_colors, copy_clipboard, create_vte_terminal, feed_command, has_selection,
    paste_clipboard, reset_clear, select_all, spawn_shell, window_title, zoom_delta, zoom_reset,
};

const GDK_KEY_PLUS: u32 = 0x002b;
const GDK_KEY_EQUAL: u32 = 0x003d;
const GDK_KEY_MINUS: u32 = 0x002d;
const GDK_KEY_KP_ADD: u32 = 0xffab;
const GDK_KEY_KP_SUBTRACT: u32 = 0xffad;
const GDK_KEY_0: u32 = 0x0030;
const GDK_KEY_KP_0: u32 = 0xffb0;
const GDK_KEY_PAGE_UP: u32 = 0xff55;
const GDK_KEY_PAGE_DOWN: u32 = 0xff56;

struct TermTab {
    page_widget: *mut c_void,
    vte_widget: *mut c_void,
    tab_label: *mut c_void,
    title: String,
}

struct TerminalUiState {
    window: *mut c_void,
    header: *mut c_void,
    notebook: *mut c_void,
    config: TerminalConfig,
    theme: BesTheme,
    default_argv: Vec<String>,
    default_cwd: Option<PathBuf>,
    custom_title: Option<String>,
    tabs: Vec<TermTab>,
}

struct TabCloseCtx {
    state: *const RefCell<TerminalUiState>,
    page_widget: *mut c_void,
}

unsafe fn current_vte(cell: &RefCell<TerminalUiState>) -> Option<*mut c_void> {
    let notebook = cell.try_borrow().ok()?.notebook;
    let idx = gtk_notebook_get_current_page(notebook);
    if idx < 0 {
        return None;
    }
    let page = gtk_notebook_get_nth_page(notebook, idx);
    let st = cell.try_borrow().ok()?;
    st.tabs.iter().find(|t| t.page_widget == page).map(|t| t.vte_widget)
}

/// Syncs tab-bar visibility and header/window title without holding any RefCell borrow across GTK calls.
unsafe fn sync_header_and_tabs(cell: &RefCell<TerminalUiState>) {
    let (notebook, header, window, show_tabs) = {
        let Ok(st) = cell.try_borrow() else { return };
        (st.notebook, st.header, st.window, st.tabs.len() > 1)
    };
    gtk_notebook_set_show_tabs(notebook, if show_tabs { 1 } else { 0 });

    let idx = gtk_notebook_get_current_page(notebook);
    let page = if idx >= 0 {
        gtk_notebook_get_nth_page(notebook, idx)
    } else {
        std::ptr::null_mut()
    };
    let title = {
        let Ok(st) = cell.try_borrow() else { return };
        let active = st.tabs.iter().find(|t| t.page_widget == page).map(|t| t.title.clone());
        st.custom_title
            .clone()
            .or(active)
            .unwrap_or_else(|| "BesOS Terminal".to_string())
    };
    let title_c = cstr(&title);
    gtk_header_bar_set_title(header, title_c.as_ptr());
    gtk_window_set_title(window, title_c.as_ptr());
}

unsafe fn close_tab_by_page(cell: &RefCell<TerminalUiState>, page_widget: *mut c_void) {
    let (notebook, window, is_empty) = {
        let Ok(mut st) = cell.try_borrow_mut() else { return };
        let Some(pos) = st.tabs.iter().position(|t| t.page_widget == page_widget) else {
            return;
        };
        st.tabs.remove(pos);
        (st.notebook, st.window, st.tabs.is_empty())
    };

    // Perform GTK notebook mutation strictly outside RefCell borrow because removing a page
    // synchronously emits GtkNotebook::switch-page into `on_notebook_switch_page`.
    let total = gtk_notebook_get_n_pages(notebook);
    for i in 0..total {
        if gtk_notebook_get_nth_page(notebook, i) == page_widget {
            gtk_notebook_remove_page(notebook, i);
            break;
        }
    }

    if is_empty {
        gtk_widget_destroy(window);
        return;
    }
    sync_header_and_tabs(cell);
    if let Some(vte) = current_vte(cell) {
        gtk_widget_grab_focus(vte);
    }
}

unsafe fn add_terminal_tab(
    cell: &RefCell<TerminalUiState>,
    argv: &[String],
    cwd: Option<&Path>,
) -> bool {
    let (theme, cfg, notebook) = {
        let Ok(st) = cell.try_borrow() else { return false };
        (st.theme.clone(), st.config.clone(), st.notebook)
    };

    let Some(vte_widget) = create_vte_terminal(&theme, &cfg) else {
        return false;
    };

    let scrolled = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
    gtk_scrolled_window_set_policy(scrolled, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    gtk_container_add(scrolled, vte_widget);

    let body_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    set_css_class(body_box, "bes-term-body", true);
    gtk_box_pack_start(body_box, scrolled, 1, 1, 0);

    let tab_hdr = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    let initial_title = "BesOS Terminal".to_string();
    let tab_lbl = gtk_label_new(cstr(&initial_title).as_ptr());
    let btn_close = gtk_button_new_with_label(cstr("×").as_ptr());
    set_css_class(btn_close, "bes-term-tab-close", true);
    gtk_box_pack_start(tab_hdr, tab_lbl, 1, 1, 0);
    gtk_box_pack_end(tab_hdr, btn_close, 0, 0, 0);
    gtk_widget_show_all(tab_hdr);

    let data_ptr = cell as *const RefCell<TerminalUiState> as *mut c_void;
    let close_ctx = Box::into_raw(Box::new(TabCloseCtx {
        state: cell as *const RefCell<TerminalUiState>,
        page_widget: body_box,
    })) as *mut c_void;

    g_signal_connect_data(btn_close, cstr("clicked").as_ptr(), Some(to_g_callback(on_tab_close_clicked)), close_ctx, None, 0);
    g_signal_connect_data(vte_widget, cstr("child-exited").as_ptr(), Some(to_g_callback_3(on_vte_child_exited)), close_ctx, None, 0);
    g_signal_connect_data(vte_widget, cstr("window-title-changed").as_ptr(), Some(to_g_callback(on_vte_title_changed)), data_ptr, None, 0);
    g_signal_connect_data(vte_widget, cstr("button-press-event").as_ptr(), Some(to_g_callback_draw(on_vte_button_press)), data_ptr, None, 0);

    // Record tab metadata before appending/showing so synchronous GtkNotebook::switch-page finds it cleanly.
    if let Ok(mut st) = cell.try_borrow_mut() {
        st.tabs.push(TermTab {
            page_widget: body_box,
            vte_widget,
            tab_label: tab_lbl,
            title: initial_title,
        });
    }

    let page_idx = gtk_notebook_append_page(notebook, body_box, tab_hdr);
    gtk_notebook_set_tab_reorderable(notebook, body_box, 1);
    gtk_widget_show_all(body_box);
    gtk_notebook_set_current_page(notebook, page_idx);
    sync_header_and_tabs(cell);

    spawn_shell(vte_widget, argv, cwd);
    gtk_widget_grab_focus(vte_widget);
    true
}

unsafe fn open_new_window() {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("/usr/local/bin/bes-terminal"));
    let _ = Command::new(exe).spawn();
}

unsafe extern "C" fn on_tab_close_clicked(_btn: *mut c_void, data: *mut c_void) {
    let ctx = &*(data as *const TabCloseCtx);
    close_tab_by_page(&*ctx.state, ctx.page_widget);
}

unsafe extern "C" fn on_vte_child_exited(_vte: *mut c_void, _status: *mut c_void, data: *mut c_void) {
    let ctx = &*(data as *const TabCloseCtx);
    close_tab_by_page(&*ctx.state, ctx.page_widget);
}

unsafe extern "C" fn on_vte_title_changed(vte_widget: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<TerminalUiState>);
    let Some(new_title) = window_title(vte_widget) else { return };
    let tab_label = {
        let Ok(mut st) = cell.try_borrow_mut() else { return };
        st.tabs.iter_mut().find(|t| t.vte_widget == vte_widget).map(|t| {
            t.title = new_title.clone();
            t.tab_label
        })
    };
    if let Some(lbl) = tab_label {
        gtk_label_set_text(lbl, cstr(&new_title).as_ptr());
    }
    sync_header_and_tabs(cell);
}

unsafe extern "C" fn on_notebook_switch_page(
    _nb: *mut c_void,
    page: *mut c_void,
    _page_num: u32,
    data: *mut c_void,
) {
    let cell = &*(data as *const RefCell<TerminalUiState>);
    let info = {
        let Ok(st) = cell.try_borrow() else { return };
        st.tabs.iter().find(|t| t.page_widget == page).map(|t| {
            let title = st.custom_title.clone().unwrap_or_else(|| t.title.clone());
            (st.header, st.window, t.vte_widget, title)
        })
    };
    if let Some((header, window, vte_widget, title)) = info {
        let title_c = cstr(&title);
        gtk_header_bar_set_title(header, title_c.as_ptr());
        gtk_window_set_title(window, title_c.as_ptr());
        gtk_widget_grab_focus(vte_widget);
    }
}

unsafe extern "C" fn on_new_tab_clicked(_btn: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<TerminalUiState>);
    let (argv, cwd) = {
        let Ok(st) = cell.try_borrow() else { return };
        (st.default_argv.clone(), st.default_cwd.clone())
    };
    add_terminal_tab(cell, &argv, cwd.as_deref());
}

unsafe extern "C" fn on_new_window_clicked(_btn: *mut c_void, _data: *mut c_void) {
    open_new_window();
}

macro_rules! vte_cb {
    ($name:ident, |$vte:ident| $body:expr) => {
        unsafe extern "C" fn $name(_item: *mut c_void, data: *mut c_void) {
            if let Some($vte) = current_vte(&*(data as *const RefCell<TerminalUiState>)) {
                $body;
            }
        }
    };
}

vte_cb!(on_copy_clicked, |vte| copy_clipboard(vte));
vte_cb!(on_paste_clicked, |vte| paste_clipboard(vte));
vte_cb!(on_select_all_clicked, |vte| select_all(vte));
vte_cb!(on_clear_clicked, |vte| reset_clear(vte));
vte_cb!(on_zoom_in_clicked, |vte| zoom_delta(vte, 0.12));
vte_cb!(on_zoom_out_clicked, |vte| zoom_delta(vte, -0.12));
vte_cb!(on_zoom_reset_clicked, |vte| zoom_reset(vte));
vte_cb!(on_fastfetch_clicked, |vte| feed_command(vte, "fastfetch\n"));

unsafe fn append_menu_item(
    menu: *mut c_void,
    label: &str,
    sensitive: bool,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
    data: *mut c_void,
) {
    let item = gtk_menu_item_new_with_label(cstr(label).as_ptr());
    gtk_widget_set_sensitive(item, if sensitive { 1 } else { 0 });
    g_signal_connect_data(item, cstr("activate").as_ptr(), Some(to_g_callback(cb)), data, None, 0);
    gtk_menu_shell_append(menu, item);
}

unsafe extern "C" fn on_vte_button_press(
    vte_widget: *mut c_void,
    event_ptr: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    if event_ptr.is_null() {
        return 0;
    }
    let ev = &*(event_ptr as *const GdkEventButton);
    if ev.button != 3 {
        return 0;
    }

    let menu = gtk_menu_new();
    append_menu_item(menu, "Copy", has_selection(vte_widget), on_copy_clicked, data);
    append_menu_item(menu, "Paste", true, on_paste_clicked, data);
    append_menu_item(menu, "Select All", true, on_select_all_clicked, data);
    gtk_menu_shell_append(menu, gtk_separator_menu_item_new());
    append_menu_item(menu, "New Tab", true, on_new_tab_clicked, data);
    append_menu_item(menu, "New Terminal Window", true, on_new_window_clicked, data);
    gtk_menu_shell_append(menu, gtk_separator_menu_item_new());
    append_menu_item(menu, "Zoom In", true, on_zoom_in_clicked, data);
    append_menu_item(menu, "Zoom Out", true, on_zoom_out_clicked, data);
    append_menu_item(menu, "Reset Zoom", true, on_zoom_reset_clicked, data);
    append_menu_item(menu, "Clear Terminal", true, on_clear_clicked, data);
    gtk_menu_shell_append(menu, gtk_separator_menu_item_new());
    append_menu_item(menu, "System Info (fastfetch)", true, on_fastfetch_clicked, data);

    gtk_widget_show_all(menu);
    gtk_menu_popup_at_pointer(menu, event_ptr);
    1
}

unsafe extern "C" fn on_window_key_press(
    _win: *mut c_void,
    event_ptr: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    if event_ptr.is_null() {
        return 0;
    }
    let ev = &*(event_ptr as *const GdkEventKey);
    let ctrl = (ev.state & GDK_CONTROL_MASK) != 0;
    let shift = (ev.state & GDK_SHIFT_MASK) != 0;
    if !ctrl {
        return 0;
    }

    let cell = &*(data as *const RefCell<TerminalUiState>);
    match ev.keyval {
        0x43 | 0x63 if shift => { on_copy_clicked(std::ptr::null_mut(), data); 1 }
        0x56 | 0x76 if shift => { on_paste_clicked(std::ptr::null_mut(), data); 1 }
        0x54 | 0x74 if shift => { on_new_tab_clicked(std::ptr::null_mut(), data); 1 }
        0x4e | 0x6e if shift => { open_new_window(); 1 }
        0x57 | 0x77 if shift => {
            let notebook = cell.try_borrow().ok().map(|st| st.notebook);
            if let Some(nb) = notebook {
                let idx = gtk_notebook_get_current_page(nb);
                if idx >= 0 {
                    let page = gtk_notebook_get_nth_page(nb, idx);
                    if !page.is_null() {
                        close_tab_by_page(cell, page);
                    }
                }
            }
            1
        }
        GDK_KEY_PLUS | GDK_KEY_EQUAL | GDK_KEY_KP_ADD => { on_zoom_in_clicked(std::ptr::null_mut(), data); 1 }
        GDK_KEY_MINUS | GDK_KEY_KP_SUBTRACT => { on_zoom_out_clicked(std::ptr::null_mut(), data); 1 }
        GDK_KEY_0 | GDK_KEY_KP_0 => { on_zoom_reset_clicked(std::ptr::null_mut(), data); 1 }
        GDK_KEY_PAGE_UP | GDK_KEY_PAGE_DOWN => {
            let notebook = cell.try_borrow().ok().map(|st| st.notebook);
            if let Some(nb) = notebook {
                let n = gtk_notebook_get_n_pages(nb);
                if n > 1 {
                    let cur = gtk_notebook_get_current_page(nb);
                    let next = if ev.keyval == GDK_KEY_PAGE_UP { (cur - 1 + n) % n } else { (cur + 1) % n };
                    gtk_notebook_set_current_page(nb, next);
                }
            }
            1
        }
        _ => 0,
    }
}

unsafe fn on_live_theme_changed(new_theme: &BesTheme, data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let cell = &*(data as *const RefCell<TerminalUiState>);
    let (theme, cfg, vtes) = {
        let Ok(mut st) = cell.try_borrow_mut() else { return };
        st.theme = new_theme.clone();
        let vtes: Vec<*mut c_void> = st.tabs.iter().map(|t| t.vte_widget).collect();
        (st.theme.clone(), st.config.clone(), vtes)
    };
    apply_css_for_screen(&build_terminal_css(&theme, &cfg));
    for vte in vtes {
        apply_theme_colors(vte, &theme, &cfg);
    }
}

/// Launches the BesOS Rust/GTK3 Terminal window backed by Debian `libvte-2.91-0` and GNU Bash.
pub fn launch_terminal_gui(
    launch_argv: &[String],
    working_dir: Option<&Path>,
    custom_title: Option<&str>,
) {
    unsafe {
        g_set_prgname(cstr("bes-terminal").as_ptr());
        gtk_init_check(std::ptr::null_mut(), std::ptr::null_mut());
        apply_besos_theme();

        let theme = load_active_theme_with_fallback(false);
        let config = load_config();
        apply_css_for_screen(&build_terminal_css(&theme, &config));

        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(window);
        set_css_class(window, "bes-term-window", true);
        let init_title = custom_title.unwrap_or("BesOS Terminal");
        gtk_window_set_title(window, cstr(init_title).as_ptr());
        gtk_window_set_default_size(window, 960, 540);
        gtk_window_set_position(window, GTK_WIN_POS_CENTER);
        let icon_path = dragon_common::paths::resolve_icon_svg("icon-terminal");
        if std::path::Path::new(&icon_path).exists() {
            gtk_window_set_icon_from_file(window, cstr(&icon_path).as_ptr(), std::ptr::null_mut());
        }

        let header = gtk_header_bar_new();
        gtk_header_bar_set_title(header, cstr(init_title).as_ptr());
        gtk_header_bar_set_show_close_button(header, 1);
        if let Some(hdr_icon) = load_scaled_icon_widget(&["icon-terminal.svg"], 20) {
            gtk_header_bar_pack_start(header, hdr_icon);
        }

        let btn_new_tab = gtk_button_new_with_label(cstr("+").as_ptr());
        set_css_class(btn_new_tab, "bes-term-hdr-btn", true);
        gtk_widget_set_tooltip_text(btn_new_tab, cstr("New Tab (Ctrl+Shift+T)").as_ptr());
        gtk_header_bar_pack_start(header, btn_new_tab);
        gtk_window_set_titlebar(window, header);

        let notebook = gtk_notebook_new();
        set_css_class(notebook, "bes-term-notebook", true);
        gtk_notebook_set_show_border(notebook, 0);
        gtk_notebook_set_show_tabs(notebook, 0);
        gtk_notebook_set_scrollable(notebook, 1);
        gtk_container_add(window, notebook);

        let ui_state = Rc::new(RefCell::new(TerminalUiState {
            window,
            header,
            notebook,
            config: config.clone(),
            theme: theme.clone(),
            default_argv: launch_argv.to_vec(),
            default_cwd: working_dir.map(|p| p.to_path_buf()),
            custom_title: custom_title.map(|s| s.to_string()),
            tabs: Vec::new(),
        }));
        let state_ptr = Rc::as_ptr(&ui_state) as *mut c_void;

        g_signal_connect_data(btn_new_tab, cstr("clicked").as_ptr(), Some(to_g_callback(on_new_tab_clicked)), state_ptr, None, 0);
        let switch_cb: unsafe extern "C" fn() = std::mem::transmute(
            on_notebook_switch_page as unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void),
        );
        g_signal_connect_data(notebook, cstr("switch-page").as_ptr(), Some(switch_cb), state_ptr, None, 0);
        g_signal_connect_data(window, cstr("key-press-event").as_ptr(), Some(to_g_callback_draw(on_window_key_press)), state_ptr, None, 0);
        g_signal_connect_data(window, cstr("destroy").as_ptr(), Some(to_g_callback(on_window_destroy)), std::ptr::null_mut(), None, 0);

        register_live_theme_hook(on_live_theme_changed, state_ptr);

        if !add_terminal_tab(&ui_state, launch_argv, working_dir) {
            eprintln!("[-] Failed to initialize Debian VTE 2.91 terminal backend (libvte-2.91.so.0).");
            return;
        }

        gtk_widget_show_all(window);
        gtk_main();
    }
}
