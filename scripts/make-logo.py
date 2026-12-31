#!/usr/bin/env python3
"""Original AiOS （藍OS) logo artwork, drawn locally with PIL.

Chosen mark: an isometric cube (workstation) whose three faces are
indigo-dye shades, with a white disc + 藍 glyph at the centre vertex.
Not derived from any SGI/IRIX asset. Also renders two alternates for
the candidate sheet so the user can veto the pick.
Outputs:
  rootfs-overlay/usr/share/icons/hicolor/256x256/apps/aios.png
  rootfs-overlay/usr/share/pixmaps/aios.png
  assets/aios-logo.svg
  ~/workspace/your_files/aios-v0.2.0-logo-candidates.png
"""
import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
FONT = "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"

TOP = (122, 92, 184)      # light indigo-violet
LEFT = (29, 78, 110)      # indigo-teal dye
RIGHT = (59, 42, 110)     # deep indigo-purple
INK = (27, 42, 107)       # 藍 ink
TEAL = (23, 107, 107)


def font(size):
    return ImageFont.truetype(FONT, size)


def cube_mark(draw, cx, cy, r, glyph=True):
    """Isometric cube: hexagon split into 3 rhombi + centre disc/藍."""
    pts = [(cx + r * math.cos(math.radians(60 * i - 90)),
            cy + r * math.sin(math.radians(60 * i - 90))) for i in range(6)]
    # pts: 0 top, 1 upper-right, 2 lower-right, 3 bottom, 4 lower-left, 5 upper-left
    draw.polygon([pts[0], pts[1], (cx, cy), pts[5]], fill=TOP)
    draw.polygon([pts[5], (cx, cy), pts[3], pts[4]], fill=LEFT)
    draw.polygon([(cx, cy), pts[1], pts[2], pts[3]], fill=RIGHT)
    draw.polygon(pts, outline=(240, 244, 248), width=max(2, int(r * 0.045)))
    if glyph:
        dr = r * 0.46
        draw.ellipse([cx - dr, cy - dr, cx + dr, cy + dr],
                     fill=(245, 247, 250), outline=INK, width=max(2, int(r * 0.03)))
        draw.text((cx, cy), "藍", font=font(int(dr * 1.35)), fill=INK,
                  anchor="mm")


def wave_mark(draw, cx, cy, r):
    """Alternate A: dye-vat ripples (concentric broken rings) + 藍."""
    for i, col in enumerate([TOP, LEFT, TEAL]):
        rr = r * (1.0 - i * 0.24)
        draw.arc([cx - rr, cy - rr, cx + rr, cy + rr],
                 start=300 - i * 40, end=240 - i * 40, fill=col,
                 width=max(3, int(r * 0.13)))
    draw.text((cx, cy), "藍", font=font(int(r * 0.85)), fill=(235,240,250), anchor="mm")


def frame_mark(draw, cx, cy, r):
    """Alternate B: stacked film frames (layers) + 藍."""
    for i, col in enumerate([TEAL, LEFT, TOP]):
        off = (i - 1) * r * 0.22
        box = [cx - r * 0.78 + off, cy - r * 0.78 - off,
               cx + r * 0.78 + off, cy + r * 0.78 - off]
        draw.rectangle(box, outline=col, width=max(3, int(r * 0.11)))
    draw.text((cx, cy), "藍", font=font(int(r * 0.8)), fill=(235,240,250), anchor="mm")


def main():
    # app icon (transparent bg)
    icon = Image.new("RGBA", (256, 256), (0, 0, 0, 0))
    cube_mark(ImageDraw.Draw(icon), 128, 128, 112)
    for dst in [
        ROOT / "rootfs-overlay/usr/share/icons/hicolor/256x256/apps/aios.png",
        ROOT / "rootfs-overlay/usr/share/pixmaps/aios.png",
    ]:
        dst.parent.mkdir(parents=True, exist_ok=True)
        icon.save(dst)
        print("wrote", dst)

    # candidate sheet on the login gradient
    W, H = 1500, 620
    sheet = Image.new("RGB", (W, H))
    d = ImageDraw.Draw(sheet)
    for y in range(H):
        t = y / H
        d.line([(0, y), (W, y)], fill=(
            int(13 + (36 - 13) * t), int(43 + (26 - 43) * t),
            int(58 + (77 - 58) * t)))
    d.text((W // 2, 62), "藍OS (AiOS) ロゴ候補", font=font(44),
           fill=(245, 247, 250), anchor="mm")
    marks = [(cube_mark, "1. 藍の立方体（採用）"),
             (wave_mark, "2. 藍染めの波紋"),
             (frame_mark, "3. フィルムの重なり")]
    for i, (fn, label) in enumerate(marks):
        cx = W * (i + 0.5) / 3
        fn(d, cx, 300, 140)
        d.text((cx, 520), label, font=font(34), fill=(230, 235, 245),
               anchor="mm")
    out = Path.home() / "workspace/your_files/aios-v0.2.0-logo-candidates.png"
    sheet.save(out)
    print("wrote", out)

    # SVG of the chosen mark (hand-written, original geometry)
    svg = """<?xml version="1.0" encoding="UTF-8"?>
<!-- AiOS logo: isometric cube in indigo-dye shades + ai glyph.
     Original artwork for AiOS; not derived from SGI/IRIX assets. -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
  <polygon points="128,16 225,72 128,128 31,72" fill="#7a5cb8"/>
  <polygon points="31,72 128,128 128,240 31,184" fill="#1d4e6e"/>
  <polygon points="128,128 225,72 225,184 128,240" fill="#3b2a6e"/>
  <polygon points="128,16 225,72 225,184 128,240 31,184 31,72"
           fill="none" stroke="#f0f4f8" stroke-width="5"/>
  <circle cx="128" cy="128" r="52" fill="#f5f7fa" stroke="#1b2a6b" stroke-width="4"/>
  <text x="128" y="130" font-family="'Noto Sans CJK JP',sans-serif"
        font-weight="bold" font-size="68" fill="#1b2a6b"
        text-anchor="middle" dominant-baseline="central">藍</text>
</svg>
"""
    dst = ROOT / "assets/aios-logo.svg"
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.write_text(svg, encoding="utf-8")
    print("wrote", dst)


if __name__ == "__main__":
    main()
