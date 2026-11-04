#!/usr/bin/env python3
"""Vectorise the 80 x 80 module logo PNGs for the modules whose quickstart PDF has
no vector symbol (Braids, Edges, Peaks), so they match the vector tiles extracted by
tools/extract_mi_logos.py.  Source: docs/modules/<m>/images/logo.png of
github.com/pichenettes/mutable-instruments-documentation (CC BY-SA 3.0).  The PNG's alpha is
the artwork; it is upscaled 8x (Lanczos), thresholded and traced with potrace
(pip install potracer).  The result is a trace of the real artwork, softer than the true
vectors (the source is only 80 px); `plaits` is traced too, as a fidelity check, into
logo/_check_plaits_traced.svg (not used by the app).

    python3 tools/trace_mi_logo_png.py
"""
import os, sys
import numpy as np
from PIL import Image
import potrace

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
D = os.path.join(ROOT, "assets", "mi_symbols", "logo")

def trace(name, out):
    a = Image.open(os.path.join(D, "raster_src", name + ".png")).convert("RGBA").split()[3]
    a = a.resize((640, 640), Image.LANCZOS)
    bm = potrace.Bitmap(np.array(a) <= 127)  # potracer traces the False pixels of a numpy bool array
    pl = bm.trace(turdsize=20, alphamax=1.0, opticurve=True, opttolerance=0.4)
    parts = []
    for c in pl:
        d = "M %.2f %.2f " % (c.start_point.x, c.start_point.y)
        for s in c.segments:
            if s.is_corner:
                d += "L %.2f %.2f L %.2f %.2f " % (s.c.x, s.c.y, s.end_point.x, s.end_point.y)
            else:
                d += "C %.2f %.2f %.2f %.2f %.2f %.2f " % (s.c1.x, s.c1.y, s.c2.x, s.c2.y, s.end_point.x, s.end_point.y)
        parts.append(d + "Z")
    open(os.path.join(D, out), "w").write(
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 640" width="80" height="80" fill="currentColor" fill-rule="evenodd">\n'
        '<!-- Module symbol traced from the 80 px logo.png of github.com/pichenettes/mutable-instruments-documentation '
        '(Emilie Gillet, CC BY-SA 3.0). Adapted: raster trace, recoloured to currentColor. See ATTRIBUTION.md. -->\n'
        '<title>%s</title>\n<path d="%s"/>\n</svg>\n' % (name, " ".join(parts)))
    print(out, len(pl), "curves")

for m in ("braids", "edges", "peaks"):
    trace(m, m + ".svg")
trace("plaits", "_check_plaits_traced.svg")
