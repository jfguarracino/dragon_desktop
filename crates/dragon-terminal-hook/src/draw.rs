//! Shared Cairo drawing primitives and coordinate transforms for terminal frame/menu repaints.

use dragon_common::cairo::{
    CairoApi, CairoMatrix, CairoTextExtents, CAIRO_FILL_RULE_EVEN_ODD, CAIRO_FONT_SLANT_NORMAL,
    CAIRO_LINE_CAP_ROUND, CAIRO_LINE_JOIN_ROUND, CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER,
    CAIRO_OPERATOR_SOURCE, CAIRO_STATUS_SUCCESS,
};
use dragon_common::config::Rgb;
use std::ffi::{c_int, c_void, CString};

/// Lightweight drawing wrapper unpacking the core Cairo 1.0 drawing calls once per repaint pass.
pub(crate) struct Canvas<'a> {
    pub(crate) api: &'a CairoApi,
    cr: *mut c_void,
    save: unsafe extern "C" fn(*mut c_void),
    restore: unsafe extern "C" fn(*mut c_void),
    new_path: unsafe extern "C" fn(*mut c_void),
    clip: unsafe extern "C" fn(*mut c_void),
    set_operator: unsafe extern "C" fn(*mut c_void, c_int),
    set_fill_rule: unsafe extern "C" fn(*mut c_void, c_int),
    rectangle: unsafe extern "C" fn(*mut c_void, f64, f64, f64, f64),
    set_source_rgba: unsafe extern "C" fn(*mut c_void, f64, f64, f64, f64),
    fill: unsafe extern "C" fn(*mut c_void),
    stroke: unsafe extern "C" fn(*mut c_void),
    set_line_width: unsafe extern "C" fn(*mut c_void, f64),
    move_to: unsafe extern "C" fn(*mut c_void, f64, f64),
    line_to: unsafe extern "C" fn(*mut c_void, f64, f64),
}

impl<'a> Canvas<'a> {
    pub(crate) fn new(api: &'a CairoApi, cr: *mut c_void) -> Option<Self> {
        Some(Self {
            api,
            cr,
            save: api.save?,
            restore: api.restore?,
            new_path: api.new_path?,
            clip: api.clip?,
            set_operator: api.set_operator?,
            set_fill_rule: api.set_fill_rule?,
            rectangle: api.rectangle?,
            set_source_rgba: api.set_source_rgba?,
            fill: api.fill?,
            stroke: api.stroke?,
            set_line_width: api.set_line_width?,
            move_to: api.move_to?,
            line_to: api.line_to?,
        })
    }

    pub(crate) unsafe fn save(&self) { (self.save)(self.cr); }
    pub(crate) unsafe fn restore(&self) { (self.restore)(self.cr); }
    pub(crate) unsafe fn new_path(&self) { (self.new_path)(self.cr); }
    pub(crate) unsafe fn clip(&self) { (self.clip)(self.cr); }
    pub(crate) unsafe fn set_op(&self, op: c_int) { (self.set_operator)(self.cr, op); }
    pub(crate) unsafe fn set_fill_rule(&self, rule: c_int) { (self.set_fill_rule)(self.cr, rule); }
    pub(crate) unsafe fn rect(&self, x: f64, y: f64, w: f64, h: f64) { (self.rectangle)(self.cr, x, y, w, h); }
    pub(crate) unsafe fn fill(&self) { (self.fill)(self.cr); }
    pub(crate) unsafe fn stroke(&self) { (self.stroke)(self.cr); }
    pub(crate) unsafe fn set_line_width(&self, w: f64) { (self.set_line_width)(self.cr, w); }
    pub(crate) unsafe fn move_to(&self, x: f64, y: f64) { (self.move_to)(self.cr, x, y); }
    pub(crate) unsafe fn line_to(&self, x: f64, y: f64) { (self.line_to)(self.cr, x, y); }

    pub(crate) unsafe fn rounded_rect(&self, x: f64, y: f64, w: f64, h: f64, rad: f64) {
        self.api.rounded_rect_path(self.cr, x, y, w, h, rad);
    }

