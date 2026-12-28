#!/usr/bin/env python3
"""
Dragon Desktop & BesOS Synced Brand Vector Generator (Modular Prism)
====================================================================
Generates:
  1. Dragon Desktop's official Modular Tiled 'D' + Floating Bottom Bar vectors:
       - `assets/backgrounds/dragon-desktop-logo-side-by-side.svg`
       - `assets/backgrounds/dragon-wallpaper-dark.svg` (4K 3840x2160)
       - `assets/backgrounds/dragon-wallpaper-light.svg` (4K 3840x2160)
       - `assets/icons/dragon-icon.svg`
       - `assets/icons/dragon-logo-light.svg`
       - `assets/icons/dragon-logo-dark.svg`
  2. Synced BesOS 3-Shade Teal Immutable Vault Core vectors (preserving BesOS
     fallback compatibility & wallpaper pixel-color test invariants):
       - `assets/backgrounds/besos-{icon,logo-dark,logo-light,logo-dark-pine,logo-white,logo-side-by-side}.svg`
       - `assets/backgrounds/besos-wallpaper-{dark,light}.svg` (4K 3840x2160)
       - `assets/icons/besos-{icon,logo-light,logo-dark}.svg`
       - `themes/BesOS-icons/scalable/apps/besos-{icon,logo-light,logo-dark}.svg`
"""

import math
import os

FONT_STACK = "'Bes Sans Serif', 'Plus Jakarta Sans', 'Inter', 'Liberation Sans', sans-serif"

DRAGON_LIGHT = ("#0B5563", "#00A896", "#2DD4BF")
DRAGON_DARK = ("#00A896", "#2DD4BF", "#99F6E4")

BESOS_LIGHT = ("#014D4E", "#00A896", "#2DD4BF")
BESOS_DARK = ("#00A896", "#2DD4BF", "#99F6E4")
BESOS_DARK_PINE = ("#014D4E", "#0B6B6B", "#00A896")


def _polar(cx: float, cy: float, r: float, deg: float) -> tuple[float, float]:
    rad = math.radians(deg)
    return cx + r * math.cos(rad), cy + r * math.sin(rad)


def _fmt(x: float, y: float) -> str:
    return f"{x:.2f},{y:.2f}"


def _rounded_polygon_path(pts: list[tuple[float, float]], r: float) -> str:
    n = len(pts)
    parts: list[str] = []
    for i in range(n):
        p_prev = pts[(i - 1) % n]
        p_curr = pts[i]
        p_next = pts[(i + 1) % n]
        v1 = (p_prev[0] - p_curr[0], p_prev[1] - p_curr[1])
        v2 = (p_next[0] - p_curr[0], p_next[1] - p_curr[1])
        l1 = math.hypot(*v1)
        l2 = math.hypot(*v2)
        cr = min(r, l1 * 0.45, l2 * 0.45)
        start = (p_curr[0] + v1[0] / l1 * cr, p_curr[1] + v1[1] / l1 * cr)
        end = (p_curr[0] + v2[0] / l2 * cr, p_curr[1] + v2[1] / l2 * cr)
        parts.append(f"M {_fmt(*start)}" if i == 0 else f"L {_fmt(*start)}")
        parts.append(f"Q {_fmt(*p_curr)} {_fmt(*end)}")
    parts.append("Z")
    return " ".join(parts)


def build_dragon_group(colors: tuple[str, str, str], transform: str) -> str:
    """Return an SVG <g> containing the Dragon Desktop Modular Tiled 'D' + Floating Bar."""
    c_pillar, c_top, c_bot = colors
    return (
        f'  <g transform="{transform}">\n'
        "    <!-- Left Vertical Master Pane -->\n"
        f'    <rect x="18" y="14" width="32" height="80" rx="10" fill="{c_pillar}" />\n'
        "    <!-- Upper-Right Curved Pane -->\n"
        f'    <path d="M 58,22 Q 58,14 66,14 L 80,14 A 30,30 0 0,1 110,44 L 110,45 Q 110,50 105,50 L 66,50 Q 58,50 58,42 Z" fill="{c_top}" />\n'
        "    <!-- Lower-Right Curved Pane -->\n"
        f'    <path d="M 58,66 Q 58,58 66,58 L 105,58 Q 110,58 110,63 L 110,64 A 30,30 0 0,1 80,94 L 66,94 Q 58,94 58,86 Z" fill="{c_bot}" />\n'
        "    <!-- Signature Detached Floating Panel Pill -->\n"
        f'    <rect x="26" y="103" width="76" height="12" rx="6" fill="{c_pillar}" />\n'
        "  </g>"
    )


