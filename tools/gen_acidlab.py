#!/usr/bin/env python3
"""Generates assets/presets/acidlab.json: the ACID LAB factory sessions.

Every preset is a whole session: tempo, every knob, the bass lines, the drum grids and a small song, built from a
per-genre grammar plus a seeded random generator. Everything here is original; nothing is copied from any other
instrument's banks or patterns. Deterministic: the same script always writes the same file.

    python3 tools/gen_acidlab.py            # writes assets/presets/acidlab.json
    python3 tools/gen_acidlab.py --check    # parse the result back and print the counts

The pattern text matches src/apps/acidlab/pattern.rs (`ACID1`): `B part pat len xpose steps`, `D pat len v=cells`,
`S len loop a b`, `E idx p1 p2 p3 reps tempo`. Nothing here was auditioned: the harness in
src/apps/acidlab/preset_tests.rs measures level, tails and uniqueness, not taste.
"""
import json
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "assets", "presets", "acidlab.json")

NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]


def note_name(n):
    return f"{NAMES[n % 12]}{n // 12 - 1}"


def ex(v, lo, hi):
    return math.log(v / lo) / math.log(hi / lo)


def lin(v, lo, hi):
    return (v - lo) / (hi - lo)


def clamp01(x):
    return max(0.0, min(1.0, x))


SCALES = {
    "minpent": [0, 3, 5, 7, 10],
    "blues": [0, 3, 5, 6, 7, 10],
    "phrygian": [0, 1, 3, 5, 7, 8, 10],
    "minor": [0, 2, 3, 5, 7, 8, 10],
    "dorian": [0, 2, 3, 5, 7, 9, 10],
    "majpent": [0, 2, 4, 7, 9],
    "harmonic": [0, 2, 3, 5, 7, 8, 11],
    "tritone": [0, 1, 6, 7],
    "mixolydian": [0, 2, 4, 5, 7, 9, 10],
}

# --------------------------------------------------------------------------------------------- the genres
# bass: density of notes, share of root notes, octave-jump / accent / slide / tie chances
# drums: libraries of 16-step rows per voice; one of each is picked per preset
G = {}

