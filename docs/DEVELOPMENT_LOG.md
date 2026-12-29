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

---

### [2026-12-21] Milestone 3: Floating Bottom Panel (Auto-Dock on Maximize), Morphing Workspace Pills & Borderless Task Items
- **Design Intent**: Replace the legacy edge-clamped taskbar slab and boxed window buttons with Dragon's modern `42px` Floating Bottom Bar (`8px` margin, `14px` radius, soft shadow & `1px` top specular rim) that automatically flattens flush edge-to-edge whenever a visible window is maximized, alongside interactive morphing `[ ━━ • • • ]` workspace pills and borderless taskbar items with a `3px` teal focus bar — while keeping Classic `Taskbar` and `Dock` modes fully intact.
- **Implementation Highlights**:
  - **WM -> Shell Maximize Detection (`crates/dragon-common/src/window_layout/{workspaces.rs, geometry.rs}`, `crates/dragon-wm/src/{windows.rs, views.rs, tiling.rs, desktop_hooks.rs}`)**:
    - Added `maximized: bool` to `TaskbarWindowEntry` with backwards-compatible 8-column / legacy 7-column TSV serialization and `has_visible_maximized_window()`.
    - Populated `maximized` in `dragon-wm::windows::publish_taskbar_windows()` and ensured `restore_window_floating()` republishes immediately so unmaximizing via shortcut or drag re-floats the bar.
    - Added `parse_panel_reserve_toml()` & `load_panel_reserve_ex(docked_for_maximized)` so non-maximized tiled windows reserve `50px` (`42px + 8px` floating margin) while maximized windows (`AnchorZone::Maximize` and native `wrapped_maximized_requested`) span flush down to the auto-docked `42px` bar.
  - **Floating Panel Mode & Auto-Dock Geometry (`crates/dragon-ui/src/taskbar_config/{model.rs, panel.rs}`, `crates/dragon-shell/src/{config.rs, config/loader.rs, config/geometry.rs, panel_sync.rs, render/panel.rs}`)**:
    - Added `TaskbarMode::FloatingBar` (`"floating"`, `42/56/72px`, `28/38/52px` icons, `14px` corner radius) as the canonical default across `dragon-ui`, `dragon-shell`, `dragon-panel`, and regenerated `layout/panel.ron`.
    - Implemented floating vs. auto-docked Wayland surface bounds, transparent click-through outer margin regions via `surface_apply_regions`, soft layered Cairo drop shadow, and `1px` top specular highlight in `render/panel.rs`.
    - Removed 140+ lines of dead telescoping `*_with_windows` / `*_ex` geometry wrappers in `config/geometry.rs`.
  - **Morphing Workspace Pills (`crates/dragon-shell/src/render/panel_workspaces.rs`, `pointer_button.rs`, `pointer_motion.rs`, `wl_listeners.rs`)**:
    - Created a cohesive `panel_workspaces.rs` module rendering the active workspace as an elongated Pine/Mint-Teal capsule (`22x7px`), occupied inactive workspaces as tinted dots, and empty workspaces as subtle dots right beside the Start button (both horizontal and vertical bars).
    - Wired left-click switching (`workspace N`), active-pill / middle-click Workspace Overview toggle (`workspace-overview`), hover repainting, scroll-wheel workspace stepping, and pre-panel workspace state synchronization on `SIGUSR1`.
  - **Borderless Taskbar Items (`crates/dragon-shell/src/render/panel_windows.rs`, `render/panel.rs`)**:
    - Removed rectangular box strokes from running window items and pinned/Start slot hovers; focused windows render a subtle tonal pill fill + crisp `3px` rounded teal bottom indicator bar, running unfocused windows show a compact accent dot, and minimized windows show a subtle muted dot.
  - **`dragon-panel` & `dragon-start-menu` 3-Mode Support (`crates/dragon-tools/src/bin/{taskbar/, start_menu/}`)**:
    - Added the **Floating Bar (Auto-Dock)** option in `dragon-panel` CLI (`--mode floating|taskbar|dock`) and GTK3 preview studio, updated `dragon-start-menu` for `TaskbarMode::FloatingBar`, and unified `taskbar/config.rs` onto `dragon_common::paths::{user_config_dir, is_dragon_session_active}`.
- **Verification**:
  - `./scripts/verify-dragon.sh --offline`: All `.rs` and shell scripts strictly `< 500` lines, `bash -n` / `sh -n` clean, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warnings**), `cargo test --workspace` (**230 passed, 0 failed**, including real Cairo pixel assertions for floating transparent margin, flush edge-to-edge auto-dock, elongated active workspace pill, and borderless taskbar items).
  - Release workspace build (`cargo build --release --workspace --offline`) + C-ABI `nm -D` checks passed; isolated release smoke test of `dragon-panel` verified live `taskbar.toml` & `panel.ron` sync across `floating`, `taskbar`, and `dock` modes.
  - `BesOS` and `Aronnax` remain untouched in Milestone 3.

---