def vault_paths_128() -> tuple[str, str, str]:
    """Return `(left_shield_d, right_shield_d, sealed_core_d)` for the BesOS Vault Core."""
    cx, cy = 64.0, 64.0
    r_out, r_mid, gap_x = 55.0, 39.0, 4.2
    left_d = _rounded_polygon_path(
        [
            (cx - gap_x, cy - r_out + 2.4),
            _polar(cx, cy, r_out, 210.0),
            _polar(cx, cy, r_out, 150.0),
            (cx - gap_x, cy + r_out - 2.4),
            (cx - gap_x, cy + r_mid - 2.4),
            _polar(cx, cy, r_mid, 150.0),
            _polar(cx, cy, r_mid, 210.0),
            (cx - gap_x, cy - r_mid + 2.4),
        ],
        4.8,
    )
    right_d = _rounded_polygon_path(
        [
            (cx + gap_x, cy - r_out + 2.4),
            _polar(cx, cy, r_out, -30.0),
            _polar(cx, cy, r_out, 30.0),
            (cx + gap_x, cy + r_out - 2.4),
            (cx + gap_x, cy + r_mid - 2.4),
            _polar(cx, cy, r_mid, 30.0),
            _polar(cx, cy, r_mid, -30.0),
            (cx + gap_x, cy - r_mid + 2.4),
        ],
        4.8,
    )
    core_outer = _rounded_polygon_path(
        [_polar(cx, cy, 29.0, a) for a in (-90.0, -30.0, 30.0, 90.0, 150.0, 210.0)],
        5.5,
    )
    core_hole = _rounded_polygon_path(
        [_polar(cx, cy, 11.5, a) for a in (-90.0, -30.0, 30.0, 90.0, 150.0, 210.0)],
        2.2,
    )
    return left_d, right_d, f"{core_outer} {core_hole}"


def build_vault_group(teals: tuple[str, str, str], transform: str) -> str:
    c_left, c_right, c_core = teals
    left_d, right_d, core_d = vault_paths_128()
    return (
        f'  <g transform="{transform}">\n'
        f'    <path d="{left_d}" fill="{c_left}" />\n'
        f'    <path d="{right_d}" fill="{c_right}" />\n'
        f'    <path fill-rule="evenodd" d="{core_d}" fill="{c_core}" />\n'
        "  </g>"
    )


def render_square_svg(
    group_fn,
    colors: tuple[str, str, str],
    bg_color: str,
    label: str,
    rx: int = 96,
    scale: float = 2.85,
) -> str:
    if bg_color:
        bg_elem = f'  <rect width="512" height="512" rx="{rx}" fill="{bg_color}" />\n'
        pad = (512.0 - 128.0 * scale) / 2.0
        transform = f"translate({pad:.1f}, {pad:.1f}) scale({scale:.2f})"
    else:
        bg_elem = ""
        transform = "scale(4.0)"
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="100%" height="100%" '
        f'role="img" aria-label="{label}">\n'
        f"{bg_elem}"
        f"{group_fn(colors, transform)}\n"
        "</svg>\n"
    )


def render_wallpaper_svg(group_fn, bg_color: str, colors: tuple[str, str, str], label: str) -> str:
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 3840 2160" width="100%" height="100%" '
        f'role="img" aria-label="{label}">\n'
        f'  <rect width="3840" height="2160" fill="{bg_color}" />\n'
        f'{group_fn(colors, "translate(1920, 1080) scale(10.8) translate(-64, -64)")}\n'
        "</svg>\n"
    )


def render_side_by_side_svg(
    group_fn,
    light_cols: tuple[str, str, str],
    dark_cols: tuple[str, str, str],
    wordmark: str,
    subtext: str,
    title_size: int = 48,
) -> str:
    left_grp = group_fn(light_cols, "translate(128, 78) scale(2.0)")
    right_grp = group_fn(dark_cols, "translate(640, 78) scale(2.0)")
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 512" width="100%" height="100%" '
        f'role="img" aria-label="{wordmark} Side-by-Side Light and Dark Banner">\n'
        '  <rect x="0" y="0" width="512" height="512" fill="#F4F6F9" />\n'
        '  <rect x="512" y="0" width="512" height="512" fill="#1A1F26" />\n'
        '  <line x1="512" y1="0" x2="512" y2="512" stroke="#343D4B" stroke-width="2" />\n'
        f"{left_grp}\n"
        f'  <text x="256" y="406" text-anchor="middle" font-family="{FONT_STACK}" font-size="{title_size}" font-weight="700" letter-spacing="-0.02em" fill="#0F172A">{wordmark}</text>\n'
        f'  <text x="256" y="438" text-anchor="middle" font-family="{FONT_STACK}" font-size="15" font-weight="600" letter-spacing="0.12em" fill="#475569">{subtext}</text>\n'
        f"{right_grp}\n"
        f'  <text x="768" y="406" text-anchor="middle" font-family="{FONT_STACK}" font-size="{title_size}" font-weight="700" letter-spacing="-0.02em" fill="#F4F6F9">{wordmark}</text>\n'
        f'  <text x="768" y="438" text-anchor="middle" font-family="{FONT_STACK}" font-size="15" font-weight="600" letter-spacing="0.12em" fill="#94A3B8">{subtext}</text>\n'
        "</svg>\n"
    )


