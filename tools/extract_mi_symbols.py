#!/usr/bin/env python3
"""Extract the ornamental "symbol" of each Mutable Instruments module from the
vendored open-hardware panel artwork and write standalone, single-colour SVGs.

Source : vendor/eurorack/<module>/hardware_design/panel/*.ai   (PDF-compatible
         Illustrator files, CC BY-SA 3.0, Emilie Gillet)
Output : assets/mi_symbols/<name>.svg  +  assets/mi_symbols/contact_sheet.png

Method : `pdftocairo -svg` turns the panel into plain SVG paths.  The module
symbols are the large pale-grey filled ornaments (paisleys, mandalas, the Edges
ghost).  Each ornament is a compound path made of many small closed sub-paths,
so selection is done per sub-path: keep the grey sub-paths whose bbox centre
falls inside a hand-chosen rectangle (the SYMBOLS table below, in panel
points), optionally Voronoi-split between neighbouring ornaments that overlap.
Everything is re-emitted as one evenodd path group with fill="currentColor",
translated into a tight viewBox.  No text, fonts, clips or raster data.

Requires: poppler `pdftocairo`; python3 with `cairosvg` and `Pillow` (the last
two only for --sheet).  Run from the repo root:

    python3 tools/extract_mi_symbols.py            # SVGs only
    python3 tools/extract_mi_symbols.py --sheet    # SVGs + contact sheet

Pass --keep-tmp DIR to keep the intermediate pdftocairo SVGs.
"""
import argparse, math, os, re, subprocess, sys, tempfile
import xml.etree.ElementTree as ET

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VENDOR = os.path.join(ROOT, "vendor", "eurorack")
OUT = os.path.join(ROOT, "assets", "mi_symbols")
NS = "{http://www.w3.org/2000/svg}"

# All requested modules and the panel file used for each.
PANELS = {
    "beads": "beads/hardware_design/panel/beads.ai",
    "blades": "blades/hardware_design/panel/blades.ai",
    "blinds": "blinds/hardware_design/panel/blinds.ai",
    "braids": "braids/hardware_design/panel/braids.ai",
    "branches": "branches/hardware_design/panel/branches.ai",
    "clouds": "clouds/hardware_design/panel/clouds.ai",
    "edges": "edges/hardware_design/panel/edges.ai",
    "elements": "elements/hardware_design/panel/elements.ai",
    "frames": "frames/hardware_design/panel/frames.ai",
    "grids": "grids/hardware_design/panel/grids.ai",
    "kinks": "kinks/hardware_design/panel/kinks.ai",
    "links": "links/hardware_design/panel/links.ai",
    "marbles": "marbles/hardware_design/panel/marbles_v70.ai",
    "peaks": "peaks/hardware_design/panel/peaks.ai",
    "plaits": "plaits/hardware_design/panel/plaits_v50.ai",
    "rings": "rings/hardware_design/panel/rings.ai",
    "ripples": "ripples/hardware_design/panel/ripples.ai",
    "shades": "shades/hardware_design/panel/shades.ai",
    "shelves": "shelves/hardware_design/panel/shelves.ai",
    "stages": "stages/hardware_design/panel/stages_v70.ai",
    "streams": "streams/hardware_design/panel/streams.ai",
    "tides": "tides/hardware_design/panel/tides.ai",
    "tides2": "tides2/hardware_design/panel/tides2.ai",
    "veils": "veils/hardware_design/panel/veils.ai",
    "warps": "warps/hardware_design/panel/warps.ai",
    "yarns": "yarns/hardware_design/panel/yarns.ai",
}
# Extra panel files that are only used as a second source for a symbol.
EXTRA_PANELS = {"ripples2": "ripples/hardware_design/panel/ripples2.ai"}

