#!/usr/bin/env python3
"""Writes assets/presets/rings.json.  Run: python3 tools/gen_rings.py assets/presets/rings.json

Designed starting points for the Rings resonator, in the module's own terms.  Keys: s structure, b brightness,
d damping (as on the panel: higher rings longer), p position, m model, n polyphony (1/2/4), o octave (-3..3), fm (semitones),
fx Peace FX, fw firmware (Stock / Mini-Elements), mm Mini mode, me Mini exciter, mh Mini hold (0/1), mt chord table, mi Mini timbre.
Anything not named stays at the panel default.
"""
import json, sys

MODELS = ["Modal", "Sympathetic", "String", "FM Voice", "Symp. Quant", "String+Verb", "Dis. Peace"]
FX = ["Formant", "Chorus", "Reverb", "Formant 2", "Ensemble", "Reverb 2"]
FW = ["Stock", "Mini-Elements"]
MM = ["Rings", "Rings + Waveform", "Mini-Elements", "Mini-Elem. + Exciter"]
ME = ["Square / Bow", "Impulse / Blow", "Saw / Strike"]
MT = ["Classic", "Jon", "Joe"]
DEFAULT = dict(s=0.3, b=0.5, d=0.6, p=0.4, m="Modal", n=4, o=0, fm=0, fx="Chorus", fw="Stock", mm="Mini-Elements", me="Saw / Strike", mh=0, mt="Classic", mi=0.5)
LABEL = dict(s="Structure", b="Brightness", d="Damping", p="Position", m="Model", n="Polyphony", o="Octave", fm="FM", fx="Peace FX",
             fw="Firmware", mm="Mini Mode", me="Mini Exciter", mh="Mini Hold", mt="Chord Table", mi="Mini Timbre")
CHOICES = dict(m=MODELS, n=[1, 2, 4], fx=FX, fw=FW, mm=MM, me=ME, mh=[0, 1], mt=MT)


def norm(k, v):
    if k in CHOICES:
        return CHOICES[k].index(v) / (len(CHOICES[k]) - 1)
    if k == "o":
        return (v + 3) / 6.0
    if k == "fm":
        return (v + 12) / 24.0
    return v


def values(d):
    full = dict(DEFAULT)
    full.update(d)
    return {LABEL[k]: round(norm(k, v), 6) for k, v in full.items()}


P = []


def add(cat, name, char, purpose, **kw):
    P.append((cat, name, char, purpose, kw))


# ---------------------------------------------------------------- Mallets & Bars
C = "Mallets & Bars"
add(C, "Soft Marimba", "warm", "A soft-struck wooden bar with a round attack and a short, warm ring.", m="Modal", s=0.12, b=0.35, d=0.3, p=0.4)
add(C, "Hard Marimba", "woody", "A harder strike on a wooden bar: a brighter attack and a medium ring.", m="Modal", s=0.15, b=0.6, d=0.4, p=0.35)
add(C, "Vibraphone Bar", "mellow", "A metal bar with a long, soft ring in the vibraphone register.", m="Modal", s=0.3, b=0.45, d=0.75, p=0.45)
add(C, "Xylophone Dry", "bright", "A dry, bright, quickly fading wooden bar for staccato figures.", m="Modal", s=0.1, b=0.8, d=0.2, p=0.3, o=1)
add(C, "Celesta Plate", "delicate", "A soft metal plate: a pure bell-like ring with a gentle attack.", m="Modal", s=0.4, b=0.5, d=0.6, p=0.5, o=1)
add(C, "Kalimba Voice", "plinky", "A thin tine with a bright pluck and a short, woody tail.", m="Modal", s=0.22, b=0.55, d=0.25, p=0.2, o=1)
add(C, "Slit Drum", "hollow", "A low, hollow wooden resonance with a quick fade.", m="Modal", s=0.05, b=0.25, d=0.35, p=0.55, o=-1)
add(C, "Steel Drum", "ringing", "A tuned steel tone with a singing mid-length ring and bright attack.", m="Modal", s=0.45, b=0.65, d=0.5, p=0.4)
add(C, "Temple Block", "clacky", "A short, dry pitched knock with almost no ring.", m="Modal", s=0.08, b=0.45, d=0.1, p=0.3)