### [2026-12-21] Milestone 4: Breathable Tiling Gaps, Floating Start Menu & Opt-In Centered Dragon Spotlight
- **Design Intent**: Deliver Hyprland-inspired breathable tiling & snap gaps (`8px` default, collapsing automatically to `0px` flush when maximized), modernize the detached Start Menu into a cohesive `16px`-rounded floating sheet with a full-width top pill search bar, and implement the opt-in centered **Dragon Spotlight** launcher on `Super+Space` (disabled by default so `Super+Space` preserves Start Menu behavior until explicitly enabled).
- **Implementation Highlights**:
  - **Breathable `8px` Tiling Gaps & Auto-`0px` Maximize (`crates/dragon-common/src/window_layout/{geometry.rs, tiling.rs, ipc.rs}`, `crates/dragon-wm/src/{tiling.rs, drag.rs, desktop_hooks.rs, commands.rs}`)**:
    - Raised default `WmConfig::tile_gap` from `6` to `8` (`0..=32`) and added `effective_anchor_gap(zone, tile_gap)` enforcing `0px` flush alignment for `AnchorZone::Maximize` and single-window auto-tiling while applying breathable gaps to halves, quadrants, drag-snap preview curtains, and multi-window grids.
    - Deduplicated visible-window re-anchoring in `dragon-wm/src/commands.rs` (`reanchor_visible_windows`) so live gap updates re-snap anchored windows immediately.
  - **Modernized `16px`-Rounded Floating Start Menu (`crates/dragon-shell/src/{menu/start_menu.rs, render/rollout_menu.rs, render/rollout_panes.rs, start_menu_hook.rs}`)**:
    - Redesigned the Start Menu (`500x520`, `16px` radius, detached `8px` from the panel edge aligned with the Floating Bar origin) into a unified tonal sheet (replacing the stark gray/white two-box split with a gentle recessed category rail and `1px` top specular rim).
    - Promoted a full-width borderless pill search bar across the top of the sheet, rounded Pine/Mint-Teal active category pills, generous borderless app rows, and a minimalist footer bar with Dragon branding plus Lock & Power pills.
  - **Opt-In Centered Dragon Spotlight (`crates/dragon-shell/src/{spotlight.rs, spotlight_hook.rs, render/spotlight_render.rs}`, `crates/dragon-wm/src/{abi.rs, keybindings.rs, commands.rs}`, `crates/dragon-tools/src/bin/{tile.rs, taskbar/wm_tab.rs}`)**:
    - Added `WmConfig::spotlight_enabled` (default **`false`**), persisted in `tiling.toml`, with `WmCommand::{SetSpotlight, ToggleSpotlightFeature, TriggerSpotlight}` IPC commands and monotonic `dragon-spotlight.seq` + `SIGUSR1` signaling from `dragon-wm` to `dragon-shell`.
    - Bound `Super+Space` (`ACT_TOGGLE_SPOTLIGHT`) to open centered Dragon Spotlight when `spotlight_enabled` is `true`, and fall back seamlessly to the Floating Start Menu when `false` (default).
    - Built the `560x436` `16px`-rounded centered Spotlight subsurface (`spotlight.rs` + `spotlight_hook.rs` + `render/spotlight_render.rs`) reusing the invisible `xdg_toplevel` keyboard-focus pattern, supporting live app & recent-file filtering, keyboard navigation (`Up/Down/Tab/PageUp/PageDown/Home/End/Enter/Esc`), mouse hover/click/scroll, and mutual exclusion with Start Menu / Context Menu / Workspace Overview / Alt+Tab.
    - Updated `dragon-tile` (`spotlight on|off|toggle|open|status`) and `dragon-panel`'s **Window Anchoring & Tiling** tab (`Flush 0 px / Breathable 8 px / Spacious 12 px` presets + opt-in Dragon Spotlight switch with `Cancel` / `Apply` / `Accept`).
- **Verification**:
  - `./scripts/verify-dragon.sh --offline`: All `.rs` and shell scripts strictly `< 500` lines, `bash -n` / `sh -n` clean, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warnings**), `cargo test --workspace` (**233 passed, 0 failed**, including unit tests for `8px` gap defaults, `0px` maximize collapse, `spotlight_enabled = false` default, Spotlight hit-testing/keyboard navigation, and Cairo ARGB32 pixel rendering of both the Floating Start Menu and Dragon Spotlight).
  - Release workspace build (`cargo build --release --workspace --offline`) + C-ABI `nm -D` exports verified; isolated release smoke test of `dragon-tile` confirmed default `tile_gap = 8` / `spotlight_enabled = false` and `tiling.toml` persistence.
  - `BesOS` and `Aronnax` remain untouched in Milestone 4.

---

