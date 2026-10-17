#!/usr/bin/env python3
"""Writes the ROVE factory DX7 bank: 32 original voices as a standard 4104-byte VMEM bulk dump
(F0 43 00 09 20 00 + 32 packed voices + checksum + F7), readable by Dexed and any DX7.

The voices are designed from the usual FM recipes (frequency ratios, modulator envelopes that decay faster than
the carriers, feedback for edge, slight detune for width), not copied from any existing bank, so there is nothing to
license. Output: dx7_presets/Factory ROVE Voices/ROVEFACT.SYX and site/assets/dx7/ROVEFACT.SYX.

DX7 algorithms used (1-based, as printed on the DX7):
  1  = 6>5>4>3 and 2>1 (carriers 3, 1)      5  = 6>5, 4>3, 2>1 (three pairs)
  19 = 6>{5,4}, 3>2>1                       22 = 6>{5,4,3}, 2>1
  32 = six carriers (additive)
"""
import os

# ---- envelope shapes: rates R1..R4, levels L1..L4 ----
ENV = {
    "pluck":   ([99, 66, 42, 58], [99, 84, 0, 0]),   # carrier decay: stays audible, then dies away
    "snap":    ([99, 80, 50, 62], [99, 50, 0, 0]),   # modulator: index falls fast, so the tone mellows
    "ep":      ([97, 28, 24, 55], [99, 78, 0, 0]),
    "long":    ([97, 22, 18, 45], [99, 85, 0, 0]),
    "bell":    ([99, 30, 18, 40], [99, 70, 0, 0]),
    "sustain": ([88, 60, 60, 52], [99, 92, 88, 0]),
    "organ":   ([99, 99, 99, 99], [99, 99, 99, 0]),
    "swell":   ([42, 40, 40, 45], [99, 99, 98, 0]),
    "pad":     ([30, 34, 30, 38], [99, 96, 92, 0]),
    "brass":   ([66, 50, 36, 48], [99, 95, 92, 0]),
    "brassm":  ([62, 42, 36, 48], [99, 84, 70, 0]),
    "lead":    ([92, 70, 50, 55], [99, 92, 88, 0]),
    "flute":   ([70, 60, 50, 55], [99, 94, 90, 0]),
    "perc":    ([99, 70, 45, 70], [99, 40, 0, 0]),
    "sweep":   ([28, 30, 40, 40], [20, 99, 80, 0]),
    "tail":    ([99, 18, 14, 35], [99, 80, 40, 0]),
}


def op(coarse, fine, level, env, kvs=2, det=7, ams=0, rs=0, fixed=0):
    r, l = ENV[env]
    det = 7  # always centre: no operator detune, so melodies stay in tune (the `det` argument is kept so the voice tables read as before)
    return dict(r=r, l=l, bp=39, ld=0, rd=0, rc=0, lc=0, rs=rs, det=det, ams=ams, kvs=kvs, ol=level, fixed=fixed, coarse=coarse, fine=fine)


def off():
    return op(1, 0, 0, "organ")


def voice(name, alg, fb, ops, trn=24, lfs=35, lfd=0, lpmd=0, lamd=0, lfw=0):
    """ops: OP1..OP6 (list of 6)."""
    assert len(ops) == 6 and 1 <= alg <= 32 and len(name) <= 10, name
    return dict(name=name, alg=alg - 1, fb=fb, ops=ops, trn=trn, lfs=lfs, lfd=lfd, lpmd=lpmd, lamd=lamd, lfw=lfw)


