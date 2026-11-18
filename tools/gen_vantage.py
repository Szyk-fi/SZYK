#!/usr/bin/env python3
"""Writes assets/presets/vantage.json: factory presets for VANTAGE (the two depth sensors as an instrument).

A preset names raw settings (the labels are the ones src/apps/vantage/model.rs DEFS uses); the file stores each as 0..1
(where the setting sits between its ends). The View is not part of a preset (it is a way of looking, not a sound).
Loudness: the voices are trimmed to match in dsp.rs (Kind::trim), so presets differ in feel, not in level.
"""
import json
import os

# label: (min, max, default)
DEFS = {
    "Mode": (0, 3, 0), "Voice": (0, 5, 0), "Pitch hand": (0, 1, 1), "Other hand": (0, 4, 1), "Scale": (0, 16, 7),
    "Root": (0, 11, 0), "Low note": (24, 72, 48), "Range": (1, 5, 2), "Glide": (0, 9, 4), "Hold": (0, 1, 0),
    "Pitch curve": (0, 4, 0), "Other curve": (0, 4, 0), "Far cut": (0, 9, 1), "Near cut": (0, 8, 1),
    "Brightness": (0, 10, 6), "Vibrato": (0, 10, 0), "Echo": (0, 10, 3), "Space": (0, 10, 4), "Chord": (0, 6, 0),
    "Pattern": (0, 4, 0), "Rate": (0, 5, 1), "Tempo": (60, 200, 100), "Duet offset": (-12, 24, 12),
}
CATS = ["Classic", "Pads", "Pluck", "Rhythm", "Wild"]
# modes LEAD 0 DUET 1 CHORD 2 ARP 3; voices SINE 0 SAW 1 BELL 2 PULSE 3 CHOIR 4 PLUCK 5
# other hand VOLUME 0 TIMBRE 1 BOTH 2 SPACE 3 MOTION 4; scales 0 FREE, then the music_scales order (7 = major pentatonic is
# the default, which is the safest sound on the planet).
P = [
    ("Etherwave", "Classic", "airy", "The old instrument: a free sine, gliding, volume under the left hand. Nothing snaps; you find the notes.",
     dict(Mode=0, Voice=0, Scale=0, Other=2, Glide=6, Vibrato=3, Echo=5, Space=7, Brightness=10)),
    ("Quiet Pentatonic", "Classic", "gentle", "A sine on the major pentatonic: wrong notes do not exist. The easiest way to start.",
     dict(Mode=0, Voice=0, Scale=7, Glide=4, Echo=5, Space=6, Brightness=10)),
    ("Glass Harp", "Classic", "glassy", "Bell tones on a wide range; far is low, near is high; the other hand brightens it.",
     dict(Mode=0, Voice=2, Scale=7, Range=3, Other=1, Brightness=7, Echo=4, Space=6, Glide=2)),
    ("Choir Of One", "Pads", "warm", "A vowel that opens as the other hand comes near. Slow glide, a long hall.",
     dict(Mode=0, Voice=4, Scale=7, Glide=7, Other=1, Brightness=5, Space=8, Echo=3, Vibrato=3)),
    ("Held Chord", "Pads", "lush", "A pad triad that follows your hand up and down the scale. Latch it and walk away.",
     dict(Mode=2, Voice=1, Scale=2, Chord=0, Glide=6, Brightness=4, Space=7, Echo=3, Hold=1)),
    ("Open Fifths", "Pads", "wide", "Open voicings on pulse waves, wide and slow. Brightness is the other hand.",
     dict(Mode=2, Voice=3, Scale=2, Chord=6, Other=1, Glide=5, Space=6, Echo=4, Brightness=5)),
    ("Sus Cloud", "Pads", "floating", "Suspended chords on a choir: nothing resolves, so nothing is ever wrong.",
     dict(Mode=2, Voice=4, Scale=7, Chord=3, Glide=7, Space=9, Echo=4, Brightness=4)),
    ("Two Hands Duet", "Classic", "playful", "Each hand plays a voice, a fifth-and-octave apart. Play one against the other.",
     dict(Mode=1, Voice=2, Scale=7, Range=2, Other=0, Space=5, Echo=4, Glide=3)),
    ("Pluck The Air", "Pluck", "bright", "Strings plucked as you move through notes. Quick moves ring, slow moves whisper.",
     dict(Mode=0, Voice=5, Scale=7, Glide=0, Brightness=7, Space=4, Echo=3, Range=3)),
    ("Harp Sweep", "Pluck", "silky", "A harp across four octaves: sweep a hand and every scale note rings.",
     dict(Mode=0, Voice=5, Scale=2, Range=4, Glide=0, Brightness=8, Echo=5, Space=6, Other=3)),
    ("Lidar Arp", "Rhythm", "driving", "A sixteenth arpeggio of the chord under the hand. Left hand sets the speed of the sweep.",
     dict(Mode=3, Voice=1, Scale=2, Chord=1, Pattern=0, Rate=3, Tempo=120, Brightness=6, Echo=5, Space=3)),
    ("Bell Rain", "Rhythm", "twinkling", "A random walk through a bell arpeggio at triplet speed.",
     dict(Mode=3, Voice=2, Scale=7, Chord=2, Pattern=3, Rate=2, Tempo=96, Space=7, Echo=5)),
    ("Pulse Chase", "Rhythm", "pulsing", "Up and down a pulse arpeggio, fast. The other hand pushes the tempo of the ear.",
     dict(Mode=3, Voice=3, Scale=2, Chord=0, Pattern=2, Rate=3, Tempo=132, Other=4, Brightness=7, Echo=4)),
    ("Siren", "Wild", "urgent", "A free saw with deep vibrato and a fast glide: every move is a siren.",
     dict(Mode=0, Voice=1, Scale=0, Glide=2, Vibrato=6, Brightness=8, Echo=5, Space=4, Range=4)),
    ("Sub And Sparkle", "Wild", "huge", "A low saw lead with a lot of reverb; the near zone is the loud one.",
     dict(Mode=0, Voice=1, Scale=7, Range=2, Low=36, Glide=5, Space=8, Echo=4, Brightness=4, Other=3)),
    ("Drift Lock", "Wild", "hypnotic", "A latched bell on a minor scale: set a note, let go, then colour it with the other hand.",
     dict(Mode=0, Voice=2, Scale=3, Hold=1, Glide=6, Other=1, Space=7, Echo=6, Brightness=6)),
]
KEYS = {"Other": "Other hand", "Low": "Low note", "Duet": "Duet offset"}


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
        "app": "vantage",
        "categories": CATS,
        "init": init,
        "presets": [
            {"name": n, "category": c, "character": ch, "purpose": pu, "values": values(o)} for (n, c, ch, pu, o) in P
        ],
    }
    out = os.path.join(os.path.dirname(__file__), "..", "assets", "presets", "vantage.json")
    with open(out, "w") as f:
        json.dump(bank, f, indent=1)
        f.write("\n")
    print("wrote", len(P), "presets")


if __name__ == "__main__":
    main()