# Output name -> spec.  The first entry for a module is the primary symbol
# (<module>.svg); `_x` suffixed entries are optional alternates.
#   rect   (x0,y0,x1,y1) in panel points; a sub-path is kept if its bbox centre
#          is inside (sub-paths whose bbox is thin+long, i.e. printed rules, are
#          always dropped)
#   whole  True: select whole compound paths by their bbox centre instead of
#          sub-paths (used where nested outlines of two ornaments overlap)
#   sites  [(x,y),..] ornament centres; with `idx`, keep only items whose
#          nearest site is sites[idx] (Voronoi split of touching ornaments)
#   clip   (cx,cy,r) keep everything that touches the circle and emit a
#          <clipPath> circle (used for the overlapping Clouds mandalas)
SYMBOLS = {
    "beads":        dict(panel="beads", rect=(-1, 76, 67, 141)),
    "beads_b":      dict(panel="beads", rect=(135, 76, 200, 141)),
    "blades":       dict(panel="blades", rect=(46, 32, 113, 159)),
    "braids":       dict(panel="braids", rect=(170, 330, 405, 532), whole=True,
                         sites=[(325, 389), (249, 475)], idx=1),
    "braids_b":     dict(panel="braids", rect=(170, 330, 405, 532), whole=True,
                         sites=[(325, 389), (249, 475)], idx=0),
    "clouds":       dict(panel="clouds", rect=(-10, 55, 270, 176), clip=(129, 115, 56)),
    "edges":        dict(panel="edges", rect=(326, 506, 358, 538)),
    "elements":     dict(panel="elements", rect=(266, 155, 301, 190)),
    "elements_flow": dict(panel="elements", rect=(97, 98, 175, 171)),
    "frames":       dict(panel="frames", rect=(170, 220, 350, 340)),
    "grids":        dict(panel="grids", rect=(275, 270, 420, 457)),
    "marbles":      dict(panel="marbles", rect=(104, 36, 155, 170)),
    "marbles_l":    dict(panel="marbles", rect=(30, 63, 103, 136)),
    "marbles_r":    dict(panel="marbles", rect=(156, 63, 229, 136)),
    "rings":        dict(panel="rings", rect=(111, 59, 183, 130)),
    "rings_l":      dict(panel="rings", rect=(15, 56, 92, 133)),
    "ripples":      dict(panel="ripples", rect=(247, 296, 361, 441)),
    "tides":        dict(panel="tides", rect=(150, 159, 299, 260)),
}
# Modules whose panel has no module-specific symbol (only the shared border
# strip and functional icons); reported in the contact sheet / console.
NO_SYMBOL = ["blinds", "branches", "kinks", "links", "peaks", "plaits", "shades",
             "shelves", "stages", "streams", "tides2", "veils", "warps", "yarns"]
# Pretty note shown on the contact sheet.
NOTES = {}

# --------------------------------------------------------------------------
def convert(rel, tmp):
    src = os.path.join(VENDOR, rel)
    dst = os.path.join(tmp, os.path.basename(rel).replace(".ai", ".svg"))
    if not os.path.exists(dst):
        subprocess.run(["pdftocairo", "-svg", src, dst], check=True)
    return dst

def is_grey(fill):
    return (fill and abs(fill[0] - fill[1]) < 1.5 and abs(fill[1] - fill[2]) < 1.5
            and 55 < fill[0] < 92)

def load_paths(svg):
    root = ET.parse(svg).getroot()
    out = []
    def walk(e):
        for c in e:
            tag = c.tag.replace(NS, "")
            if tag == "g":
                walk(c)
            elif tag == "path":
                m = re.search(r"fill:rgb\(([\d.]+)%,([\d.]+)%,([\d.]+)%", c.get("style") or "")
                fill = tuple(float(x) for x in m.groups()) if m else None
                out.append((c.get("d"), fill))
    walk(root)
    return out

def split_sub(d):
    return [s.strip() for s in re.split(r"(?=M )", d) if s.strip()]

def pts(sub):
    n = list(map(float, re.findall(r"-?\d+\.?\d*(?:e-?\d+)?", sub)))
    return list(zip(n[0::2], n[1::2]))

def bez(p0, p1, p2, p3, steps=12):
    for i in range(steps + 1):
        t = i / steps; u = 1 - t
        yield (u**3*p0[0] + 3*u*u*t*p1[0] + 3*u*t*t*p2[0] + t**3*p3[0],
               u**3*p0[1] + 3*u*u*t*p1[1] + 3*u*t*t*p2[1] + t**3*p3[1])