# ---------------------------------------------------------------- Bells & Gongs
C = "Bells & Gongs"
add(C, "Handbell", "pure", "A clean handbell: a clear strike and a long, even ring.", m="Modal", s=0.55, b=0.55, d=0.7, p=0.35, o=1)
add(C, "Church Bell", "solemn", "A deep cast bell with a long, rich decay.", m="Modal", s=0.65, b=0.5, d=0.85, p=0.3, o=-1)
add(C, "Sleigh Bells", "jingle", "Small bright bells with a short, shimmering ring.", m="Modal", s=0.85, b=0.85, d=0.35, p=0.15, o=2)
add(C, "Tam-Tam", "crashing", "A big dark gong: a slow bloom of inharmonic partials.", m="Modal", s=0.95, b=0.55, d=0.95, p=0.5, o=-2)
add(C, "Tubular Bell", "orchestral", "A long chime with a clear strike pitch and a ringing overtone cloud.", m="Modal", s=0.6, b=0.65, d=0.8, p=0.25)
add(C, "Cowbell", "metal", "A short, clanking metal pitch with a bright strike.", m="Modal", s=0.7, b=0.7, d=0.2, p=0.45)
add(C, "Singing Bowl", "meditative", "A struck bowl with a slow, beating, inharmonic ring.", m="Modal", s=0.52, b=0.4, d=0.95, p=0.7, o=0)
add(C, "Glass Bell", "icy", "A thin, high glassy bell with a bright, quick strike and a clear ring.", m="Modal", s=0.62, b=0.9, d=0.6, p=0.1, o=2)
add(C, "Gamelan Gong", "ceremonial", "A deep gong note with a long, warm swell.", m="Modal", s=0.88, b=0.35, d=0.9, p=0.6, o=-2)
add(C, "Anvil Hit", "industrial", "A hard-struck dense metal: bright, clanging, medium ring.", m="Modal", s=0.78, b=0.6, d=0.45, p=0.4, o=-1)

# ---------------------------------------------------------------- Plucked Strings
C = "Plucked Strings"
add(C, "Nylon String", "warm", "A nylon string: round attack and a medium, even decay.", m="String", s=0.2, b=0.4, d=0.55, p=0.4)
add(C, "Steel String", "bright", "A bright steel string with a lively attack and a long, singing ring.", m="String", s=0.25, b=0.7, d=0.7, p=0.15)
add(C, "Harp String", "flowing", "A clean harp string: soft attack and a long, clean decay.", m="String", s=0.15, b=0.5, d=0.8, p=0.3, o=1)
add(C, "Koto String", "pointed", "A tight, pointed pluck with a quick, bright ring.", m="String", s=0.4, b=0.7, d=0.5, p=0.1)
add(C, "Muted String", "tight", "A palm-muted string: a dull thud with a very short ring.", m="String", s=0.1, b=0.25, d=0.1, p=0.4)
add(C, "Banjo Pluck", "twangy", "A bright, short, metallic pluck.", m="String", s=0.45, b=0.8, d=0.25, p=0.1)
add(C, "Upright Bass String", "round", "A fat low string with a woody, rounded decay.", m="String", s=0.12, b=0.3, d=0.5, p=0.45, o=-1)
add(C, "Harpsichord Pick", "baroque", "A quill-plucked string: a sharp click and a brief, bright ring.", m="String", s=0.3, b=0.85, d=0.2, p=0.05)
add(C, "Inharmonic Wire", "metallic", "A string with strong inharmonicity: bell-like partials above the pluck.", m="String", s=0.75, b=0.6, d=0.65, p=0.2)
add(C, "Piano Wire Struck", "hammered", "A hard-struck wire with a hammered attack and a long ring.", m="String", s=0.35, b=0.65, d=0.75, p=0.12)
add(C, "Sitar String", "buzzy", "A buzzing, dense string tone with a long metallic sustain.", m="String", s=0.9, b=0.8, d=0.8, p=0.08)

