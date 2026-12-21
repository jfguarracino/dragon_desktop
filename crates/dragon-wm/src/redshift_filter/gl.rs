//! Tier 2 OpenGL ES multiplicative color-temperature & brightness post-pass and EGL interposers.

#![cfg_attr(test, allow(dead_code, unused_imports))]

use crate::redshift_filter::gl_api::{
    compile_gl_program, EGL_BUFFER_AGE_EXT, EGL_HEIGHT, EGL_TRUE, EGL_WIDTH, GL_ARRAY_BUFFER,
    GL_ARRAY_BUFFER_BINDING, GL_BLEND, GL_BLEND_DST_ALPHA, GL_BLEND_DST_RGB,
    GL_BLEND_EQUATION_ALPHA, GL_BLEND_EQUATION_RGB, GL_BLEND_SRC_ALPHA, GL_BLEND_SRC_RGB,
    GL_COLOR_WRITEMASK, GL_CURRENT_PROGRAM, GL_DST_COLOR, GL_FLOAT, GL_FRAMEBUFFER,
    GL_FRAMEBUFFER_BINDING, GL_FUNC_ADD, GL_SCISSOR_TEST, GL_TRIANGLE_STRIP, GL_VIEWPORT, GL_ZERO,
};
use crate::redshift_filter::state::{
    state_mut, EglSwapWithDamageFn, REAL_SWAP_DAMAGE_EXT, REAL_SWAP_DAMAGE_KHR,
    SW_COLOR_FILTER_ACTIVE,
};
use dragon_common::sys::resolve_next_or_lib;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr};
use std::ptr;
use std::sync::atomic::Ordering;

