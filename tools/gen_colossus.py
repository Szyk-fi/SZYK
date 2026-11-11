#!/usr/bin/env python3
"""Generates assets/presets/colossus.json (the factory bank) and assets/colossus/voices.json (the eight front-panel
voice keys).  Run from the repo root:  python3 tools/gen_colossus.py

Every sound is described in plain units (Hz, seconds, percent) and turned into the 0..1 positions the app stores,
with the same mappings as src/apps/colossus/params.rs.  The master level of each preset is then trimmed by
`cargo test --release --bin portamax-sim calibrate_colossus -- --ignored`, which renders each preset and sets the Master
position so the held chord peaks near 0.5.  Settings only; nothing here was heard by ear.
"""
import json, math, os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def lg(v, lo, hi):
    v = max(lo, min(hi, v))
    return math.log(v / lo) / math.log(hi / lo)


def lin(v, lo, hi):
    return (max(lo, min(hi, v)) - lo) / (hi - lo)


def hold(v, lo, hi):
    if v is None or v == "hold":
        return 1.0
    return 0.985 * lg(v, lo, hi)


FEET = {16: 0.0, 8: 1 / 3, 4: 2 / 3, 2: 1.0}

# short key -> (label, converter)
LAYER = {
    "lvl": ("Level", lambda v: v),
    "pan": ("Pan", lambda v: (v + 1) / 2),
    "feet": ("Feet", lambda v: FEET[v]),
    "fine": ("Fine", lambda v: lin(v, -50, 50)),
    "saw": ("Saw", lambda v: v),
    "pulse": ("Pulse", lambda v: v),
    "width": ("Width", lambda v: lin(v, 50, 95)),
    "pwm": ("PWM", lambda v: v),
    "sub": ("Sub", lambda v: v),
    "noise": ("Noise", lambda v: v),
    "ring": ("Ring", lambda v: v),
    "rpitch": ("Ring Pitch", lambda v: lg(v, 0.25, 8)),
    "ratk": ("Ring Attack", lambda v: lg(v, 0.002, 4)),
    "rdec": ("Ring Decay", lambda v: hold(v, 0.05, 8)),
    "hpf": ("HPF Cutoff", lambda v: lg(v, 20, 8000)),
    "hres": ("HPF Res", lambda v: v),
    "lpf": ("LPF Cutoff", lambda v: lg(v, 80, 18000)),
    "lres": ("LPF Res", lambda v: v),
    "key": ("Key Track", lambda v: v),
    "fil": ("VCF Init Lvl", lambda v: v),
    "fal": ("VCF Atk Lvl", lambda v: v),
    "fa": ("VCF Attack", lambda v: lg(v, 0.002, 8)),
    "fd": ("VCF Decay", lambda v: lg(v, 0.01, 10)),
    "fr": ("VCF Release", lambda v: lg(v, 0.01, 12)),
    "ail": ("VCA Init Lvl", lambda v: v),
    "aal": ("VCA Atk Lvl", lambda v: v),
    "aa": ("VCA Attack", lambda v: lg(v, 0.002, 8)),
    "ad": ("VCA Decay", lambda v: lg(v, 0.01, 10)),
    "as": ("VCA Sustain", lambda v: v),
    "ar": ("VCA Release", lambda v: lg(v, 0.01, 12)),
    "sine": ("Sine", lambda v: v),
    "lrate": ("LFO Rate", lambda v: lg(v, 0.1, 12)),
    "ldel": ("LFO Delay", lambda v: lin(v, 0, 3)),
    "lpit": ("LFO Pitch", lambda v: v),
    "lfil": ("LFO Filter", lambda v: v),
    "vlev": ("Vel Level", lambda v: v),
    "vbri": ("Vel Bright", lambda v: v),
    "tlev": ("AT Level", lambda v: v),
    "tbri": ("AT Bright", lambda v: v),
    "tpit": ("AT Pitch", lambda v: v),
}
GLOBAL = {
    "master": ("Master", lambda v: v),
    "mix": ("Layer Mix", lambda v: (v + 1) / 2),
    "mode": ("Layer Mode", lambda v: {"layer": 0.0, "split": 1.0}[v]),
    "split": ("Split Point", lambda v: (v - 36) / 48),
    "brill": ("Brilliance", lambda v: (v + 1) / 2),
    "res": ("Resonance", lambda v: v),
    "bend": ("Bend Range", lambda v: lin(v, 0, 12)),
    "rmode": ("Ribbon Mode", lambda v: {"pitch": 0.0, "filter": 0.5, "both": 1.0}[v]),
    "span": ("Ribbon Span", lambda v: lin(v, 2, 48)),
    "glide": ("Ribbon Glide", lambda v: lg(v, 0.004, 1.5)),
    "cmix": ("Chorus Mix", lambda v: v),
    "crate": ("Chorus Rate", lambda v: lg(v, 0.2, 6)),
    "cdepth": ("Chorus Depth", lambda v: v),
    "drift": ("Drift", lambda v: v),
    "octave": ("Octave", lambda v: (v + 2) / 4),
}


def layer_values(kw, prefix=True, q=0):
    out = {}
    for k, v in kw.items():
        label, conv = LAYER[k]
        out[(("I " if q == 0 else "II ") if prefix else "") + label] = round(conv(v), 6)
    return out


def global_values(kw):
    return {GLOBAL[k][0]: round(GLOBAL[k][1](v), 6) for k, v in kw.items()}


# ------------------------------------------------------------------ the layer families (plain units)
def merge(d, kw):
    d = dict(d)
    d.update(kw)
    return d


def base(**kw):
    d = dict(feet=8, saw=0.8, pulse=0.0, lpf=3000, lres=0.12, key=0.5, hpf=20, fil=0.0, fal=0.0, fa=0.1, fd=0.5, fr=0.3,
             ail=0.0, aal=1.0, aa=0.02, ad=0.4, **{"as": 0.8}, ar=0.3, vlev=0.5, vbri=0.3, tlev=0.0, tbri=0.3)
    d.update(kw)
    return d


def brass(lpf=1800, fal=0.5, fa=0.05, fd=0.4, aa=0.03, ar=0.25, lres=0.14, **kw):
    return base(**merge(dict(saw=0.85, lpf=lpf, lres=lres, key=0.6, fil=0.12, fal=fal, fa=fa, fd=fd, fr=0.3, aa=aa, ad=0.3, ar=ar, vbri=0.4, tbri=0.45, tlev=0.15), kw))


def strings(lpf=4200, aa=0.45, ar=0.9, rate=0.55, **kw):
    return base(**merge(dict(saw=0.75, pulse=0.35, width=58, pwm=0.5, lpf=lpf, lres=0.08, key=0.55, hpf=180, fal=0.15, fa=0.5, fd=1.4, fr=1.0, aa=aa, ad=1.0, ar=ar, lrate=rate, lpit=0.05, ldel=0.5, vlev=0.3, vbri=0.2, tbri=0.35), kw))


def pad(lpf=2400, aa=1.2, ar=1.8, **kw):
    return base(**merge(dict(saw=0.55, pulse=0.5, width=60, pwm=0.6, lpf=lpf, lres=0.12, key=0.45, hpf=90, fal=0.25, fa=1.5, fd=3.0, fr=2.0, aa=aa, ad=2.0, ar=ar, lrate=0.3, lfil=0.08, vlev=0.2, vbri=0.15, tbri=0.3), kw))


def lead(lpf=3800, ar=0.3, **kw):
    return base(**merge(dict(saw=0.8, pulse=0.2, width=70, lpf=lpf, lres=0.25, key=0.7, hpf=120, fal=0.3, fa=0.02, fd=0.5, fr=0.3, aa=0.01, ad=0.4, ar=ar, lrate=5.2, ldel=0.4, lpit=0.12, vlev=0.4, vbri=0.4, tbri=0.5, tpit=0.1), kw))


def bass(lpf=700, fal=0.5, fd=0.25, ar=0.15, **kw):
    return base(**merge(dict(feet=16, saw=0.7, pulse=0.35, width=62, sub=0.3, lpf=lpf, lres=0.28, key=0.4, fil=0.05, fal=fal, fa=0.004, fd=fd, fr=0.2, aa=0.004, ad=0.3, ar=ar, vlev=0.55, vbri=0.4, tbri=0.25), kw))


def keys(lpf=3200, ad=1.4, **kw):
    return base(**merge(dict(saw=0.5, pulse=0.55, width=66, pwm=0.0, lpf=lpf, lres=0.1, key=0.8, hpf=60, fal=0.35, fa=0.003, fd=0.6, fr=0.25, aa=0.003, ad=ad, **{"as": 0.0}, ar=0.35, vlev=0.7, vbri=0.5, tbri=0.3), kw))