    pub(crate) unsafe fn set_rgba(&self, color: Rgb, alpha: f64) {
        (self.set_source_rgba)(self.cr, color.r, color.g, color.b, alpha);
    }

    pub(crate) unsafe fn set_round_caps(&self) {
        if let (Some(lcap), Some(ljoin)) = (self.api.set_line_cap, self.api.set_line_join) {
            lcap(self.cr, CAIRO_LINE_CAP_ROUND);
            ljoin(self.cr, CAIRO_LINE_JOIN_ROUND);
        }
    }

    pub(crate) unsafe fn stroke_rounded_border(
        &self,
        bounds: (f64, f64, f64, f64),
        rad: f64,
        color: Rgb,
        alpha: f64,
    ) {
        let (x, y, w, h) = bounds;
        self.new_path();
        self.rounded_rect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, rad);
        self.set_rgba(color, alpha);
        self.set_line_width(1.0);
        self.stroke();
    }

    /// Appends a counter-clockwise client cutout path (used with `EVEN_ODD` to punch out the interior).
    pub(crate) unsafe fn draw_client_cutout_reverse(
        &self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        bottom_rad: f64,
    ) {
        let (Some(nsub), Some(close)) = (self.api.new_sub_path, self.api.close_path) else {
            return;
        };
        if bottom_rad <= 0.5 {
            nsub(self.cr);
            self.move_to(x, y);
            self.line_to(x, y + h);
            self.line_to(x + w, y + h);
            self.line_to(x + w, y);
            close(self.cr);
            return;
        }
        let r = bottom_rad.min(w * 0.5).min(h * 0.5);
        let deg = std::f64::consts::PI / 180.0;
        nsub(self.cr);
        self.move_to(x, y);
        self.line_to(x, y + h - r);
        if let Some(arcn) = self.api.arc_negative {
            arcn(self.cr, x + r, y + h - r, r, 180.0 * deg, 90.0 * deg);
        } else {
            self.line_to(x + r, y + h);
        }
        self.line_to(x + w - r, y + h);
        if let Some(arcn) = self.api.arc_negative {
            arcn(self.cr, x + w - r, y + h - r, r, 90.0 * deg, 0.0);
        } else {
            self.line_to(x + w, y + h - r);
        }
        self.line_to(x + w, y);
        close(self.cr);
    }

    /// Clears the outer shadow margin outside the rounded window silhouette and paints a soft drop shadow.
    pub(crate) unsafe fn paint_12px_window_shadow(
        &self,
        surf_size: (i32, i32),
        bounds: (f64, f64, f64, f64),
        rad: f64,
    ) {
        let (surf_w, surf_h) = surf_size;
        let (fx, fy, fw, fh) = bounds;
        if rad <= 1.0 || surf_w <= 0 || surf_h <= 0 {
            return;
        }

        self.save();
        self.set_op(CAIRO_OPERATOR_CLEAR);
        self.set_fill_rule(CAIRO_FILL_RULE_EVEN_ODD);
        self.new_path();
        self.rect(0.0, 0.0, surf_w as f64, surf_h as f64);
        self.rounded_rect(fx, fy, fw, fh, rad);
        self.fill();
        self.restore();

        self.save();
        self.set_fill_rule(CAIRO_FILL_RULE_EVEN_ODD);
        self.new_path();
        self.rect(0.0, 0.0, surf_w as f64, surf_h as f64);
        self.rounded_rect(fx, fy, fw, fh, rad);
        self.clip();

        self.set_op(CAIRO_OPERATOR_OVER);
        for s in (1..=8).rev() {
            let d = (s as f64) * 1.4;
            let a = 0.014 * ((9 - s) as f64) * 0.42;
            self.new_path();
            self.rounded_rect(fx - d, fy - d * 0.65 + 2.0, fw + 2.0 * d, fh + 2.0 * d, rad + d);
            (self.set_source_rgba)(self.cr, 0.0, 0.0, 0.0, a);
            self.fill();
        }
        self.restore();
    }

    pub(crate) unsafe fn select_bes_font(&self, weight: c_int, size: f64) -> bool {
        let (Some(sel_font), Some(font_sz)) = (self.api.select_font_face, self.api.set_font_size)
        else {
            return false;
        };
        sel_font(self.cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, weight);
        font_sz(self.cr, size);
        true
    }

    pub(crate) unsafe fn text_width(&self, text: &CString) -> Option<f64> {
        let ext_fn = self.api.text_extents?;
        let mut ext = CairoTextExtents::default();
        ext_fn(self.cr, text.as_ptr(), &mut ext);
        Some(ext.width)
    }

    pub(crate) unsafe fn show_text(&self, text: &CString) {
        if let Some(show_txt) = self.api.show_text {
            show_txt(self.cr, text.as_ptr());
        }
    }
}