# ---------------------------------------------------------------- Harps & Verb Strings
C = "Reverb Strings"
add(C, "Zither Bloom", "shimmering", "A soft pluck into a wide reverb: the string blooms into a halo.", m="String+Verb", s=0.2, b=0.5, d=0.6, p=0.35)
add(C, "Harp In A Hall", "flowing", "A harp string in a large room with a long tail.", m="String+Verb", s=0.15, b=0.55, d=0.8, p=0.3, o=1)
add(C, "Dulcimer In A Cave", "cavernous", "A hammered string in a deep reverb: a slow, dark ring.", m="String+Verb", s=0.3, b=0.4, d=0.7, p=0.25, o=-1)
add(C, "Bright Verb Pluck", "sparkle", "A bright steel pluck drenched in reverb.", m="String+Verb", s=0.25, b=0.8, d=0.7, p=0.12)
add(C, "Inharmonic Cloud", "metallic", "An inharmonic string smeared by reverb into a metallic cloud.", m="String+Verb", s=0.8, b=0.65, d=0.7, p=0.2)
add(C, "Muted Hall", "dry", "A muted pluck with just a hint of room.", m="String+Verb", s=0.1, b=0.3, d=0.15, p=0.4)
add(C, "Long Verb Drone String", "drifting", "A very long string decay under reverb: a slowly dying chord-like tone.", m="String+Verb", s=0.4, b=0.45, d=0.95, p=0.5, o=-1)
add(C, "Koto In A Church", "ritual", "A tight pluck with a very large, soft room around it.", m="String+Verb", s=0.4, b=0.65, d=0.55, p=0.1)

# ---------------------------------------------------------------- Chord Strums
C = "Chord Strums"
add(C, "Open Strings Chord", "resonant", "One note sets a bank of sympathetic strings sounding together.", m="Sympathetic", s=0.2, b=0.5, d=0.7, p=0.4)
add(C, "Sus Chord Strum", "airy", "A suspended-sounding stack of strings from a single note.", m="Sympathetic", s=0.4, b=0.55, d=0.7, p=0.35)
add(C, "Minor Strum", "dark", "A minor-flavoured sympathetic chord with a medium ring.", m="Sympathetic", s=0.6, b=0.45, d=0.65, p=0.4)
add(C, "Bright Strum", "shimmering", "A bright, wide strum with a long ring.", m="Sympathetic", s=0.35, b=0.85, d=0.8, p=0.2)
add(C, "Quantized Major", "clear", "A quantized chord: every string in tune with the note, a clean major-style stack.", m="Symp. Quant", s=0.1, b=0.55, d=0.7, p=0.4)
add(C, "Quantized Fifths", "open", "A quantized stack of fifths: wide, open and bright.", m="Symp. Quant", s=0.3, b=0.6, d=0.7, p=0.35)
add(C, "Quantized Minor", "moody", "A quantized minor chord that rings clean and steady, with a darker, softer tone.", m="Symp. Quant", s=0.5, b=0.3, d=0.55, p=0.3)
add(C, "Quantized Cluster", "tense", "A tight cluster of quantized strings with sharp edges.", m="Symp. Quant", s=0.8, b=0.7, d=0.65, p=0.3)
add(C, "Soft Pad Strum", "lush", "A long, soft strum that sits like a pad under a melody.", m="Sympathetic", s=0.3, b=0.35, d=0.95, p=0.5, o=-1)
add(C, "Short Strum", "rhythmic", "A short strummed chord for rhythmic playing.", m="Sympathetic", s=0.35, b=0.6, d=0.2, p=0.4)
add(C, "High Chimes Chord", "glassy", "A high chord with a bright, glassy ring.", m="Symp. Quant", s=0.4, b=0.9, d=0.8, p=0.15, o=1)
add(C, "Low Strum Drone", "deep", "A low, long chord that works as a drone.", m="Sympathetic", s=0.25, b=0.3, d=0.95, p=0.55, o=-2)

