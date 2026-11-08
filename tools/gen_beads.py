#!/usr/bin/env python3
"""Writes assets/presets/beads.json (candidates; tools/prune_bank.py trims what the acceptance test rejects).

Usage: python3 tools/gen_beads.py assets/presets/beads.json

Each family is a use, a base setting and named variants. The purpose line is the family's use plus a description made from the
preset's own numbers (grain length and direction from SIZE, grain rate from DENSITY, the medium from QUALITY), using the same
laws as src/apps/beads.rs, so the text cannot disagree with the settings. Pitch is given in semitones (the knob snaps to
0, 1, 3, 4, 7, 12 and 24).
"""
import json, sys

INTERVALS = [0, 1, 3, 4, 7, 12, 24]
MEDIA = ["dirty tape", "clean tape", "vintage digital", "digital"]
INIT = {"Time": 0.12, "Size": 0.62, "Density": 0.8, "Pitch": 0.5, "Shape": 0.5, "Feedback": 0.0, "Dry/Wet": 0.65, "Reverb": 0.3,
        "Time rnd": 0.5, "Size rnd": 0.5, "Shape rnd": 0.5, "Pitch rnd": 0.5, "Freeze": 0.0, "Quality": 1.0}
KEYS = {"time": "Time", "size": "Size", "dens": "Density", "shape": "Shape", "fb": "Feedback", "wet": "Dry/Wet", "rev": "Reverb",
        "tr": "Time rnd", "sr": "Size rnd", "shr": "Shape rnd", "pr": "Pitch rnd"}


def pitch_raw(st):
    """The knob position that sits on the snap point for `st` semitones."""
    k = INTERVALS.index(abs(st))
    return round(min(1.0, max(0.0, 0.5 + (1 if st >= 0 else -1) * (k + 0.15) / 12.0)), 3)


def grain(size):
    rev = size < 1 / 3
    c = size * 3 * (2 - size * 3) if rev else 1 - 1.5 * (size - 1 / 3)
    sec = 2 ** (min(1.0, 1.025 * c) * -108 / 12) * 4
    return sec, rev


def build(kw):
    v = {}
    for k, x in kw.items():
        if k == "pit":
            v["Pitch"] = pitch_raw(x)
        elif k == "q":
            v["Quality"] = x / 3
        else:
            v[KEYS[k]] = x
    return v


def words(kw, synth):
    g = lambda k, d: kw.get(k, d)
    size, dens, wet, fb, rev = g("size", .62), g("dens", .8), g("wet", .65), g("fb", 0), g("rev", .3)
    sec, back = grain(size)
    ln = f"{sec * 1000:.0f} ms" if sec < 1 else f"{sec:.1f} s"
    out = [f"{ln} {'reversed ' if back else ''}grains"]
    if dens < .48:
        out.append(f"{130.8 * 2 ** (-dens * 16):.1f} Hz regular" if 130.8 * 2 ** (-dens * 16) >= 1 else f"{130.8 * 2 ** (-dens * 16):.2f} Hz regular")
    elif dens > .52:
        out.append("random scatter")
    if "pit" in kw and kw["pit"]:
        out.append(f"{kw['pit']:+d} st")
    if fb >= .3 and not synth:
        out.append("regenerating")
    if rev >= .5:
        out.append("deep reverb")
    if any(k in kw for k in ("tr", "sr", "shr", "pr")):
        out.append("randomised " + "/".join(n for k, n in (("tr", "time"), ("sr", "size"), ("shr", "shape"), ("pr", "pitch")) if k in kw))
    if not synth:
        out.append(MEDIA[g("q", 3)])
        out.append(f"{round(wet * 100)} % wet")
    return ", ".join(out)


def cap(t):
    return t[0].upper() + t[1:]


FAMILIES = []


def fam(cat, use, base, variants, synth=False):
    FAMILIES.append((cat, use, base, variants, synth))


