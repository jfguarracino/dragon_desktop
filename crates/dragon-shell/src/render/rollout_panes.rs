//! Rollout Start Menu left categories sidebar, Lock/Power footer, and search input bar.

use super::common::{draw_png_cached, truncate_chars};
use super::tray_cluster::{draw_lock_button_squircle, draw_power_button_squircle};
use crate::config::BesThemeState;
use crate::menu::{
    MenuFocusPane, BOTTOM_BTN_H, BOTTOM_BTN_Y, CAT_H, CAT_START_Y, CAT_STEP_Y, HIT_CAT_BASE,
    HIT_LOCK_SCREEN, HIT_POWER, HIT_SEARCH_BOX, HIT_SEARCH_CLEAR, LEFT_PANE_W, LOCK_BTN_W,
    LOCK_BTN_X, MENU_H, POWER_BTN_W, POWER_BTN_X, SEARCH_CLEAR_X, SEARCH_H, SEARCH_W, SEARCH_X,
    SEARCH_Y,
};
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::{
    CairoApi, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD, CAIRO_FONT_WEIGHT_NORMAL,
};
use dragon_common::menu_catalog::MenuCategory;
use std::f64::consts::PI;
use std::ffi::{c_void, CString};

pub(super) unsafe fn draw_rollout_categories_pane(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    theme: &BesThemeState,
    selected_cat: MenuCategory,
    hover_idx: i32,
    focus_pane: MenuFocusPane,
) {
    let (
        Some(rgba),
        Some(fill),
        Some(mto),
        Some(lto),
        Some(lw),
        Some(stroke),
        Some(sel_font),
        Some(font_sz),
        Some(show),
    ) = (
        api.set_source_rgba,
        api.fill,
        api.move_to,
        api.line_to,
        api.set_line_width,
        api.stroke,
        api.select_font_face,
        api.set_font_size,
        api.show_text,
    )
    else {
        return;
    };

    let side_fg = theme.taskbar_bg.contrasting_fg();
    let acc_fg = theme.menu_accent.contrasting_fg();

    let logo_stem = if theme.taskbar_bg.luma() > 140.0 {
        "besos-logo-light"
    } else {
        "besos-logo-dark"
    };
    let logo_path = dragon_common::paths::resolve_icon_png(logo_stem);
    draw_png_cached(api, wp_api, cr, &logo_path, 14.0, 11.0, 28.0);
    sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    font_sz(cr, 13.0);
    rgba(cr, side_fg.r, side_fg.g, side_fg.b, 0.98);
    mto(cr, 50.0, 30.0);
    show(cr, c"BesOS".as_ptr());

    rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.55);
    lw(cr, 1.0);
    mto(cr, 12.0, 45.0);
    lto(cr, LEFT_PANE_W as f64 - 12.0, 45.0);
    stroke(cr);

    for (i, &cat) in MenuCategory::ALL.iter().enumerate() {
        let by = CAT_START_Y as f64 + i as f64 * CAT_STEP_Y as f64;
        let active = cat == selected_cat;
        let hovered = hover_idx == HIT_CAT_BASE + i as i32;
        if active || hovered {
            let alpha = if hovered || (active && focus_pane == MenuFocusPane::Categories) {
                0.98
            } else {
                0.86
            };
            rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, alpha);
            api.rounded_rect_path(cr, 10.0, by, (LEFT_PANE_W - 20) as f64, CAT_H as f64, 7.0);
            fill(cr);
            if active && focus_pane == MenuFocusPane::Categories {
                rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.88);
                lw(cr, 1.5);
                api.rounded_rect_path(
                    cr, 11.0, by + 1.0, (LEFT_PANE_W - 22) as f64, CAT_H as f64 - 2.0, 6.0,
                );
                stroke(cr);
            }
        }

        let cat_png = dragon_common::paths::resolve_icon_png(cat.icon_stem());
        draw_png_cached(api, wp_api, cr, &cat_png, 16.0, by + 7.0, 16.0);

        let tfg = if active || hovered { acc_fg } else { side_fg };
        sel_font(
            cr,
            c"Bes Sans Serif".as_ptr(),
            CAIRO_FONT_SLANT_NORMAL,
            if active {
                CAIRO_FONT_WEIGHT_BOLD
            } else {
                CAIRO_FONT_WEIGHT_NORMAL
            },
        );
        font_sz(cr, 11.5);
        rgba(cr, tfg.r, tfg.g, tfg.b, 0.96);
        mto(cr, 38.0, by + 19.0);
        if let Ok(c_lbl) = CString::new(cat.label()) {
            show(cr, c_lbl.as_ptr());
        }
    }

    rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.55);
    lw(cr, 1.0);
    mto(cr, 12.0, (MENU_H - 58) as f64);
    lto(cr, LEFT_PANE_W as f64 - 12.0, (MENU_H - 58) as f64);
    stroke(cr);

    let by = BOTTOM_BTN_Y as f64;
    let bh = BOTTOM_BTN_H as f64;

    let l_hovered = hover_idx == HIT_LOCK_SCREEN || focus_pane == MenuFocusPane::LockButton;
    if l_hovered {
        rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.95);
    } else {
        rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.30);
    }
    api.rounded_rect_path(cr, LOCK_BTN_X as f64, by, LOCK_BTN_W as f64, bh, 8.0);
    fill(cr);
    if focus_pane == MenuFocusPane::LockButton {
        rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.90);
        lw(cr, 1.5);
        api.rounded_rect_path(
            cr, LOCK_BTN_X as f64 + 1.0, by + 1.0, LOCK_BTN_W as f64 - 2.0, bh - 2.0, 7.0,
        );
        stroke(cr);
    }
    draw_lock_button_squircle(
        api, cr, LOCK_BTN_X as f64 + LOCK_BTN_W as f64 * 0.5, by + bh * 0.5, 22.0, l_hovered,
    );

    let p_hovered = hover_idx == HIT_POWER || focus_pane == MenuFocusPane::PowerButton;
    if p_hovered {
        rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.95);
    } else {
        rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.30);
    }
    api.rounded_rect_path(cr, POWER_BTN_X as f64, by, POWER_BTN_W as f64, bh, 8.0);
    fill(cr);
    if focus_pane == MenuFocusPane::PowerButton {
        rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.90);
        lw(cr, 1.5);
        api.rounded_rect_path(
            cr, POWER_BTN_X as f64 + 1.0, by + 1.0, POWER_BTN_W as f64 - 2.0, bh - 2.0, 7.0,
        );
        stroke(cr);
    }
    draw_power_button_squircle(api, cr, POWER_BTN_X as f64 + 17.0, by + bh * 0.5, 22.0, p_hovered);
    let tfg = if p_hovered { acc_fg } else { side_fg };
    rgba(cr, tfg.r, tfg.g, tfg.b, 0.98);
    sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    font_sz(cr, 12.0);
    mto(cr, POWER_BTN_X as f64 + 34.0, by + 22.0);
    show(cr, c"Power".as_ptr());
}

