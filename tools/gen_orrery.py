#!/usr/bin/env python3
"""Writes assets/presets/orrery.json: twenty factory rhythms for ORRERY.

A ring is (sound, ratio p:q, hit steps, accent steps, mix, scale degree offset, chance %, locked). The ratio is the ring's
speed against the main tempo (steps per beat = 4p/q, so 1:1 is sixteenth notes). Every preset names only the rings it
uses; the others stay off. The labels are the ones `Orrery::params` writes (R1 On ... R6 Lock, Tempo, Evolve ...).

Mixes are scaled so presets sit within about 3 dB of each other: see MIXSCALE, filled from the measurement printed by
`cargo test --release --lib orrery::tests::presets_are_loudness_matched -- --nocapture`.
"""
import json
import os

SOUNDS = ["KICK", "SNARE", "CLAP", "HAT", "SHAKER", "TOM", "CLAVE", "CONGA", "BELL", "BASS", "MARIMBA", "LOG DRUM"]
RATIOS = [(1, 4), (1, 2), (2, 3), (3, 4), (1, 1), (5, 4), (4, 3), (3, 2), (7, 4), (2, 1), (5, 2), (3, 1)]

# a preset name -> factor applied to every ring mix of that preset (measured; 1.0 until measured)
MIXSCALE = {}
if os.path.exists(os.path.join(os.path.dirname(__file__), "orrery_mixscale.json")):
    MIXSCALE = json.load(open(os.path.join(os.path.dirname(__file__), "orrery_mixscale.json")))


# instrument families (model.rs): 0 ORRERY's own twelve, 1..6 the Analog Drums kits, 7 BASS, 8 MALLET, 9 CHORD, 10 MIDI OUT
KITS = {"78": 1, "6": 2, "7": 3, "8": 4, "9": 5, "8K": 6}
DRUM = dict(BD=0, SD=1, LT=2, MT=3, HT=4, RS=5, CP=6, CH=7, OH=8, CY=9, RD=10, CB=11, CL=12, MA=13, CG=14, TB=15)
BASSV = dict(ACID=0, DEEP=1, SQUELCH=2, SOFT=3)
MALLETV = dict(MARIMBA=0, VIBES=1, PLUCK=2, BLOCK=3)
CHORDV = dict(STAB=0, SEVENTH=1, OPEN=2, PAD=3)


def inst(name):
    """(family, voice) of an instrument: an ORRERY sound name, or "kit:VOICE" such as "8:BD", or "BASS:ACID"."""
    if name in SOUNDS:
        return (0, SOUNDS.index(name))
    a, b = name.split(":")
    if a in KITS:
        return (KITS[a], DRUM[b])
    return {"BASS": (7, BASSV), "MALLET": (8, MALLETV), "CHORD": (9, CHORDV)}[a][0], {"BASS": BASSV, "MALLET": MALLETV, "CHORD": CHORDV}[a][b]


def ring(sound, ratio, steps, acc=(), mix=70, deg=0, chance=100, lock=False, ghost=()):
    return dict(sound=sound, ratio=ratio, steps=list(steps), acc=list(acc), mix=mix, deg=deg, chance=chance, lock=lock, ghost=list(ghost))


def key(tonic, minor):
    return 1 + 2 * tonic + (1 if minor else 0)


# C=0 D=2 E=4 F=5 G=7 A=9
P = []


def preset(name, cat, character, purpose, bpm, rings, evolve=0, swing=0, seed=0, k=key(0, False), drift=0):
    P.append(dict(name=name, cat=cat, character=character, purpose=purpose, bpm=bpm, rings=rings, evolve=evolve, swing=swing, seed=seed, key=k, drift=drift))


# ---- simple: one or two rings, nothing moves
preset("Four On The Floor", "Simple", "steady", "A kick on every beat and a hat between: the simplest dance floor.", 124,
       [ring("KICK", (1, 1), [0, 4, 8, 12], [0], 90), ring("HAT", (1, 1), [2, 6, 10, 14], [10], 55)])
preset("Four On The Floor 909", "Drum machine", "punchy", "The same floor on the PUNCH 9 kit: a kick on every beat and open hats on the off-beat.", 126,
       [ring("9:BD", (1, 1), [0, 4, 8, 12], [0], 90), ring("9:OH", (1, 1), [2, 6, 10, 14], [10], 50)])
preset("Heartbeat", "Simple", "slow", "One slow kick in a lub-dub and a whisper of shaker: press play and breathe.", 68,
       [ring("KICK", (1, 2), [0, 3], [0], 100), ring("SHAKER", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [0, 8], 62)])