def organ(**kw):
    return base(**merge(dict(saw=0.0, pulse=0.0, sine=0.9, lpf=9000, lres=0.05, key=0.9, hpf=40, aa=0.006, ad=0.1, ar=0.08, vlev=0.0, vbri=0.0), kw))


def fx(**kw):
    return base(**kw)


# ------------------------------------------------------------------ the factory bank
P = []  # (name, category, character, purpose, layers {0: dict, 1: dict}, globals)


def add(name, cat, character, purpose, I, II=None, **g):
    P.append((name, cat, character, purpose, {0: I, 1: II}, g))


def C(**k):
    return merge(dict(cmix=0.35, cdepth=0.5), k)


# --- Brass
add("Stab Brass", "Brass", "punchy", "A two-layer section stab: a fast filter bite on every note, for chords and hits.", brass(1700, 0.55, 0.03, 0.35), brass(1700, 0.55, 0.03, 0.35, fine=8), **C())
add("Swell Brass", "Brass", "swelling", "Brass that blooms over a third of a second, for held chords under a melody.", brass(1500, 0.55, 0.28, 0.6, aa=0.2), brass(1500, 0.55, 0.3, 0.6, aa=0.22, fine=7), **C())
add("Soft Horn", "Brass", "mellow", "A rounded horn with a gentle filter swell and little bite; sits behind other sounds.", brass(950, 0.3, 0.14, 0.7, aa=0.09, ar=0.35, lres=0.05), brass(1100, 0.25, 0.14, 0.7, aa=0.1, feet=8, saw=0.5, pulse=0.4, fine=-6), **C(cmix=0.25))
add("Bright Section", "Brass", "bright", "A bright, buzzy section brass for fanfare chords with the filter wide open.", brass(3200, 0.45, 0.02, 0.3, lres=0.2), brass(3000, 0.45, 0.02, 0.3, fine=9), brill=0.15, **C())
add("Fanfare", "Brass", "bold", "Big octave-doubled brass: one layer at eight feet, one at four, for ceremonial lines.", brass(2100, 0.6, 0.04, 0.5), brass(2400, 0.5, 0.04, 0.5, feet=4, lvl=0.6), **C(cmix=0.4))
add("Muted Horn", "Brass", "muted", "A cupped, nasal brass with a narrow resonant band, for a muted trumpet colour.", brass(1250, 0.35, 0.05, 0.3, lres=0.55, hpf=240), None, **C(cmix=0.2))
add("Low Brass", "Brass", "heavy", "A sixteen-foot brass floor with a slow bloom, for tubas and trombones under a section.", brass(800, 0.4, 0.09, 0.7, feet=16, aa=0.07, ar=0.3), brass(1000, 0.35, 0.09, 0.7, feet=8, lvl=0.5), **C(cmix=0.3))
add("Ribbon Horn", "Brass", "expressive", "Brass played with the ribbon: slide a finger along the strip to bend and swoop the pitch.", brass(1800, 0.5, 0.06, 0.45, aa=0.05), brass(1800, 0.5, 0.06, 0.45, aa=0.05, fine=6), rmode="pitch", span=14, glide=0.18, **C())
add("Pressure Brass", "Brass", "responsive", "A section that opens up as you lean on each key: key pressure drives brightness and swell.", brass(1200, 0.35, 0.06, 0.5, tbri=0.9, tlev=0.4), brass(1200, 0.35, 0.06, 0.5, tbri=0.9, tlev=0.4, fine=7), brill=-0.1, **C())
add("Ring Brass", "Brass", "metallic", "Brass with a ring-modulated edge that decays away after the attack, like a struck bell in the horn.", brass(2000, 0.5, 0.03, 0.35, ring=0.4, rpitch=2.5, ratk=0.01, rdec=0.5), brass(2000, 0.5, 0.03, 0.35, fine=8), **C())
add("Polysynth Blat", "Brass", "buzzy", "The classic synth-brass blat: a fast, tall filter envelope and a touch of pulse width movement.", brass(1100, 0.75, 0.02, 0.25, lres=0.2, pulse=0.35, width=60, pwm=0.4, lrate=0.9), brass(1100, 0.75, 0.02, 0.25, fine=-7, pulse=0.0), **C())
add("Tight Horns", "Brass", "short", "Short, clipped horn hits with a quick release, for rhythmic stabs.", brass(2300, 0.45, 0.015, 0.18, ar=0.09, ad=0.2), brass(2300, 0.45, 0.015, 0.18, ar=0.09, fine=6), **C(cmix=0.25))

# --- Strings
add("String Ensemble", "Strings", "lush", "A wide, swirling string section: two detuned layers and the ensemble at depth.", strings(), strings(fine=9, rate=0.7), **C(cmix=0.6, cdepth=0.7))
add("Slow Strings", "Strings", "slow", "Strings that bow in over most of a second and linger on release.", strings(3600, 0.85, 1.6, 0.4), strings(3600, 0.9, 1.7, 0.45, fine=-8), **C(cmix=0.55, cdepth=0.7))
add("Chamber Strings", "Strings", "intimate", "A small, warm string group: less chorus, a darker filter and a moderate bow.", strings(2800, 0.3, 0.6, 0.45, saw=0.6), strings(3000, 0.32, 0.6, 0.5, pulse=0.2, feet=8, fine=-5, lvl=0.6), **C(cmix=0.3, cdepth=0.4))
add("Bright Strings", "Strings", "bright", "A shimmering, high-gloss string pad with the filter wide and the ensemble up.", strings(7500, 0.4, 0.9, 0.7, saw=0.85), strings(7500, 0.45, 0.9, 0.8, feet=4, lvl=0.35, fine=6), brill=0.2, **C(cmix=0.65, cdepth=0.75))
add("Octave Strings", "Strings", "wide", "Strings doubled an octave apart for a broad, orchestral spread.", strings(4000, 0.5, 1.0), strings(4600, 0.55, 1.0, feet=16, lvl=0.7, fine=-4), **C(cmix=0.5, cdepth=0.65))
add("Pizzicato", "Strings", "plucked", "Plucked strings: a very short envelope with a bright tick at the start.", strings(3800, 0.003, 0.12, 0.2, **{"as": 0.0}, ad=0.16, fal=0.5, fa=0.003, fd=0.12), strings(3800, 0.003, 0.12, 0.2, **{"as": 0.0}, ad=0.16, fal=0.5, fa=0.003, fd=0.12, fine=8), **C(cmix=0.3))
add("Pressure Strings", "Strings", "expressive", "Strings that swell with key pressure, so the harder you press the brighter and louder they get.", strings(2000, 0.45, 0.9, tbri=0.95, tlev=0.5), strings(2000, 0.45, 0.9, tbri=0.95, tlev=0.5, fine=8), **C(cmix=0.55, cdepth=0.7))
add("Vibrato Strings", "Strings", "singing", "A solo-section string with a slow-delayed vibrato that fades in after the note starts.", strings(3300, 0.35, 0.7, 5.4, lpit=0.25, ldel=0.9), strings(3300, 0.38, 0.7, 5.8, lpit=0.22, ldel=1.0, fine=7), **C(cmix=0.4))
add("Ribbon Strings", "Strings", "gliding", "Strings with a long ribbon glide: the strip slurs the whole section like a sliding fingerboard.", strings(3400, 0.4, 0.8), strings(3400, 0.4, 0.8, fine=8), rmode="pitch", span=12, glide=0.5, **C(cmix=0.55, cdepth=0.7))
add("Dark Strings", "Strings", "dark", "A dark, hushed string bed with the top rolled off, for slow film-style chords.", strings(1500, 0.7, 1.4), strings(1500, 0.75, 1.5, feet=16, lvl=0.5), brill=-0.3, **C(cmix=0.5, cdepth=0.6))

