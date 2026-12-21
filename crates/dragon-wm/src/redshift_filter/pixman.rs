//! Tier 3 Pixman scanout RGB LUT pass and `libpixman-1` `LD_PRELOAD` interposers.

#![cfg_attr(test, allow(dead_code, unused_imports))]

use crate::abi::{
    WlList, OFF_COMPOSITOR_OUTPUT_LIST, OFF_COMPOSITOR_RENDERER, OFF_OUTPUT_LINK,
    OFF_OUTPUT_RENDERER_STATE, OFF_PIXMAN_OUT_HWBUF, OFF_PIXMAN_OUT_SHADOW, OFF_RENDERER_TYPE,
    WESTON_RENDERER_PIXMAN,
};
use crate::redshift_filter::state::{state_mut, FilterState, SW_COLOR_FILTER_ACTIVE};
use dragon_common::sys::resolve_next_or_lib;
use std::ffi::{c_int, c_void};
use std::ptr;
use std::sync::atomic::Ordering;

const PIXMAN_OP_SRC: c_int = 1;

unsafe fn ensure_pixman_helpers(st: &mut FilterState) {
    macro_rules! res_pix {
        ($field:ident, $sym:literal) => {
            if st.$field.is_none() {
                let p = resolve_next_or_lib(b"libpixman-1.so.0\0", $sym);
                if !p.is_null() {
                    st.$field = Some(std::mem::transmute_copy(&p));
                }
            }
        };
    }
    res_pix!(pixman_region_rects, b"pixman_region32_rectangles\0");
    res_pix!(pixman_get_data, b"pixman_image_get_data\0");
    res_pix!(pixman_get_stride, b"pixman_image_get_stride\0");
    res_pix!(pixman_get_width, b"pixman_image_get_width\0");
    res_pix!(pixman_get_height, b"pixman_image_get_height\0");
    res_pix!(pixman_get_format, b"pixman_image_get_format\0");
}

unsafe fn is_pixman_renderer(compositor: usize) -> bool {
    if compositor == 0 {
        return false;
    }
    let renderer = ptr::read_unaligned((compositor + OFF_COMPOSITOR_RENDERER) as *const usize);
    if renderer == 0 {
        return false;
    }
    let rtype = ptr::read_unaligned((renderer + OFF_RENDERER_TYPE) as *const u32);
    rtype == WESTON_RENDERER_PIXMAN
}

unsafe fn is_output_pixman_hw_buffer(compositor: usize, img: *mut c_void) -> bool {
    if img.is_null() || !is_pixman_renderer(compositor) {
        return false;
    }
    let head = (compositor + OFF_COMPOSITOR_OUTPUT_LIST) as *const WlList;
    let mut link = (*head).next;
    let mut guard = 0usize;
    while !link.is_null() && !ptr::eq(link, head) && guard < 32 {
        let output = (link as usize - OFF_OUTPUT_LINK) as *const u8;
        let po = ptr::read_unaligned(output.add(OFF_OUTPUT_RENDERER_STATE) as *const *const u8);
        if !po.is_null() {
            let hw = ptr::read_unaligned(po.add(OFF_PIXMAN_OUT_HWBUF) as *const *mut c_void);
            if hw == img {
                return true;
            }
        }
        link = (*link).next;
        guard += 1;
    }
    false
}

unsafe fn is_pixman_shadow_to_hw_copy(
    compositor: usize,
    src: *mut c_void,
    dest: *mut c_void,
) -> bool {
    if src.is_null() || dest.is_null() || !is_pixman_renderer(compositor) {
        return false;
    }
    let head = (compositor + OFF_COMPOSITOR_OUTPUT_LIST) as *const WlList;
    let mut link = (*head).next;
    let mut guard = 0usize;
    while !link.is_null() && !ptr::eq(link, head) && guard < 32 {
        let output = (link as usize - OFF_OUTPUT_LINK) as *const u8;
        let po = ptr::read_unaligned(output.add(OFF_OUTPUT_RENDERER_STATE) as *const *const u8);
        if !po.is_null() {
            let shadow = ptr::read_unaligned(po.add(OFF_PIXMAN_OUT_SHADOW) as *const *mut c_void);
            let hw = ptr::read_unaligned(po.add(OFF_PIXMAN_OUT_HWBUF) as *const *mut c_void);
            if shadow == src && hw == dest {
                return true;
            }
        }
        link = (*link).next;
        guard += 1;
    }
    false
}

