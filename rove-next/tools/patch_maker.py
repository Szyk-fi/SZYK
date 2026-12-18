#!/usr/bin/env python3
"""Make a playable instrument as a voice patch, from shared DSP blocks.

    patch_maker.py --id my_pad --title "My Pad" [--brief "warm slow pad"]
                   [--seed N] [--ollama] [--out DIR] [--runtime CMD]

Without --ollama (or when Ollama is unreachable or keeps answering with a
patch that fails the check), a random patch is built from templates, so one
press always gives a working instrument. With --ollama the local model
(ROVE_OLLAMA_HOST / ROVE_OLLAMA_MODEL, default qwen2.5-coder:7b) writes the
patch as JSON constrained by a schema built from `patch blocks`; check
errors are fed back to it twice before falling back to random.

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


def random_patch(rng, brief=""):
    slow = any(w in brief.lower() for w in ("pad", "slow", "ambient", "drone", "soft"))
    short = any(w in brief.lower() for w in ("pluck", "perc", "stab", "short", "drum"))
    b = Builder()
    source = rng.choice(["va", "dual", "noise_osc"])
    if source == "va":
        osc = b.block("plaits.va")
        b.wire("voice.note", f"{osc}.note")
        b.wire(b.macro("harmonics", "Harmonics"), f"{osc}.harmonics")
        b.wire(b.macro("timbre", "Timbre"), f"{osc}.timbre")
        b.wire(round(rng.uniform(0.2, 0.8), 2), f"{osc}.morph")
        sound = b.op("add", f"{osc}.main", f"{osc}.aux")
    else:
        detune = b.op("mul", b.macro("detune", "Detune"), round(rng.uniform(0.1, 0.5), 2))
        a = b.block("osc", wave=rng.choice([0, 1, 2]))
        b.wire("voice.note", f"{a}.note")
        b.wire(0.5, f"{a}.width")
        if source == "dual":
            c = b.block("osc", wave=rng.choice([0, 1]))
            b.wire(b.op("add", "voice.note", detune), f"{c}.note")
            b.wire(round(rng.uniform(0.2, 0.8), 2), f"{c}.width")
            sound = b.op("add", f"{a}.out", f"{c}.out")
        else:
            n = b.block("noise", seed=rng.randint(1, 9999))
            sound = b.op("add", f"{a}.out", b.op("mul", f"{n}.out", detune))
    if rng.random() < 0.85:
        cutoff = b.op("add", b.op("mul", b.macro("cutoff", "Cutoff"), 96), 24)
        fenv = b.block("adsr", attack=rng.choice([1, 5, 40]), decay=rng.choice([120, 300, 800]),
                       sustain=round(rng.uniform(0, 0.5), 2), release=300)
        b.wire("voice.gate", f"{fenv}.gate")
        sweep = b.op("mul", b.op("mul", f"{fenv}.env", b.macro("sweep", "Env Amount")), 60)
        cut = b.op("add", cutoff, sweep)
        if rng.random() < 0.4:
            lfo = b.block("lfo", shape=rng.choice([0, 1, 3]), seed=rng.randint(1, 999))
            b.wire(round(rng.uniform(0.2, 6), 2), f"{lfo}.rate")
            cut = b.op("add", cut, b.op("mul", f"{lfo}.out", round(rng.uniform(2, 12), 1)))
        f = b.block("ladder", mode=rng.choice([0, 0, 1, 3]), drive=round(rng.uniform(0.8, 1.6), 2))
        b.wire(sound, f"{f}.in")
        b.wire(cut, f"{f}.cutoff")
        b.wire(b.macro("resonance", "Resonance") if len(b.macros) < 8 else 0.3, f"{f}.resonance")
        sound = f"{f}.out"
    attack = rng.choice([400, 900, 1500]) if slow else rng.choice([1, 3, 8, 20])
    decay = rng.choice([60, 120, 250]) if short else rng.choice([200, 500, 1200])
    sustain = 0.0 if short else round(rng.uniform(0.4, 0.9), 2)
    release = rng.choice([800, 1500, 2500]) if slow else rng.choice([80, 200, 400])
    env = b.block("adsr", attack=attack, decay=decay, sustain=sustain, release=release)
    b.wire("voice.gate", f"{env}.gate")
    level = b.op("mul", b.op("mul", f"{env}.env", "voice.velocity"), 0.15)
    out = b.op("mul", sound, level)
    return {"voices": rng.choice([4, 6, 8]), "macros": b.macros, "blocks": b.blocks,
            "wires": b.wires, "out": [out, out], "end": env}


# --- Ollama -------------------------------------------------------------

def schema(library):
    kinds = [b["kind"] for b in library["blocks"]]
    name = {"type": "string", "pattern": "^[a-z][a-z0-9_]{0,23}$"}
    return {
        "type": "object",
        "required": ["voices", "macros", "blocks", "wires", "out", "end"],
        "properties": {
            "voices": {"type": "integer", "minimum": 1, "maximum": library["limits"]["voices"]},
            "macros": {"type": "array", "maxItems": library["limits"]["macros"], "items": {
                "type": "object", "required": ["slot", "id", "label"],
                "properties": {"slot": {"type": "integer", "minimum": 0, "maximum": 7},
                               "id": name, "label": {"type": "string"}}}},
            "blocks": {"type": "array", "maxItems": library["limits"]["blocks"], "items": {
                "type": "object", "required": ["name", "kind"],
                "properties": {"name": name, "kind": {"enum": kinds},
                               "settings": {"type": "object", "maxProperties": 4,
                                            "additionalProperties": {"type": "number"}}}}},
            "wires": {"type": "array", "maxItems": 64, "items": {
                "type": "object", "required": ["from", "to"],
                "properties": {"from": {"type": ["string", "number"]}, "to": {"type": "string"}}}},
            "out": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "string"}},
            "end": name,
        },
    }


def ask_ollama(library, brief, feedback, example):
    host = os.environ.get("ROVE_OLLAMA_HOST", DEFAULT_HOST).rstrip("/")
    model = os.environ.get("ROVE_OLLAMA_MODEL", DEFAULT_MODEL)
    prompt = (
        "Design a playable synthesizer voice as a patch of DSP blocks.\n"
        f"Sound wanted: {brief or 'surprise me'}\n"
        f"Block library (JSON): {json.dumps(library)}\n"
        "Rules: sources are voice.note (MIDI semitones), voice.gate, voice.velocity, "
        "macro.<id>, a number, or <block>.<output>; each input is wired at most once; "
        "no cycles except through a z1 block; 'end' names the adsr whose gate is "
        "voice.gate and that shapes the output level; keep the output peak near 0.2.\n"
        f"A valid example: {json.dumps(example)}\n"
    )
    if feedback:
        prompt += f"Your previous patch failed with: {feedback}. Fix it.\n"
    body = json.dumps({"model": model, "prompt": prompt, "stream": False,
                       "format": schema(library),
                       # A bound on the answer: a runaway list of wires would
                       # otherwise run until the timeout.
                       "options": {"temperature": 0, "num_predict": 3000}}).encode()
    req = urllib.request.Request(f"{host}/api/generate", data=body,
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=240) as resp:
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
        ok, blocks, err = runtime(args.runtime, "patch", "blocks")
        if not ok:
            sys.exit(f"patch blocks failed: {err}")
        library = json.loads(blocks)
        example = random_patch(random.Random(1), "")
        feedback = ""
        for _ in range(3):
            try:
                candidate = to_text(ask_ollama(library, args.brief, feedback, example))
            except (urllib.error.URLError, OSError, KeyError, ValueError, TypeError) as e:
                print(f"ollama unavailable or answered badly ({e}); using random fill", file=sys.stderr)
                break
            ok, feedback = check(args.runtime, candidate)
            if ok:
                text, how = candidate, "ollama"
                break
            print(f"ollama patch failed the check: {feedback}", file=sys.stderr)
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