fam("Grain Cloud", "Turns whatever you feed it into a cloud of grains.", dict(size=.62, dens=.8, shape=.5, rev=.25, time=.12), [
    ("Soft Dust", "airy", dict(size=.45, dens=.85, shape=.3)),
    ("Pollen Drift", "floating", dict(size=.5, dens=.9, time=.3)),
    ("Gravel Road", "gritty", dict(size=.4, dens=.7, shape=.8)),
    ("Static Rain", "bright", dict(size=.36, dens=1.0, shape=.9)),
    ("Slow Fog", "soft", dict(size=.9, dens=.75, shape=.2, rev=.4)),
    ("Wide Swarm", "wide", dict(size=.6, dens=.95, time=.5)),
    ("Old Film Grain", "vintage", dict(size=.42, dens=.72, shape=.65, q=0, time=.7)),
    ("Glass Snow", "icy", dict(size=.38, dens=.97, shape=1.0, pit=12)),
    ("Deep Scatter", "deep", dict(size=.8, dens=.58, shape=.4, time=.9)),
    ("Sparse Sparks", "sparse", dict(size=.37, dens=.6, shape=.5)),
    ("Murmuration", "flocking", dict(size=.55, dens=.85, time=.15, shape=.7)),
    ("Cotton Wool", "padded", dict(size=.95, dens=.92, shape=.1)),
    ("Hail Storm", "harsh", dict(size=.35, dens=.78, shape=.9, wet=.85)),
    ("Breath of Wind", "breathy", dict(size=.7, dens=.88, shape=.35, rev=.5)),
    ("Shattered Mirror", "broken", dict(size=.34, dens=.66, shape=.7, time=.6)),
])

fam("Reverse Cloud", "Plays grains backwards, so sounds swell into themselves.", dict(size=.2, dens=.8, shape=.5, rev=.3, time=.12), [
    ("Backwards Bloom", "swelling", dict(size=.1, dens=.85)),
    ("Rewind Shimmer", "shimmering", dict(size=.25, dens=.95, shape=.8)),
    ("Tape Flip", "tape-like", dict(size=.15, dens=.7, shape=.3, q=0)),
    ("Inside Out", "uneasy", dict(size=.05, dens=.75, rev=.5)),
    ("Ghost Reversal", "ghostly", dict(size=.12, dens=.9, shape=.2, rev=.6, wet=.8)),
    ("Reverse Swarm", "dense", dict(size=.28, dens=1.0)),
    ("Slow Undertow", "slow", dict(size=.02, dens=.8, shape=.4)),
    ("Splintered Echo", "fractured", dict(size=.3, dens=.68, shape=.7)),
    ("Backward Haze", "hazy", dict(size=.18, dens=.88, shape=.1, rev=.7)),
    ("Pull Tide", "tidal", dict(size=.08, dens=.6, rev=.4, time=.4)),
])

fam("Delay Taps", "Repeats the sound at a steady rate, like a grain delay.", dict(size=.5, dens=.4, shape=.5, fb=.5, rev=.15, time=.4, wet=.6), [
    ("Short Slap", "tight", dict(size=.4, dens=.25, fb=.3, time=.1)),
    ("Eighth Echo", "steady", dict(size=.5, dens=.3, fb=.5)),
    ("Long Repeat", "spacious", dict(size=.7, dens=.45, fb=.55, rev=.3, time=.6)),
    ("Ping Spread", "wide", dict(size=.55, dens=.35, fb=.6, shr=.9)),
    ("Tape Taps", "tape-like", dict(size=.6, dens=.38, fb=.65, shape=.2, q=0)),
    ("Rising Taps", "rising", dict(size=.5, dens=.32, fb=.6, pit=7)),
    ("Falling Taps", "falling", dict(size=.5, dens=.32, fb=.6, pit=-7)),
    ("Dusty Repeater", "dusty", dict(size=.45, dens=.28, fb=.5, shape=.1, time=.3, q=0)),
    ("Bright Repeater", "bright", dict(size=.42, dens=.34, fb=.5, shape=.9, q=3)),
    ("Endless Hall", "washy", dict(size=.8, dens=.44, fb=.7, rev=.6, shape=.3)),
    ("Stutter Taps", "stuttering", dict(size=.36, dens=.2, fb=.4)),
    ("Octave Echo", "shimmering", dict(size=.5, dens=.3, fb=.6, pit=12, shape=.8)),
    ("Slow Decay", "fading", dict(size=.65, dens=.42, fb=.35, rev=.25)),
])