### [2026-12-21] Milestone 5: Zero-GPU Pre-Blurred Frosted Glass & Unified Quick Settings Popover
- **Design Intent**: Deliver real frosted-glass depth with **0% per-frame GPU shader cost** (identical bokeh on OpenGL and pure-software Pixman VMs) and replace scattered tray clicks with a cohesive GNOME/COSMIC-style unified Status Pill & Quick Settings Popover.
- **Implementation Highlights**:
  - **Zero-GPU Pre-Blurred Wallpaper Cache (`crates/dragon-shell/src/wallpaper/{blur.rs, ../wallpaper.rs}`, `desktop_bg.rs`)**:
    - Implemented pure-Rust `downscale_2x_argb32()` + O(1)-per-pixel 3-pass separable `box_blur_argb32()` (`FROSTED_BLUR_RADIUS = 12` at 2× downscale ≈ `24px` Gaussian bokeh) and `build_blurred_cairo_surface()`, cached directly inside `WallpaperImageApi` and rebuilt only on wallpaper change or display resize inside `refresh_clean_bg_for_theme()`.
    - Added `paint_frosted_backdrop()` to clip rounded silhouettes, crop-blit exact desktop coordinates from the cached blurred wallpaper, overlay the tonal translucent tint, and stroke a `1px` bright top specular highlight & rim.
  - **Frosted Glass Across All Shell Surfaces (`render/panel_chrome.rs`, `render/panel.rs`, `render/rollout_menu.rs`, `render/spotlight_render.rs`, `start_menu_hook.rs`, `spotlight_hook.rs`)**:
    - Extracted `render/panel_chrome.rs` (reducing `render/panel.rs` from 486 to 292 lines) and wired `paint_frosted_backdrop()` across the Floating Bar, Dock, Classic/Auto-Docked Taskbar, Floating Start Menu, Dragon Spotlight, and Quick Settings Popover in Glass mode.
    - Updated `wl_listeners.rs` so wallpaper changes (`bg_changed`) immediately refresh open frosted popovers.
  - **Unified Status Pill & Quick Settings Popover (`crates/dragon-shell/src/quick_settings/{../quick_settings.rs, render.rs, glyphs.rs, actions.rs, hook.rs, tests.rs}`, `render/tray_cluster.rs`, `config.rs`, `pointer_button.rs`, `pointer_motion.rs`, `kbd_hook.rs`)**:
    - Added `TrayHitRects::pill` and wrapped horizontal tray indicators (`[ (BT) · Volume · Network · Battery | Clock ]`) in a single hover/active rounded status pill (plus Dock-mode top-right pill & vertical bar tray support).
    - Built the `356×336` `16px`-rounded Quick Settings subsurface featuring:
      - Header live date/time + 1-click **Frosted / Glass** toggle chip.
      - **2×2 Toggle Pills**: **Wi-Fi** (`nmcli radio wifi` / `rfkill`), **Bluetooth** (`rfkill` / `bluetoothctl` + `bluetooth.toml`), **Night Light** (`WmCommand::SetColorTemp(3400|6500)` + `redshift.toml`), and **Dark Mode** (`dragon-appearance --toggle-mode`), with right-click shortcuts to full network/bluetooth/audio applets.
      - **Instant Volume & Brightness Sliders**: click, smooth drag, and scroll-wheel support (`0–100%` + mute button for Volume; `10–100%` via `dragon_common::brightness::apply_screen_brightness` for Brightness).
      - **Minimalist Footer**: Battery/AC status readout alongside **Appearance Settings**, **Lock Screen**, and **Power** icon buttons.
    - Added `--toggle-mode` and `--toggle-glass` CLI flags to `dragon-appearance` (`crates/dragon-tools/src/bin/theme_manager/{cli.rs, ../theme_manager.rs}`) preserving user `active_window_border` state across toggles, and made `dragon_common::config::atomic_write_bytes` public to avoid duplicate atomic-write helpers.
- **Verification**:
  - `./scripts/verify-dragon.sh --offline`: All `.rs` and shell scripts strictly `< 500` lines, `bash -n` / `sh -n` clean, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warnings**), `cargo test --workspace` (**237 passed, 0 failed**, including blur energy conservation & sharp-edge smoothing, Cairo frosted red/blue wallpaper bokeh bleed verification, Quick Settings geometry/hit-testing/slider clamping, and Solid Light + Frosted Glass Dark Cairo pixel tests).
  - Release workspace build (`cargo build --release --workspace --offline`) + C-ABI `nm -D` exports verified; isolated release smoke test of `dragon-appearance --toggle-mode` & `--toggle-glass` confirmed `solid-light` -> `solid-dark` -> `glass-dark` transitions while preserving `active_window_border = true`.
  - `BesOS` and `Aronnax` remain untouched in Milestone 5.

---

### [2026-12-21] Milestone 6: Standalone Linux Packaging, Runtime `libweston` ABI Guard, `BesOS` & `Aronnax` Integration
- **Design Intent**: Finalize standalone multi-distro readiness with a safe runtime `libweston` ABI guard and Debian/Arch/Fedora split packaging recipes (`dragon-desktop` + optional `dragon-applets`), re-integrate compiled sibling `dragon_desktop` artifacts seamlessly back into `BesOS`'s ISO & profile pipeline (preserving automatic fallback when absent), and add native `DRAGON_CONFIG_DIR` / `~/.config/dragon` live theme discovery to `Aronnax`.
- **Implementation Highlights**:
  - **Runtime `libweston` ABI Safety Guard (`crates/dragon-wm/src/{abi_guard.rs, state.rs, lib.rs}`, `session/{dragon-session, dragon-preview}`)**:
    - Implemented `abi_guard.rs` (`parse_libweston_major_from_maps`, `evaluate_weston_abi`, `WestonAbiStatus`, `probe_host_weston_abi`) inspecting `/proc/self/maps` for the core `libweston-<N>.so` soname (ignoring `libweston-desktop-*`) and host CPU architecture (`x86_64` + `libweston-13`).
    - Wired lazy one-shot `ensure_abi_safe()` into `weston_compositor_add_key_binding`, `weston_desktop_create`, and `weston_pointer_start_grab` so mismatches log a clear diagnostic and pass straight through to stock Weston with zero private struct-offset dereferences unless `DRAGON_WM_ALLOW_UNVERIFIED_ABI=1` is explicitly set.
    - Added non-fatal `ldd` preflight diagnostics to `session/dragon-session` and `session/dragon-preview`.
  - **Standalone Linux Distro Packaging Recipes (`packaging/`, `scripts/verify-dragon.sh`)**:
    - Added split core + optional applets packaging recipes: Debian/Ubuntu (`packaging/debian/{control,rules,changelog,copyright}`), Arch Linux (`packaging/arch/PKGBUILD`), and Fedora (`packaging/fedora/dragon-desktop.spec`), all delegating core staging to `./scripts/install.sh --core-only --prefix /usr --destdir ...`.
    - Extended `scripts/verify-dragon.sh` to verify presence of all packaging files, executable bit on `packaging/debian/rules`, and `bash -n` syntax cleanliness on `packaging/arch/PKGBUILD`.
  - **`BesOS` Sibling/Submodule Dragon Desktop Integration (`BesOS/iso-builder/lib/rootfs_desktop.sh`, `BesOS/desktop-profile/lib/{apply_common.sh, apply_tools.sh}`, `BesOS/cli/src/commands/export.rs`)**:
    - Configured `DRAGON_DESKTOP_DIR` (default `${PROJECT_ROOT}/../dragon_desktop`) and `resolve_dragon_release_dir()` in `rootfs_desktop.sh`: when sibling Dragon release libraries exist, stages `libdragon_{shell,wm,terminal_hook}.so` (under both `/usr/local/lib/dragon/` and BesOS compatibility names), overlays canonical `dragon-*` binaries with `bes-*` compatibility links (keeping BesOS OS tools `bes`, `bes-installer`, `bes-store`, `bes-update-manager`, `bes-users`, `bes-sys-op` from BesOS), stages Dragon GTK3/4 CSS & `/usr/share/wayland-sessions/dragon.desktop`, and seeds Floating Bar + Alabaster Mist defaults — while falling back seamlessly to BesOS builds when absent.
    - Updated `apply_common.sh` (`is_besos_env` recognizes `Dragon`/`dragon`; `find_profile_bin` checks sibling `dragon_desktop/target/release`) and `apply_tools.sh` (`apply_weston_wm_hook` prefers `libdragon_wm.so`).
    - Updated `BesOS/cli/src/commands/export.rs` (`detect_live_appearance_in`) to read `DRAGON_CONFIG_DIR` / `~/.config/dragon` (`active-theme.toml` + `taskbar.toml` floating/dock/taskbar mode) ahead of legacy `BESOS_CONFIG_DIR` / `~/.config/besos`.
  - **`Aronnax` Live Dragon Theme Support (`Aronnax/src/ffi/gtk/{theme.rs, tests.rs}`)**:
    - Updated `theme_config_candidates()` to prioritize `DRAGON_CONFIG_DIR`, `BESOS_CONFIG_DIR`, `$HOME/.config/dragon`, `$HOME/.config/besos`, `/etc/skel/.config/{dragon,besos}`, and `/etc/{dragon,besos}` (`active-theme.toml`), plus race-free unit test coverage verifying Alabaster Mist (`#F4F6F9`) and Glass Dark Deep Slate-Ink (`#1A1F26`) live switches.