preset("Slow Bossa", "Simple", "warm", "A bossa kick, a rim of clave and a loose shaker, a little swung.", 92,
       [ring("KICK", (1, 1), [0, 6, 8, 14], [0], 80), ring("CLAVE", (1, 1), [0, 3, 6, 10, 13], [0], 55),
        ring("SHAKER", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [0, 8], 40)], swing=18, k=key(5, False))
preset("Backbeat Machine", "Drum machine", "tight", "Kick, snare on two and four and closed hats on the COMPACT 6 kit.", 100,
       [ring("6:BD", (1, 1), [0, 7, 10], [0], 88), ring("6:SD", (1, 1), [4, 12], [12], 72, ghost=[]),
        ring("6:CH", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [0, 8], 46)])
preset("Backbeat", "Simple", "firm", "Kick, snare on two and four, eighth-note hats: the rock beat.", 104,
       [ring("KICK", (1, 1), [0, 7, 10], [0], 90), ring("SNARE", (1, 1), [4, 12], [12], 72),
        ring("HAT", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [0, 8], 50)])
preset("Shuffle Walk", "Groove", "swung", "A shuffled walk with a bass line that follows the key.", 96,
       [ring("KICK", (1, 1), [0, 8, 11], [0], 85), ring("SNARE", (1, 1), [4, 12], [12], 65),
        ring("HAT", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [2, 10], 45), ring("BASS", (1, 1), [0, 3, 6, 8, 11, 14], [0, 8], 70)],
       swing=55, k=key(7, False))
# ---- polyrhythm: rings at different ratios slide against each other
preset("Drum Machine Walk", "Drum machine", "swung", "A shuffled walk on the RHYTHM 78 kit with an analog bass that follows the key.", 94,
       [ring("78:BD", (1, 1), [0, 8, 11], [0], 85), ring("78:RS", (1, 1), [4, 12], [12], 66), ring("78:CH", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [2, 10], 44),
        ring("BASS:DEEP", (1, 1), [0, 3, 6, 8, 11, 14], [0, 8], 72)], swing=55, k=key(7, False))
preset("Latin Machine", "Drum machine", "afro", "Clave, conga and a cowbell on the RHYTHM 78 kit, turning against a kick.", 110,
       [ring("78:CL", (1, 1), [0, 3, 6, 10, 12], [0], 66), ring("78:CG", (3, 2), [0, 2, 5, 8, 11, 13], [0, 8], 62), ring("78:BD", (1, 1), [0, 8, 10], [0], 78),
        ring("78:CB", (3, 4), [0, 5, 9, 13], [0], 40)], k=key(7, False))
preset("Three Against Four", "Poly", "rolling", "A four-beat bar with a ring of three crossing it: they meet every three bars.", 108,
       [ring("KICK", (1, 1), [0, 8], [0], 85), ring("SNARE", (1, 1), [4, 12], [12], 60),
        ring("MARIMBA", (3, 4), [0, 4, 8, 12], [0], 65, 0), ring("CLAVE", (1, 1), [2, 6, 10, 14], [], 40)], k=key(9, True))
preset("Five Against Seven", "Poly", "tangled", "Five and seven beats to the same pulse: they only line up after thirty-five.", 100,
       [ring("KICK", (1, 1), [0, 8], [0], 80), ring("CONGA", (5, 4), [0, 3, 6, 9, 12], [0], 65, 1),
        ring("BELL", (7, 4), [0, 4, 8, 12], [0], 55, 2), ring("HAT", (1, 1), [4, 12], [], 40)], k=key(2, True))
preset("Clave Cloud", "Poly", "afro", "A son clave over a three-two conga, with a bell turning slowly against both.", 112,
       [ring("CLAVE", (1, 1), [0, 3, 6, 10, 12], [0], 70), ring("CONGA", (3, 2), [0, 2, 5, 8, 11, 13], [0, 8], 65, 0),
        ring("KICK", (1, 1), [0, 8, 10], [0], 75), ring("BELL", (3, 4), [0, 5, 9, 13], [0], 45, 3)], k=key(7, False))
preset("Seven Moons", "Poly", "glassy", "Marimba, bell and log drum at three prime ratios: a bar that never repeats.", 84,
       [ring("MARIMBA", (5, 4), [0, 4, 7, 11], [0], 62, 0), ring("BELL", (7, 4), [0, 5, 10], [0], 50, 1),
        ring("LOG DRUM", (3, 4), [0, 6, 9, 13], [0], 62, 0), ring("KICK", (1, 2), [0, 8], [0], 70)], k=key(0, True))
preset("Slow Tide", "Poly", "deep", "Slow rings at one half, two thirds and one quarter speed: it takes a minute to turn.", 76,
       [ring("BASS", (1, 2), [0, 5, 8, 12], [0], 75, 0), ring("TOM", (2, 3), [0, 6, 10], [0], 60, 0),
        ring("BELL", (1, 4), [0, 8], [0], 50, 2), ring("SHAKER", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [0], 28)], k=key(4, True))
