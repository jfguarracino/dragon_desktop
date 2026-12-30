use super::*;
use dragon_common::config::Rgb;

#[test]
fn test_control_colors_match_dragon_ghost_spec() {
    let dark_acc = Rgb::new(0.0, 168.0 / 255.0, 150.0 / 255.0);
    let light_acc = Rgb::new(1.0 / 255.0, 77.0 / 255.0, 78.0 / 255.0);

    // Resting controls are ghost glyphs (transparent background pill).
    let (_, rest_alpha_d, rest_fg_d) = control_colors(2, false, true, dark_acc);
    assert_eq!(rest_alpha_d, 0.0);
    assert!(rest_fg_d.r > 0.75);

    let (_, rest_alpha_l, rest_fg_l) = control_colors(0, false, false, light_acc);
    assert_eq!(rest_alpha_l, 0.0);
    assert!(rest_fg_l.r < 0.30);

    // Hovering Close fills with the active theme accent (#00A896 Dark / #014D4E Light or custom).
    let (close_bg_d, close_a_d, close_fg_d) = control_colors(2, true, true, dark_acc);
    assert_eq!(close_a_d, 1.0);
    assert!((close_bg_d.g - 168.0 / 255.0).abs() < 1e-6);
    assert!(close_fg_d.r < 0.01);

    let (close_bg_l, close_a_l, close_fg_l) = control_colors(2, true, false, light_acc);
    assert_eq!(close_a_l, 1.0);
    assert!((close_bg_l.b - 78.0 / 255.0).abs() < 1e-6);
    assert!(close_fg_l.r > 0.99);

    // Custom red accent propagates cleanly to Close hover.
    let red_dark = Rgb::new(248.0 / 255.0, 113.0 / 255.0, 113.0 / 255.0);
    let (red_bg, _, red_fg) = control_colors(2, true, true, red_dark);
    assert!((red_bg.r - 248.0 / 255.0).abs() < 1e-6);
    assert!(red_fg.r < 0.01);

    // Hovering Minimize/Maximize uses a subtle translucent pill.
    let (_, min_a_d, _) = control_colors(0, true, true, dark_acc);
    assert!(min_a_d > 0.05 && min_a_d < 0.25);
    let (_, max_a_l, _) = control_colors(1, true, false, light_acc);
    assert!(max_a_l > 0.05 && max_a_l < 0.25);
}

#[test]
fn test_compute_frame_layout_continuous_12px() {
    let btns = sort_buttons_lr(&[
        WestonBtnRect { x: 750.0, y: 12.0, w: 22.0, h: 20.0, fill_gray: 0.88 },
        WestonBtnRect { x: 700.0, y: 12.0, w: 22.0, h: 20.0, fill_gray: 0.88 },
        WestonBtnRect { x: 725.0, y: 12.0, w: 22.0, h: 20.0, fill_gray: 0.88 },
    ]);
    assert_eq!(btns[0].x, 700.0);
    assert_eq!(btns[2].x, 750.0);
    let lay = compute_frame_layout(800, 520, 776, &btns).expect("valid frame");
    assert_eq!(lay.fx, 6);
    assert_eq!(lay.rad, 12.0);
    assert_eq!(lay.inner_rad, 6.0);
    assert_eq!(lay.header_h, 31);

    // Maximized surface (client_w == surf_w) stays flush square (0px) even if button y > 6
    let max_btns = sort_buttons_lr(&[
        WestonBtnRect { x: 1246.0, y: 8.0, w: 22.0, h: 20.0, fill_gray: 0.88 },
        WestonBtnRect { x: 1196.0, y: 8.0, w: 22.0, h: 20.0, fill_gray: 0.88 },
        WestonBtnRect { x: 1221.0, y: 8.0, w: 22.0, h: 20.0, fill_gray: 0.88 },
    ]);
    let max_lay = compute_frame_layout(1280, 752, 1280, &max_btns).expect("valid maximized frame");
    assert_eq!(max_lay.fx, 0);
    assert_eq!(max_lay.side_b, 0);
    assert_eq!(max_lay.rad, 0.0);
    assert_eq!(max_lay.inner_rad, 0.0);
}

#[test]
fn test_terminal_menu_palette_light_and_dark_solid_and_glass() {
    let light_acc = Rgb::new(1.0 / 255.0, 77.0 / 255.0, 78.0 / 255.0);
    let dark_acc = Rgb::new(0.0, 168.0 / 255.0, 150.0 / 255.0);
    let sl = terminal_menu_palette(false, false, light_acc);
    assert!(sl.bg.r > 0.99 && sl.bg.g > 0.99 && sl.bg.b > 0.99);
    assert!(sl.fg.r < 0.01 && sl.fg.g < 0.01 && sl.fg.b < 0.01);
    assert!((sl.bg_alpha - 1.0).abs() < 1e-6);
    assert!(sl.hover_fg.r > 0.99);

    let gl = terminal_menu_palette(false, true, light_acc);
    assert!(gl.bg.r > 0.99 && gl.fg.r < 0.01);
    assert!(gl.bg_alpha > 0.90 && gl.bg_alpha < 0.98);

    let sd = terminal_menu_palette(true, false, dark_acc);
    assert!(sd.bg.r < 0.01 && sd.bg.g < 0.01 && sd.bg.b < 0.01);
    assert!(sd.fg.r > 0.99 && sd.fg.g > 0.99 && sd.fg.b > 0.99);
    assert!((sd.bg_alpha - 1.0).abs() < 1e-6);
    assert!(sd.hover_fg.r < 0.01);

    let gd = terminal_menu_palette(true, true, dark_acc);
    assert!(gd.bg.r < 0.01 && gd.fg.r > 0.99);
    assert!(gd.bg_alpha > 0.88 && gd.bg_alpha < 0.96);
}
