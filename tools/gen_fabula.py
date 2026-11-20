#!/usr/bin/env python3
"""Writes assets/presets/fabula.json: factory patterns for FABULA (the pattern generator).

A Fabula preset names raw settings (the labels are the ones src/apps/fabula/model.rs DEFS uses); the file stores each as 0..1 (where
the setting sits between its ends). A pattern is made from its settings and its seed, so loading a preset regenerates exactly the
same pattern on every machine; nothing else is stored. View, mode, lane and transport are the player's, so presets leave them alone.
The DEFS table is read from model.rs so the two can never disagree.
"""
import json
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
MODEL = os.path.join(HERE, "..", "src", "apps", "fabula", "model.rs")


def read_defs():
    src = open(MODEL).read()
    body = src[src.index("pub static DEFS"):]
    out = {}
    for m in re.finditer(r'\bdw?\("([^"]+)",\s*(-?\d+),\s*(-?\d+),\s*(-?\d+)\)', body):
        out[m.group(1)] = (int(m.group(2)), int(m.group(3)), int(m.group(4)))
    return out


DEFS = read_defs()

# short names for the labels
KEYS = {"Lead": "Lead engine", "Euclid": "Euclid turn", "Leap": "Leap limit", "Rule": "Automaton", "Poly": "Polyrhythm",
        "Prog": "Progression", "Comp": "Chord comp", "Bass": "Bass type", "Kit": "Drum kit", "Mark": "Markov source",
        "Bpm": "Tempo", "Dens": "Density", "Surp": "Surprise", "Rep": "Repeat", "Tens": "Tension", "Hum": "Humanize",
        "Dyn": "Dynamics", "Ratch": "Ratchets", "Len": "Length", "Res": "Resolution", "Oct": "Octave", "Intent": "Intent",
        "Gate": "Gate", "Fill": "Fill", "Phrase": "Phrase", "Meter": "Meter", "Scale": "Scale", "Root": "Root", "Seed": "Seed",
        "Swing": "Swing"}

# style defaults, as model.rs style_values: scale, bpm, lead, bass, comp, kit, prog, dens, swing, meter
STYLE = {
    0: (6, 70, 1, 5, 5, 11, 1, 3, 0, 0),
    1: (3, 124, 3, 1, 3, 1, 3, 5, 0, 0),
    2: (8, 132, 4, 0, 2, 2, 13, 5, 0, 0),
    3: (2, 172, 2, 5, 5, 3, 3, 6, 0, 0),
    4: (7, 88, 0, 4, 4, 4, 4, 5, 3, 0),
    5: (2, 140, 1, 5, 6, 5, 3, 6, 0, 0),
    6: (3, 104, 0, 4, 2, 6, 8, 6, 2, 0),
    7: (7, 72, 2, 5, 3, 7, 5, 4, 0, 0),
    8: (2, 100, 0, 1, 5, 8, 4, 5, 0, 0),
    9: (1, 100, 0, 0, 4, 9, 1, 5, 0, 0),
    10: (1, 96, 0, 0, 2, 10, 8, 4, 0, 1),
    11: (8, 130, 5, 6, 0, 2, 13, 6, 0, 0),
}
STYLE_KEYS = ["Scale", "Tempo", "Lead engine", "Bass type", "Chord comp", "Drum kit", "Progression", "Density", "Swing", "Meter"]
STYLE_NAMES = {"AMBIENT": 0, "HOUSE": 1, "TECHNO": 2, "DNB": 3, "HIPHOP": 4, "TRAP": 5, "FUNK": 6, "DUB": 7, "SYNTH": 8, "POP": 9, "WALTZ": 10, "ACID": 11}

CATS = ["Ambient", "Dance", "Beats", "Funk and Soul", "Odd Meters", "Single Notes", "Long Form", "Weird"]