fam("Pitch Shift", "Moves the pitch of the input while the grains smear it.", dict(size=.55, dens=.85, shape=.5, rev=.1, wet=.9, time=.12), [
    ("Octave Up", "bright", dict(pit=12, size=.5)),
    ("Octave Down", "deep", dict(pit=-12, size=.7)),
    ("Fifth Up", "consonant", dict(pit=7, size=.5)),
    ("Fifth Down", "dark", dict(pit=-7, size=.65)),
    ("Two Octaves Up", "glassy", dict(pit=24, size=.4, shape=.8)),
    ("Two Octaves Down", "sub", dict(pit=-24, size=.85, shape=.2)),
    ("Minor Third Up", "moody", dict(pit=3, size=.55)),
    ("Major Third Down", "warm", dict(pit=-4, size=.6)),
    ("Semitone Beating", "beating", dict(pit=1, size=.5, wet=.6)),
    ("Fourth Up", "open", dict(pit=4, size=.5, rev=.25)),
    ("Sub Fifth", "heavy", dict(pit=-7, size=.9, shape=.2, wet=1.0)),
    ("Harp Octave", "plucked", dict(pit=12, size=.38, dens=.7, shape=.6)),
    ("Shifted Cloud", "cloudy", dict(pit=7, size=.75, dens=.92, rev=.5)),
])

fam("Reverb Wash", "Drowns the input in grains and reverb for a wash that outlives it.", dict(size=.75, dens=.9, shape=.3, rev=.85, wet=.85, time=.2), [
    ("Cathedral Mist", "huge", dict(rev=1.0, size=.9)),
    ("Soft Focus", "soft", dict(rev=.7, size=.6, shape=.15)),
    ("Underwater Hall", "submerged", dict(rev=.9, size=.8, shape=.1, pit=-7)),
    ("Bright Bloom", "bright", dict(rev=.85, size=.55, shape=.8)),
    ("Endless Room", "endless", dict(rev=1.0, size=.95, dens=.8, wet=.95)),
    ("Velvet Cloud", "velvet", dict(rev=.9, size=.7, shape=.2)),
    ("Dusk Wash", "dusky", dict(rev=.75, size=.65, shape=.35, wet=.7)),
    ("Shimmer Hall", "shimmering", dict(rev=.9, size=.55, shape=.7, pit=12)),
    ("Slow Swell", "swelling", dict(rev=.95, size=1.0, dens=.7, shape=.25)),
    ("Frozen Lake", "still", dict(rev=.95, size=.8, shape=.6, pit=7)),
    ("Grainy Space", "gritty", dict(rev=.75, size=.4, dens=.85, shape=.7)),
    ("Dark Tunnel", "dark", dict(rev=.85, size=.85, shape=.0, pit=-12)),
])

fam("Rhythmic", "Chops the input into a repeating rhythm.", dict(size=.4, dens=.42, shape=.5, fb=.15, rev=.15, wet=.8, time=.3), [
    ("Pulse Chop", "stuttering", dict(size=.36, dens=.38)),
    ("Quick Stutter", "fast", dict(size=.34, dens=.3, fb=.2)),
    ("Half Time Chop", "slow", dict(size=.5, dens=.44)),
    ("Glitch Grid", "glitchy", dict(size=.35, dens=.34, shape=.8)),
    ("Triplet Slicer", "swinging", dict(size=.42, dens=.36, time=.7)),
    ("Machine Gun", "rapid", dict(size=.33, dens=.22, shape=.7)),
    ("Skipping Disc", "skipping", dict(size=.37, dens=.4, time=.2, shape=.4)),
    ("Reversed Pulse", "pulsing", dict(size=.2, dens=.4, pit=-12)),
    ("Echo Gate", "gated", dict(size=.38, dens=.33, fb=.4)),
    ("Hiccup", "uneven", dict(size=.45, dens=.62, time=.4, shape=.3)),
    ("Wide Stutter", "wide", dict(size=.4, dens=.35, shr=.8)),
    ("Dub Chops", "dubby", dict(size=.5, dens=.43, fb=.5, rev=.4)),
])

fam("Tape & Digital", "Changes the recording medium to colour the sound.", dict(size=.6, dens=.82, shape=.5, rev=.2, wet=.7, time=.15), [
    ("Worn Cassette", "worn", dict(q=0, size=.55, shape=.3)),
    ("Hot Reel", "saturated", dict(q=1, size=.6, shape=.5, wet=.8)),
    ("Sixteen Bit Haze", "hazy", dict(q=2, size=.65, shape=.4)),
    ("Crushed Cloud", "crushed", dict(q=2, size=.4, dens=.95, shape=.8)),
    ("Warbling Tape", "wobbly", dict(q=0, size=.7, dens=.7, pr=.7)),
    ("Clean Wide Cloud", "clean", dict(q=3, size=.65, dens=.88)),
    ("Dirty Octave", "gritty", dict(q=0, pit=12, size=.5)),
    ("Vintage Shimmer", "shimmering", dict(q=2, pit=12, size=.55, shape=.8, rev=.45)),
    ("Lo-Fi Fog", "foggy", dict(q=0, size=.85, shape=.2, rev=.45)),
    ("Tape Drone", "droning", dict(q=1, size=.95, dens=.9, shape=.3)),
    ("Digital Sparkle", "bright", dict(q=3, size=.4, dens=.95, shape=.9)),
    ("Old Sampler", "grainy", dict(q=2, size=.38, dens=.75, shape=.6)),
])