def write_text(path: str, content: str) -> None:
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(content)
    print(f"  [✓] Generated SVG: {path}")


def main() -> None:
    assets_dir = os.path.dirname(os.path.abspath(__file__))
    bg_dir = os.path.join(assets_dir, "backgrounds")
    icons_dir = os.path.join(assets_dir, "icons")
    theme_apps = os.path.normpath(
        os.path.join(assets_dir, "..", "themes", "BesOS-icons", "scalable", "apps")
    )

    # 1. Dragon Desktop Official Modular Tiled 'D' + Floating Bar Assets
    write_text(
        os.path.join(bg_dir, "dragon-desktop-logo-side-by-side.svg"),
        render_side_by_side_svg(
            build_dragon_group,
            DRAGON_LIGHT,
            DRAGON_DARK,
            "Dragon Desktop",
            "LIGHTWEIGHT WAYLAND SHELL",
            title_size=44,
        ),
    )
    write_text(
        os.path.join(bg_dir, "dragon-wallpaper-dark.svg"),
        render_wallpaper_svg(build_dragon_group, "#1A1F26", DRAGON_DARK, "Dragon Desktop Dark Wallpaper"),
    )
    write_text(
        os.path.join(bg_dir, "dragon-wallpaper-light.svg"),
        render_wallpaper_svg(build_dragon_group, "#F4F6F9", DRAGON_LIGHT, "Dragon Desktop Light Wallpaper"),
    )
    for name, cols in [
        ("dragon-icon.svg", DRAGON_LIGHT),
        ("dragon-logo-light.svg", DRAGON_LIGHT),
        ("dragon-logo-dark.svg", DRAGON_DARK),
    ]:
        write_text(
            os.path.join(icons_dir, name),
            render_square_svg(build_dragon_group, cols, "", "Dragon Desktop Logo"),
        )

    # 2. Synced BesOS 3-Shade Teal Immutable Vault Core Assets
    write_text(
        os.path.join(bg_dir, "besos-icon.svg"),
        render_square_svg(build_vault_group, BESOS_LIGHT, "", "BesOS Logo"),
    )
    write_text(
        os.path.join(bg_dir, "besos-logo-dark.svg"),
        render_square_svg(build_vault_group, BESOS_DARK, "#1E232B", "BesOS Dark Logo"),
    )
    write_text(
        os.path.join(bg_dir, "besos-logo-light.svg"),
        render_square_svg(build_vault_group, BESOS_LIGHT, "#F4F6F9", "BesOS Light Logo"),
    )
    write_text(
        os.path.join(bg_dir, "besos-logo-dark-pine.svg"),
        render_square_svg(build_vault_group, BESOS_DARK_PINE, "#1E232B", "BesOS Dark Pine Logo"),
    )
    write_text(
        os.path.join(bg_dir, "besos-logo-white.svg"),
        render_square_svg(build_vault_group, BESOS_LIGHT, "#FFFFFF", "BesOS White Logo"),
    )
    write_text(
        os.path.join(bg_dir, "besos-logo-side-by-side.svg"),
        render_side_by_side_svg(
            build_vault_group,
            BESOS_LIGHT,
            BESOS_DARK,
            "BesOS",
            "IMMUTABLE · OFFLINE · RUST",
        ),
    )
    write_text(
        os.path.join(bg_dir, "besos-wallpaper-dark.svg"),
        render_wallpaper_svg(build_vault_group, "#424952", BESOS_DARK, "BesOS Dark Wallpaper"),
    )
    write_text(
        os.path.join(bg_dir, "besos-wallpaper-light.svg"),
        render_wallpaper_svg(build_vault_group, "#A3AABE", BESOS_LIGHT, "BesOS Light Wallpaper"),
    )
    for name, cols in [
        ("besos-icon.svg", BESOS_LIGHT),
        ("besos-logo-light.svg", BESOS_LIGHT),
        ("besos-logo-dark.svg", BESOS_DARK),
    ]:
        svg = render_square_svg(build_vault_group, cols, "", "BesOS Logo")
        write_text(os.path.join(icons_dir, name), svg)
        if os.path.isdir(theme_apps):
            write_text(os.path.join(theme_apps, name), svg)


if __name__ == "__main__":
    main()
