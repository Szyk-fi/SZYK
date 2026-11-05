#!/usr/bin/env python3
"""Draws the original launcher icon family for the apps that began as eurorack-module firmware.

Every icon is built by hand from circles, lines, arcs and polygons on one 48 x 48 grid; nothing is traced
or copied from any other artwork.  One colour (`currentColor`, the launcher tints it), no letters.

Shared rules (so the set reads as drawn by one hand):
  * grid 48 x 48, safe margin 3 px, centre (24, 24)
  * one stroke weight (STROKE = 3.2 units = 2 px at the 30 px list size), round caps and joins
  * a category frame, the same shape for every app of a launcher category:
      instrument -> ring            effect -> rounded square
      sequencer  -> arch (open top) utility -> hexagon
  * a glyph inside the frame: a landscape/weather subject for the app's new name, strokes plus a few solid
    shapes (solid shapes carry the weight at 30 px, strokes carry the detail at 150 px)

The second family (ICONS2, docs/NAMING_AND_LICENCES.md) is the apps renamed away from the product they were
modelled on; the "cv" category has a fifth frame, the diamond.

Writes assets/mi_icons/<manifest id>.svg.   python3 tools/make_mi_icons.py
"""
import math, os, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets", "mi_icons")
STROKE = 3.2


def n(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return s if s != "-0" else "0"


def S(d):                      # stroked path
    return f'<path d="{d}"/>'


def F(d):                      # solid path
    return f'<path d="{d}" fill="currentColor" stroke="none"/>'


def DOT(x, y, r):              # solid dot
    return f'<circle cx="{n(x)}" cy="{n(y)}" r="{n(r)}" fill="currentColor" stroke="none"/>'


def RING(x, y, r):
    return f'<circle cx="{n(x)}" cy="{n(y)}" r="{n(r)}"/>'


def poly(points, close=False):
    d = "M" + " L".join(f"{n(x)} {n(y)}" for x, y in points)
    return d + (" Z" if close else "")


# ---- frames, one per launcher category -------------------------------------------------------------
FRAMES = {
    "instrument": '<circle cx="24" cy="24" r="20.4"/>',
    "effect": '<rect x="3.6" y="3.6" width="40.8" height="40.8" rx="10"/>',
    "sequencer": '<path d="M5.6 44.4 V23 A18.4 18.4 0 0 1 42.4 23 V44.4 Z"/>',
    "utility": '<path d="' + poly([(24, 3.6), (41.8, 13.8), (41.8, 34.2), (24, 44.4), (6.2, 34.2), (6.2, 13.8)], True) + '"/>',
}


# ---- glyphs ----------------------------------------------------------------------------------------
def wave(y, amp, phase, x0=11, x1=37, cycles=1.3, steps=48):
    pts = []
    for i in range(steps + 1):
        t = i / steps
        pts.append((x0 + (x1 - x0) * t, y + amp * math.sin(2 * math.pi * cycles * t + phase)))
    return S(poly(pts))


def spiral(cx, cy, r0, r1, turns, steps=120):
    pts = []
    for i in range(steps + 1):
        t = i / steps
        th = 2 * math.pi * turns * t - math.pi / 2
        r = r0 + (r1 - r0) * t
        pts.append((cx + r * math.cos(th), cy + r * math.sin(th)))
    return S(poly(pts))


def rrect(x, y, w, h, r):
    return F(f"M{n(x + r)} {n(y)} H{n(x + w - r)} A{n(r)} {n(r)} 0 0 1 {n(x + w)} {n(y + r)} V{n(y + h - r)} "
             f"A{n(r)} {n(r)} 0 0 1 {n(x + w - r)} {n(y + h)} H{n(x + r)} A{n(r)} {n(r)} 0 0 1 {n(x)} {n(y + h - r)} "
             f"V{n(y + r)} A{n(r)} {n(r)} 0 0 1 {n(x + r)} {n(y)} Z")


# id: (category, new name, [shapes])
ICONS = {
    # ---- instruments: ring ----
    "plaits":   ("instrument", "Spring", [          # one source, many voices fanning out
        DOT(24, 35.5, 3.4), S("M24 31 V19.5"), DOT(24, 13.5, 2.2),
        S("M24 31 C24 23 17.5 18.5 12.5 21"), S("M24 31 C24 23 30.5 18.5 35.5 21")]),
    "braids":   ("instrument", "Ore", [            # a faceted nugget with a solid crown
        S("M16 18 L24 12.5 L32 18 L35 27 L24 36.5 L13 27 Z"),
        F("M18.2 19 L24 15.4 L29.8 19 L27.4 25.6 L20.6 25.6 Z")]),
    "elements": ("instrument", "Reed", [           # a blade of reed with its vein
        S("M24 11 C33 17 33 27 24 35 C15 27 15 17 24 11 Z"), S("M24 18.5 V38")]),
    "rings":    ("instrument", "Cove", [           # a cave mouth, its echo drawn as the nested arch
        S("M11 36 V27 A13 13 0 0 1 37 27 V36"), S("M18.5 36 V27.5 A5.5 5.5 0 0 1 29.5 27.5 V36")]),
    # ---- effects: rounded square ----
    "clouds":   ("effect", "Hail", [               # grains falling, no two alike
        DOT(15, 15, 2.6), DOT(25, 13.5, 2.1), DOT(34, 17, 2.9), DOT(19, 25, 3.3), DOT(30, 27, 2.4),
        DOT(14, 34, 2.2), DOT(24, 35, 2.9), DOT(34, 35.5, 2.0)]),
    "beads":    ("effect", "Mote", [               # a speck with a halo, its echoes trailing off
        RING(16, 29, 8), DOT(16, 29, 3.2), DOT(28.5, 23, 3.0), DOT(36, 17.5, 2.1)]),
    "warps":    ("effect", "Shear", [              # two layers sliding against each other
        S("M11 18 H33"), S("M28.5 13 L34 18 L28.5 23"), S("M37 30 H15"), S("M19.5 25 L14 30 L19.5 35")]),
    "streams":  ("effect", "Sluice", [             # a gate between high water and low water, the flow passing under it
        rrect(9, 16.5, 11.5, 21, 1.6), rrect(27.5, 29, 11.5, 8.5, 1.6), rrect(21.6, 9.5, 4.8, 22, 1.6)]),
    "ripples":  ("effect", "Strait", [             # a pinched channel with the resonance in the gap
        S("M12 11 C21 17 21 31 12 37"), S("M36 11 C27 17 27 31 36 37"), DOT(24, 24, 2.9)]),
    "shelves":  ("effect", "Terrace", [            # a hillside stepped up to a shelf
        F("M9.5 34 H18 C24 34 24 18 30 18 H38.5 V38.5 H9.5 Z")]),
    "blades":   ("effect", "Ravine", [             # two cliffs and the V cut between them
        F("M9 10 H19.5 L22.8 36 H9 Z"), F("M39 10 H28.5 L25.2 36 H39 Z")]),
    # ---- sequencers: arch ----
    "marbles":  ("sequencer", "Gust", [            # wind curling round, three gusts
        S("M9.5 23 H29 C35.5 23 35.5 13.5 29 13.5 C26 13.5 24.5 15.5 24.5 17.5"),
        S("M9.5 32 H33 C38.5 32 38.5 40 33 40 C31 40 30 38.5 30 37"), S("M9.5 14.5 H17.5")]),
    "tides":    ("sequencer", "Spate", [           # related waves, each a step behind the last
        wave(16, 3, 0.0), wave(26, 3, 2.1), wave(36, 3, 4.2)]),
    "tides1":   ("sequencer", "Eddy", [            # one slope winding round on itself
        spiral(24, 27.5, 1.2, 13, 2.2)]),
    # ---- utilities: hexagon ----
    "stages":   ("utility", "Tier", [              # stacked layers, one per stage
        rrect(18, 13.5, 12, 5.4, 2.7), rrect(14, 22, 20, 5.4, 2.7), rrect(10, 30.5, 28, 5.4, 2.7)]),
    "peaks":    ("utility", "Ridge", [             # two summits on one line
        S("M9 35 L18.5 15.5 L25 26.5 L31 13.5 L39 35 Z")]),
    "frames":   ("utility", "Trek", [              # a winding trail through its waypoints
        S("M13 34.5 C13 27 22 29 24 23.5 C26 18 35 20.5 35 13"), DOT(13, 34.5, 3.6), DOT(24, 23.5, 3.0), DOT(35, 13, 3.6)]),
    "yarns":    ("utility", "Ford", [              # stepping stones across running water
        '<ellipse cx="14.5" cy="20" rx="4.4" ry="2.9" fill="currentColor" stroke="none"/>',
        '<ellipse cx="24" cy="15.5" rx="4.4" ry="2.9" fill="currentColor" stroke="none"/>',
        '<ellipse cx="33.5" cy="20" rx="4.4" ry="2.9" fill="currentColor" stroke="none"/>',
        S("M10.5 31 q3.4 -3.8 6.8 0 t6.8 0 t6.8 0 t6.8 0")]),
    "veils":    ("utility", "Mist", [              # a grid of droplets thinning out
        *[DOT(x, y, r) for y in (17, 24.5, 32) for x, r in ((13, 2.9), (20.5, 2.3), (28, 1.7), (35, 1.1))]]),
    "blinds":   ("utility", "Lake", [              # a sun over the water and its reflection in ripples
        F("M13 24.5 A11 11 0 0 1 35 24.5 Z"), S("M13.5 30 H34.5"), S("M17.5 35.5 H30.5")]),
    "shades":   ("utility", "Ebb", [               # level falling through zero
        rrect(11.2, 14, 5.4, 10, 1.6), rrect(18.6, 19.5, 5.4, 4.5, 1.2), rrect(24.9, 24, 5.4, 4.5, 1.2),
        rrect(32.3, 24, 5.4, 10, 1.6)]),
    "kinks":    ("utility", "Shale", [             # a jagged, stepped edge of broken layers
        S("M10 31 H15.5 V17 H21.5 V34 H27 V23 H32.5 V29 H38")]),
    "links":    ("utility", "Fork", [              # one stream splitting three ways
        DOT(9.5, 24, 3.0), S("M9.5 24 H17"), S("M17 24 C24 24 25 14 31.5 14"), S("M17 24 H31.5"),
        S("M17 24 C24 24 25 34 31.5 34"), DOT(35, 14, 2.8), DOT(35, 24, 2.8), DOT(35, 34, 2.8)]),
    "ears":     ("utility", "Owl", [               # two wide eyes and ear tufts: it listens
        RING(15.5, 27, 5.4), RING(32.5, 27, 5.4), DOT(15.5, 27, 1.9), DOT(32.5, 27, 1.9),
        S("M11.5 13 L15.5 19.5"), S("M36.5 13 L32.5 19.5"), F("M24 27.5 L21.8 33 L26.2 33 Z")]),
}

# ---- the second family of renames (docs/NAMING_AND_LICENCES.md): apps that began as copies of, or lookalikes
# of, a named product.  Same grid, same stroke, same frames; "cv" gets a fifth frame, the diamond.
FRAMES["cv"] = '<path d="' + poly([(24, 3.6), (44.4, 24), (24, 44.4), (3.6, 24)], True) + '"/>'


def ellipse(cx, cy, rx, ry, solid=False):
    if solid:
        return f'<ellipse cx="{n(cx)}" cy="{n(cy)}" rx="{n(rx)}" ry="{n(ry)}" fill="currentColor" stroke="none"/>'
    return f'<ellipse cx="{n(cx)}" cy="{n(cy)}" rx="{n(rx)}" ry="{n(ry)}"/>'


def arc_pts(cx, cy, r, a0, a1, steps=24):
    pts = []
    for i in range(steps + 1):
        a = math.radians(a0 + (a1 - a0) * i / steps)
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


ICONS2 = {
    # ---- instruments: ring ----
    "june60":   ("instrument", "Heath", [          # a low mound of heather in bloom
        S("M10.5 36 C10.5 24 37.5 24 37.5 36"), S("M24 36 V28"),
        DOT(16.5, 19, 2.3), DOT(24, 15, 2.6), DOT(31.5, 19, 2.3), DOT(20, 24.5, 1.9), DOT(28, 24.5, 1.9)]),
    "prophet":  ("instrument", "Butte", [          # a flat-topped hill, two strata
        S("M11.5 37 V26 H16 L17.5 15.5 H30.5 L32 26 H36.5 V37 Z"), S("M11.5 31.5 H36.5")]),
    "dexed":    ("instrument", "Fjord", [          # a steep-sided inlet with the water modulating inside it
        S("M10.5 11 V29 Q10.5 37.5 19 37.5 H29 Q37.5 37.5 37.5 29 V11"), wave(25, 3.2, 0.0, 15, 33, 2.0)]),
    "norns":    ("instrument", "Burrow", [         # a hole in the ground, the tunnel turning off to a chamber
        S("M8.5 20 H39.5"), ellipse(24, 20, 7, 3, True), S("M24 23 C24 31 14.5 30 14.5 37.5"), DOT(14.5, 37.5, 3.4)]),
    "starlab":  ("instrument", "Vale", [           # a valley, its echo nested inside it
        S("M9.5 14 C15 37 33 37 38.5 14"), S("M16.5 17.5 C20 29.5 28 29.5 31.5 17.5"), DOT(24, 14, 2.4)]),
    "soundfont": ("instrument", "Quarry", [        # a cut block of stone
        S(poly([(24, 11.5), (36, 18.5), (36, 32.5), (24, 39.5), (12, 32.5), (12, 18.5)], True)),
        S("M12 18.5 L24 25.5 L36 18.5"), S("M24 25.5 V39.5")]),
    "tinkertone": ("instrument", "Hearth", [       # a fire on a hearthstone
        F("M24 10.5 C26.5 17 33.5 20 32 28.5 C31 34 27.5 35.5 24 35.5 C20.5 35.5 17 34 16 28.5 C14.5 20 21.5 17 24 10.5 Z"),
        S("M12.5 40 H35.5")]),
    "hydra":    ("instrument", "Basin", [          # three streams run down into one bowl
        S("M12 12 C13.5 20 20 22 24 26.5"), S("M24 11 V26.5"), S("M36 12 C34.5 20 28 22 24 26.5"),
        F("M11.5 30 H36.5 C36.5 39.5 30.5 41.5 24 41.5 C17.5 41.5 11.5 39.5 11.5 30 Z")]),
    # ---- effects: rounded square ----
    "natural_gate": ("effect", "Weir", [           # a low wall across the river, the water spilling over it
        S("M9 15.5 H22"), F("M10 21 H24 L31 35 H10 Z"), S("M30 22 q2.5 3 5 0 t5 0"), S("M33 30 q2.5 3 5 0")]),
    "black_hole": ("effect", "Sinkhole", [         # a pit opening in the ground, rubble falling in
        ellipse(24, 29, 14, 8), ellipse(24, 29, 6, 3.2, True), DOT(24, 12.5, 2.2), DOT(17.5, 16.5, 1.7), DOT(30.5, 17.5, 1.7)]),
    "singularity": ("effect", "Quicksand", [       # a funnel of ever smaller rings, something sinking
        ellipse(24, 14.5, 13, 4.2), ellipse(24, 23, 8.8, 3.2), ellipse(24, 30, 5, 2.2), DOT(24, 37.5, 2.3)]),
    # ---- sequencers: arch ----
    "pams":     ("sequencer", "Rill", [            # a narrow channel winding downhill, a drop at its mouth
        S("M13.5 13 C23 16.5 13.5 24 22 27.5 C29.5 30.5 26 35 33 37"), S("M13.5 13 H10.5"), DOT(35.5, 37, 2.6), DOT(18, 32, 1.8)]),
    "orca":     ("sequencer", "Lichen", [          # a rosette of growth spreading over rock
        RING(24, 27, 3.6), *[DOT(24 + 10 * math.cos(math.radians(a)), 27 + 10 * math.sin(math.radians(a)), r)
                              for a, r in ((-90, 2.4), (-30, 2.9), (30, 2.0), (90, 2.6), (150, 2.2), (210, 2.8))]]),
    "turing_machine": ("sequencer", "Oxbow", [     # a river loop, cut off from the stream and circling on itself
        S(poly(arc_pts(24, 26, 12.5, -48, 228, 40))), S("M31.7 16 H40"), S("M16.3 16 H8"), DOT(24, 26, 3.2)]),
    "ledger":   ("sequencer", "Furrow", [          # ploughed rows running to the horizon
        S("M24 12.5 L10.5 38.5"), S("M24 12.5 V38.5"), S("M24 12.5 L37.5 38.5"), S("M17.5 25 H30.5"), S("M14 32 H34")]),
    "queen_of_pentacles": ("cv", "Squall", [       # a storm's bolt
        S("M27.5 9.5 L18.5 25 H27 L20 39")]),
    "kria":     ("sequencer", "Sedge", [           # four stalks, each its own height
        S("M13.5 38 V24"), S("M20.5 38 V14.5"), S("M28 38 V27"), S("M35 38 V19"),
        DOT(13.5, 21.5, 2.4), DOT(20.5, 12, 2.4), DOT(28, 24.5, 2.4), DOT(35, 16.5, 2.4)]),
    # ---- utilities: hexagon ----
    "arc":      ("utility", "Tarn", [              # a round pool inside its broken rim of rock
        S(poly(arc_pts(24, 24, 12.5, 200, 340, 18))), S(poly(arc_pts(24, 24, 12.5, 20, 160, 18))), DOT(24, 24, 5.2)]),
    "arc_knobs": ("utility", "Tarn Dials", [       # a dial: the rim, a pointer, the pivot
        RING(24, 25, 11.5), S("M24 25 L30.5 17"), DOT(24, 25, 2.4), DOT(24, 11.2, 1.5)]),
    "grid":     ("utility", "Plot", [              # a patchwork of fields, some sown
        *[S(f"M{x} {y} h7.4 v7.4 h-7.4 Z") for x, y in ((11, 11), (20.6, 11), (30.2, 11), (11, 20.6), (30.2, 20.6), (20.6, 30.2))],
        rrect(20.6, 20.6, 7.4, 7.4, 1.2), rrect(11, 30.2, 7.4, 7.4, 1.2), rrect(30.2, 30.2, 7.4, 7.4, 1.2)]),
    "teletype": ("utility", "Rune", [              # a standing stone with a carved mark
        S("M15.5 38 V17 Q15.5 9.5 24 9.5 Q32.5 9.5 32.5 17 V38 Z"), S("M24 17 V31"), S("M24 21 L29 17"), S("M24 27 L29 23")]),
    # ---- cv: diamond ----
    "oc":       ("cv", "Outcrop", [                # two blocks of bare rock breaking through the ground
        F("M16.5 31.5 V27.5 L20 24.5 L24 27.5 V31.5 Z"), F("M24 31.5 V21 L27.5 17 L32 20.5 V31.5 Z"), S("M14.5 31.5 H33.5")]),
    # ---- the delay that was called after a module ----
    "rainmaker": ("effect", "Backwater", [         # taps in a row, each quieter, in still water
        DOT(11.5, 21, 3.6), DOT(19, 21, 3.1), DOT(26, 21, 2.6), DOT(32, 21, 2.0), DOT(37, 21, 1.4),
        S("M10 31 H38"), S("M15 36.5 H33")]),
}

ICONS.update(ICONS2)
ORDER = list(ICONS)


def svg(icon_id):
    cat, name, shapes = ICONS[icon_id]
    body = "\n    ".join(shapes)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" width="48" height="48">\n'
            f'  <!-- {name} ({cat}). Original artwork, drawn for this project by tools/make_mi_icons.py. -->\n'
            f'  <g fill="none" stroke="currentColor" stroke-width="{STROKE}" stroke-linecap="round" stroke-linejoin="round">\n'
            f'    {FRAMES[cat]}\n    {body}\n  </g>\n</svg>\n')


def main():
    os.makedirs(OUT, exist_ok=True)
    for i in ORDER:
        with open(os.path.join(OUT, i + ".svg"), "w", encoding="utf-8") as f:
            f.write(svg(i))
    print(f"{len(ORDER)} icons written to {os.path.relpath(OUT, ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