# ---------------------------------------------------------------- FM Voice
C = "FM Voice"
add(C, "FM Electric Piano", "tine", "A classic FM tine tone: a bright attack that mellows into a soft ring.", m="FM Voice", s=0.3, b=0.5, d=0.5, p=0.3)
add(C, "FM Bell", "clangorous", "A high FM ratio bell: an inharmonic strike and a long ring.", m="FM Voice", s=0.7, b=0.7, d=0.75, p=0.35, o=1)
add(C, "FM Marimba", "woody", "A short, wooden FM tone with a clicky attack.", m="FM Voice", s=0.2, b=0.4, d=0.25, p=0.2)
add(C, "FM Bass", "round", "A low FM tone with a rounded, punchy body.", m="FM Voice", s=0.15, b=0.35, d=0.4, p=0.3, o=-2)
add(C, "FM Glass", "icy", "A thin, high, glassy FM tone with a bright, ringing top.", m="FM Voice", s=0.55, b=0.8, d=0.65, p=0.5, o=1)
add(C, "FM Pluck", "plinky", "A bright, short FM pluck for sequences.", m="FM Voice", s=0.4, b=0.65, d=0.2, p=0.15)
add(C, "FM Chime Cluster", "sparkle", "A shimmering cluster of FM partials with a long tail.", m="FM Voice", s=0.9, b=0.75, d=0.8, p=0.4, o=1)
add(C, "FM Brass Stab", "brassy", "A bright, short FM stab with a nasal edge.", m="FM Voice", s=0.25, b=0.8, d=0.3, p=0.7)
add(C, "FM Soft Tine", "mellow", "A soft, low-index FM tone with a gentle, long decay.", m="FM Voice", s=0.25, b=0.25, d=0.8, p=0.2)
add(C, "FM Metal Hit", "harsh", "A hard, inharmonic FM strike with a short metallic ring.", m="FM Voice", s=0.85, b=0.85, d=0.3, p=0.8)
add(C, "FM Feedback Tone", "gritty", "A noisy, feedback-driven FM tone with an edgy, unstable body.", m="FM Voice", s=0.5, b=0.6, d=0.5, p=0.95)
add(C, "FM Sub Thump", "deep", "A very low FM thump with a quick decay.", m="FM Voice", s=0.1, b=0.2, d=0.25, p=0.1, o=-3)

# ---------------------------------------------------------------- Bass
C = "Bass"
add(C, "Wood Bass", "woody", "A low hollow bar with a short rounded decay.", m="Modal", s=0.05, b=0.2, d=0.3, p=0.55, o=-2)
add(C, "String Bass Low", "round", "A low plucked string with a warm sustain.", m="String", s=0.1, b=0.25, d=0.55, p=0.45, o=-2)
add(C, "Metal Bass Bar", "clangy", "A low metal bar with a dark, inharmonic ring.", m="Modal", s=0.5, b=0.3, d=0.45, p=0.5, o=-2)
add(C, "Pluck Sub", "tight", "A short low pluck for fast bass sequences.", m="String", s=0.08, b=0.2, d=0.2, p=0.4, o=-3)
add(C, "Gong Sub", "ominous", "A deep struck metal with a long, heavy decay.", m="Modal", s=0.7, b=0.15, d=0.85, p=0.55, o=-3)
add(C, "Quantized Fifth Bass", "open", "A low quantized fifth that grows from one note.", m="Symp. Quant", s=0.3, b=0.2, d=0.7, p=0.4, o=-2)
add(C, "FM Wood Bass", "punchy", "A mid-low FM thump with a woody click.", m="FM Voice", s=0.18, b=0.3, d=0.3, p=0.25, o=-2)
add(C, "Low Strings Bloom", "thick", "A low sympathetic strum with a slow bloom and long fade.", m="Sympathetic", s=0.3, b=0.2, d=0.9, p=0.5, o=-2)

# ---------------------------------------------------------------- Percussion
C = "Percussion"
add(C, "Tom Low", "boomy", "A low tuned tom: a firm hit and a short, deep thump.", m="Modal", s=0.03, b=0.3, d=0.2, p=0.55, o=-2)
add(C, "Conga Tone", "bright", "A hand-struck skin with a quick, hollow ring.", m="Modal", s=0.1, b=0.55, d=0.2, p=0.15, o=-1)
add(C, "Tabla Bayan", "gliding", "A low hand drum with a rounded, bouncy attack and a short bloom.", m="Modal", s=0.08, b=0.35, d=0.3, p=0.5, o=-2, fm=-3)
add(C, "Metal Plate Hit", "clangy", "A short struck metal plate: inharmonic, bright and quickly damped.", m="Modal", s=0.8, b=0.75, d=0.15, p=0.4)
add(C, "Rim Click", "clicky", "A very short, high, dry click for accents.", m="Modal", s=0.2, b=0.8, d=0.05, p=0.1, o=1)
add(C, "Wood Block Low", "dry", "A low wooden knock with a very short ring.", m="Modal", s=0.1, b=0.4, d=0.1, p=0.4, o=-1)
add(C, "Kick Thud", "deep", "A very low, short resonant thud for a soft kick.", m="Modal", s=0.0, b=0.1, d=0.15, p=0.6, o=-3)
add(C, "FM Snare Click", "noisy", "A short FM burst with an inharmonic crack, for a synthetic snare.", m="FM Voice", s=0.8, b=0.9, d=0.1, p=0.9, o=0)
add(C, "String Snap", "snappy", "A snapped string: a sharp click with a short pitched tail.", m="String", s=0.5, b=0.85, d=0.1, p=0.05)

