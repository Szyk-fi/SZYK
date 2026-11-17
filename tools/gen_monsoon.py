#!/usr/bin/env python3
"""Writes assets/presets/monsoon.json: the 20 factory kits of Monsoon, in the units each setting is shown in.

usage: python3 tools/gen_monsoon.py [assets/presets/monsoon.json]

Every setting is converted to a position 0..1 on its own range (the bank's format, docs/PRESETS.md). The ranges below
must match `DEFS` in src/apps/monsoon.rs (a test compares them). The order is the ladder: light and pleasant first,
then deep, then rhythmic, then places, then storms and the strange. Each kit is told apart from the others by the
measured feature vector in src/apps/monsoon/preset_tests.rs (nothing was heard by ear).
"""
import json
import sys

# label: (lo, hi)
RANGE = {
    "Root": (24.0, 60.0), "Weather": (0.0, 100.0), "Change": (0.0, 100.0), "Wind": (0.0, 100.0), "Lock": (0.0, 100.0),
    "Space": (0.0, 100.0), "Tuning": (0.0, 7.0), "Surface": (0.0, 7.0), "Groove": (0.0, 7.0), "Swing": (0.0, 100.0),
    "Thunder": (0.0, 6.0), "Preset": (0.0, 19.0),
}
ORDER = ["Root", "Weather", "Change", "Wind", "Lock", "Space", "Tuning", "Surface", "Groove", "Swing", "Thunder"]

# Tuning: 0 sevenths, 1 major, 2 pentatonic, 3 whole tone, 4 open, 5 dorian, 6 strange, 7 low fifths.
# Surface: 0 rain, 1 chimes, 2 metal, 3 wood, 4 sub, 5 music box, 6 frozen, 7 tins.
# Groove: 0 eaves, 1 four, 2 off-beat, 3 broken, 4 triplet, 5 poly, 6 sparse, 7 dense.
# Thunder: 0 off, 1 distant, 2 roll, 3 rumble, 4 crack, 5 storm (crack and roll), 6 on the beat.
# name, category, character, purpose (one line, shown under the name), then the settings in ORDER.
P = [
    ("Open Sky", "Light", "open", "The rain the app opens on: sevenths, eaves, a roll.",
     [45, 40, 50, 50, 70, 60, 0, 0, 0, 0, 2]),
    ("Soft Mist", "Light", "hushed", "A hush of tiny drops in a pentatonic mist.",
     [45, 8, 12, 30, 70, 75, 2, 0, 0, 0, 0]),
    ("Glass Chimes", "Light", "bright", "Slow chimes on glass, a few notes at a time.",
     [57, 22, 30, 40, 70, 70, 1, 1, 6, 20, 0]),
    ("Garden After", "Light", "gentle", "After the rain: soft wood drips, far thunder.",
     [45, 12, 20, 20, 60, 55, 1, 3, 0, 0, 1]),
    ("Music Box Rain", "Light", "tinkling", "Tines of a music box in triplets, pentatonic.",
     [57, 30, 25, 40, 90, 60, 2, 5, 4, 35, 0]),
    ("Frozen Drips", "Light", "cold", "Tiny glass ticks, whole tone, a long cold room.",
     [57, 14, 15, 30, 100, 85, 3, 6, 6, 0, 1]),
    ("Sub Drops", "Deep", "deep", "Bass drops that fall into their note, long rolls.",
     [33, 35, 30, 40, 70, 70, 7, 4, 0, 0, 3]),
    ("Rolling Deep", "Deep", "rolling", "Storm weather over sub drops and a huge rumble.",
     [24, 75, 25, 60, 70, 80, 4, 4, 6, 0, 3]),
    ("Drip Groove", "Rhythm", "steady", "Drips as a four-on-the-floor kit, thunder on the beat.",
     [45, 40, 30, 40, 100, 50, 5, 0, 1, 0, 6]),
    ("Swung Gutter", "Rhythm", "swung", "Wood drips on the off-beat with a heavy swing.",
     [45, 35, 30, 30, 90, 50, 2, 3, 2, 70, 0]),
    ("Broken Kit", "Rhythm", "skipping", "Tins in a broken pattern, ghost drips between.",
     [45, 45, 30, 50, 80, 45, 5, 7, 3, 40, 0]),
    ("Triplet Rain", "Rhythm", "rolling", "Three to a beat: glass drips in triplets.",
     [57, 50, 30, 40, 90, 55, 1, 0, 4, 0, 0]),
    ("Metal Roof", "Place", "hard", "Hard rain on sheet metal and a crack of thunder.",
     [45, 60, 40, 40, 70, 35, 4, 2, 0, 0, 4]),
    ("Jungle Canopy", "Place", "dense", "A wet canopy: wood drips, a crack and a roll.",
     [45, 78, 30, 70, 60, 85, 5, 3, 0, 0, 5]),
    ("City Rain", "Place", "busy", "Gutters and cars: metal drips off the beat.",
     [45, 55, 35, 35, 80, 40, 6, 2, 2, 25, 1]),
    ("Wooden Temple", "Place", "calm", "Temple blocks and open fifths in a vast hall.",
     [45, 25, 20, 20, 70, 92, 4, 3, 6, 0, 1]),
    ("Tin Cans", "Place", "clanking", "Rain on a row of cans, a dense dorian patter.",
     [45, 35, 30, 30, 85, 40, 5, 7, 7, 25, 0]),
    ("Far Storm", "Storm", "far", "A storm over the hill: distant rolls and gusts.",
     [33, 72, 20, 60, 70, 85, 0, 0, 0, 0, 1]),
    ("Odd Weather", "Strange", "odd", "Diminished chords, a polyrhythm, thunder on the beat.",
     [45, 50, 90, 90, 60, 60, 6, 2, 5, 60, 6]),
    ("Drone Downpour", "Storm", "wash", "A wall of long chimes in a flooded room.",
     [45, 100, 5, 50, 70, 100, 4, 1, 0, 0, 3]),
]

CATS = ["Light", "Deep", "Rhythm", "Place", "Storm", "Strange"]


# One D-pad step of each setting (`DEFS`): a stored value is on a step, so loading a kit and moving a row land on the same values.
STEP = {"Root": 1, "Weather": 2, "Change": 2, "Wind": 2, "Lock": 2, "Space": 2, "Tuning": 1, "Surface": 1, "Groove": 1, "Swing": 5,
        "Thunder": 1, "Preset": 1}


def norm(label, v):
    lo, hi = RANGE[label]
    step = STEP[label]
    v = lo + int((v - lo) / step + 0.5) * step
    return round((v - lo) / (hi - lo), 6)


def main(path):
    presets = []
    for i, (name, cat, ch, purpose, vals) in enumerate(P):
        assert len(vals) == len(ORDER), name
        assert cat in CATS, name
        values = {lab: norm(lab, v) for lab, v in zip(ORDER, vals)}
        values["Preset"] = norm("Preset", i)
        assert len(name) <= 14 and 12 <= len(purpose) <= 60, (name, len(purpose))
        presets.append({"name": name, "category": cat, "character": ch, "purpose": purpose, "values": values})
    assert len(presets) == 20
    bank = {"app": "monsoon", "categories": CATS, "presets": presets}
    with open(path, "w") as f:
        json.dump(bank, f, indent=1)
        f.write("\n")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "assets/presets/monsoon.json")