# --- Pads
add("Warm Pad", "Pads", "warm", "A broad, slowly opening pad with two detuned layers and a gentle filter bloom.", pad(), pad(2200, fine=10, feet=8), **C(cmix=0.55, cdepth=0.65))
add("Glass Pad", "Pads", "glassy", "A bright, hollow pad built on pulse waves with a high ring-modulated sheen.", pad(5200, 1.0, 1.6, saw=0.1, pulse=0.8, ring=0.18, rpitch=4, ratk=0.8, rdec="hold"), pad(5200, 1.1, 1.7, saw=0.1, pulse=0.7, feet=4, lvl=0.4, fine=6), brill=0.15, **C(cmix=0.6, cdepth=0.7))
add("Slow Sweep Pad", "Pads", "sweeping", "A pad whose filter slowly climbs over several seconds while the notes are held.", pad(900, 2.0, 2.4, fal=0.55, fa=4.0, fd=6.0, lres=0.28), pad(900, 2.1, 2.5, fal=0.5, fa=4.2, fd=6.0, lres=0.25, fine=-9), **C(cmix=0.5, cdepth=0.6))
add("Air Pad", "Pads", "airy", "A light, breathy pad with a little filtered noise on top and a long release.", pad(3800, 1.1, 2.2, noise=0.1, hpf=300, saw=0.45), pad(3800, 1.2, 2.3, feet=4, lvl=0.45, hpf=400), **C(cmix=0.6, cdepth=0.7))
add("Deep Pad", "Pads", "deep", "A dark sixteen-foot pad with a slow attack, for low, wide beds.", pad(700, 1.3, 2.0, feet=16, hpf=40, fal=0.3), pad(900, 1.4, 2.0, feet=8, lvl=0.55), **C(cmix=0.45, cdepth=0.55))
add("Choir Pad", "Pads", "vocal", "A vowel-like pad: pulse waves at a narrow width through a resonant, moving low-pass.", pad(1300, 0.8, 1.5, saw=0.15, pulse=0.8, width=72, lres=0.4, lfil=0.18, lrate=0.4), pad(1700, 0.9, 1.5, saw=0.15, pulse=0.7, width=64, lres=0.35, fine=8), **C(cmix=0.5, cdepth=0.6))
add("Moving Pad", "Pads", "animated", "A pad with a slow pulse-width sweep and filter wobble that never quite repeats.", pad(2600, 1.0, 1.6, pwm=0.9, lrate=0.18, lfil=0.2, lpit=0.04, ldel=0.8), pad(2600, 1.1, 1.6, pwm=0.9, lrate=0.23, lfil=0.2, fine=-8), **C(cmix=0.55, cdepth=0.7))
add("Evolving Pad", "Pads", "evolving", "Two layers on different slow LFO rates, so the pad's colour drifts against itself.", pad(2000, 1.5, 2.5, lrate=0.11, lfil=0.3), pad(2400, 1.6, 2.6, lrate=0.17, lfil=0.3, fine=11), drift=0.7, **C(cmix=0.55, cdepth=0.75))
add("Soft Wash", "Pads", "soft", "A very soft, slow wash with the highs rolled away; chords melt into each other.", pad(1100, 2.4, 3.0, saw=0.4), pad(1100, 2.5, 3.0, fine=7), brill=-0.3, **C(cmix=0.65, cdepth=0.8))
add("Pressure Pad", "Pads", "playable", "A pad you play with key pressure: lean in and the colour brightens and the sound rises.", pad(1500, 0.7, 1.4, tbri=1.0, tlev=0.5), pad(1500, 0.8, 1.4, tbri=1.0, tlev=0.5, fine=-8), **C(cmix=0.55, cdepth=0.65))

# --- Leads
add("Solo Lead", "Leads", "singing", "A focused solo lead with delayed vibrato and a little resonance in the filter.", lead(), None, **C(cmix=0.2))
add("Ribbon Lead", "Leads", "swooping", "A lead made for the ribbon: slide to bend over two octaves with a short glide.", lead(3400), lead(3400, fine=5, lvl=0.5), rmode="pitch", span=24, glide=0.09, **C(cmix=0.2))
add("Square Lead", "Leads", "hollow", "A hollow pulse lead with the width swept slowly, nasal and clear.", lead(2800, saw=0.0, pulse=0.9, width=55, pwm=0.5, lrate=1.3), None, **C(cmix=0.15))
add("Sync Cry", "Leads", "edgy", "A bright, edgy lead that the ring modulator turns metallic with a held ring tone.", lead(5200, ring=0.35, rpitch=1.5, ratk=0.05, rdec="hold", lres=0.35), None, **C(cmix=0.1), brill=0.1)
add("Pressure Lead", "Leads", "expressive", "A lead that bends sharp and brightens when you press into the key.", lead(2300, tbri=0.9, tpit=0.35, tlev=0.2), None, **C(cmix=0.2))
add("Octave Lead", "Leads", "big", "A lead doubled an octave up for thickness and cut.", lead(3600), lead(3800, feet=4, lvl=0.55, fine=-6), **C(cmix=0.25))
add("Slow Lead", "Leads", "soft", "A smooth, slow-attack lead like a bowed line, for legato playing.", lead(2600, aa=0.12, fa=0.15), None, **C(cmix=0.3))
add("Whistle", "Leads", "pure", "A near-sine whistling lead with a touch of breath and a deep, late vibrato.", base(feet=4, saw=0.0, sine=0.95, lpf=7000, noise=0.03, key=0.9, lpit=0.2, lrate=5.0, ldel=1.0, aa=0.06, ar=0.25, vlev=0.4), None, **C(cmix=0.15))
add("Zap Lead", "Leads", "zappy", "A resonant lead with a fast downward filter zap on every note.", lead(1500, lres=0.55, fal=0.8, fa=0.002, fd=0.12), None, **C(cmix=0.1))

# --- Bass
add("Fat Bass", "Bass", "fat", "A thick two-oscillator bass with a snappy filter envelope for any style.", bass(), None, **C(cmix=0.0), octave=-1)
add("Sub Bass", "Bass", "deep", "A clean, round sub: a sine and square at sixteen feet with almost no filter movement.", base(feet=16, saw=0.0, pulse=0.3, width=50, sub=0.4, sine=0.8, lpf=500, lres=0.05, key=0.2, aa=0.01, ad=0.2, ar=0.2, vlev=0.4), None, **C(cmix=0.0), octave=-1)
add("Pluck Bass", "Bass", "plucky", "A short, sharp bass pluck with a quick filter decay, for patterns.", bass(1100, 0.7, 0.12, 0.1, **{"as": 0.0}, ad=0.28), None, **C(cmix=0.0), octave=-1)
add("Resonant Bass", "Bass", "squelchy", "A bass with high resonance and a medium filter envelope for a vocal, squelching tone.", bass(450, 0.6, 0.3, lres=0.7), None, **C(cmix=0.0), octave=-1)
add("Brass Bass", "Bass", "brassy", "A bass with a slow brassy bloom, for synth-brass lines in the low register.", bass(900, 0.45, 0.4, saw=0.9, pulse=0.0, sub=0.0, fa=0.05, aa=0.02), bass(1200, 0.4, 0.4, feet=8, lvl=0.35, saw=0.8, pulse=0.0), **C(cmix=0.15), octave=-1)
add("Rubber Bass", "Bass", "elastic", "A bouncy, elastic bass: sine plus square with a pitch-pull from key pressure.", base(feet=16, saw=0.0, pulse=0.6, width=52, sub=0.3, sine=0.6, lpf=900, lres=0.3, fal=0.45, fa=0.004, fd=0.2, aa=0.004, ad=0.3, ar=0.14, tpit=0.25, tlev=0.2), None, **C(cmix=0.0), octave=-1)
add("Growl Bass", "Bass", "growling", "A snarling low sound with a ring-modulated rasp and a fast filter fall.", bass(1500, 0.9, 0.08, ring=0.8, rpitch=0.37, ratk=0.01, rdec="hold", lres=0.5, saw=0.9, pulse=0.0, sub=0.0), None, **C(cmix=0.0), octave=-1)
add("Round Bass", "Bass", "round", "A rounded, mellow bass with the filter low and the highs gone, for warm grooves.", bass(450, 0.3, 0.35, lres=0.15, saw=0.5, pulse=0.0, sub=0.5), None, **C(cmix=0.0), octave=-1)
add("Octave Bass", "Bass", "driving", "A driving bass with an octave on top, for riffs that need to cut through.", bass(1000, 0.55, 0.25), bass(1400, 0.5, 0.25, feet=8, lvl=0.45, sub=0.0), **C(cmix=0.1), octave=-1)