- **Verification**:
  - `dragon_desktop`: `cargo build --release --workspace --offline` + `./scripts/verify-dragon.sh --offline` PASSED (**239 passed, 0 failed**, 0 clippy warnings, all `.rs` & shell files `< 500` lines, C-ABI exports & packaging recipes verified); real staged install tests passed for both full and `--core-only` modes.
  - `BesOS`: `bash -n` clean, all modified files `< 500` lines, `cargo clippy --workspace --all-targets --offline -- -D warnings` (0 warnings), `cargo test --workspace --offline` PASSED, `./desktop-profile/verify-profile.sh`, `./iso-builder/verify-iso-pipeline.sh`, and `./iso-builder/build-iso.sh --dry-run` all PASSED; sibling Dragon helper resolution smoke-tested under `set -euo pipefail`.
  - `Aronnax`: Modified files `< 500` lines, `cargo clippy --all-targets --offline -- -D warnings` (0 warnings), `cargo test --offline` PASSED (**68 passed, 0 failed**).

---

### [2026-12-22] Milestone 7: Move/Resize Grab Safety, Seamless Unified Glass Chrome & Live-Toggle Appearance Sizing
- **Design Intent**: Resolve four integration issues reported during live VM testing of BesOS + Dragon Desktop: (1) eliminate compositor crashes during window move/resize, (2) remove the Glass headerbar seam and unify per-app toolbars/tabs seamlessly across every window, (3) guarantee `Cancel` / `Apply` / `Save` buttons open 100% visible without scrolling, and (4) live-update desktop appearance immediately when toggling segmented buttons in `dragon-appearance` while preserving `Cancel` revert.
- **Implementation Highlights**:
  - **Compositor Move/Resize Grab Safety (`crates/dragon-wm/src/{state.rs, desktop_hooks.rs, drag.rs, lib.rs, tests.rs}`)**:
    - Removed the heuristic `looks_like_move` branch in `maybe_wrap_move_grab` that could falsely wrap `weston_resize_grab` or `busy_cursor_grab` (0x30-byte allocation) when resizing occurred before the first titlebar drag, causing interface poisoning or out-of-bounds writes at `+0x30`.
    - Added pure, unit-tested `classify_move_grab()` (`MoveGrabDecision`), explicit `in_api_resize_dsurf` / `known_resize_iface_ptr` guards around `wrapped_resize_cb`, pre-call `pointer`/`shsurf` snapshotting in `wrapped_move_motion`, proper unmaximize ordering in `wrapped_move_cb`, and interactive move/resize commit-publish throttling in `wrapped_committed`.
  - **Seamless Unified Glass & App Chrome (`crates/dragon-ui/src/{system_status/{gtk_css.rs, widgets_css.rs, tests.rs}, gtk_sys/theme_sync.rs}`, `crates/dragon-tools/src/bin/taskbar/gui/css.rs`, `crates/dragon-applets/src/bin/{system_monitor, editor, terminal}`, `themes/gtk-*.css`)**:
    - Removed `window` inset top seam shadow and mismatched headerbar gradients in Glass mode so `headerbar` and `window.csd` form a single continuous `0.90`-opacity frosted surface with zero horizontal split line.
    - Blended `notebook > header`, `.header-bar`, `.mon-tabbar`, `.editor-toolbar`, and terminal tab bars transparently into the Dragon tonal palette; fixed `button.primary-action-btn` specificity in `dragon-panel`; regenerated all four `themes/gtk-*.css` stylesheets.
  - **Exact Appearance Sizing & Live Toggle Previews (`crates/dragon-tools/src/bin/theme_manager/ui_appearance/{window.rs, model.rs, browser.rs, callbacks.rs, css.rs}`, `tests/appearance_tests.rs`)**:
    - Removed the redundant inner title banner, tightened card/preview proportions (`820×610`), and pinned the `Cancel` / `Apply` / `Save` footer outside `root_scroll` so action buttons remain 100% visible without scrolling even when tiled.
    - Added `AppearanceActionState::apply_live_theme_toggles()` so clicking **Light/Dark**, **Solid/Frosted Glass**, or **Active Window Border: Off/On** updates the running desktop immediately while keeping `saved` intact so **Cancel** cleanly reverts all live toggles and any applied wallpaper.
