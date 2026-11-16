#!/usr/bin/env python3
"""Writes assets/presets/skyveil.json: the 20 factory presets of Skyveil, in the units each setting is shown in.

usage: python3 tools/gen_skyveil.py [assets/presets/skyveil.json]

Every setting is converted to a position 0..1 on its own range (the bank's format, docs/PRESETS.md). The ranges below
must match `DEFS` in src/apps/skyveil.rs (a test compares them). The order is the ladder: calm and still first, then
colour, then motion, then storms, then the dark ones, then whole nights. The Level of each preset was set from the
measured loudness of the rendered preset (`calibrate_levels` in src/apps/skyveil/preset_tests.rs prints the table).
"""
import json
import sys

# label: (lo, hi)
RANGE = {
    "Activity": (0.0, 9.0), "Drift": (0.0, 100.0), "Pulse": (0.0, 100.0), "Colour": (-100.0, 100.0),
    "Width": (0.0, 100.0), "Sky": (0.0, 2.0), "Scale": (0.0, 7.0), "Root": (24.0, 60.0), "Second": (0.0, 6.0),
    "Night": (0.0, 5.0), "Seed": (1.0, 99.0), "Level": (0.0, 150.0), "Preset": (0.0, 19.0),
}
ORDER = ["Activity", "Drift", "Pulse", "Colour", "Width", "Sky", "Scale", "Root", "Second", "Night", "Seed", "Level"]

# Sky 0 off, 1 linked, 2 mirror. Scale 0 open fifth, 1 suspended, 2 minor, 3 major, 4 cluster, 5 harmonic, 6 whole tone,
# 7 quarter tone. Second 0 off .. 4 fifth. Night 0 manual, 2 auto 3 min, 4 auto 30 min.
# name, category, character, purpose (one line, shown under the name), then the settings in ORDER (without Seed, always 7).
P = [
    ("First Light", "Calm", "gentle", "The sky the app opens on: a minor band, slow patches.",
     [2.5, 40, 50, 0, 70, 1, 2, 45, 0, 0, 100]),
    ("Calm Arc", "Calm", "still", "Still, wide and green: one low steady sheet, no folds.",
     [0.5, 5, 0, 0, 100, 1, 1, 33, 0, 0, 100]),
    ("Slow Breath", "Calm", "breathing", "Slow patches breathe through a mirrored minor sky.",
     [2.5, 0, 35, 0, 100, 2, 2, 33, 0, 0, 100]),
    ("Open Hymn", "Calm", "hollow", "Bare fifths over six octaves with a hint of red.",
     [1.5, 50, 0, 20, 90, 0, 0, 33, 4, 0, 100]),
    ("Midsummer Dusk", "Calm", "warm", "A warm major sky, a third added, a red glow.",
     [4, 10, 30, 30, 80, 1, 3, 57, 2, 0, 100]),
    ("Hung Cloud", "Colour", "hazy", "Suspended chords hang in deep patches of light.",
     [3.5, 35, 85, 0, 80, 2, 1, 33, 0, 0, 100]),
    ("Glass Nave", "Colour", "glassy", "Red glass partials high in a wide, still hall.",
     [6, 0, 0, 90, 100, 2, 1, 45, 0, 0, 100]),
    ("Harmonic Choir", "Colour", "vocal", "The harmonic series of one note, drifting like a choir.",
     [3.5, 50, 0, 0, 50, 1, 5, 57, 0, 0, 100]),
    ("Tone Shimmer", "Colour", "bright", "Whole-tone pitches, the high shimmer awake, some red.",
     [7, 30, 0, 40, 90, 1, 6, 57, 0, 0, 100]),
    ("Quarter Drift", "Colour", "beating", "Quarter-tone pitches beat as the folds race past.",
     [2, 100, 0, 0, 60, 0, 7, 45, 0, 0, 100]),
    ("Wide Drift", "Motion", "sweeping", "Fast folds thrown wide across a bright major sky.",
     [5, 100, 0, 0, 100, 2, 3, 45, 0, 0, 100]),
    ("Pulse Patches", "Motion", "flickering", "Deep, quick patches, most with a shallow 3 Hz flicker.",
     [3.5, 50, 95, 10, 100, 1, 2, 57, 0, 0, 100]),
    ("Cluster Storm", "Storm", "dense", "A dissonant cluster with rays flaring across it.",
     [6.5, 40, 30, 50, 100, 1, 4, 33, 0, 0, 100]),
    ("Breakup Storm", "Storm", "fierce", "Kp 8.5: fast rays and bursts all over the sky.",
     [8.5, 80, 0, 30, 100, 1, 3, 45, 0, 0, 100]),
    ("Deep Rumble", "Dark", "low", "A sub-bass root under a purple edge that beats slowly.",
     [1, 40, 0, -100, 40, 0, 0, 24, 0, 0, 100]),
    ("Polar Night", "Dark", "cold", "Dark and nearly still: a purple edge in a minor sky.",
     [0.5, 0, 0, -70, 60, 0, 2, 33, 0, 0, 100]),
    ("Narrow Hum", "Dark", "mono", "One mono hum: width zero, bare fifths, no folds.",
     [1.5, 0, 0, -10, 0, 0, 0, 45, 0, 0, 100]),
    ("Ghost Veil", "Colour", "airy", "High and soft: suspended pitches in a thin red haze.",
     [3, 0, 0, 40, 80, 0, 1, 57, 0, 0, 70]),
    ("Short Night", "Night", "story", "A whole night in 3 minutes: arc, breakup, fade.",
     [1, 70, 70, 20, 100, 1, 3, 57, 0, 2, 100]),
    ("Long Night", "Night", "patient", "A whole night in 30 minutes, for a long sit.",
     [1, 30, 60, -40, 90, 1, 2, 45, 0, 4, 100]),
]