# --- Keys
add("Studio Piano", "Keys", "struck", "A struck-string keyboard: a bright attack that decays to a soft body, no sustain.", keys(), keys(3600, 1.0, saw=0.2, pulse=0.8, feet=4, lvl=0.4), **C(cmix=0.2))
add("Electric Keys", "Keys", "bell-like", "An electric-piano tone: a soft pulse body with a bell-ring attack.", keys(2400, 1.8, pulse=0.8, saw=0.1, width=56, ring=0.18, rpitch=5, ratk=0.003, rdec=0.18), None, **C(cmix=0.35))
add("Clav", "Keys", "plucked", "A plucky, funky clav-style keyboard: bright pulse waves with a fast decay and a high filter.", keys(5200, 0.35, saw=0.2, pulse=0.9, width=58, fal=0.5, fd=0.1, ar=0.08), None, **C(cmix=0.0), brill=0.2)
add("Harpsichord", "Keys", "brittle", "A bright, brittle plucked tone with a very quick filter fall and no sustain.", keys(7000, 0.55, saw=0.9, pulse=0.0, fal=0.2, fd=0.3, ar=0.12, hpf=300), keys(7000, 0.55, saw=0.9, pulse=0.0, feet=4, lvl=0.5, fal=0.2, fd=0.3, ar=0.12, hpf=500), **C(cmix=0.15))
add("Soft Keys", "Keys", "mellow", "A mellow, rounded electric-piano with a soft touch and a longer decay.", keys(1800, 2.4, pulse=0.9, saw=0.0, width=52, vbri=0.7), None, **C(cmix=0.4), brill=-0.2)
add("Music Box", "Keys", "tinkling", "A high, tinkling music-box: four-foot sine with a ring-modulated chime.", base(feet=2, saw=0.0, sine=0.9, pulse=0.2, width=50, lpf=9000, ring=0.3, rpitch=3.5, ratk=0.003, rdec=0.35, aa=0.003, ad=1.4, **{"as": 0.0}, ar=0.5, vlev=0.7), None, **C(cmix=0.35))
add("Vibe", "Keys", "shimmering", "A mallet-like vibe with a slow tremolo-style filter pulse and a long ring.", keys(3000, 2.6, saw=0.0, pulse=0.2, sine=0.9, lfil=0.3, lrate=4.5, fal=0.2), None, **C(cmix=0.5), octave=0)
add("Barking Keys", "Keys", "barky", "A bitey electric piano that barks when played hard: velocity opens the filter a lot.", keys(1400, 1.5, pulse=0.8, saw=0.2, width=60, vbri=1.0, vlev=0.8), None, **C(cmix=0.25))
add("Stab Keys", "Keys", "staccato", "Short staccato chord stabs: percussive, with the sustain removed and a tight release.", keys(2600, 0.28, ar=0.1, fal=0.6, fd=0.14), keys(2600, 0.28, ar=0.1, fal=0.6, fd=0.14, fine=7), **C(cmix=0.3))
add("Pressure Keys", "Keys", "touch", "Electric keys with a long decay where aftertouch holds the note up and brightens it.", keys(1700, 2.0, tlev=0.9, tbri=0.9, **{"as": 0.15}), None, **C(cmix=0.35))

# --- Organ
add("Full Organ", "Organ", "full", "A full drawbar-style organ: sixteen, eight and four feet of sine and saw, no envelope.", organ(feet=16, sine=0.8, saw=0.0, lvl=0.6), organ(feet=8, sine=0.7, saw=0.3, lvl=0.8), **C(cmix=0.35))
add("Jazz Organ", "Organ", "percussive", "A jazz organ with a bright percussive click on top and a clean sustain.", organ(feet=8, sine=0.8, saw=0.2, lvl=0.8, fal=0.2, fd=0.06), organ(feet=2, sine=0.7, lvl=0.35, ad=0.08, **{"as": 0.0}), **C(cmix=0.4))
add("Church Organ", "Organ", "pipey", "A big pipe-like organ with sixteen-foot weight and a soft, breathy start.", organ(feet=16, sine=0.6, pulse=0.4, width=50, aa=0.04, lvl=0.7, noise=0.04), organ(feet=4, sine=0.5, pulse=0.3, width=50, aa=0.05, lvl=0.6), **C(cmix=0.45), brill=0.1)
add("Rock Organ", "Organ", "gritty", "A raunchy rock organ: saw-rich with filter bite and a fast chorus.", organ(feet=8, sine=0.0, saw=0.9, lpf=4200, lres=0.2, lvl=0.8), organ(feet=4, sine=0.0, saw=0.5, lpf=4200, lvl=0.4), **C(cmix=0.5, crate=3.0, cdepth=0.4))
add("Reed Organ", "Organ", "reedy", "A small, nasal reed organ: pulse waves with a narrow width and a soft attack.", organ(feet=8, sine=0.1, pulse=0.9, width=70, saw=0.0, lpf=3400, aa=0.03, lvl=0.8), organ(feet=4, sine=0.0, pulse=0.4, width=65, lpf=3400, aa=0.03, lvl=0.35), **C(cmix=0.3))
add("Pad Organ", "Organ", "sustained", "A slow organ pad: drawbar tones with a long attack and release for ambient holds.", organ(feet=8, sine=0.8, aa=0.5, ar=1.2, lvl=0.7), organ(feet=16, sine=0.6, aa=0.6, ar=1.4, lvl=0.5), **C(cmix=0.6, cdepth=0.7))
add("Rotary Organ", "Organ", "swirling", "A swirling organ with a fast vibrato and an ensemble that mimics a spinning speaker.", organ(feet=8, sine=0.7, saw=0.3, lvl=0.8, lpit=0.12, lrate=6.5), organ(feet=4, sine=0.6, lvl=0.4, lpit=0.12, lrate=7.0), **C(cmix=0.7, crate=5.5, cdepth=0.5))
add("Bright Pipes", "Organ", "piercing", "A bright, high-register pipe organ: four and two feet with the highs left open.", organ(feet=4, sine=0.5, pulse=0.5, width=52, lvl=0.8, lpf=14000), organ(feet=2, sine=0.5, lvl=0.4, lpf=14000), brill=0.3, **C(cmix=0.3))

# --- Effects
add("Ring Bell", "Effects", "metallic", "A struck, metallic bell from the ring modulator: inharmonic and slowly fading.", fx(feet=8, saw=0.2, sine=0.7, ring=0.9, rpitch=3.1, ratk=0.003, rdec=1.8, lpf=9000, aa=0.003, ad=2.4, **{"as": 0.0}, ar=1.2), None, **C(cmix=0.4))
add("Laser", "Effects", "zapping", "A falling zap: a very high start in the pitch envelope's place, made by a fast filter plunge.", fx(feet=4, saw=0.9, lpf=800, lres=0.7, fal=1.0, fa=0.002, fd=0.18, aa=0.002, ad=0.35, **{"as": 0.0}, ar=0.2), None, **C(cmix=0.1))
add("Siren", "Effects", "wailing", "A wailing siren: a fast, deep LFO on pitch and the filter.", fx(feet=8, saw=0.5, pulse=0.5, width=50, lpf=3000, lpit=0.8, lfil=0.3, lrate=1.1, ldel=0.0, aa=0.05, ar=0.4, **{"as": 1.0}), None, **C(cmix=0.2))
add("Wind", "Effects", "breathy", "Filtered noise like wind, opening and closing under the ribbon.", fx(feet=8, saw=0.0, noise=0.9, lpf=1200, lres=0.45, hpf=200, fal=0.4, fa=1.2, fd=2.0, aa=0.8, ar=1.6, **{"as": 0.9}, lfil=0.3, lrate=0.25), None, rmode="filter", **C(cmix=0.5, cdepth=0.7))
add("Drone Lock", "Effects", "droning", "A low, locked drone: two sixteen-foot saws slightly out of tune beating slowly.", fx(feet=16, saw=0.9, lpf=1100, lres=0.2, aa=0.3, ar=1.0, **{"as": 1.0}), fx(feet=16, saw=0.9, lpf=1100, lres=0.2, aa=0.3, ar=1.0, **{"as": 1.0}, fine=9), **C(cmix=0.4), drift=0.6)
add("Scrape", "Effects", "gritty", "A rough, gritty burst: noise through a resonant filter with a quick envelope.", fx(feet=8, saw=0.3, noise=0.8, lpf=2400, lres=0.6, fal=0.7, fa=0.003, fd=0.25, aa=0.003, ad=0.5, **{"as": 0.0}, ar=0.3), None, **C(cmix=0.1))
add("Rising", "Effects", "building", "A riser: the filter and pitch climb together over a few seconds while a key is held.", fx(feet=8, saw=0.7, pulse=0.4, lpf=500, lres=0.4, fal=0.9, fa=6.0, fd=8.0, aa=1.5, **{"as": 1.0}, ar=0.6, lpit=0.25, lrate=0.3, ldel=2.5), None, **C(cmix=0.4))
add("Metal Hit", "Effects", "clangorous", "A metallic hit: ring modulation at a non-musical ratio over a noise burst.", fx(feet=4, saw=0.2, noise=0.4, ring=0.95, rpitch=5.7, ratk=0.002, rdec=0.9, lpf=12000, aa=0.002, ad=1.0, **{"as": 0.0}, ar=0.5), None, **C(cmix=0.25))

