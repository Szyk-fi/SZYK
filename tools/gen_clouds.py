#!/usr/bin/env python3
"""Writes assets/presets/clouds.json (candidates; tools/prune_bank.py trims what the acceptance test rejects).

Usage: python3 tools/gen_clouds.py assets/presets/clouds.json

Each family is a use, a base setting and named variants (only the controls that differ). The purpose line is the family's use
plus a description made from the preset's own numbers, so it cannot disagree with the settings. Pitch is given in semitones.
"""
import json, sys

MODES = {0: ["Granular", "Stretch", "Looping Delay", "Spectral"],
         1: ["Granular", "Stretch", "Looping Delay", "Spectral", "Oliverb", "Resonestor"],
         2: ["Granular", "Stretch", "Looping Delay", "Spectral Cloud", "Beat Repeat"]}

INIT = {"Position": 0.5, "Size": 0.5, "Density": 0.35, "Texture": 0.5, "Pitch": 0.5, "Dry/Wet": 1.0, "Feedback": 0.0,
        "Reverb": 0.0, "Spread": 0.0, "Freeze": 0.0, "Mode": 0.0, "Firmware": 0.0, "Reverse": 0.0}
KEYS = {"pos": "Position", "size": "Size", "dens": "Density", "tex": "Texture", "wet": "Dry/Wet", "fb": "Feedback",
        "rev": "Reverb", "spr": "Spread"}


def build(fw, mode, rv, kw):
    kw = dict(kw)
    d = kw.get("dens", .35)
    if fw == 0 and mode in (0, 1) and .45 < d < .55:
        kw["dens"] = .4  # the stock firmware's dead zone: no grain is ever seeded between 0.47 and 0.53
    if fw == 0 and mode == 0 and .55 <= d < .65:
        kw["dens"] = .65  # a random scatter this sparse is mostly silence
    if fw == 0 and mode == 3:
        kw["dens"] = max(d, .62)  # stock Spectral goes silent at low density
    v = {"Firmware": [0.0, 0.5, 1.0][fw], "Mode": mode / (len(MODES[fw]) - 1), "Reverse": 1.0 if rv else 0.0}
    for k, x in kw.items():
        if k == "pit":
            v["Pitch"] = (x + 48) / 96
        else:
            v[KEYS[k]] = x
    return v


def words(kw, fw, mode):
    """A description made from the numbers."""
    g = lambda k, d: kw.get(k, d)
    size, dens, tex, wet, fb, rev, spr = g("size", .5), g("dens", .35), g("tex", .5), g("wet", 1.0), g("fb", 0), g("rev", 0), g("spr", 0)
    out = []
    out.append("tiny" if size < .2 else "small" if size < .4 else "medium" if size < .6 else "long" if size < .8 else "huge")
    out[0] += " window" if MODES[fw][mode] in ("Stretch", "Spectral", "Spectral Cloud", "Oliverb", "Resonestor", "Looping Delay") else " grains"
    out.append("sparse regular" if dens < .3 else "steady overlap" if dens < .47 else "random scatter" if dens < .8 else "dense random scatter")
    out.append("dark" if tex < .3 else "bright" if tex > .7 else "neutral")
    if "pit" in kw and kw["pit"]:
        out.append(f"{kw['pit']:+g} st")
    if fb >= .3:
        out.append("regenerating")
    if rev >= .5:
        out.append("deep reverb")
    elif rev >= .25:
        out.append("some reverb")
    if spr >= .7:
        out.append("wide")
    out.append(f"{round(wet * 100)} % wet")
    return ", ".join(out)


def cap(t):
    return t[0].upper() + t[1:]


FAMILIES = []


def fam(cat, fw, mode, use, base, variants, rv=False):
    FAMILIES.append((cat, fw, mode, use, base, variants, rv))


