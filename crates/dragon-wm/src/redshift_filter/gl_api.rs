//! EGL/GLES2 constants, dynamic function-pointer table (`GlApi`), and multiplicative shader compiler.

#![cfg_attr(test, allow(dead_code, unused_imports))]

use crate::redshift_filter::state::{EglGetCurrentContextFn, GlProgramEntry};
use dragon_common::sys::resolve_next_or_lib;
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::ptr;

pub(super) const EGL_TRUE: c_uint = 1;
pub(super) const EGL_HEIGHT: c_int = 0x3056;
pub(super) const EGL_WIDTH: c_int = 0x3057;
pub(super) const EGL_BUFFER_AGE_EXT: c_int = 0x313d;

pub(super) const GL_ZERO: c_uint = 0;
pub(super) const GL_TRIANGLE_STRIP: c_uint = 0x0005;
pub(super) const GL_DST_COLOR: c_uint = 0x0306;
pub(super) const GL_VIEWPORT: c_uint = 0x0BA2;
pub(super) const GL_BLEND: c_uint = 0x0BE2;
pub(super) const GL_SCISSOR_TEST: c_uint = 0x0C11;
pub(super) const GL_COLOR_WRITEMASK: c_uint = 0x0C23;
pub(super) const GL_FLOAT: c_uint = 0x1406;
pub(super) const GL_FUNC_ADD: c_uint = 0x8006;
pub(super) const GL_BLEND_EQUATION_RGB: c_uint = 0x8009;
pub(super) const GL_BLEND_DST_RGB: c_uint = 0x80C8;
pub(super) const GL_BLEND_SRC_RGB: c_uint = 0x80C9;
pub(super) const GL_BLEND_DST_ALPHA: c_uint = 0x80CA;
pub(super) const GL_BLEND_SRC_ALPHA: c_uint = 0x80CB;
pub(super) const GL_BLEND_EQUATION_ALPHA: c_uint = 0x883D;
pub(super) const GL_ARRAY_BUFFER: c_uint = 0x8892;
pub(super) const GL_ARRAY_BUFFER_BINDING: c_uint = 0x8894;
const GL_FRAGMENT_SHADER: c_uint = 0x8B30;
const GL_VERTEX_SHADER: c_uint = 0x8B31;
const GL_COMPILE_STATUS: c_uint = 0x8B81;
const GL_LINK_STATUS: c_uint = 0x8B82;
pub(super) const GL_CURRENT_PROGRAM: c_uint = 0x8B8D;
pub(super) const GL_FRAMEBUFFER: c_uint = 0x8D40;
pub(super) const GL_FRAMEBUFFER_BINDING: c_uint = 0x8CA6;

