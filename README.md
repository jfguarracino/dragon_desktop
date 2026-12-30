# Dragon Desktop

<p align="center">
  <img src="assets/backgrounds/dragon-desktop-logo-side-by-side.svg" alt="Dragon Desktop Logo" width="480" />
</p>

**A modern, ultra-lightweight Wayland desktop environment built in Rust on Weston, Cairo, and GTK3.**

Extracted from [BesOS](https://github.com/jfguarracino/BesOS) as an independent desktop environment so any Debian, Ubuntu, Arch, or Fedora user can install or preview Dragon without a full OS image — while remaining BesOS's upstream default desktop core.

---

## Architecture & Workspace Layout

Every `.rs` and shell file is structured into cohesive single-responsibility modules strictly **under 500 lines**.

```text
dragon_desktop/
├── Cargo.toml                      # Root Cargo workspace manifest
├── crates/
│   ├── dragon-common/              # Shared paths, Cairo/POSIX FFI, IPC, tiling solver, icon recoloring & app catalog
│   ├── dragon-shell/               # libdragon_shell.so — panel/dock, menus, desktop icons, status & wallpaper hook
│   ├── dragon-wm/                  # libdragon_wm.so — Weston WM hook: tiling, workspaces, shortcuts, display & redshift
│   ├── dragon-terminal-hook/       # libdragon_terminal_hook.so — optional weston-terminal fallback decorator
│   ├── dragon-ui/                  # Shared GTK3 FFI, theme model, panel config & system status library
│   ├── dragon-tools/               # Core DE tools: dragon-appearance, dragon-panel, dragon-tile, dragon-power, dragon-lock, dragon-start-menu
│   └── dragon-applets/             # Optional utility applets: terminal, audio, network, bluetooth, redshift, system-monitor, hardware, editor, camera
├── themes/                         # Canonical TOML specs, generated GTK3/4 CSS (solid + glass) & icon theme assets
├── layout/                         # Default Weston, panel, shortcut, workspace & window-control configs
├── assets/                         # Icons, wallpapers & typography
├── session/                        # Non-invasive Wayland session entry, launcher & nested dragon-preview script
├── packaging/                      # Standalone Linux distro recipes (debian/, arch/PKGBUILD, fedora/*.spec)
├── scripts/                        # Prefix/DESTDIR installer (install.sh) & automated quality gate (verify-dragon.sh)
└── docs/                           # DEVELOPMENT_LOG.md and USER_MANUAL.md
```

---

## Design Direction (Locked Phase 0 Decisions)

- **Tonal Palette & System Accent Colors**: Bright Alabaster Mist Light (`#F4F6F9` base, `#FFFFFF` cards, `#E7ECF2` chrome, `#D4DCE6` hairline) & Deep Slate-Ink Dark (`#1A1F26` base, `#222832` cards, `#2B3340` controls, `#343D4B` hairline) with customizable system-wide accent colors (**Teal (Default)**, **Red**, **Orange**, **Yellow**, **Green**, **Blue**, **Purple**, **Pink**, and **Gray** via the **Color** picker in `dragon-appearance` — automatically using deep rich shades in Light Mode and lighter luminous shades in Dark Mode), plus a 100% opaque terminal canvas (`#1A1F26` Light / `#14181E` Dark).
- **Floating Panel (Auto-Docks on Maximize)**: `56px` Medium detached bottom bar (`38px` icons, `10px` outer margin, `14px` corner radius, `1px` specular highlight) that automatically flattens edge-to-edge when any visible window is maximized, paired with smooth debounced auto-hide (`380ms` grace delay + `160ms` ease-out cubic slide), interactive morphing workspace pills (`[ ━━ • • • ]`, click & scroll-wheel switching), borderless taskbar items with a `3px` accent focus underline, a `16px`-rounded Floating Start Menu (unified tonal sheet, full-width top pill search bar, minimalist footer), and a unified Status Pill (`[ Volume · Network · Battery | Clock ]`) opening the **Quick Settings Popover** (2×2 Wi-Fi / Bluetooth / Night Light / Dark Mode toggles, Glass chip, live Volume & Brightness sliders, and Battery / Settings / Lock / Power footer) — with Classic Edge-to-Edge `taskbar` and `dock` modes selectable via `dragon-panel`.
- **Window Controls & Headerbars**: Unified borderless headerbars matching the window canvas, minimalist ghost glyphs (`— □ ×`) with soft circular hover targets using the active system accent color on Close hover, and toggle switches + Aronnax-style Accent Color picker in `dragon-appearance`.
- **Tiling & Power Features**: Breathable `8px` default tiling and snap gaps (auto-`0px` flush when maximized), always-enabled `Super+Space` centered Dragon Spotlight launcher, and opt-in `2px` teal active-window border (`dragon-appearance` **Active Window Border** toggle switch, off by default).
- **Zero-GPU Frosted Glass**: One-time 3-pass separable box blur (`2x`-downscaled ARGB32 cache rebuilt only on wallpaper load or display resize) crop-blitted directly behind the Panel, Start Menu, Quick Settings Popover, and Spotlight in Glass mode (`0%` per-frame GPU shader cost — identical visual depth on Pixman software VMs).

---

## Quick Start

### Prerequisites
- Rust toolchain (`rustc >= 1.70`, `cargo`, `clippy`)
- `weston`, `pkg-config`, `libgtk-3-dev`, `libgdk-pixbuf-2.0-dev`, `librsvg2-2`, `libvte-2.91-0`, `libv4l-dev`, `libxkbcommon0`

### Build & Verify
```bash
# Run full quality, modularity (<500 lines), shell, clippy (-D warnings), and unit-test gate
./scripts/verify-dragon.sh

# Build optimized release libraries and tools
cargo build --release --workspace
```

### Safe 1-Command Preview (No System Changes)
```bash
# Launch Dragon inside a nested 1280x800 Weston window with isolated temp config
./session/dragon-preview

# Test software rendering (Pixman) or dark mode
./session/dragon-preview --renderer pixman --theme solid-dark
```

### Install System-Wide (Non-Invasive)
```bash
# Inspect install plan first
./scripts/install.sh --dry-run

# Install full suite (or pass --core-only to omit optional dragon-applets)
sudo ./scripts/install.sh
```
Dragon installs `/usr/share/wayland-sessions/dragon.desktop` and launches Weston via `dragon-session` + `[shell] client=dragon-desktop-shell` without ever overwriting `/usr/bin/weston` or `/usr/libexec/weston-desktop-shell`.

### Distribution Packaging & `libweston` ABI Safety Guard
- **Standalone Recipes (`packaging/`)**: Ready-to-build split recipes (`dragon-desktop` core + optional `dragon-applets`) for **Debian / Ubuntu** (`packaging/debian/{control,rules,changelog,copyright}`), **Arch Linux** (`packaging/arch/PKGBUILD`), and **Fedora** (`packaging/fedora/dragon-desktop.spec`).
- **Runtime `libweston` ABI Guard (`dragon-wm`)**: Before hooking private `libweston-13` struct offsets, `libdragon_wm.so` probes `/proc/self/maps` and host architecture. On unsupported `libweston` major versions (e.g., `libweston-12` or `libweston-14`) or non-`x86_64` hosts, it logs a clear diagnostic and safely passes through to stock Weston without crashing (set `DRAGON_WM_ALLOW_UNVERIFIED_ABI=1` only when porting offsets to a new Weston release).
- **BesOS & Aronnax Integration**: BesOS's ISO/profile pipeline automatically consumes a built sibling checkout (`DRAGON_DESKTOP_DIR`, defaulting to `../dragon_desktop`), and [Aronnax](https://github.com/jfguarracino/Aronnax) watches `DRAGON_CONFIG_DIR` / `~/.config/dragon/active-theme.toml` live with automatic fallback to `~/.config/besos`.

---

## Documentation & License

- **User Guide**: [docs/USER_MANUAL.md](docs/USER_MANUAL.md)
- **Engineering Log**: [docs/DEVELOPMENT_LOG.md](docs/DEVELOPMENT_LOG.md)
- **Design Proposal**: [dragon_ui_proposal.pdf](dragon_ui_proposal.pdf)
- **License**: GNU General Public License v3.0 ([LICENSE](LICENSE))