- **Verification**:
  - `./scripts/verify-dragon.sh`: All `.rs` and shell files `< 500` lines, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warnings**), `cargo test --workspace` (**240 passed, 0 failed**, including `test_classify_move_grab_never_wraps_resize_or_unknown_grabs` and updated `test_appearance_preview_cancel_apply_and_save_workflow`).
  - Live QEMU E2E (`verify_all_4_fixes_e2e.py`) inside rebuilt BesOS ISO: verified zero crashes across resize-first + move + snap + maximize-drag stress (`weston.real` & `weston-desktop-shell.real` unchanged, zero segfaults), live Dark + Frosted Glass + Active Border toggles with exact `Cancel` revert, zero-scroll `Cancel`/`Apply`/`Save` visibility, and seamless ghost-control unified styling across all tiled apps.

### 2026-12-22 — Official Coiled Bearded Dragon Brand Emblem Refresh
- **New Vector Bearded Dragon Logo**: Replaced the legacy circular-dot-claw logo across all SVG and PNG brand assets with the new coiled upright Bearded Dragon vector emblem inspired by `dragon_concept_2_dark_tiled_hyprland_1797333642384.jpg` (bold triangular head with almond eye cutout, spiked throat beard frill, swept dorsal nape crest, two sculpted four-clawed limbs, tapered cheek contour, and sweeping crescent tail using clean `fill-rule="evenodd"` transparency).
- **Updated Brand Assets & Transparent Panel/Menu/Lock Icons**:
  - Updated `assets/backgrounds/{besos-icon,besos-logo-dark,besos-logo-light,besos-logo-dark-pine,besos-logo-white,besos-logo-side-by-side,besos-wallpaper-dark,besos-wallpaper-light}.svg` (embedding the new 4K dark wallpaper template inside `dragon-ui` for custom-color background generation).
  - Regenerated transparent anti-aliased `assets/icons/besos-{icon,logo-light,logo-light-60,logo-light-80,logo-dark,logo-dark-60,logo-dark-80}.png` so the panel launcher, Start Menu footer, and Lock Screen render the crisp teal Bearded Dragon cleanly with zero bulky backdrop box on Light, Dark, and Frosted Glass surfaces.
  - Updated `crates/dragon-tools/src/bin/session_lock/ui.rs` to choose `besos-logo-dark.png` vs `besos-logo-light.png` dynamically for the active theme, and added the side-by-side emblem header to `README.md`.
- **Verification**: `./scripts/verify-dragon.sh --offline` passed (all files `< 500` lines, `cargo clippy -- -D warnings` 0 warnings, all workspace unit tests green), release workspace rebuilt cleanly.

### [2026-12-22] 100% Native HiDPI SVG Icon Rendering & Static PNG Asset Purge
- **Root Cause**: Non-recolorable icons in `dragon-shell` (desktop tiles, panel/bar/dock, Start Menu, Spotlight, context menus, Workspace Overview, and Alt+Tab Switcher) previously loaded fixed `32×32`/`40×40`/`56×56` pre-baked `.png` files, blitted at fractional coordinates without pixel-snapping or `CAIRO_FILTER_BEST`, and rasterized cached surfaces at `1×` logical size even on HiDPI (`cairo_scale > 1`) buffers. In addition, `themes/BesOS-icons/index.theme` listed `16x16..64x64` fixed PNG folders ahead of `scalable/`.
- **Vector-First Rendering Pipeline**:
  - **`dragon-common` (`src/cairo.rs`, `src/paths.rs`, `src/desktop_actions/launchers.rs`)**: Bound `cairo_get_source` and `cairo_pattern_set_filter` (`CAIRO_FILTER_BEST = 2`); replaced `resolve_icon_png` with `resolve_icon_svg` and `resolve_icon_best` (always preferring `<stem>.svg` with `.png` fallback strictly for third-party raster icons).
  - **`dragon-shell` (`src/icon_cache.rs`, `src/wallpaper.rs`, `src/wallpaper/rsvg.rs`, `src/render/*`, `src/desktop_items/discovery.rs`, `src/menu/ctx_builders.rs`, `src/workspaces/*`)**: Added `render_svg_file_scaled()`, `draw_cached_svg()`, and `draw_cached_icon()` with `IconCacheKind::SvgFile` (clamped up to `512px`), `effective_device_scale()` CTM detection (`target_sz * dev_scale`), physical pixel-grid coordinate snapping, 1:1 physical blit scaling, and `CAIRO_FILTER_BEST` fallback filtering across desktop tiles, Floating Bar/Taskbar/Dock, Start Menu, Spotlight, context menus, Workspace Overview, and Alt+Tab Switcher.
  - **`dragon-ui`, `dragon-tools`, `dragon-applets`**: Switched `weston.ini` sync, Lock Screen, Start Menu, Taskbar, Appearance/Display Settings, and all 8 GTK applets to resolve `.svg` icons directly (retaining runtime PNG fallback for third-party apps/photos).
