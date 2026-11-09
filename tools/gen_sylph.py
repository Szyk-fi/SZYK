#!/usr/bin/env python3
"""Builds assets/presets/sylph.json: SYLPH's factory bank. Candidates are generated here and then pruned by the
acceptance harness (`tools/prune_bank.py`), so what ships is only what passes.
tools/sylph_tables.txt lists the syllable and phrase order (regenerate it with
`cargo test sylph_tables -- --ignored --nocapture | grep -E '^(SYL|PHRASE)'`)."""
import json, sys, pathlib

root = pathlib.Path(__file__).resolve().parent
SYL, PHR = {}, {}
for line in (root / "sylph_tables.txt").read_text().splitlines():
    k, i, name = line.split(" ", 2)
    (SYL if k == "SYL" else PHR)[name] = int(i)
NS, NP = max(SYL.values()) + 1, len(PHR)

VOICES = {"bright": 0, "soft": 1, "deep": 2, "child": 3, "robot": 4, "glass": 5}
MODES = {"mono": 0.0, "poly": 0.5, "lyric": 1.0}
LABELS = ["Voice", "Gender", "Breath", "Tension", "Vib Depth", "Vib Rate", "Vib Delay", "Glide", "Bright", "Consonant", "Choir", "Snap", "Mode", "Phrase", "Syllable", "Key"]
INIT = {"Voice": 0.0, "Gender": 0.5, "Breath": 0.2, "Tension": 0.5, "Vib Depth": 0.4, "Vib Rate": 0.4, "Vib Delay": 0.3, "Glide": 0.1, "Bright": 0.5, "Consonant": 0.35, "Choir": 0.0, "Snap": 0.0, "Mode": 0.5, "Phrase": 0.0, "Syllable": SYL["la"] / (NS - 1), "Key": 0.5}


def build(kw):
    d = dict(INIT)
    m = {"g": "Gender", "br": "Breath", "t": "Tension", "vd": "Vib Depth", "vr": "Vib Rate", "vl": "Vib Delay", "gl": "Glide", "b": "Bright", "c": "Consonant", "ch": "Choir", "sn": "Snap"}
    for k, v in kw.items():
        if k == "v":
            d["Voice"] = VOICES[v] / 5
        elif k == "m":
            d["Mode"] = MODES[v]
        elif k == "s":
            d["Syllable"] = SYL[v] / (NS - 1)
        elif k == "p":
            d["Phrase"] = PHR[v] / NP
        elif k == "k":
            d["Key"] = (kw["k"] + 12) / 24
        else:
            d[m[k]] = v
    return {k: round(v, 4) for k, v in d.items()}


def words(kw):
    bits = []
    g = kw.get("g", 0.5)
    bits.append("a low, big voice" if g < 0.3 else "a small, high voice" if g > 0.7 else "")
    if kw.get("br", 0.2) > 0.55:
        bits.append("breathy")
    if kw.get("vd", 0.4) > 0.65:
        bits.append("with a wide vibrato")
    elif kw.get("vd", 0.4) < 0.1:
        bits.append("with a straight tone")
    if kw.get("ch", 0) > 0.5:
        bits.append("stacked as a choir")
    if kw.get("sn", 0) > 0.6:
        bits.append("pitch-snapped")
    if kw.get("t", 0.5) > 0.75:
        bits.append("tense and bright")
    elif kw.get("t", 0.5) < 0.25:
        bits.append("relaxed and round")
    return ", ".join(b for b in bits if b)


