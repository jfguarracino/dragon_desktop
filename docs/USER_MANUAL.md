# Dragon Desktop — User Manual

Welcome to **Dragon Desktop**, a lightweight Wayland desktop environment engineered in Rust on Weston, Cairo, and GTK3, branded with the official Modular Prism **Tiled `D` + Floating Bar** emblem across the floating launcher button, Start Menu, Lock Screen, and 4K vector wallpapers.

---

## 1. Trying Dragon Safely (`dragon-preview`)

You can test-drive Dragon inside a nested window on any Linux desktop (Wayland or X11) without modifying your host configuration:

```bash
cargo build --release --workspace
./session/dragon-preview
```

Useful preview flags:
- `--renderer pixman` or `--renderer gl` — force software Pixman or OpenGL rendering.
- `--width 1440 --height 900` — set nested window geometry.
- `--theme solid-light|solid-dark|glass-light|glass-dark` — pick initial theme preset.
- `--debug` — run against `target/debug` artifacts.
- `--dry-run` — print resolved paths and Weston invocation without launching.

All temporary preview configuration lives under `/tmp/dragon-preview-<uid>` and leaves `$HOME/.config` untouched.

---

## 2. Installing & Logging Into a Full Session

```bash
cargo build --release --workspace
sudo ./scripts/install.sh
```

Options:
- `--prefix /usr` — change install prefix (default `/usr/local`).
- `--destdir /path/to/stage` — stage files for distribution packaging.
- `--core-only` — install core DE hooks and settings tools without optional `dragon-applets`.
- `--dry-run` — preview all install operations before copying files.

After installation, select **Dragon** from your display manager (GDM, SDDM, or LightDM), or run `dragon-session` from a TTY.

### Distribution Packaging (`packaging/`)
Split packages (`dragon-desktop` core + optional `dragon-applets`) are included for major Linux distributions:
- **Debian / Ubuntu**: copy `packaging/debian` to `debian/` and build with `dpkg-buildpackage -us -uc`.
- **Arch Linux**: copy `packaging/arch/PKGBUILD` and build with `makepkg -si`.
- **Fedora**: build with `rpmbuild -ba packaging/fedora/dragon-desktop.spec`.

### Runtime `libweston` ABI Safety Guard
`libdragon_wm.so` is verified against `x86_64` + **`libweston-13`**. At compositor startup it checks `/proc/self/maps`; if another `libweston` major version or architecture is detected, `libdragon_wm.so` automatically enters safe pass-through mode so stock Weston continues running stably without struct-offset corruption. Developers updating offsets for a newer Weston release can opt in with `DRAGON_WM_ALLOW_UNVERIFIED_ABI=1`.

---

## 3. Configuration Paths & Environment Variables

Dragon stores user preferences under `$HOME/.config/dragon` by default and automatically falls back to `$HOME/.config/besos` when migrating an existing BesOS profile.

| Variable | Purpose |
| :--- | :--- |
| `DRAGON_CONFIG_DIR` | Overrides the configuration directory (takes priority over `BESOS_CONFIG_DIR`). |
| `DRAGON_DATA_DIR` | Overrides icon and wallpaper search root (checks `icons/` and `backgrounds/`). |
| `DRAGON_WM_SOCK` | Overrides the compositor IPC datagram socket path. |
| `DRAGON_SPOTLIGHT_PATH` | Overrides the runtime Spotlight trigger sequence file path. |
| `DRAGON_WM_LIB` / `DRAGON_SHELL_LIB` | Explicit paths to `libdragon_wm.so` and `libdragon_shell.so`. |
| `DRAGON_WM_ALLOW_UNVERIFIED_ABI` | Set to `1` to bypass the `x86_64` + `libweston-13` ABI safety guard (developers only). |

---

## 4. Core Tools & Optional Applets