V = []
# --- electric pianos and tines (algorithm 5: three carrier/modulator pairs) ---
V.append(voice("ROVE EP 1", 5, 5, [op(1, 0, 99, "ep", 3, 7), op(14, 0, 62, "snap", 4, 7), op(1, 0, 96, "ep", 3, 9), op(1, 0, 74, "pluck", 3, 7), op(1, 0, 92, "ep", 3, 5), op(1, 0, 46, "pluck", 2, 7)]))
V.append(voice("Tine Bell", 5, 4, [op(1, 0, 99, "long", 3), op(7, 0, 66, "snap", 4), op(1, 0, 90, "long", 3, 10), op(14, 0, 56, "snap", 4), op(2, 0, 70, "bell", 2, 4), op(3, 50, 40, "snap", 3)]))
V.append(voice("Dream EP", 5, 6, [op(1, 0, 99, "long", 2, 6), op(1, 0, 70, "ep", 3), op(1, 0, 95, "long", 2, 10), op(1, 0, 64, "ep", 3), op(2, 0, 60, "long", 2, 7), op(1, 0, 38, "pluck", 2)], trn=24, lfs=30, lfd=20, lpmd=6))
V.append(voice("Wurly", 5, 6, [op(1, 0, 99, "ep", 3), op(1, 0, 78, "pluck", 4), op(2, 0, 78, "ep", 3, 8), op(3, 0, 56, "snap", 4), off(), off()]))
# --- mallets and bells ---
V.append(voice("Marimba", 5, 3, [op(1, 0, 99, "pluck", 3), op(4, 0, 72, "snap", 4), op(4, 0, 60, "snap", 3, 8), op(10, 0, 40, "perc", 3), off(), off()]))
V.append(voice("Vibes", 5, 0, [op(1, 0, 99, "long", 3, 7, 0), op(3, 50, 52, "pluck", 3), op(4, 0, 55, "tail", 2, 7), op(10, 0, 36, "perc", 2), off(), off()], lfs=40, lfd=0, lamd=20))
V.append(voice("Tubular", 5, 0, [op(1, 0, 99, "tail", 2, 7), op(3, 50, 70, "bell", 3, 7), op(2, 0, 80, "tail", 2, 9), op(5, 50, 60, "bell", 3), op(4, 0, 70, "tail", 2, 5), op(7, 0, 48, "bell", 3)]))
V.append(voice("Glass Bell", 5, 2, [op(2, 0, 99, "bell", 3), op(7, 0, 60, "snap", 4), op(3, 0, 82, "bell", 3, 5), op(11, 0, 48, "snap", 3), op(5, 0, 60, "bell", 2, 9), op(9, 0, 36, "perc", 3)]))
V.append(voice("Kalimba", 5, 0, [op(1, 0, 99, "pluck", 3), op(5, 0, 60, "snap", 4), op(2, 0, 70, "pluck", 2, 9), op(9, 0, 36, "perc", 3), off(), off()]))
V.append(voice("Music Box", 5, 0, [op(4, 0, 99, "long", 3), op(9, 0, 50, "snap", 4), op(2, 0, 70, "bell", 2), op(7, 0, 40, "perc", 3), off(), off()]))
V.append(voice("Steel Drum", 5, 3, [op(1, 0, 99, "bell", 3), op(2, 50, 70, "pluck", 4), op(3, 0, 70, "bell", 3, 4), op(4, 0, 50, "perc", 3), op(5, 0, 40, "bell", 2), off()]))
V.append(voice("Gong", 22, 6, [op(1, 0, 99, "tail", 1, 4), op(3, 50, 60, "tail", 1), op(2, 0, 90, "tail", 1, 9), op(5, 0, 80, "tail", 1), op(7, 0, 70, "bell", 1, 6), op(1, 41, 66, "tail", 1)], trn=12))
# --- plucked strings ---
V.append(voice("Harp", 5, 2, [op(1, 0, 99, "long", 3), op(2, 0, 58, "pluck", 4), op(2, 0, 80, "pluck", 3, 8), op(4, 0, 44, "snap", 3), off(), off()]))
V.append(voice("Koto", 5, 4, [op(1, 0, 99, "pluck", 3), op(3, 0, 70, "snap", 4), op(2, 0, 76, "pluck", 3, 9), op(5, 0, 50, "perc", 3), off(), off()]))
V.append(voice("Clav", 5, 5, [op(1, 0, 99, "pluck", 4), op(3, 0, 80, "snap", 4), op(1, 0, 90, "pluck", 3, 8), op(5, 0, 64, "perc", 4), off(), off()]))
V.append(voice("Nylon Gtr", 5, 3, [op(1, 0, 99, "pluck", 3), op(2, 0, 62, "snap", 4), op(1, 0, 70, "pluck", 2, 9), op(3, 0, 40, "perc", 3), off(), off()]))
# --- bass ---
V.append(voice("Pluck Bass", 5, 5, [op(1, 0, 99, "pluck", 3, 7), op(1, 0, 82, "snap", 4), op(0, 0, 90, "pluck", 3), off(), off(), off()], trn=12))
V.append(voice("Sub Bass", 1, 4, [op(1, 0, 99, "sustain", 2), op(1, 0, 52, "sustain", 2), op(0, 0, 99, "sustain", 2), off(), off(), off()], trn=12))
V.append(voice("FM Bass", 22, 6, [op(1, 0, 99, "pluck", 3), op(1, 0, 78, "pluck", 4), op(1, 0, 90, "pluck", 3, 6), op(0, 0, 70, "pluck", 3), off(), op(2, 0, 70, "snap", 4)], trn=12))
V.append(voice("Slap Bass", 5, 6, [op(1, 0, 99, "pluck", 4), op(3, 0, 84, "snap", 4), op(1, 0, 94, "pluck", 3, 8), op(2, 0, 70, "perc", 4), off(), off()], trn=12))
# --- organs ---
V.append(voice("Organ 842", 32, 0, [op(1, 0, 99, "organ", 0), op(2, 0, 88, "organ", 0), op(4, 0, 72, "organ", 0), op(0, 0, 90, "organ", 0), op(3, 0, 64, "organ", 0), op(6, 0, 40, "organ", 0)], lfs=40, lfd=30, lpmd=3, lfw=1))
V.append(voice("Perc Organ", 32, 2, [op(1, 0, 99, "organ", 0), op(2, 0, 80, "organ", 0), op(3, 0, 80, "tail", 0), op(0, 0, 90, "organ", 0), op(4, 0, 60, "organ", 0), op(1, 0, 50, "perc", 0)]))
# --- strings, pads, voices ---
V.append(voice("Strings", 5, 4, [op(1, 0, 99, "swell", 1, 4), op(1, 0, 52, "swell", 1, 7), op(1, 0, 98, "swell", 1, 10), op(1, 0, 46, "swell", 1, 7), op(2, 0, 80, "swell", 1, 7), op(1, 0, 30, "swell", 1, 7)], lfs=34, lfd=0, lpmd=14, lfw=0))
V.append(voice("Warm Pad", 5, 3, [op(1, 0, 99, "pad", 1, 5), op(1, 0, 44, "pad", 1), op(1, 0, 96, "pad", 1, 9), op(2, 0, 38, "pad", 1), op(1, 0, 70, "pad", 1, 7), off()], lfs=24, lpmd=10))
V.append(voice("Glass Pad", 5, 2, [op(1, 0, 99, "pad", 1, 6), op(3, 0, 40, "pad", 1), op(2, 0, 90, "pad", 1, 8), op(5, 0, 36, "pad", 1), op(1, 0, 80, "pad", 1, 5), op(7, 0, 30, "pad", 1)]))
V.append(voice("Choir", 22, 3, [op(1, 0, 99, "swell", 1, 6), op(1, 0, 60, "swell", 1), op(1, 0, 70, "swell", 1, 8), op(2, 0, 66, "swell", 1, 7), op(3, 0, 40, "swell", 1), op(1, 0, 52, "swell", 1)], lfs=30, lpmd=8))
# --- winds, brass, leads ---
V.append(voice("Brass", 22, 6, [op(1, 0, 99, "brass", 2, 7), op(1, 0, 70, "brassm", 3), op(1, 0, 92, "brass", 2, 5), op(1, 0, 84, "brass", 2, 9), op(0, 0, 80, "brass", 2, 7), op(1, 0, 80, "brassm", 3)], lfs=30, lpmd=8, lfw=0))
V.append(voice("Flute", 5, 5, [op(1, 0, 99, "flute", 2), op(1, 0, 40, "flute", 2), op(2, 0, 50, "flute", 2, 8), op(1, 0, 24, "flute", 2), off(), off()], lfs=40, lpmd=12))
V.append(voice("Saw Lead", 22, 7, [op(1, 0, 99, "lead", 2, 7), op(1, 0, 60, "lead", 2), op(1, 0, 90, "lead", 2, 9), op(1, 0, 88, "lead", 2, 5), op(1, 0, 80, "lead", 2, 7), op(1, 0, 70, "lead", 2)], lfs=40, lpmd=10))
V.append(voice("Sync Lead", 1, 7, [op(1, 0, 99, "lead", 2), op(2, 0, 70, "lead", 2), op(1, 0, 90, "lead", 2, 9), op(1, 0, 74, "lead", 2), op(3, 0, 60, "lead", 2), op(1, 0, 80, "lead", 2)], lfs=40, lpmd=8))
V.append(voice("Moon Sweep", 19, 4, [op(1, 0, 99, "swell", 1), op(1, 0, 70, "swell", 1), op(1, 0, 60, "sweep", 1), op(2, 0, 90, "swell", 1, 5), op(3, 0, 80, "swell", 1, 9), op(1, 0, 60, "sweep", 1)], lfs=18, lpmd=20))
V.append(voice("Soft Piano", 5, 5, [op(1, 0, 99, "long", 4, 7), op(1, 0, 70, "pluck", 4), op(2, 0, 80, "long", 3, 9), op(3, 0, 50, "snap", 4), op(1, 0, 70, "long", 3, 5), op(4, 0, 30, "perc", 4)]))
assert len(V) == 32, len(V)