pub(super) struct GlApi {
    resolved: bool,
    pub(super) egl_get_current_context: Option<EglGetCurrentContextFn>,
    pub(super) gl_get_integerv: Option<unsafe extern "C" fn(c_uint, *mut c_int)>,
    pub(super) gl_get_booleanv: Option<unsafe extern "C" fn(c_uint, *mut u8)>,
    pub(super) gl_is_enabled: Option<unsafe extern "C" fn(c_uint) -> u8>,
    pub(super) gl_enable: Option<unsafe extern "C" fn(c_uint)>,
    pub(super) gl_disable: Option<unsafe extern "C" fn(c_uint)>,
    pub(super) gl_viewport: Option<unsafe extern "C" fn(c_int, c_int, c_int, c_int)>,
    pub(super) gl_color_mask: Option<unsafe extern "C" fn(u8, u8, u8, u8)>,
    pub(super) gl_blend_func: Option<unsafe extern "C" fn(c_uint, c_uint)>,
    pub(super) gl_blend_func_separate:
        Option<unsafe extern "C" fn(c_uint, c_uint, c_uint, c_uint)>,
    pub(super) gl_blend_equation: Option<unsafe extern "C" fn(c_uint)>,
    pub(super) gl_blend_equation_separate: Option<unsafe extern "C" fn(c_uint, c_uint)>,
    pub(super) gl_bind_framebuffer: Option<unsafe extern "C" fn(c_uint, c_uint)>,
    pub(super) gl_bind_buffer: Option<unsafe extern "C" fn(c_uint, c_uint)>,
    gl_create_shader: Option<unsafe extern "C" fn(c_uint) -> c_uint>,
    gl_shader_source:
        Option<unsafe extern "C" fn(c_uint, c_int, *const *const c_char, *const c_int)>,
    gl_compile_shader: Option<unsafe extern "C" fn(c_uint)>,
    gl_get_shaderiv: Option<unsafe extern "C" fn(c_uint, c_uint, *mut c_int)>,
    gl_delete_shader: Option<unsafe extern "C" fn(c_uint)>,
    gl_create_program: Option<unsafe extern "C" fn() -> c_uint>,
    gl_attach_shader: Option<unsafe extern "C" fn(c_uint, c_uint)>,
    gl_bind_attrib_location: Option<unsafe extern "C" fn(c_uint, c_uint, *const c_char)>,
    gl_link_program: Option<unsafe extern "C" fn(c_uint)>,
    gl_get_programiv: Option<unsafe extern "C" fn(c_uint, c_uint, *mut c_int)>,
    gl_delete_program: Option<unsafe extern "C" fn(c_uint)>,
    pub(super) gl_use_program: Option<unsafe extern "C" fn(c_uint)>,
    gl_get_uniform_location: Option<unsafe extern "C" fn(c_uint, *const c_char) -> c_int>,
    pub(super) gl_uniform4f: Option<unsafe extern "C" fn(c_int, f32, f32, f32, f32)>,
    pub(super) gl_enable_vertex_attrib_array: Option<unsafe extern "C" fn(c_uint)>,
    pub(super) gl_disable_vertex_attrib_array: Option<unsafe extern "C" fn(c_uint)>,
    pub(super) gl_vertex_attrib_pointer:
        Option<unsafe extern "C" fn(c_uint, c_int, c_uint, u8, c_int, *const c_void)>,
    pub(super) gl_draw_arrays: Option<unsafe extern "C" fn(c_uint, c_int, c_int)>,
}

impl GlApi {
    pub(super) const fn empty() -> Self {
        Self {
            resolved: false,
            egl_get_current_context: None,
            gl_get_integerv: None,
            gl_get_booleanv: None,
            gl_is_enabled: None,
            gl_enable: None,
            gl_disable: None,
            gl_viewport: None,
            gl_color_mask: None,
            gl_blend_func: None,
            gl_blend_func_separate: None,
            gl_blend_equation: None,
            gl_blend_equation_separate: None,
            gl_bind_framebuffer: None,
            gl_bind_buffer: None,
            gl_create_shader: None,
            gl_shader_source: None,
            gl_compile_shader: None,
            gl_get_shaderiv: None,
            gl_delete_shader: None,
            gl_create_program: None,
            gl_attach_shader: None,
            gl_bind_attrib_location: None,
            gl_link_program: None,
            gl_get_programiv: None,
            gl_delete_program: None,
            gl_use_program: None,
            gl_get_uniform_location: None,
            gl_uniform4f: None,
            gl_enable_vertex_attrib_array: None,
            gl_disable_vertex_attrib_array: None,
            gl_vertex_attrib_pointer: None,
            gl_draw_arrays: None,
        }
    }

