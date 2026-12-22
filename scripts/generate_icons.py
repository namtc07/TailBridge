#!/usr/bin/env python3
"""Generate valid Tauri v2 icon assets (PNG, ICO, ICNS) for TailBridge.

Uses Pillow when available to render an anti-aliased geometric TailBridge mark:
two connected mesh nodes joined by a glowing bridge arc on a dark slate rounded tile.
"""

from __future__ import annotations

import io
import math
import struct
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ICONS_DIR = ROOT / "src-tauri" / "icons"


def render_icon(size: int) -> Image.Image:
    """Render a crisp RGBA icon at `size x size` using 4x supersampling."""
    scale = 4
    s = size * scale
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    # Rounded background tile with subtle vertical gradient
    pad = int(s * 0.06)
    radius = int(s * 0.22)
    mask = Image.new("L", (s, s), 0)
    mask_draw = ImageDraw.Draw(mask)
    mask_draw.rounded_rectangle([pad, pad, s - pad, s - pad], radius=radius, fill=255)

    bg = Image.new("RGBA", (s, s), (0, 0, 0, 255))
    bg_draw = ImageDraw.Draw(bg)
    top_rgb = (17, 27, 46)
    bot_rgb = (9, 14, 24)
    for y in range(s):
        t = y / max(s - 1, 1)
        r = int(top_rgb[0] + (bot_rgb[0] - top_rgb[0]) * t)
        g = int(top_rgb[1] + (bot_rgb[1] - top_rgb[1]) * t)
        b = int(top_rgb[2] + (bot_rgb[2] - top_rgb[2]) * t)
        bg_draw.line([(0, y), (s, y)], fill=(r, g, b, 255))

    # Subtle radial glow behind bridge
    glow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    glow_draw = ImageDraw.Draw(glow)
    cx, cy = s // 2, int(s * 0.48)
    for i in range(18, 0, -1):
        rad = int(s * 0.36 * (i / 18))
        alpha = int(14 * (1 - i / 19))
        glow_draw.ellipse(
            [cx - rad, cy - rad, cx + rad, cy + rad],
            fill=(34, 211, 238, alpha),
        )
    bg = Image.alpha_composite(bg, glow)

    img.paste(bg, (0, 0), mask)

    # Border stroke
    stroke_w = max(2, int(s * 0.016))
    draw.rounded_rectangle(
        [pad, pad, s - pad, s - pad],
        radius=radius,
        outline=(56, 189, 248, 85),
        width=stroke_w,
    )

    # Bridge arc connecting left and right nodes
    left_pt = (int(s * 0.28), int(s * 0.56))
    right_pt = (int(s * 0.72), int(s * 0.56))
    arc_w = max(4, int(s * 0.075))

    # Draw smooth quadratic Bezier arc
    ctrl_pt = (int(s * 0.50), int(s * 0.20))
    points = []
    steps = 80
    for i in range(steps + 1):
        t = i / steps
        x = (1 - t) ** 2 * left_pt[0] + 2 * (1 - t) * t * ctrl_pt[0] + t ** 2 * right_pt[0]
        y = (1 - t) ** 2 * left_pt[1] + 2 * (1 - t) * t * ctrl_pt[1] + t ** 2 * right_pt[1]
        points.append((x, y))

    for i in range(len(points) - 1):
        t = i / (len(points) - 1)
        # Gradient cyan (#22d3ee) -> indigo/blue (#60a5fa) -> emerald (#34d399)
        r = int(34 + (52 - 34) * t)
        g = int(211 + (211 - 211) * t)
        b = int(238 + (153 - 238) * t)
        draw.line([points[i], points[i + 1]], fill=(r, g, b, 255), width=arc_w)

    # Baseline dashed/subtle link line (Tailscale tunnel base)
    base_y = int(s * 0.56)
    draw.line(
        [(left_pt[0], base_y), (right_pt[0], base_y)],
        fill=(148, 163, 184, 100),
        width=max(2, int(s * 0.025)),
    )

    # Subtle mesh dots below
    dot_r = max(2, int(s * 0.03))
    for dx in (0.38, 0.50, 0.62):
        px = int(s * dx)
        py = int(s * 0.72)
        alpha = 180 if dx == 0.50 else 95
        draw.ellipse(
            [px - dot_r, py - dot_r, px + dot_r, py + dot_r],
            fill=(148, 163, 184, alpha),
        )

    # Left & right node circles
    node_outer = max(4, int(s * 0.11))
    node_inner = max(2, int(s * 0.055))
    for pt, core in ((left_pt, (34, 211, 238, 255)), (right_pt, (52, 211, 153, 255))):
        draw.ellipse(
            [pt[0] - node_outer, pt[1] - node_outer, pt[0] + node_outer, pt[1] + node_outer],
            fill=(15, 23, 42, 255),
            outline=core,
            width=max(3, int(s * 0.03)),
        )
        draw.ellipse(
            [pt[0] - node_inner, pt[1] - node_inner, pt[0] + node_inner, pt[1] + node_inner],
            fill=core,
        )

    # Center keystone node on peak of arc
    peak_x = int(0.25 * left_pt[0] + 0.5 * ctrl_pt[0] + 0.25 * right_pt[0])
    peak_y = int(0.25 * left_pt[1] + 0.5 * ctrl_pt[1] + 0.25 * right_pt[1])
    mid_r = max(2, int(s * 0.048))
    draw.ellipse(
        [peak_x - mid_r, peak_y - mid_r, peak_x + mid_r, peak_y + mid_r],
        fill=(248, 250, 252, 255),
    )

    return img.resize((size, size), Image.Resampling.LANCZOS)


def png_bytes(img: Image.Image) -> bytes:
    buf = io.BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def write_icns(path: Path, master: Image.Image) -> None:
    """Write a valid macOS .icns container containing PNG icon chunks."""
    # Standard PNG-capable ICNS OSTypes
    specs = [
        (b"icp4", 16),
        (b"icp5", 32),
        (b"icp6", 64),
        (b"ic07", 128),
        (b"ic08", 256),
        (b"ic09", 512),
        (b"ic10", 1024),
    ]
    chunks: list[bytes] = []
    for ostype, dim in specs:
        resized = master.resize((dim, dim), Image.Resampling.LANCZOS)
        data = png_bytes(resized)
        chunks.append(struct.pack(">4sI", ostype, len(data) + 8) + data)

    body = b"".join(chunks)
    header = struct.pack(">4sI", b"icns", len(body) + 8)
    path.write_bytes(header + body)


def main() -> None:
    ICONS_DIR.mkdir(parents=True, exist_ok=True)
    master = render_icon(1024)

    png_targets = {
        "32x32.png": 32,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "icon.png": 512,
    }
    for name, dim in png_targets.items():
        out = master.resize((dim, dim), Image.Resampling.LANCZOS)
        out.save(ICONS_DIR / name, format="PNG", optimize=True)

    # Multi-resolution Windows .ico
    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    ico_base = master.resize((256, 256), Image.Resampling.LANCZOS)
    ico_base.save(ICONS_DIR / "icon.ico", format="ICO", sizes=ico_sizes)

    # macOS .icns
    write_icns(ICONS_DIR / "icon.icns", master)

    for file in sorted(ICONS_DIR.iterdir()):
        print(f"Generated {file.name} ({file.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