# --- Soundscapes
add("Slow Motion", "Soundscapes", "vast", "A huge, slow landscape of detuned saws that opens over eight seconds.", pad(1000, 3.0, 4.0, fal=0.6, fa=6.0, fd=6.0, saw=0.8, pulse=0.2), pad(1200, 3.2, 4.0, fine=13, feet=16, lvl=0.6), **C(cmix=0.7, cdepth=0.8, crate=0.3), drift=0.8)
add("Dust", "Soundscapes", "dusty", "A faint, grainy bed of noise and detuned sines, for quiet scene-setting.", fx(feet=8, saw=0.2, sine=0.5, noise=0.25, hpf=250, lpf=2600, lres=0.2, aa=2.0, ar=3.0, **{"as": 1.0}, lfil=0.2, lrate=0.15), fx(feet=4, saw=0.0, sine=0.5, noise=0.2, lpf=3000, aa=2.4, ar=3.0, **{"as": 1.0}, fine=15), **C(cmix=0.6, cdepth=0.8), drift=0.7)
add("Cathedral", "Soundscapes", "echoing", "A vaulted drone: pulse and sine at deep registers with a very long bloom.", pad(900, 2.5, 3.0, feet=16, saw=0.2, pulse=0.6, width=52, sine=0.4), pad(1400, 2.8, 3.0, feet=8, saw=0.2, pulse=0.5, width=58, sine=0.3, lvl=0.6), **C(cmix=0.7, cdepth=0.8))
add("Under the Ice", "Soundscapes", "cold", "A glassy, cold pad with a faint ring-modulated shimmer and slow movement.", pad(4600, 2.0, 3.0, saw=0.1, pulse=0.6, sine=0.4, ring=0.2, rpitch=6, ratk=3.0, rdec="hold", hpf=250), pad(5200, 2.2, 3.0, feet=4, saw=0.0, sine=0.7, lvl=0.4, fine=11), brill=0.2, **C(cmix=0.7, cdepth=0.75))
add("Tidal", "Soundscapes", "rolling", "A pad that rises and falls like waves: the LFO moves the filter slowly and widely.", pad(1300, 1.5, 2.5, lfil=0.7, lrate=0.12, lres=0.3), pad(1500, 1.6, 2.5, lfil=0.7, lrate=0.15, lres=0.3, fine=-10), **C(cmix=0.6, cdepth=0.75))
add("Far Choir", "Soundscapes", "distant", "A distant vowel choir, soft and blurred, as if heard through a wall.", pad(1000, 1.8, 3.0, saw=0.1, pulse=0.8, width=74, lres=0.45, lfil=0.15), pad(1200, 2.0, 3.0, saw=0.1, pulse=0.7, width=68, lres=0.4, fine=9, feet=16, lvl=0.5), brill=-0.2, **C(cmix=0.7, cdepth=0.8))
add("Night Drive", "Soundscapes", "nocturnal", "A moody, low landscape of slowly pulsing filter and a deep sub, for night scenes.", pad(750, 1.4, 2.4, feet=16, lfil=0.35, lrate=0.28, lres=0.28), pad(1100, 1.6, 2.4, saw=0.8, pulse=0.0, fine=-9, lvl=0.6), **C(cmix=0.5, cdepth=0.65), octave=-1)
add("Sunrise", "Soundscapes", "rising", "A warm, brightening landscape: the filter opens as the notes are held and the ensemble widens.", pad(1200, 2.2, 3.0, fal=0.6, fa=5.0, fd=6.0), pad(1500, 2.4, 3.0, feet=4, lvl=0.4, fal=0.6, fa=5.0, fd=6.0, fine=7), brill=0.1, **C(cmix=0.65, cdepth=0.75))


# ------------------------------------------------------------------ the 80s dark-synth and film-score additions (50)
# --- Brass (+4)
add("Wet Asphalt Brass", "Brass", "massive", "Huge detuned brass that swells over most of a second; dive the ribbon for a long falling slide.", brass(1250, 0.6, 0.9, 1.2, aa=0.7, ar=0.9, lres=0.1, saw=0.9), brass(1250, 0.6, 1.0, 1.2, aa=0.8, ar=1.0, fine=-14, saw=0.9), rmode="pitch", span=12, glide=0.4, brill=-0.1, bend=7, **C(cmix=0.55, cdepth=0.65), drift=0.5)
add("Overpass Horns", "Brass", "stately", "Slow-rising stately horns an octave apart, for long held chords under a bleak melody.", brass(1000, 0.5, 0.6, 1.0, aa=0.45, ar=0.7, lres=0.08), brass(1400, 0.45, 0.7, 1.0, aa=0.5, ar=0.8, feet=4, lvl=0.45, fine=7), rmode="both", span=10, glide=0.3, **C(cmix=0.4, cdepth=0.55))
add("Far Horn Call", "Brass", "distant", "A single soft horn call from far away: a slow bloom, a dull top and a long fade.", brass(780, 0.3, 0.35, 0.9, aa=0.35, ar=1.6, lres=0.04, saw=0.7, pulse=0.3, width=55), brass(900, 0.25, 0.4, 0.9, aa=0.4, ar=1.8, fine=-5, feet=16, lvl=0.35, saw=0.6, pulse=0.3), brill=-0.35, rmode="pitch", span=7, glide=0.5, **C(cmix=0.5, cdepth=0.5))
add("Skyline Dive Brass", "Brass", "plunging", "Hard-pressed brass with a wide ribbon that dives two octaves; lean on keys to push the pitch up.", brass(2200, 0.7, 0.2, 0.5, aa=0.12, tpit=0.2, tbri=0.8, tlev=0.2, lres=0.18), brass(2200, 0.7, 0.2, 0.5, aa=0.12, fine=11, lres=0.18), rmode="pitch", span=24, glide=0.14, bend=12, **C())

# --- Strings (+3)
add("Slow Cluster", "Strings", "unsettled", "Two string layers a semitone apart beat against each other under a slow vibrato.", strings(2600, 0.7, 1.3, 0.35, fine=-48, lpit=0.18, ldel=1.2), strings(2600, 0.75, 1.4, 0.43, fine=48, lpit=0.18, ldel=1.2), brill=-0.15, **C(cmix=0.5, cdepth=0.7), drift=0.6)
add("Cold Bow", "Strings", "icy", "Thin, glassy bowed strings with a high ring-modulated sheen and almost no warmth.", strings(6200, 0.55, 1.1, 0.5, saw=0.9, pulse=0.0, hpf=500, ring=0.12, rpitch=6, ratk=2.0, rdec="hold"), strings(6000, 0.6, 1.2, 0.6, feet=4, lvl=0.4, saw=0.9, pulse=0.0, hpf=700, fine=6), brill=0.25, **C(cmix=0.6, cdepth=0.8))
add("Night Section", "Strings", "brooding", "A dark low string section with a hush on the top and a long, slow bow.", strings(1300, 0.95, 1.8, 0.3, saw=0.85, pulse=0.15, hpf=60), strings(1300, 1.0, 1.9, 0.4, feet=16, lvl=0.65, fine=-9, hpf=40), brill=-0.4, **C(cmix=0.45, cdepth=0.6))

# --- Pads (+3)
add("Last Train Pad", "Pads", "melancholy", "A wide minor-feeling pad that opens and closes slowly, like lights passing a window.", pad(1500, 1.6, 2.4, lfil=0.35, lrate=0.14, lres=0.22), pad(1800, 1.7, 2.5, feet=8, saw=0.8, pulse=0.1, fine=-12, lfil=0.3, lrate=0.19), **C(cmix=0.6, cdepth=0.75))
add("Rainwater Pad", "Pads", "wet", "A cold, shimmering pad with a thin ring-modulated drip and a slow fade-out.", pad(3600, 1.3, 2.8, saw=0.3, pulse=0.6, width=56, sine=0.3, noise=0.04, hpf=350, ring=0.2, rpitch=7, ratk=0.01, rdec=0.6), pad(4200, 1.4, 2.8, feet=4, lvl=0.4, saw=0.0, sine=0.8, hpf=500, fine=9), brill=0.15, **C(cmix=0.7, cdepth=0.8))
add("Slow Fade Pad", "Pads", "fading", "A huge pad that blooms and then sinks into dull, closed tones while the chord is held.", pad(5000, 1.2, 3.2, fal=0.0, fil=0.9, fa=0.01, fd=5.5, lres=0.2, saw=0.8, pulse=0.2), pad(5000, 1.3, 3.2, fil=0.9, fa=0.01, fd=6.5, fine=-10, saw=0.8, pulse=0.2, feet=16, lvl=0.5), **C(cmix=0.65, cdepth=0.75))