    pub(super) unsafe fn resolve(&mut self) {
        if self.resolved {
            return;
        }
        self.resolved = true;
        let egl_ctx = resolve_next_or_lib(b"libEGL.so.1\0", b"eglGetCurrentContext\0");
        if !egl_ctx.is_null() {
            self.egl_get_current_context = Some(std::mem::transmute_copy(&egl_ctx));
        }
        macro_rules! res_gl {
            ($field:ident, $sym:literal) => {
                let p = resolve_next_or_lib(b"libGLESv2.so.2\0", $sym);
                if !p.is_null() {
                    self.$field = Some(std::mem::transmute_copy(&p));
                }
            };
        }
        res_gl!(gl_get_integerv, b"glGetIntegerv\0");
        res_gl!(gl_get_booleanv, b"glGetBooleanv\0");
        res_gl!(gl_is_enabled, b"glIsEnabled\0");
        res_gl!(gl_enable, b"glEnable\0");
        res_gl!(gl_disable, b"glDisable\0");
        res_gl!(gl_viewport, b"glViewport\0");
        res_gl!(gl_color_mask, b"glColorMask\0");
        res_gl!(gl_blend_func, b"glBlendFunc\0");
        res_gl!(gl_blend_func_separate, b"glBlendFuncSeparate\0");
        res_gl!(gl_blend_equation, b"glBlendEquation\0");
        res_gl!(gl_blend_equation_separate, b"glBlendEquationSeparate\0");
        res_gl!(gl_bind_framebuffer, b"glBindFramebuffer\0");
        res_gl!(gl_bind_buffer, b"glBindBuffer\0");
        res_gl!(gl_create_shader, b"glCreateShader\0");
        res_gl!(gl_shader_source, b"glShaderSource\0");
        res_gl!(gl_compile_shader, b"glCompileShader\0");
        res_gl!(gl_get_shaderiv, b"glGetShaderiv\0");
        res_gl!(gl_delete_shader, b"glDeleteShader\0");
        res_gl!(gl_create_program, b"glCreateProgram\0");
        res_gl!(gl_attach_shader, b"glAttachShader\0");
        res_gl!(gl_bind_attrib_location, b"glBindAttribLocation\0");
        res_gl!(gl_link_program, b"glLinkProgram\0");
        res_gl!(gl_get_programiv, b"glGetProgramiv\0");
        res_gl!(gl_delete_program, b"glDeleteProgram\0");
        res_gl!(gl_use_program, b"glUseProgram\0");
        res_gl!(gl_get_uniform_location, b"glGetUniformLocation\0");
        res_gl!(gl_uniform4f, b"glUniform4f\0");
        res_gl!(gl_enable_vertex_attrib_array, b"glEnableVertexAttribArray\0");
        res_gl!(gl_disable_vertex_attrib_array, b"glDisableVertexAttribArray\0");
        res_gl!(gl_vertex_attrib_pointer, b"glVertexAttribPointer\0");
        res_gl!(gl_draw_arrays, b"glDrawArrays\0");
    }
}

pub(super) unsafe fn compile_gl_program(gl: &GlApi) -> Option<GlProgramEntry> {
    let create_shader = gl.gl_create_shader?;
    let shader_source = gl.gl_shader_source?;
    let compile_shader = gl.gl_compile_shader?;
    let get_shaderiv = gl.gl_get_shaderiv?;
    let delete_shader = gl.gl_delete_shader?;
    let create_program = gl.gl_create_program?;
    let attach_shader = gl.gl_attach_shader?;
    let bind_attrib = gl.gl_bind_attrib_location?;
    let link_program = gl.gl_link_program?;
    let get_programiv = gl.gl_get_programiv?;
    let delete_program = gl.gl_delete_program?;
    let get_uniform = gl.gl_get_uniform_location?;

    let vs_src = b"attribute vec2 a_pos;\nvoid main() { gl_Position = vec4(a_pos, 0.0, 1.0); }\n\0";
    let fs_src =
        b"precision mediump float;\nuniform vec4 u_mult;\nvoid main() { gl_FragColor = u_mult; }\n\0";

    let vs = create_shader(GL_VERTEX_SHADER);
    if vs == 0 {
        return None;
    }
    let vs_ptr = vs_src.as_ptr() as *const c_char;
    shader_source(vs, 1, &vs_ptr, ptr::null());
    compile_shader(vs);
    let mut ok: c_int = 0;
    get_shaderiv(vs, GL_COMPILE_STATUS, &mut ok);
    if ok == 0 {
        delete_shader(vs);
        return None;
    }

    let fs = create_shader(GL_FRAGMENT_SHADER);
    if fs == 0 {
        delete_shader(vs);
        return None;
    }
    let fs_ptr = fs_src.as_ptr() as *const c_char;
    shader_source(fs, 1, &fs_ptr, ptr::null());
    compile_shader(fs);
    ok = 0;
    get_shaderiv(fs, GL_COMPILE_STATUS, &mut ok);
    if ok == 0 {
        delete_shader(vs);
        delete_shader(fs);
        return None;
    }

    let prog = create_program();
    if prog == 0 {
        delete_shader(vs);
        delete_shader(fs);
        return None;
    }
    attach_shader(prog, vs);
    attach_shader(prog, fs);
    bind_attrib(prog, 0, c"a_pos".as_ptr());
    link_program(prog);
    delete_shader(vs);
    delete_shader(fs);

    ok = 0;
    get_programiv(prog, GL_LINK_STATUS, &mut ok);
    if ok == 0 {
        delete_program(prog);
        return None;
    }

    let color_loc = get_uniform(prog, c"u_mult".as_ptr());
    if color_loc < 0 {
        delete_program(prog);
        return None;
    }

    Some(GlProgramEntry {
        program: prog,
        color_loc,
    })
}
