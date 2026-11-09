#!/usr/bin/env python3
"""Writes assets/presets/emcee.json.   Usage: python3 tools/gen_emcee.py assets/presets/emcee.json

Every preset is a style plus a use (what it is good for) and a few changed controls. The purpose line is made from the
preset's own numbers, so it cannot disagree with the settings. Nothing here was judged by ear; the character word is the
style's measured rhythm (syllables per bar, swing) in plain words.
"""
import json, sys

STYLES = ["BOOM BAP", "OLD SCHOOL", "WEST BOUNCE", "CALL & RESPONSE", "CRUNK CHANT", "TRAP TRIPLET", "DOUBLE TIME", "CHOPPER",
          "SING-RAP", "MUMBLE DRAG", "DRILL", "GRIME 140", "MULTISYLLABIC", "FREESTYLE", "ROBOT FLOW", "ABSTRACT POLY"]
VOICES = ["LOW", "MID", "HIGH", "RASP"]
KEYS = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
SCALES = ["MAJ PENT", "MIN PENT", "MINOR", "DORIAN", "BLUES", "CHROMATIC"]
CATS = {"Classic": [0, 1, 2], "Call & Chant": [3, 4], "Trap & Drill": [5, 10], "Fast": [6, 7, 11], "Melodic": [8, 9],
        "Technical": [12, 13], "Machine": [14, 15]}
CAT_OF = {s: c for c, l in CATS.items() for s in l}
SHORT = ["Boom Bap", "Old School", "West", "Call", "Crunk", "Trap", "Double", "Chopper", "Sing", "Mumble", "Drill", "Grime", "Multi", "Free", "Robot", "Poly"]
FEEL = ["laid-back", "bouncy", "swung", "shouted", "chanted", "triplet", "rushing", "relentless", "sung", "slurred",
        "clipped", "tense", "dense", "loose", "rigid", "angular"]

INIT = {"Style": 0.0, "Density": 0.5, "Swing": 0.5, "Pocket": 0.5, "Accent": 0.6, "Variation": 0.3, "Seed": 7 / 1023,
        "Length": 0.5, "Breath": 0.5, "Ad-libs": 0.5, "Voice": 1 / 3, "Size": 0.5, "Melody": 0.0, "Key": 0.0, "Scale": 0.2,
        "Glide": 0.35, "Grit": 0.1, "Bright": 0.5, "Stack": 0.0, "Level": 0.7, "Notes out": 0.0, "Voice on": 1.0, "Sync": 1.0}

# (variant name suffix, use, controls)
VARIANTS = [
    ("Straight", "A clean first pass: the style at its own settings, one voice, good for hearing what the style is.",
     dict(Variation=0.25, Breath=0.5, Grit=0.1, Stack=0.0)),
    ("Pocket Deep", "Sits behind the beat. Late pocket and a wider swing; a drummer's idea of a lazy syllable.",
     dict(Pocket=0.28, Swing=0.66, Variation=0.35, Voice=2 / 3, Size=0.62)),
    ("Hype Stack", "Three stacked voices, hard accents and a rasp. Pushes a hook or a drop.",
     dict(Accent=0.9, Density=0.6, Grit=0.55, Stack=1.0, Voice=1.0, **{"Ad-libs": 0.85})),
    ("Gate Machine", "Trigger-only drum: voice off, notes out on the drum map, so each syllable plays a kit piece.",
     dict(**{"Voice on": 0.0, "Notes out": 1.0}, Density=0.55, Variation=0.15, Accent=0.75)),
    ("Sung Hook", "The style's rhythm sung on a scale, with glide: babble as a melody line you can sit chords under.",
     dict(Melody=0.85, Scale=0.2, Key=0.75, Glide=0.55, Voice=2 / 3, Bright=0.6, Grit=0.05)),
    ("Sparse Verse", "Half the syllables and more air. Leaves room for another part while still giving gates and CV.",
     dict(Density=0.25, Breath=0.8, **{"Ad-libs": 0.2}, Variation=0.5, Length=1.0)),
    ("Packed Bar", "As many syllables as the style allows, short loop. Tight rhythmic CV for modulating anything.",
     dict(Density=0.95, Length=0.0, Variation=0.1, Accent=0.5, Pocket=0.5)),
]


def pick(i, n):
    return i / (n - 1)


def main(path):
    presets = []
    used = set()
    for si, sname in enumerate(STYLES):
        for vi, (suffix, use, ctl) in enumerate(VARIANTS):
            # not every variant suits every style: the machine styles have no sung hook, the chants no sparse verse
            if suffix == "Sung Hook" and si in (14, 4):
                continue
            if suffix == "Sparse Verse" and si in (4, 7, 13):
                continue
            v = dict(INIT)
            v["Style"] = pick(si, len(STYLES))
            v["Seed"] = ((si * 97 + vi * 31 + 11) % 1024) / 1023
            v.update(ctl)
            if "Voice" not in ctl:
                v["Voice"] = pick((si + vi) % 4, 4) if si not in (8,) else pick(2, 4)
            if suffix == "Pocket Deep" and si in (5, 10, 11):
                v["Pocket"] = 0.4  # triplet and drill grids keep closer to the click
            name = f"{SHORT[si]} {suffix}"[:24]
            if name in used:
                continue
            used.add(name)
            vname = VOICES[round(v["Voice"] * 3)]
            kname = KEYS[round(v["Key"] * 11)]
            sc = SCALES[round(v["Scale"] * 5)]
            bits = [use]
            bits.append(f"{sname.title()} flow, {vname.lower()} voice, density {v['Density']*100:.0f} %, swing {(v['Swing']-.5)*200:+.0f}, pocket {(v['Pocket']-.5)*200:+.0f}.")
            if v["Melody"] > 0:
                bits.append(f"Melody {v['Melody']*100:.0f} % in {kname} {sc.lower()}.")
            if v["Voice on"] < 0.5:
                bits.append("Voice muted; gates, CV and notes still run.")
            presets.append({"name": name, "category": [c for c, l in CATS.items() if si in l][0],
                            "character": FEEL[si], "purpose": " ".join(bits), "values": v})
    out = {"app": "emcee", "categories": list(CATS.keys()), "init": INIT, "first": [], "presets": presets}
    json.dump(out, open(path, "w"), indent=1)
    print(len(presets), "presets")


main(sys.argv[1] if len(sys.argv) > 1 else "assets/presets/emcee.json")
