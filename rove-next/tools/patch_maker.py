#!/usr/bin/env python3
"""Make a playable instrument as a voice patch, from shared DSP blocks.

    patch_maker.py --id my_pad --title "My Pad" [--brief "warm slow pad"]
                   [--seed N] [--ollama] [--out DIR] [--runtime CMD]

Without --ollama (or when Ollama is unreachable or keeps answering with a
patch that fails the check), a random patch is built from templates, so one
press always gives a working instrument. With --ollama the local model
(ROVE_OLLAMA_HOST / ROVE_OLLAMA_MODEL, default qwen2.5-coder:7b) fills in the
design checklist (source, waves, filter, envelope...) as schema-constrained
JSON, like the App Maker; anything it leaves out or gets wrong is filled at
random. A 7B model asked to wire raw block graphs loops and repeats wires,
so it only ever picks options here; the graph is built from them.

Every result is run through `rove-runtime patch check` (plays, stays finite,
voices end) and wrapped with `rove-runtime patch cartridge`. Writes
OUT/ID.patch and OUT/ID-1.roveapp and prints both paths. Standard library
only, same approach as the App Maker's Ollama client.
"""
import argparse
import json
import os
import random
import shlex
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request

DEFAULT_HOST = "http://127.0.0.1:11434"
DEFAULT_MODEL = "qwen2.5-coder:7b"
HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_RUNTIME = f"cargo run -q --manifest-path {os.path.join(HERE, '..', 'Cargo.toml')} -p rove-runtime --"


def runtime(cmd, *args):
    proc = subprocess.run(shlex.split(cmd) + list(args), capture_output=True, text=True)
    return proc.returncode == 0, proc.stdout, proc.stderr.strip()


# --- patch description -> ROVE-PATCH text -------------------------------

def to_text(p):
    """p: {voices, macros:[{slot,id,label}], blocks:[{name,kind,settings}],
    wires:[{from,to}], out:[l,r], end}"""
    lines = ["ROVE-PATCH 1", f"voices {int(p['voices'])}"]
    for m in p["macros"]:
        lines.append(f"macro {int(m['slot'])} {m['id']} {m['label']}")
    for b in p["blocks"]:
        settings = " ".join(f"{k}={v:g}" for k, v in sorted(b.get("settings", {}).items()))
        lines.append(f"block {b['name']} {b['kind']} {settings}".rstrip())
    for w in p["wires"]:
        src = w["from"]
        if isinstance(src, (int, float)):
            src = f"{src:g}"
        lines.append(f"wire {src} {w['to']}")
    lines.append(f"out {p['out'][0]} {p['out'][1]}")
    lines.append(f"end {p['end']}")
    return "\n".join(lines) + "\n"


# --- random fill --------------------------------------------------------

class Builder:
    def __init__(self):
        self.blocks, self.wires, self.macros = [], [], []
        self.count = 0

    def block(self, kind, **settings):
        self.count += 1
        name = f"{kind.split('.')[0]}{self.count}"
        self.blocks.append({"name": name, "kind": kind, "settings": settings})
        return name

    def wire(self, src, dst):
        self.wires.append({"from": src, "to": dst})

    def op(self, kind, a, b):
        n = self.block(kind)
        self.wire(a, f"{n}.a")
        self.wire(b, f"{n}.b")
        return f"{n}.out"

    def macro(self, ident, label):
        slot = len(self.macros)
        self.macros.append({"slot": slot, "id": ident, "label": label})
        return f"macro.{ident}"


# A design is a checklist of choices; the graph is built from it, so a
# small local model only has to pick options, never wire blocks.
DESIGN = {
    "source": ["plaits", "two_oscillators", "oscillator_and_noise"],
    "wave_a": ["saw", "pulse", "triangle"],
    "wave_b": ["saw", "pulse", "triangle"],
    "filter": ["none", "low24", "low12", "band12", "high12"],
    "filter_lfo": ["off", "slow", "fast"],
    "attack": ["instant", "short", "medium", "slow"],
    "length": ["pluck", "medium", "long"],
    "release": ["short", "medium", "long"],
    "voices": [4, 6, 8],
}
NUMBERS = {"morph": (0.0, 1.0), "drive": (0.8, 1.6), "filter_decay_ms": (50, 1500),
           "lfo_depth": (1.0, 12.0), "spread": (0.05, 0.5)}
