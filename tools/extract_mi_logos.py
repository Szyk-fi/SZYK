#!/usr/bin/env python3
"""Extract the per-module logo symbol (the square tile on page 1) of every
Mutable Instruments module from the official quickstart PDFs and write
single-colour SVGs to assets/mi_symbols/logo/<module>.svg.

Source : the module quickstart PDFs of github.com/pichenettes/mutable-instruments-documentation
         (docs/modules/<module>/downloads/<module>_quickstart.pdf), CC BY-SA 3.0
         (that repo's README: "License: cc-by-sa-3.0").  Page 1 of each PDF shows the
         module's symbol as vector paths in the module colour.  The PDFs are NOT vendored;
         fetch them first (see assets/mi_symbols/ATTRIBUTION.md for the URLs) into a
         directory as q_<module>.pdf and pass it with --pdfs.
Method : `pdftocairo -svg -f 1 -l 1`; the symbol is the largest coloured, roughly square
         path of 30-50 pt; every path of the same fill whose bbox lies inside that square
         is kept.  Nothing else on the page (Mutable Instruments wordmark and portrait,
         title text, panel drawing) is kept.  Paths are re-emitted unchanged (nonzero fill,
         one <path> each, as in the PDF) with fill="currentColor" in a tight viewBox.

    python3 tools/extract_mi_logos.py --pdfs DIR
"""
import argparse, glob, os, re, subprocess, sys, tempfile
import xml.etree.ElementTree as ET

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets", "mi_symbols", "logo")
NS = "{http://www.w3.org/2000/svg}"

def nums(d):
    return [float(x) for x in re.findall(r"-?\d+\.?\d*(?:e-?\d+)?", d)]

def bbox(d):
    n = nums(d); xs, ys = n[0::2], n[1::2]
    return min(xs), min(ys), max(xs), max(ys)

def fill_of(style):
    m = re.search(r"fill:rgb\(([\d.]+)%,([\d.]+)%,([\d.]+)%", style or "")
    return tuple(float(x) for x in m.groups()) if m else None

def paths(svg):
    root = ET.parse(svg).getroot()
    out = []
    def walk(e):
        for c in e:
            t = c.tag.replace(NS, "")
            if t == "defs":
                continue
            if t == "g":
                walk(c)
            elif t == "path" and c.get("d") and fill_of(c.get("style")):
                if c.get("transform"):      # stroked panel drawing, never the symbol
                    continue
                out.append((c.get("d"), fill_of(c.get("style"))))
    walk(root)
    return out

def fmt(s):
    return re.sub(r"-?\d+\.\d+", lambda m: ("%.2f" % float(m.group())).rstrip("0").rstrip("."), s)

def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--pdfs", required=True)
    a = ap.parse_args()
    os.makedirs(OUT, exist_ok=True)
    tmp = tempfile.mkdtemp(prefix="mi_logo_")
    for pdf in sorted(glob.glob(os.path.join(a.pdfs, "q_*.pdf"))):
        name = os.path.basename(pdf)[2:-4]
        svg = os.path.join(tmp, name + ".svg")
        subprocess.run(["pdftocairo", "-svg", "-f", "1", "-l", "1", pdf, svg], check=True)
        ps = paths(svg)
        cand = []
        for d, f in ps:
            try: bb = bbox(d)
            except Exception: continue
            w, h = bb[2] - bb[0], bb[3] - bb[1]
            if sum(f) < 120:         # near-black tile = the brand portrait, never a module symbol
                continue
            if 30 < w < 50 and 30 < h < 50 and abs(w - h) < 2 and bb[1] < 200:
                cand.append((w * h, bb, f))
        if not cand:
            print("NONE", name); continue
        _, fr, f0 = max(cand, key=lambda c: c[0])
        keep = []
        for d, f in ps:
            if max(abs(x - y) for x, y in zip(f, f0)) > 3:
                continue
            bb = bbox(d)
            if bb[0] >= fr[0] - .3 and bb[1] >= fr[1] - .3 and bb[2] <= fr[2] + .3 and bb[3] <= fr[3] + .3:
                keep.append(d)
        w, h = fr[2] - fr[0], fr[3] - fr[1]
        body = "\n".join('<path d="%s"/>' % fmt(d) for d in keep)
        open(os.path.join(OUT, name + ".svg"), "w").write(
            '<svg xmlns="http://www.w3.org/2000/svg" viewBox="%.3f %.3f %.3f %.3f" width="%.2f" height="%.2f" fill="currentColor">\n'
            '<!-- Module symbol, from the module quickstart PDF of github.com/pichenettes/mutable-instruments-documentation '
            '(Emilie Gillet, CC BY-SA 3.0). Adapted: symbol isolated from page 1, recoloured to currentColor. See ATTRIBUTION.md. -->\n'
            '<title>%s</title>\n%s\n</svg>\n' % (fr[0], fr[1], w, h, w, h, name, body))
        print("%-18s paths=%-3d %.1fx%.1f fill=%s" % (name, len(keep), w, h, tuple(round(x) for x in f0)))

if __name__ == "__main__":
    sys.exit(main())