# ---------------------------------------------------------------- Mini-Elements
C = "Mini-Elements"
add(C, "Mini Bowed Bar", "singing", "The Mini-Elements firmware with a bow exciter: a sustained, bowed resonator.", fw="Mini-Elements", mm="Mini-Elements", me="Square / Bow", s=0.3, b=0.5, d=0.7, p=0.4)
add(C, "Mini Blown Tube", "breathy", "A blown resonator from the Mini-Elements firmware: soft, airy and sustained.", fw="Mini-Elements", mm="Mini-Elements", me="Impulse / Blow", s=0.2, b=0.45, d=0.6, p=0.35)
add(C, "Mini Struck Bar", "woody", "A struck bar through the Mini-Elements engine: round and short.", fw="Mini-Elements", mm="Mini-Elements", me="Saw / Strike", s=0.15, b=0.4, d=0.4, p=0.3)
add(C, "Mini Bell Strike", "ringing", "A struck metal body with a long, bright ring in the Mini-Elements engine.", fw="Mini-Elements", mm="Mini-Elements", me="Saw / Strike", s=0.7, b=0.65, d=0.85, p=0.3, o=1)
add(C, "Mini Bowed Gong", "swelling", "A bowed dense body that swells slowly and holds.", fw="Mini-Elements", mm="Mini-Elements", me="Square / Bow", s=0.9, b=0.55, d=0.9, p=0.5, o=-1)
add(C, "Mini Exciter Struck", "layered", "A strike plus the exciter layer on the resonator: a stronger, fuller attack.", fw="Mini-Elements", mm="Mini-Elem. + Exciter", me="Saw / Strike", s=0.3, b=0.55, d=0.6, p=0.35)
add(C, "Mini Exciter Bowed", "rich", "A bow plus the exciter layer: a richer, grainier sustained tone.", fw="Mini-Elements", mm="Mini-Elem. + Exciter", me="Square / Bow", s=0.35, b=0.5, d=0.7, p=0.4)
add(C, "Mini Exciter Blown", "airy", "A blow plus the exciter layer: a breathy tone with an edge.", fw="Mini-Elements", mm="Mini-Elem. + Exciter", me="Impulse / Blow", s=0.25, b=0.5, d=0.65, p=0.3)
add(C, "Rings Square Wave", "reedy", "The Rings mode with a square-wave exciter: a buzzy, reed-like tone.", fw="Mini-Elements", mm="Rings + Waveform", me="Square / Bow", s=0.3, b=0.6, d=0.7, p=0.4)
add(C, "Rings Impulse Wave", "clicky", "The Rings mode with an impulse exciter: a sharp, clicking attack.", fw="Mini-Elements", mm="Rings + Waveform", me="Impulse / Blow", s=0.3, b=0.65, d=0.5, p=0.35)
add(C, "Rings Saw Wave", "bright", "The Rings mode with a sawtooth exciter: a bright, rich, buzzing sustain.", fw="Mini-Elements", mm="Rings + Waveform", me="Saw / Strike", s=0.3, b=0.7, d=0.7, p=0.4)
add(C, "Mini Hold Chord", "sustained", "A quantized chord from the Mini firmware that holds while the key is down.", fw="Mini-Elements", mm="Rings", mh=1, m="Symp. Quant", s=0.3, b=0.5, d=0.8, p=0.4)
add(C, "Mini Jon Chords", "colourful", "The Mini firmware's second chord table: different chord shapes from the quantized model.", fw="Mini-Elements", mm="Rings", mt="Jon", m="Symp. Quant", s=0.4, b=0.55, d=0.75, p=0.4)
add(C, "Mini Joe Chords", "open", "The Mini firmware's third chord table: wider, more open chord shapes.", fw="Mini-Elements", mm="Rings", mt="Joe", m="Symp. Quant", s=0.4, b=0.55, d=0.75, p=0.4)