WAVES = {"saw": 0, "pulse": 1, "triangle": 2}
MODES = {"low24": 0, "low12": 1, "band12": 3, "high12": 5}
ATTACK = {"instant": 1, "short": 8, "medium": 120, "slow": 900}
RELEASE = {"short": 120, "medium": 400, "long": 1800}
LENGTH = {"pluck": (150, 0.0), "medium": (400, 0.6), "long": (1200, 0.85)}


def random_design(rng, brief=""):
    d = {k: rng.choice(v) for k, v in DESIGN.items()}
    d.update({k: round(rng.uniform(*r), 2) for k, r in NUMBERS.items()})
    words = brief.lower()
    if any(w in words for w in ("pad", "slow", "ambient", "drone", "soft")):
        d.update(attack=rng.choice(["medium", "slow"]), length="long", release="long")
    if any(w in words for w in ("pluck", "perc", "stab", "short", "drum")):
        d.update(attack="instant", length="pluck", release="short")
    if "bass" in words:
        d.update(filter=rng.choice(["low24", "low12"]))
    return d


def clean_design(answer, rng, brief):
    """Keep the model's valid picks; anything missing or invalid is random."""
    d = random_design(rng, brief)
    for k, options in DESIGN.items():
        if isinstance(answer, dict) and answer.get(k) in options:
            d[k] = answer[k]
    for k, (lo, hi) in NUMBERS.items():
        v = answer.get(k) if isinstance(answer, dict) else None
        if isinstance(v, (int, float)) and lo <= v <= hi:
            d[k] = round(float(v), 2)
    return d


def build(d):
    b = Builder()
    if d["source"] == "plaits":
        osc = b.block("plaits.va")
        b.wire("voice.note", f"{osc}.note")
        b.wire(b.macro("harmonics", "Harmonics"), f"{osc}.harmonics")
        b.wire(b.macro("timbre", "Timbre"), f"{osc}.timbre")
        b.wire(d["morph"], f"{osc}.morph")
        sound = b.op("add", f"{osc}.main", f"{osc}.aux")
    else:
        detune = b.op("mul", b.macro("detune", "Detune"), d["spread"])
        a = b.block("osc", wave=WAVES[d["wave_a"]])
        b.wire("voice.note", f"{a}.note")
        b.wire(0.5, f"{a}.width")
        if d["source"] == "two_oscillators":
            c = b.block("osc", wave=WAVES[d["wave_b"]])
            b.wire(b.op("add", "voice.note", detune), f"{c}.note")
            b.wire(d["morph"], f"{c}.width")
            sound = b.op("add", f"{a}.out", f"{c}.out")
        else:
            n = b.block("noise", seed=7)
            sound = b.op("add", f"{a}.out", b.op("mul", f"{n}.out", detune))
    if d["filter"] != "none":
        cutoff = b.op("add", b.op("mul", b.macro("cutoff", "Cutoff"), 96), 24)
        fenv = b.block("adsr", attack=1, decay=d["filter_decay_ms"], sustain=0.2, release=300)
        b.wire("voice.gate", f"{fenv}.gate")
        sweep = b.op("mul", b.op("mul", f"{fenv}.env", b.macro("sweep", "Env Amount")), 60)
        cut = b.op("add", cutoff, sweep)
        if d["filter_lfo"] != "off":
            lfo = b.block("lfo", shape=0, seed=3)
            b.wire(0.4 if d["filter_lfo"] == "slow" else 5.0, f"{lfo}.rate")
            cut = b.op("add", cut, b.op("mul", f"{lfo}.out", d["lfo_depth"]))
        f = b.block("ladder", mode=MODES[d["filter"]], drive=d["drive"])
        b.wire(sound, f"{f}.in")
        b.wire(cut, f"{f}.cutoff")
        b.wire(b.macro("resonance", "Resonance"), f"{f}.resonance")
        sound = f"{f}.out"
    decay, sustain = LENGTH[d["length"]]
    env = b.block("adsr", attack=ATTACK[d["attack"]], decay=decay, sustain=sustain,
                  release=RELEASE[d["release"]])
    b.wire("voice.gate", f"{env}.gate")
    level = b.op("mul", b.op("mul", f"{env}.env", "voice.velocity"), 0.15)
    out = b.op("mul", sound, level)
    return {"voices": d["voices"], "macros": b.macros, "blocks": b.blocks,
            "wires": b.wires, "out": [out, out], "end": env}


