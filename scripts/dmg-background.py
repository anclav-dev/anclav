#!/usr/bin/env python3
"""Generate a crisp Retina (@1x + @2x) multi-resolution TIFF background for the
anclav macOS DMG installer window (540x340 logical points).

Icon centers expected by Finder (.DS_Store):
  - anclav.app:   (145, 142)  [icon size 112px]
  - Applications: (395, 142)  [icon size 112px]
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

W, H = 540, 340
LEFT_X, RIGHT_X, ICON_Y = 145, 395, 142
BG = (11, 11, 11, 255)  # #0b0b0b Carbon Dark


def load_font(size: int) -> ImageFont.FreeTypeFont | ImageFont.ImageFont:
    candidates = [
        "/System/Library/Fonts/SFNS.ttf",
        "/System/Library/Fonts/HelveticaNeue.ttc",
        "/System/Library/Fonts/Helvetica.ttc",
        "/Library/Fonts/Arial Unicode.ttf",
    ]
    for path in candidates:
        if os.path.isfile(path):
            try:
                return ImageFont.truetype(path, size)
            except OSError:
                continue
    return ImageFont.load_default()


def composite(base: Image.Image, draw_fn) -> Image.Image:
    layer = Image.new("RGBA", base.size, (0, 0, 0, 0))
    draw_fn(ImageDraw.Draw(layer))
    return Image.alpha_composite(base, layer)


def render(scale: int) -> Image.Image:
    ss = scale * 2
    img = Image.new("RGBA", (W * ss, H * ss), BG)

    # Subtle inner stage-panel frame matching anclav Carbon Dark UI.
    pad = 16 * ss
    img = composite(
        img,
        lambda d: d.rounded_rectangle(
            [pad, pad, W * ss - pad, H * ss - pad],
            radius=16 * ss,
            fill=(15, 15, 15, 255),
            outline=(186, 186, 186, 28),
            width=max(1, ss),
        ),
    )

    # Two quiet dark drop-zone cards centered behind anclav.app and Applications.
    # Finder always forces black label text whenever a custom DMG background image
    # is present (even in macOS Dark Mode), so each card includes a crisp light
    # pill directly behind Finder's icon label at y=218.
    slot_w, slot_h = 152 * ss, 176 * ss
    slot_cy = 154 * ss
    label_pill_w, label_pill_h = 110 * ss, 22 * ss
    label_pill_cy = int(218.5 * ss)
    for cx in (LEFT_X * ss, RIGHT_X * ss):
        x0, y0 = cx - slot_w // 2, slot_cy - slot_h // 2
        x1, y1 = cx + slot_w // 2, slot_cy + slot_h // 2
        img = composite(
            img,
            lambda d, box=[x0, y0, x1, y1]: d.rounded_rectangle(
                box,
                radius=14 * ss,
                fill=(255, 255, 255, 7),
                outline=(186, 186, 186, 30),
                width=max(1, ss),
            ),
        )
        px0, py0 = cx - label_pill_w // 2, label_pill_cy - label_pill_h // 2
        px1, py1 = cx + label_pill_w // 2, label_pill_cy + label_pill_h // 2
        img = composite(
            img,
            lambda d, box=[px0, py0, px1, py1]: d.rounded_rectangle(
                box,
                radius=11 * ss,
                fill=(216, 216, 220, 255),
                outline=(255, 255, 255, 90),
                width=max(1, ss // 2),
            ),
        )

    # Brand-accented pill and crisp arrow centered between the two slots.
    mid_x = (W // 2) * ss
    ay = 148 * ss
    pill_w, pill_h = 46 * ss, 30 * ss
    img = composite(
        img,
        lambda d: d.rounded_rectangle(
            [mid_x - pill_w // 2, ay - pill_h // 2, mid_x + pill_w // 2, ay + pill_h // 2],
            radius=15 * ss,
            fill=(232, 108, 30, 34),
            outline=(232, 108, 30, 96),
            width=max(1, ss),
        ),
    )

    def draw_arrow(d: ImageDraw.ImageDraw) -> None:
        stroke = max(2, int(2.4 * ss))
        x_start = mid_x - 10 * ss
        x_end = mid_x + 9 * ss
        head = 6 * ss
        color = (244, 134, 62, 255)
        d.line([(x_start, ay), (x_end, ay)], fill=color, width=stroke)
        d.line([(x_end - head, ay - head), (x_end, ay)], fill=color, width=stroke)
        d.line([(x_end - head, ay + head), (x_end, ay)], fill=color, width=stroke)
        # Round tip cap so chevron joins seamlessly.
        r = stroke // 2
        d.ellipse([x_end - r, ay - r, x_end + r, ay + r], fill=color)

    img = composite(img, draw_arrow)

    # Clear install instruction below the slots.
    label = "Drag anclav into Applications"
    font = load_font(int(13.5 * ss))

    def draw_label(d: ImageDraw.ImageDraw) -> None:
        bbox = d.textbbox((0, 0), label, font=font)
        tw = bbox[2] - bbox[0]
        th = bbox[3] - bbox[1]
        tx = (W * ss - tw) // 2
        ty = 283 * ss - th // 2
        d.text((tx, ty), label, font=font, fill=(214, 214, 214, 235))

    img = composite(img, draw_label)

    return img.resize((W * scale, H * scale), Image.Resampling.LANCZOS).convert("RGB")


def main() -> int:
    if len(sys.argv) < 2:
        print("usage: dmg-background.py <output.tiff|output.png>", file=sys.stderr)
        return 2

    out_path = Path(sys.argv[1])
    out_path.parent.mkdir(parents=True, exist_ok=True)

    img2x = render(2)
    if out_path.suffix.lower() == ".png":
        img2x.save(out_path, format="PNG", dpi=(144, 144))
        return 0

    img1x = img2x.resize((W, H), Image.Resampling.LANCZOS)
    with tempfile.TemporaryDirectory(prefix="anclav-dmg-bg-") as tmp:
        p1 = Path(tmp) / "bg.png"
        p2 = Path(tmp) / "bg@2x.png"
        img1x.save(p1, format="PNG", dpi=(72, 72))
        img2x.save(p2, format="PNG", dpi=(144, 144))
        subprocess.run(
            ["tiffutil", "-cathidpicheck", str(p1), str(p2), "-out", str(out_path)],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
