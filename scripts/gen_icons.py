"""Generate the Chalk tray/app icons (PNG + multi-size ICO).

Geometry mirrors the mark() in src-ref/d2.py: 8 round-capped dashes in a
32-unit viewBox (left dash yellow and thicker), a center dot, on a Slate
disc with a subtle darker rim. Everything is drawn at 4x and downsampled
so the 16/32px tray sizes stay crisp.

Usage: python scripts/gen_icons.py
"""

from __future__ import annotations

import io
import math
import struct
from pathlib import Path

from PIL import Image, ImageDraw

# Palette from d2.py
SLATE = (0x1A, 0x24, 0x21)
BORDER = (0x0F, 0x16, 0x14)
CHALK = (0xEE, 0xE9, 0xDA)
YELLOW = (0xF4, 0xD3, 0x5E)

SUP = 4  # supersample factor
MARK_EXTENT = 25.6  # mark bounding box in the 32-viewBox (r 11.5 + stroke/2)
DISC = 0.92  # slate disc diameter as a fraction of the canvas

OUT = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"


def _arc_band(cx: float, cy: float, r: float, a0: float, a1: float, w: float) -> list[tuple[float, float]]:
    """Closed polygon for an arc band of width w (round caps added separately)."""
    ro, ri = r + w / 2, r - w / 2
    steps = 24
    pts = []
    for i in range(steps + 1):
        a = math.radians(a0 + (a1 - a0) * i / steps)
        pts.append((cx + ro * math.cos(a), cy + ro * math.sin(a)))
    for i in range(steps, -1, -1):
        a = math.radians(a0 + (a1 - a0) * i / steps)
        pts.append((cx + ri * math.cos(a), cy + ri * math.sin(a)))
    return pts


def render(size: int) -> Image.Image:
    """Render the icon at `size`x`size` RGBA with a transparent background.

    Small (tray) sizes get a slightly bigger, tuned mark: the d2.py dash
    gaps are sub-pixel below ~48px, so at <=48px the spans shorten a touch
    and strokes are tuned to keep all 8 dashes crisp and readable.
    """
    small = size <= 48
    boost = 1.12 if small else 1.0
    frac = 0.66 if small else 0.60
    span = 13.0 if small else 15.0  # half dash span in degrees
    s_chalk = 2.4 if small else 2.6
    s_yellow = 3.3 if small else 3.6

    h = size * SUP
    cx = cy = h / 2
    r = DISC * h / 2  # disc radius
    bw = max(1.0, size / 64) * SUP  # rim width, ~1px at 32px

    # Scale: mark extent = frac of the disc diameter (measured in target px).
    f = frac * DISC * size / MARK_EXTENT
    arc_r = 11.5 * f * SUP
    dot_r = 2.4 * f * boost * SUP

    # RGB layer: prefilled with the rim colour so the disc edge needs no
    # alpha-aware compositing; alpha comes from a separate coverage mask.
    rgb = Image.new("RGB", (h, h), BORDER)
    d = ImageDraw.Draw(rgb)
    d.ellipse([cx - r + bw, cy - r + bw, cx + r - bw, cy + r - bw], fill=SLATE)

    for k in range(8):
        c = -90 + 45 * k
        yellow = c == 180  # 9 o'clock dash
        col = YELLOW if yellow else CHALK
        w = (s_yellow if yellow else s_chalk) * f * boost * SUP
        d.polygon(_arc_band(cx, cy, arc_r, c - span, c + span, w), fill=col)
        for a in (c - span, c + span):  # round caps
            t = math.radians(a)
            px, py = cx + arc_r * math.cos(t), cy + arc_r * math.sin(t)
            d.ellipse([px - w / 2, py - w / 2, px + w / 2, py + w / 2], fill=col)

    d.ellipse([cx - dot_r, cy - dot_r, cx + dot_r, cy + dot_r], fill=CHALK)

    mask = Image.new("L", (h, h), 0)
    ImageDraw.Draw(mask).ellipse([cx - r, cy - r, cx + r, cy + r], fill=255)

    out = rgb.resize((size, size), Image.Resampling.LANCZOS)
    out.putalpha(mask.resize((size, size), Image.Resampling.BOX))
    return out


def save_ico(path: Path, images: list[tuple[int, Image.Image]]) -> None:
    """Write a multi-size ICO with PNG-encoded entries."""
    blobs = []
    for size, im in images:
        buf = io.BytesIO()
        im.save(buf, "PNG")
        blobs.append((size, buf.getvalue()))

    offset = 6 + 16 * len(blobs)
    entries = b""
    data = b""
    for size, blob in blobs:
        dim = 0 if size >= 256 else size
        entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)
        data += blob
    path.write_bytes(struct.pack("<HHH", 0, 1, len(blobs)) + entries + data)


def main() -> None:
    for size, name in [
        (32, "32x32.png"),
        (128, "128x128.png"),
        (256, "128x128@2x.png"),
        (512, "icon.png"),
    ]:
        render(size).save(OUT / name)
        print("wrote", name)

    # Windows package tiles are part of the same application icon set. Keep
    # them in Slate too so AppX/MSIX builds do not fall back to Tauri's logo.
    for size, name in [
        (30, "Square30x30Logo.png"),
        (44, "Square44x44Logo.png"),
        (71, "Square71x71Logo.png"),
        (89, "Square89x89Logo.png"),
        (107, "Square107x107Logo.png"),
        (142, "Square142x142Logo.png"),
        (150, "Square150x150Logo.png"),
        (284, "Square284x284Logo.png"),
        (310, "Square310x310Logo.png"),
        (50, "StoreLogo.png"),
    ]:
        render(size).save(OUT / name)
        print("wrote", name)

    save_ico(OUT / "icon.ico", [(s, render(s)) for s in (16, 32, 48, 256)])
    print("wrote icon.ico (16, 32, 48, 256)")


if __name__ == "__main__":
    main()
