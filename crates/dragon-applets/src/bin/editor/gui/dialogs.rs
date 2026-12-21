//! File chooser and unsaved-changes confirmation dialogs for `bes-editor`.

use std::cell::RefCell;
use std::ffi::{c_char, c_void, CStr};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use dragon_ui::gtk_sys::*;

use super::state::{connect_cb, make_button, EditorUiState};
use super::tabs::open_path_in_editor;

unsafe fn run_file_chooser(dlg: *mut c_void) -> Option<PathBuf> {
    let resp = gtk_dialog_run(dlg);
    let chosen = if resp == GTK_RESPONSE_ACCEPT {
        let ptr = gtk_file_chooser_get_filename(dlg);
        if ptr.is_null() {
            None
        } else {
            let p = PathBuf::from(CStr::from_ptr(ptr).to_string_lossy().into_owned());
            g_free(ptr as *mut c_void);
            Some(p)
        }
    } else {
        None
    };
    gtk_widget_destroy(dlg);
    chosen
}

pub(super) unsafe fn prompt_open_file(cell: &RefCell<EditorUiState>) {
    let (parent, start_dir) = {
        let st = cell.borrow();
        let dir = st
            .active_tab_index()
            .and_then(|i| st.tabs[i].path.as_deref())
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
        (st.window, dir)
    };

    let c_title = cstr("Open Plain Text File");
    let c_cancel = cstr("Cancel");
    let c_open = cstr("Open");
    let dlg = gtk_file_chooser_dialog_new(
        c_title.as_ptr(),
        parent,
        GTK_FILE_CHOOSER_ACTION_OPEN,
        c_cancel.as_ptr(),
        GTK_RESPONSE_CANCEL,
        c_open.as_ptr(),
        GTK_RESPONSE_ACCEPT,
        std::ptr::null::<c_char>(),
    );

    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        gtk_file_chooser_set_current_folder(dlg, cstr(&dir.to_string_lossy()).as_ptr());
    }

    let filter_txt = gtk_file_filter_new();
    gtk_file_filter_set_name(filter_txt, cstr("Plain Text & Code Files").as_ptr());
    gtk_file_filter_add_mime_type(filter_txt, cstr("text/plain").as_ptr());
    for pat in [
        "*.txt", "*.md", "*.log", "*.conf", "*.cfg", "*.ini", "*.toml", "*.json", "*.yaml",
        "*.yml", "*.xml", "*.csv", "*.sh", "*.rs", "*.py", "*.c", "*.h", "*.html", "*.css",
    ] {
        gtk_file_filter_add_pattern(filter_txt, cstr(pat).as_ptr());
    }
    gtk_file_chooser_add_filter(dlg, filter_txt);

    let filter_all = gtk_file_filter_new();
    gtk_file_filter_set_name(filter_all, cstr("All Files").as_ptr());
    gtk_file_filter_add_pattern(filter_all, cstr("*").as_ptr());
    gtk_file_chooser_add_filter(dlg, filter_all);

    if let Some(path) = run_file_chooser(dlg) {
        open_path_in_editor(cell, &path);
    }
}

pub(super) unsafe fn prompt_save_path(
    parent: *mut c_void,
    current_path: Option<&Path>,
    suggested_name: &str,
) -> Option<PathBuf> {
    let c_title = cstr("Save File As");
    let c_cancel = cstr("Cancel");
    let c_save = cstr("Save");
    let dlg = gtk_file_chooser_dialog_new(
        c_title.as_ptr(),
        parent,
        GTK_FILE_CHOOSER_ACTION_SAVE,
        c_cancel.as_ptr(),
        GTK_RESPONSE_CANCEL,
        c_save.as_ptr(),
        GTK_RESPONSE_ACCEPT,
        std::ptr::null::<c_char>(),
    );
    gtk_file_chooser_set_do_overwrite_confirmation(dlg, 1);

    let folder = current_path
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
    if let Some(dir) = folder.filter(|d| d.is_dir()) {
        gtk_file_chooser_set_current_folder(dlg, cstr(&dir.to_string_lossy()).as_ptr());
    }
    gtk_file_chooser_set_current_name(dlg, cstr(suggested_name).as_ptr());

    run_file_chooser(dlg)
}