preset("Polymeter Pulse", "Poly", "driving", "A steady kick under a hat at four thirds and a clap at three halves.", 120,
       [ring("KICK", (1, 1), [0, 4, 8, 12], [0], 85), ring("HAT", (4, 3), [0, 2, 4, 6, 8, 10, 12, 14], [0], 40),
        ring("CLAP", (3, 2), [4, 12], [12], 55)])
# ---- evolving: the rings rewire themselves
preset("Tumbling Machine", "Evolving", "restless", "A full kit that keeps tumbling into new patterns, always on the backbeat.", 128,
       [ring("KICK", (1, 1), [0, 6, 8, 11], [0], 85), ring("SNARE", (1, 1), [4, 12], [12], 65),
        ring("HAT", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [2], 45), ring("SHAKER", (1, 1), [1, 3, 5, 7, 9, 11, 13, 15], [], 35),
        ring("TOM", (3, 4), [0, 5, 10], [0], 55, 0), ring("MARIMBA", (5, 4), [0, 4, 9], [0], 50, 0)],
       evolve=30, seed=211, k=key(2, True))
preset("Self-Rewiring Break", "Evolving", "broken", "A broken beat that rewrites itself every few bars and never quite repeats.", 140,
       [ring("KICK", (1, 1), [0, 3, 8, 10], [0], 85), ring("SNARE", (1, 1), [4, 12, 15], [12], 68),
        ring("HAT", (1, 1), [0, 2, 3, 6, 8, 10, 12, 14], [0, 8], 42), ring("CLAP", (3, 4), [0, 5, 11], [], 45), ring("BASS", (1, 1), [0, 3, 10], [0], 65)],
       evolve=35, swing=15, seed=640, k=key(9, True), drift=20)
preset("Drifting Garden", "Evolving", "gentle", "Marimba, conga and a bell that wander, a few notes at a time.", 88,
       [ring("MARIMBA", (1, 1), [0, 6, 10], [0], 62), ring("CONGA", (3, 4), [0, 5, 8, 13], [0], 55, 0),
        ring("BELL", (5, 4), [0, 7], [0], 45, 2), ring("SHAKER", (1, 1), [0, 4, 8, 12], [], 28)],
       evolve=25, seed=77, k=key(5, False), drift=-20)
preset("Wild Orbit", "Evolving", "wild", "All six rings at six ratios, rewiring fast: hold on.", 118,
       [ring("KICK", (1, 1), [0, 8, 11], [0], 82), ring("SNARE", (4, 3), [4, 12], [12], 60), ring("HAT", (3, 2), [0, 2, 4, 6, 8, 10, 12, 14], [0], 38),
        ring("CLAVE", (3, 4), [0, 3, 6, 10, 13], [0], 50), ring("MARIMBA", (5, 4), [0, 4, 9], [0], 50, 1), ring("BELL", (7, 4), [0, 9], [0], 42, 2)],
       evolve=40, seed=999, k=key(7, True), drift=10)
preset("Glass Procession", "Evolving", "still", "Bell, marimba and log drum in a slow minor procession that changes at its own pace.", 76,
       [ring("BELL", (1, 1), [0, 8], [0], 52, 0), ring("MARIMBA", (3, 4), [0, 5, 9], [0], 55, 0), ring("LOG DRUM", (1, 2), [0, 6, 10], [0], 62)],
       evolve=20, seed=404, k=key(0, True))

# ---- drum machines
preset("House", "Drum machine", "club", "Four on the floor, a clap on two and four, open hats on the off-beat and a chord stab.", 124,
       [ring("8:BD", (1, 1), [0, 4, 8, 12], [0], 90), ring("8:CP", (1, 1), [4, 12], [12], 62), ring("8:OH", (1, 1), [2, 6, 10, 14], [10], 46),
        ring("8:CH", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [], 28, ghost=[2, 6, 10, 14]), ring("CHORD:STAB", (1, 1), [3, 11], [3], 52, 0, 100)], swing=10, k=key(9, True))
preset("Boom Bap", "Drum machine", "dusty", "A lazy kick pattern, snare on two and four, swung hats and a deep bass.", 88,
       [ring("9:BD", (1, 1), [0, 7, 10], [0], 90), ring("9:SD", (1, 1), [4, 12], [12], 74, ghost=[]), ring("9:CH", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [0, 8], 42),
        ring("BASS:DEEP", (1, 1), [0, 7, 10, 14], [0], 70)], swing=58, k=key(0, True))