def exact_points(sub):
    """Points on the outline (curves sampled) for a tight bbox."""
    toks = re.findall(r"[MLCZ]|-?\d+\.?\d*(?:e-?\d+)?", sub)
    i = 0; cur = None; out = []
    while i < len(toks):
        t = toks[i]
        if t in "ML":
            cur = (float(toks[i+1]), float(toks[i+2])); out.append(cur); i += 3
        elif t == "C":
            a = [float(x) for x in toks[i+1:i+7]]
            p1, p2, p3 = (a[0], a[1]), (a[2], a[3]), (a[4], a[5])
            out.extend(bez(cur, p1, p2, p3)); cur = p3; i += 7
        else:
            i += 1
    return out

def centre(sub):
    p = pts(sub)
    xs = [a for a, _ in p]; ys = [b for _, b in p]
    return (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2

def bbox(sub):
    p = pts(sub)
    xs = [a for a, _ in p]; ys = [b for _, b in p]
    return min(xs), min(ys), max(xs), max(ys)

def is_rule(bb):
    w, h = bb[2] - bb[0], bb[3] - bb[1]
    return min(w, h) < 2.2 and max(w, h) > 35

def nearest(cx, cy, sites):
    return min(range(len(sites)), key=lambda k: math.hypot(cx - sites[k][0], cy - sites[k][1]))

def select(paths, spec):
    x0, y0, x1, y1 = spec["rect"]
    sites, idx = spec.get("sites"), spec.get("idx", 0)
    clip = spec.get("clip")
    res = []
    for d, fill in paths:
        if not is_grey(fill):
            continue
        subs = split_sub(d)
        if spec.get("whole"):
            bbs = [bbox(s) for s in subs]
            bb = (min(b[0] for b in bbs), min(b[1] for b in bbs),
                  max(b[2] for b in bbs), max(b[3] for b in bbs))
            cx, cy = (bb[0] + bb[2]) / 2, (bb[1] + bb[3]) / 2
            if min(bb[2] - bb[0], bb[3] - bb[1]) < 3:      # printed rule
                continue
            if x0 <= cx <= x1 and y0 <= cy <= y1 and (not sites or nearest(cx, cy, sites) == idx):
                res.append(subs)
            continue
        keep = []
        for s in subs:
            bb = bbox(s)
            if is_rule(bb):
                continue
            cx, cy = (bb[0] + bb[2]) / 2, (bb[1] + bb[3]) / 2
            if clip:
                ccx, ccy, r = clip
                if bb[2] < ccx - r or bb[0] > ccx + r or bb[3] < ccy - r or bb[1] > ccy + r:
                    continue
            elif not (x0 <= cx <= x1 and y0 <= cy <= y1):
                continue
            if sites and nearest(cx, cy, sites) != idx:
                continue
            keep.append(s)
        if keep:
            res.append(keep)
    return res

def fmt_nums(s):
    return re.sub(r"-?\d+\.\d+", lambda m: ("%.2f" % float(m.group())).rstrip("0").rstrip("."), s)

def write_svg(name, groups, outdir, clip=None):
    allp = [p for g in groups for s in g for p in exact_points(s)]
    if clip:
        allp = [(clip[0] - clip[2], clip[1] - clip[2]), (clip[0] + clip[2], clip[1] + clip[2])]
    xs = [p[0] for p in allp]; ys = [p[1] for p in allp]
    x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
    pad = 0.0 if clip else 0.01 * max(x1 - x0, y1 - y0)
    x0 -= pad; y0 -= pad; x1 += pad; y1 += pad
    w, h = x1 - x0, y1 - y0
    body = "\n".join('<path d="%s"/>' % fmt_nums(" ".join(g)) for g in groups)
    if clip:
        body = ('<clipPath id="c"><circle cx="%.3f" cy="%.3f" r="%.3f"/></clipPath>\n<g clip-path="url(#c)">\n%s\n</g>'
                % (clip[0], clip[1], clip[2], body))
    svg = ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="%.3f %.3f %.3f %.3f" '
           'width="%.2f" height="%.2f" fill="currentColor" fill-rule="evenodd">\n'
           '<!-- Symbol artwork (c) Emilie Gillet, CC BY-SA 3.0, extracted from the open-hardware panel '
           'files of github.com/pichenettes/eurorack. Adapted: symbol isolated from panel artwork. '
           'Share-alike applies; see ATTRIBUTION.md. -->\n'
           '<title>%s</title>\n%s\n</svg>\n') % (x0, y0, w, h, w, h, name, body)
    with open(os.path.join(outdir, name + ".svg"), "w") as f:
        f.write(svg)
    return w, h, len(groups), sum(len(g) for g in groups)

