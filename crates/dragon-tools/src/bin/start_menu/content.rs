//! Dynamic application list and Launchpad grid construction for `bes-start-menu`.

use std::ffi::c_void;
use std::ptr;

use dragon_ui::gtk_sys::*;
use dragon_common::menu_catalog::{
    filter_menu_entries, MenuAppEntry, MenuCatalogContext, MenuCategory,
};

use crate::context_menu::on_entry_button_press;
use crate::navigation::{
    on_entry_clicked, on_open_bes_store_clicked, update_kbd_selection_styles,
};
use crate::state::{is_live_iso_session, load_entry_icon, LauncherState};

unsafe fn build_entry_row(entry: &MenuAppEntry, icon_sz: i32, text_spacing: i32) -> *mut c_void {
    let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    if let Some(ic) = load_entry_icon(entry, icon_sz) {
        gtk_box_pack_start(row, ic, 0, 0, 0);
    }
    let tvbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, text_spacing);
    let t_lbl = gtk_label_new(ptr::null());
    let title_mk = format!("<b>{}</b>", escape_markup(&entry.title));
    gtk_label_set_markup(t_lbl, cstr(&title_mk).as_ptr());
    gtk_label_set_xalign(t_lbl, 0.0);

    let s_lbl = gtk_label_new(cstr(&entry.subtitle).as_ptr());
    set_css_class(s_lbl, "dim-sub", true);
    gtk_label_set_xalign(s_lbl, 0.0);

    gtk_box_pack_start(tvbox, t_lbl, 0, 0, 0);
    gtk_box_pack_start(tvbox, s_lbl, 0, 0, 0);
    gtk_box_pack_start(row, tvbox, 1, 1, 0);
    row
}

unsafe fn connect_entry_signals(btn: *mut c_void, idx: usize) {
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(on_entry_clicked)),
        idx as *mut c_void,
        None,
        0,
    );
    gtk_widget_add_events(btn, GDK_BUTTON_PRESS_MASK);
    g_signal_connect_data(
        btn,
        c"button-press-event".as_ptr(),
        Some(to_g_callback_draw(on_entry_button_press)),
        idx as *mut c_void,
        None,
        0,
    );
}