# --- Keys (+2)
add("Glass Keys", "Keys", "glassy", "A cold electric-piano with a glassy bell on every note and a medium ring.", keys(4800, 2.2, pulse=0.3, saw=0.0, sine=0.6, ring=0.25, rpitch=6, ratk=0.002, rdec=0.3, key=0.9), keys(5200, 1.4, saw=0.0, sine=0.9, feet=2, lvl=0.3, hpf=300), **C(cmix=0.45, cdepth=0.6), brill=0.15)
add("Late Hour Keys", "Keys", "hushed", "A dim, close electric-piano with a soft bite, for lonely melodies after midnight.", keys(1500, 2.0, pulse=0.9, saw=0.0, width=54, vbri=0.8, ring=0.08, rpitch=3, ratk=0.003, rdec=0.12, ar=0.5), None, **C(cmix=0.5, cdepth=0.5), brill=-0.3)

# --- Leads (+2)
add("Lonely Lead", "Leads", "wide", "A wide, long-sustaining melodic lead with a vibrato that arrives slowly; no echo, just chorus.", lead(2900, saw=0.75, pulse=0.3, width=60, lres=0.2, lpit=0.22, lrate=5.0, ldel=1.1, fa=0.12, aa=0.05, ar=0.7, **{"as": 0.95}), lead(3100, saw=0.75, pulse=0.3, width=60, lres=0.2, lpit=0.22, lrate=5.4, ldel=1.2, fa=0.12, aa=0.06, ar=0.8, fine=11, lvl=0.7, **{"as": 0.95}), rmode="pitch", span=12, glide=0.22, **C(cmix=0.65, cdepth=0.6, crate=0.5), drift=0.5)
add("Cold Signal Lead", "Leads", "pure", "A narrow pulse lead with a thin, steady sustain and a metal edge from the ring modulator.", lead(4400, saw=0.1, pulse=0.9, width=64, ring=0.22, rpitch=2.0, ratk=0.1, rdec="hold", lres=0.3, lpit=0.05, lrate=4.5, ldel=1.5), None, brill=0.1, **C(cmix=0.2, cdepth=0.4))

# --- Bass (+2)
add("Eighth Floor", "Bass", "pulsing", "A tight, gated bass tuned to be played as a driving eighth-note ostinato.", bass(620, 0.55, 0.14, 0.07, saw=0.8, pulse=0.2, sub=0.35, ad=0.16, **{"as": 0.2}, fa=0.003), None, octave=-1, **C(cmix=0.0))
add("Low Pedal Pulse", "Bass", "menacing", "A round, dark sub pedal with a slow filter swell, for held low notes that grow.", bass(380, 0.55, 0.9, 0.5, saw=0.5, pulse=0.0, sub=0.7, sine=0.5, fa=0.6, aa=0.12, ad=1.0, **{"as": 0.9}, lres=0.3), None, octave=-1, **C(cmix=0.1), drift=0.5)

# --- Organ (+1)
add("Haunted Organ", "Organ", "haunted", "A pale reedy organ with a wavering vibrato and a long breath of release.", organ(feet=8, sine=0.3, pulse=0.7, width=60, saw=0.0, lpf=2600, aa=0.08, ar=0.7, lvl=0.8, lpit=0.2, lrate=4.2, ldel=0.6, noise=0.03), organ(feet=4, sine=0.5, lvl=0.3, aa=0.1, ar=0.8, fine=-18, lpit=0.2, lrate=3.8), **C(cmix=0.6, cdepth=0.7), brill=-0.15)

# --- Effects (+1)
add("Tension Riser", "Effects", "ascending", "A long riser: pitch, filter and ring sweeps all climb for several seconds while the key is held.", fx(feet=8, saw=0.8, pulse=0.3, lpf=350, lres=0.35, fal=1.0, fa=7.5, fd=9.0, aa=3.0, **{"as": 1.0}, ar=1.0, lpit=0.35, lrate=0.18, ldel=3.0, ring=0.2, rpitch=1.2, ratk=4.0, rdec="hold", noise=0.1), None, **C(cmix=0.5, cdepth=0.7), rmode="both")

# --- Noir (14)
add("Brass Over Strings", "Noir", "layered", "Layer I brass swells over a slow string bed in layer II: a classic film-score pairing.", brass(1400, 0.5, 0.55, 1.0, aa=0.4, ar=0.7), strings(3000, 0.7, 1.3, 0.5, lvl=0.8), mix=0.1, rmode="pitch", span=7, glide=0.3, **C(cmix=0.5, cdepth=0.65))
add("Split Night", "Noir", "split", "A split keyboard: a sub-heavy pulsing bass below middle C, a lonely wide lead above it.", bass(500, 0.5, 0.2, 0.1, sub=0.5, saw=0.7, pulse=0.25), lead(3000, aa=0.04, fa=0.1, ar=0.6, lpit=0.2, ldel=1.0, **{"as": 0.95}), mode="split", split=60, rmode="pitch", span=12, glide=0.2, **C(cmix=0.4, cdepth=0.5), octave=0)
add("Cold Open", "Noir", "stark", "A cold, wide opening chord: pale pulse pads with a thin glassy ring and no warmth.", pad(3000, 1.1, 2.2, saw=0.2, pulse=0.8, width=56, hpf=250, ring=0.1, rpitch=5, ratk=1.0, rdec="hold"), pad(3600, 1.2, 2.2, saw=0.1, pulse=0.8, width=62, hpf=300, fine=-10, feet=4, lvl=0.4), brill=0.1, **C(cmix=0.6, cdepth=0.7))
add("Static Rain", "Noir", "hissing", "Rain-like noise through a slowly moving band, under a faint string-pad outline.", pad(2400, 1.3, 2.4, noise=0.6, saw=0.3, pulse=0.2, hpf=600, lfil=0.45, lrate=0.9, lres=0.35), strings(5200, 1.0, 1.8, 0.4, lvl=0.5, hpf=400), brill=0.2, **C(cmix=0.6, cdepth=0.8))
add("Rooftop Wind", "Noir", "lonely", "A thin, warm pad whose filter follows the ribbon, like wind between tall buildings.", pad(1700, 1.4, 2.4, saw=0.7, pulse=0.1, noise=0.12, hpf=150, lfil=0.3, lrate=0.12), pad(2000, 1.5, 2.4, feet=4, lvl=0.35, saw=0.5, noise=0.08, hpf=350, fine=8), rmode="filter", span=24, glide=0.2, **C(cmix=0.55, cdepth=0.75))
add("Alley Choir", "Noir", "vocal", "A narrow, resonant vowel pad that sounds like a distant choir in a stairwell.", pad(1050, 0.9, 1.8, saw=0.1, pulse=0.9, width=76, lres=0.5, lfil=0.2, lrate=0.3), pad(1500, 1.0, 1.8, saw=0.1, pulse=0.8, width=60, lres=0.4, fine=9, feet=16, lvl=0.5), brill=-0.15, **C(cmix=0.65, cdepth=0.75))
add("Smoke Room Keys", "Noir", "smoky", "A warm, slightly detuned electric piano with a low, breathy chorus; played with a slow hand.", keys(1600, 2.4, pulse=0.85, saw=0.05, width=52, vbri=0.6, key=0.7, ar=0.5), keys(2000, 2.6, saw=0.0, sine=0.8, pulse=0.3, feet=8, fine=-14, lvl=0.5), **C(cmix=0.65, cdepth=0.7, crate=0.4), drift=0.5, brill=-0.2)
add("Last Reel", "Noir", "wistful", "Strings in layer I with a hollow organ in layer II; a sad, slow close-of-film chord.", strings(2700, 0.75, 1.5, 0.45), organ(feet=8, sine=0.6, pulse=0.3, width=55, aa=0.35, ar=1.2, lvl=0.8, lpf=3200), mix=0.0, **C(cmix=0.6, cdepth=0.7))
add("Detective Horn", "Noir", "weary", "A muted, nasal horn with a slow ribbon slur between notes, a lonely solo voice.", brass(1150, 0.3, 0.12, 0.5, lres=0.5, hpf=260, aa=0.08, ar=0.4, lpit=0.15, lrate=4.8, ldel=0.9), brass(1150, 0.3, 0.12, 0.5, lres=0.5, hpf=300, aa=0.09, fine=8, lvl=0.4), rmode="pitch", span=10, glide=0.55, **C(cmix=0.35, cdepth=0.4), brill=-0.1)
add("Blue Hour", "Noir", "dusk", "A wide brass-and-strings wash: two layers swelling together with a slightly different bloom.", brass(1500, 0.45, 1.3, 1.5, aa=0.9, ar=1.3, lres=0.06, saw=0.7), strings(2800, 1.0, 1.7, 0.4, saw=0.8, lvl=0.8), mix=0.0, brill=-0.1, **C(cmix=0.6, cdepth=0.75), drift=0.5)
add("Dim Lobby", "Noir", "faded", "A soft, dusty organ pad with a worn-out chorus; polite music in an empty hotel.", organ(feet=8, sine=0.7, saw=0.25, aa=0.5, ar=1.0, lvl=0.75, lpf=4200), organ(feet=16, sine=0.6, aa=0.55, ar=1.2, lvl=0.5, lpit=0.08, lrate=0.5), **C(cmix=0.8, crate=0.45, cdepth=0.85), drift=0.6, brill=-0.25)
add("Open Window", "Noir", "airy", "An airy half-pad: breath and high pulse tones drifting in and out with the filter.", pad(4200, 1.0, 2.0, saw=0.1, pulse=0.6, noise=0.14, hpf=500, lfil=0.4, lrate=0.35, lres=0.25), pad(4600, 1.1, 2.0, feet=2, lvl=0.3, saw=0.0, sine=0.9, hpf=700, fine=-9), brill=0.2, **C(cmix=0.7, cdepth=0.8))
add("Rain on Glass", "Noir", "bell-like", "A cold struck-bell key tone with a pulsing shimmer; each note rings and fades into the rain.", keys(6200, 2.6, saw=0.0, sine=0.8, pulse=0.2, ring=0.55, rpitch=4.2, ratk=0.002, rdec=0.9, lfil=0.2, lrate=3.5), keys(6800, 1.8, saw=0.0, sine=0.9, feet=2, lvl=0.3, ring=0.4, rpitch=7, rdec=0.5), brill=0.2, **C(cmix=0.55, cdepth=0.7))
add("Long Take", "Noir", "sustained", "A slow low brass-and-pad swell that holds for a very long time; for one unbroken scene.", brass(950, 0.5, 2.0, 2.5, aa=1.5, ar=1.8, lres=0.05, feet=8), pad(1100, 2.0, 2.6, feet=16, lvl=0.7, fal=0.4, fa=3.0), mix=0.0, brill=-0.2, **C(cmix=0.55, cdepth=0.65), drift=0.6)

