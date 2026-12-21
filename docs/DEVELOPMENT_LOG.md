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