# (category, what it is for, base, [(name, character, delta)])
FAMILIES = [
    ("Lead", "A solo singing line.", dict(v="bright", vd=0.45, gl=0.12, m="mono"), [
        ("Daylight", "bright", dict(s="la", b=0.65)),
        ("Open Window", "airy", dict(s="ah", br=0.35, b=0.6)),
        ("Paper Crane", "delicate", dict(s="lo", g=0.7, t=0.35, vd=0.3)),
        ("Chrome Halo", "shiny", dict(s="ra", b=0.9, t=0.8)),
        ("Slow Burn", "warm", dict(s="mo", b=0.35, vd=0.65, vl=0.5)),
        ("Wide Eyed", "wide", dict(s="oh", vd=0.8, vr=0.55, vl=0.2)),
        ("Straight Line", "plain", dict(s="no", vd=0.0, b=0.55)),
        ("Aim High", "pushed", dict(s="hey", t=0.9, b=0.8, vd=0.55)),
    ]),
    ("Soft", "A quiet, close, breathy singer.", dict(v="soft", br=0.55, vd=0.35, b=0.35, m="mono"), [
        ("Late Night", "hushed", dict(s="mo", br=0.7)),
        ("Pillow Talk", "intimate", dict(s="ha", br=0.8, t=0.15)),
        ("Lamp Light", "warm", dict(s="lu", b=0.3, g=0.4)),
        ("Under Blankets", "muffled", dict(s="ooh", b=0.15, br=0.6, g=0.75, k=-5)),
        ("Whisper Wire", "thin", dict(s="shi", br=0.95, vd=0.1)),
        ("Hum Along", "humming", dict(s="n", br=0.3, vd=0.5, vl=0.4)),
    ]),
    ("Deep", "A low, heavy voice for bass lines and chants.", dict(v="deep", g=0.15, vd=0.3, b=0.45, m="mono"), [
        ("Cellar Door", "dark", dict(s="oh", k=-12)),
        ("Stone Floor", "heavy", dict(s="go", k=-12, t=0.7)),
        ("Bell Tower", "ringing", dict(s="doo", k=-7, b=0.6)),
        ("Old Oak", "woody", dict(s="ro", g=0.25, vd=0.5)),
        ("Under Tow", "dragging", dict(s="u", k=-12, gl=0.35)),
        ("Growl Room", "rough", dict(s="ha", t=0.95, br=0.3)),
    ]),
    ("Child", "A small, bright young-sounding voice.", dict(v="child", g=0.9, vd=0.3, b=0.6, m="mono"), [
        ("Tiny Bell", "bright", dict(s="li", k=7)),
        ("Playground", "bouncy", dict(s="ya", gl=0.05, c=0.6)),
        ("Paper Kite", "airy", dict(s="we", br=0.4)),
        ("Sugar Cube", "sweet", dict(s="mi", t=0.3)),
        ("Hop Skip", "quick", dict(s="pi", gl=0.0, c=0.2, vd=0.1)),
        ("Pocket Choir", "layered", dict(s="la", ch=0.6, m="poly")),
    ]),
    ("Robot", "A machine voice: no vibrato, hard pitch steps.", dict(v="robot", vd=0.0, sn=1.0, gl=0.0, m="mono"), [
        ("Unit Seven", "flat", dict(s="ha")),
        ("Beep Boop", "toy", dict(s="beep", c=0.7)),
        ("Dial Tone", "pure", dict(s="oh", g=0.4, b=0.7)),
        ("Servo Lullaby", "gentle", dict(s="mo", b=0.3)),
        ("Terminal", "cold", dict(s="tik", c=0.9, b=0.8)),
        ("Overclock", "fast", dict(s="zap", c=0.4, t=1.0)),
    ]),
    ("Glass", "A pure, thin, ringing voice.", dict(v="glass", b=0.7, vd=0.5, br=0.3, m="mono"), [
        ("Crystal Choir", "ringing", dict(s="ah", ch=0.7, m="poly")),
        ("Frost Line", "icy", dict(s="i", b=0.9, br=0.15)),
        ("Wine Glass", "singing", dict(s="u", vd=0.2, b=0.6)),
        ("Aurora", "shimmering", dict(s="la", vd=0.7, vr=0.6, ch=0.4)),
        ("Snow Globe", "tiny", dict(s="lo", g=0.8, k=12)),
        ("Mirror Pool", "still", dict(s="oh", vd=0.0, br=0.5)),
    ]),
    ("Choir", "Several voices at once: play chords.", dict(v="bright", ch=0.85, vd=0.45, vl=0.3, m="poly", gl=0.1), [
        ("Cathedral", "vast", dict(s="ah", v="soft", br=0.4, b=0.4)),
        ("Gospel Hall", "warm", dict(s="oh", b=0.55, vd=0.6)),
        ("Boys Choir", "high", dict(s="ooh", v="child", g=0.85)),
        ("Monk Stack", "low", dict(s="doo", v="deep", g=0.2)),
        ("Synth Voices", "pad", dict(s="ah", v="glass", b=0.75, vl=0.6)),
        ("Vocal Wall", "dense", dict(s="la", ch=1.0, t=0.7)),
        ("Hum Choir", "closed", dict(s="n", br=0.4, b=0.3, v="soft")),
        ("Stadium", "big", dict(s="hey", ch=0.9, t=0.85, b=0.7)),
    ]),
    ("Snap", "Pitch-snapped, auto-tune style singing.", dict(v="bright", sn=1.0, gl=0.02, vd=0.15, m="mono"), [
        ("Hard Tune", "hard", dict(s="oh", gl=0.0)),
        ("Glide Tune", "gliding", dict(s="ah", gl=0.3, sn=0.8)),
        ("Pop Gloss", "glossy", dict(s="yeah", b=0.8, c=0.9)),
        ("Phone Booth", "narrow", dict(s="no", b=0.2, g=0.6)),
    ]),
    ("Whisper", "Mostly breath: speech-like and airy.", dict(v="soft", br=1.0, t=0.2, vd=0.0, m="mono"), [
        ("Close Mic", "intimate", dict(s="ha")),
        ("Draft Under Door", "airy", dict(s="ho", b=0.2)),
        ("Spoken Word", "talky", dict(s="sing", c=1.0)),
        ("Cold Breath", "icy", dict(s="shine", b=0.8)),
    ]),
]

