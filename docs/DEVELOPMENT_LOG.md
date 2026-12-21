# Dragon Desktop — Development Log

Chronological engineering record for the standalone **Dragon Desktop** repository (`dragon_desktop`).

---

### [2026-12-21] Milestone 1: Standalone Workspace Scaffold, Core Decoupling & `dragon-preview` Harness
- **Design Intent**: Extract the modularized Weston + Cairo + GTK3 desktop stack from `BesOS` (post-Milestone 14, commit `de22385`) into a clean, standalone, GPL-3.0 Cargo workspace with zero `bes-installer` dependencies, single-source path/asset discovery, non-invasive Linux session launchers, and an isolated 1-command nested preview loop (`dragon-preview`).
- **Locked Phase 0 Direction**:
  - Bright Alabaster Mist Light (`#F4F6F9`) + Deep Slate-Ink Dark (`#1A1F26`) with Pine-Teal (`#014D4E`) & Mint-Teal (`#00A896`) accents.
  - Floating Bottom Bar (`42px`, auto-docks on maximize) + Floating Start Menu + Quick Settings Popover (Dock + Top Bar optional).
  - Ghost window controls (`— □ ×`) using BesOS teals (`#014D4E` / `#00A896`) on Close hover.
  - `8–10px` tiling gaps (auto-`0px` maximized), with `2px` teal active-window border and `Super+Space` Dragon Spotlight both **disabled by default** and toggleable by the user.
  - Zero-GPU pre-blurred wallpaper frosted glass for shell surfaces.
  - Optional `dragon-applets` crate bundled alongside core `dragon-tools`; sibling-checkout development integration with `BesOS`.
- **Implementation Highlights**:
  - **7-Crate Cargo Workspace (`Cargo.toml`)**: Split desktop core into `dragon-common`, `dragon-shell` (`libdragon_shell.so`), `dragon-wm` (`libdragon_wm.so`), `dragon-terminal-hook`, `dragon-ui`, `dragon-tools` (6 core DE binaries), and `dragon-applets` (9 optional utility applets), dropping all OS-specific/installer crates (`bes-installer`, `bes-install`, `bes-store`, `bes-update-manager`, `bes-users`, `bes-sys-op`).
  - **Single-Source Path & Session Discovery (`crates/dragon-common/src/paths.rs`)**: Centralized `DRAGON_CONFIG_DIR` / `~/.config/dragon` (with `BESOS_CONFIG_DIR` / `~/.config/besos` fallback), `DRAGON_DATA_DIR` icon & wallpaper resolution, `DRAGON_WM_SOCK` / `dragon-wm.sock` IPC lookup, and `is_dragon_session_active()`; eliminated duplicate config lookup blocks in `dragon-common/src/config.rs` and `dragon-ui/src/system_status/theme_io.rs` and replaced 30+ hardcoded `/usr/share/icons/besos/*` paths across `dragon-shell`, `dragon-ui`, `dragon-tools`, and `dragon-applets`.
  - **Zero `bes-installer` Coupling (`crates/dragon-tools/src/bin/power_menu/actions.rs`)**: Replaced compile-time `bes_installer::shared_ops::invoke_bes_sys_op` with runtime detection of `/usr/local/bin/bes-sys-op`, preserving BesOS support while running natively via `loginctl`/`systemctl` on standard Linux distributions.
  - **Non-Invasive Session & Preview Harness (`session/`, `scripts/`, `.github/workflows/ci.yml`)**: Added `dragon.desktop`, `dragon-session`, `dragon-desktop-shell` (via Weston `[shell] client=`, never modifying `/usr/bin/weston`), `dragon-preview` (isolated nested Weston window), `scripts/install.sh` (`PREFIX`/`DESTDIR`/`--core-only`/`--dry-run`), and `scripts/verify-dragon.sh` enforcing `< 500` lines/file, shell syntax, `clippy -D warnings`, unit tests, and shared-library C-ABI exports.
  - **Governance & Documentation**: Added `AGENTS.md`, `README.md`, `docs/USER_MANUAL.md`, and `docs/DEVELOPMENT_LOG.md`.
- **Verification**:
  - `./scripts/verify-dragon.sh --offline`: All `.rs` and shell scripts strictly `< 500` lines, `bash -n` / `sh -n` clean, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warnings**), `cargo test --workspace` (**228 passed, 0 failed**).
  - Release C-ABI exports verified (`nm -D`): `libdragon_shell.so` exports `wl_proxy_marshal_flags`, `libdragon_wm.so` exports `weston_compositor_add_key_binding`.
  - Smoke-tested `./session/dragon-preview --dry-run` and `./scripts/install.sh --dry-run`.
  - `BesOS` and `Aronnax` left untouched in Milestone 1 (their documentation will update in lockstep when modified in later milestones).