def random_patch(rng, brief=""):
    return build(random_design(rng, brief))


# --- Ollama -------------------------------------------------------------

def schema():
    props = {k: {"enum": v} for k, v in DESIGN.items()}
    props.update({k: {"type": "number", "minimum": lo, "maximum": hi}
                  for k, (lo, hi) in NUMBERS.items()})
    return {"type": "object", "required": list(props), "properties": props}


def ask_ollama(brief):
    host = os.environ.get("ROVE_OLLAMA_HOST", DEFAULT_HOST).rstrip("/")
    model = os.environ.get("ROVE_OLLAMA_MODEL", DEFAULT_MODEL)
    prompt = (
        "You design a synthesizer voice by filling in a checklist. "
        "Pick the options that best match the sound described.\n"
        f"Sound wanted: {brief or 'surprise me'}\n"
        "plaits = rich virtual-analog oscillator; two_oscillators = detuned pair; "
        "oscillator_and_noise = breathy. filter_decay_ms shapes the filter sweep; "
        "morph also sets the second oscillator's pulse width.\n"
    )
    body = json.dumps({"model": model, "prompt": prompt, "stream": False,
                       "format": schema(),
                       "options": {"temperature": 0, "num_predict": 400}}).encode()
    req = urllib.request.Request(f"{host}/api/generate", data=body,
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=120) as resp:
        return json.loads(json.loads(resp.read())["response"])


# --- main ---------------------------------------------------------------

def check(cmd, text):
    with tempfile.NamedTemporaryFile("w", suffix=".patch", delete=False) as f:
        f.write(text)
        path = f.name
    try:
        ok, out, err = runtime(cmd, "patch", "check", path)
        return ok, err or out
    finally:
        os.unlink(path)


def make(args):
    rng = random.Random(args.seed)
    text, how = None, "random"
    if args.ollama:
        try:
            design = clean_design(ask_ollama(args.brief), rng, args.brief)
            candidate = to_text(build(design))
            ok, why = check(args.runtime, candidate)
            if ok:
                text, how = candidate, "ollama"
            else:
                print(f"ollama design failed the check: {why}", file=sys.stderr)
        except (urllib.error.URLError, OSError, KeyError, ValueError, TypeError) as e:
            print(f"ollama unavailable or answered badly ({e}); using random fill",
                  file=sys.stderr)
    for _ in range(20):
        if text:
            break
        candidate = to_text(random_patch(rng, args.brief))
        ok, _ = check(args.runtime, candidate)
        if ok:
            text = candidate
    if not text:
        sys.exit("could not make a patch that passes the check")
    os.makedirs(args.out, exist_ok=True)
    patch_path = os.path.join(args.out, f"{args.id}.patch")
    with open(patch_path, "w", encoding="utf-8") as f:
        f.write(text)
    ok, cart, err = runtime(args.runtime, "patch", "cartridge", patch_path, args.id, args.title)
    if not ok:
        sys.exit(f"cartridge failed: {err}")
    cart_path = os.path.join(args.out, f"{args.id}-1.roveapp")
    with open(cart_path, "w", encoding="utf-8") as f:
        f.write(cart)
    print(f"{how}: {patch_path}\n{how}: {cart_path}")


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("--id", required=True)
    p.add_argument("--title", required=True)
    p.add_argument("--brief", default="")
    p.add_argument("--seed", type=int, default=None)
    p.add_argument("--ollama", action="store_true")
    p.add_argument("--out", default=".")
    p.add_argument("--runtime", default=os.environ.get("ROVE_RUNTIME", DEFAULT_RUNTIME))
    make(p.parse_args(argv))


if __name__ == "__main__":
    main()