- **Unused PNG Deletion & Scalable Theme**:
  - Generated transparent emblem SVGs `assets/icons/{besos-icon,besos-logo-light,besos-logo-dark}.svg` and synced all app SVGs into `themes/BesOS-icons/scalable/apps/`.
  - Deleted all 54 unused `.png` files in `assets/icons/` and all 120 fixed-size PNGs (`16x16`..`64x64`) in `themes/BesOS-icons/`, updated `index.theme` to `scalable/*`-only, and rebuilt `icon-theme.cache`.
- **Verification**: `./scripts/verify-dragon.sh` passed (`< 500` lines/file, `clippy -D warnings` 0 warnings, **242 passed, 0 failed**, including new 1×/2× HiDPI SVG rendering and zero-static-PNG regression tests); release workspace rebuilt cleanly.

### [2026-12-29] Lock GTK3 CSD Window Geometry Across Light/Dark, Solid/Glass & Active Border Toggles
- **Root Cause**: Switching `Light ↔ Dark` or `Solid ↔ Frosted Glass` changed `decoration`'s `box-shadow` blur/offset (`0 6px 20px` vs `0 8px 24px` vs `0 8px 26px` vs `0 8px 28px`), and toggling `Active Window Border` changed `decoration`'s `border` width (`1px` vs `2px`). Because GTK3 Wayland computes CSD shadow margins directly from `decoration` `box-shadow` extents + `margin` + `border`, each toggle resized the Wayland CSD buffer and shifted/resized the Appearance window (`+18×16px` on Dark, `+6×7px` on Glass).
- **Fix (`crates/dragon-ui/src/system_status/{gtk_css.rs, tests.rs}`, `crates/dragon-tools/src/bin/theme_manager/ui_appearance/css.rs`, `themes/gtk-{light,dark,glass-light,glass-dark}.css`)**:
  - Standardized `decoration` and `decoration:backdrop` across all 4 themes to identical `margin: 10px;` and `0 6px 20px` shadow extents (varying only RGBA color/opacity), and explicitly zeroed `margin: 0px;` on maximized/tiled/fullscreen/solid-csd decorations.
  - Kept `border: 1px solid` constant when `active_window_border` is enabled, rendering the second pixel of the 2px teal ring via a `0 0 0 1px {accent}` spread shadow strictly inside the `20px` blur extents (`0px` CSD geometry delta).
  - Locked `.dragon-seg-btn` active/inactive `font-weight: 600` in Appearance so segmented pill widths remain fixed on click.
  - Added regression assertions verifying identical CSD `margin`, `border-width`, and `0 6px 20px` shadow extents across all four themes + active-border mode.

### [2026-12-29] Zero-Scroll Default Window Sizing & Full-Visibility Layouts Across All GUI Apps
- **Objective**: Ensure every Dragon Desktop GUI window opens at a size where all buttons, tabs, controls, and full text are immediately visible without vertical or horizontal scrolling (while keeping `GtkScrolledWindow` wrappers intact for smaller resizing or tiling) and sits cleanly above the floating panel on `1280×800` displays.
- **Implementation Highlights**:
  - **GTK3 FFI Helper (`crates/dragon-ui/src/gtk_sys/gtk_ffi.rs`)**: Bound `gtk_entry_set_width_chars` so compact text inputs never inflate minimum row widths beyond their parent viewport.
  - **Display Settings (`crates/dragon-tools/src/bin/theme_manager/ui_window/display_window.rs`)**: Widened default size `860×620 → 980×620` and ellipsized monitor summary headers, eliminating left-edge horizontal clipping and horizontal scrollbars.
  - **Appearance (`crates/dragon-tools/src/bin/theme_manager/ui_appearance/window.rs`)**: Widened default size `820×610 → 880×610` and background list rail `210px → 265px` so wallpaper filenames display cleanly without truncation while preserving `0px` CSD resize stability.
  - **Taskbar & Dock Settings (`crates/dragon-tools/src/bin/taskbar/{gui/window.rs, gui/css.rs, wm_tab.rs}`)**: Sized to `840×645`, tightened section padding & preview monitor surface (`82px`), and compacted Tab 2 (`Window Anchoring & Tiling` — inline gap selector, paired Tile All / Restore Floating row, concise 4-line shortcut reference) so both tabs display all controls, preview, and footer buttons with zero scrolling.
  - **Start Menu (`crates/dragon-tools/src/bin/start_menu/{ui.rs, content.rs, css.rs}`)**: Sized rollout mode `620×540 → 640×585` (`3px` vertical sidebar button padding) so all 11 categories including `Recent Files` fit without clipping; widened Dock Launchpad `910×580 → 1020×585` with a 5-column (`142×92`) tile grid displaying all 17 built-in apps plus footer cleanly above the bottom bar.
  - **Redshift & Night Light (`crates/dragon-applets/src/bin/redshift/ui.rs`)**: Sized `480×520 → 560×610`, set `width_chars = 8` on Start/End schedule entries, eliminating left-edge text clipping and exposing full schedule inputs, status, and action buttons.
  - **Hardware Dashboard (`crates/dragon-applets/src/bin/hardware/ui.rs`)**: Sized `680×540 → 940×645` so all 6 tabs (`Overview` through `Proprietary Drivers`), the full Overview diagnostic summary, and both action buttons fit without scrolling or right-edge clipping.
  - **Camera (`crates/dragon-applets/src/bin/camera/gui/{window.rs, pages.rs}`)**: Sized `960×660 → 1040×645` and applied compact `.cam-compact-btn` styling to Gallery viewer controls so neither Camera (`Controls`, `Grid`, `Open Last Capture`) nor Gallery clips horizontally.
  - **System Monitor (`crates/dragon-applets/src/bin/system_monitor/gui.rs`)**: Widened `1020×640 → 1080×640` so the Memory KPI cache readout displays without truncation.
