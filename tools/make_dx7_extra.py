#!/usr/bin/env python3
"""Writes two more original ROVE DX7 banks (64 voices) and the Dexed preset sheet list `assets/presets/dexed.json`.

Voices are built from the usual FM recipes (three carrier/modulator pairs on algorithm 5, additive on 32, stacks on 22/1),
not copied from any bank. Together with the 32 in make_dx7_bank.py they are the 96 factory voices on the sheet.
Output: dx7_presets/Factory ROVE Voices 2|3/*.SYX, site/assets/dx7/*.SYX, assets/presets/dexed.json.
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import make_dx7_bank as m  # noqa: E402  (also rewrites bank 1, unchanged)

op, off, voice = m.op, m.off, m.voice


def _o(r, env, lvl, kvs):
    c, f = r if isinstance(r, tuple) else (r, 0)
    return op(c, f, lvl, env, kvs)


def pairs(name, fb, specs, **kw):
    """specs: up to 3 of (carrier ratio, carrier env, carrier level, mod ratio, mod env, mod level)."""
    ops = []
    for s in specs:
        cr, ce, cl, mr, me, ml = s
        ops += [_o(cr, ce, cl, 3), _o(mr, me, ml, 4)]
    while len(ops) < 6:
        ops.append(off())
    return voice(name, 5, fb, ops, **kw)


def add(name, fb, parts, **kw):
    """Algorithm 32: six carriers (ratio, env, level)."""
    ops = [_o(r, e, l, 0) for r, e, l in parts]
    while len(ops) < 6:
        ops.append(off())
    return voice(name, 32, fb, ops, **kw)


# (voice, category, character, purpose)
B2, B3 = [], []


def put(bank, v, cat, char, purpose):
    bank.append((v, cat, char, purpose))


# ================= bank 2 =================
# Keys
put(B2, pairs("Tine EP 2", 4, [(1, "ep", 99, 14, "snap", 55), (1, "ep", 92, 1, "pluck", 60)]), "Keys", "glassy", "A bright tine electric piano for chords and comping.")
put(B2, pairs("Rhodes Lo", 5, [(1, "ep", 99, 1, "ep", 72), (1, "long", 90, 3, "snap", 40)]), "Keys", "warm", "A round, bell-less Rhodes for slow ballad chords.")
put(B2, pairs("Bright EP", 6, [(1, "ep", 99, 7, "snap", 80), (1, "ep", 95, 14, "snap", 66)]), "Keys", "bright", "A hard, bright electric piano that cuts through a band.")
put(B2, pairs("Hard EP", 6, [(1, "pluck", 99, 1, "snap", 88), (1, "ep", 90, 5, "snap", 70)]), "Keys", "hard", "A percussive, hammered electric piano for stabs and riffs.")
put(B2, pairs("Soft Tine", 2, [(1, "long", 99, 14, "snap", 40), (2, "ep", 70, 1, "snap", 30)]), "Keys", "soft", "A gentle, barely-struck tine for quiet intros.")
put(B2, pairs("DX Piano", 5, [(1, "long", 99, 1, "pluck", 76), (1, "ep", 85, 2, "snap", 60), (3, "bell", 50, 5, "perc", 40)]), "Keys", "classic", "The classic FM piano: a hammer click over a long body.")
put(B2, pairs("Honky Keys", 5, [(1, "ep", 99, 1, "snap", 70), ((1, 6), "ep", 96, 1, "snap", 70)]), "Keys", "detuned", "A slightly out-of-tune upright feel for old-time tunes.")
put(B2, pairs("Pianet", 7, [(1, "pluck", 99, 2, "snap", 84), (2, "pluck", 80, 3, "perc", 60)]), "Keys", "reedy", "A reedy, plucked electric piano with a short bark.")
# Mallets and bells
put(B2, pairs("Xylo", 3, [(2, "pluck", 99, 5, "snap", 70), (4, "perc", 70, 9, "perc", 40)]), "Mallets & Bells", "woody", "A dry xylophone for bright, short melodic lines.")
put(B2, pairs("Celesta", 2, [(2, "long", 99, 7, "snap", 55), (4, "bell", 70, 11, "snap", 44)]), "Mallets & Bells", "sparkling", "A soft celesta for lullaby and music-box lines.")
put(B2, pairs("Glock", 1, [(4, "long", 99, 9, "snap", 60), (6, "bell", 66, 13, "snap", 40)]), "Mallets & Bells", "icy", "A high glockenspiel for sparkle on top of a mix.")
put(B2, pairs("Bell Tree", 3, [(3, "tail", 99, 7, "snap", 70), (5, "tail", 80, 11, "snap", 55), (8, "bell", 50, 13, "perc", 40)]), "Mallets & Bells", "shimmering", "A long chime cluster for transitions and endings.")
put(B2, pairs("Hand Bell", 3, [(1, "bell", 99, 5, "snap", 72), (3, "bell", 80, 7, "snap", 60)]), "Mallets & Bells", "round", "A mid-range handbell for hymn-like parts.")
put(B2, pairs("Temple Blk", 2, [(2, "perc", 99, 3, "perc", 80), (1, "pluck", 80, 4, "perc", 60)]), "Mallets & Bells", "hollow", "A hollow wood block for ticks and rhythm accents.")
put(B2, pairs("Crotales", 2, [(6, "tail", 99, 9, "snap", 66), (9, "bell", 70, 13, "snap", 50)]), "Mallets & Bells", "piercing", "Tiny, ringing cymbals for the top of a bell part.")
put(B2, pairs("Wind Chime", 2, [(5, "tail", 99, 11, "snap", 60), (8, "tail", 80, 14, "snap", 50), (10, "bell", 60, 3, "perc", 40)]), "Mallets & Bells", "airy", "A shower of high chimes for atmosphere.")
# Plucked
put(B2, pairs("Banjo", 7, [(1, "pluck", 99, 4, "snap", 92), (2, "perc", 70, 6, "perc", 80), (3, "pluck", 50, 9, "perc", 60)]), "Plucked", "twangy", "A bright banjo twang for folk rolls.")
put(B2, pairs("Sitar-ish", 6, [(1, "pluck", 99, 3, "snap", 92), (2, "tail", 70, 5, "snap", 80), (1, "pluck", 60, 7, "perc", 60)]), "Plucked", "buzzy", "A buzzing plucked string with a long, sour tail.")
put(B2, pairs("Mandolin", 4, [(1, "pluck", 99, 4, "snap", 70), ((1, 4), "pluck", 90, 4, "snap", 64)]), "Plucked", "shimmering", "A double-stringed mandolin for tremolo-style picking.")
put(B2, pairs("Pizzicato", 2, [(1, "pluck", 99, 1, "snap", 60), (2, "perc", 60, 3, "perc", 40)]), "Plucked", "short", "A dry pizzicato string for staccato parts.")
put(B2, pairs("Steel Gtr", 6, [(1, "long", 99, 3, "snap", 78), (2, "pluck", 70, 5, "perc", 66), (1, "pluck", 50, 2, "perc", 44)]), "Plucked", "ringing", "A steel-string guitar for strummed chords.")
put(B2, pairs("Lute", 3, [(1, "pluck", 99, 2, "snap", 56), (2, "pluck", 60, 5, "perc", 44)]), "Plucked", "gentle", "A gentle lute for old-fashioned arpeggios.")
put(B2, pairs("Pluck Pad", 3, [(1, "ep", 99, 1, "snap", 50), (2, "ep", 70, 2, "snap", 40), (1, "long", 70, 3, "snap", 36)]), "Plucked", "soft", "A soft plucked chord voice that rings out.")
put(B2, pairs("Zither", 5, [(2, "long", 99, 3, "snap", 66), (3, "pluck", 80, 5, "perc", 50)]), "Plucked", "metallic", "A metallic zither for sparse, ringing figures.")
# Bass
put(B2, voice("Fretless", 5, 4, [op(1, 0, 99, "sustain", 3), op(1, 0, 70, "pluck", 4), op(0, 0, 88, "sustain", 2), off(), off(), off()], trn=12), "Bass", "smooth", "A smooth, singing fretless bass line.")
put(B2, pairs("Rubbr Bass", 6, [(1, "pluck", 99, 1, "snap", 90), (0, "pluck", 80, 2, "snap", 70)], trn=12), "Bass", "bouncy", "A bouncy, rubbery synth bass for funk.")
put(B2, pairs("Pick Bass", 4, [(1, "pluck", 99, 3, "snap", 78), (1, "pluck", 80, 1, "perc", 60)], trn=12), "Bass", "picked", "A picked electric bass with a clear attack.")
put(B2, voice("Growl Bass", 22, 7, [op(1, 0, 99, "sustain", 3), op(1, 0, 90, "pluck", 3), op(2, 0, 80, "sustain", 3), op(1, 0, 70, "pluck", 3), off(), op(3, 0, 70, "snap", 4)], trn=12), "Bass", "snarling", "A growling modulated bass for dark riffs.")
put(B2, voice("Deep Sub", 1, 2, [op(1, 0, 99, "sustain", 2), op(1, 0, 40, "sustain", 2), off(), off(), off(), off()], trn=0), "Bass", "deep", "A clean, deep sine-like sub for weight.")
put(B2, pairs("Wood Bass", 3, [(1, "pluck", 99, 2, "snap", 64), (0, "long", 90, 1, "snap", 50)], trn=12), "Bass", "woody", "An upright-style wooden bass for walking lines.")
put(B2, pairs("Synth Bass", 7, [(1, "sustain", 99, 1, "pluck", 84), (1, "sustain", 90, 2, "pluck", 70)], trn=12), "Bass", "buzzy", "A fat, sustained synth bass for basslines.")
put(B2, pairs("Click Bass", 5, [(0, "pluck", 99, 2, "perc", 90), (1, "pluck", 80, 5, "perc", 80)], trn=12), "Bass", "clicky", "A short bass with a hard click for fast patterns.")

# ================= bank 3 =================
# Organ
put(B3, add("Church Org", 0, [(1, "organ", 99), (2, "organ", 80), (3, "organ", 70), (4, "organ", 60), (6, "organ", 44), (8, "organ", 36)], lfs=30, lpmd=2), "Organ", "full", "A full pipe organ for hymns and chorales.")
put(B3, add("Jazz Organ", 3, [(1, "organ", 99), (3, "organ", 90), (2, "organ", 80), (0, "organ", 90), (4, "organ", 50), (1, "perc", 60)], lfs=42, lfd=22, lpmd=3), "Organ", "swirling", "A drawbar-style organ with percussion for jazz comping.")
put(B3, add("Reed Organ", 4, [(1, "organ", 99), (3, "organ", 66), (5, "organ", 50), (7, "organ", 30), (1, "organ", 0), (1, "organ", 0)], lfs=28), "Organ", "nasal", "A nasal harmonium for folk and drone parts.")
put(B3, add("Pipe Flute", 1, [(1, "organ", 99), (2, "organ", 60), (4, "organ", 36), (1, "organ", 0), (1, "organ", 0), (1, "organ", 0)], lfs=34, lpmd=4), "Organ", "pure", "A soft flute stop for quiet, hollow melodies.")
put(B3, add("Rock Organ", 5, [(1, "organ", 99), (2, "organ", 90), (3, "organ", 90), (0, "organ", 80), (4, "organ", 70), (6, "organ", 60)], lfs=46, lfd=18, lpmd=2), "Organ", "gritty", "A driven rock organ for sustained chords.")
put(B3, add("Cinema Org", 2, [(1, "organ", 99), (2, "organ", 70), (0, "organ", 90), (3, "organ", 40), (5, "organ", 30), (1, "organ", 0)], lfs=36, lfd=30, lpmd=5), "Organ", "wobbly", "A wobbling cinema organ for silent-film tunes.")
# Strings and pads
put(B3, pairs("Slow Strng", 3, [(1, "swell", 99, 1, "swell", 44), (1, "swell", 95, 2, "swell", 40), (2, "swell", 70, 1, "swell", 30)], lfs=30, lpmd=10), "Strings & Pads", "slow", "A slow-bowed string section for long chords.")
put(B3, pairs("Warm Wash", 2, [(1, "pad", 99, 1, "pad", 36), (1, "pad", 96, 2, "pad", 30), (2, "pad", 60, 1, "pad", 26)], lfs=22, lpmd=8), "Strings & Pads", "warm", "A soft warm pad that sits behind a mix.")
put(B3, pairs("Bright Pad", 4, [(1, "pad", 99, 3, "pad", 58), (1, "pad", 92, 5, "pad", 50), (2, "pad", 70, 7, "pad", 40)], lfs=26, lpmd=6), "Strings & Pads", "bright", "A bright, airy pad for lifting a chorus.")
put(B3, voice("Vox Pad", 22, 3, [op(1, 0, 99, "swell", 1), op(1, 0, 56, "swell", 1), op(2, 0, 70, "swell", 1), op(3, 0, 50, "swell", 1), op(1, 0, 44, "swell", 1), op(2, 0, 40, "swell", 1)], lfs=28, lpmd=8), "Strings & Pads", "breathy", "A choir-like vowel pad for slow harmony.")
put(B3, pairs("Glass Str", 5, [(1, "swell", 99, 4, "swell", 36), (2, "swell", 80, 7, "swell", 30), (1, "swell", 70, 3, "swell", 26)], lfs=24, lpmd=5), "Strings & Pads", "glassy", "Cold, glassy strings for film-style pads.")
put(B3, pairs("Cello", 4, [(1, "brassm", 99, 1, "brass", 52), (1, "brassm", 90, 2, "brassm", 44)], trn=12, lfs=34, lpmd=10), "Strings & Pads", "dark", "A dark bowed cello for slow low lines.")
put(B3, pairs("Pizz Pad", 2, [(1, "ep", 99, 2, "snap", 40), (1, "pad", 80, 1, "pad", 30)], lfs=20), "Strings & Pads", "mixed", "A plucked attack that opens into a soft pad.")
put(B3, voice("Evolve", 19, 5, [op(1, 0, 99, "swell", 1), op(1, 0, 70, "swell", 1), op(2, 0, 60, "sweep", 1), op(1, 0, 90, "swell", 1, 6), op(3, 0, 74, "sweep", 1), op(1, 0, 60, "sweep", 1)], lfs=16, lpmd=18), "Strings & Pads", "moving", "A slowly moving pad that keeps shifting colour.")
# Brass and winds
put(B3, voice("Horn", 22, 5, [op(1, 0, 99, "brass", 2), op(1, 0, 60, "brassm", 3), op(1, 0, 92, "brass", 2, 9), op(1, 0, 70, "brass", 2), op(0, 0, 70, "brass", 2), op(1, 0, 70, "brassm", 3)], lfs=30, lpmd=6), "Brass & Winds", "mellow", "A round french-horn-like voice for harmony.")
put(B3, voice("Trumpet", 22, 7, [op(1, 0, 99, "brass", 2), op(1, 0, 80, "brassm", 3), op(1, 0, 92, "brass", 2), op(1, 0, 90, "brass", 2), op(2, 0, 70, "brass", 2), op(1, 0, 90, "brassm", 3)], lfs=32, lpmd=6), "Brass & Winds", "bright", "A bright, edgy trumpet for solos and stabs.")
put(B3, voice("Sax", 22, 6, [op(1, 0, 99, "brass", 2), op(1, 0, 66, "flute", 3), op(1, 0, 90, "brass", 2), op(2, 0, 70, "brassm", 3), off(), op(1, 0, 60, "brassm", 3)], lfs=36, lpmd=9), "Brass & Winds", "breathy", "A reedy saxophone for smoky lead lines.")
put(B3, pairs("Clarinet", 5, [(1, "flute", 99, 3, "flute", 52), (1, "flute", 80, 5, "flute", 40)], lfs=38, lpmd=6), "Brass & Winds", "woody", "A hollow, woody clarinet for the low register.")
put(B3, pairs("Oboe", 6, [(1, "flute", 99, 2, "flute", 70), (1, "flute", 80, 3, "flute", 60)], lfs=38, lpmd=8), "Brass & Winds", "nasal", "A nasal oboe for plaintive melodies.")
put(B3, pairs("Pan Flute", 5, [(2, "flute", 99, 1, "perc", 62), (3, "flute", 50, 2, "perc", 44)], lfs=40, lpmd=10), "Brass & Winds", "breathy", "A breathy pan flute with a soft chiff.")
# Leads
put(B3, voice("PWM Lead", 22, 7, [op(1, 0, 99, "lead", 2), op(1, 0, 70, "lead", 2), op(1, 0, 86, "lead", 2, 9), op(2, 0, 70, "lead", 2), op(1, 0, 70, "lead", 2), op(3, 0, 50, "lead", 2)], lfs=42, lpmd=8), "Leads", "wide", "A fat, wide lead for solos.")
put(B3, voice("Sqr Lead", 1, 5, [op(1, 0, 99, "lead", 2), op(1, 0, 60, "lead", 2), op(1, 0, 70, "lead", 2), op(3, 0, 76, "lead", 2), op(2, 0, 60, "lead", 2), op(1, 0, 60, "lead", 2)], lfs=40, lpmd=6), "Leads", "hollow", "A hollow, square-ish lead for chip-style lines.")
put(B3, pairs("Pluck Lead", 6, [(1, "pluck", 99, 3, "snap", 84), (1, "lead", 90, 1, "snap", 66)], lfs=40, lpmd=6), "Leads", "plucky", "A plucked lead for fast arpeggio lines.")
put(B3, pairs("Whistle", 1, [(2, "flute", 99, 1, "flute", 24), (2, "flute", 70, 3, "flute", 18)], lfs=40, lpmd=14), "Leads", "pure", "A pure whistling lead for simple tunes.")
put(B3, voice("Hollow Ld", 1, 3, [op(1, 0, 99, "lead", 2), op(2, 0, 50, "lead", 2), op(1, 0, 90, "lead", 2, 8), op(2, 0, 60, "lead", 2), op(1, 0, 70, "lead", 2), off()], lfs=40, lpmd=7), "Leads", "airy", "A breathy lead with an open, hollow centre.")
put(B3, voice("Screamer", 22, 7, [op(1, 0, 99, "lead", 2), op(1, 0, 90, "lead", 2), op(1, 0, 90, "lead", 2), op(2, 0, 90, "lead", 2), op(1, 0, 90, "lead", 2), op(3, 0, 80, "lead", 2)], lfs=44, lpmd=12), "Leads", "aggressive", "A harsh, screaming lead for loud solos.")
# Percussion
put(B3, pairs("Tom", 5, [(0, "perc", 99, 1, "perc", 80), (1, "perc", 70, 2, "perc", 60)], trn=12), "Percussion", "boomy", "A pitched tom for fills.")
put(B3, pairs("Conga", 3, [(1, "perc", 99, 3, "perc", 70), (2, "perc", 70, 4, "perc", 54)]), "Percussion", "dry", "A tight conga for hand-drum patterns.")
put(B3, pairs("Wood Drum", 4, [(1, "perc", 99, 2, "perc", 76), (3, "perc", 60, 5, "perc", 50)]), "Percussion", "woody", "A wooden drum for rhythmic fills.")
put(B3, voice("FM Kick", 5, 7, [op(0, 0, 99, "perc", 3), op(0, 0, 99, "perc", 4), off(), off(), off(), off()], trn=0), "Percussion", "punchy", "A low FM kick for beats.")
put(B3, voice("Metal Hit", 22, 7, [op(1, 0, 99, "perc", 3), op(3, 50, 90, "perc", 4), op(2, 0, 90, "perc", 3), op(5, 50, 90, "perc", 3), op(7, 0, 80, "perc", 3), op(9, 0, 80, "perc", 3)]), "Percussion", "metallic", "A noisy metallic hit for hats and clangs.")
put(B3, pairs("Rim Click", 3, [(3, "perc", 99, 8, "perc", 90), (5, "perc", 70, 12, "perc", 70)]), "Percussion", "clicky", "A sharp rim click for accents.")


def write_bank(entries, folder, fname):
    data = b"".join(m.pack(v) for v, *_ in entries)
    assert len(data) == 4096, len(entries)
    chk = (-sum(data)) & 0x7F
    syx = bytes([0xF0, 0x43, 0x00, 0x09, 0x20, 0x00]) + data + bytes([chk, 0xF7])
    for rel in (f"dx7_presets/{folder}/{fname}", f"site/assets/dx7/{fname}"):
        p = os.path.join(m.root, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        open(p, "wb").write(syx)


assert len(B2) == 32 and len(B3) == 32, (len(B2), len(B3))
write_bank(B2, "Factory ROVE Voices 2", "ROVEFAC2.SYX")
write_bank(B3, "Factory ROVE Voices 3", "ROVEFAC3.SYX")

# ---- every factory voice is its own: no two differ in fewer than 3 of their 118 voice bytes ----
_all = [m.pack(v)[:118] for v in m.V] + [m.pack(v)[:118] for v, *_ in B2 + B3]
for _i in range(32, len(_all)):  # the 32 in make_dx7_bank.py shipped earlier and are left as they are
    for _j in range(_i):
        _d = sum(a != b for a, b in zip(_all[_i], _all[_j]))
        assert _d >= 3, (_i, _j, _d)

# ---- the sheet list ----
CATS = {
    "Factory ROVE Voices": [
        ("Keys", "ROVE EP 1 Tine Bell Dream EP Wurly Soft Piano Clav"),
        ("Mallets & Bells", "Marimba Vibes Tubular Glass Bell Kalimba Music Box Steel Drum Gong"),
        ("Plucked", "Harp Koto Nylon Gtr"),
        ("Bass", "Pluck Bass Sub Bass FM Bass Slap Bass"),
        ("Organ", "Organ 842 Perc Organ"),
        ("Strings & Pads", "Strings Warm Pad Glass Pad Choir Moon Sweep"),
        ("Brass & Winds", "Brass Flute"),
        ("Leads", "Saw Lead Sync Lead"),
    ]
}
names1 = [v["name"] for v in m.V]
ch1 = {
    "ROVE EP 1": ("Keys", "classic", "The house electric piano: warm body with a soft tine."),
    "Tine Bell": ("Keys", "glassy", "A bell-like tine piano for sparse, ringing chords."),
    "Dream EP": ("Keys", "dreamy", "A slow, chorused electric piano for ballads."),
    "Wurly": ("Keys", "reedy", "A reedy Wurlitzer-style piano for pop and soul."),
    "Soft Piano": ("Keys", "soft", "A soft FM piano for quiet, intimate playing."),
    "Clav": ("Keys", "funky", "A snappy clavinet for funk riffs."),
    "Marimba": ("Mallets & Bells", "woody", "A warm marimba for melodic patterns."),
    "Vibes": ("Mallets & Bells", "shimmering", "A vibraphone with a slow tremolo for jazz chords."),
    "Tubular": ("Mallets & Bells", "ringing", "Long tubular bells for big, dramatic moments."),
    "Glass Bell": ("Mallets & Bells", "icy", "A clear glass bell for high, sparkling lines."),
    "Kalimba": ("Mallets & Bells", "plinky", "A kalimba thumb piano for simple, bright figures."),
    "Music Box": ("Mallets & Bells", "delicate", "A tiny music box for lullaby tunes."),
    "Steel Drum": ("Mallets & Bells", "tropical", "A steel pan for island-style melodies."),
    "Gong": ("Mallets & Bells", "huge", "A deep gong for swells and endings."),
    "Harp": ("Plucked", "flowing", "A harp for glissandi and broken chords."),
    "Koto": ("Plucked", "sharp", "A koto-style pluck for sparse melodic lines."),
    "Nylon Gtr": ("Plucked", "soft", "A nylon-string guitar for gentle picking."),
    "Pluck Bass": ("Bass", "tight", "A tight plucked FM bass for pop and electronic lines."),
    "Sub Bass": ("Bass", "deep", "A smooth sub bass to sit under a mix."),
    "FM Bass": ("Bass", "growling", "A gritty FM bass with bite."),
    "Slap Bass": ("Bass", "slappy", "A snappy slap bass for funk."),
    "Organ 842": ("Organ", "full", "A simple drawbar organ with vibrato."),
    "Perc Organ": ("Organ", "percussive", "A percussive organ for fast comping."),
    "Strings": ("Strings & Pads", "lush", "A soft string section for chords."),
    "Warm Pad": ("Strings & Pads", "warm", "A warm pad for background harmony."),
    "Glass Pad": ("Strings & Pads", "glassy", "A cool, glassy pad for atmosphere."),
    "Choir": ("Strings & Pads", "vocal", "A choir-style pad for slow chords."),
    "Moon Sweep": ("Strings & Pads", "sweeping", "A slow sweep for transitions."),
    "Brass": ("Brass & Winds", "bold", "A full brass section for stabs and fanfares."),
    "Flute": ("Brass & Winds", "breathy", "A breathy flute for light melodies."),
    "Saw Lead": ("Leads", "buzzy", "A buzzy saw-style lead for solos."),
    "Sync Lead": ("Leads", "tearing", "A sync-style lead for cutting lines."),
}
assert set(ch1) == set(names1), set(names1) ^ set(ch1)
out = [dict(name=n, bank="Factory ROVE Voices", voice=i, category=ch1[n][0], character=ch1[n][1], purpose=ch1[n][2]) for i, n in enumerate(names1)]
for bank, entries in (("Factory ROVE Voices 2", B2), ("Factory ROVE Voices 3", B3)):
    for i, (v, cat, char, purpose) in enumerate(entries):
        out.append(dict(name=v["name"], bank=bank, voice=i, category=cat, character=char, purpose=purpose))
cats = []
for e in out:
    if e["category"] not in cats:
        cats.append(e["category"])
json.dump(dict(app="dexed", categories=cats, presets=out), open(os.path.join(m.root, "assets/presets/dexed.json"), "w"), indent=1)
print(len(out), "factory voices;", ", ".join(cats))