### Core DE Tools (`dragon-tools`)
- **`dragon-appearance`** (`dragon-display`, `dragon-theme-manager`): Compact, zero-scroll Appearance settings with a pinned `Cancel` / `Apply` / `Save` footer, toggle switches for **Dark Mode**, **Glass Mode**, and **Active Window Border** (all disabled by default), and an Aronnax-style **Accent Color** pill button (`Color · <Name>`) opening a 3×3 picker (**Teal (Default)**, **Red**, **Orange**, **Yellow**, **Green**, **Blue**, **Purple**, **Pink**, and **Gray**). Selecting any accent color replaces every instance of the default teal system-wide in real time (GTK switches/buttons/menus, active window border, Floating Bar / Taskbar / Dock, Quick Settings, native system SVG icons, built-in SVG wallpapers, terminal cursor/chrome, and Aronnax `Default` folders), automatically shifting to lighter, luminous shades whenever Dark Mode is enabled. Flipping any toggle switch or picking an accent color updates the running desktop live immediately before clicking **Save**, while **Cancel** cleanly reverts all live toggles, accent changes, and applied wallpapers back to your saved baseline. Also includes a wallpaper file browser & preview pane plus automatic multi-monitor **Display Settings** (`Super + P` / `Fn + F8` / `XF86Display`) — connecting an external HDMI, DisplayPort, VGA, DVI, USB-C, or DisplayLink monitor automatically enables and extends it beside your primary screen with safe resolution fallback and clean secondary wallpaper rendering (no duplicate panels or clobbered desktop icons).
  - CLI examples:
    - `dragon-appearance --status` — inspect active theme, surface style, accent color, active-border state, and wallpaper.
    - `dragon-appearance --set solid-light|solid-dark|glass-light|glass-dark` (also accepts `dragon-light`, `dragon-dark`, `dragon-glass-light`, `dragon-glass-dark`; combinable with `--accent <COLOR>`).
    - `dragon-appearance --accent teal|red|orange|yellow|green|blue|purple|pink|gray` — switch the system accent color live while preserving Light/Dark, Glass, and active-border settings (automatically using lighter shades in Dark Mode).
    - `dragon-appearance --glass true|false` — switch Solid vs. Frosted Glass while preserving Light/Dark, accent color, and active-border state.
    - `dragon-appearance --toggle-mode` / `--toggle-glass` — atomically flip Light ↔ Dark or Solid ↔ Frosted Glass (used live by Quick Settings) while preserving your chosen accent color.
    - `dragon-appearance --active-border true|false` — toggle the opt-in `2px` accent active-window focus ring.
- **`dragon-panel`**: Switch between **Floating Bar** (`floating`, default Medium `56px` bar with `38px` icons and `10px` outer margin that auto-docks edge-to-edge on maximize), **Taskbar** (`taskbar`, classic edge-to-edge), and **Dock** (`dock`, centered floating island), plus edge placement (`bottom`, `top`, `left`, `right`), size preset (`small`, `medium` default, `large`), and smooth debounced auto-hide behavior (`380ms` grace delay + `160ms` ease-out cubic slide with a subtle centered edge indicator pill).
  - CLI examples:
    - `dragon-panel --status` — inspect active panel mode, border, size, and corner radius.
    - `dragon-panel --mode floating|taskbar|dock --position bottom|top|left|right` — apply panel mode & placement live.
    - `dragon-panel --reset` — reset to the default Medium (`56px`) Floating Bottom Bar.
  - Panel workspace pills (`[ ━━ • • • ]`): click an inactive dot to switch workspaces, click the active capsule (or middle-click the pill strip) to toggle the panoramic Workspace Overview, or scroll the mouse wheel over the pills to step between workspaces.
  - **Unified Status Pill & Quick Settings Popover**: click the right-hand status pill (`[ Volume · Network · Battery | Clock ]`, or top-right status pill in Dock mode) to open the `16px`-rounded Quick Settings card:
    - **2×2 Toggles**: **Wi-Fi** (enables radio via `dragon-network --wifi-on` and opens Network Settings when disconnected, or disables radio cleanly via `dragon-network --wifi-off`; warns clearly if a physical laptop Wi-Fi switch is hard-blocking the radio), **Bluetooth**, **Night Light** (`3400K` warm / `6500K` off), and **Dark Mode** (right-click Wi-Fi, Bluetooth, or Volume to open its full applet).
    - **Frosted Glass Chip**: 1-click toggle between Solid and zero-GPU pre-blurred Frosted Glass surfaces.
    - **Live Sliders**: click, drag, or scroll over the **Volume** (with mute button) and **Brightness** (`10%–100%`) sliders for instant adjustment.
    - **Footer**: live Battery/AC readout alongside **Appearance Settings**, **Lock Screen**, and **Power** icon buttons.