- **Verification**: `./scripts/verify-dragon.sh --offline` passed (all `.rs`/`.sh` files `< 500` lines, `cargo clippy -- -D warnings` 0 warnings, all unit tests passing), release workspace rebuilt, and all windows visually verified live inside QEMU on `1280×800`.

### [2026-12-29] Clean Icon-Free Headerbars & Terminal Glass Corner Fix
- **Icon-Free Headerbars (`crates/dragon-applets/src/bin/{system_monitor/gui.rs, editor/gui.rs, terminal/gui.rs}`)**: Removed the small `20–22px` app icons packed into the left side of centered-title `GtkHeaderBar` titlebars while preserving `gtk_window_set_icon_from_file` for panel/taskbar icons and `+` new-tab controls in Terminal.
- **Terminal Top-Corner Flip Fix (`crates/dragon-applets/src/bin/terminal/{config.rs, tests.rs}`)**: Removed the opaque `window.bes-term-window { background-color: {term_bg}; }` override so `dragon-terminal` inherits the active CSD `window` alpha on Wayland—preventing GTK3 from marking the surface opaque minus its `12×12px` rounded corner cutouts (which caused visible `12×12px` lighter corner flaps in Frosted Glass Light/Dark headerbars) while keeping the terminal interior (`.bes-term-notebook`, `.bes-term-body`, VTE canvas) 100% solid opaque.
- **Verification**: `./scripts/verify-dragon.sh --offline` passed (`0` clippy warnings, all tests including new Glass CSS regression assertions passing); live QEMU pixel verification confirmed `0` corner delta across Glass Light, Glass Dark, Solid Light, and Solid Dark.


### [2026-12-29] System-Wide Uniform Pill Window Body Buttons
- **Unified Pill Geometry (`999px`)**: Upgraded all window body action, toolbar, segmented, navigation, and dialog buttons from `8px` rounded rectangles to uniform `border-radius: 999px` pills with balanced horizontal padding across every Dragon Desktop window and theme:
  - **Base GTK3/GTK4 Theme & UI Kit (`crates/dragon-ui/src/{system_status/widgets_css.rs, gtk_sys/theme_sync.rs, theme_model/generator.rs}`, `themes/*.toml`, `themes/gtk-*.css`)**: Set `button:not(.titlebutton)`, `.bes-flat-btn`, `.accent-btn`, `.secondary-btn`, and `[button] corner_radius = 999` while explicitly preserving `combobox button:not(.titlebutton)` (`8px`, matching form entries), `spinbutton button:not(.titlebutton)` (`6px`), and `treeview header button:not(.titlebutton)` (`0px`).
  - **Per-App Stylesheets (`crates/dragon-tools/src/bin/{theme_manager/ui_appearance/css.rs, taskbar/gui/css.rs, power_menu/render.rs, session_lock/ui.rs, start_menu/css.rs}`, `crates/dragon-applets/src/bin/{editor/gui/css.rs, system_monitor/gui/css.rs, terminal/config.rs, camera/gui/window.rs}`)**: Updated all action, mode-choice, tab, toolbar, sidebar, badge, and footer buttons to uniform `999px` pills while keeping multi-line app tiles (`grid-tile-btn`, `appearance-row`) and process table rows/headers (`mon-proc-row`, `mon-col-hdr`) crisp.
- **Verification**: `./scripts/verify-dragon.sh --offline` passed (all `.rs`/`.sh` files `< 500` lines, `0` clippy warnings, all workspace unit tests passing); release workspace rebuilt.


### [2026-12-29] Appearance Toggle Switches, Uniform Pine-Teal `GtkSwitch` Styling & Always-On Dragon Spotlight
- **Appearance Toggle Switches (`crates/dragon-tools/src/bin/theme_manager/ui_appearance/{window.rs, browser.rs, callbacks.rs, css.rs}`, `tests/appearance_tests.rs`)**: Replaced the segmented-pill button pairs with three native `GtkSwitch` rows labeled **Dark Mode**, **Glass Mode**, and **Active Window Border** (all disabled by default), preserving instant live desktop preview and full `Cancel` revert.
- **Pine-Teal Toggle Switches (`crates/dragon-ui/src/{system_status/{widgets_css.rs, gtk_css.rs, tests.rs}, gtk_sys/theme_sync.rs}`, `themes/gtk-*.css`)**: Added full `switch`, `switch:checked`, `switch:checked:backdrop`, `switch:hover`, `switch image`, and `switch slider` CSS rules with `background-image: none;` and BesOS pine-teal (`#014D4E` Light / `#00A896` Dark), eliminating Adwaita's default blue `#3584e4` / `#185fb4` switch tracks and borders across apps like `dragon-panel` that embed `generate_besos_gtk_css()` directly.
- **Always-Enabled Dragon Spotlight (`crates/dragon-common/src/window_layout/{geometry.rs, tests.rs}`, `crates/dragon-wm/src/{keybindings.rs, commands.rs}`, `crates/dragon-tools/src/bin/{taskbar/wm_tab.rs, tile.rs}`)**: Enabled `Super+Space` Dragon Spotlight unconditionally (`WmConfig::default().spotlight_enabled = true`, ignoring legacy `spotlight_enabled = false`), removed the Spotlight toggle switch from Taskbar & Dock Settings (`wm_tab.rs`), and documented `Super + Space: Dragon Spotlight` in the shortcuts card.
- **Verification**: `./scripts/verify-dragon.sh --offline` passed (`< 500` lines/file, `0` clippy warnings, all workspace tests passing); release workspace rebuilt.

