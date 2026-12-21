//! Live-preview session state and GTK widget synchronization for `bes-taskbar`.

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;
use dragon_ui::system_status::{read_system_network_status, read_system_power_status};
use dragon_ui::taskbar_config::*;
use dragon_ui::theme_model::{BesTheme, ComponentType};

use crate::config::{apply_taskbar_configuration, preview_taskbar_configuration};

/// Pure-Rust live-preview session state tracking committed vs draft taskbar settings.
#[derive(Debug, Clone)]
pub struct TaskbarSession {
    /// Last saved/applied configuration (restored on `Cancel`, `Escape`, or window close `X`).
    pub committed: TaskbarConfig,
    /// Current working configuration actively previewed on the desktop.
    pub draft: TaskbarConfig,
}

impl TaskbarSession {
    pub fn new(initial: TaskbarConfig) -> Self {
        Self {
            committed: initial.clone(),
            draft: initial,
        }
    }

    /// Returns `true` if `draft` differs from `committed` in any user-visible setting
    /// (ignoring metadata timestamps like `last_updated`).
    pub fn has_unapplied_changes(&self) -> bool {
        let a = &self.draft;
        let b = &self.committed;
        a.mode != b.mode
            || a.position != b.position
            || a.auto_hide != b.auto_hide
            || a.panel_size != b.panel_size
            || a.size != b.size
            || a.icon_size != b.icon_size
            || a.corner_radius != b.corner_radius
            || a.expand_to_edges != b.expand_to_edges
            || (a.opacity - b.opacity).abs() > 1e-4
    }

    /// Promotes the current draft to committed state after `Apply` or `Accept`.
    pub fn mark_applied(&mut self) {
        self.committed = self.draft.clone();
    }

    /// Discards unapplied draft edits and returns the committed configuration to restore.
    pub fn revert_to_committed(&mut self) -> TaskbarConfig {
        self.draft = self.committed.clone();
        self.committed.clone()
    }
}

#[allow(dead_code)]
pub(super) struct TaskbarUiState {
    pub(super) session: TaskbarSession,
    pub(super) theme: BesTheme,
    /// Mutual exclusion flag preventing signal handler recursion during programmatic updates.
    pub(super) is_syncing: bool,
    /// Guard so `destroy` does not revert changes already handled by `Cancel` or `Accept`.
    pub(super) closing_handled: bool,

    pub(super) window: *mut c_void,
    pub(super) radio_floating: *mut c_void,
    pub(super) radio_taskbar: *mut c_void,
    pub(super) radio_dock: *mut c_void,
    pub(super) radio_size_small: *mut c_void,
    pub(super) radio_size_medium: *mut c_void,
    pub(super) radio_size_large: *mut c_void,
    pub(super) radio_pos_bottom: *mut c_void,
    pub(super) radio_pos_top: *mut c_void,
    pub(super) radio_pos_left: *mut c_void,
    pub(super) radio_pos_right: *mut c_void,
    pub(super) switch_autohide: *mut c_void,
    pub(super) lbl_autohide_status: *mut c_void,
    pub(super) lbl_preview_badge: *mut c_void,
    pub(super) lbl_status: *mut c_void,

    pub(super) slot_top: *mut c_void,
    pub(super) slot_bottom: *mut c_void,
    pub(super) slot_left: *mut c_void,
    pub(super) slot_right: *mut c_void,
    pub(super) preview_top_right_pill: *mut c_void,
    pub(super) preview_top_right_label: *mut c_void,
    pub(super) preview_widget: *mut c_void,
    pub(super) preview_widget_label: *mut c_void,
}

pub(super) static mut UI: Option<TaskbarUiState> = None;