#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn pixman_image_set_clip_region32(
    image: *mut c_void,
    region: *mut c_void,
) -> c_int {
    let st = state_mut();
    if st.real_pixman_set_clip.is_none() {
        let p = resolve_next_or_lib(b"libpixman-1.so.0\0", b"pixman_image_set_clip_region32\0");
        if !p.is_null() {
            st.real_pixman_set_clip = Some(std::mem::transmute_copy(&p));
        }
    }
    let rc = if let Some(real_fn) = st.real_pixman_set_clip {
        real_fn(image, region)
    } else {
        0
    };

    if !SW_COLOR_FILTER_ACTIVE.load(Ordering::Acquire) {
        return rc;
    }
    if is_output_pixman_hw_buffer(st.compositor, image) {
        if region.is_null() {
            st.hwbuf_clips.remove(&(image as usize));
        } else {
            ensure_pixman_helpers(st);
            if let Some(get_rects) = st.pixman_region_rects {
                let mut n: c_int = 0;
                let boxes = get_rects(region, &mut n);
                if !boxes.is_null() && n > 0 {
                    let slice = std::slice::from_raw_parts(boxes, n as usize);
                    st.hwbuf_clips.insert(image as usize, slice.to_vec());
                } else {
                    st.hwbuf_clips.remove(&(image as usize));
                }
            }
        }
    }
    rc
}

#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn pixman_image_composite32(
    op: c_int,
    src: *mut c_void,
    mask: *mut c_void,
    dest: *mut c_void,
    src_x: i32,
    src_y: i32,
    mask_x: i32,
    mask_y: i32,
    dest_x: i32,
    dest_y: i32,
    width: i32,
    height: i32,
) {
    let st = state_mut();
    if st.real_pixman_composite32.is_none() {
        let p = resolve_next_or_lib(b"libpixman-1.so.0\0", b"pixman_image_composite32\0");
        if !p.is_null() {
            st.real_pixman_composite32 = Some(std::mem::transmute_copy(&p));
        }
    }
    if let Some(real_fn) = st.real_pixman_composite32 {
        real_fn(
            op, src, mask, dest, src_x, src_y, mask_x, mask_y, dest_x, dest_y, width, height,
        );
    }

    if !SW_COLOR_FILTER_ACTIVE.load(Ordering::Acquire)
        || op != PIXMAN_OP_SRC
        || !mask.is_null()
        || st.lut8.is_identity()
    {
        return;
    }

    if !is_pixman_shadow_to_hw_copy(st.compositor, src, dest) {
        return;
    }

    ensure_pixman_helpers(st);
    let (Some(get_data), Some(get_stride), Some(get_w), Some(get_h), Some(get_fmt)) = (
        st.pixman_get_data,
        st.pixman_get_stride,
        st.pixman_get_width,
        st.pixman_get_height,
        st.pixman_get_format,
    ) else {
        return;
    };

    let data = get_data(dest) as *mut u8;
    let stride = get_stride(dest);
    let img_w = get_w(dest);
    let img_h = get_h(dest);
    let fmt = get_fmt(dest);
    if data.is_null() || stride <= 0 || img_w <= 0 || img_h <= 0 {
        return;
    }

    let lut = st.lut8;
    if let Some(rects) = st.hwbuf_clips.get(&(dest as usize)) {
        for r in rects {
            lut.apply_to_pixman_rect(data, stride as usize, img_w, img_h, fmt, r.x1, r.y1, r.x2, r.y2);
        }
    } else {
        lut.apply_to_pixman_rect(
            data,
            stride as usize,
            img_w,
            img_h,
            fmt,
            dest_x,
            dest_y,
            dest_x.saturating_add(width),
            dest_y.saturating_add(height),
        );
    }
}