G["Acid House"] = dict(
    tempo=(118, 128), swing=(0.0, 0.25), kit=[0, 0, 1],
    bass=dict(density=0.62, root=0.5, oct=0.18, acc=0.28, slide=0.22, tie=0.12, scales=["minpent", "dorian", "blues"], roots=(33, 40), n=[16, 16, 32]),
    b2=["counter", "sub", "off", "counter"],
    cut=(260, 1500), res=(0.62, 0.92), env=(0.55, 0.9), dec=(0.14, 0.5), dist=(0.1, 0.55), square=0.2,
    dly=[2, 3, 3], fb=(0.3, 0.5), ret=(0.4, 0.7), drv=(0.2, 0.6), sc=(0.25, 0.6), kdec=(0.9, 1.2),
    kick=["X...x...x...x...", "X...X...X...X...", "X...x...x...x..x", "X...x...x..xx..."],
    snare=[None, None, "........x......."],
    clap=["....X.......X...", "....X.......X..x", "....x.......X..."],
    ch=["..x...x...x...x.", "x.x.x.x.x.x.x.x.", "xxxxxxxxxxxxxxxx", "x.x.xxx.x.x.xxx."],
    oh=["..x...x...x...x.", "......x.......x.", "..x.......x....."],
    perc=[None, "rim", "cow", "tom"],
)
G["Techno"] = dict(
    tempo=(126, 140), swing=(0.0, 0.1), kit=[1, 1, 0],
    bass=dict(density=0.55, root=0.62, oct=0.12, acc=0.22, slide=0.12, tie=0.18, scales=["phrygian", "minpent", "minor"], roots=(31, 38), n=[16, 32, 32]),
    b2=["sub", "stab", "off", "sub"],
    cut=(180, 1100), res=(0.5, 0.85), env=(0.45, 0.85), dec=(0.12, 0.45), dist=(0.15, 0.6), square=0.35,
    dly=[2, 3, 4], fb=(0.25, 0.5), ret=(0.3, 0.6), drv=(0.25, 0.7), sc=(0.4, 0.8), kdec=(1.0, 1.5),
    kick=["X...X...X...X...", "X...x...X...x...", "X...x...x...x..x", "X...X...X..xX..."],
    snare=[None, None, "....x.......x..."],
    clap=["....X.......X...", None, "....x.......x..."],
    ch=["xxxxxxxxxxxxxxxx", "x.x.x.x.x.x.x.x.", "xxXxxxXxxxXxxxXx", "..x...x...x...x."],
    oh=["..x...x...x...x.", "..X...x...X...x.", "......x.......x."],
    perc=["rim", "tom", "cow", None],
)
G["Electro"] = dict(
    tempo=(108, 126), swing=(0.0, 0.2), kit=[0, 1, 1],
    bass=dict(density=0.5, root=0.45, oct=0.22, acc=0.3, slide=0.18, tie=0.1, scales=["minor", "harmonic", "phrygian"], roots=(33, 41), n=[16, 16, 32]),
    b2=["stab", "counter", "counter"],
    cut=(300, 2200), res=(0.4, 0.8), env=(0.4, 0.8), dec=(0.1, 0.35), dist=(0.05, 0.4), square=0.55,
    dly=[3, 4, 2], fb=(0.2, 0.45), ret=(0.3, 0.6), drv=(0.1, 0.4), sc=(0.0, 0.35), kdec=(0.8, 1.2),
    kick=["X..x..x...x..x..", "X.....x..x..x...", "X..x...xx..x....", "X.x...x..x.x...."],
    snare=["....X.......X...", "....X..x....X...", "....X.......X..x"],
    clap=["....x.......x...", None, "....X.......X..."],
    ch=["x.x.x.x.x.x.x.x.", "x.xxx.x.x.xxx.x.", "xxxxxxxxxxxxxxxx"],
    oh=["..x.......x.....", "......x.......x.", None],
    perc=["cow", "tom", "rim", "cow"],
)
G["Breaks"] = dict(
    tempo=(124, 142), swing=(0.1, 0.4), kit=[1, 0, 1],
    bass=dict(density=0.45, root=0.5, oct=0.2, acc=0.3, slide=0.2, tie=0.12, scales=["dorian", "minpent", "blues"], roots=(33, 40), n=[16, 32, 16]),
    b2=["sub", "counter", "off"],
    cut=(220, 1400), res=(0.5, 0.85), env=(0.45, 0.85), dec=(0.12, 0.4), dist=(0.1, 0.5), square=0.3,
    dly=[2, 3, 1], fb=(0.25, 0.5), ret=(0.3, 0.6), drv=(0.15, 0.5), sc=(0.0, 0.3), kdec=(0.8, 1.1),
    kick=["X.....x..x......", "X.......x.x.....", "X..x....x..x....", "X.x.....x..x.x..", "X.....x...x..x.."],
    snare=["....X..x.x..X...", "....X.......X..x", "....X..x....X.x.", "....X.x.....X..."],
    clap=[None, "....x.......x...", None],
    ch=["x.x.x.x.x.x.x.x.", "x.xxx.xxx.xxx.xx", "x..xx..xx..xx..x", "xxxxxxxxxxxxxxxx"],
    oh=["......x.......x.", "..x.......x.....", None, "........x......."],
    perc=["tom", "rim", "ride", None],
)
G["Trance"] = dict(
    tempo=(134, 142), swing=(0.0, 0.05), kit=[1, 0],
    bass=dict(density=0.88, root=0.6, oct=0.3, acc=0.22, slide=0.08, tie=0.04, scales=["minor", "harmonic", "minpent"], roots=(33, 40), n=[16, 32, 16]),
    b2=["arp", "arp", "sub", "stab"],
    cut=(350, 2600), res=(0.3, 0.7), env=(0.35, 0.75), dec=(0.1, 0.3), dist=(0.0, 0.3), square=0.3,
    dly=[3, 3, 2], fb=(0.3, 0.55), ret=(0.45, 0.75), drv=(0.05, 0.3), sc=(0.5, 0.85), kdec=(0.9, 1.2),
    kick=["X...X...X...X...", "X...x...X...x...", "X...x...x...x..."],
    snare=[None, None, None],
    clap=["....X.......X...", "....x.......X...", "....X.......X..x"],
    ch=["x.x.x.x.x.x.x.x.", "xxxxxxxxxxxxxxxx", "..x...x...x...x."],
    oh=["..x...x...x...x.", "..X...x...X...x."],
    perc=[None, "ride", "tom"],
)
G["Hip House"] = dict(
    tempo=(108, 120), swing=(0.2, 0.5), kit=[0, 0, 1],
    bass=dict(density=0.42, root=0.55, oct=0.2, acc=0.3, slide=0.2, tie=0.15, scales=["minpent", "blues", "dorian"], roots=(33, 40), n=[16, 16, 32]),
    b2=["sub", "counter", "sub"],
    cut=(200, 1200), res=(0.45, 0.8), env=(0.4, 0.8), dec=(0.15, 0.5), dist=(0.15, 0.55), square=0.3,
    dly=[2, 3, 4], fb=(0.2, 0.45), ret=(0.3, 0.55), drv=(0.2, 0.55), sc=(0.0, 0.35), kdec=(0.9, 1.3),
    kick=["X.....x...x.....", "X..x..x...x..x..", "X.....x.x.x.....", "X.x...x...x....."],
    snare=["....X.......X...", "....X.......X..x", "....X..x....X..."],
    clap=["....x.......x...", None, "....X.......X..."],
    ch=["x.x.x.x.x.x.x.x.", "x.xxx.x.x.xxx.x.", "x..xx..xx..xx..x"],
    oh=["......x.......x.", None, "..x.......x....."],
    perc=["cow", "rim", None, "tom"],
)
G["Minimal"] = dict(
    tempo=(120, 128), swing=(0.1, 0.35), kit=[1, 1, 0],
    bass=dict(density=0.3, root=0.65, oct=0.1, acc=0.18, slide=0.1, tie=0.2, scales=["minpent", "dorian", "phrygian"], roots=(31, 38), n=[16, 16, 32, 12]),
    b2=["off", "sub", "off", "counter"],
    cut=(150, 800), res=(0.35, 0.75), env=(0.3, 0.7), dec=(0.1, 0.3), dist=(0.0, 0.3), square=0.4,
    dly=[2, 3, 1], fb=(0.25, 0.5), ret=(0.3, 0.6), drv=(0.05, 0.3), sc=(0.15, 0.5), kdec=(0.5, 0.9),
    kick=["x...x...x...x...", "X.......x.......", "x...x...x..x....", "X...x.......x..."],
    snare=[None, "........x.......", None],
    clap=[None, "....x.......x...", "......x.......x."],
    ch=["..x...x...x...x.", "x..x..x..x..x...", "x.x.x.x.x.x.x.x.", "...x.x...x.x...x"],
    oh=["......x.......x.", None, "..x.......x....."],
    perc=["rim", "rim", "cow", "tom"],
)
G["Industrial"] = dict(
    tempo=(100, 138), swing=(0.0, 0.1), kit=[1, 0],
    bass=dict(density=0.5, root=0.55, oct=0.15, acc=0.35, slide=0.08, tie=0.15, scales=["tritone", "phrygian", "harmonic"], roots=(28, 36), n=[16, 32, 12, 24]),
    b2=["sub", "stab", "counter"],
    cut=(150, 1000), res=(0.55, 0.92), env=(0.5, 0.9), dec=(0.15, 0.6), dist=(0.45, 0.95), square=0.6,
    dly=[4, 5, 3], fb=(0.2, 0.45), ret=(0.25, 0.55), drv=(0.5, 0.95), sc=(0.0, 0.4), kdec=(1.1, 1.6),
    kick=["X...X...X...X...", "X..xX..xX..xX..x", "X.x.X.x.X.x.X.x.", "X...x..xX..x.x.."],
    snare=["....X.......X...", "....x.......X..x", None],
    clap=[None, "....X.......X...", "........X......."],
    ch=["x.x.x.x.x.x.x.x.", "xxxxxxxxxxxxxxxx", "x.xxx.xxx.xxx.xx"],
    oh=["..x...x...x...x.", "......x.......x.", "..x.......x....."],
    perc=["ride", "cow", "tom", "tom"],
)
G["Downtempo"] = dict(
    tempo=(76, 100), swing=(0.25, 0.55), kit=[0, 0, 1],
    bass=dict(density=0.32, root=0.6, oct=0.12, acc=0.2, slide=0.3, tie=0.25, scales=["dorian", "minpent", "mixolydian", "majpent"], roots=(31, 38), n=[16, 32, 16]),
    b2=["sub", "counter", "counter", "off"],
    cut=(160, 900), res=(0.3, 0.7), env=(0.25, 0.65), dec=(0.25, 0.9), dist=(0.0, 0.3), square=0.25,
    dly=[3, 4, 5], fb=(0.35, 0.58), ret=(0.45, 0.75), drv=(0.05, 0.3), sc=(0.0, 0.25), kdec=(1.0, 1.5),
    kick=["X.........x.....", "X......x..x.....", "X.....x...x.x...", "X.........x..x.."],
    snare=["........X.......", "........X......x", "........X..x...."],
    clap=[None, "........x.......", None],
    ch=["x.x.x.x.x.x.x.x.", "x..x..x..x..x..x", "x.xxx.x.x.xxx.x."],
    oh=["......x.......x.", None, "..x.......x....."],
    perc=["ride", "rim", "cow", None],
)
G["Italo Disco"] = dict(
    tempo=(114, 124), swing=(0.1, 0.3), kit=[0, 1, 0],
    bass=dict(density=0.75, root=0.4, oct=0.4, acc=0.25, slide=0.1, tie=0.05, scales=["minor", "dorian", "majpent"], roots=(33, 41), n=[16, 16, 32]),
    b2=["arp", "counter", "stab", "arp"],
    cut=(400, 3000), res=(0.2, 0.6), env=(0.25, 0.65), dec=(0.08, 0.25), dist=(0.0, 0.25), square=0.5,
    dly=[3, 2, 4], fb=(0.25, 0.5), ret=(0.35, 0.65), drv=(0.05, 0.25), sc=(0.1, 0.45), kdec=(0.7, 1.1),
    kick=["X...x...x...x...", "X...X...X...X...", "X...x...x..xx..."],
    snare=["....X.......X...", "....X.......X..x"],
    clap=["....X.......X...", "....x.......x..."],
    ch=["xxxxxxxxxxxxxxxx", "x.x.x.x.x.x.x.x.", "xxXxxxXxxxXxxxXx"],
    oh=["..x...x...x...x.", "..X...x...X...x.", "......x.......x."],
    perc=["cow", "tom", "ride", "cow"],
)

