use super::*;
use crate::test_cairo::{has_shared_lib, load_cairo_api};
use dragon_common::cairo::{CAIRO_FORMAT_ARGB32, CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER};
use dragon_common::config::Rgb;
use dragon_common::icon_color::{load_recolored_svg_bytes_for_stem, AronnaxIconColor};

#[test]
fn test_compute_aspect_fill_rect_matches_scale_crop() {
    let (x, y, w, h) = compute_aspect_fill_rect(3840.0, 2160.0, 1920, 1080);
    assert!((x - 0.0).abs() < 1e-6);
    assert!((y - 0.0).abs() < 1e-6);
    assert!((w - 1920.0).abs() < 1e-6);
    assert!((h - 1080.0).abs() < 1e-6);

    // 16:9 SVG on 16:10 display (1280x800): scales to height 800, centers width 1422.22
    let (x2, y2, w2, h2) = compute_aspect_fill_rect(3840.0, 2160.0, 1280, 800);
    assert!((h2 - 800.0).abs() < 1e-6);
    assert!((w2 - (3840.0 * 800.0 / 2160.0)).abs() < 1e-4);
    assert!((y2 - 0.0).abs() < 1e-6);
    assert!(x2 < -70.0 && x2 > -72.0);
}

#[test]
fn test_native_svg_wallpaper_renders_all_three_besos_svgs() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/backgrounds");
    let dark_svg = assets.join("besos-wallpaper-dark.svg");
    let light_svg = assets.join("besos-wallpaper-light.svg");
    let teal_svg = assets.join("besos-teal-abstract-wallpaper.svg");
    if !dark_svg.is_file() {
        return;
    }

    unsafe {
        let Some(api) = load_cairo_api() else {
            return;
        };
        if !has_shared_lib(c"librsvg-2.so.2") {
            return;
        }
        let cs_create = api.image_surface_create.unwrap();
        let s_destroy = api.surface_destroy.unwrap();
        let s_flush = api.surface_flush.unwrap();
        let s_data = api.image_surface_get_data.unwrap();
        let s_stride = api.image_surface_get_stride.unwrap();

        let mut wp_api = WallpaperImageApi::empty();
        let (w, h) = (320, 200);

        // Dark SVG: corner pixel must be #424952, and teal #00A896 dragon pixels must exist
        let surf = cs_create(CAIRO_FORMAT_ARGB32, w, h);
        assert!(wp_api.render_svg_to_surface(
            &api,
            surf,
            w,
            h,
            Rgb::new(0.0, 0.0, 0.0),
            dark_svg.to_str().unwrap(),
        ));
        s_flush(surf);
        let ptr = s_data(surf);
        let stride = s_stride(surf) as usize;
        let (cb, cg, cr) = (*ptr, *ptr.add(1), *ptr.add(2));
        assert!(
            (cr as i32 - 0x42).abs() <= 2
                && (cg as i32 - 0x49).abs() <= 2
                && (cb as i32 - 0x52).abs() <= 2
        );
        let mut teal_pixels = 0usize;
        for y in 0..(h as usize) {
            let row = ptr.add(y * stride);
            for x in 0..(w as usize) {
                let b = *row.add(x * 4);
                let g = *row.add(x * 4 + 1);
                let r = *row.add(x * 4 + 2);
                if r < 20 && g > 140 && b > 120 {
                    teal_pixels += 1;
                }
            }
        }
        assert!(teal_pixels > 500, "Expected teal dragon emblem pixels, got {}", teal_pixels);
        s_destroy(surf);

        // Light SVG: corner pixel must be #A3AABE and pine #014D4E emblem must exist
        let surf2 = cs_create(CAIRO_FORMAT_ARGB32, w, h);
        assert!(wp_api.render_svg_to_surface(
            &api,
            surf2,
            w,
            h,
            Rgb::new(0.0, 0.0, 0.0),
            light_svg.to_str().unwrap(),
        ));
        s_flush(surf2);
        let ptr2 = s_data(surf2);
        let stride2 = s_stride(surf2) as usize;
        let (cb2, cg2, cr2) = (*ptr2, *ptr2.add(1), *ptr2.add(2));
        assert!(
            (cr2 as i32 - 0xA3).abs() <= 2
                && (cg2 as i32 - 0xAA).abs() <= 2
                && (cb2 as i32 - 0xBE).abs() <= 2
        );
        let mut pine_pixels = 0usize;
        for y in 0..(h as usize) {
            let row = ptr2.add(y * stride2);
            for x in 0..(w as usize) {
                let b = *row.add(x * 4);
                let g = *row.add(x * 4 + 1);
                let r = *row.add(x * 4 + 2);
                if r < 15 && (g as i32 - 0x4D).abs() <= 10 && (b as i32 - 0x4E).abs() <= 10 {
                    pine_pixels += 1;
                }
            }
        }
        assert!(pine_pixels > 500, "Expected pine dragon emblem pixels, got {}", pine_pixels);
        s_destroy(surf2);

        // Teal Abstract SVG renders cleanly without error
        let surf3 = cs_create(CAIRO_FORMAT_ARGB32, w, h);
        assert!(wp_api.render_svg_to_surface(
            &api,
            surf3,
            w,
            h,
            Rgb::new(0.0, 0.0, 0.0),
            teal_svg.to_str().unwrap(),
        ));
        s_destroy(surf3);
    }
}

