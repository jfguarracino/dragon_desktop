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

#[test]
fn test_box_blur_smooths_sharp_step_and_preserves_uniform_color() {
    // 1. Uniform surface remains exact (zero color drift).
    let (w, h) = (32, 24);
    let mut flat = vec![0u8; w * h * 4];
    for px in flat.as_chunks_mut::<4>().0 {
        *px = [120, 180, 45, 255];
    }
    box_blur_argb32(&mut flat, w, h, 4, 3);
    assert_eq!(&flat[0..4], &[120, 180, 45, 255]);
    assert_eq!(&flat[(h / 2 * w + w / 2) * 4..(h / 2 * w + w / 2) * 4 + 4], &[120, 180, 45, 255]);

    // 2. Odd-dimension 2x downscale + 3-pass blur across a stark red/blue vertical split produces
    //    smooth purple bokeh right at the seam.
    let (sw, sh) = (65, 33);
    let mut split = vec![0u8; sw * sh * 4];
    for y in 0..sh {
        for x in 0..sw {
            let off = (y * sw + x) * 4;
            if x < sw / 2 {
                split[off..off + 4].copy_from_slice(&[0, 0, 240, 255]); // Red (BGRA)
            } else {
                split[off..off + 4].copy_from_slice(&[240, 0, 0, 255]); // Blue (BGRA)
            }
        }
    }
    let (mut ds, bw, bh) = downscale_2x_argb32(&split, sw, sh, sw * 4);
    assert_eq!((bw, bh), (33, 17));
    box_blur_argb32(&mut ds, bw, bh, 5, 3);

    let seam = (bh / 2 * bw + bw / 2) * 4;
    let (sb, sg, sr, sa) = (ds[seam], ds[seam + 1], ds[seam + 2], ds[seam + 3]);
    assert_eq!(sa, 255);
    assert_eq!(sg, 0);
    assert!(
        sr > 70 && sb > 70,
        "expected blurred red+blue mix at seam, got rgb=({sr},{sg},{sb})"
    );
}

#[test]
fn test_paint_frosted_backdrop_crop_blits_blurred_wallpaper() {
    unsafe {
        let Some(api) = load_cairo_api() else {
            return;
        };
        let cs_create = api.image_surface_create.unwrap();
        let create = api.create.unwrap();
        let destroy = api.destroy.unwrap();
        let s_destroy = api.surface_destroy.unwrap();
        let s_flush = api.surface_flush.unwrap();
        let rgba = api.set_source_rgba.unwrap();
        let rect = api.rectangle.unwrap();
        let fill = api.fill.unwrap();

        // Synthetic 320x200 wallpaper: vivid red left half, vivid blue right half.
        let bg = cs_create(CAIRO_FORMAT_ARGB32, 320, 200);
        let bg_cr = create(bg);
        rgba(bg_cr, 0.95, 0.10, 0.10, 1.0);
        rect(bg_cr, 0.0, 0.0, 160.0, 200.0);
        fill(bg_cr);
        rgba(bg_cr, 0.10, 0.25, 0.95, 1.0);
        rect(bg_cr, 160.0, 0.0, 160.0, 200.0);
        fill(bg_cr);
        destroy(bg_cr);

        let mut wp_api = WallpaperImageApi::empty();
        assert!(wp_api.refresh_blurred_backdrop(&api, bg, 320, 200));

        // Paint a frosted glass card positioned across the red/blue seam at desktop x=110..210.
        let card = cs_create(CAIRO_FORMAT_ARGB32, 100, 60);
        let card_cr = create(card);
        let used = paint_frosted_backdrop(
            &api,
            &wp_api,
            card_cr,
            0.0,
            0.0,
            100.0,
            60.0,
            12.0,
            110.0,
            70.0,
            Rgb::new(0.96, 0.97, 0.98),
            0.55,
            (1.0, 1.0, 1.0, 0.65),
            0.70,
        );
        assert!(used, "expected cached blurred wallpaper to be composited");
        s_flush(card);

        let ptr = (api.image_surface_get_data.unwrap())(card);
        let stride = (api.image_surface_get_stride.unwrap())(card) as usize;
        let sample = |x: usize, y: usize| {
            let p = ptr.add(y * stride + x * 4);
            (*p.add(2), *p.add(1), *p, *p.add(3)) // (R, G, B, A)
        };
        let (lr, _, lb, la) = sample(12, 30); // over red left half
        let (rr, _, rb, ra) = sample(88, 30); // over blue right half
        assert_eq!(la, 255);
        assert_eq!(ra, 255);
        assert!(lr > lb + 25, "left frosted glass must carry red wallpaper bleed: rgb=({lr},_,{lb})");
        assert!(rb > rr + 25, "right frosted glass must carry blue wallpaper bleed: rgb=({rr},_,{rb})");

        destroy(card_cr);
        s_destroy(card);
        s_destroy(bg);
    }
}

