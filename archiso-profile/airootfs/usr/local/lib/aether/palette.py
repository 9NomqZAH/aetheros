#!/usr/bin/env python3
"""
AetherOS Perceptual Palette & Dynamic Theme Engine (Pywal Alternative)
Uses Python stdlib + Pillow (official Arch extra) with WCAG contrast enforcement,
tonal surface synthesis, and full GTK2/GTK3/GTK4/Quickshell/Hyprland/Rofi/Kitty sync.
"""

from __future__ import annotations

import argparse
import colorsys
import json
import math
import os
import pathlib
from typing import Dict, List, Tuple

from PIL import Image


def clamp(v: float, lo: float = 0.0, hi: float = 1.0) -> float:
    return max(lo, min(hi, v))


def rgb_to_hex(rgb: Tuple[int, int, int]) -> str:
    return "#{:02x}{:02x}{:02x}".format(
        max(0, min(255, int(round(rgb[0])))),
        max(0, min(255, int(round(rgb[1])))),
        max(0, min(255, int(round(rgb[2])))),
    )


def hex_to_rgb(h: str) -> Tuple[int, int, int]:
    h = h.lstrip("#")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


def hsl_to_rgb(h: float, s: float, l: float) -> Tuple[int, int, int]:
    r, g, b = colorsys.hls_to_rgb(h % 1.0, clamp(l), clamp(s))
    return int(round(r * 255)), int(round(g * 255)), int(round(b * 255))


def rgb_to_hsl(rgb: Tuple[int, int, int]) -> Tuple[float, float, float]:
    r, g, b = rgb[0] / 255.0, rgb[1] / 255.0, rgb[2] / 255.0
    h, l, s = colorsys.rgb_to_hls(r, g, b)
    return h, s, l


def mix_rgb(c1: Tuple[int, int, int], c2: Tuple[int, int, int], t: float) -> Tuple[int, int, int]:
    t = clamp(t)
    return (
        int(round(c1[0] * (1.0 - t) + c2[0] * t)),
        int(round(c1[1] * (1.0 - t) + c2[1] * t)),
        int(round(c1[2] * (1.0 - t) + c2[2] * t)),
    )


def relative_luminance(rgb: Tuple[int, int, int]) -> float:
    def lin(c: int) -> float:
        x = c / 255.0
        return x / 12.92 if x <= 0.03928 else ((x + 0.055) / 1.055) ** 2.4

    r, g, b = lin(rgb[0]), lin(rgb[1]), lin(rgb[2])
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast_ratio(c1: Tuple[int, int, int], c2: Tuple[int, int, int]) -> float:
    l1 = relative_luminance(c1)
    l2 = relative_luminance(c2)
    hi, lo = max(l1, l2), min(l1, l2)
    return (hi + 0.05) / (lo + 0.05)


def ensure_contrast(
    fg: Tuple[int, int, int], bg: Tuple[int, int, int], min_ratio: float, lighter: bool
) -> Tuple[int, int, int]:
    h, s, l = rgb_to_hsl(fg)
    cur = fg
    for _ in range(40):
        if contrast_ratio(cur, bg) >= min_ratio:
            return cur
        l = clamp(l + (0.025 if lighter else -0.025), 0.05, 0.96)
        cur = hsl_to_rgb(h, s, l)
    return cur


def hue_distance(h1: float, h2: float) -> float:
    d = abs(h1 - h2)
    return min(d, 1.0 - d)


def extract_clusters(image_path: pathlib.Path, max_colors: int = 24) -> List[Tuple[Tuple[int, int, int], int]]:
    with Image.open(image_path) as img:
        rgb_img = img.convert("RGB")
        rgb_img.thumbnail((160, 160), Image.Resampling.LANCZOS)
        quantized = rgb_img.quantize(colors=max_colors, method=Image.Quantize.MEDIANCUT)
        palette = quantized.getpalette() or []
        counts = quantized.getcolors() or []

    clusters: List[Tuple[Tuple[int, int, int], int]] = []
    for count, idx in counts:
        base = idx * 3
        if base + 2 < len(palette):
            rgb = (palette[base], palette[base + 1], palette[base + 2])
            clusters.append((rgb, count))
    clusters.sort(key=lambda item: item[1], reverse=True)
    return clusters