### [2026-12-29] Medium Default Panel/Icon Size & Glitch-Free Animated Auto-Hide
- **Medium Default Icon & Panel Size (`crates/dragon-ui/src/taskbar_config/model.rs`, `crates/dragon-common/src/window_layout/geometry.rs`, `crates/dragon-shell/src/{config.rs, config/loader.rs, config/geometry.rs}`)**: Switched `PanelSize::default()` and `TaskbarConfig::default()` from `Small` to `Medium` (`56px` Floating Bar / `38px` icons / `10px` floating margin; `72px` Taskbar & Dock / `60px` icons) and clamped non-floating slot hover dimensions cleanly within the panel thickness.
- **Glitch-Free Auto-Hide Architecture (`crates/dragon-shell/src/panel_autohide.rs`, `panel_sync.rs`, `render/panel.rs`, `pointer_motion.rs`, `pointer_button.rs`, `lib.rs`, `wl_listeners.rs`, `start_menu_hook.rs`, `quick_settings/hook.rs`, `ctx_menu_hook.rs`, `ws_overview_hook.rs`)**:
  - **Eliminated Edge Enter/Leave Strobe Loop**: In auto-hide mode, `panel_input_region_for()` now uses the full panel surface (`None`) across all modes (`FloatingBar`, `Taskbar`, `Dock`) and all four screen edges so expanding the bar never excludes the outer margin under the hovering pointer; also swallowed `wl_surface::set_input_region` (opcode `5`) from `weston-desktop-shell` so it can never overwrite the panel's input region.
  - **Grace Delay & Smooth 60 FPS Slide**: Added a `380ms` hide grace delay (`HideDelay`) plus `160ms` ease-out cubic Cairo slide-in / slide-out animation (`epoll_wait` timed wakeup with `0%` idle CPU) and replaced the opaque `6px` teal strip with a transparent `6px` edge hotzone featuring a subtle centered `2px` accent handle pill.
  - **Zero Subsurface Teleportation & Edge Coordinate Remapping**: Kept the panel stably pinned open whenever Start Menu, Quick Settings, Panel Context Menu, or Workspace Overview is open; added atomic `resync_open_panel_subsurfaces()` whenever the panel surface origin changes; and remapped `wl_pointer.enter` strip coordinates into expanded panel space on reveal.
- **Verification**: `./scripts/verify-dragon.sh --offline` passed (`< 500` lines/file, `0` clippy warnings, all workspace unit tests including new auto-hide lifecycle & input-region tests passing); live QEMU verified Medium default size and rock-solid auto-hide hover/grace/retract/Quick-Settings stability.

### [2026-12-29] Automatic Multi-Display Hotplug, Multi-Output Shell Isolation & Reliable Quick Settings Wi-Fi Control
- **Automatic Multi-Display Hotplug & Safe Modeset (`crates/dragon-wm/src/{abi.rs, keybindings.rs, display_control.rs, display_control/{state.rs, apply.rs, snapshot.rs}}`)**:
  - Updated `on_heads_changed()` to automatically detect newly plugged external monitors (HDMI, DisplayPort, VGA, DVI, USB-C DP Alt Mode, DisplayLink), enable them via `enable_head_with_fallback()` (stepping gracefully from requested/preferred EDID mode down through safe VESA/CEA fallbacks `1920x1080@60`..`800x600@60` when an older GPU's TMDS/CRTC clock cannot drive a 4K/high-refresh panel), arrange all enabled outputs horizontally without overlap via `layout_all_enabled_outputs()`, cleanly destroy outputs whose heads disconnect, and signal `dragon-shell` (`SIGUSR1`) to refresh wallpapers.
  - Bound `Super + P` (`KEY_P`) and `XF86Display` / `Fn + F8` (`KEY_SWITCHVIDEOMODE` = 227) to open `dragon-display --display-settings`.
- **Multi-Output Shell Isolation (`crates/dragon-shell/src/{multi_output.rs, lib.rs, state.rs, wl_listeners.rs, desktop_bg.rs}`)**:
  - Added dedicated per-output tracking in `multi_output.rs` so secondary displays never overwrite primary `bg_surface`/`panel_surface` or clobber `desktop_w`/`desktop_h`, desktop icons, or the Floating Bar. Secondary outputs render crisp centered scaled wallpapers (updated live on theme/wallpaper/display changes) and `1×1` transparent pass-through panel placeholders (preventing stock Weston's fallback gray panel bar).
- **Reliable Quick Settings Wi-Fi Toggle & Hard-Block Diagnostics (`crates/dragon-shell/src/{status.rs, quick_settings/{actions.rs, hook.rs, render.rs, tests.rs}}`, `crates/dragon-applets/src/bin/network/{config.rs, probe.rs, radio.rs}`)**:
  - Replaced raw `nmcli radio wifi` shell calls with `dragon-network --wifi-on` (enabling the radio, persisting `network.toml`, and launching Network Settings when disconnected so users can select an SSID immediately) and `dragon-network --wifi-off`; added pure-sysfs `wifi_radio_on` (`rfkill` + `network.toml`) status probing with clear Ethernet / Connected / On / Off tile states.
  - Unified `network.toml` config path under `dragon_common::paths::user_config_dir()` (mirroring legacy `~/.config/besos/network.toml`), added hardware rfkill hard-block detection (`is_wifi_hard_blocked()`) with explicit physical-switch guidance for older laptops, and added system D-Bus self-heal in `ensure_network_manager_running()`.
- **Verification**: `./scripts/verify-dragon.sh --offline` passed (all `.rs`/`.sh` files `< 500` lines, `0` clippy warnings under `-D warnings`, 245/245 unit tests passing including new hotplug classifier & Quick Settings Wi-Fi tests); rebuilt `--release` workspace and verified live in QEMU with dual-head `Virtual-1` + hotplugged `Virtual-2` rendering and Wi-Fi radio toggling.
