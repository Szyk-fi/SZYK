#!/usr/bin/env python3
"""Generates assets/presets/pedalboard.json: whole pedal chains (up to 10 slots, signal order = list order).

Regenerate: python3 tools/gen_pedalboard.py
The boards themselves are in tools/pb_boards_*.py (one `boards(B)` function each); levels trimmed by hand or by a
calibration run are in tools/pb_levels.json ({"Board Name": output 0..1}).

A chain link is a string "pedal_id[!] KEY=value,KEY=value": `!` bypasses the pedal; a knob takes 0..1, a switch takes
its label ("ASYM") or its index. Control names are checked against tools/pedal_catalogue.txt (a dump of the app's own
pedal table); keys are matched ignoring case, spaces and hyphens. `B(cat, name, character, purpose, bpm, *links)`.
Switches whose labels the catalogue cannot split unambiguously (SYNC, SPEED, TAP DIV) are not set by name.
"""
import json, re, os, sys

HERE = os.path.dirname(os.path.abspath(__file__))


def canon(s):
    s = re.sub(r"(?<=[A-Z])-(?=[A-Z])", "", s.upper())
    s = s.replace(" -", "M").replace(" +", "P")
    return re.sub(r"[^A-Z0-9]", "", s)


AMBIGUOUS = ("SYNC", "SPEED", "TAP DIV")
CAT = {}
cur = None
for ln in open(os.path.join(HERE, "pedal_catalogue.txt")):
    ln = ln.rstrip("\n")
    if not ln.strip():
        continue
    if not ln.startswith("   "):
        cur = ln.split()[0]
        CAT[cur] = {}
    else:
        m = re.match(r"\s+(.+?)\*? = ([\d.]+) (knob|sw) (.*)$", ln)
        name, kind, rest = m.group(1), m.group(3), m.group(4)
        labels = None
        if kind == "sw":
            labels = rest.split("/")
            if name.startswith(AMBIGUOUS):
                labels = None
        CAT[cur][canon(name)] = (name, labels, kind)

LEVELS = {}
lp = os.path.join(HERE, "pb_levels.json")
if os.path.exists(lp):
    LEVELS = json.load(open(lp))

PRESETS = []
ERRORS = []
NAMES = set()


def link(spec):
    spec = spec.strip()
    pid, _, rest = spec.partition(" ")
    off = pid.endswith("!")
    pid = pid.rstrip("!")
    assert pid in CAT, f"unknown pedal {pid}"
    out = {}
    for kv in [x for x in rest.split(",") if x.strip()]:
        k, _, v = kv.partition("=")
        k, v = k.strip(), v.strip()
        ck = canon(k)
        assert ck in CAT[pid], f"{pid}: no control {k!r} (or it is an ambiguous switch)"
        name, labels, kind = CAT[pid][ck]
        if kind == "sw":
            assert labels is not None, f"{pid}.{k}"
            v = labels.index(v) if v in labels else int(v)
            assert 0 <= v < len(labels), f"{pid}.{k} {v} not in {labels}"
        else:
            v = float(v)
            assert 0 <= v <= 1, f"{pid}.{k}={v}"
        out[name] = v
    return {"pedal": pid, "on": not off, "set": out}


def B(cat, name, char, purpose, bpm, *links, **opt):
    assert len(name) <= 24 and name not in NAMES, f"name {name!r}"
    assert 1 <= len(links) <= 10, name
    assert 12 <= len(purpose) <= 150, (name, len(purpose))
    NAMES.add(name)
    try:
        chain = [link(s) for s in links]
    except AssertionError as ex:
        ERRORS.append(f"{name}: {ex}")
        return
    e = {"name": name, "category": cat, "character": char, "purpose": purpose, "bpm": bpm, "chain": chain}
    if name in LEVELS:
        e["output"] = round(LEVELS[name], 3)
    elif "output" in opt:
        e["output"] = opt["output"]
    for k in ("width", "out_mode"):
        if k in opt:
            e[k] = opt[k]
    PRESETS.append(e)


def main():
    import importlib
    mods = sorted(f[:-3] for f in os.listdir(HERE) if re.match(r"pb_boards_.*\.py$", f))
    sys.path.insert(0, HERE)
    for m in mods:
        importlib.import_module(m).boards(B)
    if ERRORS:
        print("\n".join(ERRORS))
        sys.exit(1)
    cats = []
    for p in PRESETS:
        if p["category"] not in cats:
            cats.append(p["category"])
    out = {"app": "pedalboard", "categories": cats, "presets": PRESETS}
    json.dump(out, open(os.path.join(HERE, "..", "assets", "presets", "pedalboard.json"), "w"), indent=1)
    by = {}
    for p in PRESETS:
        by[p["category"]] = by.get(p["category"], 0) + 1
    print(len(PRESETS), "boards;", ", ".join(f"{c} {n}" for c, n in by.items()))


if __name__ == "__main__":
    main()