# --------------------------------------------------------------------------
def contact_sheet(outdir, names_primary, extras, path):
    import cairosvg, io
    from PIL import Image, ImageDraw, ImageFont
    BG, FG, CELL_W, CELL_H, COLS = (20, 22, 27), "#e9e6df", 230, 250, 6
    def font(sz):
        for f in ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                  "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                  "/System/Library/Fonts/Helvetica.ttc"):
            if os.path.exists(f):
                return ImageFont.truetype(f, sz)
        return ImageFont.load_default()
    cells = [(n, True) for n in names_primary] + [(n, False) for n in extras]
    rows = math.ceil(len(cells) / COLS)
    sheet = Image.new("RGB", (COLS * CELL_W, rows * CELL_H), BG)
    d = ImageDraw.Draw(sheet)
    for i, (n, _) in enumerate(cells):
        cx, cy = (i % COLS) * CELL_W, (i // COLS) * CELL_H
        fn = os.path.join(outdir, n + ".svg")
        if os.path.exists(fn):
            svg = open(fn).read().replace("currentColor", FG)
            png = cairosvg.svg2png(bytestring=svg.encode(), output_height=190, output_width=None)
            im = Image.open(io.BytesIO(png)).convert("RGBA")
            if im.width > CELL_W - 20:
                im = im.resize((CELL_W - 20, int(im.height * (CELL_W - 20) / im.width)))
            sheet.paste(im, (cx + (CELL_W - im.width) // 2, cy + 12 + (190 - im.height) // 2), im)
            col = (233, 230, 223)
        else:
            d.rectangle([cx + 40, cy + 40, cx + CELL_W - 40, cy + 190], outline=(80, 84, 92), width=2)
            d.text((cx + CELL_W // 2, cy + 115), "no distinct\nsymbol", fill=(120, 124, 132),
                   font=font(15), anchor="mm", align="center")
            col = (130, 134, 142)
        d.text((cx + CELL_W // 2, cy + CELL_H - 28), n, fill=col, font=font(17), anchor="mm")
    sheet.save(path)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--sheet", action="store_true")
    ap.add_argument("--keep-tmp")
    a = ap.parse_args()
    tmp = a.keep_tmp or tempfile.mkdtemp(prefix="mi_panels_")
    os.makedirs(tmp, exist_ok=True)
    os.makedirs(OUT, exist_ok=True)
    cache = {}
    def panel(key):
        if key not in cache:
            rel = PANELS.get(key) or EXTRA_PANELS[key]
            cache[key] = load_paths(convert(rel, tmp))
        return cache[key]
    for name, spec in SYMBOLS.items():
        groups = select(panel(spec["panel"]), spec)
        if not groups:
            print("EMPTY", name); continue
        w, h, np_, ns = write_svg(name, groups, OUT, spec.get("clip"))
        print("%-14s %7.1f x %-7.1f paths=%d subpaths=%d" % (name, w, h, np_, ns))
    for m in NO_SYMBOL:
        print("%-14s no distinct symbol on panel" % m)
    if a.sheet:
        prim = sorted(PANELS)
        extras = [n for n in SYMBOLS if n not in PANELS]
        contact_sheet(OUT, prim, extras, os.path.join(OUT, "contact_sheet.png"))
        print("wrote contact_sheet.png")

if __name__ == "__main__":
    main()