/// Modal confirmation dialog when closing a tab or window with unsaved edits.
/// Returns: `1` = Save, `2` = Discard, `0` = Cancel.
pub(super) unsafe fn prompt_unsaved_choice(parent: *mut c_void, doc_name: &str) -> i32 {
    let choice = Rc::new(RefCell::new(0i32));

    let dlg = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    set_window_rgba_visual(dlg);
    gtk_window_set_title(dlg, cstr("Unsaved Changes").as_ptr());
    gtk_window_set_default_size(dlg, 430, 175);
    gtk_window_set_transient_for(dlg, parent);
    gtk_window_set_modal(dlg, 1);
    gtk_window_set_position(dlg, GTK_WIN_POS_CENTER_ON_PARENT);

    let hdr = gtk_header_bar_new();
    gtk_header_bar_set_title(hdr, cstr("Unsaved Changes").as_ptr());
    gtk_header_bar_set_show_close_button(hdr, 1);
    gtk_window_set_titlebar(dlg, hdr);

    let root = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
    gtk_container_set_border_width(root, 18);

    let lbl_head = gtk_label_new(cstr(&format!("Save changes to \"{doc_name}\"?")).as_ptr());
    gtk_label_set_xalign(lbl_head, 0.0);
    gtk_label_set_line_wrap(lbl_head, 1);
    set_css_class(lbl_head, "modal-heading", true);
    gtk_box_pack_start(root, lbl_head, 0, 0, 0);

    let lbl_sub = gtk_label_new(
        cstr("If you close without saving, your recent edits will be permanently lost.").as_ptr(),
    );
    gtk_label_set_xalign(lbl_sub, 0.0);
    gtk_label_set_line_wrap(lbl_sub, 1);
    set_css_class(lbl_sub, "modal-caption", true);
    gtk_box_pack_start(root, lbl_sub, 1, 1, 0);

    let btn_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    let btn_discard = make_button("Discard", "editor-btn-danger", None);
    let btn_cancel = make_button("Cancel", "editor-btn", None);
    let btn_save = make_button("Save", "editor-btn-primary", None);

    gtk_box_pack_start(btn_row, btn_discard, 0, 0, 0);
    gtk_box_pack_end(btn_row, btn_save, 0, 0, 0);
    gtk_box_pack_end(btn_row, btn_cancel, 0, 0, 0);
    gtk_box_pack_start(root, btn_row, 0, 0, 0);

    gtk_container_add(dlg, root);
    gtk_widget_show_all(dlg);

    struct ModalCtx {
        choice: Rc<RefCell<i32>>,
        value: i32,
        dlg: *mut c_void,
    }
    unsafe extern "C" fn on_modal_pick(_w: *mut c_void, data: *mut c_void) {
        let ctx = &*(data as *const ModalCtx);
        *ctx.choice.borrow_mut() = ctx.value;
        gtk_widget_destroy(ctx.dlg);
    }

    let mut ctx_ptrs = Vec::with_capacity(3);
    for (btn, val) in [(btn_save, 1), (btn_discard, 2), (btn_cancel, 0)] {
        let ptr = Box::into_raw(Box::new(ModalCtx {
            choice: Rc::clone(&choice),
            value: val,
            dlg,
        }));
        connect_cb(btn, "clicked", on_modal_pick, ptr as *mut c_void);
        ctx_ptrs.push(ptr);
    }
    connect_cb(dlg, "destroy", on_window_destroy, std::ptr::null_mut());

    gtk_main();
    for ptr in ctx_ptrs {
        drop(Box::from_raw(ptr));
    }
    let picked = *choice.borrow();
    picked
}