NAMES_BY_GENRE = {
    "Acid House": ["Squelch Parade", "Basement Bloom", "Phlegm Funk", "Resonant Rain", "Slime Time Shuffle", "Pickled Acid", "Tadpole Jack", "Wobble Alley", "Plastic Sunrise", "Gutter Glow", "Rubber Chicken Rave"],
    "Techno": ["Concrete Lung", "Iron Cathedral", "Dockside Drill", "Night Shift", "Hollow Pulse", "Rust Belt", "Grey Corridor", "Strobe Factory", "Low Orbit", "Black Ice Loop", "Steel Tide"],
    "Electro": ["Pixel Pavement", "Robot Breakfast", "Glass Arcade", "Neon Dial-Up", "Chrome Cassette", "Static Kiss", "Laser Lunch", "Modem Ballet", "Vector Funk", "Boombox Mars", "Sector Seven"],
    "Breaks": ["Chopped Kettle", "Jungle Pocket", "Rolling Crates", "Split Second", "Shuffle Fracture", "Tumble Dryer", "Brick Lane Roller", "Stutter Step", "Gravel Groove", "Backspin Bandit", "Dust and Drums"],
    "Trance": ["Sky Escalator", "Gate Opener", "Aurora Climb", "Midnight Plateau", "Lift Off Loop", "Crystal Runway", "Sunrise Arp", "Halo Drive", "Horizon Rush", "Euphoria Engine", "Pulse Garden"],
    "Hip House": ["Block Party Bass", "Cypher Squelch", "Boom Bap Acid", "Corner Store Funk", "Crate Digger", "Swagger Wobble", "Stoop Stomp", "Mic Check Acid", "Fresh Cut Groove", "Uptown Squelch", "Rooftop Cipher"],
    "Minimal": ["Tiny Hours", "Click Garden", "Paper Lanterns", "Soft Gravel", "Pin Drop Pulse", "Quiet Machine", "Glimmer Tick", "Thin Air Groove", "Dust Motes", "Subtle Rubber", "Late Lamp"],
    "Industrial": ["Furnace Hymn", "Chain Drive", "Scrap Yard Mass", "Welders Waltz", "Hydraulic Choir", "Slag Heap", "Pressure Valve", "Boiler Room Ritual", "Girder Grind", "Smelter", "Clamp Down"],
    "Downtempo": ["Velvet Detour", "Slow Tide Acid", "Lazy Lava", "Cloud Commute", "Moss and Mist", "Sunday Shuffle", "Dim Sum Dub", "Half Light", "Tepid Waters", "Drift Wood", "Lullaby Squelch"],
    "Italo Disco": ["Mirrorball Squelch", "Velvet Rope", "Riviera Night", "Glitter Arp", "Palm Court", "Cherry Cola Cruiser", "Satin Sequence", "Moonlit Marina", "Champagne Wobble", "Retro Rocket", "Disco Sorbet"],
}

