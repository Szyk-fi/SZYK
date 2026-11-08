#!/usr/bin/env python3
"""Writes assets/presets/braids.json: the Braids factory bank (generic preset path).

Every preset is original: a Braids model with Timbre / Color / envelope settings chosen for one job. Values are written
in the app's own units (envelope amounts 0..15 as the firmware has them, Octave -3..3, FM in semitones, Bits and Sample
rate by name) and converted to the 0..1 positions the sheet stores.
"""
import json, sys

SHAPES = ["Csaw", "Morph", "Saw/Square", "Sine/Triangle", "Buzz", "Square Sub", "Saw Sub", "Square Sync", "Saw Sync", "Triple Saw",
    "Triple Square", "Triple Triangle", "Triple Sine", "Triple Ring Mod", "Saw Swarm", "Saw Comb", "Toy", "Z LP Filter", "Z Peak Filter",
    "Z BP Filter", "Z HP Filter", "VOSIM", "Vowel", "Vowel FOF", "Harmonics", "FM", "Feedback FM", "Chaotic FM", "Plucked", "Bowed",
    "Blown", "Fluted", "Struck Bell", "Struck Drum", "Kick", "Cymbal", "Snare", "Wavetables", "Wave Map", "Wave Line", "Wave x4",
    "Filtered Noise", "Twin Peaks", "Clocked Noise", "Granular Cloud", "Particle Noise", "Digital Mod"]
BITS = ["2 bit", "3 bit", "4 bit", "6 bit", "8 bit", "12 bit", "16 bit"]
RATES = ["4 kHz", "8 kHz", "16 kHz", "24 kHz", "32 kHz", "48 kHz", "96 kHz"]
CATS = ["Bass", "Lead", "Pad & Swell", "Pluck & Keys", "Bell & Mallet", "Voice", "Drums & Percussion", "Noise & FX", "Lo-fi & Digital", "Wavetable"]

presets = []
names = set()


def P(cat, name, char, purpose, shape, t=0.5, c=0.5, o=0, atk=0, dec=7, et=0, ec=0, ep=0, vca=1, bits="16 bit", rate="96 kHz", fm=0.0):
    assert cat in CATS, cat
    assert len(name) <= 24 and name not in names, name
    assert len(purpose) >= 24 and purpose.endswith('.'), name
    names.add(name)
    v = {
        "Shape": SHAPES.index(shape) / 46, "Timbre": t, "Color": c, "FM": (fm + 12) / 24, "Octave": (o + 3) / 6,
        "Attack": atk / 15, "Decay": dec / 15, "Env > Timbre": et / 15, "Env > Color": ec / 15, "Env > Pitch": ep / 15,
        "Env > VCA": float(vca), "Bits": BITS.index(bits) / 6, "Sample rate": RATES.index(rate) / 6,
    }
    presets.append(dict(name=name, category=cat, character=char, purpose=purpose, values={k: round(x, 6) for k, x in v.items()}))


