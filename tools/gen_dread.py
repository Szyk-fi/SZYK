#!/usr/bin/env python3
"""Writes assets/presets/dread.json, the factory bank of DREAD.

Every preset is written in the control's own unit (Hz, seconds, cents, a choice by name) under the lower-case,
space-free form of its label ("awave", "ampattack", "hallmix", "m3src"); this script reads src/apps/dread/params.rs
for the labels, defaults, ranges and choice lists and writes the 0..1 positions the bank format wants. A preset
names only what it sets; the rest is the bank's init (the control defaults). Run:

    python3 tools/gen_dread.py assets/presets/dread.json
"""
import json, math, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = open(os.path.join(HERE, "..", "src", "apps", "dread", "params.rs")).read()

# ---------------------------------------------------------------- the control list, read from the Rust source
LISTS = {}
for m in re.finditer(r'pub const (\w+): &\[&str\] = &\[([^\]]*)\];', SRC):
    LISTS[m.group(1)] = re.findall(r'"([^"]*)"', m.group(2))

DEFS = {}  # alias -> dict(label, default, kind, args)
ORDER = []
row = re.compile(r'^\s+(\w+) "([^"]+)" (pk\(\d+, \d+\)|[-\d.]+), (.+), (\w+);\s*$')
for line in SRC.splitlines():
    m = row.match(line)
    if not m:
        continue
    _id, label, dflt, kind, _grp = m.groups()
    if dflt.startswith("pk"):
        a, b = map(int, re.findall(r"\d+", dflt))
        dflt = a / (b - 1)
    else:
        dflt = float(dflt)
    k = re.match(r"(Amt|Bi|Pick|Semi|Exp|Lin)(?:\((.*)\))?$", kind.strip())
    kk, args = k.group(1), k.group(2)
    if kk == "Pick":
        args = LISTS[args.strip()] if args.strip() in LISTS else None
        if args is None:
            args = LISTS["FILTER_MODES_P"]
    elif kk == "Semi":
        args = float(args)
    elif kk in ("Exp", "Lin"):
        a, b, _u = [x.strip() for x in args.split(",")]
        args = (float(a), float(b))
    alias = re.sub(r"[^a-z0-9]", "", label.lower())
    DEFS[alias] = dict(label=label, default=dflt, kind=kk, args=args)
    ORDER.append(alias)

MOD_SRC = LISTS["MOD_SRC"]
MATRIX_DEFAULTS = [("STICK Y", "CUTOFF", 0.3), ("STICK X", "PITCH", 0.1667), ("HAND L", "ABYSS", 0.5), ("HAND R", "DRIVE", 0.4)]
# MOD_DST is declared as a multi-line array; read it separately
dst_m = re.search(r"pub const MOD_DST: &\[&str\] = &\[(.*?)\];", SRC, re.S)
MOD_DST = re.findall(r'"([^"]*)"', dst_m.group(1))


def pick_index(lst, v):
    s = str(v)
    for cand in (s, "+" + s):
        if cand in lst:
            return lst.index(cand)
    if isinstance(v, str):
        u = v.upper()
        if u in lst:
            return lst.index(u)
        raise KeyError(f"{v!r} is not one of {lst}")
    if isinstance(v, int) and 0 <= v < len(lst):
        return v
    raise KeyError(f"{v!r} is not one of {lst}")


def norm(alias, v):
    d = DEFS[alias]
    k, a = d["kind"], d["args"]
    if k == "Amt":
        x = float(v)
    elif k == "Bi":
        x = (float(v) + 1) / 2
    elif k == "Pick":
        x = pick_index(a, v) / (len(a) - 1)
    elif k == "Semi":
        x = float(v) / (2 * a) + 0.5
    elif k == "Exp":
        x = math.log(max(float(v), a[0]) / a[0]) / math.log(a[1] / a[0])
    else:
        x = (float(v) - a[0]) / (a[1] - a[0])
    return round(min(1.0, max(0.0, x)), 5)