# Level (%) of each preset, from the measured steady RMS of the rendered preset (`calibrate` in preset_tests.rs prints the
# table): all but Ghost Veil to -28.8 dB stereo RMS (First Light is the default sky and keeps 100 %, its own -29.8 dB),
# Ghost Veil 2 dB under that on purpose. The Level numbers in P above are the starting 100 and are replaced by these.
LEVELS = {
    "First Light": 100, "Calm Arc": 60, "Slow Breath": 105, "Open Hymn": 60, "Midsummer Dusk": 75, "Hung Cloud": 110,
    "Glass Nave": 45, "Harmonic Choir": 50, "Tone Shimmer": 40, "Quarter Drift": 55, "Wide Drift": 45, "Pulse Patches": 130,
    "Cluster Storm": 45, "Breakup Storm": 40, "Deep Rumble": 60, "Polar Night": 60, "Narrow Hum": 60, "Ghost Veil": 40,
    "Short Night": 65, "Long Night": 60,
}

CATS = ["Calm", "Colour", "Motion", "Storm", "Dark", "Night"]


def norm(label, v):
    lo, hi = RANGE[label]
    return round((v - lo) / (hi - lo), 6)


def main(path):
    presets = []
    for i, (name, cat, ch, purpose, vals) in enumerate(P):
        assert len(vals) == len(ORDER) - 1, name
        vals = vals[:10] + [LEVELS[name]]
        full = vals[:10] + [7] + vals[10:]
        values = {lab: norm(lab, v) for lab, v in zip(ORDER, full)}
        values["Preset"] = norm("Preset", i)
        assert len(name) <= 14 and 12 <= len(purpose) <= 60, name
        presets.append({"name": name, "category": cat, "character": ch, "purpose": purpose, "values": values})
    assert len(presets) == 20
    bank = {"app": "skyveil", "categories": CATS, "presets": presets}
    with open(path, "w") as f:
        json.dump(bank, f, indent=1)
        f.write("\n")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "assets/presets/skyveil.json")