/// Synchronizes all GTK controls and the simulated monitor preview with `UI.session.draft`.
/// Uses `g_object_ref`/`g_object_unref` when reparenting `preview_widget` so GTK never
/// destroys the preview box or its label when switching screen edges.
pub(super) unsafe fn update_gui_from_state() {
    if let Some(ref mut s) = UI {
        s.is_syncing = true;

        let cfg = s.session.draft.clone();
        let accent = s.theme.taskbar_accent.clone();
        let task_fg = s
            .theme
            .get_component_color(ComponentType::Taskbar)
            .contrasting_text_hex();
        let muted = if s.theme.is_dark() { "#CBD5E1" } else { "#475569" };
        let power_badge = read_system_power_status().format_compact();
        let net_badge = read_system_network_status().format_label();
        let time_badge = chrono::Local::now().format("%a %b %d, %I:%M %p").to_string();
        let status_summary = format!("{net_badge} · {power_badge} · {time_badge}");

        match cfg.mode {
            TaskbarMode::FloatingBar => gtk_toggle_button_set_active(s.radio_floating, 1),
            TaskbarMode::Taskbar => gtk_toggle_button_set_active(s.radio_taskbar, 1),
            TaskbarMode::Dock => gtk_toggle_button_set_active(s.radio_dock, 1),
        }
        match cfg.panel_size {
            PanelSize::Small => gtk_toggle_button_set_active(s.radio_size_small, 1),
            PanelSize::Medium => gtk_toggle_button_set_active(s.radio_size_medium, 1),
            PanelSize::Large => gtk_toggle_button_set_active(s.radio_size_large, 1),
        }
        match cfg.position {
            ScreenBorder::Bottom => gtk_toggle_button_set_active(s.radio_pos_bottom, 1),
            ScreenBorder::Top => gtk_toggle_button_set_active(s.radio_pos_top, 1),
            ScreenBorder::Left => gtk_toggle_button_set_active(s.radio_pos_left, 1),
            ScreenBorder::Right => gtk_toggle_button_set_active(s.radio_pos_right, 1),
        }

        gtk_switch_set_active(s.switch_autohide, i32::from(cfg.auto_hide));
        let autohide_desc = if cfg.auto_hide {
            format!(
                "<span foreground='{accent}' font_weight='bold'>Auto-hide Active</span> (slides out of view when unfocused)"
            )
        } else {
            format!(
                "<span foreground='{accent}' font_weight='bold'>Always Visible</span> (permanently pinned to screen border)"
            )
        };
        gtk_label_set_markup(s.lbl_autohide_status, cstr(&autohide_desc).as_ptr());

        // Hold a strong reference while reparenting so GTK does not free `preview_widget`.
        let target_slot = match cfg.position {
            ScreenBorder::Bottom => s.slot_bottom,
            ScreenBorder::Top => s.slot_top,
            ScreenBorder::Left => s.slot_left,
            ScreenBorder::Right => s.slot_right,
        };
        let prev_parent = gtk_widget_get_parent(s.preview_widget);
        if prev_parent != target_slot {
            if !prev_parent.is_null() {
                g_object_ref(s.preview_widget);
                gtk_container_remove(prev_parent, s.preview_widget);
                gtk_box_pack_start(target_slot, s.preview_widget, 1, 1, 0);
                g_object_unref(s.preview_widget);
            } else {
                gtk_box_pack_start(target_slot, s.preview_widget, 1, 1, 0);
            }
        }

        for cls in [
            "preview-floating-horizontal",
            "preview-floating-vertical",
            "preview-taskbar-horizontal",
            "preview-taskbar-vertical",
            "preview-dock-horizontal",
            "preview-dock-vertical",
            "preview-size-small",
            "preview-size-medium",
            "preview-size-large",
        ] {
            set_css_class(s.preview_widget, cls, false);
        }

        let size_cls = match cfg.panel_size {
            PanelSize::Small => "preview-size-small",
            PanelSize::Medium => "preview-size-medium",
            PanelSize::Large => "preview-size-large",
        };
        set_css_class(s.preview_widget, size_cls, true);

        let is_horizontal = matches!(cfg.position, ScreenBorder::Bottom | ScreenBorder::Top);
        let pango_scale = match cfg.panel_size {
            PanelSize::Small => "9000",
            PanelSize::Medium => "10500",
            PanelSize::Large => "12000",
        };

        let (style_cls, markup) = match cfg.mode {
            TaskbarMode::FloatingBar => {
                gtk_widget_hide(s.preview_top_right_pill);
                if is_horizontal {
                    (
                        "preview-floating-horizontal",
                        format!(
                            "<span font_size='{pango_scale}' foreground='{accent}'><b>Dragon</b>  ━━ • • •</span>  <span font_size='{pango_scale}' foreground='{task_fg}'>Files   Terminal</span>        <span font_size='8000' foreground='{task_fg}'>{status_summary}</span>"
                        ),
                    )
                } else {
                    (
                        "preview-floating-vertical",
                        format!(
                            "<span font_size='{pango_scale}' foreground='{accent}'><b>Drg</b>\n•</span>\n<span font_size='{pango_scale}' foreground='{task_fg}'>Files\nTerm</span>\n<span font_size='7000' foreground='{task_fg}'>{net_badge}\n{power_badge}</span>"
                        ),
                    )
                }
            }
            TaskbarMode::Taskbar => {
                gtk_widget_hide(s.preview_top_right_pill);
                if is_horizontal {
                    (
                        "preview-taskbar-horizontal",
                        format!(
                            "<span font_size='{pango_scale}' foreground='{accent}'><b>Launch [Menu]</b></span>  <span font_size='{pango_scale}' foreground='{task_fg}'>|  Files   Terminal</span>        <span font_size='8000' foreground='{task_fg}'>{status_summary}</span>"
                        ),
                    )
                } else {
                    (
                        "preview-taskbar-vertical",
                        format!(
                            "<span font_size='{pango_scale}' foreground='{accent}'><b>Bes</b></span>\n<span font_size='{pango_scale}' foreground='{task_fg}'>Files\nTerm</span>\n<span font_size='7000' foreground='{task_fg}'>{net_badge}\n{power_badge}</span>"
                        ),
                    )
                }
            }
            TaskbarMode::Dock => {
                let top_right_markup = format!(
                    "<span font_size='8500' foreground='{task_fg}'>{status_summary}</span>"
                );
                gtk_label_set_markup(s.preview_top_right_label, cstr(&top_right_markup).as_ptr());
                gtk_widget_show_all(s.preview_top_right_pill);
                if is_horizontal {
                    (
                        "preview-dock-horizontal",
                        format!(
                            "<span font_size='{pango_scale}' foreground='{accent}'><b>[Grid]</b></span>  <span font_size='{pango_scale}' foreground='{task_fg}'>|  Files   Terminal</span>"
                        ),
                    )
                } else {
                    (
                        "preview-dock-vertical",
                        format!(
                            "<span font_size='{pango_scale}' foreground='{accent}'><b>Bes</b></span>\n<span font_size='{pango_scale}' foreground='{task_fg}'>Files\nTerm</span>"
                        ),
                    )
                }
            }
        };
        set_css_class(s.preview_widget, style_cls, true);
        gtk_label_set_markup(s.preview_widget_label, cstr(&markup).as_ptr());

        gtk_widget_show_all(s.preview_widget);
        gtk_widget_queue_draw(s.preview_widget);

        let badge_markup = format!(
            "<span foreground='{muted}'>Live Desktop Preview ({}):</span> <b>{}</b> · <b>{}</b> · <b>{}</b> ({}px) · <b>{}</b>",
            escape_markup(&s.theme.name),
            cfg.mode,
            cfg.position,
            cfg.panel_size,
            cfg.size,
            if cfg.auto_hide { "Auto-hide" } else { "Always Visible" }
        );
        gtk_label_set_markup(s.lbl_preview_badge, cstr(&badge_markup).as_ptr());

        s.is_syncing = false;
    }
}