preset("Electro", "Drum machine", "robotic", "A syncopated kick, clap, tight hats and a squelching acid line.", 128,
       [ring("6:BD", (1, 1), [0, 3, 6, 10], [0], 90), ring("6:CP", (1, 1), [4, 12], [12], 60), ring("6:CH", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [2], 36),
        ring("BASS:ACID", (1, 1), [0, 3, 6, 8, 10, 13], [0, 8], 62)], k=key(4, True))
preset("Dub", "Drum machine", "spacious", "A one-drop: rim on the third beat, kick on one, a deep bass and a chord skank.", 72,
       [ring("78:BD", (1, 1), [0, 10], [0], 100), ring("78:RS", (1, 1), [8, 14], [8], 80, ghost=[14]), ring("BASS:DEEP", (1, 1), [0, 2, 3, 6, 8, 10, 11, 14], [0, 8], 100),
        ring("CHORD:STAB", (1, 1), [2, 4, 10, 12], [4], 78), ring("78:CH", (1, 1), [0, 2, 4, 6, 8, 10, 12, 14], [], 50)], swing=20, k=key(7, True))

CATS = ["Simple", "Groove", "Drum machine", "Poly", "Evolving"]

# four of the first sixteen are re-authored on the analog drum kits (the kit versions take the old names and places)
_REPLACED = {"Four On The Floor": "Four On The Floor 909", "Backbeat": "Backbeat Machine", "Shuffle Walk": "Drum Machine Walk", "Clave Cloud": "Latin Machine"}
_new = {p["name"]: p for p in P}
_out = []
for _p in P:
    if _p["name"] in _REPLACED.values():
        continue
    if _p["name"] in _REPLACED:
        _q = dict(_new[_REPLACED[_p["name"]]])
        _q["name"] = _p["name"]
        _out.append(_q)
    else:
        _out.append(_p)
P[:] = _out
assert len(P) == 20, len(P)


def values(p):
    sc = MIXSCALE.get(p["name"], 1.0)
    v = {
        "Tempo": (p["bpm"] - 40) / 180.0,
        "Evolve": p["evolve"] / 100.0,
        "Drift": (p["drift"] + 100) / 200.0,
        "Swing": p["swing"] / 100.0,
        "Seed": p["seed"] / 1023.0,
        "Key": p["key"] / 24.0,
    }
    for i, r in enumerate(p["rings"], 1):
        mask = sum(1 << s for s in r["steps"])
        acc = sum(1 << s for s in r["acc"]) & mask
        v["R%d On" % i] = 1.0
        fam, voice = inst(r["sound"])
        v["R%d Inst" % i] = fam / 10.0
        v["R%d Voice" % i] = voice / 15.0
        gh = sum(1 << s for s in r.get("ghost", [])) & mask & ~acc
        v["R%d Ghost" % i] = gh / 65535.0
        v["R%d Ratio" % i] = RATIOS.index(r["ratio"]) / 11.0
        v["R%d Hits" % i] = mask / 65535.0
        v["R%d Accent" % i] = acc / 65535.0
        v["R%d Chance" % i] = r["chance"] / 100.0
        v["R%d Mix" % i] = min(100, round(r["mix"] * sc)) / 100.0
        v["R%d Note" % i] = r["deg"] / 7.0
        v["R%d Lock" % i] = 1.0 if r["lock"] else 0.0
    for i in range(len(p["rings"]) + 1, 7):  # a preset names every ring, so loading one never leaves another's behind
        v["R%d On" % i] = 0.0
        v["R%d Inst" % i] = 0.0
        v["R%d Voice" % i] = 0.0
        v["R%d Ghost" % i] = 0.0
        v["R%d Ratio" % i] = 4 / 11.0
        v["R%d Hits" % i] = 0.0
        v["R%d Accent" % i] = 0.0
        v["R%d Chance" % i] = 1.0
        v["R%d Mix" % i] = 0.8
        v["R%d Note" % i] = 0.0
        v["R%d Lock" % i] = 0.0
    return {k: round(x, 6) for k, x in v.items()}


def main():
    bank = {
        "app": "orrery",
        "categories": CATS,
        "init": values(dict(name="", bpm=110, evolve=0, drift=0, swing=0, seed=0, key=1, rings=[])),
        "presets": [
            {"name": p["name"], "category": p["cat"], "character": p["character"], "purpose": p["purpose"], "values": values(p)}
            for p in P
        ],
    }
    out = os.path.join(os.path.dirname(__file__), "..", "assets", "presets", "orrery.json")
    with open(out, "w") as f:
        json.dump(bank, f, indent=1)
        f.write("\n")
    print("wrote", len(P), "presets")


if __name__ == "__main__":
    main()