fam("Grain Cloud", 0, 0, "Turns whatever you feed it into a cloud of grains.", dict(size=.5, dens=.7, tex=.5, rev=.15, spr=.5), [
    ("Soft Dust", "airy", dict(size=.15, dens=.85, tex=.3)),
    ("Pollen Drift", "floating", dict(size=.25, dens=.9, pos=.3)),
    ("Gravel Road", "gritty", dict(size=.3, dens=.6, tex=.8)),
    ("Static Rain", "bright", dict(size=.1, dens=1.0, tex=.9)),
    ("Slow Fog", "soft", dict(size=.8, dens=.75, tex=.2, rev=.3)),
    ("Wide Swarm", "wide", dict(size=.5, dens=.85, spr=1.0)),
    ("Old Film Grain", "vintage", dict(size=.2, dens=.7, tex=.65, pos=.8)),
    ("Glass Snow", "icy", dict(size=.35, dens=.95, tex=1.0, pit=12)),
    ("Deep Scatter", "deep", dict(size=.6, dens=.56, tex=.4, pos=.9)),
    ("Sparse Sparks", "sparse", dict(size=.1, dens=.3, tex=.5)),
    ("Heartbeat Grains", "pulsing", dict(size=.4, dens=.2, tex=.4)),
    ("Murmuration", "flocking", dict(size=.45, dens=.65, pos=.15, spr=.9)),
    ("Cotton Wool", "padded", dict(size=.7, dens=.9, tex=.1)),
    ("Hail Storm", "harsh", dict(size=.15, dens=.75, tex=.9, wet=.8)),
    ("Breath of Wind", "breathy", dict(size=.55, dens=.8, tex=.35, rev=.4)),
    ("Shattered Mirror", "broken", dict(size=.08, dens=.62, tex=.7, pos=.6, spr=.8)),
])

fam("Reverse Grains", 1, 0, "Plays the grains backwards, so sounds swell into themselves.", dict(size=.5, dens=.7, tex=.5, rev=.2, spr=.6), [
    ("Backwards Bloom", "swelling", dict(size=.6, dens=.8)),
    ("Rewind Shimmer", "shimmering", dict(size=.3, dens=.9, tex=.8)),
    ("Tape Flip", "tape-like", dict(size=.4, dens=.6, tex=.3)),
    ("Inside Out", "uneasy", dict(size=.7, dens=.7, rev=.4)),
    ("Ghost Reversal", "ghostly", dict(size=.5, dens=.95, tex=.2, rev=.5, wet=.8)),
    ("Reverse Swarm", "dense", dict(size=.2, dens=1.0, spr=1.0)),
    ("Slow Undertow", "slow", dict(size=.9, dens=.75, tex=.4)),
    ("Splintered Echo", "fractured", dict(size=.12, dens=.65, tex=.7)),
    ("Pull Tide", "tidal", dict(size=.65, dens=.3, rev=.3)),
    ("Backward Haze", "hazy", dict(size=.45, dens=.85, tex=.1, rev=.6)),
], rv=True)

fam("Stretch & Freeze", 1, 1, "Stretches the sound in time so a moment can be held and explored.", dict(size=.5, dens=.5, tex=.5, rev=.2, pos=.5), [
    ("Held Breath", "held", dict(size=.7, tex=.3, dens=.35)),
    ("Frozen Chord", "sustained", dict(size=.9, tex=.5, dens=.6)),
    ("Slow Motion", "slow", dict(size=.5, tex=.2, dens=.2)),
    ("Long Exposure", "blurred", dict(size=1.0, tex=.4, dens=.7, rev=.4)),
    ("Amber", "warm", dict(size=.6, tex=.1, dens=.4)),
    ("Suspended", "floating", dict(size=.8, tex=.6, dens=.9, spr=.6)),
    ("Time Smear", "smeared", dict(size=.4, tex=.9, dens=.3)),
    ("Stuck Note", "static", dict(size=.95, tex=.5, dens=.15)),
    ("Stretch Choir", "choral", dict(size=.75, tex=.35, dens=.65, rev=.35, spr=.8)),
    ("Hold Still", "calm", dict(size=.85, tex=.25, dens=.4, pos=.2)),
    ("Thick Air", "heavy", dict(size=.65, tex=.7, dens=.85, rev=.5)),
    ("Drawn Out", "stretched", dict(size=.55, tex=.45, dens=.25, pos=.8)),
    ("Held Tone", "held", dict(size=.7, tex=.3, dens=.5)),
    ("Long Glass", "glassy", dict(size=.9, tex=.8, dens=.3, rev=.4)),
])