# name, category, character, purpose, style, overrides (length: 0 1 NOTE, 1 1 BEAT, 2 1/2 BAR, 3 1 BAR, 4 2, 5 3, 6 4, 7 6, 8 8, 9 12, 10 16 BARS)
P = [
    ("Slow Tide", "Ambient", "calm", "Four bars of a sparse contour over long held chords. Nothing hurries.", "AMBIENT",
     dict(Len=6, Seed=11, Root=9, Dens=3, Surp=2, Rep=8, Tens=3, Intent=2, Gate=9)),
    ("Lantern Room", "Ambient", "warm", "A pentatonic melody that wanders and always comes home, over a pad.", "AMBIENT",
     dict(Len=7, Seed=24, Root=2, Lead=0, Dens=4, Surp=3, Rep=7, Tens=3, Comp=5, Prog=2, Bpm=64)),
    ("Long Fog", "Ambient", "vast", "Sixteen bars in which almost nothing happens, slowly: a tension curve that only rises.", "AMBIENT",
     dict(Len=10, Seed=303, Root=4, Dens=2, Surp=1, Rep=9, Tens=1, Intent=1, Bpm=58, Gate=10)),
    ("Night Drive", "Dance", "driving", "A four-on-the-floor house bar with an offbeat stab and a rolling Euclidean lead.", "HOUSE",
     dict(Len=6, Seed=7, Root=7, Dens=5, Euclid=3, Bpm=122)),
    ("Warehouse", "Dance", "hard", "Techno: the kick never lets go and the lead is a cellular automaton.", "TECHNO",
     dict(Len=6, Seed=19, Root=0, Rule=0, Dens=6, Surp=4, Bpm=134)),
    ("Acid Window", "Dance", "squelchy", "A fractal lead over an acid bass: eight bars that mutate as they go.", "ACID",
     dict(Len=8, Seed=88, Root=9, Dens=6, Surp=5, Ratch=4, Bpm=128)),
    ("Sunrise Set", "Dance", "uplifting", "Sixteen bars that build: a tension ramp, a fill on the last bar, a lead that climbs.", "HOUSE",
     dict(Len=10, Seed=5, Root=5, Scale=1, Phrase=2, Tens=1, Dens=5, Intent=6, Prog=3)),
    ("Rain Dance", "Dance", "bright", "House at a gentle pace with swung hats and a pentatonic hook.", "HOUSE",
     dict(Len=6, Seed=31, Root=7, Scale=6, Swing=2, Lead=0, Bpm=118)),
    ("Jungle Hands", "Beats", "frantic", "Drum and bass: a syncopated kick, ghost snares, a Markov lead that keeps surprising.", "DNB",
     dict(Len=6, Seed=42, Root=4, Surp=6, Dens=6, Ratch=5, Bpm=172)),
    ("Basement Tape", "Beats", "dusty", "Lazy hip hop with a swung grid and a short motif that comes back changed.", "HIPHOP",
     dict(Len=6, Seed=3, Root=10, Swing=4, Hum=5, Bpm=84)),
    ("Hi-Hat Rain", "Beats", "nervous", "Trap: sparse kicks, ratcheted hats, a dark minor line.", "TRAP",
     dict(Len=6, Seed=61, Root=1, Ratch=8, Surp=5, Bpm=140)),
    ("Echo Chamber", "Beats", "spacious", "Dub: the snare on three, the bass underneath, a Markov lead leaving gaps.", "DUB",
     dict(Len=7, Seed=9, Root=7, Dens=3, Bpm=70)),
    ("Corner Shop", "Funk and Soul", "bouncy", "A funk bar with sixteenth ghost notes and a walking bass.", "FUNK",
     dict(Len=6, Seed=14, Root=4, Dens=7, Hum=4, Bass=3, Bpm=106)),
    ("Sunday Soul", "Funk and Soul", "smooth", "Pop in major: a clear tune, a root bass and syncopated chords.", "POP",
     dict(Len=6, Seed=27, Root=0, Hum=3, Prog=1, Bpm=96)),
    ("Late Bus", "Funk and Soul", "swung", "A dorian groove with a heavy swing and a motif that gets answered.", "FUNK",
     dict(Len=7, Seed=52, Root=2, Swing=4, Phrase=1, Bpm=100)),
    ("Waltz for Nobody", "Odd Meters", "gentle", "Three-four: a bass on one, chords on two and three, a tune with room.", "WALTZ",
     dict(Len=6, Seed=8, Root=5, Hum=3, Bpm=92)),
    ("Five Doors", "Odd Meters", "restless", "Five-four, grouped three and two: a Euclidean lead that follows the groups.", "TECHNO",
     dict(Len=7, Seed=36, Root=2, Meter=3, Lead=3, Dens=5, Bpm=118)),
    ("Seven Steps", "Odd Meters", "lopsided", "Seven-eight, grouped two two three: a bouncing bass and a motif in sevens.", "SYNTH",
     dict(Len=7, Seed=71, Root=9, Meter=9, Dens=5, Bpm=126)),
    ("Twelve Eight Rain", "Odd Meters", "rolling", "A slow twelve-eight swing with triplet hats and a patient bass.", "HIPHOP",
     dict(Len=6, Seed=18, Root=7, Meter=11, Res=4, Bpm=78)),
    ("Triplet Garden", "Odd Meters", "playful", "Four-four in triplets: a lead on the eighth-note triplet grid over a normal kick.", "POP",
     dict(Len=6, Seed=29, Root=0, Res=4, Lead=1, Dens=5, Bpm=104)),
    ("One Drop", "Single Notes", "minimal", "A single note whose rhythm does all the work: accents, ghosts and a ratchet over two bars.", "TECHNO",
     dict(Len=4, Seed=4, Root=9, Lead=7, Ratch=4, Dens=5, On1=0, On2=0, On3=0)),
    ("Heartbeat", "Single Notes", "pulse", "One bar, one pitch, a pulse like a heart: strong, soft, strong, soft, rest.", "AMBIENT",
     dict(Len=3, Seed=2, Root=0, Lead=7, Dens=3, On1=0, On2=0, On3=0, Bpm=72)),
    ("Single Hit", "Single Notes", "bare", "The smallest pattern there is: one note, one step, looped.", "TECHNO",
     dict(Len=0, Seed=1, Lead=7, On1=0, On2=0, On3=0)),
    ("Pedal", "Single Notes", "hypnotic", "A pedal tone over four bars with the chords moving underneath it.", "SYNTH",
     dict(Len=6, Seed=15, Root=2, Lead=7, Dens=6, On3=0, Bpm=110)),
    ("Four Kinds of Rain", "Long Form", "developing", "Eight bars in the form A A B A: the motif returns, sequenced and inverted.", "POP",
     dict(Len=8, Seed=101, Root=7, Phrase=4, Rep=7, Bpm=108)),
    ("Call and Response", "Long Form", "talkative", "Four bars call, four bars answer, on a dorian vamp.", "FUNK",
     dict(Len=8, Seed=77, Root=2, Phrase=1, Lead=0, Bpm=102)),
    ("The Long Build", "Long Form", "rising", "Twelve bars of rising tension with the drums entering and a fill at the end.", "TECHNO",
     dict(Len=9, Seed=12, Root=4, Phrase=2, Tens=1, Fill=1, Bpm=130)),
    ("Sixteen Doors", "Long Form", "epic", "Sixteen bars of arch-shaped tension, a phrase that breathes, a bass that walks.", "SYNTH",
     dict(Len=10, Seed=202, Root=9, Phrase=3, Tens=3, Bass=3, Bpm=96)),
    ("Rule Thirty", "Weird", "unpredictable", "A cellular automaton, rule 30: a rhythm no one would write, and it repeats.", "TECHNO",
     dict(Len=6, Seed=30, Lead=4, Rule=0, Dens=6, Surp=7, Bpm=124)),
    ("Polyrhythm Clock", "Weird", "mechanical", "Three against four against five: a lead built from interlocking cycles.", "SYNTH",
     dict(Len=6, Seed=345, Lead=6, Poly=1, Dens=6, Bpm=112)),
    ("Fractal Fern", "Weird", "organic", "An L-system melody: the same shape at three sizes.", "AMBIENT",
     dict(Len=7, Seed=60, Lead=5, Dens=5, Surp=4, Bpm=84)),
    ("Wild Card", "Weird", "reckless", "Intent turned all the way up: everything is a little more, nothing is quite repeated.", "ACID",
     dict(Len=7, Seed=666, Intent=10, Surp=9, Ratch=7, Dens=7, Rep=2, Bpm=136)),
]