fam("Drift & Random", "Lets the knobs wander at random, so no two moments repeat.", dict(size=.6, dens=.85, shape=.5, rev=.25, wet=.8, time=.3), [
    ("Wandering Time", "drifting", dict(tr=.9)),
    ("Shaky Hands", "shaky", dict(tr=.8, sr=.8)),
    ("Random Pitches", "chaotic", dict(pr=.95, size=.5)),
    ("Shape Shifter", "morphing", dict(shr=.95, size=.55)),
    ("Everything Moves", "restless", dict(tr=.85, sr=.85, shr=.85, pr=.85)),
    ("Size Breath", "breathing", dict(sr=.95, dens=.9)),
    ("Loose Cloud", "loose", dict(tr=.7, sr=.7, dens=.75, rev=.4)),
    ("Random Octaves", "wild", dict(pr=.1, size=.45, dens=.8)),
    ("Backward Wander", "uneasy", dict(sr=.1, tr=.2, size=.4)),
    ("Calm Drift", "calm", dict(tr=.62, sr=.62, shr=.62, pr=.5)),
])

fam("Wavetable Synth", "With nothing patched Beads is a synth: hold SEED to hear it.", dict(size=.6, dens=.8, shape=.5, fb=.0, rev=.2, time=.12), [
    ("Bank Zero", "plain", dict(fb=.0)),
    ("Bank One", "bright", dict(fb=.1, shape=.7)),
    ("Bank Two", "hollow", dict(fb=.2, shape=.3)),
    ("Bank Three", "reedy", dict(fb=.3, size=.5)),
    ("Bank Four", "vocal", dict(fb=.4, shape=.6)),
    ("Bank Five", "metallic", dict(fb=.5, shape=.8, size=.7)),
    ("Bank Six", "glassy", dict(fb=.6, shape=.9)),
    ("Bank Seven", "harsh", dict(fb=.7, size=.4)),
    ("Bank Eight", "dense", dict(fb=.8, dens=.95)),
    ("Bank Nine", "noisy", dict(fb=.9, shape=.2)),
    ("Bank Ten", "digital", dict(fb=1.0, shape=.5, size=.8)),
    ("Slow Wavetable", "slow", dict(fb=.35, size=.9, time=.5)),
    ("Fast Wavetable", "quick", dict(fb=.55, size=.35, dens=.9)),
    ("Wide Wavetable", "wide", dict(fb=.45, shr=.8, rev=.4)),
], synth=True)

fam("Utility", "A light touch: thickens or softens a sound without hiding it.", dict(size=.5, dens=.85, shape=.5, wet=.3, rev=.1, time=.12), [
    ("Subtle Thickener", "gentle", dict(size=.45)),
    ("Light Halo", "airy", dict(size=.55, rev=.4, shape=.7, wet=.25)),
    ("Soft Doubler", "doubling", dict(size=.4, dens=.92, wet=.35)),
    ("Gentle Blur", "blurred", dict(size=.8, dens=.9, shape=.2, wet=.3)),
    ("Hint of Shimmer", "shimmering", dict(size=.45, pit=12, wet=.2, rev=.25, shape=.8)),
    ("Quiet Room", "quiet", dict(size=.5, rev=.5, wet=.15)),
])


def make():
    presets = []
    for cat, use, base, variants, synth in FAMILIES:
        for name, char, delta in variants:
            kw = dict(base)
            kw.update(delta)
            presets.append({"name": name, "category": cat, "character": char, "purpose": f"{use} {cap(words(kw, synth))}.", "values": build(kw)})
    cats = []
    for p in presets:
        if p["category"] not in cats:
            cats.append(p["category"])
    return {"app": "beads", "categories": cats, "init": INIT, "presets": presets}


if __name__ == "__main__":
    out = sys.argv[1] if len(sys.argv) > 1 else "assets/presets/beads.json"
    bank = make()
    names = [p["name"].lower() for p in bank["presets"]]
    assert len(names) == len(set(names)), "duplicate names"
    assert all(len(p["name"]) <= 24 for p in bank["presets"])
    json.dump(bank, open(out, "w"), indent=1)
    print(len(bank["presets"]), "candidates ->", out)