/// Pushes active draft settings to the live desktop shell before Cancel/Apply/Accept.
pub(super) unsafe fn push_live_preview_and_status() {
    if let Some(ref s) = UI {
        let _ = preview_taskbar_configuration(&s.session.draft);
        update_footer_preview_status();
    }
}

/// Updates the footer status line to indicate pending live changes or saved state.
pub(super) unsafe fn update_footer_preview_status() {
    if let Some(ref s) = UI {
        let pending = s.session.has_unapplied_changes() || crate::wm_tab::has_unapplied_wm_changes();
        let markup = if pending {
            format!(
                "<span foreground='{}' font_weight='bold'>Live preview active</span> <span size='small'>— Apply or Accept to keep, Cancel to revert.</span>",
                s.theme.taskbar_accent
            )
        } else {
            let muted = if s.theme.is_dark() { "#CBD5E1" } else { "#475569" };
            format!(
                "<span foreground='{muted}' size='small'>Theme synced: {} ({})</span>",
                escape_markup(&s.theme.name),
                s.theme.taskbar_color
            )
        };
        gtk_label_set_markup(s.lbl_status, cstr(&markup).as_ptr());
    }
}

pub(super) fn on_wm_tab_preview_changed() {
    unsafe {
        update_footer_preview_status();
    }
}

/// Persists both Taskbar/Dock and Window Tiling settings permanently and promotes draft to committed.
pub(super) unsafe fn commit_all_changes() -> anyhow::Result<()> {
    crate::wm_tab::commit_wm_changes();
    if let Some(ref mut s) = UI {
        apply_taskbar_configuration(&s.session.draft)?;
        s.session.mark_applied();
    }
    Ok(())
}

/// Reverts any unapplied live desktop preview changes back to the last committed state.
pub(super) unsafe fn revert_all_if_unapplied() {
    crate::wm_tab::revert_wm_changes();
    if let Some(ref mut s) = UI {
        if s.session.has_unapplied_changes() {
            let restored = s.session.revert_to_committed();
            let _ = apply_taskbar_configuration(&restored);
        }
    }
}