/// Fills the current Cairo clip region solidly with `color` using `CAIRO_OPERATOR_SOURCE`.
/// Returns the rounded clip width when a non-empty clip was filled.
pub(crate) unsafe fn fill_clip_rect_opaque(
    api: &CairoApi,
    cr: *mut c_void,
    color: Rgb,
) -> Option<i32> {
    let (clip_ext, save, new_path, rect, set_op, rgba, real_fill, restore) = (
        api.clip_extents?,
        api.save?,
        api.new_path?,
        api.rectangle?,
        api.set_operator?,
        api.set_source_rgba?,
        api.fill?,
        api.restore?,
    );
    let (mut x1, mut y1, mut x2, mut y2) = (0.0, 0.0, 0.0, 0.0);
    clip_ext(cr, &mut x1, &mut y1, &mut x2, &mut y2);
    if x2 <= x1 || y2 <= y1 {
        return None;
    }
    save(cr);
    new_path(cr);
    rect(cr, x1, y1, x2 - x1, y2 - y1);
    set_op(cr, CAIRO_OPERATOR_SOURCE);
    rgba(cr, color.r, color.g, color.b, 1.0);
    real_fill(cr);
    restore(cr);
    Some((x2 - x1).round() as i32)
}

/// Checks `cairo_surface_status(target) == CAIRO_STATUS_SUCCESS`.
pub(crate) unsafe fn surface_is_ok(api: &CairoApi, target: *mut c_void) -> bool {
    api.surface_status
        .is_some_and(|status_fn| status_fn(target) == CAIRO_STATUS_SUCCESS)
}

/// Opens a temporary overlay `cairo_t*` on `target`, invokes `draw`, destroys it, and flushes `target`.
pub(crate) unsafe fn with_surface_canvas(
    api: &CairoApi,
    target: *mut c_void,
    draw: impl FnOnce(&Canvas<'_>),
) {
    if target.is_null() {
        return;
    }
    let (Some(c_create), Some(c_destroy)) = (api.create, api.destroy) else {
        return;
    };
    let fc = c_create(target);
    if fc.is_null() {
        return;
    }
    if let Some(canvas) = Canvas::new(api, fc) {
        draw(&canvas);
    }
    c_destroy(fc);
    if let Some(flush) = api.surface_flush {
        flush(target);
    }
}

unsafe fn current_matrix(api: &CairoApi, cr: *mut c_void) -> Option<CairoMatrix> {
    let get_m = api.get_matrix?;
    let mut m = CairoMatrix::default();
    get_m(cr, &mut m);
    Some(m)
}

pub(crate) unsafe fn to_device_xy(api: &CairoApi, cr: *mut c_void, x: f64, y: f64) -> (f64, f64) {
    match current_matrix(api, cr) {
        Some(m) => (m.xx * x + m.xy * y + m.x0, m.yx * x + m.yy * y + m.y0),
        None => (x, y),
    }
}

pub(crate) unsafe fn to_device_rect(
    api: &CairoApi,
    cr: *mut c_void,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> (f64, f64, f64, f64) {
    match current_matrix(api, cr) {
        Some(m) => (
            m.xx * x + m.xy * y + m.x0,
            m.yx * x + m.yy * y + m.y0,
            (m.xx * w).abs(),
            (m.yy * h).abs(),
        ),
        None => (x, y, w, h),
    }
}