def generate_palette(image_path: pathlib.Path, mode: str = "dark") -> Dict[str, str]:
    clusters = extract_clusters(image_path)
    if not clusters:
        clusters = [((122, 162, 247), 100), ((187, 154, 247), 80), ((15, 17, 26), 120)]

    # Score candidate accent colors by chroma, perceptual mid-luminance, and coverage
    scored: List[Tuple[float, Tuple[int, int, int], float]] = []
    for rgb, count in clusters:
        h, s, l = rgb_to_hsl(rgb)
        if s < 0.14 or l < 0.12 or l > 0.88:
            continue
        lum_weight = 1.0 - abs(l - 0.56) * 1.4
        score = (s ** 1.35) * max(0.15, lum_weight) * math.log(count + 2.0)
        scored.append((score, rgb, h))

    scored.sort(key=lambda x: x[0], reverse=True)

    # Dominant tint hue (fallback to vibrant accent hue, or TokyoNight blue)
    dom_rgb = clusters[0][0]
    dom_h, dom_s, _ = rgb_to_hsl(dom_rgb)
    if scored:
        accent_raw = scored[0][1]
        accent_h, accent_s, accent_l = rgb_to_hsl(accent_raw)
        if dom_s < 0.12:
            dom_h = accent_h
    else:
        accent_h, accent_s, accent_l = 0.61, 0.78, 0.66
        accent_raw = hsl_to_rgb(accent_h, accent_s, accent_l)

    # Pick distinct secondary accent (>= 30 deg hue separation or synthesized)
    accent_alt_raw = None
    for _, rgb, h in scored[1:]:
        if hue_distance(h, accent_h) >= 0.09:
            accent_alt_raw = rgb
            break
    if accent_alt_raw is None:
        accent_alt_raw = hsl_to_rgb((accent_h + 0.14) % 1.0, clamp(accent_s, 0.45, 0.85), 0.66)

    is_dark = mode != "light"
    tint_sat = clamp(dom_s * 0.45, 0.12, 0.34)

    if is_dark:
        bg_base_rgb = hsl_to_rgb(dom_h, tint_sat, 0.065)
        bg_surface_rgb = hsl_to_rgb(dom_h, tint_sat * 0.95, 0.105)
        bg_elevated_rgb = hsl_to_rgb(dom_h, tint_sat * 0.90, 0.150)
        bg_hover_rgb = hsl_to_rgb(dom_h, tint_sat * 0.85, 0.205)
        border_rgb = mix_rgb(bg_elevated_rgb, accent_raw, 0.26)

        fg_primary_rgb = hsl_to_rgb(accent_h, 0.18, 0.90)
        fg_primary_rgb = ensure_contrast(fg_primary_rgb, bg_base_rgb, 11.0, lighter=True)
        fg_secondary_rgb = mix_rgb(fg_primary_rgb, bg_base_rgb, 0.24)
        fg_muted_rgb = ensure_contrast(hsl_to_rgb(dom_h, 0.18, 0.50), bg_surface_rgb, 3.8, lighter=True)

        accent_rgb = ensure_contrast(
            hsl_to_rgb(accent_h, clamp(accent_s, 0.45, 0.92), clamp(accent_l, 0.54, 0.72)),
            bg_surface_rgb,
            4.8,
            lighter=True,
        )
        ah2, as2, al2 = rgb_to_hsl(accent_alt_raw)
        accent_alt_rgb = ensure_contrast(
            hsl_to_rgb(ah2, clamp(as2, 0.42, 0.90), clamp(al2, 0.56, 0.74)),
            bg_surface_rgb,
            4.5,
            lighter=True,
        )
    else:
        bg_base_rgb = hsl_to_rgb(dom_h, tint_sat * 0.65, 0.955)
        bg_surface_rgb = hsl_to_rgb(dom_h, tint_sat * 0.60, 0.915)
        bg_elevated_rgb = hsl_to_rgb(dom_h, tint_sat * 0.55, 0.870)
        bg_hover_rgb = hsl_to_rgb(dom_h, tint_sat * 0.50, 0.820)
        border_rgb = mix_rgb(bg_elevated_rgb, accent_raw, 0.30)

        fg_primary_rgb = hsl_to_rgb(dom_h, 0.22, 0.14)
        fg_primary_rgb = ensure_contrast(fg_primary_rgb, bg_base_rgb, 10.5, lighter=False)
        fg_secondary_rgb = mix_rgb(fg_primary_rgb, bg_base_rgb, 0.26)
        fg_muted_rgb = ensure_contrast(hsl_to_rgb(dom_h, 0.16, 0.46), bg_surface_rgb, 3.8, lighter=False)

        accent_rgb = ensure_contrast(
            hsl_to_rgb(accent_h, clamp(accent_s, 0.50, 0.92), clamp(accent_l, 0.35, 0.48)),
            bg_surface_rgb,
            4.8,
            lighter=False,
        )
        ah2, as2, al2 = rgb_to_hsl(accent_alt_raw)
        accent_alt_rgb = ensure_contrast(
            hsl_to_rgb(ah2, clamp(as2, 0.48, 0.90), clamp(al2, 0.36, 0.50)),
            bg_surface_rgb,
            4.5,
            lighter=False,
        )

    # Best contrasting text color on top of accent fills
    c_dark = contrast_ratio(bg_base_rgb, accent_rgb)
    c_light = contrast_ratio((255, 255, 255), accent_rgb)
    accent_fg_rgb = bg_base_rgb if c_dark >= c_light else (255, 255, 255)
    accent_hover_rgb = mix_rgb(accent_rgb, fg_primary_rgb, 0.18)

    # Harmonized semantic colors (error/red, success/green, warning/yellow, info/cyan)
    def harm_color(target_hue: float, min_c: float) -> Tuple[int, int, int]:
        # Gently pull semantic hues 12% toward accent hue for visual cohesion
        blended_h = (target_hue * 0.88 + accent_h * 0.12) % 1.0
        l_target = 0.66 if is_dark else 0.40
        base_c = hsl_to_rgb(blended_h, 0.72, l_target)
        return ensure_contrast(base_c, bg_surface_rgb, min_c, lighter=is_dark)

    error_rgb = harm_color(0.97, 4.5)
    success_rgb = harm_color(0.36, 4.5)
    warning_rgb = harm_color(0.11, 4.5)
    info_rgb = harm_color(0.54, 4.5)

    def brighten(c: Tuple[int, int, int]) -> Tuple[int, int, int]:
        h, s, l = rgb_to_hsl(c)
        return hsl_to_rgb(h, clamp(s * 1.05), clamp(l + (0.07 if is_dark else -0.07), 0.1, 0.92))

    return {
        "mode": mode,
        "wallpaper": str(image_path),
        "bg_base": rgb_to_hex(bg_base_rgb),
        "bg_surface": rgb_to_hex(bg_surface_rgb),
        "bg_elevated": rgb_to_hex(bg_elevated_rgb),
        "bg_hover": rgb_to_hex(bg_hover_rgb),
        "border": rgb_to_hex(border_rgb),
        "fg_primary": rgb_to_hex(fg_primary_rgb),
        "fg_secondary": rgb_to_hex(fg_secondary_rgb),
        "fg_muted": rgb_to_hex(fg_muted_rgb),
        "accent": rgb_to_hex(accent_rgb),
        "accent_hover": rgb_to_hex(accent_hover_rgb),
        "accent_fg": rgb_to_hex(accent_fg_rgb),
        "accent_alt": rgb_to_hex(accent_alt_rgb),
        "success": rgb_to_hex(success_rgb),
        "warning": rgb_to_hex(warning_rgb),
        "error": rgb_to_hex(error_rgb),
        "info": rgb_to_hex(info_rgb),
        # 16 ANSI colors for terminal, Rofi, fetch & legacy compatibility
        "color0": rgb_to_hex(bg_surface_rgb),
        "color1": rgb_to_hex(error_rgb),
        "color2": rgb_to_hex(success_rgb),
        "color3": rgb_to_hex(warning_rgb),
        "color4": rgb_to_hex(accent_rgb),
        "color5": rgb_to_hex(accent_alt_rgb),
        "color6": rgb_to_hex(info_rgb),
        "color7": rgb_to_hex(fg_secondary_rgb),
        "color8": rgb_to_hex(fg_muted_rgb),
        "color9": rgb_to_hex(brighten(error_rgb)),
        "color10": rgb_to_hex(brighten(success_rgb)),
        "color11": rgb_to_hex(brighten(warning_rgb)),
        "color12": rgb_to_hex(brighten(accent_rgb)),
        "color13": rgb_to_hex(brighten(accent_alt_rgb)),
        "color14": rgb_to_hex(brighten(info_rgb)),
        "color15": rgb_to_hex(fg_primary_rgb),
    }