# ---- Bass ----
P("Bass", "Csaw Sub Pump", "round", "A dirty saw whose brightness closes on every note: an eighth-note bass line.", "Csaw", 0.3, 0.4, -2, dec=8, et=3)
P("Bass", "Square Sub Floor", "solid", "A square with a sub under it: a steady low root for slow tunes.", "Square Sub", 0.4, 0.35, -2, dec=9)
P("Bass", "Saw Sub Growl", "gritty", "Saw plus sub with the timbre falling on each hit: a growling bass.", "Saw Sub", 0.55, 0.6, -2, dec=8, et=5)
P("Bass", "Sync Bass Bite", "aggressive", "A hard-synced square that snaps shut: a bass that cuts through a busy mix.", "Square Sync", 0.6, 0.5, -1, dec=8, et=6)
P("Bass", "Acid Squelch", "resonant", "A resonant low-pass sweeping down on each note: the classic acid line.", "Z LP Filter", 0.45, 0.7, -1, dec=8, et=8)
P("Bass", "Triple Sine Weight", "pure", "Three stacked sines an octave down: weight under another sound.", "Triple Sine", 0.2, 0.15, -2, dec=10)
P("Bass", "FM Thump Bass", "punchy", "Two-operator FM with a fast index fall: a thumping bass for short notes.", "FM", 0.35, 0.3, -2, dec=9, et=5)
P("Bass", "Feedback Rumble", "dark", "Feedback FM held low: a rumbling drone-bass for slow, heavy passages.", "Feedback FM", 0.3, 0.4, -2, dec=8)
P("Bass", "Z Low-pass Round", "round", "A smooth low-pass model an octave down: a soft, rounded bass for ballads.", "Z LP Filter", 0.35, 0.3, -1, dec=9)
P("Bass", "Wave Line Bass", "evolving", "A wave-line model low down: a bass whose tone steps between waves.", "Wave Line", 0.2, 0.3, -2, dec=7)
P("Bass", "Buzz Bass Saw", "buzzy", "The buzz oscillator low down: a thin, nasal bass that sits above a sub.", "Buzz", 0.4, 0.5, -1, dec=6)
# ---- Lead ----
P("Lead", "Csaw Solo", "bold", "A clean-cut saw lead with a slow decay: the default melody voice.", "Csaw", 0.6, 0.5, 0, dec=12)
P("Lead", "Morph Glide Lead", "smooth", "The morphing shape at its middle: a singing lead that changes colour with Color.", "Morph", 0.5, 0.6, 0, dec=12)
P("Lead", "Saw Square Mix", "classic", "A balanced saw-square blend: an all-round analogue-style lead.", "Saw/Square", 0.5, 0.5, 0, dec=12)
P("Lead", "Sync Scream", "screaming", "Saw hard sync with the sweep opened: a screaming solo lead.", "Saw Sync", 0.75, 0.6, 0, dec=12, et=4)
P("Lead", "Square Sync Edge", "edgy", "Square sync held open: a hard edge for riffs that should cut.", "Square Sync", 0.55, 0.4, 0, dec=12)
P("Lead", "Triple Saw Super", "wide", "Three detuned saws: a fat supersaw-style lead.", "Triple Saw", 0.5, 0.6, 0, dec=12)
P("Lead", "Triple Square Stab", "stabby", "Three squares with a quick fall: a short synth stab for chords.", "Triple Square", 0.55, 0.45, 0, dec=7)
P("Lead", "Swarm Lead", "thick", "A saw swarm with a wide spread: a thick unison lead.", "Saw Swarm", 0.5, 0.7, 0, dec=12)
P("Lead", "Toy Lead", "bright", "The toy oscillator: a small, bright chip-style lead.", "Toy", 0.6, 0.5, 1, dec=11)
P("Lead", "Harmonic Lead", "organ-like", "The harmonics oscillator with upper partials raised: an organ-flavoured lead.", "Harmonics", 0.6, 0.5, 0, dec=12)
P("Lead", "FM Glass Lead", "glassy", "Two-operator FM with a bright index: a glassy, bell-edged lead.", "FM", 0.6, 0.35, 0, dec=11, et=3)
P("Lead", "Chaotic Wail", "wild", "Chaotic FM with the colour pushed: a wailing, unstable lead for effects.", "Chaotic FM", 0.5, 0.7, 0, dec=11)
# ---- Pad & Drone ----
P("Pad & Swell", "Triple Sine Pad", "pure", "Three sines swelling in over half a second: a clean, quiet pad.", "Triple Sine", 0.5, 0.6, 0, atk=9, dec=15)
P("Pad & Swell", "Triangle Wash", "soft", "Triple triangles swelling in gently: a soft, hollow wash.", "Triple Triangle", 0.5, 0.55, 0, atk=9, dec=15)
P("Pad & Swell", "Comb Choir", "airy", "A saw comb with a slow rise: a thin, choir-like pad.", "Saw Comb", 0.5, 0.6, 0, atk=9, dec=15)
P("Pad & Swell", "Swarm Cloud", "wide", "A saw swarm blooming in over about a second: a wide cloud for backgrounds.", "Saw Swarm", 0.5, 0.8, 0, atk=10, dec=15)
P("Pad & Swell", "Vowel Choir Swell", "vocal", "The formant-wave vowel model swelling in over half a second: a choir-like rise.", "Vowel FOF", 0.35, 0.5, -1, atk=9, dec=15)
P("Pad & Swell", "Harmonics Swell", "organ", "Drawbar-like harmonics swelling in slowly: an organ-flavoured pad.", "Harmonics", 0.5, 0.4, -1, atk=9, dec=15)
P("Pad & Swell", "Bowed Swell", "bowed", "The bowed-string model swelling in low down: a cello-like bow stroke.", "Bowed", 0.5, 0.5, -1, atk=8, dec=15)
P("Pad & Swell", "Blown Breath Pad", "breathy", "The blown-tube model swelling in slowly: a breath-driven pad.", "Blown", 0.5, 0.5, 0, atk=9, dec=15)
P("Pad & Swell", "Fluted Air", "airy", "The fluted model swelling in gently: an airy, whistling pad.", "Fluted", 0.5, 0.5, 0, atk=9, dec=15)
P("Pad & Swell", "Ring Shimmer", "metallic", "Triple ring modulation swelling in: a metallic shimmer.", "Triple Ring Mod", 0.5, 0.4, 0, atk=9, dec=15)
# ---- Pluck & Keys ----
P("Pluck & Keys", "Plucked String", "natural", "The plucked-string model at its defaults: a nylon-string pluck.", "Plucked", 0.5, 0.5, 0, dec=8)
P("Pluck & Keys", "Bright Pluck", "bright", "The plucked model with a bright strike: a steel-string pluck.", "Plucked", 0.8, 0.5, 0, dec=7)
P("Pluck & Keys", "FM Electric Keys", "warm", "FM with a falling index: an electric-piano-style key sound.", "FM", 0.4, 0.45, 0, dec=8, et=4)
P("Pluck & Keys", "FM Tine Keys", "bell-like", "FM with a higher ratio and a fast fall: a tine-and-bell keyboard.", "FM", 0.5, 0.6, 0, dec=9, et=6)
P("Pluck & Keys", "Wavetable Keys", "soft", "A wavetable model with a quick fall: a muted, round keyboard.", "Wavetables", 0.3, 0.4, 0, dec=7, et=3)
P("Pluck & Keys", "Comb Harpsichord", "plucky", "A saw comb with a very short decay: a harpsichord-like pluck.", "Saw Comb", 0.55, 0.5, 0, dec=6)
P("Pluck & Keys", "Soft Sine Keys", "mellow", "Sine/triangle with a short fall: a mellow, rounded keyboard.", "Sine/Triangle", 0.4, 0.4, 0, dec=7)
P("Pluck & Keys", "Toy Piano", "tiny", "The toy oscillator with a short decay: a small toy-piano pluck.", "Toy", 0.5, 0.5, 1, dec=6)
P("Pluck & Keys", "Morph Pluck", "snappy", "The morph shape with a fast envelope: a snappy, general-purpose pluck.", "Morph", 0.55, 0.5, 0, dec=6, et=4)
P("Pluck & Keys", "Feedback Harp", "ringing", "Feedback FM with a moderate decay: a harp-like, ringing pluck.", "Feedback FM", 0.45, 0.35, 0, dec=8, et=3)
# ---- Bell & Mallet ----
P("Bell & Mallet", "Struck Bell Large", "deep", "A large struck bell, as long a ring as Braids allows: a church-bell strike.", "Struck Bell", 0.5, 0.45, -1, dec=14)
P("Bell & Mallet", "Struck Bell Small", "bright", "A small struck bell an octave up: a hand-bell tone.", "Struck Bell", 0.6, 0.55, 1, dec=10)
P("Bell & Mallet", "FM Glass Bell", "glassy", "FM at a high ratio with a slow fall: a glass bell.", "FM", 0.65, 0.8, 1, dec=11, et=4)
P("Bell & Mallet", "Chaotic Bell", "inharmonic", "Chaotic FM tamed to a ring: an inharmonic, metallic bell.", "Chaotic FM", 0.4, 0.5, 0, dec=10)
P("Bell & Mallet", "Bell Cluster", "dense", "A struck bell with Color raised for dense partials: a gong-like cluster.", "Struck Bell", 0.8, 0.8, -1, dec=13)
P("Bell & Mallet", "FM Marimba", "woody", "FM with a short fall: a wooden marimba-style mallet.", "FM", 0.3, 0.25, 0, dec=6, et=5)
P("Bell & Mallet", "Sine Vibes", "mellow", "A sine/triangle with a medium decay: a vibraphone-like mallet.", "Sine/Triangle", 0.3, 0.5, 0, dec=9)
P("Bell & Mallet", "Triple Sine Chime", "chime", "Three sines an octave up with a medium ring: a small chime.", "Triple Sine", 0.4, 0.3, 1, dec=9)
P("Bell & Mallet", "Harmonic Glock", "sparkling", "The harmonics model an octave up: a glockenspiel-like sparkle.", "Harmonics", 0.8, 0.8, 1, dec=8)
P("Bell & Mallet", "Wave Mallet", "wooden", "A wavetable model with a quick fall: a hollow wooden mallet.", "Wavetables", 0.6, 0.4, 0, dec=6, et=4)
# ---- Voice ----
P("Voice", "Vowel Low", "dark", "The vowel model at the dark end of its sweep, an octave down: a hollow, closed vowel.", "Vowel", 0.05, 0.5, -1, dec=11)
P("Voice", "Vowel Mid", "open", "The vowel model at its middle: an open, central vowel.", "Vowel", 0.5, 0.5, 0, dec=11)
P("Voice", "Vowel High", "bright", "The vowel model at the bright end: a thin, forward vowel.", "Vowel", 0.85, 0.5, 0, dec=11)
P("Voice", "Vowel Sweep", "talking", "The vowel model with timbre sweeping on each note: a talking, wah-like lead.", "Vowel", 0.2, 0.5, 0, dec=11, et=10)
P("Voice", "Formant Choir Low", "choral", "Formant-wave vowels low down: a male-choir-like tone.", "Vowel FOF", 0.3, 0.45, -1, dec=12)
P("Voice", "Formant Choir High", "choral", "Formant-wave vowels high up: a boy-choir-like tone.", "Vowel FOF", 0.7, 0.55, 1, dec=12)
P("Voice", "VOSIM Voice", "buzzy", "The VOSIM oscillator: a buzzy, pulse-train voice for robot vocals.", "VOSIM", 0.5, 0.5, 0, dec=11)
P("Voice", "VOSIM Whisper", "airy", "VOSIM with the colour lowered: a thin, whispery voice.", "VOSIM", 0.3, 0.25, 0, dec=9)
P("Voice", "Z Peak Formant", "nasal", "A peaking filter model with a narrow band: a nasal, formant-like voice.", "Z Peak Filter", 0.5, 0.75, 0, dec=10)
# ---- Drums & Percussion ----
P("Drums & Percussion", "Kick Deep", "deep", "The kick model with a soft beater and a long body: a deep 808-style kick.", "Kick", 0.2, 0.3, 0, dec=10)
P("Drums & Percussion", "Kick Punch", "punchy", "The kick model with a hard beater and a short body: a tight punch for four-on-the-floor.", "Kick", 0.8, 0.9, 0, dec=5)
P("Drums & Percussion", "Kick Boom", "boomy", "The kick model with its longest tail here: a slow boom for half-time beats.", "Kick", 0.4, 0.4, -1, dec=12)
P("Drums & Percussion", "Snare Tight", "tight", "The snare model with a short decay: a rimshot-like snare.", "Snare", 0.5, 0.5, 0, dec=6)
P("Drums & Percussion", "Snare Wide", "wide", "The snare model with a longer tail: a roomy backbeat snare.", "Snare", 0.65, 0.6, 0, dec=9)
P("Drums & Percussion", "Tom Low", "round", "The struck-drum model low down: a floor tom.", "Struck Drum", 0.5, 0.45, -1, dec=9)
P("Drums & Percussion", "Tom High", "tonal", "The struck-drum model high up: a rack tom.", "Struck Drum", 0.5, 0.45, 1, dec=8)
P("Drums & Percussion", "Cymbal Crash", "bright", "The cymbal model with a long ring: a crash.", "Cymbal", 0.5, 0.5, 0, dec=12)
P("Drums & Percussion", "Hat Closed", "tight", "The cymbal model with a very short decay: a closed hi-hat.", "Cymbal", 0.8, 0.7, 1, dec=1)
P("Drums & Percussion", "Hat Open", "sizzling", "The cymbal model with a medium decay: an open hi-hat.", "Cymbal", 0.8, 0.7, 1, dec=8)
P("Drums & Percussion", "Clocked Noise Tick", "ticky", "Clocked noise with a very short decay: a dry click for rhythms.", "Clocked Noise", 0.7, 0.6, 0, dec=1)
P("Drums & Percussion", "Snare Clap", "snappy", "The snare model with its noise raised and its tone dropped: a clap-like burst.", "Snare", 0.9, 0.15, 0, dec=5)
# ---- Noise & FX ----
P("Noise & FX", "Noise Sweep", "swept", "Filtered noise with the filter opening on each note: a one-shot sweep.", "Filtered Noise", 0.2, 0.5, 0, dec=10, et=10)
P("Noise & FX", "Wind", "airy", "Filtered noise swelling in and fading: a wind bed.", "Filtered Noise", 0.4, 0.3, 0, atk=9, dec=15)
P("Noise & FX", "Noise Riser", "tense", "Filtered noise with a long attack: a riser into a drop.", "Filtered Noise", 0.7, 0.4, 0, atk=13, dec=15, et=6)
P("Noise & FX", "Twin Peaks Whistle", "whistling", "Twin-peak noise tuned narrow: a whistle that follows the note.", "Twin Peaks", 0.5, 0.7, 0, dec=10)
P("Noise & FX", "Particle Rain", "pitter", "Particle noise with a long decay: a patter of rain.", "Particle Noise", 0.4, 0.3, 0, dec=11)
P("Noise & FX", "Granular Cloud", "cloudy", "A granular cloud with wide spread: a cloud of grains.", "Granular Cloud", 0.6, 0.6, 0, dec=10)
P("Noise & FX", "Granular Dust", "dusty", "A granular cloud, sparse and low: scattered dust.", "Granular Cloud", 0.2, 0.2, 0, dec=9)
P("Noise & FX", "Clocked Static", "static", "Clocked noise held longer: a static buzz with a steady pitch.", "Clocked Noise", 0.4, 0.3, 0, dec=10)
P("Noise & FX", "Laser Zap", "zapping", "FM with the envelope pushing pitch down fast: a laser zap.", "FM", 0.6, 0.8, 1, dec=3, ep=15)
P("Noise & FX", "Warble Alarm", "unstable", "Chaotic FM with a long decay: a warbling alarm tone.", "Chaotic FM", 0.8, 0.9, 0, dec=9)
# ---- Lo-fi & Digital ----
P("Lo-fi & Digital", "Crushed Saw", "gritty", "A saw reduced to 4 bits and 8 kHz: a gritty, aliased lead.", "Csaw", 0.5, 0.5, 0, dec=10, bits="4 bit", rate="8 kHz")
P("Lo-fi & Digital", "Chip Square", "retro", "A square at 6 bits and 24 kHz: a retro console lead.", "Saw/Square", 0.2, 0.8, 0, dec=10, bits="6 bit", rate="24 kHz")
P("Lo-fi & Digital", "Digital Mod Bell", "glitchy", "The digital-modulation model with a ring: a glitchy, metallic tone.", "Digital Mod", 0.5, 0.5, 0, dec=9)
P("Lo-fi & Digital", "Digital Mod Growl", "growling", "Digital modulation low down: a dirty, modulated growl.", "Digital Mod", 0.7, 0.3, -1, dec=8)
P("Lo-fi & Digital", "Digital Mod Spark", "sparky", "Digital modulation high up: bright, fizzing sparks.", "Digital Mod", 0.3, 0.8, 1, dec=7)
P("Lo-fi & Digital", "Toy Crush", "toy", "The toy oscillator at 8 bits and 16 kHz: a worn-out toy.", "Toy", 0.5, 0.5, 0, dec=8, bits="8 bit", rate="16 kHz")
P("Lo-fi & Digital", "Telephone Tone", "thin", "A sync square at 4 kHz and 8 bits: a narrow, telephone-band tone.", "Square Sync", 0.4, 0.5, 0, dec=10, bits="8 bit", rate="4 kHz")
P("Lo-fi & Digital", "Crushed Triple", "dirty", "Triple squares at 3 bits and 16 kHz: a dirty, wide stab.", "Triple Square", 0.5, 0.6, 0, dec=6, bits="3 bit", rate="16 kHz")
P("Lo-fi & Digital", "Downsampled Pad", "hazy", "Sines at 2 bits and 8 kHz: a hazy, steppy pad.", "Triple Sine", 0.5, 0.5, 0, atk=4, dec=14, bits="2 bit", rate="8 kHz")
P("Lo-fi & Digital", "Aliased Bell", "bright", "FM at 8 bits and 12 kHz equivalent: a bell with aliasing around it.", "FM", 0.6, 0.7, 1, dec=9, bits="8 bit", rate="24 kHz")
# ---- Wavetable ----
P("Wavetable", "Wavetable Low", "dark", "The wavetable model at the start of its table: a dark, rounded tone.", "Wavetables", 0.1, 0.4, 0, dec=11)
P("Wavetable", "Wavetable Mid", "balanced", "The wavetable model at the middle of its table: a balanced tone.", "Wavetables", 0.5, 0.4, 0, dec=11)
P("Wavetable", "Wavetable High", "bright", "The wavetable model near the end of its table: a bright, edgy tone.", "Wavetables", 0.9, 0.4, 0, dec=11)
P("Wavetable", "Wavetable Sweep", "moving", "A table swept on each note: a tone that opens as it plays.", "Wavetables", 0.15, 0.5, 0, dec=11, et=9)
P("Wavetable", "Wave Map Low", "textured", "A wave map with Timbre and Color low: a quiet, textured corner of the map.", "Wave Map", 0.2, 0.2, 0, dec=10)
P("Wavetable", "Wave Map Far", "strange", "A wave map at its far corner: an unusual, hard tone.", "Wave Map", 0.85, 0.85, 0, dec=10)
P("Wavetable", "Wave Line Slide", "sliding", "A wave line swept on each note: a slide between waves.", "Wave Line", 0.2, 0.5, 0, dec=10, et=8)
P("Wavetable", "Paraphonic Chord", "chordal", "Four waves in one voice: a chord from a single key.", "Wave x4", 0.5, 0.5, 0, dec=12)
P("Wavetable", "Paraphonic Spread", "wide", "Four waves with a wide spread: an open, stacked voicing.", "Wave x4", 0.8, 0.7, 0, dec=12)

order = [c for c in CATS if any(p["category"] == c for p in presets)]
init = dict(Shape=0, Timbre=0.5, Color=0.5, FM=0.5, Octave=0.5, Attack=0, Decay=0.45, **{"Env > Timbre": 0, "Env > Color": 0, "Env > Pitch": 0, "Env > VCA": 1, "Bits": 1, "Sample rate": 1})
doc = {"app": "braids", "categories": order, "init": init, "presets": presets}
out = sys.argv[1] if len(sys.argv) > 1 else "assets/presets/braids.json"
json.dump(doc, open(out, "w"), indent=1)
print(len(presets), "presets")
