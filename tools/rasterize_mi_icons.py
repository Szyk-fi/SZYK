#!/usr/bin/env python3
"""Pre-rasterize assets/mi_icons/*.svg (the launcher icon family, drawn by tools/make_mi_icons.py) to
white-on-transparent PNGs in assets/mi_icons/png/, so the launcher never parses an SVG at run time.

    <id>.png    360 px, the detail panel (2x the largest size drawn, about 130 px)
    <id>_s.png   64 px, the list rows (drawn at 30 px, so 2x)

The PNGs are white (the SVGs use currentColor) because Slint tints an image with `colorize`, which keeps
the alpha and replaces the colour.  The app finds `png/<name>.png` next to the SVG named by a manifest's
`icon` field (manifest.rs `icon_file`) and falls back to the SVG itself when the PNG is missing.

    python3 tools/rasterize_mi_icons.py           # PNGs
    python3 tools/rasterize_mi_icons.py --sheet   # also assets/mi_icons/contact_sheet.png (+ a 30 px strip)

Unlike the tiles this replaced, these icons are drawn at one stroke weight for 30 px, so the small
variant is the same drawing at 64 px: there is no erosion step.

Requires python3 with cairosvg and Pillow.
"""
import io, os, re, sys
import cairosvg

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "assets", "mi_icons")
FIT = 360          # detail panel
SMALL = 64         # list rows


def render(text, size):
    from PIL import Image
    vb = [float(x) for x in re.search(r'viewBox="([^"]+)"', text).group(1).split()]
    scale = size / max(vb[2], vb[3])
    png = cairosvg.svg2png(bytestring=text.encode("utf-8"), output_width=max(1, round(vb[2] * scale)),
                           output_height=max(1, round(vb[3] * scale)))
    return Image.open(io.BytesIO(png)).convert("RGBA")


def sheet(ids):
    """A contact sheet: every icon at 150 px and at 30 px on the launcher's dark ground, labelled."""
    from PIL import Image, ImageDraw, ImageFont
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import make_mi_icons as m
    cols, big, small, pad, lab = 6, 150, 30, 18, 22
    rows = (len(ids) + cols - 1) // cols
    cell_w, cell_h = big + pad, big + small + lab + pad * 2
    W, H = cols * cell_w + pad, rows * cell_h + pad + 70
    bg, ink, dim = (18, 20, 24, 255), (240, 240, 240, 255), (130, 136, 148, 255)
    img = Image.new("RGBA", (W, H), bg)
    d = ImageDraw.Draw(img)
    try:
        font = ImageFont.truetype("DejaVuSans.ttf", 14)
    except Exception:
        font = ImageFont.load_default()

    def tint(png):
        a = png.split()[3]
        out = Image.new("RGBA", png.size, ink); out.putalpha(a); return out
    for k, i in enumerate(ids):
        r, c = divmod(k, cols)
        x0, y0 = pad + c * cell_w, pad + r * cell_h
        text = open(os.path.join(SRC, i + ".svg"), encoding="utf-8").read().replace("currentColor", "#ffffff")
        img.alpha_composite(tint(render(text, big)), (x0, y0))
        img.alpha_composite(tint(render(text, small)), (x0 + big // 2 - small // 2, y0 + big + 6))
        d.text((x0, y0 + big + small + 10), f"{m.ICONS[i][1]}  ({i})", fill=dim, font=font)
    # the 30 px strip, all in one row, as the list shows them
    y = H - 56
    for k, i in enumerate(ids):
        text = open(os.path.join(SRC, i + ".svg"), encoding="utf-8").read().replace("currentColor", "#ffffff")
        img.alpha_composite(tint(render(text, 30)), (pad + k * 40, y))
    img.convert("RGB").save(os.path.join(SRC, "contact_sheet.png"))
    strip = Image.new("RGBA", (len(ids) * 34 + 8, 46), bg)
    for k, i in enumerate(ids):
        text = open(os.path.join(SRC, i + ".svg"), encoding="utf-8").read().replace("currentColor", "#ffffff")
        strip.alpha_composite(tint(render(text, 30)), (8 + k * 34, 8))
    strip.convert("RGB").save(os.environ.get("STRIP_OUT", "/tmp/strip30.png"))
    print("contact_sheet.png written")


def main():
    out = os.path.join(SRC, "png"); os.makedirs(out, exist_ok=True)
    ids = sorted(f[:-4] for f in os.listdir(SRC) if f.endswith(".svg") and not f.startswith("_"))
    for i in ids:
        text = open(os.path.join(SRC, i + ".svg"), encoding="utf-8").read().replace("currentColor", "#ffffff")
        render(text, FIT).save(os.path.join(out, i + ".png"))
        render(text, SMALL).save(os.path.join(out, i + "_s.png"))
    print(f"{len(ids)} icons rasterized")
    if "--sheet" in sys.argv:
        import make_mi_icons as m  # noqa: F401
        sheet(m.ORDER)
    return 0


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    sys.exit(main())