def strip_hash(h: str) -> str:
    return h.lstrip("#")


def write_outputs(p: Dict[str, str], home: pathlib.Path) -> None:
    cache_dir = home / ".cache" / "aether"
    cache_dir.mkdir(parents=True, exist_ok=True)

    # 1. Quickshell JSON (watched live via FileView)
    (cache_dir / "colors.json").write_text(json.dumps(p, indent=2) + "\n", encoding="utf-8")

    # 2. Shell variables (for aether-fetch, terminal scripts, etc.)
    sh_lines = ["# Generated by aether-theme (AetherOS Dynamic Palette Engine)"]
    for k, v in p.items():
        if k not in ("mode", "wallpaper"):
            sh_lines.append(f"AETHER_{k.upper()}='{v}'")
    (cache_dir / "colors.sh").write_text("\n".join(sh_lines) + "\n", encoding="utf-8")

    # 3. Hyprland Lua colors
    hypr_lua = f"""-- Generated by aether-theme
return {{
    background = "{p['bg_base']}",
    foreground = "{p['fg_primary']}",
    active1    = "rgba({strip_hash(p['accent'])}ee)",
    active2    = "rgba({strip_hash(p['accent_alt'])}ee)",
    inactive   = "rgba({strip_hash(p['border'])}99)",
    accent     = "{p['accent']}",
    accent_alt = "{p['accent_alt']}",
    urgent     = "rgba({strip_hash(p['error'])}ee)",
}}
"""
    (cache_dir / "colors-hyprland.lua").write_text(hypr_lua, encoding="utf-8")

    # 4. Rofi colors
    rofi_rasi = f"""/* Generated by aether-theme */
* {{
    bg:         {p['bg_base']}ea;
    bg-solid:   {p['bg_base']};
    bg-alt:     {p['bg_surface']}ff;
    bg-elev:    {p['bg_elevated']}ff;
    bg-sel:     {p['accent']}33;
    fg:         {p['fg_primary']};
    fg-muted:   {p['fg_muted']};
    accent:     {p['accent']};
    accent-alt: {p['accent_alt']};
    accent-fg:  {p['accent_fg']};
    urgent:     {p['error']};
    border-col: {p['accent']}cc;
}}
"""
    (cache_dir / "colors-rofi.rasi").write_text(rofi_rasi, encoding="utf-8")

    # 5. Kitty colors
    kitty_conf = f"""# Generated by aether-theme
background            {p['bg_base']}
foreground            {p['fg_primary']}
cursor                {p['accent']}
cursor_text_color     {p['accent_fg']}
selection_background  {p['accent']}
selection_foreground  {p['accent_fg']}
url_color             {p['info']}
active_tab_background {p['accent']}
active_tab_foreground {p['accent_fg']}
inactive_tab_background {p['bg_surface']}
inactive_tab_foreground {p['fg_muted']}
color0  {p['color0']}
color1  {p['color1']}
color2  {p['color2']}
color3  {p['color3']}
color4  {p['color4']}
color5  {p['color5']}
color6  {p['color6']}
color7  {p['color7']}
color8  {p['color8']}
color9  {p['color9']}
color10 {p['color10']}
color11 {p['color11']}
color12 {p['color12']}
color13 {p['color13']}
color14 {p['color14']}
color15 {p['color15']}
"""
    (cache_dir / "colors-kitty.conf").write_text(kitty_conf, encoding="utf-8")

    # 6. Mako fallback colors
    mako_dir = home / ".config" / "mako"
    mako_dir.mkdir(parents=True, exist_ok=True)
    mako_cfg = f"""# Generated by aether-theme
font=JetBrainsMono Nerd Font 10
background-color={p['bg_surface']}ea
text-color={p['fg_primary']}
border-color={p['accent']}
progress-color=over {p['accent_alt']}
border-size=2
border-radius=12
padding=12
margin=12
width=340
default-timeout=5000
"""
    (mako_dir / "config").write_text(mako_cfg, encoding="utf-8")

    # 7. Comprehensive GTK3 + GTK4 / Libadwaita CSS (adapts every GTK widget color!)
    gtk_shared_defs = f"""/* Generated by aether-theme — Full GTK3 (adw-gtk3) & GTK4 (Libadwaita) Palette */
@define-color accent_color {p['accent']};
@define-color accent_bg_color {p['accent']};
@define-color accent_fg_color {p['accent_fg']};
@define-color destructive_color {p['error']};
@define-color destructive_bg_color {p['error']};
@define-color destructive_fg_color {p['accent_fg']};
@define-color success_color {p['success']};
@define-color success_bg_color {p['success']};
@define-color success_fg_color {p['accent_fg']};
@define-color warning_color {p['warning']};
@define-color warning_bg_color {p['warning']};
@define-color warning_fg_color {p['accent_fg']};
@define-color error_color {p['error']};
@define-color error_bg_color {p['error']};
@define-color error_fg_color {p['accent_fg']};

@define-color window_bg_color {p['bg_base']};
@define-color window_fg_color {p['fg_primary']};
@define-color view_bg_color {p['bg_surface']};
@define-color view_fg_color {p['fg_primary']};
@define-color headerbar_bg_color {p['bg_base']};
@define-color headerbar_fg_color {p['fg_primary']};
@define-color headerbar_border_color {p['border']};
@define-color headerbar_backdrop_color {p['bg_base']};
@define-color headerbar_shade_color rgba(0, 0, 0, 0.36);
@define-color card_bg_color {p['bg_elevated']};
@define-color card_fg_color {p['fg_primary']};
@define-color card_shade_color rgba(0, 0, 0, 0.30);
@define-color dialog_bg_color {p['bg_elevated']};
@define-color dialog_fg_color {p['fg_primary']};
@define-color popover_bg_color {p['bg_elevated']};
@define-color popover_fg_color {p['fg_primary']};
@define-color popover_shade_color rgba(0, 0, 0, 0.32);
@define-color sidebar_bg_color {p['bg_surface']};
@define-color sidebar_fg_color {p['fg_primary']};
@define-color sidebar_backdrop_color {p['bg_base']};
@define-color sidebar_border_color {p['border']};
@define-color secondary_sidebar_bg_color {p['bg_base']};
@define-color secondary_sidebar_fg_color {p['fg_secondary']};
@define-color thumbnail_bg_color {p['bg_elevated']};
@define-color thumbnail_fg_color {p['fg_primary']};

/* Classic GTK3 theme tokens for apps like Mousepad, gparted, file pickers */
@define-color theme_bg_color {p['bg_base']};
@define-color theme_fg_color {p['fg_primary']};
@define-color theme_base_color {p['bg_surface']};
@define-color theme_text_color {p['fg_primary']};
@define-color theme_selected_bg_color {p['accent']};
@define-color theme_selected_fg_color {p['accent_fg']};
@define-color insensitive_bg_color {p['bg_surface']};
@define-color insensitive_fg_color {p['fg_muted']};
@define-color insensitive_base_color {p['bg_base']};
@define-color theme_unfocused_bg_color {p['bg_base']};
@define-color theme_unfocused_fg_color {p['fg_secondary']};
@define-color theme_unfocused_base_color {p['bg_surface']};
@define-color theme_unfocused_text_color {p['fg_secondary']};
@define-color theme_unfocused_selected_bg_color {p['bg_hover']};
@define-color theme_unfocused_selected_fg_color {p['fg_primary']};
@define-color borders {p['border']};
@define-color unfocused_borders {p['border']};
"""

    gtk3_extra = f"""
/* Explicit GTK3 widget styling so every GTK3 app reflects the active palette */
window, .background {{
    background-color: {p['bg_base']};
    color: {p['fg_primary']};
}}
headerbar, .titlebar {{
    background-color: {p['bg_base']};
    color: {p['fg_primary']};
    border-bottom: 1px solid {p['border']};
    box-shadow: none;
}}
menubar, toolbar, statusbar {{
    background-color: {p['bg_surface']};
    color: {p['fg_primary']};
    border-color: {p['border']};
}}
menu, .menu, .context-menu, popover, popover.background {{
    background-color: {p['bg_elevated']};
    color: {p['fg_primary']};
    border: 1px solid {p['border']};
}}
menuitem:hover, modelbutton:hover, row:hover {{
    background-color: {p['bg_hover']};
    color: {p['fg_primary']};
}}
row:selected, treeview.view:selected, iconview.view:selected,
textview text selection, entry selection, label selection {{
    background-color: {p['accent']};
    color: {p['accent_fg']};
}}
textview, textview text, treeview.view, iconview.view, scrolledwindow {{
    background-color: {p['bg_surface']};
    color: {p['fg_primary']};
}}
entry, spinbutton {{
    background-color: {p['bg_elevated']};
    color: {p['fg_primary']};
    border: 1px solid {p['border']};
}}
entry:focus, spinbutton:focus {{
    border-color: {p['accent']};
}}
button {{
    background-color: {p['bg_elevated']};
    color: {p['fg_primary']};
    border: 1px solid {p['border']};
    background-image: none;
}}
button:hover {{
    background-color: {p['bg_hover']};
    border-color: {p['accent']};
}}
button:checked, button.suggested-action {{
    background-color: {p['accent']};
    color: {p['accent_fg']};
    border-color: {p['accent']};
}}
switch:checked {{
    background-color: {p['accent']};
}}
check:checked, radio:checked {{
    background-color: {p['accent']};
    color: {p['accent_fg']};
    border-color: {p['accent']};
}}
scale highlight, progressbar progress {{
    background-color: {p['accent']};
}}
notebook header {{
    background-color: {p['bg_base']};
    border-color: {p['border']};
}}
notebook header tab:checked {{
    border-bottom: 2px solid {p['accent']};
    color: {p['accent']};
}}
scrollbar slider {{
    background-color: {p['fg_muted']};
    border-radius: 9999px;
}}
scrollbar slider:hover {{
    background-color: {p['accent']};
}}
tooltip, tooltip.background {{
    background-color: {p['bg_elevated']};
    color: {p['fg_primary']};
    border: 1px solid {p['accent']};
}}
"""

    gtk4_extra = f"""
/* Libadwaita / GTK4 subtle surface & selection polish */
window, .background {{
    background-color: {p['bg_base']};
    color: {p['fg_primary']};
}}
headerbar {{
    background-color: {p['bg_base']};
    color: {p['fg_primary']};
}}
popover > contents, dialog {{
    background-color: {p['bg_elevated']};
    color: {p['fg_primary']};
}}
selection {{
    background-color: {p['accent']};
    color: {p['accent_fg']};
}}
"""

    (cache_dir / "colors-gtk3.css").write_text(gtk_shared_defs + gtk3_extra, encoding="utf-8")
    (cache_dir / "colors-gtk4.css").write_text(gtk_shared_defs + gtk4_extra, encoding="utf-8")

    gtk3_dir = home / ".config" / "gtk-3.0"
    gtk4_dir = home / ".config" / "gtk-4.0"
    gtk3_dir.mkdir(parents=True, exist_ok=True)
    gtk4_dir.mkdir(parents=True, exist_ok=True)
    (gtk3_dir / "gtk.css").write_text('@import url("../../.cache/aether/colors-gtk3.css");\n', encoding="utf-8")
    (gtk4_dir / "gtk.css").write_text('@import url("../../.cache/aether/colors-gtk4.css");\n', encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description="AetherOS Perceptual Palette Generator")
    parser.add_argument("image", help="Path to wallpaper image")
    parser.add_argument("--mode", choices=("dark", "light"), default="dark")
    parser.add_argument("--home", default=os.path.expanduser("~"))
    args = parser.parse_args()

    palette = generate_palette(pathlib.Path(args.image), mode=args.mode)
    write_outputs(palette, pathlib.Path(args.home))


if __name__ == "__main__":
    main()