pub unsafe fn rebuild_content_pane(state: &mut LauncherState) {
    if !state.active_content_widget.is_null() {
        gtk_widget_destroy(state.active_content_widget);
        state.active_content_widget = ptr::null_mut();
    }

    let entries = filter_menu_entries(
        &MenuCatalogContext::live_default(),
        is_live_iso_session(),
        state.selected_cat,
        &state.search_query,
    );

    if !state.lbl_section.is_null() {
        let heading = if state.search_query.is_empty() {
            format!(
                "<b>{}</b>  <span size='small'>({} items)</span>",
                escape_markup(state.selected_cat.label()),
                entries.len()
            )
        } else {
            format!(
                "<b>Search Results</b>  <span size='small'>({} matches for \"{}\")</span>",
                entries.len(),
                escape_markup(&state.search_query)
            )
        };
        gtk_label_set_markup(state.lbl_section, cstr(&heading).as_ptr());
    }

    state.current_entries = entries;
    state.entry_buttons.clear();
    state.store_button = ptr::null_mut();
    state.entry_cols = if state.is_dock {
        if state.selected_cat == MenuCategory::RecentFiles { 2 } else { 4 }
    } else {
        1
    };
    state.selected_entry_idx = if state.current_entries.is_empty() {
        0
    } else {
        state.selected_entry_idx.min(state.current_entries.len() - 1)
    };

    let container = if state.current_entries.is_empty() {
        let empty_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
        gtk_container_set_border_width(empty_box, 20);
        let msg = if !state.search_query.is_empty() {
            "No matching applications or recent files."
        } else if state.selected_cat == MenuCategory::RecentFiles {
            "No recently opened files found yet."
        } else {
            "No applications installed in this category yet."
        };
        let lbl = gtk_label_new(cstr(msg).as_ptr());
        set_css_class(lbl, "dim-sub", true);
        gtk_label_set_xalign(lbl, 0.0);
        gtk_box_pack_start(empty_box, lbl, 0, 0, 0);

        if state.search_query.is_empty() && state.selected_cat != MenuCategory::RecentFiles {
            let store_btn = gtk_button_new();
            set_css_class(store_btn, "menu-row-btn", true);
            let hbox = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
            if let Some(ic) = load_scaled_icon_widget(&["icon-bes-store.svg", "icon-bes-store.png"], 28) {
                gtk_box_pack_start(hbox, ic, 0, 0, 0);
            }
            let lbl_b = gtk_label_new(c"Browse Bes Store to install applications...".as_ptr());
            gtk_label_set_xalign(lbl_b, 0.0);
            gtk_box_pack_start(hbox, lbl_b, 1, 1, 0);
            gtk_container_add(store_btn, hbox);
            g_signal_connect_data(
                store_btn,
                c"clicked".as_ptr(),
                Some(to_g_callback(on_open_bes_store_clicked)),
                ptr::null_mut(),
                None,
                0,
            );
            gtk_box_pack_start(empty_box, store_btn, 0, 0, 0);
            state.store_button = store_btn;
        }
        empty_box
    } else if state.is_dock {
        let grid = gtk_grid_new();
        gtk_grid_set_column_spacing(grid, 10);
        gtk_grid_set_row_spacing(grid, 10);
        gtk_container_set_border_width(grid, 14);
        gtk_widget_set_halign(grid, GTK_ALIGN_START);
        let cols = state.entry_cols;
        for (idx, entry) in state.current_entries.iter().enumerate() {
            let btn = gtk_button_new();
            set_css_class(btn, "grid-tile-btn", true);
            if cols == 2 {
                gtk_widget_set_size_request(btn, 310, 68);
                gtk_container_add(btn, build_entry_row(entry, 32, 2));
            } else {
                gtk_widget_set_size_request(btn, 152, 98);
                let tile_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
                gtk_widget_set_halign(tile_box, GTK_ALIGN_CENTER);
                gtk_widget_set_valign(tile_box, GTK_ALIGN_CENTER);
                if let Some(ic) = load_entry_icon(entry, 48) {
                    gtk_box_pack_start(tile_box, ic, 0, 0, 0);
                }
                let lbl_name = gtk_label_new(ptr::null());
                let mk = format!("<b>{}</b>", escape_markup(&entry.title));
                gtk_label_set_markup(lbl_name, cstr(&mk).as_ptr());
                gtk_label_set_justify(lbl_name, GTK_JUSTIFY_CENTER);
                gtk_label_set_line_wrap(lbl_name, 1);
                gtk_box_pack_start(tile_box, lbl_name, 0, 0, 0);
                gtk_container_add(btn, tile_box);
            }

            connect_entry_signals(btn, idx);
            gtk_grid_attach(grid, btn, (idx % cols) as i32, (idx / cols) as i32, 1, 1);
            state.entry_buttons.push(btn);
        }
        grid
    } else {
        let list_vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
        gtk_container_set_border_width(list_vbox, 10);
        for (idx, entry) in state.current_entries.iter().enumerate() {
            let btn = gtk_button_new();
            set_css_class(btn, "menu-row-btn", true);
            gtk_container_add(btn, build_entry_row(entry, 28, 1));
            connect_entry_signals(btn, idx);
            gtk_box_pack_start(list_vbox, btn, 0, 0, 0);
            state.entry_buttons.push(btn);
        }
        list_vbox
    };

    gtk_box_pack_start(state.content_host, container, 1, 1, 0);
    state.active_content_widget = container;
    gtk_widget_show_all(state.content_host);
    update_kbd_selection_styles(state);
}