- **`dragon-tile`**: CLI control for tiling all open windows, toggling Auto-Tile, adjusting breathable tile/snap gaps (`8px` default; automatically `0px` flush when maximized), and launching the always-enabled `Super+Space` centered **Dragon Spotlight** launcher.
  - CLI examples:
    - `dragon-tile status` — inspect `auto_tile`, `tile_gap`, `spotlight_enabled` (always `true`), and compositor socket state.
    - `dragon-tile gap 8` — set tiling & snap gap in pixels (`0..32`; maximized windows always collapse to `0px`).
    - `dragon-tile spotlight open|status` — immediately open Dragon Spotlight or print its enabled status.
- **`dragon-power`**: Session power dialog (Suspend, Hibernate, Restart, Shut Down) using `loginctl`/`systemctl` with seamless BesOS `bes-sys-op` support when present.
- **`dragon-lock`**: Native Wayland session lock screen.
- **`dragon-start-menu`**: Application launcher trigger / fallback overview. In Floating Bar and Taskbar modes, `Super` opens the detached `16px`-rounded **Floating Start Menu** with a full-width top pill search bar, unified tonal surfaces, active teal category pills, and a minimalist Lock/Power footer.

### Optional Utility Applets (`dragon-applets`)
- `dragon-terminal` (GTK3 + VTE opaque Bash terminal)
- `dragon-audio`, `dragon-network`, `dragon-bluetooth`, `dragon-redshift`
- `dragon-system-monitor`, `dragon-hardware`, `dragon-editor`, `dragon-camera`

---

## 5. Default Keyboard Shortcuts

| Shortcut | VM-Safe Alias | Action |
| :--- | :--- | :--- |
| `Super` | `Ctrl + Esc` / `Alt + F1` | Toggle Start Menu |
| `Super + Space` | — | Dragon Spotlight centered launcher (always enabled) |
| `Super + E` | `Ctrl + Alt + E` | Launch File Manager (`aronnax`) |
| `Super + T` | `Ctrl + Alt + T` | Launch Terminal |
| `Super + L` | `Ctrl + Alt + L` | Lock Screen |
| `Super + D` | `Ctrl + Alt + D` | Show Desktop |
| `Super + P` | `XF86Display` (`Fn + F8`) | Open Display Settings (multi-monitor extend/mirror/scale) |
| `Alt + Tab` | `Ctrl + Alt + Tab` / `Alt + Esc` | Switch open windows |
| `Super + Arrows` | `Super + Alt + Arrows / 1–4` | Snap / anchor active window to half or quadrant |
| `Super + G` | — | Tile all open windows on current workspace |
| `Super + Shift + T` | — | Toggle Auto-Tile mode |
| `Super + M` | `Alt + F10` | Maximize / restore active window |
| `Alt + F9` | — | Minimize active window |
| `Alt + F4` / `Super + Q` | — | Close active window |
| `Ctrl + Alt + Left / Right / 1–4` | — | Switch between 4 virtual workspaces |
| `Ctrl + Alt + Up` / `Down` | — | Open / close panoramic Workspace Overview |
| `Ctrl + Shift + Esc` | — | Open System Monitor |
| `Ctrl + Alt + Del` | — | Open Power Menu |