MOODS = ["dark", "bouncy", "driving", "warm", "gritty", "floaty", "tense", "playful", "deep", "bright", "heavy", "hypnotic"]

# ------------------------------------------------------------------------------------------ bass lines


def bass_line(rng, n, root, scale, b, density_mul=1.0):
    notes = [root + s for s in scale]
    steps = []
    for i in range(n):
        beat = i % 4 == 0
        p = b["density"] * density_mul + (0.25 if beat else 0.0) - (0.12 if i % 2 == 1 else 0.0)
        if i == 0:
            p = 1.0
        if rng.random() < clamp01(p):
            m = root if rng.random() < b["root"] else rng.choice(notes)
            if rng.random() < b["oct"]:
                m += 12
            steps.append(dict(k="n", m=m, a=rng.random() < b["acc"] * (1.4 if i % 4 == 2 else 1.0), s=False))
        else:
            steps.append(dict(k="r"))
    # slides land on a note that follows a note; ties extend the previous note over a rest
    for i in range(1, n):
        if steps[i]["k"] == "n" and steps[i - 1]["k"] in ("n", "t") and rng.random() < b["slide"]:
            steps[i]["s"] = True
        elif steps[i]["k"] == "r" and steps[i - 1]["k"] in ("n", "t") and rng.random() < b["tie"]:
            steps[i]["k"] = "t"
    return steps