# ---------------------------------------------------------------- Peace & Experiments
C = "Peace & Experiments"
add(C, "Peace Formant", "vocal", "The Disastrous Peace voice through its formant filter: a vowel-like, buzzing tone.", m="Dis. Peace", fx="Formant", s=0.3, b=0.55, d=0.6, p=0.4)
add(C, "Peace Chorus", "wide", "The Disastrous Peace voice with chorus: a thick, moving, detuned tone.", m="Dis. Peace", fx="Chorus", s=0.35, b=0.5, d=0.65, p=0.4)
add(C, "Peace Reverb", "spacious", "The Disastrous Peace voice in a reverb: a long, hazy, evolving wash.", m="Dis. Peace", fx="Reverb", s=0.4, b=0.45, d=0.75, p=0.4)
add(C, "Peace Formant Two", "vowel", "A second formant filter on the Disastrous Peace voice: a different, more nasal vowel.", m="Dis. Peace", fx="Formant 2", s=0.5, b=0.6, d=0.6, p=0.45)
add(C, "Peace Ensemble", "choral", "The Disastrous Peace voice through an ensemble effect: a wide, lush, chorused tone.", m="Dis. Peace", fx="Ensemble", s=0.3, b=0.45, d=0.7, p=0.35)
add(C, "Peace Reverb Two", "cathedral", "The Disastrous Peace voice in a second reverb: a larger, darker space.", m="Dis. Peace", fx="Reverb 2", s=0.45, b=0.4, d=0.8, p=0.4)
add(C, "Peace Low Choir", "deep", "A low, slow choir-like version of the Disastrous Peace voice.", m="Dis. Peace", fx="Ensemble", s=0.25, b=0.3, d=0.8, p=0.5, o=-1)
add(C, "Peace Bright Choir", "glassy", "A high, bright version of the Disastrous Peace voice with a lot of air.", m="Dis. Peace", fx="Chorus", s=0.5, b=0.8, d=0.65, p=0.3, o=1)


# ---------------------------------------------------------------- honest pruning (measured through the real audio path)
# Dropped because they were measured too quiet (Rings has no level control), sustain after release, or ring on without
# a control to shorten them.  Shorter-ringing metal moves to Percussion.
DROP = ["Low Strum Drone", "Quantized Minor", "Banjo Pluck", "Muted String", "Upright Bass String", "Harpsichord Pick", "Long Verb Drone String", "String Snap", 'Temple Block', 'Sleigh Bells', 'Zither Bloom', 'Dulcimer In A Cave', 'Muted Hall', 'Short Strum', 'Wood Bass', 'String Bass Low', 'Pluck Sub', 'Gong Sub', 'Quantized Fifth Bass', 'Low Strings Bloom', 'Conga Tone', 'Wood Block Low', 'Kick Thud', 'Mini Hold Chord', 'Mini Bowed Bar', 'Mini Blown Tube', 'Mini Bell Strike', 'Mini Bowed Gong', 'Mini Exciter Bowed', 'Mini Exciter Blown', 'Rings Square Wave', 'Rings Impulse Wave', 'Rings Saw Wave']
MOVE = {"Metal Bass Bar": "Mallets & Bars", "FM Wood Bass": "FM Voice", "Cowbell": "Percussion", "Anvil Hit": "Percussion"}
RETUNE = {"Low Strum Drone": dict(d=0.7), "Koto In A Church": dict(d=0.75), "Tam-Tam": dict(d=0.7), "Singing Bowl": dict(d=0.75), "Gamelan Gong": dict(d=0.7), "Long Verb Drone String": dict(d=0.6)}
P = [(MOVE.get(n, c), n, ch, pu, {**kw, **RETUNE.get(n, {})}) for c, n, ch, pu, kw in P if n not in DROP]

# ---------------------------------------------------------------- output
cats = []
for c, *_ in P:
    if c not in cats:
        cats.append(c)
names = [p[1] for p in P]
assert len(set(n.lower() for n in names)) == len(names), "duplicate names"
assert all(len(n) <= 24 for n in names), [n for n in names if len(n) > 24]
doc = {
    "app": "rings",
    "categories": cats,
    "init": values({}),
    "presets": [dict(name=n, category=c, character=ch, purpose=pu, values=values(kw)) for c, n, ch, pu, kw in P],
}
json.dump(doc, open(sys.argv[1], "w"), indent=2, sort_keys=True)
print(len(P), "presets in", len(cats), "categories")
