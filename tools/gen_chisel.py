#!/usr/bin/env python3
"""Writes assets/presets/chisel.json: factory presets for CHISEL (sculpt sound with the shape of a hand).

A preset names raw settings (the labels are the ones src/apps/chisel/model.rs DEFS uses); the file stores each as 0..1
(where the setting sits between its ends). Only the SOUND settings are in a preset: how the sensors scan (grid, zone time,
range mode, the model's ambient light, noise) and how the picture looks (view, stage) are not a sound, so presets leave them alone.
Loudness: the engine matches the level of every spectrum (engine.rs TARGET_RMS), so presets differ in feel, not in level.
"""
import json
import os

# label: (min, max, default)
DEFS = {
    "Sculpt": (0, 1, 0), "Scale": (0, 16, 7), "Root": (0, 11, 0), "Low note": (24, 72, 40), "Range": (1, 5, 3),
    "Glide": (0, 9, 5), "Brightness": (0, 10, 6), "Tilt depth": (0, 10, 6), "Width": (0, 10, 4), "Echo": (0, 10, 3),
    "Space": (0, 10, 4), "Gestures": (0, 1, 1),
}
CATS = ["Classic", "Pads", "Bright", "Deep", "Wild"]
# Sculpt: HARMONICS 0 (the outline of the hand sets the harmonics), SLICES 1 (each row of the hand is its own spectrum).
# Scale 0 is free, 7 is the major pentatonic (the safest sound there is).
P = [
    ("First Clay", "Classic", "gentle", "The way in: a pentatonic voice whose colour is the outline of your hand. Wrong notes do not exist.",
     dict(Sculpt=0, Scale=7, Range=3, Glide=5, Brightness=6, Tilt=6, Width=4, Echo=3, Space=4)),
    ("Open Palm", "Classic", "airy", "Spread your fingers and it blooms; make a fist and it closes to a soft sine.",
     dict(Sculpt=0, Scale=7, Range=3, Glide=6, Brightness=9, Tilt=5, Width=5, Echo=4, Space=6)),
    ("Free Hand", "Classic", "expressive", "No scale at all: height is pitch, glide is short. You find the notes, like the old instruments.",
     dict(Sculpt=0, Scale=0, Range=3, Glide=3, Brightness=7, Tilt=6, Width=4, Echo=4, Space=5)),
    ("Slice Choir", "Pads", "warm", "Each row of the hand is a different voice; tilt walks through them. Slow glide, long hall.",
     dict(Sculpt=1, Scale=7, Range=2, Glide=7, Brightness=5, Tilt=8, Width=7, Echo=3, Space=8)),
    ("Held Breath", "Pads", "floating", "A minor pad: nothing sharp, everything slow. Freeze with SELECT and walk away.",
     dict(Sculpt=0, Scale=3, Range=2, Glide=8, Brightness=4, Tilt=4, Width=6, Echo=4, Space=9)),
    ("Wide Water", "Pads", "wide", "Stereo width up (the mono sum stays honest), tilt pans it side to side.",
     dict(Sculpt=1, Scale=7, Range=3, Glide=6, Brightness=6, Tilt=9, Width=9, Echo=5, Space=7)),
    ("Glass Relief", "Bright", "glassy", "Few high harmonics, lots of air: the ridge of your knuckles rings like a bell.",
     dict(Sculpt=0, Scale=7, Range=4, Glide=2, Brightness=9, Tilt=5, Width=5, Echo=5, Space=6)),
    ("Etched", "Bright", "crisp", "Fast glide and a dry echo: every move draws a clean line.",
     dict(Sculpt=0, Scale=2, Range=3, Glide=1, Brightness=8, Tilt=7, Width=3, Echo=6, Space=3)),
    ("Quartz Rows", "Bright", "sparkling", "Slices on a wide range: lift one side of the hand and the colour changes.",
     dict(Sculpt=1, Scale=7, Range=4, Glide=3, Brightness=8, Tilt=9, Width=6, Echo=4, Space=6)),
    ("Bedrock", "Deep", "huge", "A low voice, dark and thick. The near zone is high, so reach down to go deeper.",
     dict(Sculpt=0, Scale=7, Range=2, Low=28, Glide=6, Brightness=3, Tilt=4, Width=3, Echo=3, Space=5)),
    ("Cave Mouth", "Deep", "hollow", "Slices over a minor scale with the hall turned up. Tilt opens and closes the cave.",
     dict(Sculpt=1, Scale=3, Range=2, Low=30, Glide=7, Brightness=4, Tilt=8, Width=5, Echo=5, Space=9)),
    ("Siren", "Wild", "urgent", "Free pitch, quick glide and a bright edge: every move is a siren.",
     dict(Sculpt=0, Scale=0, Range=4, Glide=2, Brightness=9, Tilt=7, Width=4, Echo=5, Space=4)),
    ("Shatter", "Wild", "brittle", "Bright slices, short glide, long echo: shake your fingers and it breaks apart.",
     dict(Sculpt=1, Scale=2, Range=4, Glide=1, Brightness=10, Tilt=10, Width=8, Echo=8, Space=5)),
]
KEYS = {"Low": "Low note", "Tilt": "Tilt depth"}


def norm(label, v):
    lo, hi, _ = DEFS[label]
    return round((v - lo) / (hi - lo), 6)


def values(over):
    out = {}
    for k, v in over.items():
        k = KEYS.get(k, k)
        out[k] = norm(k, v)
    return out


def main():
    init = {k: norm(k, d) for k, (_, _, d) in DEFS.items()}
    bank = {
        "app": "chisel",
        "categories": CATS,
        "init": init,
        "presets": [
            {"name": n, "category": c, "character": ch, "purpose": pu, "values": values(o)} for (n, c, ch, pu, o) in P
        ],
    }
    out = os.path.join(os.path.dirname(__file__), "..", "assets", "presets", "chisel.json")
    with open(out, "w") as f:
        json.dump(bank, f, indent=1)
        f.write("\n")
    print("wrote", len(P), "presets")


if __name__ == "__main__":
    main()