# --- Neon (9)
add("Night Shift", "Neon", "driving", "A bright, gated pulse stab with a fast filter bite, made to be hammered as a repeating riff.", keys(2800, 0.3, saw=0.6, pulse=0.6, width=58, fal=0.7, fd=0.12, ar=0.06, **{"as": 0.0}), keys(2800, 0.3, saw=0.6, pulse=0.6, width=60, fal=0.7, fd=0.12, ar=0.06, fine=9, feet=4, lvl=0.3), **C(cmix=0.35, cdepth=0.5), brill=0.1)
add("Chrome Stab", "Neon", "metallic", "A hard, shiny chord stab: ring modulation on the attack, then a bright, quick filter fall.", brass(3600, 0.6, 0.02, 0.2, ar=0.1, ring=0.35, rpitch=3.2, ratk=0.01, rdec=0.15, lres=0.25), brass(3400, 0.6, 0.02, 0.2, ar=0.1, fine=-8, lres=0.25), brill=0.2, **C(cmix=0.3, cdepth=0.5))
add("Grid Runner", "Neon", "racing", "A sharp, resonant sync-like lead with a shallow vibrato; best played fast in minor.", lead(5800, saw=0.9, pulse=0.0, lres=0.45, fal=0.5, fd=0.35, lpit=0.06, lrate=6.0, ldel=0.3, ring=0.15, rpitch=1.5, ratk=0.01, rdec="hold"), lead(5800, saw=0.9, pulse=0.0, lres=0.45, fal=0.5, fd=0.35, fine=7, feet=4, lvl=0.2), brill=0.15, **C(cmix=0.25, cdepth=0.4))
add("Cyan Glow", "Neon", "radiant", "A bright, glowing pad that sparkles on top; strings and pulses in layers with a wide chorus.", pad(6000, 0.9, 1.8, saw=0.6, pulse=0.5, width=55, hpf=250, pwm=0.9, lrate=0.4), strings(6500, 0.8, 1.6, 0.6, saw=0.9, feet=4, lvl=0.4), brill=0.3, **C(cmix=0.75, cdepth=0.8, crate=0.6))
add("Magenta Strings", "Neon", "glossy", "Glossy, synthetic strings with a bubbling pulse-width and an electric chorus.", strings(5200, 0.3, 0.8, 0.8, pulse=0.8, saw=0.4, width=62, pwm=0.9, hpf=220), strings(5200, 0.35, 0.8, 0.9, pulse=0.8, saw=0.4, width=70, pwm=0.9, fine=12), brill=0.15, **C(cmix=0.8, cdepth=0.9, crate=1.4))
add("Retro Siren", "Neon", "alarming", "A two-note police-style siren: a deep, fast pitch LFO and a bright, narrow pulse.", fx(feet=8, saw=0.2, pulse=0.9, width=52, lpf=4500, lpit=0.55, lfil=0.15, lrate=2.2, ldel=0.0, aa=0.01, ar=0.15, **{"as": 1.0}), None, **C(cmix=0.2, cdepth=0.4))
add("Midnight Clav", "Neon", "snappy", "A dry, snappy clavinet-like key with a bright pulse, for muted funk-noir riffs.", keys(4200, 0.28, saw=0.2, pulse=0.9, width=55, fal=0.6, fd=0.09, ar=0.07, vbri=0.8, hpf=200), None, **C(cmix=0.0, cdepth=0.3), brill=0.1)
add("Skyline Bell", "Neon", "ringing", "A ringing bell-like synth from ring modulation, long enough to hang in the air above a chord.", fx(feet=4, saw=0.0, sine=0.8, ring=0.8, rpitch=2.3, ratk=0.003, rdec=3.0, lpf=11000, aa=0.003, ad=3.2, **{"as": 0.0}, ar=1.8), None, **C(cmix=0.5, cdepth=0.6), brill=0.2)
add("Overdrive Brass", "Neon", "brash", "An over-bright, overloaded brass shout: a very tall filter attack and heavy resonance.", brass(900, 1.0, 0.04, 0.6, lres=0.5, saw=1.0, ar=0.3), brass(1000, 1.0, 0.04, 0.6, lres=0.5, saw=1.0, fine=-10, feet=4, lvl=0.5), brill=0.2, **C(cmix=0.2, cdepth=0.4))

