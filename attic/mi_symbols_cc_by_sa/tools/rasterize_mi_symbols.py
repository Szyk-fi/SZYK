#!/usr/bin/env python3
"""Pre-rasterize assets/mi_symbols/*.svg to white-on-transparent PNGs in
assets/mi_symbols/png/, so the launcher never parses a 350 KB SVG at run time.

The PNGs are white (the SVGs use fill="currentColor") because Slint tints an
image with `colorize`, which keeps the alpha and replaces the colour. Each is
scaled to fit 360 x 360 px: 2x the largest size the launcher draws (the
detail panel shows a symbol about 130 px tall).

The app finds `png/<name>.png` next to the SVG named by a manifest's `icon`
field (launcher.rs `icon_file`) and falls back to the SVG itself when the PNG
is missing. Run again after changing an SVG:

    python3 tools/rasterize_mi_symbols.py

The tile logos in assets/mi_symbols/logo/ (tools/extract_mi_logos.py,
tools/trace_mi_logo_png.py) also get png/<name>_s.png, a bolder 64 px variant for the
30 px list rows (the launcher uses it when it exists, see launcher.rs).

Requires python3 with cairosvg and Pillow.
"""
import os, re, sys
import cairosvg

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "assets", "mi_symbols")
FIT = 360          # detail panel (2x the largest size drawn, about 130 px)
SMALL = 64         # list rows (drawn at 30 px, so 2x)
# Small variant: the tiles are solid squares with thin carved gaps, and at 30 px the gaps
# (about 0.75 px) fill in.  The small PNG is rendered at 4x, the ink (alpha) eroded by
# ERODE px at that scale so the gaps open up, then scaled down to SMALL px.  Still the
# same artwork, only the stroke weight changes.
ERODE = 7          # MinFilter size at 4x (3 px each side at 256 px = 0.75 px at 64)

def render(text, size):
    import io
    from PIL import Image
    vb = [float(x) for x in re.search(r'viewBox="([^"]+)"', text).group(1).split()]
    scale = size / max(vb[2], vb[3])
    png = cairosvg.svg2png(bytestring=text.encode("utf-8"), output_width=max(1, round(vb[2] * scale)),
                           output_height=max(1, round(vb[3] * scale)))
    return Image.open(io.BytesIO(png)).convert("RGBA")

def small_variant(text):
    from PIL import Image, ImageFilter
    big = render(text, SMALL * 4)
    a = big.split()[3].filter(ImageFilter.MinFilter(ERODE))
    out = Image.new("RGBA", big.size, (255, 255, 255, 0)); out.putalpha(a)
    return out.resize((max(1, round(big.width / 4)), max(1, round(big.height / 4))), Image.LANCZOS)

def main():
    n = 0
    # The tile logos (logo/) get a detail PNG and a small row PNG; the older ornament SVGs only the detail one.
    for sub, small in (("", False), ("logo", True)):
        d = os.path.join(SRC, sub)
        out = os.path.join(d, "png"); os.makedirs(out, exist_ok=True)
        for f in sorted(os.listdir(d)):
            if not f.endswith(".svg") or f.startswith("_"):
                continue
            text = open(os.path.join(d, f), encoding="utf-8").read().replace("currentColor", "#ffffff")
            dest = os.path.join(out, f[:-4] + ".png")
            render(text, FIT).save(dest)
            line = f"{os.path.join(sub, f)} -> png/{f[:-4]}.png ({os.path.getsize(dest)} bytes)"
            if small:
                ds = os.path.join(out, f[:-4] + "_s.png")
                small_variant(text).save(ds)
                line += f", _s.png ({os.path.getsize(ds)} bytes)"
            print(line); n += 1
    print(f"{n} symbols rasterized")

if __name__ == "__main__":
    sys.exit(main())