def vary_bass(rng, steps, scale, root, amount=4):
    out = [dict(s) for s in steps]
    n = len(out)
    notes = [root + s for s in scale]
    for _ in range(amount):
        i = rng.randrange(n)
        s = out[i]
        r = rng.random()
        if s["k"] == "n" and r < 0.35:
            s["m"] = rng.choice(notes) + (12 if rng.random() < 0.25 else 0)
        elif s["k"] == "n" and r < 0.6:
            s["a"] = not s["a"]
        elif s["k"] == "n" and r < 0.75 and i > 0 and out[i - 1]["k"] != "r":
            s["s"] = not s["s"]
        elif s["k"] == "r":
            out[i] = dict(k="n", m=rng.choice(notes), a=rng.random() < 0.3, s=False)
        elif s["k"] == "n" and i % 4 != 0:
            out[i] = dict(k="r")
    return clamp_notes(out)


def sparse_bass(steps):
    out = []
    for i, s in enumerate(steps):
        if i % 4 == 0 and s["k"] == "n":
            out.append(dict(s, s=False))
        elif i % 8 == 0:
            out.append(dict(k="n", m=next((x["m"] for x in steps if x["k"] == "n"), 36), a=False, s=False))
        else:
            out.append(dict(k="r"))
    return out


def clamp_notes(steps):
    for s in steps:
        if s["k"] == "n":
            s["m"] = max(24, min(84, s["m"]))
    return steps