---

### [2026-12-21] Milestone 2: Modern Tonal Palette, Unified Borderless Headerbars, Ghost Controls & Segmented `dragon-appearance`
- **Design Intent**: Replace the legacy muted slate/lavender BesOS surfaces and boxed squircle controls with Dragon Desktop's modern tonal hierarchy (Bright Alabaster Mist Light & Deep Slate-Ink Dark), unified borderless headerbars, minimalist ghost window controls with BesOS-teal Close hover, opt-in `2px` teal active-window border (default OFF), and high-legibility `0.90`-opacity Frosted Glass GTK styling.
- **Implementation Highlights**:
  - **Tonal Theme Model (`crates/dragon-ui/src/theme_model/{theme.rs, generator.rs, deploy.rs}`)**:
    - Updated all 4 canonical presets (`solid-light`, `solid-dark`, `glass-light`, `glass-dark`) and added `dragon-{light,dark,glass-light,glass-dark}` preset aliases: Light (`#F4F6F9` base, `#FFFFFF` cards, `#E7ECF2` chrome, `#D4DCE6` hairline, `#014D4E` Pine Teal, `#1A1F26` opaque terminal) and Dark (`#1A1F26` base, `#222832` cards, `#2B3340` controls, `#343D4B` hairline, `#00A896` Mint Teal, `#14181E` opaque terminal).
    - Added `#[serde(default)] pub active_window_border: bool` (defaults `false`) + `with_active_window_border()`, preserving backwards compatibility with existing `active-theme.toml` files.
    - Extended `export_bes_theme_templates()` to emit `gtk-light.css`, `gtk-dark.css`, `gtk-glass-light.css`, and `gtk-glass-dark.css` alongside the TOML specs.
  - **Unified GTK3/GTK4 Stylesheet (`crates/dragon-ui/src/system_status/{gtk_css.rs, widgets_css.rs}`, `crates/dragon-ui/src/gtk_sys/theme_sync.rs`)**:
    - Unified headerbars with the window canvas (`border-bottom: none;`).
    - Replaced boxed window control squircles with minimalist ghost glyphs (`transparent` rest, `999px` circular hover pill, BesOS teal `#014D4E` Light / `#00A896` Dark Close hover).
    - Emitted `2px solid {accent}` border on active `decoration` only when `active_window_border` is enabled, keeping quiet `1px` hairlines by default and on `decoration:backdrop`.
    - Bumped Glass GTK3 window fill to `0.90` opacity (`rgba(244, 246, 249, 0.90)` / `rgba(26, 31, 38, 0.90)`) with crisp `1px` specular highlights.
    - Regenerated static `themes/gtk-{light,dark,glass-light,glass-dark}.css`, `themes/{light,dark,glass-light,glass-dark}.toml`, and `layout/terminal.default.toml`.
  - **Shell, Lock, Power & Terminal Consistency (`dragon-shell/src/config.rs`, `dragon-tools/src/bin/{power_menu, session_lock}`, `dragon-applets/src/bin/terminal`, `dragon-terminal-hook`)**:
    - Aligned shell defaults, power-menu cards, lock backdrop, VTE terminal background resolver (honoring `theme.terminal_color`), and `dragon-terminal-hook` fallback frame/ghost controls to the new tonal palette.
  - **Modernized `dragon-appearance` (`crates/dragon-tools/src/bin/theme_manager/`)**:
    - Replaced `GtkSwitch` controls with segmented pill toggles (**Color Mode**: `Light | Dark`, **Surface Style**: `Solid | Frosted Glass`, **Active Window Border**: `Off | On`) with full `Cancel` / `Apply` / `Save` preview & revert state.
    - Added `--active-border <bool>` CLI flag and `Active Border` line in `--status`.
    - Unified `theme_manager/config/{storage.rs, sync.rs}` onto `dragon_common::paths::{user_config_dir, is_dragon_session_active}` so live Dragon sessions (`XDG_CURRENT_DESKTOP=Dragon` / `DRAGON_CONFIG_DIR`) sync `~/.config/gtk-{3,4}.0/gtk.css` and `settings.ini` natively.
- **Verification**:
  - `./scripts/verify-dragon.sh --offline`: All `.rs` and shell scripts strictly `< 500` lines, `bash -n` / `sh -n` clean, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warnings**), `cargo test --workspace` (**229 passed, 0 failed**), release C-ABI exports verified (`nm -D`).
  - Release smoke-tested `dragon-appearance --set dragon-dark`, `--active-border true`, `--glass true`, and `--status` inside an isolated `XDG_CURRENT_DESKTOP=Dragon` environment, confirming live `gtk-3.0/gtk.css` and `gtk-4.0/gtk.css` generation.
  - `BesOS` and `Aronnax` remain untouched in Milestone 2.
