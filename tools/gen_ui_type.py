#!/usr/bin/env python3
"""Bakes the Barlow faces the plain app pictures (Encore, Chipset, Phrase) use into small coverage atlases.

The app pictures are drawn on a plain RGBA canvas with no font engine, so (like the Spleen bitmaps in
`src/spleen_fonts.rs`) the glyphs are rendered once, here, and included in the build. Each atlas holds the printable
ASCII characters and the middle dot at one pixel size, as 8-bit coverage, so the text is anti-aliased.

Run from the repository root:  python3 tools/gen_ui_type.py   (needs Pillow)

File layout (little endian): "ENCF", u8 size, u8 glyph count, then per glyph 12 bytes
(u16 advance in 1/16 px, i16 left, i16 top above the baseline, u8 width, u8 height, u32 offset of its coverage),
then the coverage bytes, row by row.
"""
import os
import struct
from PIL import Image, ImageDraw, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FONTS = os.path.join(ROOT, "assets", "fonts")
OUT = os.path.join(ROOT, "src", "ui_kit", "type")
CHARS = [chr(c) for c in range(32, 127)] + ["·"]
FACES = [
    ("barlow-regular-14", "Barlow-Regular.ttf", 14),
    ("barlow-medium-14", "Barlow-Medium.ttf", 14),
    ("barlow-semibold-14", "Barlow-SemiBold.ttf", 14),
    ("barlow-condensed-semibold-14", "BarlowCondensed-SemiBold.ttf", 14),
    ("barlow-condensed-semibold-24", "BarlowCondensed-SemiBold.ttf", 24),
    ("barlow-condensed-semibold-46", "BarlowCondensed-SemiBold.ttf", 46),
    # the pedalboard's stompbox lettering: one display face per family of pedal, and a 16 px condensed for printed labels
    ("barlow-condensed-semibold-16", "BarlowCondensed-SemiBold.ttf", 16),
    ("righteous-24", "Righteous-Regular.ttf", 24),
    ("rajdhani-bold-26", "Rajdhani-Bold.ttf", 26),
    ("dmserif-24", "DMSerifDisplay-Regular.ttf", 24),
]


def bake(name, ttf, size):
    font = ImageFont.truetype(os.path.join(FONTS, ttf), size)
    table, data = b"", b""
    for ch in CHARS:
        adv = int(round(font.getlength(ch) * 16))
        l, t, r, b = font.getbbox(ch, anchor="ls")
        w, h = max(0, r - l), max(0, b - t)
        cov = b""
        if w and h:
            img = Image.new("L", (w, h), 0)
            ImageDraw.Draw(img).text((-l, -t), ch, font=font, fill=255, anchor="ls")
            cov = img.tobytes()
        assert w < 256 and h < 256
        table += struct.pack("<HhhBBI", adv, l, -t, w, h, len(data))
        data += cov
    blob = b"ENCF" + struct.pack("<BB", size, len(CHARS)) + table + data
    with open(os.path.join(OUT, name + ".bin"), "wb") as f:
        f.write(blob)
    print(f"{name}: {len(blob)} bytes")


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    import sys
    only = sys.argv[1:]
    for face in FACES:
        if not only or face[0] in only:
            bake(*face)