def init_values():
    out = {}
    for alias in ORDER:
        out[DEFS[alias]["label"]] = round(DEFS[alias]["default"], 5)
    for s in range(12):
        src, dst, amt = ("OFF", "OFF", 0.0) if s < 8 else MATRIX_DEFAULTS[s - 8]
        out[f"M{s+1} Src"] = round(MOD_SRC.index(src) / (len(MOD_SRC) - 1), 5)
        out[f"M{s+1} Dest"] = round(MOD_DST.index(dst) / (len(MOD_DST) - 1), 5)
        out[f"M{s+1} Amt"] = round(0.5 + amt * 0.5, 5)
    return out


CATS = ["Drone", "Bass", "Pad", "Lead", "Impact", "Texture", "Choir", "Arp", "Pulse", "Noir"]
BASE = {}      # category -> dict of overrides every preset of the category starts from
PRESETS = []   # (cat, name, character, why, values, matrix)
NOTE = {"Drone": 36, "Bass": 36, "Pad": 48, "Lead": 60, "Impact": 36, "Texture": 48, "Choir": 55, "Arp": 48, "Pulse": 48, "Noir": 60}


SHORT = {"mode": "playmode", "filtenv": "filterenv", "filtdrive": "filterdrive", "filtmode": "filtermode", "metaloct": "metaloctave",
         "suboct": "suboctave", "noisecolor": "noisecolour", "aoct": "aoctave", "boct": "boctave", "f2res": "f2reso", "f2mode": "filter2"}


def P(cat, name, character, why, mm=(), xp=None, **kw):
    """mm: up to eight matrix routes (slots 1..8). xp: {slot: (source, destination, amount)} for the expression slots
    9..12, when a preset wants the stick or a hand to do something other than the default (see MATRIX_DEFAULTS)."""
    PRESETS.append((cat, name, character, why, kw, list(mm), dict(xp or {})))


def build():
    init = init_values()
    presets = []
    for cat, name, character, why, kw, mm, xp in PRESETS:
        vals = {}
        merged = dict(BASE.get(cat, {}))
        merged.update(kw)
        for alias, v in merged.items():
            alias = SHORT.get(alias, alias)
            if alias not in DEFS:
                raise KeyError(f"{name}: unknown control '{alias}'")
            vals[DEFS[alias]["label"]] = norm(alias, v)
        if len(mm) > 8:
            raise ValueError(f"{name}: more than 8 matrix routes")
        routes = [(i + 1, r) for i, r in enumerate(mm)]
        for s in xp:
            if not 9 <= s <= 12:
                raise ValueError(f"{name}: xp slot {s} is not an expression slot (9..12)")
        routes += sorted(xp.items())
        for s, (src, dst, amt) in routes:
            vals[f"M{s} Src"] = round(MOD_SRC.index(src) / (len(MOD_SRC) - 1), 5)
            vals[f"M{s} Dest"] = round(MOD_DST.index(dst) / (len(MOD_DST) - 1), 5)
            vals[f"M{s} Amt"] = round(0.5 + amt * 0.5, 5)
        assert len(name) <= 24, name
        assert len(why) >= 12, name
        presets.append({"name": name, "category": cat, "character": character, "purpose": why, "values": vals})
    names = [p["name"] for p in presets]
    assert len(set(names)) == len(names), "duplicate preset names"
    return {"app": "dread", "categories": CATS, "init": init, "presets": presets}


from dread_presets import load  # noqa: E402  (the preset tables, in tools/dread_presets.py)

if __name__ == "__main__":
    load(sys.modules[__name__])
    bank = build()
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "assets", "presets", "dread.json")
    with open(out, "w") as f:
        json.dump(bank, f, indent=1)
        f.write("\n")
    print(f"{len(bank['presets'])} presets -> {out}")