def second_bass(rng, role, n, root, scale):
    notes = [root + 12 + s for s in scale]
    st = [dict(k="r") for _ in range(n)]
    if role == "off":
        return st, False
    if role == "sub":
        for i in range(0, n, 8):
            st[i] = dict(k="n", m=root, a=False, s=False)
            for j in range(i + 1, min(i + 4, n)):
                st[j] = dict(k="t")
        for i in range(6, n, 8):
            st[i] = dict(k="n", m=root + rng.choice([0, 7, 10, 12]), a=False, s=True)
        return st, True
    if role == "counter":
        for i in range(n):
            if i % 2 == 1 and rng.random() < 0.38:
                st[i] = dict(k="n", m=rng.choice(notes), a=rng.random() < 0.3, s=rng.random() < 0.25 and i > 0 and st[i - 1]["k"] != "r")
        if all(s["k"] == "r" for s in st):
            st[3] = dict(k="n", m=root + 12, a=False, s=False)
        return st, True
    if role == "stab":
        for i in range(n):
            if i % 4 == 2 and rng.random() < 0.8:
                st[i] = dict(k="n", m=rng.choice(notes), a=rng.random() < 0.4, s=False)
        if all(s["k"] == "r" for s in st):
            st[2] = dict(k="n", m=root + 12, a=True, s=False)
        return st, True
    if role == "arp":
        arp = [root + 12, root + 12 + scale[2 % len(scale)], root + 24, root + 12 + scale[-1]]
        if rng.random() < 0.5:
            arp = arp[::-1]
        for i in range(n):
            if rng.random() < 0.9:
                st[i] = dict(k="n", m=arp[i % len(arp)], a=i % 8 == 0, s=False)
        return clamp_notes(st), True
    return st, False


def bass_text(part, pat, steps, xpose=0):
    toks = []
    for s in steps:
        if s["k"] == "r":
            toks.append("-")
        elif s["k"] == "t":
            toks.append("~")
        else:
            toks.append(note_name(s["m"]) + ("a" if s["a"] else "") + ("s" if s["s"] else ""))
    return f"B {part} {pat} {len(steps)} {xpose} " + " ".join(toks)


# ----------------------------------------------------------------------------------------------- drums


def row_or_none(s):
    return s


def drum_grid(rng, g, n=16):
    """Voice -> 16-char row for the main pattern."""
    rows = {}
    rows[0] = rng.choice(g["kick"])
    sn = rng.choice(g["snare"])
    if sn:
        rows[1] = sn
    cp = rng.choice(g["clap"])
    if cp:
        rows[3] = cp
    rows[4] = rng.choice(g["ch"])
    oh = rng.choice(g["oh"])
    if oh:
        rows[5] = oh
    # the open hat replaces the closed hat on its steps
    if 5 in rows:
        rows[4] = "".join("." if rows[5][i] != "." else rows[4][i] for i in range(16))
    perc = rng.choice(g["perc"])
    if perc == "rim":
        rows[2] = rng.choice(["..x...x...x...x.", ".x..x..x.x..x...", "x..x..x..x..x..x"])
    elif perc == "cow":
        rows[11] = rng.choice(["........x.......", "...x......x.....", "..x...x.........", "......x.....x..."])
    elif perc == "tom":
        rows[rng.choice([6, 7, 8])] = rng.choice([".......x.....x..", "..........x..x..", "...x........x..."])
    elif perc == "ride":
        rows[10] = rng.choice(["x.x.x.x.x.x.x.x.", "..x...x...x...x.", "x...x...x...x..."])
    return rows


def with_fill(rows):
    out = {v: r for v, r in rows.items()}
    out[1] = (out.get(1, "." * 16)[:12] + "x.xX")
    sn = list(out[1])
    sn[15] = "F"
    out[1] = "".join(sn)
    t = list(out.get(7, "." * 16))
    t[11] = "x"
    t[13] = "x"
    out[7] = "".join(t)
    cy = list("." * 16)
    cy[0] = "X"
    out[9] = "".join(cy)
    return out


def breakdown(rows, rng):
    out = {}
    for v in (4, 5, 2, 10, 11):
        if v in rows:
            out[v] = rows[v]
    if 4 not in out:
        out[4] = "..x...x...x...x."
    if rng.random() < 0.5:
        out[3] = "............x..."
    return out


def intro(rows):
    out = {0: rows[0]}
    out[4] = "..x...x...x...x." if 4 not in rows else rows[4]
    return out


def drum_text(pat, rows):
    parts = [f"D {pat} 16"]
    for v in sorted(rows):
        if "x" in rows[v].lower():
            assert len(rows[v]) == 16, (pat, v, rows[v])
            parts.append(f"{v}={rows[v]}")
    return " ".join(parts)


# ------------------------------------------------------------------------------------------- one preset


