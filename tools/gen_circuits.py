#!/usr/bin/env python3
"""Writes assets/presets/circuits.json: the M1 factory bank of Circuits.

A preset is a *unit*: a SERIAL (which physical instrument), an AGE, a TEMP and the other environment controls, played
through the same eight reference oscillators. Presets change tuning by cents, never loudness (the audit of the shared
harness cannot tell units apart by ear, so `apps::circuits::preset_tests` measures the pitch each preset must give).
The label list and the defaults come from src/apps/circuits/params.rs; keep them in step.

    python3 tools/gen_circuits.py
"""
import json, math, os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# (label, default norm) in the order of params.rs
DEFS = [
    ("Level", 0.7),
    ("Age", 0.0),
    ("Temp", 35.0 / 55.0),
    ("Warm-up", 0.0),
    ("Serial", 0.0),
    ("Chaos", 1.0),
    ("Quality", 1.0),
]


def age(years):
    """AGE norm for a number of years (params.rs: years = 60 * (10^n - 1) / 9)."""
    return round(math.log10(1.0 + 9.0 * years / 60.0), 5)


def temp(c):
    return round((c + 10.0) / 55.0, 5)


def serial(n):
    return round((n - 1) / 9998.0, 5)


# name, category, character, purpose, values
P = [
    ("Reference Bench", "Fresh", "exact", "An idealised unit: no tolerances, new parts, 25 C. Everything in tune; the baseline to compare the others with.",
     {"Chaos": 0.0}),
    ("Premium Unit", "Fresh", "clean", "A new unit with premium parts, tolerances as drawn: a few cents of personal tuning.",
     {"Age": 0.0, "Chaos": 1.0}),
    ("Second Unit", "Fresh", "clean", "The same design as Premium Unit, serial 2: a different set of tolerances, so a different personal tuning.",
     {"Serial": serial(2)}),
    ("Late Unit", "Fresh", "clean", "Serial 4711: another unit off the same line.",
     {"Serial": serial(4711)}),
    ("Ten Years", "Aged", "slightly tired", "Ten years of wear: the transistors have drifted apart a little and the pair is no longer matched.",
     {"Age": age(10)}),
    ("Thirty Years", "Aged", "tired", "Thirty years: the converter pair has drifted apart enough to hear as an offset that grows with the pitch.",
     {"Age": age(30), "Serial": serial(33)}),
    ("End Of Life", "Aged", "worn out", "Sixty years, every part at the end of its life. Still plays, and the PARTS page shows which part to replace first.",
     {"Age": age(60), "Serial": serial(7)}),
    ("Aged And Cold", "Aged", "stiff", "Thirty years of wear in a cold room.",
     {"Age": age(30), "Temp": temp(5), "Serial": serial(33)}),
    ("Cold Room", "Climate", "cool", "A new unit at 5 C: the tempco resistor holds the scale, the cold shows only as a few cents.",
     {"Temp": temp(5)}),
    ("Hot Stage", "Climate", "warm", "A new unit at 40 C under stage lights.",
     {"Temp": temp(40)}),
    ("Cold Start", "Climate", "warming up", "WARM-UP is on: press COLD START and the pair and the tempco resistor warm up over minutes, pulling the tuning a few cents.",
     {"Warm-up": 1.0, "Serial": serial(12)}),
    ("Warm Worn Unit", "Climate", "warming up", "An old unit that warms up: the wear sets the offset and the warm-up moves it.",
     {"Warm-up": 1.0, "Age": age(30), "Temp": temp(30), "Serial": serial(5)}),
]

bank = {
    "app": "circuits",
    "categories": ["Fresh", "Aged", "Climate"],
    "init": {k: round(v, 5) for k, v in DEFS},
    "presets": [],
}
for name, cat, char, purpose, values in P:
    bank["presets"].append({"name": name, "category": cat, "character": char, "purpose": purpose, "values": values})

path = os.path.join(ROOT, "assets", "presets", "circuits.json")
with open(path, "w", encoding="utf-8") as f:
    json.dump(bank, f, indent=1)
    f.write("\n")
print(f"{len(P)} presets -> {path}")