pub(super) unsafe fn draw_rollout_search_bar(
    api: &CairoApi,
    cr: *mut c_void,
    theme: &BesThemeState,
    search_query: &str,
    hover_idx: i32,
    search_focused: bool,
) {
    let (
        Some(rgba),
        Some(fill),
        Some(lw),
        Some(stroke),
        Some(arc),
        Some(mto),
        Some(lto),
        Some(sel_font),
        Some(font_sz),
        Some(show),
    ) = (
        api.set_source_rgba,
        api.fill,
        api.set_line_width,
        api.stroke,
        api.arc,
        api.move_to,
        api.line_to,
        api.select_font_face,
        api.set_font_size,
        api.show_text,
    )
    else {
        return;
    };

    let main_fg = theme.menu_bg.contrasting_fg();
    let is_light = theme.menu_bg.luma() > 140.0;
    let sx = SEARCH_X as f64;
    let sy = SEARCH_Y as f64;
    let sw = SEARCH_W as f64;
    let sh = SEARCH_H as f64;

    if is_light {
        rgba(cr, 0.96, 0.97, 0.99, 0.95);
    } else {
        rgba(cr, 0.16, 0.19, 0.23, 0.95);
    }
    api.rounded_rect_path(cr, sx, sy, sw, sh, 8.0);
    fill(cr);

    if search_focused || hover_idx == HIT_SEARCH_BOX {
        rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.95);
        lw(cr, 1.5);
    } else {
        rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.85);
        lw(cr, 1.0);
    }
    api.rounded_rect_path(cr, sx, sy, sw, sh, 8.0);
    stroke(cr);

    let mx = sx + 14.0;
    let my = sy + 14.5;
    rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.65);
    lw(cr, 1.5);
    arc(cr, mx, my, 4.5, 0.0, 2.0 * PI);
    stroke(cr);
    mto(cr, mx + 3.2, my + 3.2);
    lto(cr, mx + 6.8, my + 6.8);
    stroke(cr);

    sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_NORMAL);
    font_sz(cr, 11.5);
    let shown_text = if search_query.is_empty() {
        rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.50);
        if search_focused {
            "Type to search apps & files...".to_string()
        } else {
            "Search apps & files...".to_string()
        }
    } else {
        rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.98);
        let trimmed = truncate_chars(search_query, 28);
        if search_focused {
            format!("{}|", trimmed)
        } else {
            trimmed
        }
    };
    mto(cr, sx + 28.0, sy + 20.0);
    if let Ok(cs) = CString::new(shown_text) {
        show(cr, cs.as_ptr());
    }

    if !search_query.is_empty() {
        let cx = (SEARCH_CLEAR_X + 12) as f64;
        let cy = sy + sh * 0.5;
        if hover_idx == HIT_SEARCH_CLEAR {
            rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.90);
            api.rounded_rect_path(cr, SEARCH_CLEAR_X as f64 + 2.0, sy + 5.0, 21.0, 22.0, 6.0);
            fill(cr);
            let acc_fg = theme.menu_accent.contrasting_fg();
            rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.98);
        } else {
            rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.65);
        }
        lw(cr, 1.6);
        mto(cr, cx - 3.5, cy - 3.5);
        lto(cr, cx + 3.5, cy + 3.5);
        stroke(cr);
        mto(cr, cx + 3.5, cy - 3.5);
        lto(cr, cx - 3.5, cy + 3.5);
        stroke(cr);
    }
}