# Phrase presets: a voice, a song, and the settings to suit it.
PHRASES = [
    ("Little Star", "Twinkle Voice", "bright", "bright", dict(vd=0.35), "Plainly sung nursery tune: a first thing to hear."),
    ("Ode Ahh", "Open Ode", "bright", "choral", dict(ch=0.5, m="poly", vd=0.5), "A famous choral line on one open vowel, lightly stacked."),
    ("Row Along", "Boat Round", "soft", "round", dict(ch=0.4, m="poly", vd=0.3), "A rowing round, soft, for hearing the choir stack on a tune."),
    ("Brother Round", "Morning Bells", "child", "round", dict(g=0.8, ch=0.3, m="poly"), "A short round in a young voice."),
    ("Grace Line", "Hymn Book", "soft", "hymn", dict(br=0.35, vd=0.55, vl=0.5), "A slow hymn tune with a late-blooming vibrato."),
    ("Old Friends", "Auld Hall", "deep", "folk", dict(g=0.3, vd=0.5), "A New Year parting song in a low, warm voice."),
    ("Sakura Sky", "Spring Gate", "bright", "spring", dict(g=0.65, t=0.35), "A spring song using the Japanese-style syllable set."),
    ("Kawaii Run", "Candy Sprint", "child", "quick", dict(g=0.9, c=0.55, vd=0.1), "A fast bouncing line of open syllables, bright and high."),
    ("Moon Gate", "Slow Moon", "glass", "calm", dict(vd=0.35, br=0.35), "A slow pentatonic phrase with long vowels on the glass voice."),
    ("Neon Rise", "City Lights", "bright", "hook", dict(b=0.8, t=0.7, vd=0.5), "A rising pop hook on short words."),
    ("Glass Heart", "Fragile Chorus", "glass", "tender", dict(br=0.4, vd=0.6, vl=0.35), "A breathy chorus line that ends on a falling note."),
    ("Skyline", "Big Sky", "bright", "anthem", dict(ch=0.5, m="poly", vd=0.6, t=0.8), "An anthem phrase that scoops up into its high note."),
    ("Dream Loop", "Sleepwalk", "soft", "dreamy", dict(ch=0.4, m="poly", vl=0.6, b=0.3), "A slow floating line to sit under a track."),
    ("Ooh Pad", "Velvet Oohs", "soft", "pad", dict(ch=0.9, m="poly", vd=0.3, b=0.3, br=0.4), "Long oohs stacked into a human pad."),
    ("Choir Rise", "Daybreak Choir", "bright", "swell", dict(ch=1.0, m="poly", b=0.5, vd=0.5), "A rising ahh with the choir wide open."),
    ("Amen Fall", "Last Chord", "deep", "sacred", dict(ch=0.6, m="poly", g=0.25), "A falling amen cadence for the low voice."),
    ("Night Vocalise", "Moon Vocalise", "bright", "wordless", dict(vd=0.7, vr=0.5, vl=0.15), "A wordless la-la line to hear vibrato and glide at work."),
    ("Scoop Waltz", "Slide Dance", "soft", "slides", dict(gl=0.3, vd=0.4), "A waltz with a scoop at the start of every phrase."),
    ("Scat Run", "Quick Syllables", "bright", "quick", dict(c=0.75, vd=0.1, gl=0.02), "Fast hopping scat syllables across the scale."),
    ("Low Chant", "Cellar Call", "deep", "chant", dict(g=0.1, t=0.7, vd=0.15), "A low repeating call and answer."),
    ("March Words", "Four Punches", "bright", "rhythmic", dict(c=1.0, vd=0.0, gl=0.0, t=0.8), "Four punchy words on the beat: tik tok pop zap."),
    ("Robot Hello", "Unit Greeting", "robot", "vocoder", dict(vd=0.0, sn=1.0), "A flat stepped robot greeting."),
    ("Beep Code", "Morse Arp", "robot", "arp", dict(c=0.6, sn=1.0), "An arpeggio of beeps, tight and mechanical."),
    ("Cheer Jam", "Crowd Call", "bright", "party", dict(ch=0.6, m="poly", t=0.85, c=0.9), "A short crowd-cheer shout with the choir on."),
    ("Slow Home", "Porch Light", "soft", "ballad", dict(br=0.5, vd=0.55, vl=0.4), "A soft ballad line with breathy low notes."),
]


def make():
    presets = []
    for cat, use, base, variants in FAMILIES:
        for name, char, delta in variants:
            kw = dict(base)
            kw.update(delta)
            d = words(kw)
            presets.append({"name": name, "category": cat, "character": char, "purpose": f"{use} {d[0].upper() + d[1:] + '.' if d else ''}".strip(), "values": build(kw)})
    for song, name, voice, char, delta, purpose in PHRASES:
        kw = dict(v=voice, m="poly", p=song, gl=0.1, vd=0.4)
        kw.update(delta)
        presets.append({"name": name, "category": "Phrases", "character": char, "purpose": purpose, "values": build(kw)})
    cats = []
    for p in presets:
        if p["category"] not in cats:
            cats.append(p["category"])
    return {"app": "sylph", "categories": cats, "init": INIT, "presets": presets}


if __name__ == "__main__":
    out = sys.argv[1] if len(sys.argv) > 1 else "assets/presets/sylph.json"
    bank = make()
    names = [p["name"].lower() for p in bank["presets"]]
    assert len(names) == len(set(names)), "duplicate names"
    assert all(len(p["name"]) <= 24 for p in bank["presets"])
    json.dump(bank, open(out, "w"), indent=1)
    print(len(bank["presets"]), "candidates ->", out)
