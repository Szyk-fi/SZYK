#!/usr/bin/env python3
"""Writes assets/presets/circuits.json: the factory bank of Circuits.

A preset is a *unit*: a SERIAL (which physical instrument), an AGE, a TEMP and the other environment controls, played
through one of the starter collections. Presets change tuning by cents, never loudness (the audit of the shared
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
    ("Collection", 0.0),
]


def age(years):
    """AGE norm for a number of years (params.rs: years = 60 * (10^n - 1) / 9)."""
    return round(math.log10(1.0 + 9.0 * years / 60.0), 5)


def temp(c):
    return round((c + 10.0) / 55.0, 5)


def serial(n):
    return round((n - 1) / 9998.0, 5)


import re

# the collection names come from the code, so the bank cannot drift from the list the app picks from
_src = open(os.path.join(ROOT, "src", "apps", "circuits", "collections.rs"), encoding="utf-8").read()
_names = re.search(r"pub const NAMES: \[&str; (\d+)\] = \[(.*?)\];", _src, re.S)
COLL = re.findall(r'"([^"]+)"', _names.group(2))
assert len(COLL) == int(_names.group(1)), "NAMES length"
ROLES = ["Cutoff", "Resonance", "Attack", "Release", "Shape", "Detune", "Rate", "Depth"]
for r in ROLES:
    DEFS.append((r, 0.5))


def coll(i):
    """Collection norm: a pick of len(COLL) (params.rs)."""
    return round(i / (len(COLL) - 1.0), 5)


# three presets per collection: a new unit, a 30 year old unit, and one warming up in a room of 12 to 45 C.
# A role control left at its centre default follows the collection (its pinned knob), so the presets set none.
P = []
for i, n in enumerate(COLL):
    t = n.title()
    P.append((t + " New", "Fresh", "clean" if i else "exact", "The %s collection on a new unit, serial %d. %s" % (n.lower(), i + 2 if i else 1, "No tolerances: the baseline." if i == 0 else "Tolerances as drawn."),
              dict({"Collection": coll(i), "Serial": serial(i + 2), "Chaos": 1.0} if i else {"Collection": coll(i), "Chaos": 0.0})))
    P.append((t + " Aged", "Aged", "tired", "The %s collection after thirty years: every part has drifted by its own amount." % n.lower(),
              {"Collection": coll(i), "Age": age(30), "Serial": serial(33 + i)}))
    P.append((t + " Warm", "Climate", "warming up", "The %s collection with WARM-UP on in a %d C room: press COLD START and listen to it settle." % (n.lower(), 12 + 3 * (i % 12)),
              {"Collection": coll(i), "Warm-up": 1.0, "Temp": temp(12 + 3 * (i % 12)), "Serial": serial(5 + i)}))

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
