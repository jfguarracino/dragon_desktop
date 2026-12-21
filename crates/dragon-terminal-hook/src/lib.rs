//! Pure-Rust Dragon Terminal Aesthetics & Frame Decorator (`libdragon_terminal_hook.so`).
//!
//! Runtime `LD_PRELOAD` Cairo/Pango interceptor for `weston-terminal`, enforcing
//! active Dragon theme colors, 100% solid opaque terminal interior, continuous `12px`
//! rounded outer silhouette, unified headerbar, and minimalist ghost window controls.

mod cairo_hooks;
mod draw;
mod frame;
mod menu;
mod palette;
mod state;
#[cfg(test)]
mod tests;

pub use cairo_hooks::{
    cairo_create, cairo_destroy, cairo_fill, cairo_move_to, cairo_paint, cairo_rectangle,
    cairo_select_font_face, cairo_set_line_width, cairo_set_operator, cairo_set_source_rgb,
    cairo_set_source_rgba, cairo_show_text, pango_layout_set_text,
};
pub use frame::{compute_frame_layout, sort_buttons_lr};
pub use palette::{control_colors, terminal_menu_palette, TermMenuPalette};
pub use state::{FrameLayout, WestonBtnRect};

use dragon_common::sys::unsetenv;

extern "C" fn init_terminal_theme() {
    unsafe {
        unsetenv(c"LD_PRELOAD".as_ptr());
        let st = state::hook_state();
        st.reload_theme_if_needed();
    }
}

#[used]
#[link_section = ".init_array"]
static INIT_ARRAY_TERM_THEME: extern "C" fn() = init_terminal_theme;