#[test]
fn test_peaceful_nature_jpg_wallpaper_decodes_via_gdk_pixbuf() {
    let nature_jpg = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/backgrounds/besos-peaceful-nature-wallpaper.jpg");
    assert!(
        nature_jpg.is_file(),
        "Expected peaceful nature photograph wallpaper at {}",
        nature_jpg.display()
    );
    assert!(
        !is_svg_path(nature_jpg.to_str().unwrap()) && !is_png_path(nature_jpg.to_str().unwrap()),
        "Peaceful nature photograph must ship as a single compact JPEG without .png/.svg duplication"
    );

    unsafe {
        let Some(api) = load_cairo_api() else {
            return;
        };
        if !has_shared_lib(c"libgdk_pixbuf-2.0.so.0") {
            return;
        }
        let mut wp_api = WallpaperImageApi::empty();
        let surf = wp_api.load_pixbuf_surface(&api, nature_jpg.to_str().unwrap());
        assert!(
            !surf.is_null(),
            "load_pixbuf_surface must decode besos-peaceful-nature-wallpaper.jpg"
        );
        let w = (api.image_surface_get_width.unwrap())(surf);
        let h = (api.image_surface_get_height.unwrap())(surf);
        assert_eq!((w, h), (2560, 1440), "Expected 2560x1440 QHD widescreen nature photograph");

        (api.surface_flush.unwrap())(surf);
        let ptr = (api.image_surface_get_data.unwrap())(surf);
        let stride = (api.image_surface_get_stride.unwrap())(surf) as usize;
        let top_px = ptr.add((h as usize / 8) * stride + (w as usize / 2) * 4);
        let bot_px = ptr.add((h as usize * 7 / 8) * stride + (w as usize / 12) * 4);
        let top_luma = 0.299 * (*top_px.add(2) as f64)
            + 0.587 * (*top_px.add(1) as f64)
            + 0.114 * (*top_px as f64);
        let bot_luma = 0.299 * (*bot_px.add(2) as f64)
            + 0.587 * (*bot_px.add(1) as f64)
            + 0.114 * (*bot_px as f64);
        assert!(
            top_luma > 160.0 && bot_luma < 140.0,
            "Expected bright dawn sky (luma={:.1}) and tranquil deeper lake tones (luma={:.1})",
            top_luma,
            bot_luma
        );
        (api.surface_destroy.unwrap())(surf);
    }
}

#[test]
fn test_render_svg_bytes_scaled_recolored_aronnax_and_folder() {
    unsafe {
        let Some(api) = load_cairo_api() else {
            return;
        };
        if !has_shared_lib(c"librsvg-2.so.2") {
            return;
        }
        let cs = (api.image_surface_create.unwrap())(CAIRO_FORMAT_ARGB32, 64, 64);
        assert!(!cs.is_null());
        let cr = (api.create.unwrap())(cs);
        let mut wp_api = WallpaperImageApi::empty();

        let purple_main =
            load_recolored_svg_bytes_for_stem("icon-aronnax", AronnaxIconColor::Purple)
                .expect("aronnax svg bytes");
        assert!(wp_api.render_svg_bytes_scaled(cr, &purple_main, 0.0, 0.0, 64.0, 64.0));
        (api.surface_flush.unwrap())(cs);
        let ptr = (api.image_surface_get_data.unwrap())(cs);
        let stride = (api.image_surface_get_stride.unwrap())(cs) as usize;
        let mut purple_px = 0usize;
        for y in 0..64usize {
            let row = ptr.add(y * stride);
            for x in 0..64usize {
                let b = *row.add(x * 4);
                let g = *row.add(x * 4 + 1);
                let r = *row.add(x * 4 + 2);
                let a = *row.add(x * 4 + 3);
                if a > 128 && r > g && b > g {
                    purple_px += 1;
                }
            }
        }
        assert!(
            purple_px > 100,
            "Expected purple pixels from recolored Aronnax SVG, got {}",
            purple_px
        );

        let red_folder = load_recolored_svg_bytes_for_stem("icon-folder", AronnaxIconColor::Red)
            .expect("folder svg bytes");
        (api.set_operator.unwrap())(cr, CAIRO_OPERATOR_CLEAR);
        (api.paint.unwrap())(cr);
        (api.set_operator.unwrap())(cr, CAIRO_OPERATOR_OVER);
        assert!(wp_api.render_svg_bytes_scaled(cr, &red_folder, 0.0, 0.0, 64.0, 64.0));

        (api.destroy.unwrap())(cr);
        (api.surface_destroy.unwrap())(cs);
    }
}