# --- Menace (9)
add("Sub Drone", "Menace", "heavy", "A bare, enormous sixteen-foot drone: two near-identical saws beating slowly under a closed filter.", fx(feet=16, saw=0.9, pulse=0.0, sub=0.5, lpf=260, lres=0.18, aa=1.2, ar=2.5, **{"as": 1.0}), fx(feet=16, saw=0.9, pulse=0.0, lpf=260, lres=0.18, aa=1.4, ar=2.5, **{"as": 1.0}, fine=6), **C(cmix=0.2, cdepth=0.4), drift=0.7, octave=-1)
add("Pit Drone", "Menace", "yawning", "A drone with a slow filter breathing and a dark rumble of noise; the floor of a deep shaft.", fx(feet=16, saw=0.8, noise=0.18, sub=0.3, lpf=420, lres=0.35, lfil=0.5, lrate=0.12, aa=1.6, ar=3.0, **{"as": 1.0}), fx(feet=8, saw=0.5, pulse=0.4, width=55, lpf=380, lres=0.3, lfil=0.4, lrate=0.17, aa=1.8, ar=3.0, **{"as": 1.0}, fine=-11, lvl=0.5), **C(cmix=0.4, cdepth=0.6), drift=0.8, octave=-1)
add("Low Ostinato", "Menace", "relentless", "A short, dry, muted low pulse built for hammering sixteenth notes; it closes before the next one.", bass(480, 0.55, 0.1, 0.05, saw=0.7, pulse=0.3, sub=0.4, ad=0.12, **{"as": 0.0}, fa=0.002), None, **C(cmix=0.0, cdepth=0.2), octave=-1)
add("Heartbeat Pulse", "Menace", "throbbing", "A round, soft sub thump with a quick pitch of filter, like a heart heard through a wall.", base(feet=16, saw=0.0, sine=0.9, sub=0.5, pulse=0.0, lpf=300, lres=0.1, fal=0.5, fa=0.003, fd=0.18, aa=0.004, ad=0.4, **{"as": 0.0}, ar=0.3, vlev=0.6), None, **C(cmix=0.0), octave=-1)
add("Second Stab", "Menace", "dissonant", "A minor-second feeling stab: two layers a semitone apart, short, hard and bitter.", brass(2000, 0.7, 0.02, 0.22, ar=0.12, fine=-50, lres=0.2), brass(2000, 0.7, 0.02, 0.22, ar=0.12, fine=50, lres=0.2), brill=0.1, **C(cmix=0.25, cdepth=0.5), drift=0.6)
add("Tritone Hit", "Menace", "ominous", "A hollow ringing hit with a ring-modulated tritone-like ratio; it rings out and rots.", fx(feet=8, saw=0.4, pulse=0.4, width=55, ring=0.7, rpitch=1.41, ratk=0.005, rdec=2.5, lpf=2200, lres=0.2, aa=0.004, ad=2.0, **{"as": 0.0}, ar=1.2), fx(feet=16, saw=0.6, lpf=500, aa=0.004, ad=1.5, **{"as": 0.0}, ar=1.0, lvl=0.5), **C(cmix=0.35, cdepth=0.55))
add("Black Water", "Menace", "submerged", "A murky pad under a closed filter with slow pulse-width movement and almost nothing above 800 Hz.", pad(700, 1.8, 3.0, feet=16, saw=0.5, pulse=0.6, pwm=0.9, lrate=0.1, hpf=40, lres=0.3), fx(feet=8, saw=0.5, pulse=0.5, width=58, lpf=650, lres=0.3, aa=2.0, ar=3.0, **{"as": 1.0}, fine=7, lvl=0.5), brill=-0.5, **C(cmix=0.5, cdepth=0.7), drift=0.7)
add("Fault Line", "Menace", "grinding", "A grinding two-layer growl with a ring-modulated rasp and a slow shudder in the filter.", fx(feet=16, saw=0.9, ring=0.5, rpitch=0.62, ratk=0.1, rdec="hold", lpf=900, lres=0.45, lfil=0.4, lrate=4.0, aa=0.5, ar=1.4, **{"as": 1.0}), fx(feet=8, saw=0.8, noise=0.15, lpf=700, lres=0.4, lfil=0.4, lrate=4.6, aa=0.6, ar=1.4, **{"as": 1.0}, fine=-13, lvl=0.5), **C(cmix=0.3, cdepth=0.5), drift=0.6)
add("Slow Alarm", "Menace", "warning", "A low two-tone alarm drone: a deep slow pitch wobble on a narrow pulse and a sub.", fx(feet=16, saw=0.3, pulse=0.8, width=52, sub=0.4, lpf=1400, lres=0.3, lpit=0.45, lrate=0.9, ldel=0.0, aa=0.3, ar=1.0, **{"as": 1.0}), None, **C(cmix=0.25, cdepth=0.4), octave=-1)


# ------------------------------------------------------------------ voices
def voice(name, variants):
    return {"name": name, "variants": [{"name": n, "values": layer_values(v, prefix=False)} for n, v in variants]}


VOICES = [
    voice("BRASS", [("Bright", brass(2600, 0.6)), ("Mellow", brass(1100, 0.3, 0.12, aa=0.08))]),
    voice("STRINGS", [("Ensemble", strings()), ("Slow", strings(3400, 0.9, 1.6))]),
    voice("PIANO", [("Grand", keys(3600, 1.6)), ("Electric", keys(2200, 1.8, pulse=0.8, saw=0.1, ring=0.15, rpitch=5, ratk=0.003, rdec=0.15))]),
    voice("ORGAN", [("Full", organ(feet=8, sine=0.8, saw=0.3)), ("Percussive", organ(feet=4, sine=0.9, fal=0.2, fd=0.06))]),
    voice("BASS", [("Fat", bass()), ("Pluck", bass(1100, 0.7, 0.12, 0.1, **{"as": 0.0}, ad=0.28))]),
    voice("CLAV", [("Bright", keys(5200, 0.35, saw=0.2, pulse=0.9, width=58, fd=0.1, ar=0.08)), ("Muted", keys(1800, 0.25, saw=0.1, pulse=0.9, width=55, fd=0.08, ar=0.06))]),
    voice("CHOIR", [("Aah", pad(1300, 0.6, 1.2, saw=0.15, pulse=0.8, width=72, lres=0.4)), ("Ooh", pad(800, 0.7, 1.3, saw=0.0, pulse=0.8, width=60, sine=0.5, lres=0.3))]),
    voice("SWEEP", [("Up", fx(feet=8, saw=0.8, pulse=0.3, lpf=500, lres=0.5, fal=0.9, fa=2.0, fd=3.0, aa=0.5, ar=1.0)), ("Down", fx(feet=8, saw=0.8, pulse=0.3, lpf=6000, lres=0.5, fil=0.9, fal=0.0, fa=0.002, fd=2.0, aa=0.1, ar=1.0))]),
]


# ------------------------------------------------------------------ write
LAYER_DEFAULTS = {
    "Level": 0.8, "Pan": 0.42, "Feet": 1 / 3, "Fine": 0.5, "Saw": 0.7, "Pulse": 0.0, "Width": 0.0, "PWM": 0.0, "Sub": 0.0,
    "Noise": 0.0, "Ring": 0.0, "Ring Pitch": 0.4, "Ring Attack": 0.1, "Ring Decay": 0.5, "HPF Cutoff": 0.0, "HPF Res": 0.1,
    "LPF Cutoff": 0.7, "LPF Res": 0.15, "Key Track": 0.5, "VCF Init Lvl": 0.0, "VCF Atk Lvl": 0.35, "VCF Attack": 0.3,
    "VCF Decay": 0.5, "VCF Release": 0.4, "VCA Init Lvl": 0.0, "VCA Atk Lvl": 1.0, "VCA Attack": 0.15, "VCA Decay": 0.5,
    "VCA Sustain": 0.8, "VCA Release": 0.4, "Sine": 0.0, "LFO Rate": 0.45, "LFO Delay": 0.0, "LFO Pitch": 0.0,
    "LFO Filter": 0.0, "Vel Level": 0.5, "Vel Bright": 0.3, "AT Level": 0.0, "AT Bright": 0.4, "AT Pitch": 0.0,
}
GLOBAL_DEFAULTS = {
    "Master": 0.75, "Layer Mix": 0.5, "Layer Mode": 0.0, "Split Point": 0.5, "Brilliance": 0.5, "Resonance": 0.0,
    "Bend Range": 2 / 12, "Ribbon Mode": 0.0, "Ribbon Span": 0.5, "Ribbon Glide": 0.45, "Chorus Mix": 0.3,
    "Chorus Rate": 0.35, "Chorus Depth": 0.5, "Drift": 0.35, "Octave": 0.5,
}


def init_values():
    out = {}
    for pre, level, pan in (("I ", 0.8, 0.42), ("II ", 0.0, 0.58)):
        for k, v in LAYER_DEFAULTS.items():
            out[pre + k] = level if k == "Level" else pan if k == "Pan" else round(v, 6)
    out.update({k: round(v, 6) for k, v in GLOBAL_DEFAULTS.items()})
    return out


def main():
    bank_cats = []
    presets = []
    for (name, cat, character, purpose, layers, g) in P:
        if cat not in bank_cats:
            bank_cats.append(cat)
        vals = {}
        vals.update(layer_values(layers[0], True, 0))
        if layers[1]:
            vals.update(layer_values(layers[1], True, 1))
            vals.setdefault("II Level", 0.7)
        else:
            vals["II Level"] = 0.0
        vals.setdefault("I Level", 0.8)
        vals["Master"] = 0.6
        vals.update(global_values(g))
        presets.append({"name": name, "category": cat, "character": character, "purpose": purpose, "values": vals})
    presets.sort(key=lambda p: bank_cats.index(p["category"]))  # stable: grouped by category, in the order first met
    assert len({p["name"] for p in presets}) == len(presets), "names are unique"
    # hold the master trim a calibration pass wrote, if there is one
    path = os.path.join(ROOT, "assets/presets/colossus.json")
    if os.path.exists(path):
        old = {p["name"]: p["values"].get("Master") for p in json.load(open(path))["presets"]}
        for p in presets:
            if old.get(p["name"]) is not None:
                p["values"]["Master"] = old[p["name"]]
    doc = {"app": "colossus", "categories": bank_cats, "init": init_values(), "presets": presets}
    json.dump(doc, open(path, "w"), indent=2, sort_keys=False)
    os.makedirs(os.path.join(ROOT, "assets/colossus"), exist_ok=True)
    json.dump({"voices": VOICES}, open(os.path.join(ROOT, "assets/colossus/voices.json"), "w"), indent=2)
    print(len(presets), "presets in", len(bank_cats), "categories")


if __name__ == "__main__":
    main()