/// Tier 2 OpenGL ES multiplicative color-temperature post-pass executed right before buffer swap.
///
/// Multiplies the rendered backbuffer RGB channels by `(r_mult, g_mult, b_mult)` using
/// `GL_DST_COLOR, GL_ZERO` blending while preserving destination alpha and restoring all
/// modified OpenGL ES state so Weston's `gl-renderer` state cache stays 100% consistent.
unsafe fn apply_gl_color_temp_pass(dpy: *mut c_void, surface: *mut c_void) {
    if !SW_COLOR_FILTER_ACTIVE.load(Ordering::Acquire) || dpy.is_null() || surface.is_null() {
        return;
    }
    let st = state_mut();
    let (rm, gm, bm) = st.rgb_mult;
    if rm >= 0.999 && gm >= 0.999 && bm >= 0.999 {
        return;
    }
    st.gl.resolve();

    let Some(get_ctx) = st.gl.egl_get_current_context else {
        return;
    };
    let ctx = get_ctx() as usize;
    if ctx == 0 {
        return;
    }

    if st.real_egl_query_surface.is_none() {
        let p = resolve_next_or_lib(b"libEGL.so.1\0", b"eglQuerySurface\0");
        if !p.is_null() {
            st.real_egl_query_surface = Some(std::mem::transmute_copy(&p));
        }
    }
    let Some(query_surf) = st.real_egl_query_surface else {
        return;
    };
    let mut w: c_int = 0;
    let mut h: c_int = 0;
    if query_surf(dpy, surface, EGL_WIDTH, &mut w) == 0
        || query_surf(dpy, surface, EGL_HEIGHT, &mut h) == 0
        || w <= 0
        || h <= 0
    {
        return;
    }

    if !st.gl_programs.contains_key(&ctx) {
        if let Some(entry) = compile_gl_program(&st.gl) {
            st.gl_programs.insert(ctx, entry);
        } else {
            return;
        }
    }
    let Some(entry) = st.gl_programs.get(&ctx) else {
        return;
    };
    let (prog, color_loc) = (entry.program, entry.color_loc);

    let (
        Some(get_iv),
        Some(get_bv),
        Some(is_enabled),
        Some(enable),
        Some(disable),
        Some(viewport),
        Some(color_mask),
        Some(blend_func),
        Some(blend_func_sep),
        Some(blend_eq),
        Some(blend_eq_sep),
        Some(bind_fb),
        Some(bind_buf),
        Some(use_program),
        Some(uniform4f),
        Some(en_attrib),
        Some(dis_attrib),
        Some(attrib_ptr),
        Some(draw_arrays),
    ) = (
        st.gl.gl_get_integerv,
        st.gl.gl_get_booleanv,
        st.gl.gl_is_enabled,
        st.gl.gl_enable,
        st.gl.gl_disable,
        st.gl.gl_viewport,
        st.gl.gl_color_mask,
        st.gl.gl_blend_func,
        st.gl.gl_blend_func_separate,
        st.gl.gl_blend_equation,
        st.gl.gl_blend_equation_separate,
        st.gl.gl_bind_framebuffer,
        st.gl.gl_bind_buffer,
        st.gl.gl_use_program,
        st.gl.gl_uniform4f,
        st.gl.gl_enable_vertex_attrib_array,
        st.gl.gl_disable_vertex_attrib_array,
        st.gl.gl_vertex_attrib_pointer,
        st.gl.gl_draw_arrays,
    )
    else {
        return;
    };

    let mut prev_prog: c_int = 0;
    let mut prev_fb: c_int = 0;
    let mut prev_vbo: c_int = 0;
    let mut prev_vp: [c_int; 4] = [0; 4];
    let mut prev_src_rgb: c_int = 0;
    let mut prev_dst_rgb: c_int = 0;
    let mut prev_src_a: c_int = 0;
    let mut prev_dst_a: c_int = 0;
    let mut prev_eq_rgb: c_int = 0;
    let mut prev_eq_a: c_int = 0;
    let mut prev_mask: [u8; 4] = [1; 4];
    get_iv(GL_CURRENT_PROGRAM, &mut prev_prog);
    get_iv(GL_FRAMEBUFFER_BINDING, &mut prev_fb);
    get_iv(GL_ARRAY_BUFFER_BINDING, &mut prev_vbo);
    get_iv(GL_VIEWPORT, prev_vp.as_mut_ptr());
    get_iv(GL_BLEND_SRC_RGB, &mut prev_src_rgb);
    get_iv(GL_BLEND_DST_RGB, &mut prev_dst_rgb);
    get_iv(GL_BLEND_SRC_ALPHA, &mut prev_src_a);
    get_iv(GL_BLEND_DST_ALPHA, &mut prev_dst_a);
    get_iv(GL_BLEND_EQUATION_RGB, &mut prev_eq_rgb);
    get_iv(GL_BLEND_EQUATION_ALPHA, &mut prev_eq_a);
    get_bv(GL_COLOR_WRITEMASK, prev_mask.as_mut_ptr());
    let prev_blend = is_enabled(GL_BLEND) != 0;
    let prev_scissor = is_enabled(GL_SCISSOR_TEST) != 0;

    // Draw fullscreen multiplicative quad: out.rgb = dst.rgb * (rm, gm, bm), out.a untouched
    static QUAD: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];

    bind_fb(GL_FRAMEBUFFER, 0);
    bind_buf(GL_ARRAY_BUFFER, 0);
    viewport(0, 0, w, h);
    disable(GL_SCISSOR_TEST);
    color_mask(1, 1, 1, 0);
    enable(GL_BLEND);
    blend_eq(GL_FUNC_ADD);
    blend_func(GL_DST_COLOR, GL_ZERO);

    use_program(prog);
    uniform4f(color_loc, rm, gm, bm, 1.0);
    en_attrib(0);
    attrib_ptr(0, 2, GL_FLOAT, 0, 0, QUAD.as_ptr() as *const c_void);
    draw_arrays(GL_TRIANGLE_STRIP, 0, 4);
    dis_attrib(0);

    use_program(prev_prog as c_uint);
    bind_buf(GL_ARRAY_BUFFER, prev_vbo as c_uint);
    bind_fb(GL_FRAMEBUFFER, prev_fb as c_uint);
    viewport(prev_vp[0], prev_vp[1], prev_vp[2], prev_vp[3]);
    color_mask(prev_mask[0], prev_mask[1], prev_mask[2], prev_mask[3]);
    blend_eq_sep(prev_eq_rgb as c_uint, prev_eq_a as c_uint);
    blend_func_sep(
        prev_src_rgb as c_uint,
        prev_dst_rgb as c_uint,
        prev_src_a as c_uint,
        prev_dst_a as c_uint,
    );
    if prev_blend {
        enable(GL_BLEND);
    } else {
        disable(GL_BLEND);
    }
    if prev_scissor {
        enable(GL_SCISSOR_TEST);
    } else {
        disable(GL_SCISSOR_TEST);
    }
}