def pack(v):
    b = bytearray(128)
    # operators are stored OP6 first
    for k, o in enumerate(reversed(v["ops"])):
        i = k * 17
        b[i:i + 4] = bytes(o["r"])
        b[i + 4:i + 8] = bytes(o["l"])
        b[i + 8] = o["bp"]
        b[i + 9] = o["ld"]
        b[i + 10] = o["rd"]
        b[i + 11] = (o["lc"] << 2) | o["rc"]
        b[i + 12] = (o["det"] << 3) | o["rs"]
        b[i + 13] = (o["kvs"] << 2) | o["ams"]
        b[i + 14] = o["ol"]
        b[i + 15] = (o["coarse"] << 1) | o["fixed"]
        b[i + 16] = o["fine"]
    b[102:106] = bytes([99, 99, 99, 99])  # pitch EG flat
    b[106:110] = bytes([50, 50, 50, 50])
    b[110] = v["alg"]
    b[111] = v["fb"]  # feedback, oscillator key sync on
    b[111] |= 1 << 3
    b[112] = v["lfs"]
    b[113] = v["lfd"]
    b[114] = v["lpmd"]
    b[115] = v["lamd"]
    b[116] = 1 | (v["lfw"] << 1) | (3 << 4)  # LFO key sync, waveform, pitch mod sens 3
    b[117] = v["trn"]
    b[118:128] = v["name"].ljust(10)[:10].encode("ascii")
    assert all(x < 128 for x in b), v["name"]
    return bytes(b)


data = b"".join(pack(v) for v in V)
assert len(data) == 4096
chk = (-sum(data)) & 0x7F
syx = bytes([0xF0, 0x43, 0x00, 0x09, 0x20, 0x00]) + data + bytes([chk, 0xF7])
root = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
for rel in ("dx7_presets/Factory ROVE Voices/ROVEFACT.SYX", "site/assets/dx7/ROVEFACT.SYX"):
    p = os.path.join(root, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    open(p, "wb").write(syx)
print(len(syx), "bytes,", len(V), "voices:", ", ".join(v["name"] for v in V))