fam("Looping Delay", 0, 2, "A looping delay: the sound repeats and can be pitched or smeared.", dict(size=.5, pos=.5, fb=.5, tex=.5, rev=.1, dens=.5), [
    ("Short Slap", "tight", dict(size=.15, fb=.3, pos=.2)),
    ("Quarter Note", "steady", dict(size=.4, fb=.5)),
    ("Long Echo", "spacious", dict(size=.8, fb=.55, rev=.3)),
    ("Ping Around", "wide", dict(size=.5, fb=.6, spr=1.0)),
    ("Tape Loop", "tape-like", dict(size=.6, fb=.65, tex=.2, pit=-1)),
    ("Rising Loop", "rising", dict(size=.5, fb=.7, pit=7)),
    ("Falling Loop", "falling", dict(size=.5, fb=.7, pit=-7)),
    ("Dusty Repeater", "dusty", dict(size=.35, fb=.55, tex=.1, pos=.3)),
    ("Bright Repeater", "bright", dict(size=.3, fb=.5, tex=.9)),
    ("Endless Hall", "washy", dict(size=.9, fb=.8, rev=.5, tex=.3)),
    ("Stutter Loop", "stuttering", dict(size=.08, fb=.4, pos=.5)),
    ("Octave Echo", "shimmering", dict(size=.45, fb=.6, pit=12, tex=.8)),
    ("Slow Decay", "fading", dict(size=.7, fb=.35, rev=.2)),
    ("Smeared Repeats", "diffuse", dict(size=.55, fb=.6, tex=.0, dens=.8)),
])

fam("Spectral", 0, 3, "Works on the sound's spectrum: it blurs, thins and glazes.", dict(size=.5, pos=.5, tex=.5, dens=.5, rev=.15), [
    ("Glass Blur", "glassy", dict(size=.5, tex=.9)),
    ("Ghost Spectrum", "ghostly", dict(size=.7, tex=.5, dens=.8)),
    ("Frozen Bell", "bell-like", dict(size=.9, tex=.7, dens=.2)),
    ("Whisper Bands", "whispery", dict(size=.3, tex=.3, dens=.9)),
    ("Vocoded Haze", "robotic", dict(size=.6, tex=.2, dens=.6)),
    ("Ice Crystals", "icy", dict(size=.4, tex=1.0, dens=.7, pit=12)),
    ("Metal Veil", "metallic", dict(size=.8, tex=.8, dens=.4)),
    ("Soft Phase", "phasey", dict(size=.5, tex=.1, dens=.95, spr=.6)),
    ("Spectral Drone", "droning", dict(size=1.0, tex=.4, dens=.3, rev=.4)),
    ("Hollow Voices", "hollow", dict(size=.25, tex=.6, dens=.7, pos=.7)),
])

