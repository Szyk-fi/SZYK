#!/usr/bin/env python3
"""Turns the 800x480 play-screen renders of `--render-display` (PORTAMAX_PREVIEWS_ONLY=1) into the launcher's
previews: assets/app_previews/<app id>.png, 400x240, palette-quantised (a few KB each).
usage: make_app_previews.py RENDER_DIR OUT_DIR"""
import sys, pathlib
from PIL import Image

src, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
n = total = 0
for f in sorted(src.glob("*-play-800x480.png")):
    app = f.name[: -len("-play-800x480.png")]
    im = Image.open(f).convert("RGB").resize((400, 240), Image.LANCZOS)
    im = im.quantize(colors=64, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
    dst = out / f"{app}.png"
    im.save(dst, optimize=True)
    n += 1; total += dst.stat().st_size
print(f"{n} previews, {total/1024:.0f} KiB in {out}")