def build(genre, idx, name):
    g = G[genre]
    rng = random.Random(f"{genre}/{idx}/{name}")
    b = g["bass"]
    mood = MOODS[(idx * 5 + len(genre)) % len(MOODS)]
    tempo = rng.randint(*g["tempo"])
    swing = round(rng.uniform(*g["swing"]), 2)
    kit = rng.choice(g["kit"])
    root = rng.randint(*b["roots"])
    scale_name = rng.choice(b["scales"])
    scale = SCALES[scale_name]
    n1 = rng.choice(b["n"])
    line = bass_line(rng, n1, root, scale, b)
    if n1 == 32:
        # the second page answers the first
        line = line[:16] + vary_bass(rng, line[:16], scale, root, 5)
        line = clamp_notes(line)
    line1 = vary_bass(rng, line, scale, root, 4)
    line2 = sparse_bass(line)
    role = rng.choice(g["b2"])
    s2, b2_on = second_bass(rng, role, n1 if n1 != 12 else 12, root, scale)
    s2v, _ = second_bass(rng, role, len(s2), root, scale)
    s2s, _ = second_bass(rng, "sub" if role != "off" else "off", len(s2), root, scale)

    rows = drum_grid(rng, g)
    drums = [rows, with_fill(rows), breakdown(rows, rng), intro(rows)]

    # ---- knobs
    v = {}

    def put(label, norm):
        v[label] = round(clamp01(norm), 4)

    put("Kit", kit)
    put("Swing", swing * 2.0)
    for bi, (on, wave_p) in enumerate([(True, g["square"]), (b2_on, 0.7 if role in ("sub", "stab", "arp") else 0.35)]):
        p = f"B{bi + 1} "
        lo, hi = g["cut"]
        cut = rng.uniform(math.log(lo), math.log(hi))
        cut = math.exp(cut) * (1.0 if bi == 0 else 1.15)
        put(p + "Wave", 1.0 if rng.random() < wave_p else 0.0)
        put(p + "Tune", 0.5 + rng.choice([0, 0, 0, 0, 1, -1]) / 24.0)
        put(p + "Cutoff", ex(min(max(cut, 60), 5400), 60, 5400))
        put(p + "Reso", rng.uniform(*g["res"]) * (1.0 if bi == 0 else 0.85))
        put(p + "Env Mod", rng.uniform(*g["env"]))
        put(p + "Decay", ex(rng.uniform(*g["dec"]) * (1.0 if bi == 0 else 0.8), 0.08, 2.0))
        put(p + "Accent", rng.uniform(0.45, 0.95))
        put(p + "Dist", rng.uniform(*g["dist"]) * (1.0 if bi == 0 else 0.7))
        put(p + "Slide", ex(rng.uniform(0.025, 0.11), 0.01, 0.15))
        put(p + "Level", rng.uniform(0.62, 0.78) if bi == 0 else (rng.uniform(0.45, 0.62) if on else 0.0))
        put(p + "Pan", 0.5 + (rng.uniform(-0.12, 0.05) if bi == 0 else rng.uniform(0.1, 0.35)))
        put(p + "Delay Send", rng.uniform(0.08, 0.4) if bi == 0 else rng.uniform(0.15, 0.5))
        put(p + "Drive Send", rng.choice([0.0, 0.0, 0.15, 0.3]) if bi == 0 else rng.choice([0.0, 0.2, 0.4]))
    put("Drum Accent", rng.uniform(0.45, 0.85))
    put("Gate Len", lin(rng.uniform(50, 80), 30, 95))
    put("Drums Level", rng.uniform(0.62, 0.78))
    put("Drums Delay Send", rng.uniform(0.0, 0.14))
    put("Drums Drive Send", rng.choice([0.0, 0.0, 0.1]))
    kd = rng.uniform(*g["kdec"])
    put("BD Decay", ex(kd, 0.4, 2.5))
    put("BD Tune", 0.5 + rng.uniform(-2.5, 2.5) / 24.0)
    put("BD Level", rng.uniform(0.75, 0.95))
    put("SD Tune", 0.5 + rng.uniform(-3, 3) / 24.0)
    put("SD Decay", ex(rng.uniform(0.7, 1.3), 0.4, 2.5))
    put("CP Decay", ex(rng.uniform(0.7, 1.4), 0.4, 2.5))
    put("CH Level", rng.uniform(0.45, 0.7))
    put("CH Decay", ex(rng.uniform(0.6, 1.3), 0.4, 2.5))
    put("OH Level", rng.uniform(0.4, 0.62))
    put("OH Decay", ex(rng.uniform(0.6, 1.4), 0.4, 2.5))
    put("CP Level", rng.uniform(0.6, 0.8))
    put("RS Level", rng.uniform(0.45, 0.7))
    put("CB Level", rng.uniform(0.45, 0.65))
    put("CY Level", rng.uniform(0.4, 0.6))
    put("RD Level", rng.uniform(0.4, 0.6))
    for t in ("LT", "MT", "HT"):
        put(f"{t} Level", rng.uniform(0.55, 0.75))
        put(f"{t} Tune", 0.5 + rng.uniform(-3, 3) / 24.0)
    put("Dly Time", rng.choice(g["dly"]) / 7.0)
    put("Dly Fdbk", rng.uniform(*g["fb"]))
    put("Dly Tone", ex(rng.uniform(1500, 6500), 400, 9000))
    put("Dly Width", rng.uniform(0.15, 0.7))
    put("Dly Return", rng.uniform(*g["ret"]))
    put("Drv Amount", rng.uniform(*g["drv"]))
    put("Drv Tone", ex(rng.uniform(1200, 6000), 500, 9000))
    put("Drv Return", rng.uniform(0.3, 0.65))
    put("Cmp Thresh", lin(rng.uniform(-20, -11), -36, 0))
    put("Cmp Ratio", lin(rng.uniform(2.5, 6), 1, 12))
    put("Cmp Kick SC", rng.uniform(*g["sc"]))
    put("Cmp Makeup", lin(rng.uniform(1.5, 4.5), 0, 12))
    put("Limit Ceil", 0.8)

    # ---- the song: intro, groove, variation, breakdown, finale
    reps = [rng.choice([1, 2]), 2, rng.choice([2, 2, 3]), 1, rng.choice([2, 4])]
    tempo_bump = tempo + rng.choice([2, 4, 6]) if rng.random() < 0.15 else 0
    sections = [
        (2, 2, 3, reps[0], 0),
        (0, 0, 0, reps[1], 0),
        (1, 1, 1, reps[2], tempo_bump),
        (2, 2, 2, reps[3], 0),
        (0, 0, 1, reps[4], 0),
    ]

    lines = ["ACID1"]
    ln = len(line)
    lines.append(bass_text(0, 0, line))
    lines.append(bass_text(0, 1, line1))
    lines.append(bass_text(0, 2, line2))
    if b2_on:
        lines.append(bass_text(1, 0, s2))
        lines.append(bass_text(1, 1, s2v))
        lines.append(bass_text(1, 2, s2s))
    for i, d in enumerate(drums):
        lines.append(drum_text(i, d))
    lines.append(f"S {len(sections)} 0 1 4")
    for i, (a, bb, c, r, t) in enumerate(sections):
        lines.append(f"E {i} {a} {bb} {c} {r} {t}")
    text = "\n".join(lines) + "\n"

    song_mode = idx % 2 == 1
    purpose = f"A {mood} {genre.lower()} session at {tempo} bpm: a {scale_name} line in {note_name(root)[:-1]}, {'two basses answering each other, ' if b2_on else 'a single bass line, '}and a {'crisp' if kit else 'round'} drum kit."
    return dict(
        name=name, category=genre, character=mood, purpose=purpose, tempo=tempo, song_mode=song_mode,
        start=1 if song_mode else 0, cur=[0, 0, 0], values=v, text=text,
    )


def main():
    presets = []
    for genre in G:
        for i, name in enumerate(NAMES_BY_GENRE[genre]):
            presets.append(build(genre, i, name))
    bank = dict(app="acidlab", categories=list(G.keys()), presets=presets)
    with open(OUT, "w") as f:
        json.dump(bank, f, indent=1)
        f.write("\n")
    print(f"wrote {len(presets)} presets in {len(G)} categories to {os.path.relpath(OUT)}")
    if "--check" in sys.argv:
        b = json.load(open(OUT))
        names = [p["name"] for p in b["presets"]]
        assert len(set(names)) == len(names), "duplicate names"
        for p in b["presets"]:
            assert p["text"].startswith("ACID1")
            assert len(p["name"]) <= 28
        print("ok", len(names))


if __name__ == "__main__":
    main()