fam("Reverb Wash", 0, 0, "Drowns the input in grains and reverb for a wash that outlives it.", dict(size=.6, dens=.9, tex=.3, rev=.8, wet=.8, spr=.7), [
    ("Cathedral Mist", "huge", dict(rev=1.0, size=.8)),
    ("Soft Focus", "soft", dict(rev=.7, size=.5, tex=.15)),
    ("Underwater Hall", "submerged", dict(rev=.9, size=.7, tex=.1, pit=-5)),
    ("Bright Bloom", "bright", dict(rev=.8, size=.4, tex=.8)),
    ("Endless Room", "endless", dict(rev=1.0, size=.9, dens=.75, wet=.9)),
    ("Velvet Cloud", "velvet", dict(rev=.85, size=.65, tex=.2, spr=1.0)),
    ("Dusk Wash", "dusky", dict(rev=.75, size=.55, tex=.35, wet=.7)),
    ("Shimmer Hall", "shimmering", dict(rev=.85, size=.5, tex=.7, pit=12)),
    ("Slow Swell", "swelling", dict(rev=.9, size=.95, dens=.6, tex=.25)),
    ("Frozen Lake", "still", dict(rev=.95, size=.7, tex=.6, pit=7)),
    ("Grainy Space", "gritty", dict(rev=.7, size=.2, dens=.8, tex=.7)),
    ("Dark Tunnel", "dark", dict(rev=.8, size=.8, tex=.0, pit=-12)),
])

fam("Oliverb", 1, 4, "The Parasite firmware's reverb: a lush, modulated space.", dict(size=.5, pos=.5, tex=.5, dens=.5, rev=.5, wet=.7), [
    ("Small Chamber", "intimate", dict(size=.2, tex=.4, dens=.3)),
    ("Plate Bright", "bright", dict(size=.4, tex=.8, dens=.5, wet=.6)),
    ("Great Hall", "big", dict(size=.8, tex=.4, dens=.6)),
    ("Spring Tank", "springy", dict(size=.3, tex=.7, dens=.8)),
    ("Infinite Nave", "infinite", dict(size=1.0, tex=.3, dens=.9, wet=.9)),
    ("Dark Cellar", "dark", dict(size=.6, tex=.0, dens=.4)),
    ("Tail Only", "ambient", dict(size=.7, tex=.5, dens=.7, wet=1.0)),
    ("Pitched Space", "wobbling", dict(size=.5, tex=.6, dens=.2, pit=5)),
    ("Wide Room", "wide", dict(size=.5, tex=.5, dens=.5, spr=1.0)),
    ("Quick Gate", "tight", dict(size=.1, tex=.6, dens=.2)),
])

fam("Resonestor", 1, 5, "The Parasite firmware's resonator: the input rings like a struck body.", dict(size=.5, pos=.5, tex=.5, dens=.5, rev=.2, wet=.8), [
    ("Wooden Bar", "woody", dict(size=.3, tex=.4, dens=.5, pos=.3)),
    ("Steel String", "metallic", dict(size=.5, tex=.8, dens=.7, pos=.6)),
    ("Bell Jar", "bell-like", dict(size=.7, tex=.7, dens=.3, pos=.8)),
    ("Hollow Tube", "hollow", dict(size=.4, tex=.3, dens=.6, pos=.2)),
    ("Deep Gong", "deep", dict(size=.9, tex=.5, dens=.4, pit=-12)),
    ("High Chimes", "bright", dict(size=.2, tex=.9, dens=.8, pit=12)),
    ("Plucked Room", "plucked", dict(size=.6, tex=.5, dens=.9, rev=.4, spr=.6)),
    ("Tuned Drone", "drone", dict(size=.8, tex=.6, dens=.2, wet=1.0)),
    ("Rusty Pipe", "rusty", dict(size=.35, tex=.2, dens=.8, pos=.4)),
    ("Glass Harp", "glassy", dict(size=.65, tex=.9, dens=.5, pit=7)),
])