#[cfg(not(test))]
unsafe extern "C" fn wrapped_egl_swap_buffers_with_damage_khr(
    dpy: *mut c_void,
    surface: *mut c_void,
    rects: *const c_int,
    n_rects: c_int,
) -> c_uint {
    if SW_COLOR_FILTER_ACTIVE.load(Ordering::Acquire) {
        apply_gl_color_temp_pass(dpy, surface);
    }
    let real_ptr = REAL_SWAP_DAMAGE_KHR.load(Ordering::Acquire);
    if real_ptr != 0 {
        let f: EglSwapWithDamageFn = std::mem::transmute(real_ptr);
        return f(dpy, surface, rects, n_rects);
    }
    0
}

#[cfg(not(test))]
unsafe extern "C" fn wrapped_egl_swap_buffers_with_damage_ext(
    dpy: *mut c_void,
    surface: *mut c_void,
    rects: *const c_int,
    n_rects: c_int,
) -> c_uint {
    if SW_COLOR_FILTER_ACTIVE.load(Ordering::Acquire) {
        apply_gl_color_temp_pass(dpy, surface);
    }
    let real_ptr = REAL_SWAP_DAMAGE_EXT.load(Ordering::Acquire);
    if real_ptr != 0 {
        let f: EglSwapWithDamageFn = std::mem::transmute(real_ptr);
        return f(dpy, surface, rects, n_rects);
    }
    0
}

#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn eglQuerySurface(
    dpy: *mut c_void,
    surface: *mut c_void,
    attribute: c_int,
    value: *mut c_int,
) -> c_uint {
    if attribute == EGL_BUFFER_AGE_EXT
        && SW_COLOR_FILTER_ACTIVE.load(Ordering::Acquire)
        && !value.is_null()
    {
        *value = 0;
        return EGL_TRUE;
    }
    let st = state_mut();
    if st.real_egl_query_surface.is_none() {
        let p = resolve_next_or_lib(b"libEGL.so.1\0", b"eglQuerySurface\0");
        if !p.is_null() {
            st.real_egl_query_surface = Some(std::mem::transmute_copy(&p));
        }
    }
    if let Some(real_fn) = st.real_egl_query_surface {
        real_fn(dpy, surface, attribute, value)
    } else {
        0
    }
}

#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn eglSwapBuffers(dpy: *mut c_void, surface: *mut c_void) -> c_uint {
    if SW_COLOR_FILTER_ACTIVE.load(Ordering::Acquire) {
        apply_gl_color_temp_pass(dpy, surface);
    }
    let st = state_mut();
    if st.real_egl_swap_buffers.is_none() {
        let p = resolve_next_or_lib(b"libEGL.so.1\0", b"eglSwapBuffers\0");
        if !p.is_null() {
            st.real_egl_swap_buffers = Some(std::mem::transmute_copy(&p));
        }
    }
    if let Some(real_fn) = st.real_egl_swap_buffers {
        real_fn(dpy, surface)
    } else {
        0
    }
}

#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn eglGetProcAddress(procname: *const c_char) -> *mut c_void {
    let st = state_mut();
    if st.real_egl_get_proc_address.is_none() {
        let p = resolve_next_or_lib(b"libEGL.so.1\0", b"eglGetProcAddress\0");
        if !p.is_null() {
            st.real_egl_get_proc_address = Some(std::mem::transmute_copy(&p));
        }
    }
    let Some(real_fn) = st.real_egl_get_proc_address else {
        return ptr::null_mut();
    };
    let ret = real_fn(procname);
    if !ret.is_null() && !procname.is_null() {
        if let Ok(name) = CStr::from_ptr(procname).to_str() {
            match name {
                "eglSwapBuffersWithDamageKHR" => {
                    REAL_SWAP_DAMAGE_KHR.store(ret as usize, Ordering::Release);
                    return wrapped_egl_swap_buffers_with_damage_khr as *const () as *mut c_void;
                }
                "eglSwapBuffersWithDamageEXT" => {
                    REAL_SWAP_DAMAGE_EXT.store(ret as usize, Ordering::Release);
                    return wrapped_egl_swap_buffers_with_damage_ext as *const () as *mut c_void;
                }
                _ => {}
            }
        }
    }
    ret
}