#[test]
fn test_draw_cached_svg_renders_crisp_at_1x_and_2x_hidpi() {
    let icons_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons");
    let logo_svg = icons_dir.join("besos-logo-dark.svg");
    let term_svg = icons_dir.join("icon-terminal.svg");
    assert!(logo_svg.is_file(), "transparent besos-logo-dark.svg must exist");
    assert!(term_svg.is_file(), "icon-terminal.svg must exist");

    unsafe {
        let Some(api) = load_cairo_api() else {
            return;
        };
        if !has_shared_lib(c"librsvg-2.so.2") {
            return;
        }
        let cs_create = api.image_surface_create.unwrap();
        let create = api.create.unwrap();
        let destroy = api.destroy.unwrap();
        let s_destroy = api.surface_destroy.unwrap();
        let s_flush = api.surface_flush.unwrap();
        let s_data = api.image_surface_get_data.unwrap();
        let s_stride = api.image_surface_get_stride.unwrap();

        let mut wp_api = WallpaperImageApi::empty();

        // 1x surface: draw transparent besos-logo-dark.svg at logical 40x40
        let s1 = cs_create(CAIRO_FORMAT_ARGB32, 48, 48);
        let cr1 = create(s1);
        assert!(wp_api.draw_cached_icon(&api, cr1, logo_svg.to_str().unwrap(), 4.3, 4.7, 40.0));
        s_flush(s1);
        let p1 = s_data(s1);
        let st1 = s_stride(s1) as usize;
        // Corner pixel must remain transparent (zero opaque backdrop box!)
        assert_eq!(*p1.add(4 * st1 + 4 * 4 + 3), 0, "brand icon SVG must have transparent background");
        let mut opaque_1x = 0usize;
        for y in 0..48usize {
            let row = p1.add(y * st1);
            for x in 0..48usize {
                if *row.add(x * 4 + 3) > 128 {
                    opaque_1x += 1;
                }
            }
        }
        assert!(opaque_1x > 250, "expected rasterized SVG emblem pixels at 1x, got {opaque_1x}");
        destroy(cr1);
        s_destroy(s1);

        // 2x HiDPI surface: logical 40x40 drawn onto 96x96 physical surface with cairo_scale(2, 2)
        let s2 = cs_create(CAIRO_FORMAT_ARGB32, 96, 96);
        let cr2 = create(s2);
        (api.scale.unwrap())(cr2, 2.0, 2.0);
        assert!(wp_api.draw_cached_icon(&api, cr2, term_svg.to_str().unwrap(), 4.2, 4.6, 40.0));
        s_flush(s2);
        let p2 = s_data(s2);
        let st2 = s_stride(s2) as usize;
        let mut opaque_2x = 0usize;
        for y in 0..96usize {
            let row = p2.add(y * st2);
            for x in 0..96usize {
                if *row.add(x * 4 + 3) > 128 {
                    opaque_2x += 1;
                }
            }
        }
        // 40x40 logical at 2x = 80x80 physical (~6400 px); must fill physical 2x extent, not 1x (~1600 px)
        assert!(
            opaque_2x > 3000,
            "expected native 2x HiDPI SVG rasterization (>3000 px), got {opaque_2x}"
        );
        destroy(cr2);
        s_destroy(s2);
    }
}

#[test]
fn test_zero_unused_static_png_icons_in_assets_and_theme() {
    fn collect_pngs(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                collect_pngs(&p, out);
            } else if p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("png"))
            {
                out.push(p);
            }
        }
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let icons_dir = root.join("assets/icons");
    let theme_dir = root.join("themes/BesOS-icons");
    for req in [
        "besos-icon.svg",
        "besos-logo-light.svg",
        "besos-logo-dark.svg",
        "icon-aronnax.svg",
        "icon-terminal.svg",
        "icon-bes-store.svg",
        "icon-install-besos.svg",
        "icon-update-manager.svg",
        "icon-trash.svg",
        "icon-trash-full.svg",
        "icon-folder.svg",
        "cat-all.svg",
    ] {
        assert!(icons_dir.join(req).is_file(), "missing required vector icon {req}");
    }
    let mut pngs = Vec::new();
    collect_pngs(&icons_dir, &mut pngs);
    collect_pngs(&theme_dir, &mut pngs);
    assert!(
        pngs.is_empty(),
        "unused static .png icons must not remain in assets/icons or themes/BesOS-icons: {:?}",
        pngs
    );
}