fam("Pitch Shift", 0, 0, "Moves the pitch of the input while the grains smear it.", dict(size=.4, dens=.8, tex=.5, rev=.1, wet=.9), [
    ("Octave Up", "bright", dict(pit=12, size=.3)),
    ("Octave Down", "deep", dict(pit=-12, size=.5)),
    ("Fifth Up", "consonant", dict(pit=7, size=.35)),
    ("Fifth Down", "dark", dict(pit=-7, size=.45)),
    ("Two Octaves Up", "glassy", dict(pit=24, size=.25, tex=.8)),
    ("Two Octaves Down", "sub", dict(pit=-24, size=.6, tex=.2)),
    ("Minor Third Up", "moody", dict(pit=3, size=.4)),
    ("Major Third Down", "warm", dict(pit=-4, size=.45)),
    ("Detuned Chorus", "wobbly", dict(pit=.4, size=.3, spr=.9, wet=.6)),
    ("Fourth Up", "open", dict(pit=5, size=.35, rev=.25)),
    ("Tritone Away", "tense", dict(pit=6, size=.5)),
    ("Sub Fifth", "heavy", dict(pit=-19, size=.55, tex=.2)),
    ("Harp Octave", "plucked", dict(pit=19, size=.2, dens=.65)),
    ("Shifted Cloud", "cloudy", dict(pit=9, size=.6, dens=.9, rev=.4)),
])

fam("Rhythmic", 0, 2, "A short loop that repeats the input as a pulse.", dict(size=.1, pos=.5, fb=.45, tex=.5, rev=.1, dens=.5, wet=.8), [
    ("Beat Repeat", "stuttering", dict(size=.12, fb=.4)),
    ("Quick Stutter", "fast", dict(size=.05, fb=.5)),
    ("Half Time Chop", "slow", dict(size=.2, fb=.35)),
    ("Glitch Grid", "glitchy", dict(size=.08, fb=.55, tex=.9)),
    ("Triplet Slicer", "swinging", dict(size=.16, fb=.5, pos=.7)),
    ("Machine Gun", "rapid", dict(size=.03, fb=.6, tex=.7)),
    ("Skipping Disc", "skipping", dict(size=.07, fb=.45, pos=.2, tex=.4)),
    ("Reversed Pulse", "pulsing", dict(size=.14, fb=.45, pit=-12)),
    ("Echo Gate", "gated", dict(size=.1, fb=.7, rev=.15)),
    ("Hiccup", "uneven", dict(size=.22, fb=.4, pos=.4, tex=.3)),
    ("Wide Stutter", "wide", dict(size=.09, fb=.5, spr=1.0)),
    ("Dub Chops", "dubby", dict(size=.18, fb=.6, rev=.4, tex=.2)),
])

fam("Utility", 0, 0, "A light touch: thickens or softens a sound without hiding it.", dict(size=.5, dens=.7, tex=.5, wet=.3), [
    ("Subtle Thickener", "gentle", dict(size=.3, rev=.0)),
    ("Light Halo", "airy", dict(size=.5, rev=.3, tex=.7, wet=.25)),
    ("Soft Doubler", "doubling", dict(size=.15, dens=.9, spr=.8, wet=.35)),
    ("Gentle Blur", "blurred", dict(size=.7, dens=.85, tex=.2, wet=.3)),
    ("Hint of Shimmer", "shimmering", dict(size=.3, pit=12, wet=.2, rev=.2, tex=.8)),
    ("Quiet Room", "quiet", dict(size=.4, rev=.4, wet=.15, dens=.6)),
])


def make():
    presets = []
    for cat, fw, mode, use, base, variants, rv in FAMILIES:
        for name, char, delta in variants:
            kw = dict(base)
            kw.update(delta)
            presets.append({"name": name, "category": cat, "character": char,
                            "purpose": f"{use} {cap(words(kw, fw, mode))}.",
                            "values": build(fw, mode, rv, kw)})
    cats = []
    for p in presets:
        if p["category"] not in cats:
            cats.append(p["category"])
    return {"app": "clouds", "categories": cats, "init": INIT, "first": ["Firmware"], "presets": presets}


if __name__ == "__main__":
    out = sys.argv[1] if len(sys.argv) > 1 else "assets/presets/clouds.json"
    bank = make()
    names = [p["name"].lower() for p in bank["presets"]]
    assert len(names) == len(set(names)), "duplicate names"
    assert all(len(p["name"]) <= 24 for p in bank["presets"])
    json.dump(bank, open(out, "w"), indent=1)
    print(len(bank["presets"]), "candidates ->", out)
