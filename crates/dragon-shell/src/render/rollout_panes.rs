//! Rollout Start Menu left categories sidebar, Lock/Power footer, and search input bar.

use super::common::{draw_icon_cached, truncate_chars};
use super::tray_cluster::{draw_lock_button_squircle, draw_power_button_squircle};
use crate::config::BesThemeState;
use crate::menu::{
    MenuFocusPane, BOTTOM_BTN_H, BOTTOM_BTN_Y, CAT_H, CAT_START_Y, CAT_STEP_Y, FOOTER_Y,
    HIT_CAT_BASE, HIT_LOCK_SCREEN, HIT_POWER, HIT_SEARCH_BOX, HIT_SEARCH_CLEAR, LEFT_PANE_W,
    LOCK_BTN_W, LOCK_BTN_X, MENU_W, POWER_BTN_W, POWER_BTN_X, SEARCH_CLEAR_X, SEARCH_H, SEARCH_W,
    SEARCH_X, SEARCH_Y,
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

    let side_fg = theme.menu_bg.contrasting_fg();
    let acc_fg = theme.menu_accent.contrasting_fg();
    let is_light = theme.menu_bg.luma() > 140.0;

    for (i, &cat) in MenuCategory::ALL.iter().enumerate() {
        let by = CAT_START_Y as f64 + i as f64 * CAT_STEP_Y as f64;
        let active = cat == selected_cat;
        let hovered = hover_idx == HIT_CAT_BASE + i as i32;
        if active || hovered {
            let alpha = if active {
                0.96
            } else {
                0.16
            };
            if active {
                rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, alpha);
            } else if is_light {
                rgba(cr, side_fg.r, side_fg.g, side_fg.b, 0.08);
            } else {
                rgba(cr, 1.0, 1.0, 1.0, 0.09);
            }
            api.rounded_rect_path(cr, 16.0, by, (LEFT_PANE_W - 26) as f64, CAT_H as f64, 9.0);
            fill(cr);
            if active && focus_pane == MenuFocusPane::Categories {
                rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.85);
                lw(cr, 1.4);
                api.rounded_rect_path(
                    cr, 17.0, by + 1.0, (LEFT_PANE_W - 28) as f64, CAT_H as f64 - 2.0, 8.0,
                );
                stroke(cr);
            }
        }

        let cat_icon = dragon_common::paths::resolve_icon_best(cat.icon_stem());
        draw_icon_cached(api, wp_api, cr, &cat_icon, 22.0, by + 7.0, 16.0);

        let tfg = if active { acc_fg } else { side_fg };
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
        font_sz(cr, 11.4);
        rgba(cr, tfg.r, tfg.g, tfg.b, 0.96);
        mto(cr, 44.0, by + 19.0);
        if let Ok(c_lbl) = CString::new(cat.label()) {
            show(cr, c_lbl.as_ptr());
        }
    }

    // Minimalist full-width footer bar: brand mark on left, Lock & Power pills on right.
    rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.35);
    lw(cr, 1.0);
    mto(cr, 16.0, FOOTER_Y as f64);
    lto(cr, MENU_W as f64 - 16.0, FOOTER_Y as f64);
    stroke(cr);

    let by = BOTTOM_BTN_Y as f64;
    let bh = BOTTOM_BTN_H as f64;

    let logo_stem = dragon_common::paths::resolve_brand_logo_stem(is_light);
    let logo_path = dragon_common::paths::resolve_icon_best(logo_stem);
    draw_icon_cached(api, wp_api, cr, &logo_path, 18.0, by + 6.0, 22.0);
    sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    font_sz(cr, 12.0);
    rgba(cr, side_fg.r, side_fg.g, side_fg.b, 0.80);
    mto(cr, 46.0, by + 21.5);
    show(cr, c"Dragon".as_ptr());

    let l_hovered = hover_idx == HIT_LOCK_SCREEN || focus_pane == MenuFocusPane::LockButton;
    if l_hovered {
        rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.94);
    } else if is_light {
        rgba(cr, side_fg.r, side_fg.g, side_fg.b, 0.06);
    } else {
        rgba(cr, 1.0, 1.0, 1.0, 0.07);
    }
    api.rounded_rect_path(cr, LOCK_BTN_X as f64, by, LOCK_BTN_W as f64, bh, 10.0);
    fill(cr);
    if focus_pane == MenuFocusPane::LockButton {
        rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.88);
        lw(cr, 1.4);
        api.rounded_rect_path(
            cr, LOCK_BTN_X as f64 + 1.0, by + 1.0, LOCK_BTN_W as f64 - 2.0, bh - 2.0, 9.0,
        );
        stroke(cr);
    }
    let hov_acc = dragon_common::config::parse_hex_rgb(
        theme.accent_color.hover_hex_for_theme(theme.is_dark),
        theme.accent,
    );
    draw_lock_button_squircle(
        api,
        cr,
        LOCK_BTN_X as f64 + LOCK_BTN_W as f64 * 0.5,
        by + bh * 0.5,
        20.0,
        l_hovered,
        theme.accent,
        hov_acc,
    );

    let p_hovered = hover_idx == HIT_POWER || focus_pane == MenuFocusPane::PowerButton;
    if p_hovered {
        rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.94);
    } else if is_light {
        rgba(cr, side_fg.r, side_fg.g, side_fg.b, 0.06);
    } else {
        rgba(cr, 1.0, 1.0, 1.0, 0.07);
    }
    api.rounded_rect_path(cr, POWER_BTN_X as f64, by, POWER_BTN_W as f64, bh, 10.0);
    fill(cr);
    if focus_pane == MenuFocusPane::PowerButton {
        rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.88);
        lw(cr, 1.4);
        api.rounded_rect_path(
            cr, POWER_BTN_X as f64 + 1.0, by + 1.0, POWER_BTN_W as f64 - 2.0, bh - 2.0, 9.0,
        );
        stroke(cr);
    }
    draw_power_button_squircle(api, cr, POWER_BTN_X as f64 + 18.0, by + bh * 0.5, 20.0, p_hovered);
    let tfg = if p_hovered { acc_fg } else { side_fg };
    rgba(cr, tfg.r, tfg.g, tfg.b, 0.96);
    sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    font_sz(cr, 11.6);
    mto(cr, POWER_BTN_X as f64 + 34.0, by + 21.5);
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
    let pill_r = sh * 0.5;

    // Borderless full-width tonal pill search bar across the top of the sheet.
    if is_light {
        rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.065);
    } else {
        rgba(cr, 1.0, 1.0, 1.0, 0.085);
    }
    api.rounded_rect_path(cr, sx, sy, sw, sh, pill_r);
    fill(cr);

    if search_focused || hover_idx == HIT_SEARCH_BOX {
        rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.78);
        lw(cr, 1.4);
        api.rounded_rect_path(cr, sx + 0.5, sy + 0.5, sw - 1.0, sh - 1.0, pill_r - 0.5);
        stroke(cr);
    }

    let mx = sx + 18.0;
    let my = sy + sh * 0.5 - 1.0;
    rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.62);
    lw(cr, 1.5);
    arc(cr, mx, my, 4.8, 0.0, 2.0 * PI);
    stroke(cr);
    mto(cr, mx + 3.4, my + 3.4);
    lto(cr, mx + 7.2, my + 7.2);
    stroke(cr);

    sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_NORMAL);
    font_sz(cr, 12.0);
    let shown_text = if search_query.is_empty() {
        rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.48);
        if search_focused {
            "Type to search apps & recent files...".to_string()
        } else {
            "Search apps & recent files...".to_string()
        }
    } else {
        rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.98);
        let trimmed = truncate_chars(search_query, 44);
        if search_focused {
            format!("{}|", trimmed)
        } else {
            trimmed
        }
    };
    mto(cr, sx + 34.0, sy + sh * 0.5 + 4.2);
    if let Ok(cs) = CString::new(shown_text) {
        show(cr, cs.as_ptr());
    }

    if !search_query.is_empty() {
        let cx = (SEARCH_CLEAR_X + 12) as f64;
        let cy = sy + sh * 0.5;
        if hover_idx == HIT_SEARCH_CLEAR {
            rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.92);
            api.rounded_rect_path(cr, SEARCH_CLEAR_X as f64 + 1.0, cy - 11.0, 22.0, 22.0, 11.0);
            fill(cr);
            let acc_fg = theme.menu_accent.contrasting_fg();
            rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.98);
        } else {
            rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.62);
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