def norm(label, v):
    lo, hi, _ = DEFS[label]
    v = max(lo, min(hi, v))
    return round((v - lo) / (hi - lo), 6)


def settings(style, over):
    sid = STYLE_NAMES[style]
    vals = {"Style": sid}
    for k, v in zip(STYLE_KEYS, STYLE[sid]):
        vals[k] = v
    for k, v in over.items():
        vals[{"On1": "Bass lane", "On2": "Chords lane", "On3": "Drums lane"}.get(k, KEYS.get(k, k))] = v
    return vals


def main():
    init = {k: norm(k, d) for k, (_, _, d) in DEFS.items() if k not in ("View", "Mode", "Lane", "Transport")}
    presets = []
    for (n, c, ch, pu, style, over) in P:
        vals = settings(style, over)
        for k in vals:
            assert k in DEFS, (n, k)
        presets.append({"name": n, "category": c, "character": ch, "purpose": pu, "values": {k: norm(k, v) for k, v in vals.items()}})
    assert len({p["name"] for p in presets}) == len(presets)
    bank = {"app": "fabula", "categories": CATS, "init": init, "presets": presets}
    out = os.path.join(HERE, "..", "assets", "presets", "fabula.json")
    with open(out, "w") as f:
        json.dump(bank, f, indent=1)
        f.write("\n")
    print("wrote", len(presets), "presets")


if __name__ == "__main__":
    main()
